use super::*;
/// Invoked by the parity matrix with its exact frozen image, never a substitute IR.
#[test]
#[ignore = "requires PLUGNESS_PARITY_GOLDEN_IMAGE from native parity workflow"]
fn supplied_golden_image_executes_source_free() {
    let image = plugness_core::golden_image::read(
        &fs::read(std::env::var_os("PLUGNESS_PARITY_GOLDEN_IMAGE").expect("matrix image path"))
            .unwrap(),
    )
    .unwrap();
    let mut f = Fixture::new(None);
    let mut driver = f.driver(Some(json!(["Read"])), true);
    f.digest = image.value["snapshotId"]
        .as_str()
        .unwrap()
        .trim_start_matches("sha256:")
        .parse()
        .unwrap();
    fs::remove_file(f.root.join("input.txt")).unwrap();
    fs::rename(
        f.root.join(".plugness/state/snapshots"),
        f.root.join(".plugness/state/unavailable-snapshots"),
    )
    .unwrap();
    assert!(
        image.value["ir"]["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v["path"].as_str())
            .filter(|p| !p.starts_with("plugness:pack/"))
            .all(|p| !f.root.join(p).exists())
    );
    let mut store = Store::open(&f.root, &f.domain, StoreOptions::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let prepared = session_preflight::prepare_golden(f.request(), &image).unwrap();
    let tools = session_lifecycle::expected_tools(&prepared).unwrap();
    let hashes = BTreeMap::new();
    let path = ".plugness/state/w".parse().unwrap();
    let handoff = plugness_core::session_volume::Handoff {
        attempt_id: "attempt",
        contract_version: 1,
        generated: "1000",
        goal: "Test",
        completed: &[],
        verification: &[],
        failed: &[],
        uncertain: None,
        next: None,
        idempotency_keys: &[],
    };
    let output = plugness_core::config_run::execute(
        prepared,
        fingerprint::Input {
            plugness_version: Some("0.1.0"),
            driver_version: Some("1.0.0"),
            extension_code_hashes: Some(&hashes),
            live_revision_at_start: Some(0),
            workcell: Some(fingerprint::Workcell {
                mode: "copy",
                base_commit: "none",
            }),
            launched_by: Some(fingerprint::LaunchedBy::Plugness),
            ..Default::default()
        },
        Options {
            owner: "owner",
            attempt: "attempt",
            lease: "lease",
            lease_ms: 10000,
            max_concurrent: 1,
            budget_open: true,
            workcell_root: &path,
            workcell: Workcell::Copy,
            expected_tools: &tools,
            tool_check_timeout: Duration::from_millis(100),
        },
        plugness_core::config_run::Execution {
            poll: session_loop::Limits {
                poll: Duration::from_millis(100),
                deadline: Duration::from_secs(3),
                max_attempts: 2,
                retry_delay_ms: 0,
            },
            finish: plugness_core::session_finish::Mode::Copy,
            workcell_root: &path,
            handoff: &handoff,
            artifacts: &[],
            work: None,
        },
        &mut store,
        &mut driver,
        &mut Executor,
        &mut NoSelectedShield,
        &clock,
    );
    assert_eq!(output.exit_code, 0, "{}", output.data);
    assert_eq!(
        store.session_task(&f.domain, "task-1").unwrap().state,
        "done"
    );
    assert!(store.verify_trail(&f.domain, 1000, None).is_ok());
    let record = plugness_core::session_record::read(
        &f.root,
        &f.domain,
        &output.data["session"].as_str().unwrap().parse().unwrap(),
    )
    .unwrap();
    assert_eq!(record["fingerprint"]["golden_id"], image.id);
    let report = json!({"passed":true,"golden_id":image.id,"sourceFree":true,"nativeChild":true,"state":output.data["state"],"fingerprintGoldenId":record["fingerprint"]["golden_id"]});
    fs::write(
        std::env::var_os("PLUGNESS_PARITY_GOLDEN_REPORT").unwrap(),
        report.to_string(),
    )
    .unwrap();
}
