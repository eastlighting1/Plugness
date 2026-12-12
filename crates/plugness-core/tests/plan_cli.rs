#![cfg(feature = "test-fixtures")]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, process::Command};

struct Fixture {
    root: PathBuf,
    cli: PathBuf,
    bundle: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("plugness-plan-cli-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let bundle = root.join("bundle");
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
        let hash = format!("{:x}", Sha256::digest(fs::read(frontend).unwrap()));
        fs::write(bundle.join("frontends.lock"), serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":plugness_core::frontend_launch::platform().unwrap(),"sha256":hash}]})).unwrap()).unwrap();
        Self { root, cli, bundle }
    }
    fn run(&self, mode: &str, args: &[&str]) -> (i32, Value) {
        fs::write(self.root.join("fake-mode.txt"), mode).unwrap();
        let output = Command::new(&self.cli)
            .arg("--root")
            .arg(&self.root)
            .args(args)
            .arg("--json")
            .env_remove("PLUGNESS_ROOT")
            .env_remove("PLUGNESS_DOMAIN")
            .output()
            .unwrap();
        let value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "{error}: {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        });
        (output.status.code().unwrap(), value)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn installed_plan_routes_usage_configuration_host_errors_and_incomplete_evidence_without_writes() {
    let fixture = Fixture::new();
    for args in [
        vec!["plan"],
        vec!["plan", "--host", "other"],
        vec!["plan", "--host", "claude", "--reproduce"],
    ] {
        assert_eq!(fixture.run("plan-ir", &args).0, 2);
    }
    let args = ["plan", "--host", "claude", "--blueprint", "worker"];
    let (exit, envelope) = fixture.run("plan-ir", &args);
    assert_eq!(exit, 4, "{envelope}");
    assert!(
        envelope["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["code"] == "PLG-7005")
    );
    fs::create_dir(fixture.bundle.join("hosts")).unwrap();
    fs::write(fixture.bundle.join("hosts/claude.yaml"), "formatVersion: 1\nprofile:\n  host: claude\n  manifest_version: synthetic-v1\n  version_range: {min: null, max: null}\n  achievable: {EGR: L1, FNC: L1, POL: L1}\n  hook_timeout: 5s\n  tools: []\n  instruction_limit: 8192\n  class_support: {models: [m], efforts: [high]}\n  hook_bindings: [{event: PreToolUse, matcher: '*', timeout_seconds: 2}]\n  permission_bindings: [{category: deny, rule: Bash(rm *)}]\ninput_extractors: []\npayload_fields: {}\ncontrolled_options: []\n").unwrap();
    let original = b"User guidance\r\nKeep these bytes.\r\n";
    fs::write(fixture.root.join("CLAUDE.md"), original).unwrap();
    for (mode, expected_exit, expected_code) in [
        ("bad-ir", 3, "PLG-3104"),
        ("plan-shortfall", 4, "PLG-7001"),
        ("plan-class-error", 4, "PLG-7011"),
    ] {
        let (exit, envelope) = fixture.run(mode, &args);
        assert_eq!(exit, expected_exit, "{envelope}");
        assert!(
            envelope["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["code"] == expected_code),
            "{envelope}"
        );
        assert_eq!(fs::read(fixture.root.join("CLAUDE.md")).unwrap(), original);
        assert!(!fixture.root.join(".plugness").exists());
    }
    let (exit, envelope) = fixture.run("plan-ir", &args);
    assert_eq!(exit, 1, "{envelope}");
    assert_eq!(envelope["status"], "error");
    assert_eq!(envelope["data"]["reason"], "plan_evidence_incomplete");
    assert!(envelope["data"]["inspection"].is_object());
    assert!(
        envelope["data"]["inspection"]["partial_files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["path"] == ".claude/settings.json"
                && file["action"] == "create"
                && file["managed"] == "entries")
    );
    assert!(
        envelope["data"]["inspection"]["partial_files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["path"] == ".mcp.json"
                && file["action"] == "create"
                && file["managed"] == "entries")
    );
    assert_eq!(fs::read(fixture.root.join("CLAUDE.md")).unwrap(), original);
    assert!(!fixture.root.join(".plugness").exists());
    assert!(!fixture.root.join(".claude").exists());
    assert!(!fixture.root.join(".mcp.json").exists());
    for flags in [
        vec!["--dry-run"],
        vec!["--yes"],
        vec!["--yes", "--dry-run"],
        vec![],
    ] {
        let mut args = vec!["apply", "--host", "claude", "--blueprint", "worker"];
        args.extend(flags.iter().copied());
        let (exit, envelope) = fixture.run("plan-ir", &args);
        assert_eq!(exit, 1, "{envelope}");
        assert_eq!(envelope["data"]["apply"]["written"], false);
        assert_eq!(
            envelope["data"]["apply"]["dry_run"],
            flags.contains(&"--dry-run")
        );
        assert!(
            envelope["data"]["inspection"]["partial_files"]
                .as_array()
                .unwrap()
                .len()
                >= 3
        );
        assert!(!fixture.root.join(".plugness").exists());
        assert!(!fixture.root.join(".claude").exists());
        assert!(!fixture.root.join(".mcp.json").exists());
        assert_eq!(fs::read(fixture.root.join("CLAUDE.md")).unwrap(), original);
    }
    assert_eq!(
        fixture
            .run("plan-ir", &["apply", "--host", "claude", "--set", "x=y"])
            .0,
        2
    );
    assert_eq!(
        fixture
            .run("plan-shortfall", &["apply", "--host", "claude", "--yes"])
            .0,
        4
    );
    fs::write(fixture.root.join("fake-log-compile.txt"), "").unwrap();
    let (exit, _) = fixture.run(
        "plan-ir",
        &[
            "--domain",
            "default",
            "plan",
            "--host",
            "claude",
            "--blueprint",
            "worker",
            "--set",
            "spec.instructions=first",
            "--set",
            "spec.instructions=second",
        ],
    );
    assert_eq!(exit, 1);
    let params: Value =
        serde_json::from_slice(&fs::read(fixture.root.join("fake-compile.json")).unwrap()).unwrap();
    assert_eq!(
        params["selector"],
        json!({"domain":"default","blueprint":"worker"})
    );
    assert_eq!(
        params["args"]["set"],
        json!(["spec.instructions=first", "spec.instructions=second"])
    );
    fs::write(fixture.bundle.join("hosts/codex.yaml"), "formatVersion: 1\nprofile:\n  host: codex\n  manifest_version: synthetic-v1\n  version_range: {min: null, max: null}\n  achievable: {EGR: L1, FNC: L1, POL: L1}\n  hook_timeout: 5s\n  tools: []\n  instruction_limit: 8192\n  class_support: {models: [m], efforts: [high]}\n  codex_settings: {sandbox_mode: workspace-write, approval_policy: on-request}\ninput_extractors: []\npayload_fields: {}\ncontrolled_options: []\n").unwrap();
    let (exit, envelope) = fixture.run(
        "plan-ir",
        &["plan", "--host", "codex", "--blueprint", "worker"],
    );
    assert_eq!(exit, 1, "{envelope}");
    let inspection = &envelope["data"]["inspection"];
    assert!(
        inspection["partial_files"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |file| file["path"] == ".plugness/generated/codex/config.toml"
                    && file["managed"] == "file"
                    && file["action"] == "create"
            )
    );
    assert!(
        inspection["pending"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["reason"] == "codex_approval_enforcement_unverified")
    );
    assert_eq!(
        inspection["codex_options"]["blueprints"][0]["sandbox_mode"],
        "workspace-write"
    );
    for (mode, args, reason) in [
        (
            "plan-read-only",
            vec!["plan", "--host", "codex", "--blueprint", "worker"],
            "codex_sandbox_recipe_conflicts_with_blueprint",
        ),
        (
            "plan-heterogeneous",
            vec!["plan", "--host", "codex"],
            "codex_shared_configuration_conflict",
        ),
    ] {
        let (exit, envelope) = fixture.run(mode, &args);
        assert_eq!(exit, 4, "{envelope}");
        let inspection = &envelope["data"]["inspection"];
        assert!(
            inspection["pending"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["reason"] == reason)
        );
        assert!(
            !inspection["partial_files"]
                .as_array()
                .unwrap()
                .iter()
                .any(|file| file["path"] == ".plugness/generated/codex/config.toml")
        );
    }
    let manifest_path = fixture.bundle.join("hosts/codex.yaml");
    let read_only = fs::read_to_string(&manifest_path)
        .unwrap()
        .replace("sandbox_mode: workspace-write", "sandbox_mode: read-only");
    fs::write(manifest_path, read_only).unwrap();
    let (exit, envelope) = fixture.run(
        "plan-read-only",
        &["plan", "--host", "codex", "--blueprint", "worker"],
    );
    assert_eq!(exit, 1, "{envelope}");
    assert_eq!(
        envelope["data"]["inspection"]["codex_options"]["blueprints"][0]["sandbox_mode"],
        "read-only"
    );
    assert!(
        envelope["data"]["inspection"]["partial_files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["path"] == ".plugness/generated/codex/config.toml")
    );
    assert!(!fixture.root.join(".plugness").exists());
    assert!(!fixture.root.join(".codex").exists());
    assert!(!fixture.root.join("AGENTS.md").exists());
    let (exit, envelope) = fixture.run(
        "plan-manifest-change",
        &["apply", "--host", "claude", "--yes"],
    );
    assert_eq!(exit, 4, "{envelope}");
    assert_eq!(
        envelope["data"]["reason"],
        "host_manifest_changed_during_plan"
    );
    assert!(!fixture.root.join(".plugness").exists());
}
