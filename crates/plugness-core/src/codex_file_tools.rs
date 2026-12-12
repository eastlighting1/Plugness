//! Core-owned dynamic file tools. No shell, arbitrary absolute path, or host
//! approval fallback. This executor does not establish host admission.
use crate::{decision_entry::Recorded, decision_record::Context,
    decision_runtime::{Call, RecordedOutcome}, pinned_decision::{Admitted, HostEnvironment},
    sqlite_store::Store};
use plugness_platform::DirectoryBinding;
use serde_json::{Value, json};
use std::{io::Read, path::Path};

const MAX_BYTES: usize = 1024 * 1024;

struct Operation<'a> { path: &'a str, patch: Option<(&'a str, &'a str, &'a str)> }
impl<'a> Operation<'a> {
    fn parse(tool: &str, arguments: &'a Value) -> Result<Self, &'static str> {
        let object = arguments.as_object().ok_or("file_tool_arguments")?;
        let allowed: &[&str] = match tool {
            "Read" => &["path"],
            "apply_patch" => &["path", "expected_sha256", "old_text", "new_text"],
            _ => return Err("file_tool_unsupported"),
        };
        if object.len() != allowed.len() || object.keys().any(|k| !allowed.contains(&k.as_str())) {
            return Err("file_tool_arguments");
        }
        let path = arguments["path"].as_str().ok_or("file_tool_path")?;
        let _: plugness_types::ProjectPath = path.parse().map_err(|_| "file_tool_path")?;
        if path.len() > 4096 || path.split('/').any(|part| part.eq_ignore_ascii_case(".git") || part.eq_ignore_ascii_case(".plugness")) {
            return Err("file_tool_path");
        }
        let patch = if tool == "apply_patch" {
            let hash = arguments["expected_sha256"].as_str().ok_or("file_tool_hash")?;
            let _: plugness_types::Sha256 = hash.parse().map_err(|_| "file_tool_hash")?;
            let old = arguments["old_text"].as_str().filter(|s| !s.is_empty() && s.len() <= MAX_BYTES).ok_or("file_tool_old_text")?;
            let new = arguments["new_text"].as_str().filter(|s| s.len() <= MAX_BYTES).ok_or("file_tool_new_text")?;
            Some((hash, old, new))
        } else { None };
        Ok(Self { path, patch })
    }
}

/// Function schemas are explicit: apply_patch performs one unique exact text
/// replacement in one existing UTF-8 file, conditioned on its SHA-256.
pub fn definitions() -> Value {
    json!([
        {"type":"function","name":"Read","description":"Read a UTF-8 file within the current Workcell. Returns content and SHA-256.","inputSchema":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}},
        {"type":"function","name":"apply_patch","description":"Replace one uniquely matching nonempty text in one existing Workcell file. Supply the SHA-256 returned by Read; stale or ambiguous edits fail. This is structured text replacement, not a shell or unified-diff parser.","inputSchema":{"type":"object","properties":{"path":{"type":"string"},"expected_sha256":{"type":"string"},"old_text":{"type":"string"},"new_text":{"type":"string"}},"required":["path","expected_sha256","old_text","new_text"],"additionalProperties":false}}
    ])
}

pub fn execute(admitted: &Admitted, store: &mut Store, context: &Context,
    tool: &str, arguments: &Value, clock: i64) -> Result<Value, &'static str> {
    if !admitted.matches_event_context(context) { return Err("file_tool_identity"); }
    let operation = Operation::parse(tool, arguments)?;
    let expected_effect = if operation.patch.is_some() { plugness_ir::decision::Effect::Write }
        else { plugness_ir::decision::Effect::Read };
    let manifest = admitted.manifest();
    if manifest.tool_metadata.get(tool).is_none_or(|metadata|
        metadata.kind != plugness_ir::tool_fence::Kind::Other || metadata.effect != expected_effect) {
        return Err("file_tool_manifest_contract");
    }
    if !matches!(manifest.extractors.extract(tool, plugness_ir::input_extractors::Matcher::Path, arguments),
        plugness_ir::input_extractors::Extraction::Known(plugness_ir::input_extractors::Extracted::Path(ref path))
            if path == operation.path) {
        return Err("file_tool_manifest_contract");
    }
    let mut context = context.clone();
    context.tool = tool.into();
    context.phase = "pre_tool".into();
    context.tool_input = arguments.clone();
    let call = Call { context: &context, target: None, chain: &[],
        runtime: crate::fence_host_inputs::Runtime { network: plugness_ir::tool_fence::Network::None,
            exec_filesystem_enforced: false, exec_network_enforced: false },
        extensions: &[], round: plugness_ir::decision::ExtensionRound::First, clock };
    let recorded = admitted.record(store, &HostEnvironment { cwd: admitted.workcell(), shield_flag: false },
        &call, &[], admitted.decision_payload_storage()?)?;
    // Ask, extension/recovery-needed, denial and audit failure execute nothing.
    let (decision_seq, revision) = match recorded {
        Recorded::Decision(RecordedOutcome::Final(decision))
            if decision.decision.decision == plugness_ir::decision::Level::Allow && decision.diagnostic.is_none() =>
                (decision.seq.ok_or("file_tool_not_permitted")?, decision.decision.live_revision),
        _ => return Err("file_tool_not_permitted"),
    };
    let key = format!("codex-file:{}:{decision_seq}", context.session);
    let mut result = perform_with_intent(admitted.workcell(), &operation, || {
        write_event(store, &context, "write_intent", revision, clock,
            json!({"idempotency_key":key,"tool":tool,"input_digest":plugness_ir::canonical::hash(arguments).map_err(|_| "file_tool_arguments")?}))
    })?;
    if operation.patch.is_some() {
        // If publication or this commit fails, the intent stays unresolved.
        // Recovery must reconcile the file before any retry; never infer success.
        write_event(store, &context, "write_result", revision, clock,
            json!({"idempotency_key":key,"tool":tool,"outcome":"success","output_digest":plugness_ir::canonical::hash(&result).map_err(|_| "file_tool_result")?}))?;
    }
    if let Some(content) = result.get("content").and_then(Value::as_str) {
        let inspected = admitted.pinned().inspect_external_input(store, content.as_bytes(),
            plugness_ir::input_shield::Source::Tool(tool), operation.path, "text/plain", clock, &[])?;
        result["content"] = json!(inspected.delivery);
    }
    Ok(result)
}

fn write_event(store: &mut Store, context: &Context, kind: &str, revision: u64,
    clock: i64, payload: Value) -> Result<(), &'static str> {
    store.append_masked_event(&context.domain, &plugness_ir::trail_record::Event {
        kind: kind.into(), time: clock, session: Some(context.session.clone()),
        task: context.task.clone(), attempt: context.attempt.clone(), actor: "plugness".into(),
        live_revision: revision, payload,
    }).map_err(|_| "file_tool_audit")?;
    Ok(())
}

#[cfg(test)]
fn perform(root: &Path, operation: &Operation<'_>) -> Result<Value, &'static str> {
    perform_with_intent(root, operation, || Ok(()))
}
fn perform_with_intent(root: &Path, operation: &Operation<'_>, before_write: impl FnOnce() -> Result<(), &'static str>) -> Result<Value, &'static str> {
    let mut parts: Vec<_> = operation.path.split('/').collect();
    let name = parts.pop().ok_or("file_tool_path")?;
    let mut parent = DirectoryBinding::open(root).map_err(|_| "file_tool_root")?;
    for part in parts { parent = parent.open_source_directory(part).map_err(|_| "file_tool_parent")?; }
    let file = parent.open_source_file(name).map_err(|_| "file_tool_open")?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|_| "file_tool_read")?;
    if bytes.len() > MAX_BYTES { return Err("file_tool_size"); }
    let hash = plugness_ir::canonical::sha256_hex(&bytes);
    let text = std::str::from_utf8(&bytes).map_err(|_| "file_tool_utf8")?;
    let Some((expected, old, new)) = operation.patch else {
        return Ok(json!({"path":operation.path,"sha256":hash,"content":text}));
    };
    if hash != expected { return Err("file_tool_stale"); }
    if text.match_indices(old).count() != 1 { return Err("file_tool_ambiguous_patch"); }
    let updated = text.replacen(old, new, 1);
    if updated.len() > MAX_BYTES { return Err("file_tool_size"); }
    // Parent binding rejects links and pins ancestry. Atomic replacement does
    // not promise isolation against a same-user privileged concurrent writer.
    before_write()?;
    crate::atomic_file::replace(&parent.path().join(name), updated.as_bytes()).map_err(|_| "file_tool_publish")?;
    Ok(json!({"path":operation.path,"sha256":plugness_ir::canonical::sha256_hex(updated.as_bytes()),"changed":updated != text}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_policy_decision_precedes_file_effect_and_audit_failure_blocks() {
        use crate::{manifest_document::Manifest, pinned_decision::{Pinned, Identity, Workspace},
            snapshot_publication::{self, Artifacts}, sqlite_store::Options};
        use plugness_ir::{document, snapshot, tool_exposure::{Role, Session}, tool_port::Port};
        use std::collections::BTreeMap;
        for (policy, fence, effect) in [("allow", "workcell", "write"), ("deny", "workcell", "write"), ("ask", "workcell", "write"), ("allow", "read_only", "write"), ("allow", "read_only", "read")] {
            let root = std::env::temp_dir().join(format!("plugness-dynamic-policy-{}-{policy}-{fence}-{effect}", std::process::id()));
            std::fs::create_dir(&root).unwrap();
            struct Cleanup(std::path::PathBuf);
            impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
            let _cleanup = Cleanup(root.clone());
            let blueprint = json!({"instructions":"Synthetic test","tools":["Read","apply_patch"],"domains":["default"],"policy":["base"],"shield":[],"fence":{"fs":fence,"shell":"off"}});
            let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
                {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":5}}}},
                {"kind":"Blueprint","name":"main","spec":blueprint},
                {"kind":"Policy","name":"base","spec":{"rules":[{"id":"read","tool":"Read","decide":"allow"},{"id":"patch","tool":"apply_patch","decide":policy}]}}
            ]});
            let normalized = document::normalize_direct_ir(&input, &"config.json".parse().unwrap()).unwrap();
            let artifacts = Artifacts::from_candidate(snapshot::candidate(&normalized.value).unwrap(), &BTreeMap::new()).unwrap();
            snapshot_publication::publish(&root, &artifacts).unwrap();
            let domain = "default".parse().unwrap();
            let mut store = Store::open(&root, &domain, Options::default()).unwrap();
            let manifest = Manifest::from_value(&json!({"formatVersion":1,"profile":{"host":"codex","manifest_version":"synthetic","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read","apply_patch"],"instruction_limit":4096},
                "input_extractors":[{"tool":"Read","matcher":"path","pointer":"/path","format":"path"},{"tool":"apply_patch","matcher":"path","pointer":"/path","format":"path"}],
                "tool_metadata":{"Read":{"kind":"other","effect":"read"},"apply_patch":{"kind":"other","effect":effect}},"payload_fields":{},"controlled_options":[]})).unwrap();
            let port = Port::compile(&json!({}), &blueprint, Session {role:Role::Main,task_bound:false}).unwrap();
            let admitted = Pinned::load(&root, artifacts.digest(), "main", Identity {session:"test".parse().unwrap(),domain:domain.clone(),role:Role::Main,task:None}).unwrap()
                .admit(&mut store,manifest,&port.tools().iter().cloned().collect::<Vec<_>>(),1,0,Workspace{workcell:&root,shared:None}).unwrap();
            let context = Context {domain, session:"test".into(),task:None,attempt:None,role:"main".into(),host:"codex".into(),phase:"pre_tool".into(),tool:"Read".into(),tool_input:json!({}),snapshot_id:artifacts.digest().clone(),extension_results:json!([])};
            std::fs::write(root.join("file.txt"), "before").unwrap();
            let read = execute(&admitted,&mut store,&context,"Read",&json!({"path":"file.txt"}),2).unwrap();
            let patch = json!({"path":"file.txt","expected_sha256":read["sha256"],"old_text":"before","new_text":"after"});
            let result = execute(&admitted,&mut store,&context,"apply_patch",&patch,3);
            assert_eq!(result.is_ok(), policy == "allow" && fence == "workcell", "{policy}/{fence}: {result:?}");
            assert_eq!(std::fs::read_to_string(root.join("file.txt")).unwrap(), if policy == "allow" && fence == "workcell" {"after"} else {"before"});
            store.connection.execute_batch("CREATE TRIGGER deny_dynamic_audit BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'synthetic audit failure'); END;").unwrap();
            assert!(execute(&admitted,&mut store,&context,"Read",&json!({"path":"file.txt"}),4).is_err());
        }
    }
    #[test]
    fn arguments_reject_escape_hidden_state_and_unknown_fields() {
        for path in ["../outside", "/absolute", "C:/outside", ".git/config", "src/.PLUGNESS/token"] {
            assert!(Operation::parse("Read", &json!({"path":path})).is_err());
        }
        assert!(Operation::parse("Read", &json!({"path":"src/file", "shell":"echo"})).is_err());
        assert!(Operation::parse("exec_command", &json!({"path":"src/file"})).is_err());
    }
    #[test]
    fn bounded_file_edit_rejects_stale_and_ambiguous_changes_without_mutation() {
        let root = std::env::temp_dir().join(format!("plugness-dynamic-file-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
        let _cleanup = Cleanup(root.clone());
        std::fs::write(root.join("file.txt"), "one two one").unwrap();
        let read = json!({"path":"file.txt"});
        let value = perform(&root, &Operation::parse("Read", &read).unwrap()).unwrap();
        let mut patch = json!({"path":"file.txt", "expected_sha256":value["sha256"], "old_text":"one", "new_text":"done"});
        assert_eq!(perform(&root, &Operation::parse("apply_patch", &patch).unwrap()), Err("file_tool_ambiguous_patch"));
        patch["old_text"] = json!("two");
        assert!(perform(&root, &Operation::parse("apply_patch", &patch).unwrap()).is_ok());
        assert_eq!(std::fs::read_to_string(root.join("file.txt")).unwrap(), "one done one");
        assert_eq!(perform(&root, &Operation::parse("apply_patch", &patch).unwrap()), Err("file_tool_stale"));
        assert_eq!(std::fs::read_to_string(root.join("file.txt")).unwrap(), "one done one");
    }
}
