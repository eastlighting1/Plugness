//! Protected per-session hook binding. Environment variables are selectors,
//! never authority to substitute configuration, tools or containment facts.
use crate::{
    claude_hook_runtime::{self, Reply},
    pinned_decision::{Identity, Pinned, Workspace},
    session_lifecycle::Running,
    sqlite_store::Store,
};
use plugness_types::{DomainId, Name, ProjectPath};
use serde_json::{Value, json};
use std::path::Path;
fn path(session: &Name) -> ProjectPath {
    format!(
        ".plugness/state/sessions/{}/hook-binding.json",
        session.as_str()
    )
    .parse()
    .unwrap()
}
/// Called by the trusted launcher with its measured runtime facts after exact
/// inventory admission. The host/agent cannot register a binding through a hook.
pub fn register(
    run: &Running,
    store: &mut Store,
    manifest: Value,
    loaded: &[String],
    role: plugness_ir::tool_exposure::Role,
    clock: i64,
) -> Result<(), &'static str> {
    register_with_read_observations(run, store, manifest, loaded, role, clock, &[])
}
/// Launcher-observed non-network read tools only. Shell/proxy enforcement is
/// per invocation and cannot be cached in this session binding.
pub fn register_with_read_observations(
    run: &Running,
    store: &mut Store,
    manifest: Value,
    loaded: &[String],
    role: plugness_ir::tool_exposure::Role,
    clock: i64,
    non_network_reads: &[String],
) -> Result<(), &'static str> {
    register_prepared(&run.prepared,&run.session,&run.workcell,run.live_revision,store,manifest,loaded,role,clock,non_network_reads)
}
/// Shared by a compiled live driver after its observed-inventory gate.
#[allow(clippy::too_many_arguments)]
pub(crate) fn register_prepared(
    prepared:&crate::session_preflight::Prepared,session_id:&str,workcell:&Path,revision:u64,
    store:&mut Store,manifest:Value,loaded:&[String],role:plugness_ir::tool_exposure::Role,clock:i64,non_network_reads:&[String],
)->Result<(),&'static str>{
    if prepared.host() != "claude" {
        return Err("wrong_host");
    }
    let parsed = crate::manifest_document::Manifest::from_value(&manifest)
        .map_err(|_| "invalid_manifest")?;
    if parsed.profile.host != "claude" {
        return Err("wrong_manifest_host");
    }
    for tool in non_network_reads {
        let metadata = parsed
            .tool_metadata
            .get(tool)
            .ok_or("observation_tool_missing")?;
        if !loaded.contains(tool)
            || metadata.kind != plugness_ir::tool_fence::Kind::Other
            || metadata.effect != plugness_ir::decision::Effect::Read
        {
            return Err("unsafe_cached_observation");
        }
    }
    let session: Name = session_id.parse().map_err(|_| "invalid_session")?;
    Pinned::load(
        prepared.root(),
        prepared.snapshot(),
        prepared.blueprint().as_str(),
        Identity {
            session: session.clone(),
            domain: prepared.domain().clone(),
            role,
            task: Some(prepared.task_id().into()),
        },
    )
    .map_err(|_| "pin_failed")?
    .admit(
        store,
        parsed,
        loaded,
        clock,
        revision,
        Workspace {
            workcell: workcell,
            shared: None,
        },
    )
    .map_err(|_| "admission_failed")?;
    let data = json!({"domain":prepared.domain().as_str(),"session":session_id,"snapshot":prepared.snapshot().as_str(),"manifest":manifest,"loaded":loaded,"non_network_reads":non_network_reads,"role":if role==plugness_ir::tool_exposure::Role::Main{"main"}else{"sub"}});
    let bytes = plugness_ir::canonical::to_vec(&data).map_err(|_| "binding_encoding")?;
    // A session that continues keeps its identity; only what the host loaded
    // is observed again.
    let path = path(&session);
    let known = crate::apply_backup::observe(prepared.root(), &path, 4 * 1024 * 1024)
        .map_err(|_| "binding_write")?;
    if let Some(known) = &known {
        let known = plugness_ir::document::parse_unique_json(known).map_err(|_| "binding_write")?;
        if ["domain", "session", "snapshot", "role"]
            .iter()
            .any(|key| known[key] != data[key])
        {
            return Err("binding_write");
        }
    }
    crate::private_state::write(
        &prepared.root().join(path.as_str()),
        &bytes,
        known.is_some(),
    )
    .map_err(|_| "binding_write")
}
/// Inspects text that came to a running session from a tool or another Agent and
/// gives the text that the model may read instead.
pub(crate) fn inspect_result(
    root: &Path,
    domain: &DomainId,
    session: &Name,
    source: plugness_ir::input_shield::Source<'_>,
    reference: &str,
    text: &str,
    clock: i64,
) -> Result<String, &'static str> {
    let record = crate::session_record::read(root, domain, session).map_err(|_| "session_invalid")?;
    let field = |key: &str| record[key].as_str().ok_or("session_invalid");
    let mut store = Store::open(root, domain, Default::default()).map_err(|_| "store_unavailable")?;
    let parent: Option<String> = store
        .connection
        .query_row(
            "SELECT parent_task_id FROM tasks WHERE domain=?1 AND task_id=?2",
            rusqlite::params![domain.as_str(), field("task_id")?],
            |r| r.get(0),
        )
        .map_err(|_| "store_unavailable")?;
    let pinned = Pinned::load(
        root,
        &field("snapshot_id")?.parse().map_err(|_| "snapshot_invalid")?,
        field("blueprint")?,
        Identity {
            session: session.clone(),
            domain: domain.clone(),
            role: if parent.is_some() {
                plugness_ir::tool_exposure::Role::Sub
            } else {
                plugness_ir::tool_exposure::Role::Main
            },
            task: Some(field("task_id")?.into()),
        },
    )
    .map_err(|_| "pin_failed")?;
    Ok(pinned
        .inspect_external_input(
            &mut store,
            text.as_bytes(),
            source,
            reference,
            "text/plain",
            clock,
            &[],
        )?
        .delivery)
}
pub fn handle(
    root: &Path,
    domain: &DomainId,
    session: &Name,
    event: &str,
    bytes: &[u8],
    clock: i64,
) -> Reply {
    handle_recorded(root, domain, session, event, bytes, clock).0
}
/// Return the exact commit receipt for authenticated daemon callers.
pub(crate) fn handle_recorded(
    root: &Path,
    domain: &DomainId,
    session: &Name,
    event: &str,
    bytes: &[u8],
    clock: i64,
) -> (Reply, Option<claude_hook_runtime::Receipt>) {
    let mut receipt = None;
    let result = (|| -> Result<Reply, &'static str> {
        claude_hook_runtime::parse_payload(bytes)?;
        if !matches!(event,"PreToolUse"|"PostToolUse"|"UserPromptSubmit"|"SessionStart"|"PostCompact"|"Stop"){return Err("unknown_event");}
        let root = plugness_platform::DirectoryBinding::open(root).map_err(|_| "unsafe_root")?;
        let record = crate::session_record::read(root.path(), domain, session)
            .map_err(|_| "session_attach_required")?;
        let raw = crate::apply_backup::observe(root.path(), &path(session), 2 * 1024 * 1024)
            .map_err(|_| "binding_read_failed")?
            .ok_or("hook_binding_missing")?;
        let binding =
            plugness_ir::document::parse_unique_json(&raw).map_err(|_| "invalid_binding")?;
        if binding["domain"] != domain.as_str()
            || binding["session"] != session.as_str()
            || binding["snapshot"] != record["snapshot_id"]
            || record["host"] != "claude"
        {
            return Err("binding_identity_mismatch");
        }
        let snapshot = record["snapshot_id"]
            .as_str()
            .ok_or("snapshot_missing")?
            .parse()
            .map_err(|_| "invalid_snapshot")?;
        if matches!(event,"PreToolUse"|"PostToolUse"|"UserPromptSubmit") { crate::session_snapshot::check_sources(root.path(),&record,&snapshot)?; }
        let task = record["task_id"].as_str().ok_or("task_missing")?;
        let blueprint = record["blueprint"].as_str().ok_or("blueprint_missing")?;
        let pinned_ir=crate::session_snapshot::load_record(root.path(),&record,&snapshot)?;
        let required=plugness_ir::capability::required_levels(&pinned_ir,blueprint).map_err(|_|"snapshot_invalid")?;
        for (component,level) in required {
            if let Some(level)=level {
                let measured=record["fingerprint"]["measured_levels"][component].as_str().and_then(|v|v.parse::<plugness_types::Level>().ok());
                if measured.is_none_or(|observed|observed<level){return Err("enforcement_below_required");}
            }
        }
        let workcell = Path::new(
            record["workcell"]["path"]
                .as_str()
                .ok_or("workcell_missing")?,
        );
        let revision = record["live_revision_at_start"]
            .as_u64()
            .ok_or("revision_missing")?;
        let role = match binding["role"].as_str() {
            Some("main") => plugness_ir::tool_exposure::Role::Main,
            Some("sub") => plugness_ir::tool_exposure::Role::Sub,
            _ => return Err("invalid_role"),
        };
        let mut store = Store::open(
            root.path(),
            domain,
            crate::sqlite_store::Options {
                busy_timeout: std::time::Duration::from_millis(500),
            },
        )
        .map_err(|_| "ledger_unavailable")?;
        let state = store
            .session_task(domain, task)
            .map_err(|_| "task_missing")?;
        // Claude may ask about another call while a person decides about the first.
        if state.state != "running"
            && !(state.state == "waiting" && state.reason.as_deref() == Some("approval"))
        {
            return Err("task_not_running");
        }
        if state.lease_expires.is_some_and(|expires| expires <= clock) {
            return Err("lease_lost");
        }
        use rusqlite::OptionalExtension;
        let attempt:Option<String>=store.connection.query_row("SELECT attempt_id FROM attempts WHERE domain=?1 AND task_id=?2 AND session_id=?3 AND ended IS NULL",rusqlite::params![domain.as_str(),task,session.as_str()],|r|r.get(0)).optional().map_err(|_|"attempt_unavailable")?;
        let attempt = attempt.ok_or("session_not_active")?;
        let manifest = crate::manifest_document::Manifest::from_value(&binding["manifest"])
            .map_err(|_| "invalid_manifest")?;
        // A compiled driver records the actual host ID after observing init.
        // Map it to the core session only after exact protected-binding match.
        let normalized_bytes;
        let bytes=if let Some(host_session)=binding["host_session_id"].as_str(){
            let pointer=manifest.payload_fields.get(event).and_then(|fields|fields.get("session_id")).ok_or("manifest_event_unverified")?;
            let mut payload=claude_hook_runtime::parse_payload(bytes)?;
            if payload.pointer(pointer).and_then(Value::as_str)!=Some(host_session){return Err("hook_session_mismatch");}
            *payload.pointer_mut(pointer).ok_or("hook_payload_field_missing")?=json!(session.as_str());
            normalized_bytes=serde_json::to_vec(&payload).map_err(|_|"malformed_hook_json")?;&normalized_bytes
        }else{bytes};
        if matches!(event, "UserPromptSubmit" | "SessionStart" | "PostCompact") {
            let payload = plugness_ir::document::parse_unique_json(bytes)
                .map_err(|_| "malformed_hook_json")?;
            let pointer = manifest
                .payload_fields
                .get(event)
                .and_then(|f| f.get("session_id"))
                .ok_or("manifest_event_unverified")?;
            if payload.pointer(pointer).and_then(Value::as_str) != Some(session.as_str()) {
                return Err("hook_session_mismatch");
            }
            let pinned = Pinned::load(
                root.path(),
                &snapshot,
                blueprint,
                Identity {
                    session: session.clone(),
                    domain: domain.clone(),
                    role,
                    task: Some(task.into()),
                },
            )
            .map_err(|_| "pin_failed")?;
            if event == "UserPromptSubmit" {
                crate::context_directive::require_read(root.path(),domain,session)?;
                let prompt =
                    crate::claude_hook_events::field(&manifest, event, &payload, "prompt")?
                        .as_str()
                        .ok_or("invalid_prompt")?;
                let view = pinned
                    .read_turn_configuration()
                    .map_err(|_| "live_read_failed")?;
                let rendered = view.render_input(prompt).map_err(|_| "invalid_prompt")?;
                let checked = pinned.inspect_external_input(
                    &mut store,
                    rendered.input().as_bytes(),
                    plugness_ir::input_shield::Source::User,
                    "user-prompt",
                    "text/plain",
                    clock,
                    &[],
                )?;
                if checked.blocked {
                    return Ok(crate::claude_hook_events::block("input_shield_block"));
                }
            }
            let view = pinned
                .read_turn_configuration()
                .map_err(|_| "live_read_failed")?;
            if view.controls().stop || view.controls().pause {
                return Err("session_stopped_or_paused");
            }
            let brief_path: ProjectPath =
                format!(".plugness/state/sessions/{}/brief.md", session.as_str())
                    .parse()
                    .unwrap();
            let brief = crate::apply_backup::observe(root.path(), &brief_path, 1024 * 1024)
                .map_err(|_| "brief_read_failed")?
                .ok_or("brief_missing")?;
            if plugness_ir::canonical::sha256_hex(&brief)
                != record["brief_sha256"]
                    .as_str()
                    .ok_or("brief_hash_missing")?
            {
                return Err("brief_changed");
            }
            let brief = std::str::from_utf8(&brief).map_err(|_| "brief_encoding")?;
            let steering = view
                .controls()
                .steer
                .iter()
                .map(|d| crate::working_context::Steering {
                    id: &d.id,
                    revision: d.rev,
                    source: "operator",
                    text: &d.text,
                })
                .collect::<Vec<_>>();
            let summary = store
                .session_context(domain, task, &attempt, session.as_str())
                .map_err(|_| "context_read_failed")?;
            let injection_id = format!("reinject-{clock}");
            let block = crate::working_context::build(
                brief,
                &crate::working_context::TaskSummary {
                    task_id: task,
                    state: &summary.task.state,
                    reason: summary.task.reason.as_deref(),
                    contract_version: summary.task.contract_version,
                    attempt_count: summary.task.attempt_count,
                    attempt_id: Some(&attempt),
                    parent_task_id: summary.parent.as_deref(),
                    last_check_result: &summary.check,
                    artifact_keys: &summary.artifacts,
                    handoff: None,
                    delegated: &crate::task_turns::delegated(&store, domain, task)
                        .map_err(|_| "context_read_failed")?
                        .iter()
                        .map(crate::task_turns::Delegated::summary)
                        .collect::<Vec<_>>(),
                },
                &steering,
                view.revision(),
                &injection_id,
            )
            .map_err(|_| "context_build_failed")?;
            let token = crate::working_context::prepare_injection(
                &mut store,
                domain,
                plugness_ir::trail_record::Event {
                    kind: "host_event".into(),
                    time: clock,
                    session: Some(session.as_str().into()),
                    task: Some(task.into()),
                    attempt: Some(attempt),
                    actor: "plugness".into(),
                    live_revision: view.revision(),
                    payload: json!({}),
                },
                block,
                &injection_id,
                view.revision(),
            )
            .map_err(|_| "context_audit_failed")?;
            // CLI return is only a delivery attempt. Do not claim a confirmed
            // host injection revision without an acknowledgement mechanism.
            return Ok(Reply {
                value: json!({"hookSpecificOutput":{"hookEventName":event,"additionalContext":token.block()}}),
                exit_code: 0,
            });
        }
        if event == "PostToolUse" {
            let pinned = Pinned::load(
                root.path(),
                &snapshot,
                blueprint,
                Identity {
                    session: session.clone(),
                    domain: domain.clone(),
                    role,
                    task: Some(task.into()),
                },
            )
            .map_err(|_| "pin_failed")?;
            let view = pinned
                .read_turn_configuration()
                .map_err(|_| "live_read_failed")?;
            let context = crate::decision_record::Context {
                domain: domain.clone(),
                session: session.as_str().into(),
                task: Some(task.into()),
                attempt: Some(attempt),
                role: binding["role"].as_str().unwrap().into(),
                host: "claude".into(),
                phase: "post_tool".into(),
                tool: String::new(),
                tool_input: Value::Null,
                snapshot_id: snapshot,
                extension_results: json!([]),
            };
            let project=pinned_ir["resources"].as_array().and_then(|rows|rows.iter().find(|r|r["kind"]=="Project")).ok_or("project_missing")?;
            let payload_mode=crate::trail_store::retention_storage(&project["spec"])?;
            let observed=crate::claude_hook_events::post_tool(
                &manifest,
                &mut store,
                &context,
                bytes,
                view.revision(),
                clock,
                payload_mode,
            );
            if let Err(reason)=observed {
                // Only the observation audit may fail open. Malformed input and
                // Input Shield failures remain security failures.
                if reason!="post_tool_audit_failed"{return Err(reason);}
                let fail_open=pinned_ir["resources"].as_array().and_then(|r|r.iter().find(|r|r["kind"]=="Project")).and_then(|r|r.pointer("/spec/hooks/observe_fail_open")).and_then(Value::as_bool).unwrap_or(false);
                let _=store.append_masked_event(domain,&plugness_ir::trail_record::Event{kind:"host_event".into(),time:clock,session:Some(session.as_str().into()),task:Some(task.into()),attempt:context.attempt.clone(),actor:"plugness".into(),live_revision:view.revision(),payload:json!({"event":"hook_observe_failed","reason":reason,"fail_open":fail_open})});
                return Ok(if fail_open {Reply{value:json!({}),exit_code:0}}else{crate::claude_hook_events::block("hook_observe_failed")});
            }
            let payload =
                crate::claude_hook_events::payload(&manifest, event, session.as_str(), bytes)?;
            let tool = crate::claude_hook_events::field(&manifest, event, &payload, "tool_name")?
                .as_str()
                .ok_or("invalid_tool_name")?;
            let response =
                crate::claude_hook_events::field(&manifest, event, &payload, "tool_response")?;
            let body = serde_json::to_vec(response).map_err(|_| "invalid_tool_response")?;
            let checked = pinned.inspect_external_input(
                &mut store,
                &body,
                plugness_ir::input_shield::Source::Tool(tool),
                "tool-result",
                "application/json",
                clock,
                &[],
            )?;
            // Additional context marks the observation; host result replacement
            // remains a measured capability, never inferred from hook success.
            return Ok(Reply {
                value: json!({"hookSpecificOutput":{"hookEventName":event,"additionalContext":checked.delivery}}),
                exit_code: 0,
            });
        }
        if event == "Stop" {
            return Ok(crate::claude_hook_events::block(
                "session_finish_handler_required",
            ));
        }
        if event != "PreToolUse" {
            return Err("hook_event_requires_runtime_handler");
        }
        let loaded = binding["loaded"]
            .as_array()
            .ok_or("inventory_missing")?
            .iter()
            .map(|t| t.as_str().map(str::to_owned).ok_or("invalid_inventory"))
            .collect::<Result<Vec<_>, _>>()?;
        let admitted = Pinned::load(
            root.path(),
            &snapshot,
            blueprint,
            Identity {
                session: session.clone(),
                domain: domain.clone(),
                role,
                task: Some(task.into()),
            },
        )
        .map_err(|_| "pin_failed")?
        .admit(
            &mut store,
            crate::manifest_document::Manifest::from_value(&binding["manifest"])
                .map_err(|_| "invalid_manifest")?,
            &loaded,
            clock,
            revision,
            Workspace {
                workcell,
                shared: None,
            },
        )
        .map_err(|_| "inventory_admission_failed")?;
        let context = crate::decision_record::Context {
            domain: domain.clone(),
            session: session.as_str().into(),
            task: Some(task.into()),
            attempt: Some(attempt),
            role: binding["role"].as_str().unwrap().into(),
            host: "claude".into(),
            phase: "pre_tool".into(),
            tool: String::new(),
            tool_input: Value::Null,
            snapshot_id: snapshot,
            extension_results: json!([]),
        };
        let payload =
            plugness_ir::document::parse_unique_json(bytes).map_err(|_| "malformed_hook_json")?;
        let tool_pointer = manifest
            .payload_fields
            .get("PreToolUse")
            .and_then(|m| m.get("tool_name"))
            .ok_or("manifest_payload_field_missing")?;
        let tool = payload
            .pointer(tool_pointer)
            .and_then(Value::as_str)
            .ok_or("invalid_tool_name")?;
        let known_read = binding["non_network_reads"]
            .as_array()
            .is_some_and(|names| names.iter().any(|v| v.as_str() == Some(tool)))
            && manifest.tool_metadata.get(tool).is_some_and(|m| {
                m.kind == plugness_ir::tool_fence::Kind::Other
                    && m.effect == plugness_ir::decision::Effect::Read
            });
        let input_pointer=manifest.payload_fields.get("PreToolUse").and_then(|fields|fields.get("tool_input")).ok_or("manifest_payload_field_missing")?;
        let input=payload.pointer(input_pointer).ok_or("hook_payload_field_missing")?;
        let runtime=crate::hook_invocation::observe(root.path(),&context.snapshot_id,session,tool,input,workcell)?.unwrap_or(crate::fence_host_inputs::Runtime{
            network:if known_read{plugness_ir::tool_fence::Network::None}else{plugness_ir::tool_fence::Network::Unknown},
            exec_filesystem_enforced:false,exec_network_enforced:false,
        });
        let (reply, committed) = claude_hook_runtime::pre_tool_recorded(
            &admitted,
            &manifest,
            &mut store,
            &crate::pinned_decision::HostEnvironment {
                cwd: workcell,
                shield_flag: false,
            },
            context,
            bytes,
            runtime,
            clock,
            &[],
        );
        receipt = committed;
        Ok(reply)
    })();
    (result.unwrap_or_else(claude_hook_runtime::deny), receipt)
}
