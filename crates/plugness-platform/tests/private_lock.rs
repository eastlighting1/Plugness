//! Cross-process native lock verification; not a running daemon test.
#![cfg(all(windows, feature = "test-fixtures"))]
use plugness_platform::PrivateDirectory;
use std::{
    fs,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-private-lock-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Worker {
    child: Child,
    reader: Option<JoinHandle<()>>,
    lines: mpsc::Receiver<io::Result<String>>,
}
impl Worker {
    fn spawn(path: &Path, mode: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_plugness-test-private-lock"))
            .arg(path)
            .arg(mode)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::sync_channel(1);
        let reader = thread::spawn(move || {
            let mut text = String::new();
            let result = BufReader::new(stdout).read_line(&mut text).map(|_| text);
            let _ = sender.send(result);
        });
        Self {
            child,
            reader: Some(reader),
            lines,
        }
    }
    fn line(&self) -> String {
        self.lines
            .recv_timeout(Duration::from_secs(5))
            .expect("fixture readiness timeout")
            .expect("fixture stdout")
            .trim()
            .to_owned()
    }
    fn exited_successfully(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            assert!(Instant::now() < deadline, "fixture exit timeout");
            thread::sleep(Duration::from_millis(10));
        }
    }
    fn terminate(&mut self) {
        if self.child.try_wait().unwrap().is_none() {
            self.child.kill().unwrap();
        }
        self.child.wait().unwrap();
        if let Some(reader) = self.reader.take() {
            reader.join().unwrap();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

#[test]
fn exclusive_lock_survives_process_contention_and_releases_on_crash() {
    let fixture = Fixture::new();
    let path = fixture.0.join("home");
    let directory = PrivateDirectory::create(&path).unwrap();
    let lock = directory.lock_file("daemon.lock").unwrap();
    let mut blocked = Worker::spawn(&path, "try");
    assert_eq!(blocked.line(), "blocked");
    blocked.exited_successfully();
    drop(blocked);
    drop(lock);
    let mut success = Worker::spawn(&path, "try");
    assert_eq!(success.line(), "acquired");
    success.exited_successfully();
    drop(success);
    let mut holder = Worker::spawn(&path, "hold");
    assert_eq!(holder.line(), "acquired");
    assert!(
        matches!(directory.lock_file("daemon.lock"),Err(error) if error.kind()==io::ErrorKind::WouldBlock)
    );
    holder.terminate();
    let recovered = directory.lock_file("daemon.lock").unwrap();
    drop(recovered);
}
