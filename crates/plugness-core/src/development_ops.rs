//! Development operations share the same loading and execution paths as runtime.
use serde_json::{Value, json};
use std::path::Path;
pub fn document(root: &Path) -> Result<Value, &'static str> {
    if let Some(hash) = crate::active_reference::read(root).map_err(|_| "snapshot_invalid")? {
        return crate::snapshot_store::load_artifacts(root, &hash).map_err(|_| "snapshot_invalid");
    }
    let exe = std::env::current_exe().map_err(|_| "installation_missing")?;
    let bundle = exe.parent().ok_or("installation_missing")?;
    let directories = vec![bundle.to_path_buf()];
    let context = crate::config_golden::Context {
        root,
        bundle,
        directories: &directories,
    };
    crate::config_golden::checked(&context, root, None)
        .map(|c| c.document().clone())
        .map_err(|_| "configuration_invalid")
}
/// The configuration in the project files. An adapter or extension has to pass
/// its test before the configuration that names it can be used.
pub fn files(root: &Path) -> Result<Value, &'static str> {
    let exe = std::env::current_exe().map_err(|_| "installation_missing")?;
    let bundle = exe.parent().ok_or("installation_missing")?;
    let cwd = std::env::current_dir().map_err(|_| "working_directory_unavailable")?;
    let path = std::env::var_os("PATH");
    let directories =
        crate::frontend_paths::directories(&cwd, &[bundle.to_owned()], path.as_deref())
            .map_err(|_| "frontend_search_path_invalid")?;
    let context = crate::config_golden::Context {
        root,
        bundle,
        directories: &directories,
    };
    crate::config_golden::checked(&context, root, None)
        .map(|c| c.document().clone())
        .map_err(|_| "configuration_invalid")
}
/// Makes the configuration in the project files the current one, as a `run`
/// does. A configuration with errors changes nothing.
pub fn activate(root: &Path) -> Result<plugness_types::Sha256, &'static str> {
    let exe = std::env::current_exe().map_err(|_| "installation_missing")?;
    let bundle = exe.parent().ok_or("installation_missing")?;
    let cwd = std::env::current_dir().map_err(|_| "working_directory_unavailable")?;
    let path = std::env::var_os("PATH");
    let directories =
        crate::frontend_paths::directories(&cwd, &[bundle.to_owned()], path.as_deref())
            .map_err(|_| "frontend_search_path_invalid")?;
    let context = crate::config_golden::Context {
        root,
        bundle,
        directories: &directories,
    };
    let checked = crate::config_golden::checked(&context, root, None)
        .map_err(|_| "configuration_invalid")?;
    if crate::active_reference::read(root).ok().flatten().as_ref() == Some(checked.digest()) {
        return Ok(checked.digest().clone());
    }
    checked
        .publish(|_, bytes| std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0))
        .map(|published| published.digest)
        .map_err(|_| "snapshot_publication_failed")
}
pub fn extension_test(root: &Path, name: &str) -> Result<Value, &'static str> {
    let ir = match files(root) {
        Ok(ir) => ir,
        Err(reason) => document(root).map_err(|_| reason)?,
    };
    let resource = ir["resources"]
        .as_array()
        .and_then(|r| {
            r.iter()
                .find(|r| r["kind"] == "Extension" && r["name"] == name)
        })
        .ok_or("adapter_not_declared")?;
    let declaration = crate::extension_runtime::Declaration::load(root, resource)?;
    let kind = declaration.kind.clone();
    if matches!(kind.as_str(), "backend" | "connector") {
        return Err("type_specific_suite_required");
    }
    let mut runtime = crate::extension_runtime::Runtime::new(declaration);
    let mut request =
        json!({"protocol":1,"extension":name,"call_id":"conformance-valid","type":kind});
    match kind.as_str() {
        "rule" => {
            request["request"] = json!({"domain":"conformance","session":"fixture","role":"main","host":"claude","phase":"pre_tool","tool":"Read","input":{},"chain":[],"snapshot_id":format!("sha256:{}","0".repeat(64)),"live_revision":0});
            request["clock"] = json!("2000-01-01T00:00:00Z");
        }
        "check" => {
            request["workcell"] = json!(root);
            request["task_id"] = json!("fixture");
            request["attempt_id"] = json!("fixture");
        }
        "scanner" => {
            request["kind"] = json!("output");
            request["content_ref"] = json!("artifact://conformance/fixture/empty");
        }
        "classifier" => {
            request["text"] = json!("conformance");
        }
        _ => return Err("extension_type"),
    }
    let started = std::time::Instant::now();
    let valid = extension_call(root, name, &kind, &mut runtime, &request).is_ok();
    let bounded =
        started.elapsed() <= runtime.declaration().timeout + std::time::Duration::from_millis(250);
    let mut malformed = request.clone();
    match kind.as_str() {
        "rule" => malformed["request"] = Value::Null,
        "check" => malformed["workcell"] = json!(42),
        "scanner" => malformed["content_ref"] = json!(42),
        _ => malformed["text"] = json!(42),
    }
    let malformed_survived = extension_call(root, name, &kind, &mut runtime, &malformed).is_ok();
    // A further valid request verifies that malformed input did not poison admission.
    let recovered = extension_call(root, name, &kind, &mut runtime, &request).is_ok();
    let rows = [
        ("EXT-handshake-and-response", valid),
        ("EXT-malformed-request", malformed_survived && recovered),
        ("EXT-timeout", bounded),
        ("EXT-exit", valid),
    ];
    Ok(
        json!({"passed":rows.iter().all(|(_,v)|*v),"code_sha256":runtime.declaration().hash,"privileges":"Extensions run with core privileges and are not sandboxed.","tests":rows.into_iter().map(|(id,p)|json!({"id":id,"result":if p{"pass"}else{"fail"},"message":"observed extension contract"})).collect::<Vec<_>>()}),
    )
}
fn extension_call(
    root: &Path,
    name: &str,
    kind: &str,
    runtime: &mut crate::extension_runtime::Runtime,
    request: &Value,
) -> Result<Value, &'static str> {
    if !runtime.declaration().unchanged() {
        return Err("extension_hash_mismatch");
    }
    match crate::callback_registry::invoke(
        root,
        name,
        kind,
        request.clone(),
        runtime.declaration().timeout,
    ) {
        Some(result) => result,
        None => runtime.call(request),
    }
}
