//! Operator-only conformance calls use the same dispatcher; vector publication is guarded.
use super::*;
impl Service<'_> {
    pub(super) fn conformance(
        &mut self,
        gate: &Gate<'_>,
        method: &str,
        p: &Value,
    ) -> Result<Value, RpcError> {
        gate.operator()
            .map_err(|_| protocol(-32013, "ipc_forbidden"))?
            .run(|| ())
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        if method == "conformance.normalize" {
            strict(
                p,
                &["value", "names", "input", "ignore"],
                &["value", "names"],
            )?;
            let strings = |v: &Value| -> Result<Vec<String>, RpcError> {
                v.as_array()
                    .ok_or_else(|| protocol(-32602, "invalid_params"))?
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_owned)
                            .ok_or_else(|| protocol(-32602, "invalid_params"))
                    })
                    .collect()
            };
            let names = strings(&p["names"])?;
            let ignore = p
                .get("ignore")
                .map(strings)
                .transpose()?
                .unwrap_or_default();
            let value = plugness_conformance::normalize(
                &p["value"],
                &names,
                self.root.to_str(),
                p.get("input"),
                &ignore,
            )
            .map_err(|reason| protocol(-32602, reason))?;
            return Ok(ok(json!({"value":value})));
        }
        if method == "conformance.call" {
            strict(
                p,
                &["operation", "params", "clock", "normalize"],
                &["operation", "params"],
            )?;
            let operation = text(p, "operation")?;
            if matches!(
                operation,
                "serve.start"
                    | "conformance.call"
                    | "conformance.bless"
                    | "events.subscribe"
                    | "events.unsubscribe"
            ) {
                return Err(protocol(-32602, "invalid_params"));
            }
            if !p["params"].is_object() || p.get("normalize").is_some_and(|v| !v.is_boolean()) {
                return Err(protocol(-32602, "invalid_params"));
            }
            let old = self.clock;
            if let Some(clock) = p.get("clock") {
                self.clock = parse_time(
                    clock
                        .as_str()
                        .ok_or_else(|| protocol(-32602, "invalid_params"))?,
                )
                .ok_or_else(|| protocol(-32602, "invalid_params"))?;
            }
            let result = match crate::conformance_api::pure(operation, &p["params"]) {
                Some(result) => result.map(ok),
                None => match crate::conformance_store::call(operation,&p["params"]) {Some(result)=>result.map(ok),None=>self.call(gate,operation,&p["params"])},
            };
            self.clock = old;
            let mut envelope = result?;
            let mut fields = std::collections::BTreeSet::new();
            if p["normalize"] != false {
                for name in ["time", "pid", "rand", "paths"] {
                    let normalized = plugness_conformance::normalize(
                        &envelope,
                        &[name.into()],
                        self.root.to_str(),
                        Some(&p["params"]),
                        &[],
                    )
                    .map_err(|reason| protocol(-32602, reason))?;
                    if normalized != envelope {
                        fields.insert(match name {
                            "pid" => "process ID",
                            "paths" => "path separators",
                            "rand" => "random IDs",
                            _ => name,
                        });
                    }
                    envelope = normalized;
                }
            }
            return Ok(ok(json!({"envelope":envelope,"normalized":fields})));
        }
        strict(p, &["paths", "reason", "dry_run"], &["paths", "reason"])?;
        if text(p, "reason")?.trim().is_empty() || p.get("dry_run").is_some_and(|v| !v.is_boolean())
        {
            return Err(protocol(-32602, "invalid_params"));
        }
        let paths = p["paths"]
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= 256)
            .ok_or_else(|| protocol(-32602, "invalid_params"))?;
        let mut writes = Vec::new();
        let mut changes = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for path in paths {
            let path: plugness_types::ProjectPath = path
                .as_str()
                .ok_or_else(|| protocol(-32602, "invalid_params"))?
                .parse()
                .map_err(|_| protocol(-32602, "invalid_params"))?;
            if !seen.insert(path.as_str().to_owned()) || !path.as_str().ends_with(".json") {
                return Err(protocol(-32602, "invalid_params"));
            }
            let bytes = crate::apply_backup::observe(self.root, &path, 8 * 1024 * 1024)
                .map_err(|_| protocol(-32602, "unsafe_vector_path"))?
                .ok_or_else(|| protocol(-32602, "vector_missing"))?;
            let mut vector = plugness_ir::document::parse_unique_json(&bytes)
                .map_err(|_| protocol(-32602, "invalid_vector"))?;
            if vector.get("vectorFormat").is_some() {
                plugness_conformance::vector::validate(&vector).map_err(|_|protocol(-32602,"vector_malformed"))?;
                let before=vector.clone();
                for item in vector["vectors"].as_array_mut().unwrap() {
                    let actual=match crate::conformance_api::pure(text(item,"op")?,&item["input"]).or_else(||crate::conformance_store::call(item["op"].as_str().unwrap(),&item["input"])).ok_or_else(||protocol(-32602,"fixture_adapter_required"))? {
                        Ok(value)=>json!({"result":value}),
                        Err(error)=>json!({"error":{"code":if error.message.starts_with("PLG-"){error.message.as_str()}else{match error.code{-32700=>"parse_error",-32600=>"invalid_request",-32601=>"method_not_found",-32602=>"invalid_params",_=>"internal_error"}},"reason":error.message}}),
                    };
                    let names=item.get("normalize").and_then(Value::as_array).map(|a|a.iter().map(|v|v.as_str().unwrap().to_owned()).collect::<Vec<_>>()).unwrap_or_else(||["time","pid","rand","paths"].into_iter().map(str::to_owned).collect());
                    let ignore=item.get("ignore").and_then(Value::as_array).map(|a|a.iter().map(|v|v.as_str().unwrap().to_owned()).collect::<Vec<_>>()).unwrap_or_default();
                    item["expect"]=plugness_conformance::normalize(&actual,&names,self.root.to_str(),Some(&item["input"]),&ignore).map_err(|reason|protocol(-32602,reason))?;
                }
                let changed=before!=vector;
                changes.push(json!({"path":path.as_str(),"changed":changed,"vectorFormat":1,"setVersion":vector["setVersion"],"reason":p["reason"]}));
                if changed {writes.push(crate::frontend_files::File{path,content:Some(serde_json::to_string_pretty(&vector).map_err(|_|protocol(-32603,"encode_failed"))?+"\n"),summary:None});}
                continue;
            }
            let input = vector.get("input").unwrap_or(&vector).clone();
            text(&input, "operation")?;
            let expected = if p["dry_run"] == true {
                self.dry_vector(gate, &input)?
            } else {
                self.conformance(gate, "conformance.call", &input)?["data"]["envelope"].clone()
            };
            let changed = vector.get("expected") != Some(&expected);
            vector["expected"] = expected;
            changes.push(json!({"path":path.as_str(),"changed":changed}));
            if changed {
                writes.push(crate::frontend_files::File {
                    path,
                    content: Some(
                        serde_json::to_string_pretty(&vector)
                            .map_err(|_| protocol(-32603, "encode_failed"))?
                            + "\n",
                    ),
                    summary: None,
                });
            }
        }
        let plan = crate::frontend_publish::prepare(
            self.root,
            crate::frontend_files::Operation::Format,
            &crate::frontend_files::ResultFiles {
                files: writes,
                diagnostics: vec![],
            },
            8 * 1024 * 1024,
        )
        .map_err(|_| protocol(-32602, "unsafe_vector_path"))?;
        let written = p["dry_run"] != true && !plan.changed_paths().collect::<Vec<_>>().is_empty();
        if written {
            let report = gate
                .operator()
                .map_err(|_| protocol(-32012, "ipc_unauthorized"))?
                .run(|| {
                    plan.commit(crate::frontend_publish::Intent {
                        confirmed: true,
                        write: true,
                        force: false,
                    })
                })
                .map_err(|_| protocol(-32012, "ipc_unauthorized"))?
                .map_err(|_| protocol(-32603, "publication_failed"))?;
            if report.failure.is_some() {
                return Ok(failure("publication_failed"));
            }
        }
        Ok(ok(json!({"files":changes,"written":written})))
    }
}
pub(super) fn parse_time(s: &str) -> Option<i64> {
    let re = regex::Regex::new(
        r"^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?(Z|[+-]\d{2}:\d{2})$",
    )
    .ok()?;
    let c = re.captures(s)?;
    let n = |i| c.get(i)?.as_str().parse::<i64>().ok();
    let y = n(1)?;
    let m = n(2)?;
    let d = n(3)?;
    let h = n(4)?;
    let min = n(5)?;
    let sec = n(6)?;
    if !(1..=12).contains(&m) || h > 23 || min > 59 || sec > 59 {
        return None;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if d < 1 || d > days[(m - 1) as usize] {
        return None;
    }
    let year = y - i64::from(m <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let day = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    let frac = c.get(7).map(|m| m.as_str()).unwrap_or("");
    let millis = format!("{frac:0<3}")[..3].parse::<i64>().ok()?;
    let zone = c.get(8)?.as_str();
    let offset = if zone == "Z" {
        0
    } else {
        let h = zone[1..3].parse::<i64>().ok()?;
        let m = zone[4..6].parse::<i64>().ok()?;
        if h > 23 || m > 59 {
            return None;
        }
        (h * 60 + m) * 60 * if zone.starts_with('-') { -1 } else { 1 }
    };
    let value = ((day * 86400 + h * 3600 + min * 60 + sec) - offset) * 1000 + millis;
    (0..=plugness_ir::canonical::MAX_SAFE_INTEGER)
        .contains(&value)
        .then_some(value)
}
impl Service<'_> {
    fn dry_vector(&mut self, gate: &Gate<'_>, input: &Value) -> Result<Value, RpcError> {
        let operation = text(input, "operation")?;
        if matches!(
            operation,
            "reader.query"
                | "ir.query"
                | "config.validate"
                | "config.plan"
                | "config.drift"
                | "config.explain"
                | "config.diff"
                | "golden.verify"
                | "live.get"
                | "live.history"
                | "approval.list"
                | "ledger.list"
                | "ledger.show"
                | "task.collect"
                | "session.result"
                | "trail.verify"
                | "trail.query"
                | "pack.list"
                | "pack.show"
        ) {
            return Ok(
                self.conformance(gate, "conformance.call", input)?["data"]["envelope"].clone(),
            );
        }
        // These core-owned mutations publish only below root or to the cloned SQLite
        // database. Arbitrary adapters, host/control delivery and network effects are
        // deliberately refused because a project copy cannot isolate those effects.
        if !matches!(
            operation,
            "cache.purge"
                | "config.freeze"
                | "config.convert"
                | "config.apply"
                | "fmt"
                | "migrate"
                | "init"
                | "pack.eject"
                | "pack.lock"
                | "schema.export"
                | "live.set"
                | "task.delegate"
                | "task.accept"
                | "task.request_changes"
                | "task.cancel"
        ) {
            return Err(protocol(-32602, "dry_run_external_effect_unsupported"));
        }
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| protocol(-32603, "random_unavailable"))?;
        let target = std::env::temp_dir().join(format!(
            "plugness-conformance-{}",
            plugness_ir::canonical::sha256_hex(&random)
        ));
        let private = plugness_platform::PrivateDirectory::create(&target)
            .map_err(|_| protocol(-32603, "isolation_directory_failed"))?;
        drop(private);
        let cleanup = Scratch(target.clone());
        copy_project(self.root, &target)?;
        crate::private_state::directory(&target, ".plugness/state")
            .map_err(|_| protocol(-32603, "isolation_directory_failed"))?;
        let database = target.join(crate::sqlite_store::PATH);
        self.store
            .connection
            .execute(
                "VACUUM INTO ?1",
                [database
                    .to_str()
                    .ok_or_else(|| protocol(-32603, "isolation_failed"))?],
            )
            .map_err(|_| protocol(-32603, "isolation_backup_failed"))?;
        crate::private_state::new_file(&database)
            .map_err(|_| protocol(-32603, "isolation_database_acl"))?;
        let mut store = Store::open(&target, self.domain, Default::default())
            .map_err(|_| protocol(-32603, "isolation_store_failed"))?;
        let mut isolated = Service {
            root: &target,
            store: &mut store,
            domain: self.domain,
            clock: self.clock,
            secrets: self.secrets,
        };
        let mut request = input.clone();
        if request["params"].get("root").is_some() {
            request["params"]["root"] = json!(target);
        }
        let mut value =
            isolated.conformance(gate, "conformance.call", &request)?["data"]["envelope"].clone();
        replace_root(
            &mut value,
            &target.to_string_lossy().replace('\\', "/"),
            &self.root.to_string_lossy().replace('\\', "/"),
        );
        drop(store);
        drop(cleanup);
        Ok(value)
    }
}
struct Scratch(std::path::PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn replace_root(v: &mut Value, from: &str, to: &str) {
    match v {
        Value::String(s) => {
            *s = s.replace(from, to);
        }
        Value::Array(a) => {
            for v in a {
                replace_root(v, from, to)
            }
        }
        Value::Object(o) => {
            for v in o.values_mut() {
                replace_root(v, from, to)
            }
        }
        _ => (),
    }
}
fn copy_project(root: &Path, target: &Path) -> Result<(), RpcError> {
    let mut pending = vec![std::path::PathBuf::new()];
    let mut count = 0usize;
    let mut remaining = 64 * 1024 * 1024u64;
    while let Some(relative) = pending.pop() {
        let source = if relative.as_os_str().is_empty() {
            root.to_owned()
        } else {
            root.join(&relative)
        };
        let _binding = plugness_platform::DirectoryBinding::open(&source)
            .map_err(|_| protocol(-32602, "unsafe_isolation_source"))?;
        let mut entries = std::fs::read_dir(&source)
            .map_err(|_| protocol(-32603, "isolation_read_failed"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| protocol(-32603, "isolation_read_failed"))?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let rel = relative.join(entry.file_name());
            let name = rel
                .to_str()
                .ok_or_else(|| protocol(-32602, "unsafe_isolation_source"))?
                .replace('\\', "/");
            if name == ".git"
                || name == ".plugness/state/run"
                || name == ".plugness/state/requests"
                || name == crate::sqlite_store::PATH
                || name == format!("{}-wal", crate::sqlite_store::PATH)
                || name == format!("{}-shm", crate::sqlite_store::PATH)
            {
                continue;
            }
            count += 1;
            if count > 10000 {
                return Err(protocol(-32602, "isolation_size_limit"));
            }
            let meta = std::fs::symlink_metadata(entry.path())
                .map_err(|_| protocol(-32603, "isolation_read_failed"))?;
            if meta.file_type().is_symlink() {
                return Err(protocol(-32602, "unsafe_isolation_source"));
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    return Err(protocol(-32602, "unsafe_isolation_source"));
                }
            }
            if meta.is_dir() {
                plugness_platform::create_owned_directory(&target.join(&rel))
                    .map_err(|_| protocol(-32603, "isolation_write_failed"))?;
                pending.push(rel);
            } else if meta.is_file() {
                let path: plugness_types::ProjectPath = name
                    .parse()
                    .map_err(|_| protocol(-32602, "unsafe_isolation_source"))?;
                let bytes = crate::apply_backup::observe(root, &path, remaining)
                    .map_err(|_| protocol(-32602, "isolation_size_limit"))?
                    .ok_or_else(|| protocol(-32603, "isolation_source_changed"))?;
                remaining = remaining
                    .checked_sub(bytes.len() as u64)
                    .ok_or_else(|| protocol(-32602, "isolation_size_limit"))?;
                std::fs::write(target.join(rel), bytes)
                    .map_err(|_| protocol(-32603, "isolation_write_failed"))?;
            } else {
                return Err(protocol(-32602, "unsafe_isolation_source"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_clock_offsets_and_leap_validation() {
        assert_eq!(parse_time("1970-01-01T09:00:00+09:00"), Some(0));
        assert_eq!(parse_time("2000-02-29T00:00:00Z"), Some(951782400000));
        assert!(parse_time("2025-02-29T00:00:00Z").is_none());
        assert!(parse_time("2025-01-01T24:00:00Z").is_none());
    }
}
