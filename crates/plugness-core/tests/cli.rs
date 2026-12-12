use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn run(root: &Root, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plugness"))
        .arg("--root")
        .arg(&root.0)
        .args(args)
        .env_remove("PLUGNESS_ROOT")
        .env_remove("PLUGNESS_DOMAIN")
        .output()
        .unwrap()
}
fn input() -> Value {
    json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
    "resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]})
}
#[test]
fn executable_validates_exact_json_and_emits_configuration_diagnostics_without_writes() {
    let root = Root::new();
    let mut value = input();
    fs::write(
        root.0.join("config.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    let args = [
        "validate",
        "--frontend",
        "ir",
        "--ir",
        "config.json",
        "--json",
    ];
    let output = run(&root, &args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.ends_with(b"\n"));
    assert!(output.stderr.is_empty());
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["schema"], 1);
    assert_eq!(envelope["status"], "ok");
    assert_eq!(envelope["data"]["counts"]["Project"], 1);
    assert!(
        envelope["data"]["snapshot_id"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );
    assert!(!root.0.join(".plugness").exists());
    value["resources"][0]["spec"]["unknown"] = json!(true);
    fs::write(
        root.0.join("config.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    let output = run(&root, &args);
    assert_eq!(output.status.code(), Some(3));
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["status"], "error");
    assert!(
        envelope["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["code"] == "PLG-3104" && item["more"] == "plugness explain PLG-3104")
    );
    let human = run(&root, &args[..args.len() - 1]);
    assert_eq!(human.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&human.stderr).contains("PLG-3104"));
    assert!(!root.0.join(".plugness").exists());
}
#[test]
fn executable_usage_explanation_and_explicit_unsupported_options() {
    let root = Root::new();
    let usage = run(&root, &["validate", "--frontend", "ir", "--json"]);
    assert_eq!(usage.status.code(), Some(2));
    assert_eq!(
        serde_json::from_slice::<Value>(&usage.stdout).unwrap()["status"],
        "error"
    );
    assert!(String::from_utf8_lossy(&usage.stderr).contains("Usage:"));
    let explained = run(&root, &["explain", "PLG-3005", "--json"]);
    assert_eq!(explained.status.code(), Some(0));
    assert!(
        serde_json::from_slice::<Value>(&explained.stdout).unwrap()["data"]["example"].is_string()
    );
    let unsupported = run(
        &root,
        &[
            "validate",
            "--frontend",
            "ir",
            "--ir",
            "config.json",
            "--reproduce",
            "--json",
        ],
    );
    assert_eq!(unsupported.status.code(), Some(1));
    assert_eq!(
        serde_json::from_slice::<Value>(&unsupported.stdout).unwrap()["status"],
        "error"
    );
    assert!(!root.0.join(".plugness").exists());
}

// verifies: IF-CLI-02

#[test]
fn root_selection_uses_nearest_entry_and_explicit_over_environment() {
    let root = Root::new();
    fs::write(root.0.join("plugness.yaml"), b"fixture").unwrap();
    let inner = root.0.join("inner");
    let leaf = inner.join("leaf");
    fs::create_dir_all(&leaf).unwrap();
    fs::write(inner.join("plugness.onto.ttl"), b"fixture").unwrap();
    let select = plugness_core::cli_operation::project_root;
    assert_eq!(
        select(&leaf, None, None).unwrap(),
        inner.canonicalize().unwrap()
    );
    assert_eq!(
        select(&leaf, None, Some(&root.0)).unwrap(),
        root.0.canonicalize().unwrap()
    );
    assert_eq!(
        select(&leaf, Some(&inner), Some(&root.0)).unwrap(),
        inner.canonicalize().unwrap()
    );
    assert!(select(&leaf, Some(&root.0.join("missing")), Some(&root.0)).is_err());
}

#[test]
fn core_explanation_is_available_without_project_or_installation_files() {
    let root = Root::new();
    let output = Command::new(env!("CARGO_BIN_EXE_plugness"))
        .current_dir(&root.0)
        .args(["explain", "PLG-3005", "--json"])
        .env_remove("PLUGNESS_ROOT")
        .env_remove("PLUGNESS_DOMAIN")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    let data = &envelope["data"];
    assert_eq!(data["owner"], "core");
    assert_eq!(data["code"], "PLG-3005");
    assert!(data["cause"].is_string());
    assert!(data["resolution"].is_string());
    assert!(data["example"].is_string());
    assert!(data.get("fix").is_none());
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
}

#[test]
fn missing_host_inventory_does_not_hide_missing_secret_grants() {
    let root = Root::new();
    let mut value = input();
    value["resources"].as_array_mut().unwrap().extend([
        json!({"kind":"Connector","name":"db","spec":{"type":"sql","driver":"sqlite","target":"secret://db","tools":[{"name":"lookup","description":"Lookup","input":{"type":"object"},"returns":["output"],"query":"SELECT 1"}]}}),
        json!({"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":["db.lookup"],"shield":[]}}),
    ]);
    fs::write(
        root.0.join("config.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    let output = run(
        &root,
        &[
            "validate",
            "--frontend",
            "ir",
            "--ir",
            "config.json",
            "--json",
        ],
    );
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        output.status.code(),
        Some(3),
        "{envelope}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        envelope["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["code"] == "PLG-4005"),
        "{envelope}"
    );
    assert!(!root.0.join(".plugness").exists());
}

#[test]
fn missing_host_inventory_only_defers_unknown_builtin_tools() {
    let root = Root::new();
    for (tool, exit, expect_missing_reference) in [("Read", 1, false), ("missing.call", 3, true)] {
        let mut value = input();
        value["resources"].as_array_mut().unwrap().push(json!({"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[tool],"shield":[]}}));
        fs::write(
            root.0.join("config.json"),
            serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();
        let output = run(
            &root,
            &[
                "validate",
                "--frontend",
                "ir",
                "--ir",
                "config.json",
                "--json",
            ],
        );
        let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.code(), Some(exit), "{envelope}");
        assert_eq!(
            envelope["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["code"] == "PLG-4001"),
            expect_missing_reference,
            "{envelope}"
        );
        if !expect_missing_reference {
            assert_eq!(
                envelope["data"]["reason"],
                "host tool inventory unavailable"
            );
        }
    }
    assert!(!root.0.join(".plugness").exists());
}

#[test]
#[cfg(feature = "test-fixtures")]
fn installed_cli_routes_frontend_explanations_and_checks_capabilities() {
    use sha2::{Digest, Sha256};
    let root = Root::new();
    let bundle = root.0.join("bundle");
    fs::create_dir(&bundle).unwrap();
    let cli = bundle.join(if cfg!(windows) {
        "plugness.exe"
    } else {
        "plugness"
    });
    let frontend = bundle.join(if cfg!(windows) {
        "plugness-frontend-fake.exe"
    } else {
        "plugness-frontend-fake"
    });
    fs::copy(env!("CARGO_BIN_EXE_plugness"), &cli).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_plugness-test-frontend"), &frontend).unwrap();
    let hash = format!("{:x}", Sha256::digest(fs::read(&frontend).unwrap()));
    fs::write(bundle.join("frontends.lock"), serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":plugness_core::frontend_launch::platform().unwrap(),"sha256":hash}]})).unwrap()).unwrap();
    fs::write(root.0.join("fake-log-methods.txt"), b"").unwrap();
    let run = |mode: &str| {
        fs::write(root.0.join("fake-mode.txt"), mode).unwrap();
        fs::write(root.0.join("fake-methods.log"), b"").unwrap();
        let output = Command::new(&cli)
            .arg("--root")
            .arg(&root.0)
            .args(["explain", "PLG-1001", "--json"])
            .env_remove("PLUGNESS_ROOT")
            .env_remove("PLUGNESS_DOMAIN")
            .output()
            .unwrap();
        let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
        let methods = fs::read_to_string(root.0.join("fake-methods.log")).unwrap();
        (output.status.code(), envelope, methods)
    };
    let (exit, envelope, methods) = run("inspect");
    assert_eq!(exit, Some(0), "{envelope}");
    assert_eq!(
        envelope["data"],
        json!({"code":"PLG-1001","cause":"cause","resolution":"fix","example":"","owner":"frontend"})
    );
    assert!(methods.lines().any(|method| method == "explain"));
    assert!(!methods.lines().any(|method| method == "compile"));
    let (exit, envelope, methods) = run("explain-unsupported");
    assert_eq!(exit, Some(1), "{envelope}");
    assert_eq!(envelope["data"]["reason"], "frontend_op_unsupported");
    assert!(!methods.lines().any(|method| method == "explain"));
    let (exit, envelope, _) = run("inspect-bad");
    assert_eq!(exit, Some(3), "{envelope}");
    assert!(
        envelope["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["code"] == "PLG-8302")
    );
    let (exit, envelope, _) = run("inspect-unknown-code");
    assert_eq!(exit, Some(3), "{envelope}");
    assert_eq!(envelope["data"]["reason"], "unknown_code");
    assert!(!envelope.to_string().contains("untrusted remote text"));
    assert!(!root.0.join(".plugness").exists());
}

#[test]
#[cfg(feature = "test-fixtures")]
fn installed_cli_drives_locked_frontend_and_preserves_failure_codes() {
    use sha2::{Digest, Sha256};
    let root = Root::new();
    let bundle = root.0.join("bundle");
    fs::create_dir(&bundle).unwrap();
    let cli = bundle.join(if cfg!(windows) {
        "plugness.exe"
    } else {
        "plugness"
    });
    let frontend = bundle.join(if cfg!(windows) {
        "plugness-frontend-fake.exe"
    } else {
        "plugness-frontend-fake"
    });
    fs::copy(env!("CARGO_BIN_EXE_plugness"), &cli).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_plugness-test-frontend"), &frontend).unwrap();
    let hash = format!("{:x}", Sha256::digest(fs::read(&frontend).unwrap()));
    let lock = |hash: &str| {
        json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0",
        "platform":plugness_core::frontend_launch::platform().unwrap(),"sha256":hash}]})
    };
    fs::write(
        bundle.join("frontends.lock"),
        serde_json::to_vec(&lock(&hash)).unwrap(),
    )
    .unwrap();
    let run = |mode: &str, reproduce: bool| {
        fs::write(root.0.join("fake-mode.txt"), mode).unwrap();
        let mut command = Command::new(&cli);
        command
            .arg("--root")
            .arg(&root.0)
            .args(["validate", "--frontend", "fake", "--json"])
            .env_remove("PLUGNESS_ROOT")
            .env_remove("PLUGNESS_DOMAIN");
        if reproduce {
            command.arg("--reproduce");
        }
        let output = command.output().unwrap();
        let envelope: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "{error}: {} / {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        });
        (output.status.code(), envelope)
    };
    let (exit, envelope) = run("ir", true);
    assert_eq!(exit, Some(0), "{envelope}");
    assert_eq!(envelope["data"]["frontend"]["name"], "fake");
    assert_eq!(envelope["data"]["reproduced"], true);
    for (mode, reproduce, code) in [
        ("bad-ir", false, "PLG-3104"),
        ("bad-ir", true, "PLG-3104"),
        ("nondeterministic", true, "PLG-8101"),
        ("no-entry", false, "PLG-8301"),
    ] {
        let (exit, envelope) = run(mode, reproduce);
        assert_eq!(exit, Some(3), "{envelope}");
        assert!(
            envelope["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["code"] == code),
            "{envelope}"
        );
    }
    let (exit, envelope) = run("stale-input", false);
    assert_eq!(exit, Some(3));
    assert_eq!(envelope["data"]["source_changes"], 1);
    let (exit, envelope) = run("missing-input", false);
    assert_eq!(exit, Some(3));
    assert_eq!(envelope["data"]["source_read_failures"], 1);
    fs::write(
        bundle.join("frontends.lock"),
        serde_json::to_vec(&lock(&"0".repeat(64))).unwrap(),
    )
    .unwrap();
    let (exit, envelope) = run("ir", false);
    assert_eq!(exit, Some(3));
    assert!(
        envelope["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["code"] == "PLG-8102")
    );
    assert!(!root.0.join(".plugness").exists());
}
