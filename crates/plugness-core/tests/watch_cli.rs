use plugness_core::snapshot_publication::{self, Artifacts};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn activated_watch_alarm_preserves_single_cli_json_and_notifies_stderr() {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).unwrap();
    let root = Root(std::env::temp_dir().join(format!(
        "plugness-watch-cli-{}",
        plugness_ir::canonical::sha256_hex(&random)
    )));
    fs::create_dir(&root.0).unwrap();
    // Explicit synthetic active fixture: no claim that vendor apply was admitted.
    let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Watch","name":"main","spec":{"alarms":[{"id":"smoke","metric":"decisions_deny","op":"gte","threshold":0}]}}]});
    let normalized =
        plugness_ir::document::normalize_direct_ir(&ir, &"fixture.json".parse().unwrap()).unwrap();
    let artifacts = Artifacts::from_candidate(
        plugness_ir::snapshot::candidate(&normalized.value).unwrap(),
        &Default::default(),
    )
    .unwrap();
    snapshot_publication::publish(&root.0, &artifacts).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_plugness"))
        .arg("--root")
        .arg(&root.0)
        .args(["watch", "--domain", "default", "--json"])
        .env_remove("PLUGNESS_ROOT")
        .env_remove("PLUGNESS_DOMAIN")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    // from_slice rejects a second JSON value or any stdout notification text.
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        envelope["data"]["alarms"][0]["state"], "firing",
        "{envelope}"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("smoke") && stderr.contains("firing"),
        "{stderr}"
    );
}
