#![cfg(feature = "test-fixtures")]
use plugness_core::extension_runtime::{Declaration, Runtime, callback};
use serde_json::json;
use std::{path::PathBuf, time::Duration};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-ext-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("plugness_ext/fixture")).unwrap();
        std::fs::write(
            root.join("plugness_ext/fixture/extension.yaml"),
            b"fixture\n",
        )
        .unwrap();
        Self(root)
    }
    fn runtime(&self, mode: &str, resident: bool) -> Runtime {
        Runtime::new(Declaration::load(&self.0,&json!({"kind":"Extension","name":"fixture","spec":{"type":"rule","protocol":1,"run":[env!("CARGO_BIN_EXE_plugness-test-extension"),mode],"timeout":"250ms","mode":if resident{"resident"}else{"command"}}})).unwrap())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn request() -> serde_json::Value {
    json!({"protocol":1,"extension":"fixture","call_id":"one","type":"rule","request":{},"clock":"2026-12-02T00:00:00Z"})
}
#[test]
fn actual_command_resident_failures_and_hash_rechecks() {
    let fixture = Fixture::new();
    for resident in [false, true] {
        let mut runtime = fixture.runtime("normal", resident);
        for _ in 0..2 {
            assert_eq!(runtime.call(&request()).unwrap()["decision"], "allow");
        }
    }
    for mode in ["exit", "malformed", "extra", "stall"] {
        let mut runtime = fixture.runtime(mode, false);
        assert_eq!(
            runtime.rule(&request()).decision,
            plugness_ir::decision::Level::Deny,
            "{mode}"
        );
    }
    assert!(
        fixture
            .runtime("bad-protocol", true)
            .call(&request())
            .is_err()
    );
    let mut runtime = fixture.runtime("normal", true);
    std::fs::write(
        fixture.0.join("plugness_ext/fixture/extension.yaml"),
        b"tampered",
    )
    .unwrap();
    assert_eq!(runtime.call(&request()), Err("extension_hash_mismatch"));
}
#[test]
fn callback_shapes_timeout_and_no_relaxation() {
    assert!(
        callback(
            "rule",
            request(),
            Duration::from_secs(1),
            |_| json!({"decision":"allow","reason":"ok","extra":0})
        )
        .is_err()
    );
    assert_eq!(
        callback("rule", request(), Duration::from_millis(10), |_| {
            std::thread::sleep(Duration::from_millis(50));
            json!({"decision":"allow","reason":"late"})
        }),
        Err("extension_timeout")
    );
    use plugness_ir::decision::Level;
    for base in [Level::Allow, Level::Ask, Level::Deny] {
        for extra in [Level::Allow, Level::Ask, Level::Deny] {
            assert!(base.combine(extra) >= base);
            assert_eq!(base.combine(extra), extra.combine(base));
        }
    }
}
