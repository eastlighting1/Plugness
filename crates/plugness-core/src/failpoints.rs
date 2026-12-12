//! Test-build-only named faults. Production does not read a file or environment.
#[inline]
pub const fn enabled() -> bool {
    cfg!(feature = "failpoints")
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Error(String),
    DiskFull,
    DropConnection,
    Corrupt(String),
}
impl Fault {
    pub fn reason(&self) -> &'static str {
        match self {
            Self::DiskFull => "disk_full",
            Self::DropConnection => "connection_dropped",
            Self::Corrupt(_) => "injected_corruption",
            Self::Error(_) => "injected_error",
        }
    }
}
#[inline]
pub fn hit(name: &str) -> Result<(), Fault> {
    #[cfg(feature = "failpoints")]
    {
        active::hit(name)
    }
    #[cfg(not(feature = "failpoints"))]
    {
        let _ = name;
        Ok(())
    }
}
/// Buffer corruption is explicit, so a corruption action cannot silently become
/// success at a call site which has no corruptible data.
pub fn corrupt(name: &str, bytes: &mut Vec<u8>) -> Result<(), Fault> {
    match hit(name) {
        Err(Fault::Corrupt(mode)) => match mode.as_str() {
            "truncate" => {
                bytes.truncate(bytes.len() / 2);
                Ok(())
            }
            "flip-byte" => {
                if let Some(b) = bytes.first_mut() {
                    *b ^= 1;
                }
                Ok(())
            }
            "hash" | "old-revision" | "schema" => {
                let mut value = plugness_ir::document::parse_unique_json(bytes)
                    .map_err(|_| Fault::Corrupt(mode.clone()))?;
                match mode.as_str() {
                    "hash" => value["sha256"] = serde_json::json!("0".repeat(64)),
                    "old-revision" => {
                        value["revision"] = serde_json::json!(
                            value["revision"].as_u64().unwrap_or(0).saturating_sub(1)
                        )
                    }
                    _ => value["plugness_live"] = serde_json::json!(999),
                };
                *bytes = serde_json::to_vec(&value).map_err(|_| Fault::Corrupt(mode))?;
                Ok(())
            }
            _ => Err(Fault::Corrupt(mode)),
        },
        other => other,
    }
}
/// VT-FLT-02 orchestration self-check. Observations still have to be produced by
/// the real scenario; this schema check is not evidence that an invariant held.
#[cfg(feature = "failpoints")]
pub fn validate_recovery_report(report: &serde_json::Value) -> Result<(), &'static str> {
    if report["setup"] != true || report["fault_observed"] != true {
        return Err("fault_not_exercised");
    }
    if report["armed"]
        .as_array()
        .is_none_or(|a| a.len() != 1 || a[0].as_str().is_none_or(|s| !s.starts_with("FP-")))
    {
        return Err("exactly_one_fault_required");
    }
    if report["restarted"] != true {
        return Err("restart_required");
    }
    let before = report["process_before"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("process_identity_required")?;
    let after = report["process_after"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("process_identity_required")?;
    if before == after {
        return Err("restart_required");
    }
    if report["elapsed_ms"].as_u64().is_none_or(|n| n > 120000) {
        return Err("fault_test_timeout");
    }
    for id in ["I1", "I2", "I3", "I4", "I5", "I6"] {
        if report["invariants"][id] != true {
            return Err("invariant_not_verified");
        }
    }
    if report["recoverable"].as_bool().is_none() {
        return Err("recovery_class_required");
    }
    if report["recoverable"] == true && report["retry_completed"] != true {
        return Err("retry_required");
    }
    Ok(())
}
#[cfg(feature = "failpoints")]
mod active {
    use super::Fault;
    use std::{
        collections::BTreeMap,
        io::Read,
        path::Path,
        sync::{Mutex, OnceLock},
    };
    static HITS: OnceLock<Mutex<BTreeMap<String, u64>>> = OnceLock::new();
    pub(super) fn hit(name: &str) -> Result<(), Fault> {
        let Some(home) = std::env::var_os("PLUGNESS_HOME") else {
            return Ok(());
        };
        at(Path::new(&home), name)
    }
    pub(super) fn at(home: &Path, name: &str) -> Result<(), Fault> {
        if !name.starts_with("FP-")
            || name.len() > 128
            || !name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(Fault::Error("invalid_failpoint_name".into()));
        }
        let path = home.join("failpoints.json");
        if !path.exists() {
            return Ok(());
        }
        let directory =
            plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(home))
                .map_err(|_| Fault::Error("unsafe_failpoint_home".into()))?;
        let file = directory
            .open_file("failpoints.json")
            .map_err(|_| Fault::Error("unsafe_failpoints".into()))?;
        let mut bytes = Vec::new();
        file.take(65537)
            .read_to_end(&mut bytes)
            .map_err(|_| Fault::Error("failpoint_read".into()))?;
        if bytes.len() > 65536 {
            return Err(Fault::Error("failpoint_limit".into()));
        }
        let config = plugness_ir::document::parse_unique_json(&bytes)
            .map_err(|_| Fault::Error("failpoint_json".into()))?;
        let map = config
            .as_object()
            .filter(|m| m.len() <= 128)
            .ok_or_else(|| Fault::Error("failpoint_shape".into()))?;
        let Some(entry) = map.get(name) else {
            return Ok(());
        };
        let nth = entry["nth"]
            .as_u64()
            .filter(|n| *n > 0 && *n <= 1_000_000)
            .ok_or_else(|| Fault::Error("failpoint_nth".into()))?;
        if entry.as_object().is_none_or(|o| o.len() != 2) {
            return Err(Fault::Error("failpoint_shape".into()));
        }
        let action = entry["action"]
            .as_str()
            .filter(|s| s.len() <= 128)
            .ok_or_else(|| Fault::Error("failpoint_action".into()))?;
        let key = format!(
            "{}:{}:{name}",
            directory.path().display(),
            plugness_ir::canonical::sha256_hex(&bytes)
        );
        let mut counts = HITS
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| Fault::Error("failpoint_lock".into()))?;
        if counts.len() >= 1024 && !counts.contains_key(&key) {
            return Err(Fault::Error("failpoint_capacity".into()));
        }
        let count = counts.entry(key).or_default();
        *count = count.saturating_add(1);
        let fire = *count == nth;
        drop(counts);
        if !fire {
            return Ok(());
        }
        // A flushed witness distinguishes an injected kill from a test panic.
        eprintln!("PLUGNESS_FAILPOINT_FIRED {name} {action}");
        {
            use std::io::Write;
            let _ = std::io::stderr().flush();
        }
        match action {
            "kill" => kill(),
            "diskfull" => Err(Fault::DiskFull),
            "dropconn" => Err(Fault::DropConnection),
            _ => {
                if let Some(ms) = action
                    .strip_prefix("delay(")
                    .and_then(|a| a.strip_suffix(')'))
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|n| *n <= 60_000)
                {
                    std::thread::sleep(std::time::Duration::from_millis(ms));
                    return Ok(());
                }
                for (prefix, is_corrupt) in [("error(", false), ("corrupt(", true)] {
                    if let Some(kind) = action
                        .strip_prefix(prefix)
                        .and_then(|s| s.strip_suffix(')'))
                        .filter(|s| {
                            !s.is_empty()
                                && s.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                        })
                    {
                        return Err(if is_corrupt {
                            Fault::Corrupt(kind.into())
                        } else {
                            Fault::Error(kind.into())
                        });
                    }
                }
                Err(Fault::Error("failpoint_action".into()))
            }
        }
    }
    fn kill() -> ! {
        #[cfg(windows)]
        let result = std::process::Command::new("taskkill.exe")
            .args(["/F", "/PID", &std::process::id().to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        #[cfg(not(windows))]
        let result = std::process::Command::new("kill")
            .args(["-KILL", &std::process::id().to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let _ = result;
        std::process::abort()
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn vt_flt_02_recovery_harness_rejects_skipped_restart_and_invariants() {
            let report = serde_json::json!({"setup":true,"armed":["FP-TRL-APPEND"],"fault_observed":true,"restarted":true,"process_before":1,"process_after":2,"elapsed_ms":50,"invariants":{"I1":true,"I2":true,"I3":true,"I4":true,"I5":true,"I6":true},"recoverable":true,"retry_completed":true});
            assert!(crate::failpoints::validate_recovery_report(&report).is_ok());
            let mut skipped = report.clone();
            skipped["restarted"] = serde_json::json!(false);
            assert_eq!(
                crate::failpoints::validate_recovery_report(&skipped),
                Err("restart_required")
            );
            let mut skipped = report.clone();
            skipped["invariants"].as_object_mut().unwrap().remove("I3");
            assert_eq!(
                crate::failpoints::validate_recovery_report(&skipped),
                Err("invariant_not_verified")
            );
            let mut skipped = report;
            skipped["retry_completed"] = serde_json::json!(false);
            assert_eq!(
                crate::failpoints::validate_recovery_report(&skipped),
                Err("retry_required")
            );
        }
        #[test]
        #[ignore = "subprocess fixture"]
        fn kill_child() {
            let home = std::env::var_os("PLUGNESS_HOME").unwrap();
            let domain = "default".parse().unwrap();
            let mut store =
                crate::sqlite_store::Store::open(Path::new(&home), &domain, Default::default())
                    .unwrap();
            std::fs::write(Path::new(&home).join("ready"), b"ready").unwrap();
            store
                .append_event_with_secrets(
                    &domain,
                    plugness_ir::trail_record::Event {
                        kind: "host_event".into(),
                        time: 1,
                        session: None,
                        task: None,
                        attempt: None,
                        actor: "plugness".into(),
                        live_revision: 0,
                        payload: serde_json::json!({"test":true}),
                    },
                    &[],
                    crate::trail_store::PayloadStorage::Full,
                )
                .unwrap();
            std::fs::write(Path::new(&home).join("survived"), b"unexpected").unwrap();
        }
        #[test]
        fn vt_flt_14_kill_inside_trail_transaction_recovers_atomically() {
            let root = std::env::temp_dir().join(format!(
                "plugness-failpoint-kill-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let directory = plugness_platform::PrivateDirectory::create(&root).unwrap();
            directory
                .replace_file(
                    "failpoints.json",
                    br#"{"FP-TRL-APPEND":{"action":"kill","nth":1}}"#,
                )
                .unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "failpoints::active::tests::kill_child",
                    "--ignored",
                    "--nocapture",
                ])
                .env("PLUGNESS_HOME", &root)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(!status.success());
            assert_ne!(status.code(), Some(101));
            assert!(root.join("ready").is_file());
            assert!(!root.join("survived").exists());
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                assert_eq!(status.signal(), Some(9));
            }
            let domain = "default".parse().unwrap();
            let mut store =
                crate::sqlite_store::Store::open(&root, &domain, Default::default()).unwrap();
            let count: i64 = store
                .connection
                .query_row("SELECT count(*) FROM trail", [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 0);
            store
                .append_event_with_secrets(
                    &domain,
                    plugness_ir::trail_record::Event {
                        kind: "host_event".into(),
                        time: 2,
                        session: None,
                        task: None,
                        attempt: None,
                        actor: "plugness".into(),
                        live_revision: 0,
                        payload: serde_json::json!({"recovered":true}),
                    },
                    &[],
                    crate::trail_store::PayloadStorage::Full,
                )
                .unwrap();
            assert_eq!(
                store
                    .query_trail(&domain, &crate::trail_store::Query::default())
                    .unwrap()
                    .records
                    .len(),
                1
            );
            drop(store);
            drop(directory);
            std::fs::remove_dir_all(root).unwrap();
        }
        #[test]
        fn nth_error_delay_corruption_diskfull_and_dropconn() {
            let root = std::env::temp_dir().join(format!(
                "plugness-failpoints-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let dir = plugness_platform::PrivateDirectory::create(&root).unwrap();
            for (index, action) in [
                "error(io)",
                "delay(2)",
                "corrupt(flip-byte)",
                "diskfull",
                "dropconn",
            ]
            .iter()
            .enumerate()
            {
                let name = format!("FP-TEST-{index}");
                let bytes =
                    serde_json::to_vec(&serde_json::json!({&name:{"action":action,"nth":2}}))
                        .unwrap();
                dir.replace_file("failpoints.json", &bytes).unwrap();
                assert_eq!(at(&root, &name), Ok(()));
                let result = at(&root, &name);
                if *action == "delay(2)" {
                    assert!(result.is_ok());
                } else {
                    assert!(result.is_err());
                }
                assert_eq!(at(&root, &name), Ok(()));
            }
            drop(dir);
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
#[cfg(all(test, not(feature = "failpoints")))]
mod tests {
    #[test]
    fn release_path_is_disabled() {
        assert!(!super::enabled());
        assert!(super::hit("anything").is_ok());
    }
}
