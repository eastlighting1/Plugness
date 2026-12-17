//! Tools that Core serves to a Claude session next to its own services, with the
//! same executor as for Codex. Claude has no `apply_patch`, and its own
//! `WebFetch` shows a page to a model before anything could inspect it.
use crate::{codex_file_tools, pinned_decision::{Identity, Pinned}, sqlite_store::Store};
use plugness_ir::tool_exposure::Role;
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::path::Path;

pub(crate) const NAME: &str = "apply_patch";
pub(crate) const WEB: &str = "WebFetch";
pub(crate) const SERVED: [&str; 2] = [NAME, WEB];
pub(crate) const VIEW: &str = "PLUGNESS_WORKCELL_VIEW";

/// Claude's own Read reports no digest. `expected_sha256` is therefore optional
/// here; the old text must still match exactly once.
pub(crate) fn definition(name: &str) -> Value {
    if name == WEB {
        let mut tool = crate::codex_tools::web_definition();
        tool.as_object_mut().expect("compiled web schema").remove("type");
        return tool;
    }
    let mut tool = codex_file_tools::definitions()
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == NAME))
        .cloned()
        .expect("compiled apply_patch schema");
    let tool = tool.as_object_mut().expect("compiled apply_patch schema");
    tool.remove("type");
    tool.insert("description".into(), json!("Replace one uniquely matching nonempty text in one existing file of the current directory. This is structured text replacement, not a shell or unified-diff parser. old_text must match the file exactly once; include surrounding lines to make it unique. expected_sha256 is optional: when given, the edit fails if the file has another content."));
    tool["inputSchema"]["required"] = json!(["path", "old_text", "new_text"]);
    Value::Object(tool.clone())
}
/// Claude usually names files by absolute path. Only a path below the Workcell
/// has a relative form; everything else is refused by the executor.
pub(crate) fn relative(path: &str, workcell: &Path) -> String {
    let clean = path.replace('\\', "/");
    let root = crate::agent_auth::native_path(workcell).to_string_lossy().replace('\\', "/");
    let root = root.trim_end_matches('/');
    let below = match clean.get(..root.len()) {
        Some(head) if head == root || cfg!(windows) && head.eq_ignore_ascii_case(root) => {
            clean[root.len()..].strip_prefix('/')
        }
        _ => None,
    };
    below.unwrap_or(&clean).trim_start_matches("./").to_owned()
}
pub(crate) fn call(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    record: &Value,
    role: Role,
    name: &str,
    input: &Value,
    clock: i64,
) -> Result<Value, &'static str> {
    let text = |key: &str| record[key].as_str().ok_or("session_invalid");
    if text("host")? != "claude" {
        return Err("not_in_port");
    }
    let session = text("session_id")?;
    let task = text("task_id")?;
    let digest: plugness_types::Sha256 =
        text("snapshot_id")?.parse().map_err(|_| "snapshot_invalid")?;
    let workcell =
        Path::new(record["workcell"]["path"].as_str().ok_or("session_invalid")?);
    let admitted = Pinned::load(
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
    .map_err(|_| "snapshot_invalid")?
    .core_file_projection("claude", workcell, name)?;
    if name == WEB {
        let context = context(domain, record, role, name, input, digest)?;
        let reach = crate::session_network::Reach::of_record(root, domain, record, role)?;
        let proxy = crate::session_network::start_record(root, domain, record, role)?;
        let address = proxy.as_ref().and_then(|proxy| Some(proxy.environment().first()?.1.clone()));
        return crate::codex_tools::Tools::new(
            root.to_owned(), std::sync::Arc::new(admitted), context, reach, address,
        )
        .web(store, input, clock, crate::service_agent_gate::holds());
    }
    let mut input = input.clone();
    let mut path = relative(input["path"].as_str().ok_or("file_tool_path")?, workcell);
    // Claude in a container knows the Workcell under another name, which the
    // owner of the session passes to this server.
    if let Some(view) = std::env::var_os(VIEW) {
        path = relative(&path, Path::new(&view));
    }
    let mut place = workcell;
    let area = admitted.pinned().shared_area()?;
    if let Some(area) = &area {
        if let (Some(_), Some(rest)) = (std::env::var_os(VIEW), path.strip_prefix(crate::shared_area::INSIDE)) {
            path = format!("{}{rest}", relative(&area.directory().to_string_lossy(), area.project()));
        }
        let named = relative(&path, area.project());
        if area.holds(&named) {
            path = named;
            place = area.project();
        }
    }
    input["path"] = json!(path);
    if input.get("expected_sha256").is_none() {
        input["expected_sha256"] = json!(codex_file_tools::digest(place, &path)?);
    }
    let context = context(domain, record, role, NAME, &input, digest)?;
    codex_file_tools::execute(&admitted, store, &context, NAME, &input, clock)
}
fn context(
    domain: &DomainId,
    record: &Value,
    role: Role,
    tool: &str,
    input: &Value,
    digest: plugness_types::Sha256,
) -> Result<crate::decision_record::Context, &'static str> {
    let text = |key: &str| record[key].as_str().ok_or("session_invalid");
    Ok(crate::decision_record::Context {
        domain: domain.clone(),
        session: text("session_id")?.into(),
        task: Some(text("task_id")?.into()),
        attempt: Some(text("attempt_id")?.into()),
        role: match role {
            Role::Main => "main",
            Role::Sub => "sub",
        }
        .into(),
        host: "claude".into(),
        phase: "pre_tool".into(),
        tool: tool.into(),
        tool_input: input.clone(),
        snapshot_id: digest,
        extension_results: json!([]),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_paths_below_the_workcell_become_relative() {
        let root = if cfg!(windows) { r"\\?\C:\w\cell" } else { "/w/cell" };
        let shown = if cfg!(windows) { r"C:\w\cell" } else { "/w/cell" };
        for (path, expected) in [
            (format!("{shown}/src/a.py"), "src/a.py".to_owned()),
            ("./src/a.py".into(), "src/a.py".into()),
            ("src/a.py".into(), "src/a.py".into()),
            (format!("{shown}-other/a.py"), format!("{shown}-other/a.py").replace('\\', "/")),
            ("../a.py".into(), "../a.py".into()),
        ] {
            assert_eq!(relative(&path, Path::new(root)), expected);
        }
    }
    #[test]
    fn the_digest_is_optional_and_nothing_else_changes() {
        let tool = definition(NAME);
        assert_eq!(tool["name"], NAME);
        assert!(tool.get("type").is_none());
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        assert!(tool["inputSchema"]["properties"]["expected_sha256"].is_object());
        assert_eq!(tool["inputSchema"]["required"], json!(["path", "old_text", "new_text"]));
    }
}
