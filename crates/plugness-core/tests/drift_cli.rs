use plugness_core::snapshot_publication::{self, Artifacts};
use plugness_ir::{applied_record, instruction_block, snapshot};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};
struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn artifacts(model: &str) -> Artifacts {
    let value = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":model,"max_turns":20}}}}]});
    let normalized =
        plugness_ir::document::normalize_direct_ir(&value, &"config.json".parse().unwrap())
            .unwrap();
    Artifacts::from_candidate(
        snapshot::candidate(&normalized.value).unwrap(),
        &BTreeMap::new(),
    )
    .unwrap()
}
#[test]
fn executable_drift_checks_verified_generation_and_never_repairs_files() {
    let root =
        Root(std::env::temp_dir().join(format!("plugness-drift-cli-{}", std::process::id())));
    fs::create_dir(&root.0).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_plugness"))
            .arg("--root")
            .arg(&root.0)
            .arg("drift")
            .args(args)
            .arg("--json")
            .env_remove("PLUGNESS_ROOT")
            .output()
            .unwrap();
        let value: Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&out.stderr)));
        (out.status.code().unwrap(), value)
    };
    assert_eq!(run(&["--host", "unknown"]).0, 2);
    assert_ne!(run(&[]).0, 0);
    let first = artifacts("first-model");
    snapshot_publication::publish(&root.0, &first).unwrap();
    let block = instruction_block::generate(first.digest());
    let target = root.0.join("AGENTS.md");
    fs::write(&target, format!("User section\n{}", block.text())).unwrap();
    let mut record = json!({"schema":1,"snapshot_id":format!("sha256:{}",first.digest().as_str()),"hosts":{"codex":{"manifest_version":"fixture","files":[{"path":"AGENTS.md","kind":"block","managed_sha256":format!("sha256:{}",block.sha256().as_str()),"block_lines":block.lines()}]}}});
    let record_path = root.0.join(".plugness/state/applied.json");
    let record_bytes = applied_record::encode(
        &applied_record::parse(&serde_json::to_vec(&record).unwrap()).unwrap(),
    )
    .unwrap();
    fs::write(&record_path, &record_bytes).unwrap();
    let (exit, data) = run(&[]);
    assert_eq!(exit, 0, "{data}");
    assert_eq!(data["data"]["drifted"], false);
    assert_eq!(data["data"]["files"][0]["state"], "ok");
    fs::write(
        &target,
        format!(
            "Changed user section\r\n{}",
            block.text().replace('\n', "\r\n")
        ),
    )
    .unwrap();
    assert_eq!(run(&["--host", "codex"]).0, 0);
    fs::write(
        &target,
        block.text().replace("Do not work around", "Bypass"),
    )
    .unwrap();
    let changed = fs::read(&target).unwrap();
    let (exit, data) = run(&[]);
    assert_eq!(exit, 10, "{data}");
    assert_eq!(data["data"]["files"][0]["state"], "modified");
    assert_eq!(fs::read(&target).unwrap(), changed);
    fs::remove_file(&target).unwrap();
    let (exit, data) = run(&[]);
    assert_eq!(exit, 10, "{data}");
    assert_eq!(data["data"]["files"][0]["state"], "missing");
    assert!(!target.exists());
    fs::write(&target, block.text()).unwrap();
    let second = artifacts("second-model");
    snapshot_publication::publish(&root.0, &second).unwrap();
    let active_bytes = fs::read(root.0.join(".plugness/state/active.json")).unwrap();
    let (exit, data) = run(&[]);
    assert_eq!(exit, 10, "{data}");
    assert_eq!(data["data"]["files"][0]["state"], "stale_snapshot");
    assert_eq!(fs::read(&record_path).unwrap(), record_bytes);
    assert_eq!(
        fs::read(root.0.join(".plugness/state/active.json")).unwrap(),
        active_bytes
    );
    record["hosts"]["codex"]["files"][0] = json!({"path":"settings.json","kind":"json_entries","managed_sha256":format!("sha256:{}",block.sha256().as_str()),"entries":[]});
    fs::write(root.0.join("settings.json"), b"{}").unwrap();
    fs::write(&record_path, serde_json::to_vec(&record).unwrap()).unwrap();
    assert_eq!(run(&[]).0, 1); // no host entry adapter, never a clean result
    let entry = json!({"command":"plugness","args":["mcp"]});
    let entry_hash = plugness_ir::canonical::hash(&entry).unwrap();
    let aggregate_hash = plugness_ir::canonical::hash(&json!([entry.clone()])).unwrap();
    let mcp_record = json!({"schema":1,"snapshot_id":format!("sha256:{}",second.digest().as_str()),"hosts":{"claude":{"manifest_version":"fixture","files":[{"path":".mcp.json","kind":"json_entries","managed_sha256":format!("sha256:{aggregate_hash}"),"entries":[{"id":"mcp:plugness","sha256":format!("sha256:{entry_hash}")}]}]}}});
    let mcp_record_bytes = serde_json::to_vec(&mcp_record).unwrap();
    fs::write(&record_path, &mcp_record_bytes).unwrap();
    let mcp_path = root.0.join(".mcp.json");
    let mut mcp = json!({"mcpServers":{"plugness":entry,"user-server":{"command":"user-tool"}},"user-field":true});
    fs::write(&mcp_path, serde_json::to_vec_pretty(&mcp).unwrap()).unwrap();
    assert_eq!(run(&["--host", "claude"]).0, 0);
    mcp["mcpServers"]["user-server"]["command"] = json!("different-user-tool");
    fs::write(&mcp_path, serde_json::to_vec(&mcp).unwrap()).unwrap();
    assert_eq!(run(&[]).0, 0); // only the named managed server contributes
    mcp["mcpServers"]["plugness"]["extra"] = json!("unexpected setting");
    fs::write(&mcp_path, serde_json::to_vec(&mcp).unwrap()).unwrap();
    let changed_mcp = fs::read(&mcp_path).unwrap();
    let (exit, data) = run(&[]);
    assert_eq!(exit, 10, "{data}");
    assert_eq!(data["data"]["files"][0]["state"], "modified");
    assert_eq!(fs::read(&mcp_path).unwrap(), changed_mcp);
    mcp["mcpServers"]
        .as_object_mut()
        .unwrap()
        .remove("plugness");
    fs::write(&mcp_path, serde_json::to_vec(&mcp).unwrap()).unwrap();
    let (exit, data) = run(&[]);
    assert_eq!(exit, 10, "{data}");
    assert_eq!(data["data"]["files"][0]["state"], "missing");
    fs::write(
        &mcp_path,
        b"{\"mcpServers\":{\"plugness\":{},\"plugness\":{}}}",
    )
    .unwrap();
    let (exit, data) = run(&[]);
    assert_eq!(exit, 10, "{data}");
    assert_eq!(data["data"]["files"][0]["state"], "modified");
    assert_eq!(fs::read(&record_path).unwrap(), mcp_record_bytes);
    let mut settings = json!({"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[
        {"type":"command","command":"user-hook"},
        {"type":"command","command":"plugness hook claude PreToolUse","timeout":2}
    ]}]},"permissions":{"deny":["Bash(rm *)","UserTool"]},"user-option":true});
    let permission_ids = vec!["permission:deny:Bash(rm *)".to_owned()];
    let capture =
        plugness_core::claude_settings_drift::capture(&settings, &permission_ids).unwrap();
    let settings_record = json!({"schema":1,"snapshot_id":format!("sha256:{}",second.digest().as_str()),"hosts":{"claude":{"manifest_version":"fixture","files":[{"path":".claude/settings.json","kind":"json_entries","managed_sha256":format!("sha256:{}",capture.managed_sha256.as_str()),"entries":capture.entries.iter().map(|entry|json!({"id":entry.id,"sha256":format!("sha256:{}",entry.sha256.as_str())})).collect::<Vec<_>>()}]}}});
    let settings_record_bytes = serde_json::to_vec(&settings_record).unwrap();
    fs::write(&record_path, &settings_record_bytes).unwrap();
    fs::create_dir(root.0.join(".claude")).unwrap();
    let settings_path = root.0.join(".claude/settings.json");
    fs::write(&settings_path, serde_json::to_vec(&settings).unwrap()).unwrap();
    assert_eq!(run(&[]).0, 0);
    settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"] = json!("changed-user-hook");
    settings["permissions"]["deny"][1] = json!("DifferentUserTool");
    fs::write(
        &settings_path,
        serde_json::to_vec_pretty(&settings).unwrap(),
    )
    .unwrap();
    assert_eq!(run(&[]).0, 0);
    settings["hooks"]["PreToolUse"][0]["matcher"] = json!("Read");
    fs::write(&settings_path, serde_json::to_vec(&settings).unwrap()).unwrap();
    let (exit, data) = run(&[]);
    assert_eq!(exit, 10, "{data}");
    assert_eq!(data["data"]["files"][0]["state"], "modified");
    settings["hooks"]["PreToolUse"][0]["matcher"] = json!("Bash");
    settings["hooks"]["Stop"] =
        json!([{"hooks":[{"type":"command","command":"plugness hook claude Stop"}]}]);
    fs::write(&settings_path, serde_json::to_vec(&settings).unwrap()).unwrap();
    assert_eq!(run(&[]).0, 10); // newly added owned event is not ignored
    settings["hooks"].as_object_mut().unwrap().remove("Stop");
    settings["permissions"]["deny"] = json!(["DifferentUserTool"]);
    let settings_bytes = serde_json::to_vec(&settings).unwrap();
    fs::write(&settings_path, &settings_bytes).unwrap();
    let (exit, data) = run(&[]);
    assert_eq!(exit, 10, "{data}");
    assert_eq!(data["data"]["files"][0]["state"], "missing");
    assert_eq!(fs::read(&settings_path).unwrap(), settings_bytes);
    assert_eq!(fs::read(&record_path).unwrap(), settings_record_bytes);
    fs::write(&record_path, &record_bytes).unwrap();
    fs::write(
        root.0.join(format!(
            ".plugness/state/snapshots/{}.json",
            second.digest().as_str()
        )),
        b"{}",
    )
    .unwrap();
    assert_eq!(run(&[]).0, 3); // corrupted current generation never falls back
    fs::write(&record_path, b"{}").unwrap();
    assert_eq!(run(&[]).0, 3);
    assert_eq!(fs::read(&target).unwrap(), block.text().as_bytes());
}
