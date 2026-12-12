#![cfg(feature = "test-fixtures")]
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("plugness-lock-process-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Process {
    fn spawn(root: &Path, mode: &str) -> Self {
        Self(
            Command::new(env!("CARGO_BIN_EXE_plugness-test-lock"))
                .arg(root)
                .arg(mode)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn()
                .unwrap(),
        )
    }
    fn wait_bounded(&mut self) -> ExitStatus {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "lock fixture did not terminate");
            thread::sleep(Duration::from_millis(2));
        }
    }
    fn ready(&mut self) {
        let stdout = self.0.stdout.take().unwrap();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let result = BufReader::new(stdout).read_line(&mut line).map(|_| line);
            let _ = sender.send(result);
        });
        let line = receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("lock holder failed to become ready")
            .unwrap();
        assert_eq!(line.trim_end(), "ready");
    }
}
fn probe(root: &Path) -> i32 {
    Process::spawn(root, "probe").wait_bounded().code().unwrap()
}

#[test]
fn process_contention_kill_and_normal_exit_release_the_persistent_lock() {
    let root = Root::new();
    let mut owner = Process::spawn(&root.0, "hold");
    owner.ready();
    let lock = root.0.join(".plugness/state/apply.lock");
    assert!(lock.is_file());
    assert_eq!(
        probe(&root.0),
        10,
        "a second process acquired the owned lock"
    );
    owner.0.kill().unwrap();
    assert!(!owner.wait_bounded().success());
    assert!(
        lock.is_file(),
        "process termination must not unlink the lock file"
    );
    assert_eq!(
        probe(&root.0),
        0,
        "OS lock was not released after owner termination"
    );

    let mut owner = Process::spawn(&root.0, "hold");
    owner.ready();
    assert_eq!(probe(&root.0), 10);
    owner
        .0
        .stdin
        .take()
        .unwrap()
        .write_all(b"release\n")
        .unwrap();
    assert!(owner.wait_bounded().success());
    assert!(lock.is_file(), "normal release must preserve the lock file");
    assert_eq!(probe(&root.0), 0);
}
