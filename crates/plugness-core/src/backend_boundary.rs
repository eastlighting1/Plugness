//! Default SecretStore and Scanner adapters. Classifier intentionally has no default.
use crate::{
    backend::{self, Adapter, Error},
    credential_broker::{FileStore, SecretStore},
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{path::Path, time::Instant};
pub struct Secrets {
    pub domain: DomainId,
    pub source: Box<dyn SecretStore>,
}
impl Adapter for Secrets {
    fn interface(&self) -> &'static str {
        "SecretStore"
    }
    fn name(&self) -> &'static str {
        "env-files"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["get", "list", "exists"]
    }
    fn call(
        &mut self,
        domain: &DomainId,
        op: &str,
        p: &Value,
        deadline: Instant,
    ) -> backend::Result {
        backend::checkpoint(deadline)?;
        if domain != &self.domain {
            return Err(Error::new("not_found"));
        }
        match op {
            "list" => Ok(json!({"names":self.source.list().map_err(Error::new)?})),
            "get" | "exists" => {
                let name = p["name"]
                    .as_str()
                    .filter(|n| n.parse::<plugness_types::Name>().is_ok())
                    .ok_or(Error::new("invalid_argument"))?;
                if !self
                    .source
                    .list()
                    .map_err(Error::new)?
                    .iter()
                    .any(|n| n == name)
                {
                    return if op == "exists" {
                        Ok(json!(false))
                    } else {
                        Err(Error::new("not_found"))
                    };
                }
                let value = self.source.get(name).map_err(|_| Error::new("not_found"))?;
                backend::checkpoint(deadline)?;
                if op == "exists" {
                    Ok(json!(true))
                } else {
                    Ok(
                        json!({"value":value.as_str(),"version":plugness_ir::canonical::sha256_hex(value.as_bytes())}),
                    )
                }
            }
            _ => Err(Error::new("unsupported")),
        }
    }
}
pub struct Scanner {
    pub secrets: Vec<plugness_ir::trail_mask::Secret>,
}
impl Adapter for Scanner {
    fn interface(&self) -> &'static str {
        "Scanner"
    }
    fn name(&self) -> &'static str {
        "builtin"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["info", "scan"]
    }
    fn call(&mut self, _: &DomainId, op: &str, p: &Value, deadline: Instant) -> backend::Result {
        backend::checkpoint(deadline)?;
        match op {
            "info" => Ok(json!({"name":"builtin","version":"pii/v1","kinds":["secret","pii"]})),
            "scan" => {
                if !matches!(p["target"]["kind"].as_str(), Some("text" | "diff")) {
                    return Err(Error::new("invalid_argument"));
                }
                let text = p["target"]["text"]
                    .as_str()
                    .filter(|t| t.len() <= 16 * 1024 * 1024)
                    .ok_or(Error::new("invalid_argument"))?;
                let found = crate::shield_runtime::scan(
                    text.as_bytes(),
                    "target",
                    &self.secrets,
                    &json!([]),
                )
                .map_err(Error::new)?;
                backend::checkpoint(deadline)?;
                Ok(
                    json!({"findings":found.iter().map(|f|json!({"rule":f.rule,"location":f.location,"kind":if f.secret_name.is_some(){"secret"}else{"pii"}})).collect::<Vec<_>>(),"truncated":false}),
                )
            }
            _ => Err(Error::new("unsupported")),
        }
    }
}
pub fn factory(root: &Path, interface: &str) -> Result<Box<dyn Adapter>, &'static str> {
    match interface {
        "Scanner" => Ok(Box::new(Scanner { secrets: vec![] })),
        "SecretStore" => {
            let path = root.join("secret-source");
            let directory = if path.exists() {
                plugness_platform::PrivateDirectory::open(&path)
            } else {
                plugness_platform::PrivateDirectory::create(&path)
            }
            .map_err(|_| "secret_fixture")?;
            directory
                .replace_file("token", b"SENTINEL-0000000000000001")
                .map_err(|_| "secret_fixture")?;
            Ok(Box::new(Secrets {
                domain: "conformance".parse().unwrap(),
                source: Box::new(FileStore::open(&path, &[], vec!["token".into()])?),
            }))
        }
        _ => Err("backend_not_available"),
    }
}
pub fn conformance(root: &Path, interface: &str) -> Vec<Value> {
    let run = || -> Result<Vec<Value>, &'static str> {
        let d: DomainId = "conformance".parse().unwrap();
        let future = || Instant::now() + std::time::Duration::from_secs(1);
        let mut adapter = factory(root, interface)?;
        let mut rows = Vec::new();
        let mut row = |id, passed| rows.push(crate::backend_suite::row(id, passed));
        if interface == "SecretStore" {
            let before = adapter
                .call(&d, "get", &json!({"name":"token"}), future())
                .map_err(|_| "fixture")?;
            plugness_platform::PrivateDirectory::open(&root.join("secret-source"))
                .map_err(|_| "fixture")?
                .replace_file("token", b"SENTINEL-0000000000000002")
                .map_err(|_| "fixture")?;
            let after = adapter
                .call(&d, "get", &json!({"name":"token"}), future())
                .map_err(|_| "fixture")?;
            row(
                "BT-SEC-01",
                before["value"] != after["value"] && before["version"] != after["version"],
            );
            let missing = adapter.call(&d, "get", &json!({"name":"missing"}), future());
            row(
                "BT-SEC-02",
                missing
                    .as_ref()
                    .err()
                    .is_some_and(|e| e.reason == "not_found"),
            );
            let names = adapter
                .call(&d, "list", &json!({}), future())
                .map_err(|_| "fixture")?;
            row("BT-SEC-03", names == json!({"names":["token"]}));
            row(
                "BT-SEC-04",
                !format!("{missing:?}{names}").contains("SENTINEL"),
            );
            row(
                "BT-SEC-05",
                adapter
                    .call(
                        &"other".parse().unwrap(),
                        "get",
                        &json!({"name":"token"}),
                        future(),
                    )
                    .is_err(),
            );
            row(
                "BT-SEC-06",
                adapter
                    .call(&d, "get", &json!({"name":"token"}), Instant::now())
                    .err()
                    .is_some_and(|e| e.reason == "timeout"),
            );
        } else {
            let mut scanner = Scanner {
                secrets: vec![plugness_ir::trail_mask::Secret {
                    name: "token".into(),
                    value: "SENTINEL-0000000000000001".into(),
                }],
            };
            let planted = json!({"target":{"kind":"text","text":"SENTINEL-0000000000000001 user@example.org"}});
            let first = scanner
                .call(&d, "scan", &planted, future())
                .map_err(|_| "fixture")?;
            row(
                "BT-SCN-01",
                first["findings"].as_array().is_some_and(|a| {
                    a.iter().any(|v| v["kind"] == "secret") && a.iter().any(|v| v["kind"] == "pii")
                }),
            );
            row(
                "BT-SCN-02",
                scanner
                    .call(
                        &d,
                        "scan",
                        &json!({"target":{"kind":"text","text":"clean output"}}),
                        future(),
                    )
                    .ok()
                    .is_some_and(|v| v["findings"] == json!([])),
            );
            row(
                "BT-SCN-03",
                scanner.call(&d, "scan", &planted, future()).ok().as_ref() == Some(&first),
            );
            row(
                "BT-SCN-04",
                !first.to_string().contains("SENTINEL")
                    && !first.to_string().contains("user@example"),
            );
            row(
                "BT-SCN-05",
                scanner.call(&d, "info", &json!({}), future()).ok()
                    == scanner.call(&d, "info", &json!({}), future()).ok(),
            );
            row(
                "BT-SCN-06",
                scanner
                    .call(&d, "scan", &planted, Instant::now())
                    .err()
                    .is_some_and(|e| e.reason == "timeout"),
            );
        }
        Ok(rows)
    };
    run().unwrap_or_else(|_| vec![crate::backend_suite::row("boundary-setup", false)])
}
pub fn restart(root: &Path, interface: &str) -> bool {
    let run = || -> Result<bool, &'static str> {
        let d: DomainId = "conformance".parse().unwrap();
        let deadline = || Instant::now() + std::time::Duration::from_secs(1);
        let mut first = factory(root, interface)?;
        if interface == "SecretStore" {
            drop(first);
            plugness_platform::PrivateDirectory::open(&root.join("secret-source"))
                .map_err(|_| "fixture")?
                .replace_file("token", b"SENTINEL-0000000000000009")
                .map_err(|_| "fixture")?;
            let mut reopened = Secrets {
                domain: d.clone(),
                source: Box::new(FileStore::open(
                    &root.join("secret-source"),
                    &[],
                    vec!["token".into()],
                )?),
            };
            Ok(reopened
                .call(&d, "get", &json!({"name":"token"}), deadline())
                .map_err(|_| "fixture")?["value"]
                == "SENTINEL-0000000000000009")
        } else {
            let request = json!({"target":{"kind":"text","text":"user@example.org"}});
            let a = first
                .call(&d, "scan", &request, deadline())
                .map_err(|_| "fixture")?;
            drop(first);
            let b = factory(root, interface)?
                .call(&d, "scan", &request, deadline())
                .map_err(|_| "fixture")?;
            Ok(a == b)
        }
    };
    run().unwrap_or(false)
}
pub fn forced_timeout(root: &Path, interface: &str) -> bool {
    let Ok(mut adapter) = factory(root, interface) else {
        return false;
    };
    let deadline = Instant::now() + std::time::Duration::from_millis(5);
    std::thread::sleep(std::time::Duration::from_millis(10));
    adapter
        .call(
            &"conformance".parse().unwrap(),
            if interface == "SecretStore" {
                "get"
            } else {
                "scan"
            },
            &json!({"name":"token","target":{"kind":"text","text":"clean"}}),
            deadline,
        )
        .err()
        .is_some_and(|e| e.reason == "timeout")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scanner_suite() {
        let path = std::env::temp_dir();
        let report = conformance(&path, "Scanner");
        assert_eq!(report.len(), 6);
        assert!(report.iter().all(|v| v["result"] == "pass"));
    }
    #[test]
    fn secret_file_suite_rotation_restart_and_timeout() {
        let root = std::env::temp_dir().join(format!(
            "plugness-secret-suite-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let mut adapter = factory(&root, "SecretStore").expect("secret fixture factory");
        adapter
            .call(
                &"conformance".parse().unwrap(),
                "get",
                &json!({"name":"token"}),
                Instant::now() + std::time::Duration::from_secs(1),
            )
            .expect("secret fixture first read");
        drop(adapter);
        let report = conformance(&root, "SecretStore");
        assert_eq!(report.len(), 6);
        assert!(report.iter().all(|v| v["result"] == "pass"));
        assert!(restart(&root, "SecretStore"));
        assert!(forced_timeout(&root, "SecretStore"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
