//! Manifest-mapped Claude hook decision adapter. Vendor event/response behavior
//! still requires the version-specific G0 probe; failures never grant a tool.
use crate::{
    decision_entry::Recorded,
    decision_record::Context,
    decision_runtime::{Call, RecordedOutcome},
    fence_host_inputs::Runtime,
    manifest_document::Manifest,
    pinned_decision::{Admitted, HostEnvironment},
    sqlite_store::Store,
};
use plugness_ir::{
    decision::{ExtensionRound, Level},
    trail_mask::Secret,
};
use serde_json::{Value, json};
pub const MAX_PAYLOAD: usize = 1024 * 1024;
/// Bounded pure hook JSON reader shared by all event consumers and fuzz targets.
pub fn parse_payload(bytes: &[u8]) -> Result<Value, &'static str> {
    if bytes.len() > MAX_PAYLOAD {
        return Err("hook_payload_too_large");
    }
    plugness_ir::document::parse_unique_json(bytes).map_err(|_| "malformed_hook_json")
}

pub struct Reply {
    pub value: Value,
    pub exit_code: u8,
}
pub fn deny(reason: &str) -> Reply {
    let message=if reason=="snapshot_stale" {"PLG-9003 snapshot_stale; run plugness apply".to_owned()}else{format!("{} {reason}",reason_code(reason))};
    Reply {
        value: json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":message}}),
        exit_code: 2,
    }
}
/// Annex B 7.6.9 / IR-54. Unknown infrastructure failures remain fail closed.
fn reason_code(reason:&str)->&'static str {
    match reason {
        "snapshot_invalid"=>"PLG-9002","snapshot_stale"=>"PLG-9003","live_corrupt"=>"PLG-9004",
        "trail_write_failed"=>"PLG-9005","no_rule"=>"PLG-9007","enforcement_below_required"=>"PLG-9008",
        "domain_mismatch"=>"PLG-9009","unattached"|"session_attach_required"|"not_attached"=>"PLG-9010",
        "internal_error"|"hook_internal_failure"=>"PLG-9011","stopped"=>"PLG-9012",
        "connector_schema_mismatch"=>"PLG-9013","approval_timeout"=>"PLG-9014","not_in_port"=>"PLG-9016",
        "fence"=>"PLG-9017","web_off"=>"PLG-9018","delegate_denied"=>"PLG-9019","shield_flag"=>"PLG-9020",
        "domain_required"|"domain_undetermined"=>"PLG-9021","live_read_failed"=>"PLG-9057",
        "malformed_hook_json"|"hook_payload_too_large"|"hook_payload_field_missing"|"invalid_tool_input"=>"PLG-9074",
        "unknown_event"|"unknown_hook_event"=>"PLG-9075",
        value if value.starts_with("extension:")=>"PLG-9006",
        value if value.starts_with("rule:")=>"PLG-9015",
        _=>"PLG-9001",
    }
}
pub(crate) fn decision_reply(decision:&str,reason:&str)->Reply {
    let message=if decision=="deny"{format!("{} {reason}",reason_code(reason))}else{reason.to_owned()};
    Reply{value:json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":decision,"permissionDecisionReason":message}}),exit_code:if decision=="deny"{2}else{0}}
}
fn mapped<'a>(
    manifest: &Manifest,
    event: &str,
    payload: &'a Value,
    key: &str,
) -> Result<&'a Value, &'static str> {
    let pointer = manifest
        .payload_fields
        .get(event)
        .and_then(|fields| fields.get(key))
        .ok_or("manifest_payload_field_missing")?;
    payload.pointer(pointer).ok_or("hook_payload_field_missing")
}
/// `context` is reconstructed from protected session state, not hook payload.
/// The raw payload can provide only the mapped session ID, tool name and input.
#[allow(clippy::too_many_arguments)]
pub fn pre_tool(
    admitted: &Admitted,
    manifest: &Manifest,
    store: &mut Store,
    environment: &HostEnvironment<'_>,
    context: Context,
    payload: &[u8],
    runtime: Runtime,
    clock: i64,
    secrets: &[Secret],
) -> Reply {
    pre_tool_recorded(
        admitted,
        manifest,
        store,
        environment,
        context,
        payload,
        runtime,
        clock,
        secrets,
    )
    .0
}
/// Internal committed receipt, kept separate from the vendor hook wire format.
/// It is captured at commit time, never recovered from the newest Trail row.
pub(crate) struct Receipt {
    pub seq: u64,
    pub decision: Level,
    pub reason: String,
    pub rule_id: Option<String>,
    pub snapshot_id: String,
    pub live_revision: u64,
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn pre_tool_recorded(
    admitted: &Admitted,
    manifest: &Manifest,
    store: &mut Store,
    environment: &HostEnvironment<'_>,
    mut context: Context,
    payload: &[u8],
    runtime: Runtime,
    clock: i64,
    secrets: &[Secret],
) -> (Reply, Option<Receipt>) {
    if payload.len() > MAX_PAYLOAD {
        return (deny("hook_payload_too_large"), None);
    }
    let mut receipt = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || -> Result<Reply, &'static str> {
            if let Err(fault) = crate::failpoints::hit("FP-HOOK-PANIC") {
                if matches!(fault,crate::failpoints::Fault::Error(ref kind) if kind=="panic") {
                    panic!("injected hook panic");
                }
                return Err("hook_internal_failure");
            }
            if context.host != "claude" || context.phase != "pre_tool" {
                return Err("hook_context_mismatch");
            }
            let payload = parse_payload(payload)?;
            if mapped(manifest, "PreToolUse", &payload, "session_id")?.as_str()
                != Some(&context.session)
            {
                return Err("hook_session_mismatch");
            }
            context.tool = mapped(manifest, "PreToolUse", &payload, "tool_name")?
                .as_str()
                .ok_or("invalid_tool_name")?
                .into();
            context.tool_input = mapped(manifest, "PreToolUse", &payload, "tool_input")?.clone();
            if !context.tool_input.is_object() {
                return Err("invalid_tool_input");
            }
            let mut chain=Vec::new();
            let target=if context.tool=="plugness_delegate" {
                context.phase="delegate".into();
                let task=context.task.as_deref().ok_or("delegate_denied")?;
                let mut query=store.connection.prepare("WITH RECURSIVE ancestors(task_id,parent_task_id,blueprint,depth) AS (SELECT task_id,parent_task_id,blueprint,0 FROM tasks WHERE domain=?1 AND task_id=?2 UNION ALL SELECT t.task_id,t.parent_task_id,t.blueprint,a.depth+1 FROM tasks t JOIN ancestors a ON t.task_id=a.parent_task_id WHERE t.domain=?1 AND a.depth<17) SELECT blueprint FROM ancestors ORDER BY depth DESC").map_err(|_|"delegate_denied")?;
                chain=query.query_map(rusqlite::params![context.domain.as_str(),task],|row|row.get::<_,String>(0)).map_err(|_|"delegate_denied")?.collect::<Result<Vec<_>,_>>().map_err(|_|"delegate_denied")?;
                context.tool_input.get("blueprint").and_then(Value::as_str).filter(|target|admitted.pinned().delegation_target_in_domain(target)).map(str::to_owned)
            }else if context.tool=="plugness_link" {
                context.phase="link_call".into();
                let task=context.task.as_deref().ok_or("delegate_denied")?;
                chain=crate::multiagent::link::chain(store,&context.domain,task,admitted.pinned().blueprint_name()).map_err(|_|"delegate_denied")?;
                context.tool_input.get("to").and_then(Value::as_str).filter(|target|admitted.pinned().delegation_target_in_domain(target)).map(str::to_owned)
            }else{None};
            let call = Call {
                context: &context,
                target: target.as_deref(),
                chain: &chain,
                runtime,
                extensions: &[],
                round: ExtensionRound::First,
                clock,
            };
            let record =
                admitted.record(store, environment, &call, secrets, admitted.decision_payload_storage()?)?;
            match record {
                Recorded::Decision(RecordedOutcome::Final(record))
                    if record.seq.is_some() && record.diagnostic.is_none() =>
                {
                    let decision = match record.decision.decision {
                        Level::Allow => "allow",
                        Level::Deny => "deny",
                        Level::Ask => "ask",
                    };
                    receipt = Some(Receipt {
                        seq: record.seq.expect("committed decision guard"),
                        decision: record.decision.decision,
                        reason: record.decision.reason.clone(),
                        rule_id: record.decision.rule_id.clone(),
                        snapshot_id: format!("sha256:{}", context.snapshot_id.as_str()),
                        live_revision: record.decision.live_revision,
                    });
                    Ok(decision_reply(decision,&record.decision.reason))
                }
                Recorded::Decision(RecordedOutcome::Final(record)) if record.diagnostic==Some("PLG-9005") => Ok(deny("trail_write_failed")),
                _ => Err("decision_not_committed"),
            }
        },
    ));
    match result {
        Ok(Ok(reply)) => (reply, receipt),
        Ok(Err(reason)) => (deny(reason), None),
        Err(_) => (
            Reply {
                value: json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"PLG-9011 hook_internal_failure"}}),
                exit_code: 2,
            },
            None,
        ),
    }
}
/// Recognize before ordinary CLI parsing so a malformed hook invocation still
/// receives a blocking hook response instead of unrelated usage output.
pub fn is_hook(args: &[std::ffi::OsString]) -> bool {
    args.first().is_some_and(|arg| arg == "hook")
}
pub fn unattached_command(args: &[std::ffi::OsString]) -> Reply {
    if args.len() != 3 || args[1] != "claude" {
        return deny("malformed_hook_command");
    }
    // The CLI cannot infer a trusted attach receipt from environment variables
    // or a host-provided session identifier. The registered driver entry point
    // invokes pre_tool with its verified admission instead.
    deny("session_attach_required")
}
pub fn command(args: &[std::ffi::OsString], bytes: &[u8]) -> Reply {
    use crate::clock::Clock;
    if args.len() != 3 || args[1] != "claude" {
        return deny("malformed_hook_command");
    }
    let selected = (|| -> Result<Reply, &'static str> {
        let root=std::env::var_os("PLUGNESS_ROOT").map(std::path::PathBuf::from).or_else(||std::env::current_dir().ok()).ok_or("session_attach_required")?;
        let event=args[2].to_str().ok_or("invalid_hook_event")?;
        let payload=parse_payload(bytes)?;
        let selected=std::env::var("PLUGNESS_DOMAIN").ok().and_then(|domain|domain.parse().ok()).zip(std::env::var("PLUGNESS_SESSION").ok().and_then(|session|session.parse().ok()));
        let (domain,session)=match selected {
            Some((domain,session)) if crate::session_record::read(&root,&domain,&session).is_ok()=>(domain,session),
            _ if event=="SessionStart"=>crate::claude_headless::first_call(&root,event,&payload)?,
            _ if std::env::var("PLUGNESS_DOMAIN").is_err()=>return Err("domain_required"),
            _=>return Err("session_attach_required"),
        };
        let clock = crate::clock::ProcessClock::from_environment()?.now_ms()?;
        if let Some(reply)=crate::ipc_hook_client::call(Path::new(&root),&domain,&session,event,bytes)? {return Ok(reply);}
        Ok(crate::claude_hook_binding::handle(
            Path::new(&root),
            &domain,
            &session,
            event,
            bytes,
            clock,
        ))
    })();
    selected.unwrap_or_else(deny)
}
use std::path::Path;

#[cfg(test)]
mod prefix_tests {
    use super::*;
    #[test]
    fn normative_denial_prefixes_are_preserved_at_host_boundary(){
        for (reason,code) in [("snapshot_invalid","PLG-9002"),("snapshot_stale","PLG-9003"),("live_corrupt","PLG-9004"),("trail_write_failed","PLG-9005"),("extension:scanner","PLG-9006"),("no_rule","PLG-9007"),("enforcement_below_required","PLG-9008"),("domain_mismatch","PLG-9009"),("session_attach_required","PLG-9010"),("internal_error","PLG-9011"),("stopped","PLG-9012"),("connector_schema_mismatch","PLG-9013"),("approval_timeout","PLG-9014"),("rule:p/r","PLG-9015"),("not_in_port","PLG-9016"),("fence","PLG-9017"),("web_off","PLG-9018"),("delegate_denied","PLG-9019"),("shield_flag","PLG-9020"),("domain_undetermined","PLG-9021")] {
            let reply=decision_reply("deny",reason);assert_eq!(reply.exit_code,2);
            assert!(reply.value["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap().starts_with(code),"{reason}");
        }
    }
}
