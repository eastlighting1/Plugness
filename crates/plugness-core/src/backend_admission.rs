//! Conformance receipts are tied to the current adapter code and suite version.
//! A failed rerun revokes the preceding pass; it cannot silently retain admission.
use crate::backend::{Adapter, Error};
use serde_json::{Value, json};
use std::{io::Read, path::Path};
pub fn record(root: &Path, name: &str, hash: &str, report: &Value) -> Result<(), &'static str> {
    let _: plugness_types::Name = name.parse().map_err(|_| "invalid_adapter_name")?;
    let _: plugness_types::Sha256 = hash
        .strip_prefix("sha256:")
        .unwrap_or(hash)
        .parse()
        .map_err(|_| "invalid_adapter_hash")?;
    if report["suite_version"] != crate::backend_conformance::SUITE_VERSION
        || !crate::backend::INTERFACES.contains(&report["interface"].as_str().unwrap_or(""))
    {
        return Err("invalid_suite_report");
    }
    let tests = report["tests"].as_array().ok_or("invalid_suite_report")?;
    let passed =
        report["passed"] == true && complete(report["interface"].as_str().unwrap_or(""), tests);
    let directory = crate::private_state::directory(root, ".plugness/state")
        .map_err(|_| "receipt_directory")?;
    let lock = directory.join("backend-tests.lock");
    crate::private_state::new_file(&lock).map_err(|_| "receipt_lock")?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock)
        .map_err(|_| "receipt_lock")?;
    let _lock = crate::file_lock::Guard::acquire(file).map_err(|_| "receipt_busy")?;
    let mut document = read(root)?;
    let key = format!(
        "{name}/{}",
        report["interface"].as_str().ok_or("invalid_suite_report")?
    );
    document["adapters"][&key] = json!({"code_sha256":hash,"suite_version":crate::backend_conformance::SUITE_VERSION,"interface":report["interface"],"passed":passed,"tests":tests});
    crate::private_state::write(
        &directory.join("backend-tests.json"),
        &serde_json::to_vec(&document).map_err(|_| "receipt_json")?,
        true,
    )
    .map_err(|_| "receipt_write")
}
fn read(root: &Path) -> Result<Value, &'static str> {
    let path = root.join(".plugness/state/backend-tests.json");
    if !path.try_exists().map_err(|_| "receipt_read")? {
        return Ok(json!({"schema":1,"adapters":{}}));
    }
    let directory = plugness_platform::DirectoryBinding::open(path.parent().ok_or("receipt_path")?)
        .map_err(|_| "receipt_path")?;
    let file = directory
        .open_source_file("backend-tests.json")
        .map_err(|_| "receipt_read")?;
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "receipt_read")?;
    if bytes.len() > 1024 * 1024 {
        return Err("receipt_too_large");
    }
    let value = plugness_ir::document::parse_unique_json(&bytes).map_err(|_| "receipt_invalid")?;
    if value["schema"] != 1 || !value["adapters"].is_object() {
        return Err("receipt_invalid");
    }
    Ok(value)
}
pub fn admitted(root: &Path, name: &str, interface: &str, hash: &str) -> Result<(), &'static str> {
    let value = read(root)?;
    let receipt = &value["adapters"][format!("{name}/{interface}")];
    if receipt["passed"] != true
        || receipt["code_sha256"] != hash
        || receipt["interface"] != interface
        || receipt["suite_version"] != crate::backend_conformance::SUITE_VERSION
        || !receipt["tests"]
            .as_array()
            .is_some_and(|tests| complete(interface, tests))
    {
        return Err("backend_not_tested");
    }
    Ok(())
}
fn complete(interface: &str, tests: &[Value]) -> bool {
    let (prefix, count) = match interface {
        "CacheStore" => ("CCH", 6),
        "LedgerStore" => ("LDG", 12),
        "QueueStore" => ("QUE", 9),
        "TrailStore" => ("TRL", 9),
        "ArtifactStore" => ("ART", 9),
        "LiveStore" => ("LIV", 8),
        "Notifier" => ("NTF", 5),
        "IndexStore" => ("IDX", 8),
        "MetricsSink" => ("MET", 5),
        "SecretStore" => ("SEC", 6),
        "Scanner" => ("SCN", 6),
        _ => return false,
    };
    let expected = (1..=7)
        .map(|n| format!("BT-ALL-{n:02}"))
        .chain((1..=count).map(|n| format!("BT-{prefix}-{n:02}")))
        .collect::<std::collections::BTreeSet<_>>();
    let actual = tests
        .iter()
        .filter_map(|t| t["id"].as_str().map(str::to_string))
        .collect::<std::collections::BTreeSet<_>>();
    tests.len() == expected.len()
        && actual == expected
        && tests.iter().all(|t| {
            t["result"] == "pass"
                || t["result"] == "skip"
                    && t["id"].as_str().is_some_and(|id| crate::external_suite::OPTIONAL.contains(&id))
        })
}
pub struct Admitted {
    adapter: Box<dyn Adapter>,
    root: std::path::PathBuf,
    name: String,
    hash: String,
}
impl Admitted {
    pub fn load(
        root: &Path,
        name: &str,
        hash: &str,
        adapter: Box<dyn Adapter>,
    ) -> Result<Self, &'static str> {
        admitted(root, name, adapter.interface(), hash)?;
        Ok(Self {
            adapter,
            root: root.to_path_buf(),
            name: name.into(),
            hash: hash.into(),
        })
    }
}
impl Adapter for Admitted {
    fn interface(&self) -> &'static str {
        self.adapter.interface()
    }
    fn name(&self) -> &'static str {
        self.adapter.name()
    }
    fn operations(&self) -> &'static [&'static str] {
        self.adapter.operations()
    }
    fn capabilities(&self) -> &'static [&'static str] {
        self.adapter.capabilities()
    }
    fn timeouts(&self) -> crate::backend::Timeouts {
        self.adapter.timeouts()
    }
    fn call(
        &mut self,
        domain: &plugness_types::DomainId,
        op: &str,
        p: &Value,
        deadline: std::time::Instant,
    ) -> crate::backend::Result {
        admitted(&self.root, &self.name, self.interface(), &self.hash)
            .map_err(|_| Error::new("backend_unavailable"))?;
        self.adapter.call(domain, op, p, deadline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_hash_failed_rerun_and_wrong_interface_revoke() {
        let root = std::env::temp_dir().join(format!("backend-admission-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let hash = format!("sha256:{}", "a".repeat(64));
        let tests = (1..=7)
            .map(|n| format!("BT-ALL-{n:02}"))
            .chain((1..=6).map(|n| format!("BT-CCH-{n:02}")))
            .map(|id| json!({"id":id,"result":"pass"}))
            .collect::<Vec<_>>();
        let mut report =
            json!({"suite_version":"1","interface":"CacheStore","passed":true,"tests":tests});
        assert!(admitted(&root, "cache", "CacheStore", &hash).is_err());
        record(&root, "cache", &hash, &report).unwrap();
        assert!(admitted(&root, "cache", "CacheStore", &hash).is_ok());
        assert!(admitted(&root, "cache", "QueueStore", &hash).is_err());
        assert!(
            admitted(
                &root,
                "cache",
                "CacheStore",
                &format!("sha256:{}", "b".repeat(64))
            )
            .is_err()
        );
        report["passed"] = json!(false);
        record(&root, "cache", &hash, &report).unwrap();
        assert!(admitted(&root, "cache", "CacheStore", &hash).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
