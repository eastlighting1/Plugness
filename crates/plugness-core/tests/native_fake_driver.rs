#![cfg(feature = "test-support")]
use plugness_core::{
    native_fake_driver::NativeFakeDriver,
    session_driver::{Driver, HostEvent, StartContext},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new(script: Value) -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-native-driver-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("home")).unwrap();
        fs::write(root.join("script.json"), script.to_string()).unwrap();
        Self(root)
    }
    fn driver(&self) -> NativeFakeDriver {
        let binary = std::env::var_os("PLUGNESS_TEST_NATIVE_CODEX")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/debug")
                    .join(if cfg!(windows) {
                        "fake-codex.exe"
                    } else {
                        "fake-codex"
                    })
            });
        assert!(
            binary.is_file(),
            "build plugness-test-hosts (cargo build -p plugness-test-hosts) before test-support integration tests"
        );
        NativeFakeDriver::new(binary, self.0.join("script.json"), self.0.join("observed"))
    }
    fn start(&self, driver: &mut NativeFakeDriver) {
        assert!(
            driver
                .start(&StartContext {
                    session_id: "session",
                    workcell: &self.0,
                    host_directory: &self.0.join("home"),
                    brief: "brief",
                    resume_session: None
                })
                .unwrap()
                > 0
        );
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn native_child_inventory_compaction_injection_and_authoritative_completion() {
    let f = Fixture::new(
        json!({"tools":["Read"],"on_request":{"turn/start":[{"kind":"emit","method":"thread/compacted","params":{"threadId":"fake-thread"}},{"kind":"await_request","method":"turn/steer"},{"kind":"emit","method":"item/completed","params":{"item":{"id":"answer","type":"agentMessage","text":"{\"ok\":true}"}}},{"kind":"emit","method":"item/agentMessage/delta","params":{"itemId":"answer","delta":"corrupt-late-delta"}},{"kind":"emit","method":"turn/completed","params":{"turn":{"id":"turn-0","status":"completed"}}}]}}),
    );
    let mut driver = f.driver();
    f.start(&mut driver);
    assert_eq!(
        driver
            .loaded_tools(Duration::from_secs(1))
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        vec!["Read"]
    );
    driver
        .inject("<plugness-directive revision=1>initial</plugness-directive>")
        .unwrap();
    assert!(matches!(
        driver.next(Duration::from_secs(1)).unwrap(),
        HostEvent::Compacted
    ));
    driver
        .inject("<plugness-directive revision=1>reinjected</plugness-directive>")
        .unwrap();
    match driver.next(Duration::from_secs(1)).unwrap() {
        HostEvent::Submitted { output, .. } => assert_eq!(output, json!({"ok":true})),
        other => panic!("unexpected {other:?}"),
    };
    driver.stop().unwrap();
    driver.stop().unwrap();
    let traffic = fs::read_to_string(f.0.join("observed/observed.jsonl")).unwrap();
    assert!(traffic.contains("reinjected"));
    assert_eq!(
        fs::read_to_string(f.0.join("observed/model-requests.txt")).unwrap(),
        "1"
    );
}
#[test]
fn inventory_absence_fails_and_server_approval_is_one_time_denied() {
    let f = Fixture::new(
        json!({"on_request":{"turn/start":[{"kind":"request","id":"write","method":"item/fileChange/requestApproval","params":{"availableDecisions":["acceptForSession","decline"]},"action":{"write":"forbidden","content":"bad"}},{"kind":"emit","method":"item/completed","params":{"item":{"id":"answer","type":"agentMessage","text":"{}"}}},{"kind":"emit","method":"turn/completed","params":{"turn":{"id":"turn-0","status":"completed"}}}]}}),
    );
    let mut driver = f.driver();
    f.start(&mut driver);
    assert_eq!(
        driver
            .loaded_tools(Duration::from_millis(20))
            .unwrap_err()
            .reason,
        "tool_list_timeout"
    );
    driver.inject("task").unwrap();
    assert!(matches!(
        driver.next(Duration::from_secs(1)).unwrap(),
        HostEvent::Submitted { .. }
    ));
    driver.stop().unwrap();
    assert!(!f.0.join("observed/forbidden").exists());
}
