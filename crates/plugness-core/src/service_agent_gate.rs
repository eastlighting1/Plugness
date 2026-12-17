//! Pre-execution Policy/Live/Extension audit for authenticated core RPCs.
//! The caller has already authenticated the live attempt and closed schema.
use crate::{
    decision_runtime::{Call, RecordedOutcome},
    pinned_decision::{HostEnvironment, Identity, Pinned},
    sqlite_store::Store,
};
use plugness_ir::{
    approval::Status,
    decision::{ExtensionRound, Level},
    tool_exposure::Role,
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::path::Path;

static HOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Only for a process that serves a single session: an `ask` call then waits
/// for the operator's answer. Elsewhere it would block unrelated callers.
pub(crate) fn hold_calls_for_approval() {
    HOLD.store(true, std::sync::atomic::Ordering::Relaxed);
}
std::thread_local! {
    static HOLD_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// For a thread that serves one call of one session inside a larger process.
pub(crate) fn hold_this_thread() {
    HOLD_HERE.set(true);
}
/// Returns the clock at which the call was permitted.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    record: &Value,
    role: Role,
    tool: &str,
    params: &Value,
    clock: i64,
) -> Result<i64, &'static str> {
    check_call(root, store, domain, record, role, tool, params, clock, holds())
}
/// Like `check`, but an `ask` decision never waits.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_now(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    record: &Value,
    role: Role,
    tool: &str,
    params: &Value,
    clock: i64,
) -> Result<i64, &'static str> {
    check_call(root, store, domain, record, role, tool, params, clock, false)
}
#[allow(clippy::too_many_arguments)]
fn check_call(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    record: &Value,
    role: Role,
    tool: &str,
    params: &Value,
    clock: i64,
    hold: bool,
) -> Result<i64, &'static str> {
    if crate::manifest_document::core_tool_metadata(tool).is_none()
        && crate::connector_service::wire_name(tool).is_none()
    {
        return Err("not_in_port");
    }
    let text = |key: &str| record[key].as_str().ok_or("session_invalid");
    let session = text("session_id")?;
    let task = text("task_id")?;
    let host = text("host")?;
    let digest = text("snapshot_id")?
        .parse()
        .map_err(|_| "snapshot_invalid")?;
    let pinned = Pinned::load(
        root,
        &digest,
        text("blueprint")?,
        Identity {
            session: session.parse().map_err(|_| "session_invalid")?,
            domain: domain.clone(),
            role,
            task: Some(task.into()),
        },
    )
    .map_err(|_| "snapshot_invalid")?;
    let workcell = Path::new(
        record["workcell"]["path"]
            .as_str()
            .ok_or("session_invalid")?,
    );
    let admitted = if crate::manifest_document::core_tool_metadata(tool).is_some() {
        pinned.service_projection(host, workcell)?
    } else {
        pinned.connector_projection(host, workcell, tool)?
    };
    let context = crate::decision_record::Context {
        domain: domain.clone(),
        session: session.into(),
        task: Some(task.into()),
        attempt: Some(text("attempt_id")?.into()),
        role: match role {
            Role::Main => "main",
            Role::Sub => "sub",
        }
        .into(),
        host: host.into(),
        phase: if tool == "plugness_delegate" {
            "delegate"
        } else if tool == "plugness_link" {
            "link_call"
        } else {
            "pre_tool"
        }
        .into(),
        tool: tool.into(),
        tool_input: params.clone(),
        snapshot_id: digest,
        extension_results: json!([]),
    };
    // Core operations make no direct network or arbitrary subprocess calls.
    // Individual handlers still enforce subtree/epoch/assignment authority.
    // An approval binds to the recorded decision, so its payload must be readable.
    // A caller that never waits for one keeps the digest only.
    let mode = if hold {
        admitted.decision_payload_storage()?
    } else {
        crate::trail_store::PayloadStorage::HashOnly
    };
    let target = params["blueprint"].as_str().or(params["to"].as_str());
    let runtime = crate::fence_host_inputs::Runtime {
        network: plugness_ir::tool_fence::Network::None,
        exec_filesystem_enforced: false,
        exec_network_enforced: false,
    };
    let chain = if tool == "plugness_link" {
        crate::multiagent::link::chain(store, domain, task, text("blueprint")?)
            .map_err(|_| "ledger_unavailable")?
    } else {
        Vec::new()
    };
    permit_chain(&admitted, store, &context, (target, &chain), &|| Ok(runtime), mode, clock, hold)
        .map(|permit| permit.clock)
}
/// The recorded decision that allows one call.
pub(crate) struct Permit {
    pub clock: i64,
    pub seq: u64,
    pub revision: u64,
    /// A diagnostic accompanied the decision.
    pub noted: bool,
}
/// One question to a person about one call.
pub(crate) struct Asked {
    id: plugness_ir::approval::ApprovalId,
    subject: plugness_types::Sha256,
    task: Option<String>,
}
impl Asked {
    pub(crate) fn open(
        store: &mut Store,
        domain: &DomainId,
        task: Option<&str>,
        request: &crate::approval_store::CreateAsk<'_>,
    ) -> Result<Self, &'static str> {
        let approval = store
            .create_ask_approval(domain, request, &[])
            .map_err(|_| "approval_unavailable")?;
        Ok(Self {
            id: approval
                .approval_id
                .parse()
                .map_err(|_| "approval_unavailable")?,
            subject: approval.subject_digest,
            task: task.map(str::to_owned),
        })
    }
    /// `Ok(false)` while nobody has answered.
    pub(crate) fn answered(
        &self,
        store: &mut Store,
        domain: &DomainId,
        clock: i64,
    ) -> Result<bool, &'static str> {
        let seen = store
            .inspect_ask_approval(domain, &self.id, &self.subject, clock)
            .map_err(|_| "approval_unavailable")?;
        match seen.status {
            Status::Pending => Ok(false),
            // The session loop returns the task to `running` before the effect.
            Status::Approved if !seen.expired => Ok(match &self.task {
                Some(task) => {
                    let seen = store
                        .session_task(domain, task)
                        .map_err(|_| "ledger_unavailable")?;
                    seen.state != "waiting"
                        || seen.reason.as_deref() != Some("approval")
                        || store
                            .asks_person(domain, task, clock)
                            .map_err(|_| "ledger_unavailable")?
                }
                None => true,
            }),
            _ if seen.expired => Err("approval_timeout"),
            _ => Err("approval_denied"),
        }
    }
    pub(crate) fn consume(
        &self,
        store: &mut Store,
        domain: &DomainId,
        clock: i64,
    ) -> Result<(), &'static str> {
        store
            .consume_ask_approval(domain, &self.id, &self.subject, clock)
            .map(|_| ())
            .map_err(|_| "approval_unavailable")
    }
}
/// Whether an `ask` decision of this caller waits for the operator.
pub(crate) fn holds() -> bool {
    HOLD.load(std::sync::atomic::Ordering::Relaxed) || HOLD_HERE.get()
}
/// One decision right before the effect. With `hold`, an `ask` waits for the
/// operator and the call is then decided again.
#[allow(clippy::too_many_arguments)]
pub(crate) fn permit(
    admitted: &crate::pinned_decision::Admitted,
    store: &mut Store,
    context: &crate::decision_record::Context,
    target: Option<&str>,
    runtime: &dyn Fn() -> Result<crate::fence_host_inputs::Runtime, &'static str>,
    mode: crate::trail_store::PayloadStorage,
    clock: i64,
    hold: bool,
) -> Result<Permit, &'static str> {
    permit_chain(admitted, store, context, (target, &[]), runtime, mode, clock, hold)
}
#[allow(clippy::too_many_arguments)]
fn permit_chain(
    admitted: &crate::pinned_decision::Admitted,
    store: &mut Store,
    context: &crate::decision_record::Context,
    (target, chain): (Option<&str>, &[String]),
    runtime: &dyn Fn() -> Result<crate::fence_host_inputs::Runtime, &'static str>,
    mode: crate::trail_store::PayloadStorage,
    clock: i64,
    hold: bool,
) -> Result<Permit, &'static str> {
    let evaluate = |store: &mut Store, clock: i64| {
        let call = Call {
            context,
            target,
            chain,
            runtime: runtime()?,
            extensions: &[],
            round: ExtensionRound::First,
            clock,
        };
        match admitted.record(
            store,
            &HostEnvironment {
                cwd: admitted.workcell(),
                shield_flag: false,
            },
            &call,
            &[],
            mode,
        )? {
            crate::decision_entry::Recorded::Decision(RecordedOutcome::Final(result)) => {
                let seq = result.seq.ok_or("policy_denied")?;
                match result.decision.decision {
                    // No rule was asked: the target belongs to another Domain.
                    Level::Deny if result.decision.reason == "domain_mismatch" => {
                        Err("domain_mismatch")
                    }
                    Level::Deny => Err("policy_denied"),
                    level => Ok((
                        level,
                        Permit {
                            clock,
                            seq,
                            revision: result.decision.live_revision,
                            noted: result.diagnostic.is_some(),
                        },
                        json!({"rule_id":result.decision.rule_id,"reason":result.decision.reason}),
                    )),
                }
            }
            _ => Err("decision_unavailable"),
        }
    };
    let (level, first, basis) = evaluate(store, clock)?;
    if level == Level::Allow {
        return Ok(first);
    }
    if !hold {
        return Err("approval_required");
    }
    let tool = context.tool.as_str();
    let subject: plugness_types::Name = context.session.parse().map_err(|_| "session_invalid")?;
    let input_digest: plugness_types::Sha256 = plugness_ir::canonical::hash(&context.tool_input)
        .map_err(|_| "session_invalid")?
        .parse()
        .map_err(|_| "session_invalid")?;
    let domain = &context.domain;
    let asked = Asked::open(
        store,
        domain,
        context.task.as_deref(),
        &crate::approval_store::CreateAsk {
            decision_seq: first.seq,
            session: &subject,
            tool,
            input_digest: &input_digest,
            snapshot_id: &context.snapshot_id,
            summary: &crate::approval_store::question(
                tool,
                basis["reason"].as_str().unwrap_or_default(),
                &context.tool_input,
                &mode,
            ),
            clock,
            timeout_ms: admitted.approval_timeout_ms()?,
        },
    )?;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let clock = crate::ipc_runtime::unix_millis()
            .map_err(|_| "clock_unavailable")?
            .max(clock);
        // A stopped session must not stay blocked on a person.
        admitted.approval_timeout_ms()?;
        runtime()?;
        if !asked.answered(store, domain, clock)? {
            continue;
        }
        // Policy and Live may have changed while a person decided. The answer
        // covers only the obligation that was shown to that person.
        let (level, last, current) = evaluate(store, clock)?;
        if level == Level::Ask && current != basis {
            return Err("approval_superseded");
        }
        asked.consume(store, domain, clock)?;
        return Ok(last);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Clean(std::path::PathBuf);
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tempfile_root() -> Clean {
        let mut entropy = [0u8; 16];
        getrandom::fill(&mut entropy).unwrap();
        let root = std::env::temp_dir().join(format!(
            "plugness-service-policy-{}",
            plugness_ir::canonical::sha256_hex(&entropy)
        ));
        std::fs::create_dir(&root).unwrap();
        Clean(root)
    }
    #[test]
    fn actual_core_rpc_gate_records_allow_deny_and_current_stop() {
        for decision in ["allow", "deny"] {
            let directory = tempfile_root();
            let root = directory.0.clone();
            let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":[],"domains":["default"],"policy":["base"],"shield":[]}},{"kind":"Policy","name":"base","spec":{"rules":[{"id":"status","tool":"plugness_status","decide":decision}]}}]});
            let mut ir = ir;
            ir["resources"][1]["spec"]["tools"] = json!(["docs__read"]);
            ir["resources"][2]["spec"]["rules"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id":"connector","tool":"docs__read","decide":decision}));
            ir["resources"].as_array_mut().unwrap().push(json!({"kind":"Connector","name":"docs","spec":{"type":"file","root":"docs","tools":[{"name":"read","description":"Read declared file","input":{"type":"object","properties":{}},"returns":["content"],"op":"read","path":"readme.txt"}]}}));
            let ir =
                plugness_ir::document::normalize_direct_ir(&ir, &"fixture.json".parse().unwrap())
                    .unwrap();
            let artifacts = crate::snapshot_publication::Artifacts::from_candidate(
                plugness_ir::snapshot::candidate(&ir.value).unwrap(),
                &Default::default(),
            )
            .unwrap();
            crate::snapshot_publication::publish(&root, &artifacts).unwrap();
            let domain = "default".parse().unwrap();
            let mut store = Store::open(&root, &domain, Default::default()).unwrap();
            store
                .create_session_task(&domain, "task", &"main".parse().unwrap(), 0)
                .unwrap();
            let record = json!({"session_id":"session","task_id":"task","attempt_id":"attempt","snapshot_id":artifacts.digest().as_str(),"blueprint":"main","host":"codex","workcell":{"path":root}});
            let result = check(
                &root,
                &mut store,
                &domain,
                &record,
                Role::Main,
                "plugness_status",
                &json!({}),
                1,
            );
            assert_eq!(result.is_ok(), decision == "allow", "{result:?}");
            let rows = store
                .query_trail(
                    &domain,
                    &crate::trail_store::Query {
                        kind: Some("decision".into()),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(rows.records.len(), 1);
            assert!(rows.records[0]["payload"].is_null());
            assert!(rows.records[0]["payload_digest"].as_str().is_some());
            let connector_result = check(
                &root,
                &mut store,
                &domain,
                &record,
                Role::Main,
                "docs__read",
                &json!({}),
                2,
            );
            assert_eq!(
                connector_result.is_ok(),
                decision == "allow",
                "{connector_result:?}"
            );
            assert_eq!(
                check(
                    &root,
                    &mut store,
                    &domain,
                    &record,
                    Role::Main,
                    "docs__undeclared",
                    &json!({}),
                    2
                ),
                Err("not_in_port")
            );
            assert_eq!(
                check(
                    &root,
                    &mut store,
                    &domain,
                    &record,
                    Role::Main,
                    "Read",
                    &json!({}),
                    2
                ),
                Err("not_in_port")
            );
            let mut live = crate::backend_live::Files::open(&root).unwrap();
            let values = json!({"control.stop":true});
            let params = json!({"domain":"default","scope":"domain","id":"default","expected_revision":0,"values":values,"history_entry":{"rev":1,"time":2,"scope":{"domain":"default","session":null},"actor":"operator","op":"set","keys":{"control.stop":{"before":null,"after":true}},"approval_id":null,"file_sha256":plugness_ir::canonical::hash(&values).unwrap()}});
            crate::backend::dispatch(&mut live, "LiveStore.write", &params).unwrap();
            assert_eq!(
                check(
                    &root,
                    &mut store,
                    &domain,
                    &record,
                    Role::Main,
                    "plugness_status",
                    &json!({}),
                    3
                ),
                Err("policy_denied")
            );
            let rows = store
                .query_trail(
                    &domain,
                    &crate::trail_store::Query {
                        kind: Some("decision".into()),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(rows.records.last().unwrap()["live_revision"], 1);
        }
    }
    /// The documented `<connector>.<tool>` spelling, an `ask` rule, and an
    /// operator who answers from another process while the call waits.
    #[test]
    fn an_ask_call_waits_for_the_operator_and_runs_only_when_approved() {
        use crate::{approval_lifecycle::OperatorDecision, operator_auth};
        for (answer, expected) in [
            (OperatorDecision::Approve, None),
            (OperatorDecision::Deny, Some("approval_denied")),
        ] {
            let directory = tempfile_root();
            let root = directory.0.clone();
            let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
                {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
                {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["docs.read"],"domains":["default"],"policy":["base"],"shield":[]}},
                {"kind":"Policy","name":"base","spec":{"rules":[{"id":"person","tool":"docs.read","decide":"ask","reason":"A person checks this"}]}},
                {"kind":"Connector","name":"docs","spec":{"type":"file","root":"docs","tools":[{"name":"read","description":"Read declared file","input":{"type":"object","properties":{}},"returns":["content"],"op":"read","path":"readme.txt"}]}}]});
            let ir =
                plugness_ir::document::normalize_direct_ir(&ir, &"fixture.json".parse().unwrap())
                    .unwrap();
            let artifacts = crate::snapshot_publication::Artifacts::from_candidate(
                plugness_ir::snapshot::candidate(&ir.value).unwrap(),
                &Default::default(),
            )
            .unwrap();
            crate::snapshot_publication::publish(&root, &artifacts).unwrap();
            let domain: DomainId = "default".parse().unwrap();
            let mut store = Store::open(&root, &domain, Default::default()).unwrap();
            store
                .create_session_task(&domain, "T-1", &"main".parse().unwrap(), 0)
                .unwrap();
            let record = json!({"session_id":"session","task_id":"T-1","attempt_id":"attempt","snapshot_id":artifacts.digest().as_str(),"blueprint":"main","host":"claude","workcell":{"path":root}});
            let now = crate::ipc_runtime::unix_millis().unwrap();
            let call = |store: &mut Store, hold| {
                check_call(
                    &root, store, &domain, &record, Role::Main, "docs.read", &json!({}), now, hold,
                )
            };
            assert_eq!(call(&mut store, false), Err("approval_required"));
            let result = std::thread::scope(|scope| {
                scope.spawn(|| {
                    let mut store = Store::open(&root, &domain, Default::default()).unwrap();
                    let authority = operator_auth::Authority::generate().unwrap();
                    let connection = operator_auth::Connection::new();
                    let session = authority.test_authenticate(&connection);
                    let operator = authority.operator(&connection, &session);
                    for _ in 0..100 {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        let waiting = store
                            .list_approvals(&domain, &operator, Status::Pending, None)
                            .unwrap();
                        let Some(first) = waiting.first() else {
                            continue;
                        };
                        let clock = crate::ipc_runtime::unix_millis().unwrap();
                        let id = first.request_id.parse().unwrap();
                        store
                            .decide_approval(&domain, &id, &operator, answer, clock)
                            .unwrap();
                        return;
                    }
                    panic!("no approval request appeared");
                });
                call(&mut store, true)
            });
            assert_eq!(result.as_ref().err().copied(), expected, "{result:?}");
            if let Ok(permitted) = result {
                assert!(permitted > now, "the call runs at the time of the answer");
            }
        }
    }
}
