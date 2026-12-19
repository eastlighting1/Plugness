//! Native fault cases sharing admitted session setup, without vendor assumptions.
use plugness_platform::SpawnAlone;
use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
    time::Instant,
};
fn invoke(
    f: &Fixture,
    session: &str,
    home: &std::path::Path,
) -> (serde_json::Value, std::process::Output, Duration) {
    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_plugness"))
        .args(["hook", "claude", "PreToolUse"])
        .env("PLUGNESS_ROOT", &f.root)
        .env("PLUGNESS_DOMAIN", "default")
        .env("PLUGNESS_SESSION", session)
        .env("PLUGNESS_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn_alone()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            serde_json::to_string(&json!({"sid":session,"name":"Read","input":{}}))
                .unwrap()
                .as_bytes(),
        )
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "hook output {:?}; stderr {}",
            output.stdout,
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (value, output, start.elapsed())
}
fn admitted(case: u32) {
    let mut f = Fixture::new(None);
    f.profile.host = "claude".into();
    if case == 33 {
        let mut raw = plugness_core::snapshot_store::load_artifacts(&f.root, &f.digest).unwrap();
        fs::create_dir_all(f.root.join("plugness_ext/fixture")).unwrap();
        fs::write(
            f.root.join("plugness_ext/fixture/entry.txt"),
            b"fixed native slow extension",
        )
        .unwrap();
        for resource in raw["resources"].as_array_mut().unwrap().iter_mut() {
            if resource["kind"] == "Policy" {
                resource["spec"]["extensions"] = json!(["fixture"]);
            }
        }
        raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Extension","name":"fixture","spec":{"type":"rule","protocol":1,"run":[env!("CARGO_BIN_EXE_plugness-test-extension"),"stall-witness"],"timeout":"5s","mode":"command"}}));
        let normalized =
            document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
        let metadata = fs::metadata(f.root.join("input.txt")).unwrap();
        let stamps = BTreeMap::from([(
            "input.txt".into(),
            snapshot::FileStamp {
                size: metadata.len(),
                mtime_ms: metadata
                    .modified()
                    .unwrap()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as i64,
            },
        )]);
        let artifacts =
            Artifacts::from_candidate(snapshot::candidate(&normalized.value).unwrap(), &stamps)
                .unwrap();
        snapshot_publication::publish(&f.root, &artifacts).unwrap();
        f.digest = artifacts.digest().clone();
    }
    let observed = f.tools().into_iter().collect::<Vec<_>>();
    let mut driver = f.driver(Some(json!(observed)), false);
    let mut store = Store::open(&f.root, &f.domain, StoreOptions::default()).unwrap();
    let run = f
        .start(&mut store, &mut driver, &FakeClock::new(1000).unwrap())
        .unwrap();
    let manifest = json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"fault-hook","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{"PreToolUse":{"session_id":"/sid","tool_name":"/name","tool_input":"/input"}},"controlled_options":[]});
    plugness_core::claude_hook_binding::register_with_read_observations(
        &run,
        &mut store,
        manifest,
        &observed,
        plugness_ir::tool_exposure::Role::Main,
        1000,
        &["Read".into()],
    )
    .unwrap();
    let home_path = f.root.with_file_name(format!(
        ".fh-{}",
        f.root.file_name().unwrap().to_str().unwrap()
    ));
    let home_path = PathBuf::from(home_path.to_str().unwrap().trim_start_matches("\\\\?\\"));
    struct HomeCleanup(PathBuf);
    impl Drop for HomeCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = HomeCleanup(home_path.clone());
    let _home = plugness_core::operator_home::Home::create(&home_path, &f.root, &[]).unwrap();
    fs::write(
        home_path.join("test-clock.json"),
        json!({"now_ms":1001,"advance_ms_per_call":0}).to_string(),
    )
    .unwrap();
    if case != 33 {
        let (normal, output, _) = invoke(&f, &run.session, &home_path);
        assert_eq!(output.status.code(), Some(0), "{}", normal);
        assert_eq!(normal["hookSpecificOutput"]["permissionDecision"], "allow");
    }
    if case == 35 || case == 23 {
        if case == 35 {
            let mut daemon = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "fault_session_cases::flt_daemon_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("FLT_ROOT", &f.root)
                .env("FLT_HOME", &home_path)
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn_alone()
                .unwrap();
            let start = Instant::now();
            while !home_path.join("server-ready").exists() {
                assert!(start.elapsed() < Duration::from_secs(5));
                assert!(daemon.try_wait().unwrap().is_none());
                std::thread::sleep(Duration::from_millis(10));
            }
            daemon.kill().unwrap();
            daemon.wait().unwrap();
        }
        let (reply, status, _) = invoke(&f, &run.session, &home_path);
        assert_eq!(status.status.code(), Some(0), "{reply}");
        assert_eq!(reply["hookSpecificOutput"]["permissionDecision"], "allow");
        drop(store);
        let path = f.root.join(plugness_core::sqlite_store::PATH);
        let saved = path.with_extension("fault-saved");
        fs::rename(&path, &saved).unwrap();
        fs::create_dir(&path).unwrap();
        let (reply, status, _) = invoke(&f, &run.session, &home_path);
        assert_eq!(status.status.code(), Some(2));
        assert_eq!(reply["hookSpecificOutput"]["permissionDecision"], "deny");
        assert!(
            reply["hookSpecificOutput"]["permissionDecisionReason"]
                .as_str()
                .unwrap()
                .starts_with("PLG-9001")
        );
        if case == 23 {
            let result = native_operator(
                &f,
                &home_path,
                &[
                    "read",
                    "role",
                    "--role",
                    "worker",
                    "--snapshot",
                    f.digest.as_str(),
                ],
            );
            assert_eq!(result.0, Some(0), "{}", result.1);
            assert_eq!(result.1["data"]["status"], "ok");
            assert_eq!(
                result.1["data"]["snapshot_id"],
                format!("sha256:{}", f.digest.as_str())
            );
            let denied = native_operator(
                &f,
                &home_path,
                &[
                    "task",
                    "delegate",
                    "--blueprint",
                    "worker",
                    "--goal",
                    "fault retry",
                    "--done",
                    "Pass",
                    "--base-commit",
                    "none",
                ],
            );
            assert_ne!(denied.0, Some(0));
            assert_eq!(denied.1["data"]["reason"], "store_unavailable");
        }
        fs::remove_dir(&path).unwrap();
        fs::rename(saved, path).unwrap();
        store = Store::open(&f.root, &f.domain, StoreOptions::default()).unwrap();
        if case == 23 {
            let db =
                rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
            let count: i64 = db
                .query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 1);
            let retry = native_operator(
                &f,
                &home_path,
                &[
                    "task",
                    "delegate",
                    "--blueprint",
                    "worker",
                    "--goal",
                    "fault retry",
                    "--done",
                    "Pass",
                    "--base-commit",
                    "none",
                ],
            );
            assert_eq!(retry.0, Some(0), "{}", retry.1);
            let (reply, status, _) = invoke(&f, &run.session, &home_path);
            assert_eq!(status.status.code(), Some(0));
            assert_eq!(reply["hookSpecificOutput"]["permissionDecision"], "allow");
        }
        assert!(store.inspect_trail(&f.domain, 1000, None).unwrap().ok);
        driver.stop().unwrap();
        super::fault_postconditions::assert_postconditions(
            &f.root,
            &mut store,
            &f.domain,
            &f.digest,
            &[],
            &[],
        );
        return;
    }
    let snapshot_path = f.root.join(format!(
        ".plugness/state/snapshots/{}.json",
        f.digest.as_str()
    ));
    let intact_snapshot = fs::read(&snapshot_path).unwrap();
    match case {
        29 => {
            let path = f.root.join(format!(
                ".plugness/state/snapshots/{}.json",
                f.digest.as_str()
            ));
            let mut permissions = fs::metadata(&path).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(&path, permissions).unwrap();
            fs::write(path, b"corrupt snapshot").unwrap();
        }
        30 => fs::write(f.root.join("input.txt"), b"changed after apply").unwrap(),
        33 => {}
        34 => {
            let private = plugness_platform::PrivateDirectory::open(&home_path).unwrap();
            let mut file = private.create_file("failpoints.json").unwrap();
            file.write_all(json!({"FP-HOOK-PANIC":{"action":if case==33{"delay(5000)"}else{"error(panic)"},"nth":1}}).to_string().as_bytes()).unwrap();
            file.sync_all().unwrap();
        }
        _ => unreachable!(),
    }
    for _ in 0..if case == 29 || case == 30 { 3 } else { 1 } {
        let (denied, output, elapsed) = invoke(&f, &run.session, &home_path);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(denied["hookSpecificOutput"]["permissionDecision"], "deny");
        let reason = denied["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap();
        if case == 33 {
            assert!(reason.starts_with("PLG-9001"), "{reason}");
        } else {
            assert!(
                reason.starts_with(match case {
                    29 => "PLG-9002",
                    30 => "PLG-9003",
                    34 => "PLG-9011",
                    _ => unreachable!(),
                }),
                "{reason}"
            );
        }
        if case == 30 {
            assert!(reason.contains("plugness apply"));
        }
        if case == 33 {
            assert!(
                elapsed < Duration::from_millis(2000),
                "watchdog elapsed {elapsed:?}"
            );
            let pid: u32 = fs::read_to_string(f.root.join("extension-stall.pid"))
                .expect("actual slow extension started")
                .parse()
                .unwrap();
            assert!(
                plugness_platform::process_identity::capture(pid)
                    .unwrap()
                    .is_none(),
                "timed out extension left alive"
            );
        }
        if case == 34 {
            assert!(
                String::from_utf8_lossy(&output.stderr)
                    .contains("PLUGNESS_FAILPOINT_FIRED FP-HOOK-PANIC")
            );
        }
    }
    if case == 29 {
        fs::write(&snapshot_path, &intact_snapshot).unwrap();
    }
    assert!(store.inspect_trail(&f.domain, 1000, None).unwrap().ok);
    driver.stop().unwrap();
    super::fault_postconditions::assert_postconditions(
        &f.root,
        &mut store,
        &f.domain,
        &f.digest,
        &[],
        &[],
    );
}
#[test]
fn flt29_corrupt_pinned_snapshot_denies_every_native_hook() {
    admitted(29);
}
#[test]
fn flt30_changed_source_denies_native_hook_with_apply_instruction() {
    admitted(30);
}
#[test]
fn flt33_native_hook_watchdog_outputs_denial_before_host_deadline() {
    admitted(33);
}
#[test]
fn flt34_native_hook_panic_outputs_plg9011_denial() {
    admitted(34);
}

#[test]
fn flt17_expired_lease_stops_native_host_before_requeue() {
    let f = Fixture::new(None);
    let mut driver = f.driver(Some(json!(["Read"])), false);
    let path = f.root.join("agent.json");
    let mut script: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    script["on_request"]["turn/start"] = json!([{"kind":"delay","ms":60000}]);
    fs::write(path, script.to_string()).unwrap();
    let mut store = Store::open(&f.root, &f.domain, StoreOptions::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let run = f.start(&mut store, &mut driver, &clock).unwrap();
    run.inject(&mut store, &mut driver, &clock, &[], 0, "brief")
        .unwrap();
    let identity = driver.recovery_identity().unwrap().unwrap();
    assert!(
        plugness_platform::process_identity::capture(identity.pid)
            .unwrap()
            .as_ref()
            .is_some_and(|observed| observed.birth == identity.birth)
    );
    clock.advance(11000).unwrap();
    assert_eq!(
        store.session_task(&f.domain, "task-1").unwrap().state,
        "running"
    );
    let result = run.wait_submission(
        &mut store,
        &mut driver,
        &clock,
        session_loop::Limits {
            poll: Duration::from_millis(10),
            deadline: Duration::from_secs(2),
            max_attempts: 3,
            retry_delay_ms: 0,
        },
    );
    assert!(matches!(
        result,
        Err(session_loop::Error::Driver("lease_lost"))
    ));
    assert!(
        plugness_platform::process_identity::capture(identity.pid)
            .unwrap()
            .is_none()
    );
    // Requeue is a separate recovery action and follows confirmed absence.
    assert_eq!(
        store.session_task(&f.domain, "task-1").unwrap().state,
        "running"
    );
    plugness_core::startup_host_recovery::recover_task(
        &f.root, &mut store, &f.domain, "task-1", 12000, 3,
    )
    .unwrap();
    assert_eq!(
        store.session_task(&f.domain, "task-1").unwrap().state,
        "queued"
    );
    super::fault_postconditions::assert_postconditions(
        &f.root,
        &mut store,
        &f.domain,
        &f.digest,
        &[],
        &[identity.pid],
    );
}
#[test]
fn flt16_three_native_host_losses_resume_stored_session_and_checkpoint() {
    let f = Fixture::new(None);
    let mut driver = f.driver(Some(json!(["Read"])), false);
    let path = f.root.join("agent.json");
    let mut script: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    script["on_request"]["turn/start"] = json!([{"kind":"close"}]);
    fs::write(path, script.to_string()).unwrap();
    let mut store = Store::open(&f.root, &f.domain, StoreOptions::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let mut run = f.start(&mut store, &mut driver, &clock).unwrap();
    let session = run.session.clone();
    plugness_core::session_step::checkpoint(
        &run,
        &mut store,
        plugness_core::session_step::Mode::Copy,
        &plugness_core::session_volume::Handoff {
            attempt_id: &run.attempt,
            contract_version: 1,
            generated: "1000",
            goal: "Test",
            completed: &[],
            verification: &[],
            failed: &[],
            uncertain: None,
            next: Some("resume"),
            idempotency_keys: &[],
        },
        &clock,
    )
    .unwrap();
    for number in 1..=3 {
        run.inject(
            &mut store,
            &mut driver,
            &clock,
            &[],
            0,
            &format!("reinject-{number}"),
        )
        .unwrap();
        let result = run
            .wait_submission(
                &mut store,
                &mut driver,
                &clock,
                session_loop::Limits {
                    poll: Duration::from_millis(10),
                    deadline: Duration::from_secs(2),
                    max_attempts: 3,
                    retry_delay_ms: 0,
                },
            )
            .unwrap();
        assert!(matches!(result, session_loop::Outcome::Lost));
        let state = store.session_task(&f.domain, "task-1").unwrap();
        assert_eq!(state.state, if number == 3 { "failed" } else { "queued" });
        if number == 3 {
            assert_eq!(state.reason.as_deref(), Some("retries_exhausted"));
            break;
        }
        fs::write(run.workcell().join("input.txt"), b"uncheckpointed mutation").unwrap();
        let selected = store.select_session_resume(&f.domain, "task-1").unwrap();
        let executable = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/debug")
            .join(if cfg!(windows) {
                "fake-codex.exe"
            } else {
                "fake-codex"
            });
        driver = NativeFakeDriver::new(
            executable,
            f.root.join("agent.json"),
            f.root.join(format!("observed-resume-{number}")),
        );
        clock.advance(10).unwrap();
        let attempt = format!("attempt-{}", number + 1);
        let lease = format!("lease-{}", number + 1);
        let root = ".plugness/state/w".parse().unwrap();
        let tools = f.tools();
        run = plugness_core::session_resume_start::resume(
            session_preflight::prepare(f.request()).unwrap(),
            &selected,
            Options {
                owner: "owner",
                attempt: &attempt,
                lease: &lease,
                lease_ms: 10000,
                max_concurrent: 1,
                budget_open: true,
                workcell_root: &root,
                workcell: Workcell::Copy,
                expected_tools: &tools,
                tool_check_timeout: Duration::from_millis(200),
            },
            plugness_core::session_resume_start::Checkpoint::Copy { step: 1 },
            &mut store,
            &mut driver,
            &clock,
        )
        .unwrap();
        assert_eq!(run.session, session);
        assert_eq!(
            fs::read(run.workcell().join("input.txt")).unwrap(),
            b"source"
        );
    }
    let db = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    let lost: i64 = db
        .query_row(
            "SELECT count(*) FROM attempts WHERE outcome='lost'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(lost, 3);
    super::fault_postconditions::assert_postconditions(
        &f.root,
        &mut store,
        &f.domain,
        &f.digest,
        &[],
        &[],
    );
}

/// Only a fixed test executable is admitted; this is process containment, not a
/// claim of production filesystem/network sandbox enforcement.
struct NativeCheck;
impl plugness_core::output_check_command::Sandbox for NativeCheck {
    fn spawn(
        &mut self,
        p: &std::path::Path,
        a: &[std::ffi::OsString],
        c: &std::path::Path,
        e: &[(std::ffi::OsString, std::ffi::OsString)],
    ) -> std::io::Result<plugness_platform::ContainedChild> {
        plugness_platform::ContainedChild::spawn_with_args(p, a, c, e)
    }
}
struct ObservedCheck<T> {
    inner: T,
    root: PathBuf,
    calls: usize,
    reasons: Vec<Option<&'static str>>,
}
impl<T: plugness_core::output_check::Executor> plugness_core::output_check::Executor
    for ObservedCheck<T>
{
    fn run(
        &mut self,
        c: &plugness_core::output_check::CommandSpec,
    ) -> plugness_core::output_check::CommandResult {
        let db =
            rusqlite::Connection::open(self.root.join(plugness_core::sqlite_store::PATH)).unwrap();
        let state: String = db
            .query_row("SELECT state FROM tasks WHERE task_id='task-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(state, "checking");
        self.calls += 1;
        let result = self.inner.run(c);
        assert_eq!(result.verdict, plugness_core::output_check::Verdict::Error);
        self.reasons.push(result.reason);
        result
    }
}
#[test]
fn flt38_hanging_and_missing_native_checks_never_complete_task() {
    for missing in [false, true] {
        let f = Fixture::new(Some(
            json!({"schema":{"type":"object"},"commands":[{"id":"native","run":["fixture","sleep600"],"timeout":"100ms"}],"auto_accept":true}),
        ));
        let mut driver = f.driver(Some(json!(["Read"])), false);
        let mut store = Store::open(&f.root, &f.domain, StoreOptions::default()).unwrap();
        let clock = FakeClock::new(1000).unwrap();
        let run = f.start(&mut store, &mut driver, &clock).unwrap();
        let binary = f.root.join("native-check.exe");
        if !missing {
            fs::copy(env!("CARGO_BIN_EXE_plugness-test-check"), &binary).unwrap();
        }
        let inner = plugness_core::output_check_command::Runner::new(
            run.workcell(),
            BTreeMap::from([("fixture".into(), binary)]),
            vec![],
            NativeCheck,
        )
        .unwrap();
        let mut runner = ObservedCheck {
            inner,
            root: f.root.clone(),
            calls: 0,
            reasons: vec![],
        };
        let started = Instant::now();
        let result = session_delivery::deliver(
            &run,
            &mut store,
            session_delivery::Report {
                output: &json!({}),
                summary: "Complete",
                artifacts: &[],
                diff: b"",
            },
            &mut runner,
            &mut NoSelectedShield,
            &clock,
        )
        .unwrap();
        assert!(matches!(result, DeliveryOutcome::CheckError));
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(runner.calls, 2);
        if !missing {
            assert_eq!(runner.reasons, vec![Some("command_timeout"); 2]);
        }
        let state = store.session_task(&f.domain, "task-1").unwrap();
        assert_eq!(state.state, "failed");
        assert_eq!(state.reason.as_deref(), Some("check_error"));
        let rows = store
            .query_trail(
                &f.domain,
                &plugness_core::trail_store::Query {
                    limit: 1000,
                    ..Default::default()
                },
            )
            .unwrap();
        let checks: Vec<_> = rows
            .records
            .iter()
            .filter(|r| r["type"] == "check_result")
            .collect();
        assert_eq!(checks.len(), 1, "{checks:?}");
        for check in checks {
            assert_eq!(check["payload"]["result"], "error");
            assert_ne!(check["payload"]["command_result"][0]["result"], "pass");
        }
        let artifacts = plugness_core::artifact_store::Local::open(&f.root).unwrap();
        assert!(artifacts.list_versions(&store, &f.domain, "task-1", "workcell.diff").unwrap().is_empty());
        assert!(!rows.records.iter().any(|r| r["type"] == "artifact" && r["payload"]["op"] == "put"));
        driver.stop().unwrap();
        super::fault_postconditions::assert_postconditions(
            &f.root,
            &mut store,
            &f.domain,
            &f.digest,
            &[],
            &[],
        );
    }
}

#[test]
fn flt35_killed_daemon_uses_direct_core_and_unreadable_store_denies() {
    admitted(35);
}
#[test]
#[ignore]
fn flt_daemon_worker() {
    let root = PathBuf::from(std::env::var_os("FLT_ROOT").unwrap());
    let home_path = PathBuf::from(std::env::var_os("FLT_HOME").unwrap());
    let home = plugness_core::operator_home::Home::open(&home_path, &root, &[]).unwrap();
    let mut server = plugness_core::ipc_daemon::Server::bind(home).unwrap();
    fs::write(home_path.join("server-ready"), b"ready").unwrap();
    loop {
        let _ = server.accept(Duration::from_millis(100));
    }
}

fn recovery_peer(
    script: serde_json::Value,
) -> (
    plugness_core::codex_process::Process,
    plugness_ir::codex_connection::Connection,
) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_plugness-test-codex"));
    command.arg("fault-recovery").arg(script.to_string());
    let mut process =
        plugness_core::codex_process::Process::spawn(&mut command, Default::default()).unwrap();
    let mut connection = plugness_ir::codex_connection::Connection::new();
    plugness_core::codex_handshake::initialize(
        &mut process,
        &mut connection,
        "fixture-client",
        "1",
        Duration::from_secs(2),
    )
    .unwrap();
    (process, connection)
}
fn recovery_observation(cwd: &std::path::Path, status: &str, write: bool) -> serde_json::Value {
    json!({"thread":{"id":"thread-fault","cwd":cwd,"turns":[{"id":"turn-fault","status":status,"items":if write{json!([{"id":"write-fault","type":"fileChange","status":"completed"}])}else{json!([])}}]}})
}
fn codex_disconnect_recovery(write: bool) {
    use plugness_ir::{
        codex_turn_state::{Event, Tracker, TurnStatus},
        codex_wire::Message,
    };
    let f = Fixture::new(None);
    let mut driver = f.driver(Some(json!(["Read"])), false);
    let mut store = Store::open(&f.root, &f.domain, StoreOptions::default()).unwrap();
    let run = f
        .start(&mut store, &mut driver, &FakeClock::new(1000).unwrap())
        .unwrap();
    let effect = f.root.join("one-external-effect");
    if write {
        store
            .append_masked_event(
                &f.domain,
                &plugness_ir::trail_record::Event {
                    kind: "write_intent".into(),
                    time: 1001,
                    session: Some(run.session.clone()),
                    task: Some("task-1".into()),
                    attempt: Some(run.attempt.clone()),
                    actor: "plugness".into(),
                    live_revision: 0,
                    payload: json!({"idempotency_key":"native-write-once","item_id":"write-fault"}),
                },
            )
            .unwrap();
    }
    let (mut process, mut connection) =
        recovery_peer(json!({"phase":if write{"write"}else{"stop"},"effect":effect}));
    let mut tracker = Tracker::new("thread-fault").unwrap();
    tracker.request_start().unwrap();
    let first = process.receive(Duration::from_secs(2)).unwrap().unwrap();
    tracker
        .apply(
            plugness_ir::codex_turn_events::notification(&first)
                .unwrap()
                .unwrap()
                .event,
        )
        .unwrap();
    if write {
        let item = process.receive(Duration::from_secs(2)).unwrap().unwrap();
        tracker
            .apply(
                plugness_ir::codex_turn_events::notification(&item)
                    .unwrap()
                    .unwrap()
                    .event,
            )
            .unwrap();
    } else {
        tracker.request_interrupt().unwrap();
        let request = connection
            .request(
                "turn/interrupt",
                Some(json!({"threadId":"thread-fault","turnId":"turn-fault"})),
            )
            .unwrap();
        process.send(&request).unwrap();
        let ack = process.receive(Duration::from_secs(2)).unwrap().unwrap();
        assert!(matches!(ack, Message::Response { result: Ok(_), .. }));
        connection.receive(ack).unwrap();
        tracker
            .apply(Event::InterruptAcknowledged {
                thread_id: "thread-fault".into(),
                turn_id: "turn-fault".into(),
            })
            .unwrap();
    }
    assert!(process.receive(Duration::from_secs(2)).unwrap().is_none());
    tracker.disconnect();
    process.close().unwrap();
    assert!(process.reaped());
    assert!(!tracker.can_start());
    assert!(!tracker.can_steer());
    if !write {
        assert_eq!(tracker.turn().unwrap().status, TurnStatus::Stopping);
    } else {
        driver.stop().unwrap();
        store
            .ledger_transition(
                &f.domain,
                &plugness_core::ledger_transition::TransitionRequest {
                    task_id: "task-1",
                    clock: 1002,
                    actor: plugness_core::ledger_transition::Actor::Core,
                    event: plugness_core::ledger_transition::Event::HostLost {
                        confirmed_absent: true,
                        max_attempts: 3,
                        not_before: 1002,
                    },
                },
            )
            .unwrap();
        assert_eq!(
            store.session_task(&f.domain, "task-1").unwrap().state,
            "reconcile"
        );
    }
    for status in if write {
        vec!["completed"]
    } else {
        vec!["inProgress", "interrupted"]
    } {
        let (mut peer, mut conn) = recovery_peer(
            json!({"phase":"read","result":recovery_observation(run.workcell(),status,write)}),
        );
        let observed = plugness_core::codex_recovery::read(
            &mut peer,
            &mut conn,
            "thread-fault",
            run.workcell().to_str().unwrap(),
            Duration::from_secs(2),
        )
        .unwrap();
        let permitted = plugness_core::codex_recovery::reconcile(
            &mut store,
            &f.domain,
            "task-1",
            &run.session,
            1002,
            &mut tracker,
            observed,
        )
        .unwrap();
        if write {
            assert!(!permitted);
            assert_eq!(
                store.session_task(&f.domain, "task-1").unwrap().state,
                "reconcile"
            );
            assert_eq!(fs::read(&effect).unwrap(), b"one external effect");
        } else if status == "inProgress" {
            assert!(!permitted);
            assert_eq!(tracker.turn().unwrap().status, TurnStatus::Stopping);
            assert!(!tracker.can_start());
        } else {
            assert_eq!(tracker.turn().unwrap().status, TurnStatus::Interrupted);
            assert!(!tracker.stop_unconfirmed());
        }
        peer.close().unwrap();
        assert!(peer.reaped());
        tracker.disconnect();
    }
    assert!(store.inspect_trail(&f.domain, 1000, None).unwrap().ok);
    driver.stop().unwrap();
    let observed_effects = if write && effect.exists() {
        vec![effect.to_string_lossy().into_owned()]
    } else {
        vec![]
    };
    super::fault_postconditions::assert_postconditions(
        &f.root,
        &mut store,
        &f.domain,
        &f.digest,
        &observed_effects,
        &[],
    );
}
#[test]
fn flt40_native_disconnect_keeps_stopping_until_thread_observation_confirms_interrupted() {
    codex_disconnect_recovery(false);
}
#[test]
fn flt41_native_completed_write_is_quarantined_after_read_without_replay() {
    codex_disconnect_recovery(true);
}

fn native_operator(
    f: &Fixture,
    home: &std::path::Path,
    args: &[&str],
) -> (Option<i32>, serde_json::Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_plugness"))
        .arg("--root")
        .arg(&f.root)
        .args(["--domain", "default", "--json"])
        .args(args)
        .env("PLUGNESS_HOME", home)
        .output_alone()
        .unwrap();
    let value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output.status.code(), value)
}
#[test]
fn flt23_default_ledger_unavailable_denies_mutation_but_fresh_snapshot_reader_works() {
    admitted(23);
}

