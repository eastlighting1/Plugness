//! Runtime backend conformance, always on an isolated scratch project.
use crate::{
    backend::{self, Adapter},
    sqlite_store::Store,
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
pub(crate) fn store(root: &Path) -> Result<Store, &'static str> {
    Store::open(root, &"conformance".parse().unwrap(), Default::default())
        .map_err(|_| "scratch_store")
}
pub(crate) fn factory(root: &Path, interface: &str) -> Result<Box<dyn Adapter>, &'static str> {
    Ok(match interface {
        "SecretStore" | "Scanner" => crate::backend_boundary::factory(root, interface)?,
        "IndexStore" => Box::new(crate::knowledge_index::Index {
            store: store(root)?,
        }),
        "MetricsSink" => Box::new(crate::watch::Metrics {
            store: store(root)?,
        }),
        "CacheStore" => Box::new(crate::backend_sqlite::Cache {
            store: store(root)?,
        }),
        "LedgerStore" => Box::new(crate::backend_ledger::Ledger {
            store: store(root)?,
        }),
        "QueueStore" => Box::new(crate::multiagent::queue::Queue {
            store: store(root)?,
        }),
        "TrailStore" => Box::new(crate::backend_trail::Trail {
            store: store(root)?,
        }),
        "ArtifactStore" => Box::new(
            crate::backend_artifact::Artifact::new(
                root,
                store(root)?,
                crate::artifact_store::DeliveryPermit::after_checks(true, true)
                    .map_err(|_| "fixture_permit")?,
            )
            .map_err(|_| "scratch_artifact")?,
        ),
        "LiveStore" => {
            Box::new(crate::backend_live::Files::open(root).map_err(|_| "scratch_live")?)
        }
        "Notifier" => {
            let state = crate::private_state::directory(root, ".plugness/state")
                .map_err(|_| "scratch_notifier")?;
            let state = crate::agent_auth::native_path(&state);
            Box::new(
                crate::backend_notifier::Notifier::file(
                    store(root)?,
                    vec![],
                    &state.join("notifications.log"),
                )
                .map_err(|_| "scratch_notifier")?,
            )
        }
        _ => return Err("backend_not_available"),
    })
}
pub(crate) fn call(adapter: &mut dyn Adapter, op: &str, mut p: Value) -> backend::Result {
    p["domain"] = json!("conformance");
    let method = format!("{}.{op}", adapter.interface());
    backend::dispatch(adapter, &method, &p)
}
pub(crate) fn row(id: &str, passed: bool) -> Value {
    json!({"id":id,"result":if passed{"pass"}else{"fail"},"message":if passed{"observed"}else{"contract failed"}})
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
pub fn run(root: &Path, name: &str, interface: Option<&str>) -> Result<Value, &'static str> {
    if ![
        "sqlite", "files", "local", "default", "cache", "queue", "ledger", "trail", "artifact",
        "live", "notifier", "index", "metrics", "secret", "scanner",
    ]
    .contains(&name)
    {
        if crate::callback_registry::backend_registration(root, name).is_some() {
            return crate::library_backend::test(root, name);
        }
        let document = match crate::development_ops::files(root) {
            Ok(document) => document,
            Err(reason) => crate::development_ops::document(root).map_err(|_| reason)?,
        };
        return crate::external_suite::run(root, &document, name, interface);
    }
    let interface = interface.unwrap_or(match name {
        "cache" => "CacheStore",
        "queue" => "QueueStore",
        "ledger" => "LedgerStore",
        "trail" => "TrailStore",
        "artifact" => "ArtifactStore",
        "live" => "LiveStore",
        "notifier" => "Notifier",
        "index" => "IndexStore",
        "metrics" => "MetricsSink",
        "secret" => "SecretStore",
        "scanner" => "Scanner",
        _ => return Err("interface_required"),
    });
    if ![
        "sqlite", "files", "local", "default", "cache", "queue", "ledger", "trail", "artifact",
        "live", "notifier", "index", "metrics", "secret", "scanner",
    ]
    .contains(&name)
    {
        return Err("adapter_not_declared");
    }
    let mut entropy = [0u8; 16];
    getrandom::fill(&mut entropy).map_err(|_| "scratch_entropy")?;
    let id = plugness_ir::canonical::sha256_hex(&entropy);
    let parent = crate::private_state::directory(root, ".plugness/state/backend-scratch")
        .map_err(|_| "scratch_directory")?;
    let parent = crate::agent_auth::native_path(&parent);
    let path = parent.join(id);
    plugness_platform::create_owned_directory(&path).map_err(|_| "scratch_directory")?;
    let scratch = Scratch(path);
    let mut adapter = factory(&scratch.0, interface)?;
    let mut fixtures = Common {
        root: scratch.0.clone(),
        interface: interface.into(),
    };
    let mut report = crate::backend_conformance::common(adapter.as_mut(), &mut fixtures);
    drop(adapter);
    let path = parent.join(plugness_ir::canonical::sha256_hex(
        scratch.0.to_string_lossy().as_bytes(),
    ));
    plugness_platform::create_owned_directory(&path).map_err(|_| "scratch_directory")?;
    let cases = Scratch(path);
    let rows = match interface {
        "SecretStore" | "Scanner" => crate::backend_boundary::conformance(&cases.0, interface),
        "IndexStore" => crate::knowledge_watch_suite::index(&cases.0),
        "MetricsSink" => crate::knowledge_watch_suite::metrics(&cases.0),
        "CacheStore" => cache_cases(&cases.0),
        "QueueStore" => case_report(crate::multiagent::queue::queue_conformance(&cases.0)),
        "LedgerStore" => case_report(crate::multiagent::ledger_suite::ledger_conformance(
            &cases.0,
            std::env::current_exe().ok().as_deref(),
        )),
        "TrailStore" => crate::backend_storage_suite::trail(&cases.0),
        "ArtifactStore" => crate::backend_storage_suite::artifact(&cases.0),
        "LiveStore" => crate::backend_live_suite::conformance(&cases.0),
        "Notifier" => {
            let report = crate::backend_notifier::conformance(&cases.0);
            report["tests"]
                .as_array()
                .filter(|a| !a.is_empty())
                .map(|a| {
                    a.iter()
                        .map(|v| row(v["id"].as_str().unwrap_or("BT-NTF"), v["passed"] == true))
                        .collect()
                })
                .unwrap_or_else(|| vec![row("BT-NTF-setup", false)])
        }
        _ => vec![row("type-specific-suite", false)],
    };
    if let Some(id) = match interface {
        "LedgerStore" => Some("BT-LDG-11"),
        "TrailStore" => Some("BT-TRL-08"),
        _ => None,
    } {
        let passed = rows.iter().any(|r| r["id"] == id && r["result"] == "pass");
        if let Some(r) = report["tests"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|r| r["id"] == "BT-ALL-07")
        {
            *r = json!({"id":"BT-ALL-07","result":if passed{"pass"}else{"fail"},"message":format!("restart exercised by {id}")});
        }
    }
    report["tests"]
        .as_array_mut()
        .ok_or("suite_output")?
        .extend(rows);
    report["passed"] = json!(
        report["tests"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["result"] == "pass")
    );
    report["adapter"] = json!(name);
    let hash = executable_hash()?;
    crate::backend_admission::record(root, name, &hash, &report)?;
    report["code_sha256"] = json!(hash);
    Ok(report)
}
fn case_report(report: Value) -> Vec<Value> {
    let mut rows = report["cases"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| row(v.as_str().unwrap_or("case"), true))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if report["ok"] != true {
        rows.push(json!({"id":"suite-completion","result":"fail","message":report["reason"]}));
    }
    rows
}
pub fn executable_hash() -> Result<String, &'static str> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(std::env::current_exe().map_err(|_| "core_identity")?)
        .map_err(|_| "core_identity")?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|_| "core_identity")?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("sha256:{:x}", hash.finalize()))
}
struct Common {
    root: PathBuf,
    interface: String,
}
impl crate::backend_conformance::Fixtures for Common {
    fn timeout(&mut self) -> bool {
        let Ok(mut adapter) = factory(&self.root, &self.interface) else {
            return false;
        };
        let domain = "conformance".parse().unwrap();
        if self.interface == "ArtifactStore"
            && crate::backend_storage_suite::artifact_seed(&self.root).is_err()
        {
            return false;
        }
        if self.interface == "LiveStore" {
            let Ok(dir) =
                plugness_platform::PrivateDirectory::open(&self.root.join(".plugness/live"))
            else {
                return false;
            };
            let Ok(_lock) = dir.lock_file(".lock") else {
                return false;
            };
            let start = Instant::now();
            return adapter
                .call(
                    &domain,
                    "read",
                    &json!({"scope":"domain","id":"conformance"}),
                    start + Duration::from_millis(25),
                )
                .is_err_and(|e| e.reason == "timeout")
                && start.elapsed() < Duration::from_secs(1);
        }
        let Ok(holder) = store(&self.root) else {
            return false;
        };
        if holder.connection.execute_batch("BEGIN IMMEDIATE").is_err() {
            return false;
        }
        let (op, p) = match self.interface.as_str() {
            "CacheStore" => (
                "put",
                json!({"key":"e".repeat(64),"value":null,"ttl_seconds":1,"now":0,"meta":{"blueprint_hash":"f".repeat(64)}}),
            ),
            "QueueStore" => ("enqueue", json!({"now":0})),
            "LedgerStore" => ("task.create", json!({})),
            "TrailStore" => ("append", json!({})),
            "Notifier" => ("notify", notification("timeout")),
            "ArtifactStore" => (
                "put",
                json!({"key":"conformance/artifact-fixture/timeout.txt","content":"probe","sha256":plugness_ir::canonical::sha256_hex(b"probe"),"media_type":"text/plain","now":1}),
            ),
            _ => {
                let op = adapter.operations()[0];
                return adapter
                    .call(&domain, op, &json!({}), Instant::now())
                    .is_err_and(|e| e.reason == "timeout");
            }
        };
        let start = Instant::now();
        adapter
            .call(&domain, op, &p, start + Duration::from_millis(25))
            .is_err_and(|e| e.reason == "timeout")
            && start.elapsed() < Duration::from_secs(1)
    }
    fn secret_output(&mut self) -> bool {
        let Ok(mut adapter) = factory(&self.root, &self.interface) else {
            return false;
        };
        let operation = match self.interface.as_str() {
            "QueueStore" => "length",
            "LedgerStore" => "task.get",
            "TrailStore" => "head",
            "ArtifactStore" => "stat",
            _ => adapter.operations()[0],
        };
        match call(
            adapter.as_mut(),
            operation,
            json!({"sentinel":"private-sentinel-never-echo"}),
        ) {
            Ok(v) => !v.to_string().contains("private-sentinel-never-echo"),
            Err(e) => !e.wire().to_string().contains("private-sentinel-never-echo"),
        }
    }
    fn restart(&mut self) -> bool {
        let path = self.root.join("restart");
        if plugness_platform::create_owned_directory(&path).is_err() {
            return false;
        }
        self.root = path;
        if matches!(self.interface.as_str(), "SecretStore" | "Scanner") {
            return crate::backend_boundary::restart(&self.root, &self.interface);
        }
        if matches!(self.interface.as_str(), "IndexStore" | "MetricsSink") {
            return crate::knowledge_watch_suite::restart(&self.root, &self.interface);
        }
        if self.interface == "CacheStore" {
            let key = "a".repeat(64);
            let Ok(mut a) = factory(&self.root, &self.interface) else {
                return false;
            };
            if call(a.as_mut(),"put",json!({"key":key,"value":{"retained":42},"ttl_seconds":100,"now":0,"meta":{"blueprint_hash":"b".repeat(64)}})).is_err(){return false;}
            drop(a);
            let Ok(mut b) = factory(&self.root, &self.interface) else {
                return false;
            };
            return call(b.as_mut(), "get", json!({"key":key,"now":1}))
                .is_ok_and(|v| v["value"]["retained"] == 42);
        }
        if self.interface == "QueueStore" {
            let Ok(mut a) = factory(&self.root, &self.interface) else {
                return false;
            };
            let m = json!({"message_id":"common-restart","from":"main@conformance","to":"worker@conformance","task_id":"common","type":"question","payload":{"text":"retained"},"chain":[]});
            if call(a.as_mut(), "enqueue", json!({"message":m,"now":0})).is_err() {
                return false;
            }
            drop(a);
            let Ok(mut a) = factory(&self.root, &self.interface) else {
                return false;
            };
            let pass = call(
                a.as_mut(),
                "receive",
                json!({"to":"worker@conformance","now":1}),
            )
            .is_ok_and(|v| v["messages"][0]["message_id"] == "common-restart");
            let _ = call(
                a.as_mut(),
                "ack",
                json!({"message_id":"common-restart","now":2}),
            );
            return pass;
        }
        if self.interface == "Notifier" {
            let Ok(mut a) = factory(&self.root, &self.interface) else {
                return false;
            };
            let p = notification("common-restart");
            let first = call(a.as_mut(), "notify", p.clone());
            drop(a);
            let Ok(mut a) = factory(&self.root, &self.interface) else {
                return false;
            };
            let second = call(a.as_mut(), "notify", p);
            return first.is_ok()
                && first == second
                && std::fs::read_to_string(self.root.join(".plugness/state/notifications.log"))
                    .is_ok_and(|s| s.lines().count() == 1);
        }
        if self.interface == "ArtifactStore" {
            if crate::backend_storage_suite::artifact_seed(&self.root).is_err() {
                return false;
            }
            let Ok(mut a) = factory(&self.root, &self.interface) else {
                return false;
            };
            let key = "conformance/artifact-fixture/restart.txt";
            let hash = plugness_ir::canonical::sha256_hex(b"retained");
            if call(a.as_mut(),"put",json!({"key":key,"content":"retained","sha256":hash,"media_type":"text/plain","now":1})).is_err(){return false;}
            drop(a);
            let Ok(mut a) = factory(&self.root, &self.interface) else {
                return false;
            };
            return call(a.as_mut(), "get", json!({"key":key})).is_ok_and(|v| v["sha256"] == hash);
        }
        if self.interface == "LiveStore" {
            let Ok(mut a) = factory(&self.root, &self.interface) else {
                return false;
            };
            if call(a.as_mut(), "write", crate::backend_live_suite::write(1, 0)).is_err() {
                return false;
            }
            drop(a);
            let Ok(mut a) = factory(&self.root, &self.interface) else {
                return false;
            };
            return call(
                a.as_mut(),
                "read",
                json!({"scope":"domain","id":"conformance"}),
            )
            .is_ok_and(|v| v["revision"] == 1);
        }
        false
    }
}
fn notification(id: &str) -> Value {
    json!({"notification":{"id":id,"kind":"approval_request","session":"fixture","summary":"request","expires":100000,"ref":"fixture"}})
}
fn cache_cases(root: &Path) -> Vec<Value> {
    cache_adapter_cases(&mut || factory(root, "CacheStore"))
}
/// The same CacheStore cases run against a real callback adapter factory.
/// Fixtures must exercise actual timeout/restart behavior; absence is failure.
pub fn callback_cache(
    factory: &mut dyn FnMut() -> Result<Box<dyn Adapter>, &'static str>,
    fixtures: &mut dyn crate::backend_conformance::Fixtures,
) -> Result<Value, &'static str> {
    let mut adapter = factory()?;
    if adapter.interface() != "CacheStore" {
        return Err("unsupported_callback_interface");
    }
    let mut report = crate::backend_conformance::common(adapter.as_mut(), fixtures);
    drop(adapter);
    report["tests"]
        .as_array_mut()
        .ok_or("suite_output")?
        .extend(cache_adapter_cases(factory));
    report["passed"] = json!(
        report["tests"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["result"] == "pass")
    );
    Ok(report)
}
fn cache_adapter_cases(
    factory: &mut dyn FnMut() -> Result<Box<dyn Adapter>, &'static str>,
) -> Vec<Value> {
    let result = (|| -> Result<Vec<Value>, &'static str> {
        let mut a = factory()?;
        let key = "c".repeat(64);
        let meta = json!({"blueprint_hash":"d".repeat(64)});
        let put =
            json!({"key":key,"value":{"message":"value"},"ttl_seconds":1,"now":1000,"meta":meta});
        let round = call(a.as_mut(), "put", put.clone()).is_ok()
            && call(a.as_mut(), "get", json!({"key":key,"now":1999}))
                .is_ok_and(|v| v["value"] == put["value"]);
        let expiry =
            call(a.as_mut(), "get", json!({"key":key,"now":2000})).is_ok_and(|v| v.is_null());
        let isolation = match backend::dispatch(
            a.as_mut(),
            "CacheStore.get",
            &json!({"domain":"other","key":key,"now":1000}),
        ) {
            Err(_) => true,
            Ok(v) => v.is_null(),
        };
        let mut huge = put.clone();
        huge["value"] = json!("x".repeat(16 * 1024 * 1024 + 1));
        let oversize = call(a.as_mut(), "put", huge).is_err_and(|e| e.reason == "invalid_argument");
        let durable_key = "e".repeat(64);
        let unrelated_key = "f".repeat(64);
        let mut retained = put.clone();
        retained["key"] = json!(durable_key);
        retained["now"] = json!(3000);
        retained["ttl_seconds"] = json!(100);
        call(a.as_mut(), "put", retained.clone()).map_err(|_| "cache_fixture")?;
        retained["key"] = json!(unrelated_key);
        retained["meta"]["blueprint_hash"] = json!("9".repeat(64));
        call(a.as_mut(), "put", retained).map_err(|_| "cache_fixture")?;
        drop(a);
        let mut a = factory()?;
        let durable = call(a.as_mut(), "get", json!({"key":durable_key,"now":3001}))
            .is_ok_and(|v| v["value"] == put["value"]);
        let purge = call(
            a.as_mut(),
            "purge",
            json!({"filter":{"blueprint_hash":meta["blueprint_hash"]}}),
        )
        .is_ok_and(|v| v["purged"].as_u64().is_some_and(|n| n >= 1))
            && call(a.as_mut(), "get", json!({"key":durable_key,"now":3001}))
                .is_ok_and(|v| v.is_null())
            && call(a.as_mut(), "get", json!({"key":unrelated_key,"now":3001}))
                .is_ok_and(|v| v["value"] == put["value"]);
        Ok([round, expiry, purge, isolation, oversize, durable]
            .into_iter()
            .enumerate()
            .map(|(i, v)| row(&format!("BT-CCH-{:02}", i + 1), v))
            .collect())
    })();
    result.unwrap_or_else(|_| vec![row("BT-CCH-setup", false)])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_cache_queue_notifier_suites_use_scratch_and_record_admission() {
        let root =
            std::env::temp_dir().join(format!("backend-runtime-suite-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for name in ["cache", "queue", "notifier"] {
            let report = run(&root, name, None).unwrap();
            assert_eq!(report["passed"], true, "{report}");
            crate::backend_admission::admitted(
                &root,
                name,
                report["interface"].as_str().unwrap(),
                report["code_sha256"].as_str().unwrap(),
            )
            .unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
