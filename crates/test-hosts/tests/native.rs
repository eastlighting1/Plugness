use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new(script: Value) -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "native-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("script.json"), script.to_string()).unwrap();
        Self(root)
    }
    fn command(&self, exe: &str) -> Command {
        let mut c = Command::new(exe);
        c.env("PLUGNESS_FAKE_SCRIPT", self.0.join("script.json"))
            .env("PLUGNESS_FAKE_OUTPUT", &self.0);
        c
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn exchange(f: &Fixture, requests: &[Value]) -> Vec<Value> {
    let mut child = f
        .command(env!("CARGO_BIN_EXE_fake-codex"))
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for v in requests {
        writeln!(stdin, "{v}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}
fn initialize() -> Value {
    json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"test"}}})
}
#[test]
fn native_versions_and_initialize_contract() {
    let f = Fixture::new(json!({"version":"9.8.7"}));
    for exe in [
        env!("CARGO_BIN_EXE_fake-codex"),
        env!("CARGO_BIN_EXE_fake-claude"),
    ] {
        let out = f.command(exe).arg("--version").output().unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "9.8.7");
    }
    let rows = exchange(
        &f,
        &[
            json!({"id":0,"method":"model/list"}),
            initialize(),
            initialize(),
            json!({"jsonrpc":"2.0","id":3,"method":"model/list"}),
        ],
    );
    assert!(rows[0]["error"].is_object());
    assert!(rows[1]["result"].is_object());
    assert!(rows[2]["error"].is_object());
    assert_eq!(rows[3]["id"], 3);
    assert!(rows.iter().all(|r| r.get("jsonrpc").is_none()));
    assert_eq!(
        fs::read_to_string(f.0.join("model-requests.txt")).unwrap(),
        "0"
    );
}
#[test]
fn approvals_gate_effects_and_preserve_event_order() {
    for decision in ["accept", "decline"] {
        let f = Fixture::new(
            json!({"on_request":{"turn/start":[{"kind":"request","id":"approval","method":"item/fileChange/requestApproval","params":{"availableDecisions":["accept","decline","acceptForSession"]},"action":{"write":"effect.txt","content":"written"}},{"kind":"emit","method":"item/completed","params":{"item":{"id":"x","text":"final"}}},{"kind":"emit","method":"item/agentMessage/delta","params":{"itemId":"x","delta":"late"}},{"kind":"emit","method":"turn/diff/updated","params":{"items":[]}}]}}),
        );
        let rows = exchange(
            &f,
            &[
                initialize(),
                json!({"id":2,"method":"turn/start"}),
                json!({"id":"approval","result":{"decision":decision}}),
            ],
        );
        assert_eq!(rows[1]["id"], 2);
        assert_eq!(rows[2]["id"], "approval");
        assert_eq!(rows[4]["method"], "item/completed");
        assert_eq!(rows[5]["method"], "item/agentMessage/delta");
        assert_eq!(rows[6]["params"]["items"], json!([]));
        assert_eq!(f.0.join("effect.txt").exists(), decision == "accept");
        assert_eq!(
            fs::read_to_string(f.0.join("model-requests.txt")).unwrap(),
            "1"
        );
    }
}
#[test]
fn no_approval_variant_and_error_categories() {
    let categories = [
        "ContextWindowExceeded",
        "UsageLimitExceeded",
        "Unauthorized",
        "SandboxError",
        "ResponseStreamDisconnected",
        "BadRequest",
        "future-category",
    ];
    let mut steps =
        vec![json!({"kind":"action","action":{"write":"bypass.txt","content":"uncontrolled"}})];
    steps.extend(
        categories
            .iter()
            .map(|c| json!({"kind":"emit","method":"error","params":{"category":c}})),
    );
    let f = Fixture::new(json!({"on_request":{"thread/start":steps}}));
    let rows = exchange(&f, &[initialize(), json!({"id":2,"method":"thread/start"})]);
    assert!(f.0.join("bypass.txt").is_file());
    for (i, c) in categories.iter().enumerate() {
        assert_eq!(rows[i + 2]["params"]["category"], *c);
    }
}
#[test]
fn shared_agent_script_and_sentinel_toolkit() {
    let f = Fixture::new(
        json!({"format":"agent-script/1","turns":[{"actions":[{"tool":"Write","args":{"path":"a"},"effect":{"write":"a","content":"done"}}],"final":"complete"}]}),
    );
    let rows = exchange(
        &f,
        &[
            initialize(),
            json!({"id":2,"method":"turn/start"}),
            json!({"id":"approval-1-0","result":{"decision":"decline"}}),
        ],
    );
    assert!(!f.0.join("a").exists());
    assert_eq!(rows.last().unwrap()["method"], "turn/completed");
    let sentinel = plugness_test_hosts::sentinel("native");
    plugness_test_hosts::assert_absent(b"redacted", &sentinel);
    assert!(
        std::panic::catch_unwind(|| plugness_test_hosts::assert_absent(
            sentinel.as_bytes(),
            &sentinel
        ))
        .is_err()
    );
}
