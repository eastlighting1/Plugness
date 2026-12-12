use plugness_core::clock::{self, Clock, ProcessClock};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
#[test]
fn process_clock_child() {
    let Some(path) = std::env::var_os("PLUGNESS_CLOCK_RESULT") else {
        return;
    };
    let clock = ProcessClock::from_environment().unwrap();
    let values = (0..20).map(|_| clock.now_ms().unwrap()).collect::<Vec<_>>();
    fs::write(
        path,
        serde_json::to_vec(
            &serde_json::json!({"test_support":clock::test_support(),"values":values}),
        )
        .unwrap(),
    )
    .unwrap();
}
#[test]
fn actual_process_clock_contract() {
    let root = std::env::temp_dir().join(format!("plugness-clock-process-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = if clock::test_support() {
        r#"{"now_ms":1000,"advance_ms_per_call":1}"#
    } else {
        "this override must be ignored"
    };
    fs::write(root.join("test-clock.json"), input).unwrap();
    let mut children = vec![];
    for i in 0..8 {
        children.push(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "process_clock_child"])
                .env("PLUGNESS_HOME", &root)
                .env(
                    "PLUGNESS_CLOCK_RESULT",
                    root.join(format!("result{i}.json")),
                )
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    for child in &mut children {
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            if Instant::now() > deadline {
                for child in &mut children {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                panic!("clock children timed out");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let mut values = vec![];
    for i in 0..8 {
        let v: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join(format!("result{i}.json"))).unwrap())
                .unwrap();
        assert_eq!(v["test_support"], clock::test_support());
        values.extend(
            v["values"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_i64().unwrap()),
        );
    }
    if clock::test_support() {
        values.sort();
        assert_eq!(values, (1000..1160).collect::<Vec<_>>());
        let final_clock: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("test-clock.json")).unwrap()).unwrap();
        assert_eq!(final_clock["now_ms"], 1160);
    } else {
        assert!(values.iter().all(|n| *n > 1_000_000_000_000));
        assert_eq!(
            fs::read_to_string(root.join("test-clock.json")).unwrap(),
            input
        );
        assert!(!root.join("test-clock.lock").exists());
    }
    let path: PathBuf = root.canonicalize().unwrap();
    assert_eq!(
        path.parent(),
        Some(std::env::temp_dir().canonicalize().unwrap().as_path())
    );
    fs::remove_dir_all(path).unwrap();
}
