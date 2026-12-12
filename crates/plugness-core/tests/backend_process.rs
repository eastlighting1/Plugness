#![cfg(feature = "test-fixtures")]
use plugness_core::{
    backend::{self, Adapter},
    backend_process::Process,
};
use serde_json::json;
use std::{
    path::Path,
    time::{Duration, Instant},
};
fn spawn(mode: &str) -> Result<Process, backend::Error> {
    Process::spawn(
        Path::new(env!("CARGO_BIN_EXE_plugness-test-backend")),
        &[mode.into()],
        &std::env::current_dir().unwrap().canonicalize().unwrap(),
        &[],
        "CacheStore",
        &["stats"],
    )
}
#[test]
fn backend_handshake_domain_error_redaction_and_timeout() {
    assert!(spawn("bad-protocol").is_err());
    let mut process = spawn("normal").unwrap();
    assert_eq!(process.handshake()["name"], "fixture");
    assert_eq!(
        backend::dispatch(
            &mut process,
            "CacheStore.stats",
            &json!({"domain":"default"})
        )
        .unwrap()["domain"],
        "default"
    );
    assert_eq!(
        backend::dispatch(&mut process, "CacheStore.stats", &json!({}))
            .unwrap_err()
            .code,
        -32602
    );
    let mut process = spawn("error").unwrap();
    let error = backend::dispatch(
        &mut process,
        "CacheStore.stats",
        &json!({"domain":"default"}),
    )
    .unwrap_err();
    assert_eq!(error.reason, "backend_unavailable");
    assert!(!error.wire().to_string().contains("sentinel"));
    let mut process = spawn("stall").unwrap();
    let start = Instant::now();
    assert_eq!(
        process
            .call(
                &"default".parse().unwrap(),
                "stats",
                &json!({}),
                start + Duration::from_millis(25)
            )
            .unwrap_err()
            .reason,
        "timeout"
    );
    assert!(process.is_closed());
    assert!(start.elapsed() < Duration::from_secs(1));
}
struct Fixtures {
    root: std::path::PathBuf,
}
impl Fixtures {
    fn child(&self, mode: &str) -> Process {
        Process::spawn(
            Path::new(env!("CARGO_BIN_EXE_plugness-test-backend")),
            &[mode.into()],
            &self.root,
            &[],
            "CacheStore",
            &["stats", "put", "get"],
        )
        .unwrap()
    }
}
impl plugness_core::backend_conformance::Fixtures for Fixtures {
    fn timeout(&mut self) -> bool {
        let mut child = self.child("stall");
        let start = Instant::now();
        child
            .call(
                &"default".parse().unwrap(),
                "stats",
                &json!({}),
                start + Duration::from_millis(20),
            )
            .is_err_and(|e| e.reason == "timeout")
            && child.is_closed()
            && start.elapsed() < Duration::from_secs(1)
    }
    fn secret_output(&mut self) -> bool {
        let mut child = self.child("error");
        backend::dispatch(&mut child, "CacheStore.stats", &json!({"domain":"default"}))
            .is_err_and(|e| !e.wire().to_string().contains("sentinel-super-secret"))
    }
    fn restart(&mut self) -> bool {
        let request = json!({"domain":"default","value":{"persisted":42}});
        {
            let mut child = self.child("normal");
            if backend::dispatch(&mut child, "CacheStore.put", &request).is_err() {
                return false;
            }
        }
        let mut child = self.child("normal");
        backend::dispatch(&mut child, "CacheStore.get", &json!({"domain":"default"}))
            .is_ok_and(|value| value["value"]["persisted"] == 42)
    }
}
#[test]
fn common_suite_runs_real_child_fault_and_restart_fixtures() {
    let path = std::env::temp_dir().join(format!("plugness-backend-suite-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let root = path.canonicalize().unwrap();
    let mut fixtures = Fixtures { root: root.clone() };
    let mut adapter = fixtures.child("normal");
    let result = plugness_core::backend_conformance::common(&mut adapter, &mut fixtures);
    assert_eq!(result["passed"], true);
    assert_eq!(result["tests"].as_array().unwrap().len(), 7);
    drop(adapter);
    drop(fixtures);
    assert_eq!(
        root.parent().unwrap(),
        std::env::temp_dir().canonicalize().unwrap()
    );
    std::fs::remove_dir_all(root).unwrap();
}
