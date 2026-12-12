//! Native test-only scripted hosts. These are not evidence of real host enforcement.
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

pub fn script() -> Value {
    std::env::var_os("PLUGNESS_FAKE_SCRIPT")
        .map(|p| {
            serde_json::from_slice(&fs::read(p).expect("read fake script"))
                .expect("parse fake script")
        })
        .unwrap_or_else(|| json!({}))
}
pub fn output() -> PathBuf {
    let path = std::env::var_os("PLUGNESS_FAKE_OUTPUT")
        .map(PathBuf::from)
        .expect("PLUGNESS_FAKE_OUTPUT required");
    fs::create_dir_all(&path).unwrap();
    path.canonicalize().unwrap()
}
pub fn emit(value: &Value) {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, value).unwrap();
    writeln!(stdout).unwrap();
    stdout.flush().unwrap();
}
pub fn append(path: &Path, value: &Value) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    serde_json::to_writer(&mut file, value).unwrap();
    writeln!(file).unwrap();
}
pub fn delay(value: &Value) {
    if let Some(ms) = value.as_u64() {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}
pub fn counter(root: &Path, n: usize) {
    fs::write(root.join("model-requests.txt"), n.to_string()).unwrap();
}
/// File effects remain within the explicit fixture root. Commands use argv,
/// never a shell assembled from script text; scripts are trusted test inputs.
pub fn action(root: &Path, value: &Value) {
    if let Some(path) = value.get("write").and_then(Value::as_str) {
        let relative = Path::new(path);
        assert!(
            relative
                .components()
                .all(|p| matches!(p, Component::Normal(_))),
            "fixture-relative file required"
        );
        let target = root.join(relative);
        let parent = target.parent().unwrap();
        fs::create_dir_all(parent).unwrap();
        assert!(parent.canonicalize().unwrap().starts_with(root));
        assert!(
            !target.exists()
                || !fs::symlink_metadata(&target)
                    .unwrap()
                    .file_type()
                    .is_symlink()
        );
        fs::write(target, value["content"].as_str().unwrap_or("")).unwrap();
    }
    if let Some(args) = value.get("command").and_then(Value::as_array) {
        assert!(!args.is_empty());
        let status = std::process::Command::new(args[0].as_str().unwrap())
            .args(args[1..].iter().map(|a| a.as_str().unwrap()))
            .current_dir(root)
            // Tool output is not an app-server JSONL protocol frame.
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }
}
pub fn sentinel(label: &str) -> String {
    format!("TESTSECRET-{}-{}", std::process::id(), label)
}
pub fn assert_absent(bytes: &[u8], secret: &str) {
    assert!(
        !bytes.windows(secret.len()).any(|w| w == secret.as_bytes()),
        "sentinel leaked"
    );
}
