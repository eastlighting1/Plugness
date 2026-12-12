use std::{
    io::Write,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
#[test]
fn real_cli_denies_unattached_malformed_and_oversized_hooks() {
    for (args, payload) in [
        (vec!["hook", "claude", "PreToolUse"], b"{}".to_vec()),
        (vec!["hook", "claude"], b"{}".to_vec()),
        (vec!["hook", "claude", "Stop"], vec![b'x'; 1024 * 1024 + 1]),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_plugness"))
            .args(args)
            .env_remove("PLUGNESS_ROOT")
            .env_remove("PLUGNESS_DOMAIN")
            .env_remove("PLUGNESS_SESSION")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(&payload);
        });
        let output = child.wait_with_output().unwrap();
        writer.join().unwrap();
        assert_eq!(output.status.code(), Some(2));
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["hookSpecificOutput"]["permissionDecision"], "deny");
    }
}
#[test]
fn stalled_stdin_is_bounded_and_never_successful() {
    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_plugness"))
        .args(["hook", "claude", "PreToolUse"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = child.stdin.take().unwrap();
    let status = child.wait().unwrap();
    drop(input);
    assert_eq!(status.code(), Some(2));
    assert!(start.elapsed() < Duration::from_secs(4));
}
#[cfg(feature = "test-support")]
#[test]
fn native_claude_calls_real_core_hook_and_observes_denial() {
    let parent = std::env::temp_dir()
        .canonicalize()
        .unwrap();
    let root = parent.join(format!("claude-hook-native-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let script = root.join("script.json");
    std::fs::write(&script,serde_json::json!({"steps":[{"event":"PreToolUse","payload":{"session_id":"unattached","tool_name":"Read","tool_input":{}},"expect":"deny"},{"event":"UserPromptSubmit","raw":"{","expect":"deny"},{"event":"Stop","payload":{},"expect":"deny"}]}).to_string()).unwrap();
    let executable = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(if cfg!(windows) {
            "fake-claude.exe"
        } else {
            "fake-claude"
        });
    let output = Command::new(executable)
        .arg("hook-caller")
        .env("PLUGNESS_FAKE_SCRIPT", &script)
        .env("PLUGNESS_FAKE_OUTPUT", root.join("observed"))
        .env("PLUGNESS_FAKE_HOOK", env!("CARGO_BIN_EXE_plugness"))
        .env_remove("PLUGNESS_ROOT")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let observed = std::fs::read_to_string(root.join("observed/observed.jsonl")).unwrap();
    assert_eq!(observed.lines().count(), 3);
    for line in observed.lines() {
        let record: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(record["class"], "deny");
        assert_eq!(record["timed_out"], false);
    }
    assert_eq!(root.parent(), Some(parent.as_path()));
    std::fs::remove_dir_all(root).unwrap();
}
