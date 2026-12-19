use plugness_platform::SpawnAlone;
use super::*;
use plugness_core::ledger_transition::{Actor, Event, TransitionRequest};
use std::io::Write;

#[test]
fn changed_check_artifact_is_not_published_and_requires_restoration() {
    struct Check {
        path: PathBuf,
        mutate: bool,
    }
    impl plugness_core::output_check::Executor for Check {
        fn run(
            &mut self,
            c: &plugness_core::output_check::CommandSpec,
        ) -> plugness_core::output_check::CommandResult {
            if self.mutate {
                fs::write(&self.path, b"different bytes after check").unwrap();
            }
            plugness_core::output_check::CommandResult {
                id: c.id.clone(),
                verdict: plugness_core::output_check::Verdict::Pass,
                exit_code: Some(0),
                duration_ms: 1,
                stdout_sha256: plugness_ir::canonical::sha256_hex(b""),
                stderr_sha256: plugness_ir::canonical::sha256_hex(b""),
                reason: None,
            }
        }
    }
    let f = Fixture::new(Some(
        json!({"schema":{"type":"object"},"commands":[{"id":"validate","run":["fixture-check"]}],"auto_accept":true}),
    ));
    let mut driver = f.driver(Some(json!(["Read"])), false);
    let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let run = f.start(&mut store, &mut driver, &clock).unwrap();
    let path = run.workcell().join("report.txt");
    fs::write(&path, b"captured report").unwrap();
    let mut check = Check {
        path: path.clone(),
        mutate: true,
    };
    let failed = session_delivery::deliver(
        &run,
        &mut store,
        session_delivery::Report {
            output: &json!({}),
            summary: "Checked",
            artifacts: &["report.txt".parse().unwrap()],
            diff: b"",
        },
        &mut check,
        &mut NoSelectedShield,
        &clock,
    );
    assert!(matches!(
        failed,
        Err(session_delivery::Error::Invalid(
            "artifact_changed_during_check"
        ))
    ));
    assert_eq!(
        store.session_task(&f.domain, "task-1").unwrap().state,
        "checking"
    );
    let local = plugness_core::artifact_store::Local::open(&f.root).unwrap();
    assert!(
        local
            .list_versions(&store, &f.domain, "task-1", "report.txt")
            .unwrap()
            .is_empty()
    );
    check.mutate = false;
    assert!(
        session_delivery::recover(
            &f.root,
            &mut store,
            &f.domain,
            "task-1",
            &mut check,
            &mut NoSelectedShield,
            &clock
        )
        .is_err()
    );
    fs::write(&path, b"captured report").unwrap();
    session_delivery::recover(
        &f.root,
        &mut store,
        &f.domain,
        "task-1",
        &mut check,
        &mut NoSelectedShield,
        &clock,
    )
    .unwrap();
    assert_eq!(
        store.session_task(&f.domain, "task-1").unwrap().state,
        "done"
    );
    let versions = local
        .list_versions(&store, &f.domain, "task-1", "report.txt")
        .unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(
        local
            .get(&mut store, &f.domain, &versions[0].key, 1000)
            .unwrap(),
        b"captured report"
    );
    store.verify_trail(&f.domain, 10000, None).unwrap();
    driver.stop().unwrap();
}

fn child_fixture(control: &Fixture, root: PathBuf) -> Fixture {
    let p = &control.profile;
    let profile = HostProfile {
        host: p.host.clone(),
        version_range: p.version_range.clone(),
        achievable: p.achievable.clone(),
        hook_timeout: p.hook_timeout.clone(),
        tools: p.tools.clone(),
        instruction_limit: p.instruction_limit,
    };
    let mechanisms = control
        .mechanisms
        .iter()
        .map(|(k, vs)| {
            (
                k.clone(),
                vs.iter()
                    .map(|v| MechanismEvidence {
                        name: v.name.clone(),
                        instruction_only: v.instruction_only,
                        probe: v.probe,
                    })
                    .collect(),
            )
        })
        .collect();
    Fixture {
        root,
        runtime_brief: control.runtime_brief.clone(),
        digest: control.digest.clone(),
        manifest: control.manifest.clone(),
        configuration: control.configuration.clone(),
        domain: control.domain.clone(),
        blueprint: control.blueprint.clone(),
        brief: control.brief.clone(),
        profile,
        levels: control.levels.clone(),
        mechanisms,
    }
}
fn start_cell(
    f: &Fixture,
    store: &mut Store,
    driver: &mut dyn Driver,
    clock: &FakeClock,
    workcell: Workcell<'_>,
) -> session_lifecycle::Running {
    if let Workcell::Git { base_commit, .. } = &workcell {
        let mut brief: serde_json::Value =
            serde_json::from_slice(&fs::read(&f.runtime_brief).unwrap()).unwrap();
        brief["spec"]["values"]["base_commit"] = json!(base_commit);
        fs::write(&f.runtime_brief, serde_json::to_vec(&brief).unwrap()).unwrap();
    }
    let prepared = session_preflight::prepare(f.request()).unwrap();
    let tools = session_lifecycle::expected_tools(&prepared).unwrap();
    let hashes = BTreeMap::new();
    let path = ".plugness/state/w".parse().unwrap();
    let (mode, base) = match &workcell {
        Workcell::Git { base_commit, .. } => ("worktree", *base_commit),
        _ => ("copy", "none"),
    };
    let now = plugness_core::clock::Clock::now_ms(clock).unwrap();
    let attempt = format!("attempt-{now}");
    let lease = format!("lease-{now}");
    session_lifecycle::start(
        prepared,
        fingerprint::Input {
            plugness_version: Some("0.1.0"),
            driver_version: Some("1.0.0"),
            extension_code_hashes: Some(&hashes),
            live_revision_at_start: Some(0),
            workcell: Some(fingerprint::Workcell {
                mode,
                base_commit: base,
            }),
            launched_by: Some(fingerprint::LaunchedBy::Plugness),
            ..Default::default()
        },
        Options {
            owner: "owner-retry",
            attempt: &attempt,
            lease: &lease,
            lease_ms: 10000,
            max_concurrent: 1,
            budget_open: true,
            workcell_root: &path,
            workcell,
            expected_tools: &tools,
            tool_check_timeout: Duration::from_millis(100),
        },
        store,
        driver,
        clock,
    )
    .unwrap()
}
fn git_command(
    git: &plugness_core::git_process::Runner,
    root: &std::path::Path,
    args: &[&str],
) -> String {
    let args = args
        .iter()
        .map(std::ffi::OsString::from)
        .collect::<Vec<_>>();
    let output = git
        .run(root, &args, Duration::from_secs(30), 1024 * 1024)
        .unwrap();
    assert!(output.success, "Git fixture command failed");
    String::from_utf8(output.stdout).unwrap()
}
fn git_fixture(
    f: &Fixture,
) -> (
    plugness_core::git_process::Runner,
    plugness_platform::PrivateDirectory,
    String,
    PathBuf,
) {
    let output = std::process::Command::new(if cfg!(windows) { "where.exe" } else { "which" })
        .arg("git")
        .output_alone()
        .unwrap();
    assert!(output.status.success());
    let exe = PathBuf::from(
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .next()
            .unwrap(),
    );
    let git = plugness_core::git_process::Runner::new(&exe).unwrap();
    git_command(&git, &f.root, &["init"]);
    git_command(&git, &f.root, &["add", "--", "input.txt"]);
    git_command(
        &git,
        &f.root,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-m",
            "fixture",
        ],
    );
    let base = git_command(&git, &f.root, &["rev-parse", "HEAD"])
        .trim()
        .to_owned();
    let path = f.root.join("empty-hooks");
    #[cfg(windows)]
    let path = PathBuf::from(path.to_str().unwrap().trim_start_matches(r"\\?\"));
    let hooks = plugness_platform::PrivateDirectory::create(&path).unwrap();
    (git, hooks, base, exe)
}

#[test]
#[ignore = "native subprocess fixture"]
fn allocation_worker() {
    let home = PathBuf::from(std::env::var_os("PLUGNESS_HOME").unwrap());
    let f = Fixture::new(None);
    let git = std::env::var("WORKCELL_GIT").ok().map(|_| git_fixture(&f));
    fs::write(home.join("allocation.json"),serde_json::to_vec(&json!({"root":f.root,"digest":f.digest.as_str(),"manifest":f.manifest.as_str(),"configuration":f.configuration.as_str(),"brief":f.runtime_brief,"git":git.as_ref().map(|(_,h,b,e)|json!({"hooks":h.path(),"base":b,"executable":e}))})).unwrap()).unwrap();
    let mut driver = f.driver(Some(json!(["Read"])), false);
    let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
    if let Some((git, hooks, base, _)) = &git {
        start_cell(
            &f,
            &mut store,
            &mut driver,
            &FakeClock::new(1000).unwrap(),
            Workcell::Git {
                git,
                hooks,
                base_commit: base,
            },
        );
        panic!("allocation kill did not fire");
    }
    let result = f.start(&mut store, &mut driver, &FakeClock::new(1000).unwrap());
    panic!("allocation kill did not fire: {:?}", result.err());
}

#[test]
fn vt_flt_05_native_kill_allocation_reclaims_same_task_directory() {
    for git_mode in [false, true] {
        let control = Fixture::new(None);
        let home = control.root.join("fault-home");
        #[cfg(windows)]
        let home = PathBuf::from(home.to_str().unwrap().trim_start_matches(r"\\?\"));
        let private = plugness_platform::PrivateDirectory::create(&home).unwrap();
        private
            .create_file("failpoints.json")
            .unwrap()
            .write_all(br#"{"FP-WCL-CREATED":{"nth":1,"action":"kill"}}"#)
            .unwrap();
        drop(private);
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "workcell_recovery::allocation_worker",
            "--ignored",
            "--nocapture",
        ])
        .env("PLUGNESS_HOME", &home);
        if git_mode {
            cmd.env("WORKCELL_GIT", "1");
        }
        let child = cmd.output_alone().unwrap();
        assert!(!child.status.success());
        assert!(
            String::from_utf8_lossy(&child.stderr)
                .contains("PLUGNESS_FAILPOINT_FIRED FP-WCL-CREATED kill"),
            "{}",
            String::from_utf8_lossy(&child.stderr)
        );
        let info: serde_json::Value =
            serde_json::from_slice(&fs::read(home.join("allocation.json")).unwrap()).unwrap();
        let mut f = child_fixture(&control, PathBuf::from(info["root"].as_str().unwrap()));
        f.digest = info["digest"].as_str().unwrap().parse().unwrap();
        f.manifest = info["manifest"].as_str().unwrap().parse().unwrap();
        f.configuration = info["configuration"].as_str().unwrap().parse().unwrap();
        f.runtime_brief = PathBuf::from(info["brief"].as_str().unwrap());
        let path = f.root.join(".plugness/state/w/default/task-1");
        assert!(path.is_dir());
        let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
        assert_eq!(
            store.session_task(&f.domain, "task-1").unwrap().state,
            "claimed"
        );
        plugness_core::startup_recovery::run(
            &f.root,
            &mut store,
            &f.domain,
            20000,
            3,
            &mut plugness_core::startup_recovery::Unavailable,
        )
        .unwrap();
        let mut driver = f.driver(Some(json!(["Read"])), false);
        let git = if git_mode {
            Some(
                plugness_core::git_process::Runner::new(std::path::Path::new(
                    info["git"]["executable"].as_str().unwrap(),
                ))
                .unwrap(),
            )
        } else {
            None
        };
        let hooks = if git_mode {
            let p = info["git"]["hooks"].as_str().unwrap();
            Some(
                plugness_platform::PrivateDirectory::open(std::path::Path::new(
                    p.trim_start_matches(r"\\?\"),
                ))
                .unwrap(),
            )
        } else {
            None
        };
        let mode = match (&git, &hooks) {
            (Some(git), Some(hooks)) => Workcell::Git {
                git,
                hooks,
                base_commit: info["git"]["base"].as_str().unwrap(),
            },
            _ => Workcell::Copy,
        };
        let run = start_cell(
            &f,
            &mut store,
            &mut driver,
            &FakeClock::new(20001).unwrap(),
            mode,
        );
        assert_eq!(run.workcell(), path);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        let trail = store
            .query_trail(
                &f.domain,
                &plugness_core::trail_store::Query {
                    limit: 1000,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(trail.records.iter().any(
            |r| r["payload"]["event"] == "setup_cleanup" && r["payload"]["stage"] == "complete"
        ));
        assert_eq!(
            store.session_task(&f.domain, "task-1").unwrap().state,
            "running"
        );
        store.verify_trail(&f.domain, 10000, None).unwrap();
        driver.stop().unwrap();
        let checks = super::fault_postconditions::assert_postconditions(
            &f.root,
            &mut store,
            &f.domain,
            &f.digest,
            &[],
            &[],
        );
        println!("VT-FLT-05 git={git_mode} postconditions={checks}");
        if let Some(git) = &git {
            let listed = git_command(git, &f.root, &["worktree", "list", "--porcelain"]);
            assert_eq!(
                listed
                    .lines()
                    .filter(|line| line.starts_with("worktree "))
                    .count(),
                2,
                "one source tree plus exactly one task worktree"
            );
        }
    }
}

#[test]
#[ignore = "native subprocess fixture"]
fn cleanup_worker() {
    let home = PathBuf::from(std::env::var_os("PLUGNESS_HOME").unwrap());
    let f = Fixture::new(None);
    let mut driver = f.driver(Some(json!(["Read"])), false);
    let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let git = std::env::var("WORKCELL_GIT").ok().map(|_| git_fixture(&f));
    let run = match &git {
        Some((git, hooks, base, _)) => start_cell(
            &f,
            &mut store,
            &mut driver,
            &clock,
            Workcell::Git {
                git,
                hooks,
                base_commit: base,
            },
        ),
        None => f.start(&mut store, &mut driver, &clock).unwrap(),
    };
    fs::write(
        run.workcell().join("input.txt"),
        b"terminal change preserved by recovery",
    )
    .unwrap();
    driver.stop().unwrap();
    store
        .ledger_transition(
            &f.domain,
            &TransitionRequest {
                task_id: "task-1",
                clock: 1000,
                actor: Actor::Core,
                event: Event::FailRunning {
                    reason: "setup_failed".into(),
                    max_attempts: 3,
                },
            },
        )
        .unwrap();
    let diff = match &git {
        Some((git, hooks, base, _)) => plugness_core::workcell_diff::git(
            run.workcell(),
            &f.root,
            base,
            base,
            git,
            hooks,
            Duration::from_secs(30),
            16 * 1024 * 1024,
        )
        .unwrap(),
        None => run.copy_diff().unwrap(),
    };
    fs::write(
        home.join("recovery.json"),
        serde_json::to_vec(
            &json!({"root":f.root,"workcell":run.workcell(),"session":run.session,"diff":diff}),
        )
        .unwrap(),
    )
    .unwrap();
    let mode = match &git {
        Some((git, hooks, base, _)) => plugness_core::session_cleanup::Mode::Git {
            git,
            hooks,
            base,
            head: base,
        },
        None => plugness_core::session_cleanup::Mode::Copy,
    };
    plugness_core::session_cleanup::cleanup(
        &run,
        &mut store,
        &mut driver,
        &".plugness/state/w".parse().unwrap(),
        mode,
        &clock,
    )
    .unwrap();
    panic!("cleanup kill did not fire");
}

#[test]
fn vt_flt_12_native_kill_cleanup_resumes_once_and_preserves_changed_files() {
    for git_mode in [false, true] {
        for mutation in ["none", "changed", "partial"] {
            let owner = Fixture::new(None);
            let home = owner.root.join("fault-home");
            #[cfg(windows)]
            let home = PathBuf::from(home.to_str().unwrap().trim_start_matches(r"\\?\"));
            let private = plugness_platform::PrivateDirectory::create(&home).unwrap();
            private
                .create_file("failpoints.json")
                .unwrap()
                .write_all(br#"{"FP-WCL-CLEANUP-MID":{"nth":1,"action":"kill"}}"#)
                .unwrap();
            drop(private);
            let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
            cmd.args([
                "--exact",
                "workcell_recovery::cleanup_worker",
                "--ignored",
                "--nocapture",
            ])
            .env("PLUGNESS_HOME", &home);
            if git_mode {
                cmd.env("WORKCELL_GIT", "1");
            }
            let child = cmd.output_alone().unwrap();
            assert!(!child.status.success());
            assert!(
                String::from_utf8_lossy(&child.stderr)
                    .contains("PLUGNESS_FAILPOINT_FIRED FP-WCL-CLEANUP-MID kill"),
                "{}",
                String::from_utf8_lossy(&child.stderr)
            );
            let info: serde_json::Value =
                serde_json::from_slice(&fs::read(home.join("recovery.json")).unwrap()).unwrap();
            let root = PathBuf::from(info["root"].as_str().unwrap());
            let path = PathBuf::from(info["workcell"].as_str().unwrap());
            assert!(path.is_dir());
            if mutation == "changed" {
                fs::write(path.join("unexpected.txt"), b"must not delete").unwrap();
            }
            if mutation == "partial" {
                fs::remove_file(path.join("input.txt")).unwrap();
            }
            let mut store = Store::open(&root, &owner.domain, Default::default()).unwrap();
            if mutation == "changed" {
                let failure = plugness_core::session_cleanup::recover_pending(
                    &root,
                    &mut store,
                    &owner.domain,
                    2000,
                )
                .unwrap_err();
                assert_eq!(failure.reason, "cleanup_tree_changed");
                assert!(path.join("unexpected.txt").exists());
                fs::remove_file(path.join("unexpected.txt")).unwrap();
            }
            // The regular startup path invokes cleanup recovery, not a test-only
            // reconstruction of Running or a fabricated admission object.
            plugness_core::startup_recovery::run(
                &root,
                &mut store,
                &owner.domain,
                2000,
                3,
                &mut plugness_core::startup_recovery::Unavailable,
            )
            .unwrap();
            assert!(!path.exists());
            assert_eq!(
                plugness_core::session_cleanup::recover_pending(
                    &root,
                    &mut store,
                    &owner.domain,
                    2001
                )
                .unwrap(),
                0
            );
            let local = plugness_core::artifact_store::Local::open(&root).unwrap();
            let versions = local
                .list_versions(&store, &owner.domain, "task-1", "workcell.diff")
                .unwrap();
            assert_eq!(versions.len(), 1);
            let expected: Vec<u8> = serde_json::from_value(info["diff"].clone()).unwrap();
            assert_eq!(
                local
                    .get(&mut store, &owner.domain, &versions[0].key, 2001)
                    .unwrap(),
                expected
            );
            let trail = store
                .query_trail(
                    &owner.domain,
                    &plugness_core::trail_store::Query {
                        limit: 1000,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert!(
                trail
                    .records
                    .iter()
                    .any(|r| r["payload"]["outcome"] == "cleanup_failed"
                        && r["payload"]["reason"] == "cleanup_interrupted")
            );
            assert!(
                trail
                    .records
                    .iter()
                    .any(|r| r["payload"]["reason"] == "cleanup_complete")
            );
            store.verify_trail(&owner.domain, 10000, None).unwrap();
            let checks = super::fault_postconditions::assert_postconditions(
                &root,
                &mut store,
                &owner.domain,
                &owner.digest,
                &[],
                &[],
            );
            println!("VT-FLT-12 git={git_mode} mutation={mutation} postconditions={checks}");
            drop(local);
            drop(store);
            drop(child_fixture(&owner, root));
            drop(owner);
        }
    }
}
