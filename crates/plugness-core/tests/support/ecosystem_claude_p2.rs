use super::*;
fn fixture() -> Fixture {
    let mut f = Fixture::new(None);
    f.profile.host = "claude".into();
    let mut raw = plugness_core::snapshot_store::load_artifacts(&f.root, &f.digest).unwrap();
    raw["resources"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["kind"] == "Project")
        .unwrap()["spec"]["classes"]["fast"] = json!({"model":"fast-model","max_turns":10});
    raw["resources"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["kind"] == "Project")
        .unwrap()["spec"]["classes"]["deep"] =
        json!({"model":"deep-model","effort":"high","max_turns":10});
    let normalized = document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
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
    plugness_core::active_reference::replace(&f.root, artifacts.digest()).unwrap();
    f.digest = artifacts.digest().clone();
    f
}
fn driver(f: &Fixture, mode: &str) -> plugness_core::claude_driver::ClaudeDriver {
    let config = f.root.join("claude-managed");
    fs::create_dir(&config).unwrap();
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_plugness-test-claude"));
    let host = plugness_core::host_launcher::Prepared {
        executable_sha256: plugness_core::host_launcher::executable_digest(&executable).unwrap(),
        executable,
        version: "fixture".into(),
        arguments: vec![
            serde_json::to_string(&f.tools()).unwrap().into(),
            f.root.join("claude-trace.json").into_os_string(),
            mode.into(),
        ],
    };
    let manifest = json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"fixture","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":f.tools(),"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{"PreToolUse":{"session_id":"/session_id","tool_name":"/tool_name","tool_input":"/tool_input"}},"controlled_options":[]});
    plugness_core::claude_driver::ClaudeDriver::new(host, config)
        .unwrap()
        .with_runtime_manifest(manifest)
        .unwrap()
        .with_project_identity(f.root.clone(), f.domain.clone())
        .unwrap()
}
fn change(f: &Fixture, session: &str) {
    change_to(f, session, "fast");
}
fn change_to(f: &Fixture, session: &str, class: &str) {
    let local = |method: &str, p: &serde_json::Value| {
        plugness_core::service_api::local_call(&f.root, &f.domain, method, p, 1000).unwrap()
    };
    let request = json!({"session":session,"command":"change-class","class":class});
    let pending = local("control.send", &request);
    assert_eq!(pending["status"], "ok", "{pending}");
    assert_eq!(
        local(
            "approval.decide",
            &json!({"request_id":pending["data"]["request_id"],"decision":"approve"})
        )["status"],
        "ok"
    );
    assert_eq!(local("control.send", &request)["status"], "ok");
}
fn result(driver: &mut plugness_core::claude_driver::ClaudeDriver) -> serde_json::Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        assert!(std::time::Instant::now() < deadline);
        if let plugness_core::session_driver::HostEvent::Submitted { output, .. } =
            driver.next(Duration::from_millis(20)).unwrap()
        {
            return output;
        }
    }
}
#[test]
#[cfg_attr(not(feature = "test-fixtures"), ignore = "needs --features test-fixtures")]
fn claude_p2_native_ack_audit_before_input_and_turn_count() {
    let f = fixture();
    let mut driver = driver(&f, "success");
    let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let run = f.start(&mut store, &mut driver, &clock).unwrap();
    driver.inject("first").unwrap();
    assert_eq!(result(&mut driver)["model"], "model");
    change(&f, &run.session);
    driver.inject("second").unwrap();
    let output = result(&mut driver);
    assert_eq!(output["model"], "fast-model");
    assert!(output["audit_revision_before_input"].as_i64().unwrap() > 0);
    let connection =
        rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM runtime_turns", [], |r| r
                .get::<_, u64>(0))
            .unwrap(),
        2
    );
    driver.stop().unwrap();
}
#[test]
#[cfg_attr(not(feature = "test-fixtures"), ignore = "needs --features test-fixtures")]
fn claude_p2_native_effort_is_applied_and_confirmed_before_input() {
    let f = fixture();
    let mut driver = driver(&f, "success");
    let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let run = f.start(&mut store, &mut driver, &clock).unwrap();
    change_to(&f, &run.session, "deep");
    driver.inject("second").unwrap();
    assert_eq!(result(&mut driver)["model"], "deep-model");
    assert_eq!(driver.observed_effort(), Some("high"));
    driver.inject("third").unwrap();
    result(&mut driver);
    let trace: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(f.root.join("claude-trace.json")).unwrap()).unwrap();
    let order: Vec<_> = trace
        .iter()
        .map(|v| v["request"]["subtype"].as_str().unwrap_or("user"))
        .collect();
    assert_eq!(
        order,
        ["initialize", "set_model", "apply_flag_settings", "get_settings", "user", "user"]
    );
    driver.stop().unwrap();
}
#[test]
#[cfg_attr(not(feature = "test-fixtures"), ignore = "needs --features test-fixtures")]
fn claude_p2_native_unconfirmed_effort_sends_no_input() {
    for (mode, reason) in [
        ("ignored-effort", "claude_effort_mismatch"),
        ("reject-effort", "claude_effort_rejected"),
    ] {
        let f = fixture();
        let mut driver = driver(&f, mode);
        let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
        let clock = FakeClock::new(1000).unwrap();
        let run = f.start(&mut store, &mut driver, &clock).unwrap();
        change_to(&f, &run.session, "deep");
        assert_eq!(driver.inject("never send").unwrap_err().reason, reason);
        let trace: Vec<serde_json::Value> =
            serde_json::from_slice(&fs::read(f.root.join("claude-trace.json")).unwrap()).unwrap();
        assert!(!trace.iter().any(|v| v["type"] == "user"));
    }
}
#[test]
#[cfg_attr(not(feature = "test-fixtures"), ignore = "needs --features test-fixtures")]
fn claude_p2_native_live_turn_cap_stops_next_input() {
    let f = fixture();
    let mut driver = driver(&f, "success");
    let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let run = f.start(&mut store, &mut driver, &clock).unwrap();
    driver.inject("first").unwrap();
    result(&mut driver);
    let reply=plugness_core::service_api::local_call(&f.root,&f.domain,"live.set",&json!({"scope":"session","id":run.session,"key_path":"Project/demo:spec.classes.standard.max_turns","value":1}),1000).unwrap();
    assert_eq!(reply["status"], "ok", "{reply}");
    assert_eq!(driver.inject("never send").unwrap_err().reason, "max_turns");
    let trace: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(f.root.join("claude-trace.json")).unwrap()).unwrap();
    assert_eq!(trace.iter().filter(|v| v["type"] == "user").count(), 1);
}
#[test]
#[cfg_attr(not(feature = "test-fixtures"), ignore = "needs --features test-fixtures")]
fn claude_p2_native_rejection_stale_and_audit_failure_send_no_input() {
    for mode in ["reject", "stale", "timeout", "audit-failure"] {
        let f = fixture();
        let mut driver = driver(&f, mode);
        let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
        let clock = FakeClock::new(1000).unwrap();
        let run = f.start(&mut store, &mut driver, &clock).unwrap();
        change(&f, &run.session);
        let connection =
            rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
        if mode == "audit-failure" {
            connection.execute_batch("CREATE TRIGGER reject_p2 BEFORE INSERT ON trail WHEN NEW.type='config_applied' BEGIN SELECT RAISE(ABORT,'fixture audit unavailable'); END;").unwrap();
        }
        let error = driver.inject("never send").unwrap_err();
        assert_eq!(
            error.reason,
            match mode {
                "reject" => "claude_model_rejected",
                "stale" => "claude_model_ack_mismatch",
                "timeout" => "claude_model_ack_timeout",
                _ => "claude_config_applied_failed",
            }
        );
        let trace: Vec<serde_json::Value> =
            serde_json::from_slice(&fs::read(f.root.join("claude-trace.json")).unwrap()).unwrap();
        assert!(!trace.iter().any(|v| v["type"] == "user"));
        assert!(trace.iter().any(|v| v["request"]["subtype"] == "set_model"));
        assert_eq!(
            connection
                .query_row("SELECT count(*) FROM runtime_turns", [], |r| r
                    .get::<_, u64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT count(*) FROM trail WHERE type='config_applied'",
                    [],
                    |r| r.get::<_, u64>(0)
                )
                .unwrap(),
            1
        );
    }
}
