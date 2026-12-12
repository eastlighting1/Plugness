#![cfg(feature = "test-fixtures")]
use plugness_core::{
    output_check::{CommandSpec, Executor, Verdict},
    output_check_command::{Runner, Sandbox, Unavailable},
};
use plugness_platform::ContainedChild;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
/// Only these known test programs run without a sandbox. This does not certify
/// production filesystem/network enforcement.
struct TrustedFixture;
impl Sandbox for TrustedFixture {
    fn spawn(
        &mut self,
        p: &Path,
        a: &[OsString],
        c: &Path,
        e: &[(OsString, OsString)],
    ) -> io::Result<ContainedChild> {
        ContainedChild::spawn_with_args(p, a, c, e)
    }
}
fn spec(args: &[&str]) -> CommandSpec {
    CommandSpec {
        id: "test".into(),
        argv: std::iter::once("fixture".into())
            .chain(args.iter().map(|s| s.to_string()))
            .collect(),
        cwd: ".".into(),
        timeout: Duration::from_secs(5),
        ok_exit: vec![0],
    }
}
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .canonicalize()
        .unwrap()
}
struct TestInventory {
    root: PathBuf,
}
impl TestInventory {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-check-executable-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        // Cargo may hardlink its executable to deps/. Production intentionally
        // refuses multiply linked binaries, so publish a private fixture copy.
        std::fs::copy(
            env!("CARGO_BIN_EXE_plugness-test-check"),
            root.join("fixture.exe"),
        )
        .unwrap();
        Self { root }
    }
    fn map(&self) -> BTreeMap<String, PathBuf> {
        BTreeMap::from([("fixture".into(), self.root.join("fixture.exe"))])
    }
}
impl Drop for TestInventory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}
#[test]
fn argv_roundtrips_without_shell_and_outputs_are_hash_only() {
    let fixture = TestInventory::new();
    let mut runner = Runner::new(&root(), fixture.map(), vec![], TrustedFixture).unwrap();
    let args = [
        "echo",
        "a b",
        "quote\"inside",
        "trailing\\",
        "",
        "&whoami",
        "한글",
    ];
    let result = runner.run(&spec(&args));
    assert_eq!(result.verdict, Verdict::Pass, "reason={:?}", result.reason);
    assert_eq!(
        result.stdout_sha256,
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&args[1..]).unwrap())
        )
    );
    assert_eq!(
        result.stderr_sha256,
        format!("{:x}", Sha256::digest(b"stderr"))
    );
}
#[test]
fn exit_failure_timeout_and_output_overflow_are_distinct() {
    let fixture = TestInventory::new();
    let mut runner = Runner::new(&root(), fixture.map(), vec![], TrustedFixture).unwrap();
    assert_eq!(runner.run(&spec(&["exit", "3"])).verdict, Verdict::Fail);
    let mut timed = spec(&["sleep"]);
    timed.timeout = Duration::from_millis(50);
    let start = Instant::now();
    let r = runner.run(&timed);
    assert_eq!(r.verdict, Verdict::Error);
    assert_eq!(r.reason, Some("command_timeout"));
    assert!(start.elapsed() < Duration::from_secs(3));
    assert_eq!(
        runner.run(&spec(&["overflow"])).reason,
        Some("capture_limit")
    );
}
#[test]
fn no_sandbox_or_bad_cwd_cannot_launch() {
    let fixture = TestInventory::new();
    let mut runner = Runner::new(&root(), fixture.map(), vec![], Unavailable).unwrap();
    assert_eq!(runner.run(&spec(&["exit", "0"])).verdict, Verdict::Error);
    let mut c = spec(&["exit", "0"]);
    c.cwd = "../".into();
    assert_eq!(runner.run(&c).verdict, Verdict::Error);
    assert!(
        Runner::new(
            &root(),
            fixture.map(),
            vec![("SECRET".into(), "value".into())],
            TrustedFixture
        )
        .is_err()
    );
}

#[test]
fn timeout_and_overflow_release_executable_before_returning() {
    // Immediate deletion is the Windows kernel proof that the image is no
    // longer mapped. No retry/grace period in the fixture can hide the race.
    let started = Instant::now();
    for _ in 0..8 {
        for (mode, reason) in [("sleep", "command_timeout"), ("overflow", "capture_limit")] {
            let fixture = TestInventory::new();
            let mut runner = Runner::new(&root(), fixture.map(), vec![], TrustedFixture).unwrap();
            let mut command = spec(&[mode]);
            if mode == "sleep" {
                command.timeout = Duration::from_millis(50);
            }
            assert_eq!(runner.run(&command).reason, Some(reason));
            std::fs::remove_file(fixture.root.join("fixture.exe"))
                .expect("Runner returned with its executable still in use");
        }
    }
    assert!(started.elapsed() < Duration::from_secs(10));
}
