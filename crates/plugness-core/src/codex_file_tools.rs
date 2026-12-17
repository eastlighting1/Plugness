//! Core-owned file tools. No shell, arbitrary absolute path, or host approval
//! fallback. This executor does not establish host admission.
use crate::{decision_record::Context, pinned_decision::Admitted, service_agent_gate as gate,
    sqlite_store::Store};
use plugness_platform::DirectoryBinding;
use serde_json::{Value, json};
use std::{io::Read, path::Path};

const MAX_BYTES: usize = 1024 * 1024;
/// What one search returns at most. The answer says when it was cut.
const MAX_FOUND: usize = 500;
const MAX_SEARCHED: usize = 20_000;
pub(crate) const TOOLS: [&str; 6] = ["Read", "Write", "Edit", "apply_patch", "Grep", "Glob"];

enum Operation<'a> {
    Read { path: &'a str },
    Replace { path: &'a str, hash: Option<&'a str>, old: &'a str, new: &'a str, all: bool },
    Write { path: &'a str, hash: Option<&'a str>, content: &'a str },
    Search { path: Option<&'a str>, files: Option<&'a str>, pattern: Option<plugness_ir::text_search::Pattern> },
}
fn checked_path(path: &str) -> Result<&str, &'static str> {
    let _: plugness_types::ProjectPath = path.parse().map_err(|_| "file_tool_path")?;
    if path.len() > 4096 || path.split('/').any(|part| part.eq_ignore_ascii_case(".git") || part.eq_ignore_ascii_case(".plugness")) {
        return Err("file_tool_path");
    }
    Ok(path)
}
impl<'a> Operation<'a> {
    fn parse(tool: &str, arguments: &'a Value) -> Result<Self, &'static str> {
        let object = arguments.as_object().ok_or("file_tool_arguments")?;
        let (required, optional): (&[&str], &[&str]) = match tool {
            "Read" => (&["path"], &[]),
            "apply_patch" => (&["path", "expected_sha256", "old_text", "new_text"], &[]),
            "Edit" => (&["path", "old_text", "new_text"], &["expected_sha256", "replace_all"]),
            "Write" => (&["path", "content"], &["expected_sha256"]),
            "Grep" => (&["pattern"], &["path", "glob", "ignore_case"]),
            "Glob" => (&["pattern"], &["path"]),
            _ => return Err("file_tool_unsupported"),
        };
        if required.iter().any(|key| !object.contains_key(*key))
            || object.keys().any(|key| !required.contains(&key.as_str()) && !optional.contains(&key.as_str())) {
            return Err("file_tool_arguments");
        }
        // Some models send null for a value that they leave out.
        let text = |key: &str| match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => value.as_str().map(Some).ok_or("file_tool_arguments"),
        };
        let flag = |key: &str| match object.get(key) {
            None | Some(Value::Null) => Ok(false),
            Some(value) => value.as_bool().ok_or("file_tool_arguments"),
        };
        let path = text("path")?.map(checked_path).transpose()?;
        let hash = text("expected_sha256")?;
        if let Some(hash) = hash {
            let _: plugness_types::Sha256 = hash.parse().map_err(|_| "file_tool_hash")?;
        }
        Ok(match tool {
            "Read" => Self::Read { path: path.ok_or("file_tool_path")? },
            "apply_patch" | "Edit" => Self::Replace {
                path: path.ok_or("file_tool_path")?,
                hash: if tool == "Edit" { hash } else { Some(hash.ok_or("file_tool_hash")?) },
                old: text("old_text")?.filter(|s| !s.is_empty() && s.len() <= MAX_BYTES).ok_or("file_tool_old_text")?,
                new: text("new_text")?.filter(|s| s.len() <= MAX_BYTES).ok_or("file_tool_new_text")?,
                all: flag("replace_all")?,
            },
            "Write" => Self::Write {
                path: path.ok_or("file_tool_path")?,
                hash,
                content: text("content")?.filter(|s| s.len() <= MAX_BYTES).ok_or("file_tool_size")?,
            },
            "Glob" => Self::Search { path, files: Some(text("pattern")?.filter(|s| !s.is_empty() && s.len() <= 1024).ok_or("file_tool_arguments")?), pattern: None },
            _ => Self::Search { path, files: text("glob")?, pattern: Some(plugness_ir::text_search::Pattern::new(
                text("pattern")?.ok_or("file_tool_arguments")?, flag("ignore_case")?)?) },
        })
    }
    fn writes(&self) -> bool { matches!(self, Self::Replace { .. } | Self::Write { .. }) }
    fn path(&self) -> Option<&'a str> {
        match self {
            Self::Read { path } | Self::Replace { path, .. } | Self::Write { path, .. } => Some(*path),
            Self::Search { .. } => None,
        }
    }
}

/// Function schemas are explicit: apply_patch performs one unique exact text
/// replacement in one existing UTF-8 file, conditioned on its SHA-256.
pub fn definitions() -> Value {
    json!([
        {"type":"function","name":"Read","description":"Read a UTF-8 file within the current Workcell. Returns content and SHA-256.","inputSchema":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}},
        {"type":"function","name":"apply_patch","description":"Replace one uniquely matching nonempty text in one existing Workcell file. Supply the SHA-256 returned by Read; stale or ambiguous edits fail. This is structured text replacement, not a shell or unified-diff parser.","inputSchema":{"type":"object","properties":{"path":{"type":"string"},"expected_sha256":{"type":"string"},"old_text":{"type":"string"},"new_text":{"type":"string"}},"required":["path","expected_sha256","old_text","new_text"],"additionalProperties":false}},
        {"type":"function","name":"Edit","description":"Replace text in one existing Workcell file. old_text must match exactly once unless replace_all is true. When expected_sha256 is given, the edit fails if the file has another content.","inputSchema":{"type":"object","properties":{"path":{"type":"string"},"old_text":{"type":"string"},"new_text":{"type":"string"},"replace_all":{"type":"boolean"},"expected_sha256":{"type":"string"}},"required":["path","old_text","new_text"],"additionalProperties":false}},
        {"type":"function","name":"Write","description":"Create one UTF-8 file in the Workcell with this content. Missing directories are created. To replace an existing file, pass the SHA-256 that Read returned for it as expected_sha256.","inputSchema":{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"},"expected_sha256":{"type":"string"}},"required":["path","content"],"additionalProperties":false}},
        {"type":"function","name":"Grep","description":"Find lines that match a regular expression in the UTF-8 files of the Workcell. path limits the search to one directory or file, and glob to matching file paths, such as src/**/*.py.","inputSchema":{"type":"object","properties":{"pattern":{"type":"string"},"path":{"type":"string"},"glob":{"type":"string"},"ignore_case":{"type":"boolean"}},"required":["pattern"],"additionalProperties":false}},
        {"type":"function","name":"Glob","description":"List the files of the Workcell whose path matches a pattern, such as src/**/*.py. path limits the search to one directory.","inputSchema":{"type":"object","properties":{"pattern":{"type":"string"},"path":{"type":"string"}},"required":["pattern"],"additionalProperties":false}}
    ])
}

pub fn execute(admitted: &Admitted, store: &mut Store, context: &Context,
    tool: &str, arguments: &Value, clock: i64) -> Result<Value, &'static str> {
    execute_while(admitted, store, context, tool, arguments, clock, &|| Ok(()))
}
/// `open` fails once the session ended: an answer that comes late has no effect.
pub(crate) fn execute_while(admitted: &Admitted, store: &mut Store, context: &Context,
    tool: &str, arguments: &Value, clock: i64, open: &dyn Fn() -> Result<(), &'static str>) -> Result<Value, &'static str> {
    if !admitted.matches_event_context(context) { return Err("file_tool_identity"); }
    let operation = Operation::parse(tool, arguments)?;
    let expected_effect = if operation.writes() { plugness_ir::decision::Effect::Write }
        else { plugness_ir::decision::Effect::Read };
    let manifest = admitted.manifest();
    if manifest.tool_metadata.get(tool).is_none_or(|metadata|
        metadata.kind != plugness_ir::tool_fence::Kind::Other || metadata.effect != expected_effect) {
        return Err("file_tool_manifest_contract");
    }
    // The decision must be about the same file as the effect.
    if !operation.path().is_none_or(|path| matches!(
        manifest.extractors.extract(tool, plugness_ir::input_extractors::Matcher::Path, arguments),
        plugness_ir::input_extractors::Extraction::Known(plugness_ir::input_extractors::Extracted::Path(ref known))
            if known == path)) {
        return Err("file_tool_manifest_contract");
    }
    // The shared area is outside the Workcell. Decision and effect both use the
    // real file behind the name that the Agent knows.
    let area = admitted.pinned().shared_area()?;
    let named = match &operation { Operation::Search { path, .. } => *path, other => other.path() };
    let shared = area.as_ref().filter(|area| named.is_some_and(|path| area.holds(path)));
    let mut context = context.clone();
    context.tool = tool.into();
    context.phase = "pre_tool".into();
    context.tool_input = arguments.clone();
    if let (Some(area), Some(path)) = (shared, named) {
        context.tool_input["path"] = json!(area.real(path, admitted.workcell()).ok_or("file_tool_path")?);
    }
    let root = shared.map_or(admitted.workcell(), |area| area.project());
    let runtime = crate::fence_host_inputs::Runtime { network: plugness_ir::tool_fence::Network::None,
        exec_filesystem_enforced: false, exec_network_enforced: false };
    let permit = gate::permit(admitted, store, &context, None, &|| open().map(|()| runtime),
        admitted.decision_payload_storage()?, clock, gate::holds())?;
    // A decision with a diagnostic is not complete evidence for a file effect.
    if permit.noted { return Err("policy_denied"); }
    let (clock, revision) = (permit.clock, permit.revision);
    let key = format!("codex-file:{}:{}", context.session, permit.seq);
    let mut result = perform_with_intent(root, &operation, || {
        write_event(store, &context, "write_intent", revision, clock,
            json!({"idempotency_key":key,"tool":tool,"input_digest":plugness_ir::canonical::hash(arguments).map_err(|_| "file_tool_arguments")?}))
    })?;
    if operation.writes() {
        // If publication or this commit fails, the intent stays unresolved.
        // Recovery must reconcile the file before any retry; never infer success.
        write_event(store, &context, "write_result", revision, clock,
            json!({"idempotency_key":key,"tool":tool,"outcome":"success","output_digest":plugness_ir::canonical::hash(&result).map_err(|_| "file_tool_result")?}))?;
    }
    if let Some(content) = result.get("content").and_then(Value::as_str) {
        let inspected = admitted.pinned().inspect_external_input(store, content.as_bytes(),
            plugness_ir::input_shield::Source::Tool(tool), operation.path().unwrap_or("workcell"), "text/plain", clock, &[])?;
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

/// Digest of one existing file under the same path rules as a Read.
pub(crate) fn digest(root: &Path, path: &str) -> Result<String, &'static str> {
    let arguments = json!({"path": path});
    let read = perform_with_intent(root, &Operation::parse("Read", &arguments)?, || Ok(()))?;
    Ok(read["sha256"].as_str().ok_or("file_tool_hash")?.into())
}
#[cfg(test)]
fn perform(root: &Path, operation: &Operation<'_>) -> Result<Value, &'static str> {
    perform_with_intent(root, operation, || Ok(()))
}
fn perform_with_intent(root: &Path, operation: &Operation<'_>, before_write: impl FnOnce() -> Result<(), &'static str>) -> Result<Value, &'static str> {
    let path = match operation {
        Operation::Search { path, files, pattern } => return search(root, *path, *files, pattern.as_ref()),
        other => other.path().ok_or("file_tool_path")?,
    };
    let mut parts: Vec<_> = path.split('/').collect();
    let name = parts.pop().ok_or("file_tool_path")?;
    let mut parent = DirectoryBinding::open(root).map_err(|_| "file_tool_root")?;
    let mut missing = None;
    for (index, part) in parts.iter().enumerate() {
        if matches!(operation, Operation::Write { .. })
            && matches!(std::fs::symlink_metadata(parent.path().join(part)), Err(ref e) if e.kind() == std::io::ErrorKind::NotFound) {
            missing = Some(index);
            break;
        }
        parent = parent.open_source_directory(part).map_err(|_| "file_tool_parent")?;
    }
    if let Operation::Write { hash, content, .. } = operation {
        let exists = missing.is_none() && std::fs::symlink_metadata(parent.path().join(name)).is_ok();
        match (exists, hash) {
            (true, None) => return Err("file_tool_exists"),
            (false, Some(_)) => return Err("file_tool_stale"),
            (true, Some(hash)) => {
                let (current, _) = current(&parent, name)?;
                if current != **hash { return Err("file_tool_stale"); }
            }
            (false, None) => (),
        }
        before_write()?;
        for part in missing.map(|index| &parts[index..]).unwrap_or_default() {
            match std::fs::create_dir(parent.path().join(part)) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(_) => return Err("file_tool_publish"),
            }
            parent = parent.open_source_directory(part).map_err(|_| "file_tool_publish")?;
        }
        crate::atomic_file::replace(&parent.path().join(name), content.as_bytes()).map_err(|_| "file_tool_publish")?;
        return Ok(json!({"path":path,"sha256":plugness_ir::canonical::sha256_hex(content.as_bytes()),"created":!exists}));
    }
    let (hash, text) = current(&parent, name)?;
    let Operation::Replace { hash: expected, old, new, all, .. } = operation else {
        return Ok(json!({"path":path,"sha256":hash,"content":text}));
    };
    if expected.is_some_and(|expected| hash != expected) { return Err("file_tool_stale"); }
    match text.match_indices(old).count() {
        0 => return Err("file_tool_no_match"),
        1 => (),
        _ if *all => (),
        _ => return Err("file_tool_ambiguous_patch"),
    }
    let updated = text.replace(old, new);
    if updated.len() > MAX_BYTES { return Err("file_tool_size"); }
    // Parent binding rejects links and pins ancestry. Atomic replacement does
    // not promise isolation against a same-user privileged concurrent writer.
    before_write()?;
    crate::atomic_file::replace(&parent.path().join(name), updated.as_bytes()).map_err(|_| "file_tool_publish")?;
    Ok(json!({"path":path,"sha256":plugness_ir::canonical::sha256_hex(updated.as_bytes()),"changed":updated != text}))
}
fn current(parent: &DirectoryBinding, name: &str) -> Result<(String, String), &'static str> {
    let file = parent.open_source_file(name).map_err(|_| "file_tool_open")?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|_| "file_tool_read")?;
    if bytes.len() > MAX_BYTES { return Err("file_tool_size"); }
    let hash = plugness_ir::canonical::sha256_hex(&bytes);
    Ok((hash, String::from_utf8(bytes).map_err(|_| "file_tool_utf8")?))
}
/// Visits ordinary files only: a link could lead out of the Workcell.
fn search(root: &Path, below: Option<&str>, files: Option<&str>,
    pattern: Option<&plugness_ir::text_search::Pattern>) -> Result<Value, &'static str> {
    let glob = |path: &str| files.is_none_or(|glob| {
        // A name without a directory means that file name anywhere.
        let name = path.rsplit('/').next().unwrap_or(path);
        plugness_ir::policy_condition::glob_match(glob, path)
            || !glob.contains('/') && plugness_ir::policy_condition::glob_match(glob, name)
            || glob.strip_prefix("**/").is_some_and(|rest| plugness_ir::policy_condition::glob_match(rest, path))
    });
    let mut start = DirectoryBinding::open(root).map_err(|_| "file_tool_root")?;
    let mut prefix = String::new();
    let mut only = None;
    for part in below.into_iter().flat_map(|path| path.split('/')) {
        if only.is_some() { return Err("file_tool_parent"); }
        let next = start.path().join(part);
        if std::fs::symlink_metadata(&next).is_ok_and(|m| m.is_file()) {
            only = Some(part.to_owned());
            continue;
        }
        start = start.open_source_directory(part).map_err(|_| "file_tool_parent")?;
        prefix = if prefix.is_empty() { part.into() } else { format!("{prefix}/{part}") };
    }
    let mut pending = vec![(start, prefix)];
    let (mut found, mut visited, mut cut) = (Vec::new(), 0, false);
    'all: while let Some((directory, prefix)) = pending.pop() {
        let mut entries = std::fs::read_dir(directory.path()).map_err(|_| "file_tool_read")?
            .collect::<Result<Vec<_>, _>>().map_err(|_| "file_tool_read")?;
        entries.sort_by_key(|entry| entry.file_name());
        let mut inner = Vec::new();
        for entry in entries {
            visited += 1;
            if visited > MAX_SEARCHED { cut = true; break 'all; }
            let Ok(name) = entry.file_name().into_string() else { continue };
            if only.as_ref().is_some_and(|only| *only != name) || name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case(".plugness") { continue; }
            let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            let kind = entry.file_type().map_err(|_| "file_tool_read")?;
            if kind.is_dir() {
                if let Ok(child) = directory.open_source_directory(&name) { inner.push((child, path)); }
                continue;
            }
            if !kind.is_file() || !glob(&path) { continue; }
            let Some(pattern) = pattern else {
                if found.len() >= MAX_FOUND { cut = true; break 'all; }
                found.push(path);
                continue;
            };
            let Ok((_, text)) = current(&directory, &name) else { continue };
            for (number, line) in text.lines().enumerate().filter(|(_, line)| pattern.matches(line)) {
                if found.len() >= MAX_FOUND { cut = true; break 'all; }
                found.push(format!("{path}:{}:{}", number + 1, line.chars().take(500).collect::<String>()));
            }
        }
        pending.extend(inner.into_iter().rev());
    }
    Ok(json!({"content":found.join("\n"),"count":found.len(),"truncated":cut}))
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
