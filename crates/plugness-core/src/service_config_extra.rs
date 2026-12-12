//! Optional configuration operations share the checked frontend and publisher.
use crate::{
    service_api::{failure, ok, protocol, strict, text},
    sqlite_store::Store,
};
use plugness_ir::ipc_wire::RpcError;
use serde_json::{Value, json};
use std::path::Path;
pub fn call(
    root: &Path,
    store: &mut Store,
    domain: &plugness_types::DomainId,
    method: &str,
    p: &Value,
) -> Option<Result<Value, RpcError>> {
    if method == "trail.replay" {
        return Some((|| {
            strict(p, &["session"], &["session"])?;
            Ok(
                crate::trail_replay::run(root, store, domain, text(p, "session")?)
                    .map(ok)
                    .unwrap_or_else(failure),
            )
        })());
    }
    if method == "config.explain" && p.get("code").is_none() {
        return Some(explain(root, store, domain, p));
    }
    if !matches!(
        method,
        "pack.list" | "pack.show" | "pack.eject" | "schema.export" | "fmt" | "migrate" | "init"
    ) {
        return None;
    }
    Some((|| {
        let allowed: &[&str] = match method {
            "pack.list" | "schema.export" => &[],
            "pack.show" | "pack.eject" => &["name", "version"],
            "fmt" => &["files", "check", "confirmed"],
            "migrate" => &["files", "target_version", "write", "confirmed"],
            _ => &["frontend", "preset", "force"],
        };
        strict(
            p,
            allowed,
            if matches!(method, "pack.show" | "pack.eject") {
                &["name"]
            } else {
                &[]
            },
        )?;
        for key in ["frontend", "preset", "target_version", "name"] {
            if p.get(key).is_some_and(|v| !v.is_string()) {
                return Err(protocol(-32602, "invalid_params"));
            }
        }
        if p.get("version").is_some_and(|v| {
            v.as_u64()
                .is_none_or(|n| n == 0 || n > 9_007_199_254_740_991)
        }) {
            return Err(protocol(-32602, "invalid_params"));
        }
        let exe = std::env::current_exe().map_err(|_| protocol(-32603, "installation_missing"))?;
        let bundle = exe
            .parent()
            .ok_or_else(|| protocol(-32603, "installation_missing"))?;
        let directories = vec![bundle.to_path_buf()];
        let lock = bundle.join("frontends.lock");
        let context = crate::config_explain::Frontend {
            project_root: root,
            lock_path: &lock,
            search_directories: &directories,
            core_version: env!("CARGO_PKG_VERSION"),
            limits: Default::default(),
        };
        if method.starts_with("pack.") {
            return Ok(pack(context, method, p).map(ok).unwrap_or_else(failure));
        }
        let flag = |key: &str| -> Result<bool, RpcError> {
            p.get(key)
                .map(|v| {
                    v.as_bool()
                        .ok_or_else(|| protocol(-32602, "invalid_params"))
                })
                .transpose()
                .map(|v| v.unwrap_or(false))
        };
        let files = || -> Result<Vec<String>, RpcError> {
            p.get("files")
                .map(|v| {
                    v.as_array()
                        .ok_or_else(|| protocol(-32602, "invalid_params"))?
                        .iter()
                        .map(|v| {
                            v.as_str()
                                .map(str::to_string)
                                .ok_or_else(|| protocol(-32602, "invalid_params"))
                        })
                        .collect()
                })
                .unwrap_or(Ok(vec![]))
        };
        use crate::config_tools::Operation;
        let operation = match method {
            "schema.export" => Operation::Schema,
            "fmt" => Operation::Format {
                files: files()?,
                check: flag("check")?,
                confirmed: flag("confirmed")?,
            },
            "migrate" => Operation::Migrate {
                files: files()?,
                target: p["target_version"]
                    .as_str()
                    .unwrap_or("plugness/v1alpha1")
                    .into(),
                write: flag("write")?,
                confirmed: flag("confirmed")?,
            },
            _ => Operation::Init {
                frontend: p["frontend"].as_str().map(str::to_string),
                preset: p["preset"].as_str().unwrap_or("starter").into(),
                force: flag("force")?,
            },
        };
        Ok(match crate::config_tools::run(context, operation) {
            Ok(r) => {
                let written = r.data["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|f| f["state"] == "written")
                    .map(|f| f["path"].clone())
                    .collect::<Vec<_>>();
                let data = match method {
                    "schema.export" | "init" => json!({"written":written}),
                    "fmt" => json!({"changed":r.data["changed_paths"],"written":r.data["written"]}),
                    "migrate" => {
                        json!({"plan":r.data["files"].as_array().into_iter().flatten().map(|f|json!({"path":f["path"],"summary":f.get("summary").cloned().unwrap_or_else(||json!("migration"))})).collect::<Vec<_>>(),"written":r.data["written"]})
                    }
                    _ => r.data,
                };
                json!({"schema":1,"status":if r.exit_code==0{"ok"}else{"error"},"data":data,"diagnostics":r.diagnostics})
            }
            Err(e) => failure(e.reason),
        })
    })())
}
pub fn query(root: &Path, params: &Value) -> Result<Value, &'static str> {
    let exe = std::env::current_exe().map_err(|_| "installation_missing")?;
    let bundle = exe.parent().ok_or("installation_missing")?;
    let directories = vec![bundle.to_path_buf()];
    let lock = bundle.join("frontends.lock");
    pack(
        crate::config_explain::Frontend {
            project_root: root,
            lock_path: &lock,
            search_directories: &directories,
            core_version: env!("CARGO_PKG_VERSION"),
            limits: Default::default(),
        },
        "query",
        params,
    )
}

fn pack(
    context: crate::config_explain::Frontend<'_>,
    method: &str,
    p: &Value,
) -> Result<Value, &'static str> {
    use crate::{
        frontend_discovery as discovery, frontend_files, frontend_inspect::Operation,
        frontend_publish,
    };
    let platform =
        crate::frontend_launch::platform().map_err(|_| "frontend_platform_unsupported")?;
    let lock = crate::frontend_lock::Lock::load(context.lock_path)
        .map_err(|_| "frontend_lock_unavailable")?;
    let installed = discovery::installed(&lock, platform, context.search_directories)
        .map_err(|_| "frontend_inventory_unavailable")?;
    let discovery::Selection::Frontend(selected) = discovery::detect(
        &installed,
        None,
        context.project_root,
        context.core_version,
        context.limits,
    )
    .map_err(|_| "frontend_selection_failed")?
    else {
        return Err("frontend_selection_invalid");
    };
    let entry = lock
        .entry(&selected.name, &selected.version, platform)
        .map_err(|_| "frontend_lock_unavailable")?;
    let mut process = crate::frontend_process::Process::spawn(
        entry,
        &selected.executable,
        context.project_root,
        context.limits,
    )
    .map_err(|_| "frontend_start_failed")?;
    let mapped = |e: &crate::frontend_process::Error| {
        crate::frontend_diagnostic::operation(&selected.name, method, e, None).reason
    };
    process
        .handshake(context.core_version)
        .map_err(|e| mapped(&e))?;
    let mut prepared = None;
    let result = if method == "pack.eject" {
        process
            .file_operation(frontend_files::Operation::PackEject, p.clone())
            .map_err(|e| mapped(&e))
            .and_then(|files| {
                prepared = Some(
                    frontend_publish::prepare(
                        context.project_root,
                        frontend_files::Operation::PackEject,
                        &files,
                        plugness_ir::document::MAX_IR_BYTES as u64,
                    )
                    .map_err(|_| "pack_publication_rejected")?,
                );
                Ok(json!({}))
            })
    } else {
        process
            .inspect_operation(
                if method == "query" {
                    Operation::Query
                } else if method == "pack.list" {
                    Operation::PacksList
                } else {
                    Operation::PacksShow
                },
                p.clone(),
            )
            .map_err(|e| mapped(&e))
    };
    let shutdown = process.shutdown();
    let result = result?;
    shutdown.map_err(|_| "frontend_shutdown_failed")?;
    if let Some(prepared) = prepared {
        let report = prepared
            .commit(Default::default())
            .map_err(|_| "pack_publication_rejected")?;
        if report.failure.is_some() {
            return Err("pack_publication_failed");
        }
        return Ok(
            json!({"written":report.files.iter().filter(|f|f.state==frontend_publish::State::Written).map(|f|&f.path).collect::<Vec<_>>()}),
        );
    }
    Ok(result)
}
fn explain(
    root: &Path,
    store: &mut Store,
    domain: &plugness_types::DomainId,
    p: &Value,
) -> Result<Value, RpcError> {
    strict(p, &["rule", "session", "compile"], &[])?;
    if p["compile"] == true && p.as_object().unwrap().len() == 1 {
        let ir = crate::development_ops::document(root)
            .map_err(|_| protocol(-32603, "configuration_invalid"))?;
        let resources = ir["resources"]
            .as_array()
            .ok_or_else(|| protocol(-32603, "configuration_invalid"))?;
        return Ok(ok(
            json!({"resources":resources.iter().map(|r|{let sources=r["origin"].as_object().into_iter().flat_map(|o|o.values()).filter_map(|v|v["source"].as_str()).collect::<std::collections::BTreeSet<_>>();json!({"kind":r["kind"],"name":r["name"],"from":if sources.is_empty(){"unknown".to_owned()}else{sources.into_iter().collect::<Vec<_>>().join(", ")}})}).collect::<Vec<_>>()}),
        ));
    }
    strict(p, &["rule", "session"], &["rule", "session"])?;
    let rule = text(p, "rule")?;
    let session = text(p, "session")?;
    let mut query = crate::trail_store::Query {
        session: Some(session.into()),
        limit: 1000,
        ..Default::default()
    };
    let mut evidence = Vec::new();
    loop {
        let records = store
            .query_trail(domain, &query)
            .map_err(|_| protocol(-32603, "trail_unavailable"))?;
        evidence.extend(
            records
                .records
                .iter()
                .filter(|r| r["payload"]["rule_id"] == rule)
                .map(|r| json!({"domain":domain.as_str(),"seq":r["seq"],"hash":r["hash"]})),
        );
        if evidence.len() > 10000 {
            return Err(protocol(-32603, "explanation_limit"));
        }
        if records.complete {
            break;
        }
        query.from_seq = records
            .records
            .last()
            .and_then(|r| r["seq"].as_u64())
            .and_then(|n| n.checked_add(1))
            .ok_or_else(|| protocol(-32603, "trail_invalid"))?;
    }
    Ok(ok(
        json!({"rule_id":rule,"outcome":if evidence.is_empty(){"unknown"}else{"applied"},"evidence":evidence}),
    ))
}
