use super::*;
/// Actual subprocess modes, routed through the same publication check and
/// diagnostic projection as CLI compilation. No publication on any failure.
#[test]
fn annex_f_frontend_fault_modes_preserve_active_snapshot() {
    use plugness_core::{cli_failure, config_load, config_publish};
    let mut rows = Vec::new();
    for (mode, expected) in [
        ("nondeterministic", "PLG-8101"),
        ("slow", "PLG-8104"),
        ("oversize", "PLG-8002"),
        ("wrong-protocol", "PLG-8103"),
        ("wrong-ir-version", "PLG-3001"),
        ("crash", "PLG-8302"),
        ("bad-json", "PLG-8302"),
        ("reads-outside", "PLG-3107"),
        ("hash-mismatch", "PLG-8102"),
        ("two-detect", "PLG-8301"),
    ] {
        let actual_mode = match mode {
            "wrong-protocol" => "handshake-protocol",
            "bad-json" => "wire-banner",
            "hash-mismatch" => "ir",
            _ => mode,
        };
        let root = Root::new(actual_mode);
        fs::write(
            root.0.join("fake-mode.json"),
            json!({"mode":if mode=="hash-mismatch"{"ir"}else{mode}}).to_string(),
        )
        .unwrap();
        let bundle = root.0.join("bundle");
        fs::create_dir(&bundle).unwrap();
        let exe = bundle.join(format!(
            "plugness-frontend-fake{}",
            std::env::consts::EXE_SUFFIX
        ));
        fs::copy(env!("CARGO_BIN_EXE_plugness-test-frontend"), &exe).unwrap();
        let hash = format!("{:x}", Sha256::digest(fs::read(&exe).unwrap()));
        let platform = frontend_launch::platform().unwrap();
        let mut entries = vec![
            json!({"name":"fake","version":"0.1.0","platform":platform,"sha256":if mode=="hash-mismatch"{"0".repeat(64)}else{hash.clone()}}),
        ];
        if mode == "two-detect" {
            fs::copy(
                &exe,
                bundle.join(format!(
                    "plugness-frontend-other{}",
                    std::env::consts::EXE_SUFFIX
                )),
            )
            .unwrap();
            entries
                .push(json!({"name":"other","version":"0.1.0","platform":platform,"sha256":hash}));
        }
        let lock = bundle.join("frontends.lock");
        fs::write(
            &lock,
            json!({"formatVersion":1,"frontends":entries}).to_string(),
        )
        .unwrap();
        // A published valid old generation must remain selectable after rejection.
        let old = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"old","max_turns":10}}}}]});
        let old =
            plugness_ir::document::normalize_direct_ir(&old, &"old.json".parse().unwrap()).unwrap();
        let artifacts = plugness_core::snapshot_publication::Artifacts::from_candidate(
            plugness_ir::snapshot::candidate(&old.value).unwrap(),
            &Default::default(),
        )
        .unwrap();
        plugness_core::snapshot_publication::publish(&root.0, &artifacts).unwrap();
        let active = fs::read(root.0.join(".plugness/state/active.json")).unwrap();
        let result = config_publish::check(
            config_load::Request {
                project_root: &root.0,
                source: config_load::Source::Frontend {
                    explicit: if mode == "two-detect" {
                        None
                    } else {
                        Some("fake")
                    },
                    lock_path: &lock,
                    search_directories: &[bundle],
                    reproduce: mode == "nondeterministic",
                },
                core_version: "0.1.0",
                compile_options: json!({}),
                limits: Limits {
                    compile: Duration::from_millis(100),
                    light: Duration::from_secs(3),
                    shutdown: Duration::from_millis(100),
                    max_line: 4096,
                    max_output: 4096,
                },
                max_source_bytes: 4096,
            },
            &Default::default(),
            &Default::default(),
            None,
            plugness_core::extension_code::Limits {
                max_entries: 10,
                max_bytes: 4096,
            },
            |_, _| true,
        );
        let diagnostics = match result {
            Err(error) => cli_failure::from_error(&error, "fake").diagnostics,
            Ok(config_publish::Check::Rejected(report))
            | Ok(config_publish::Check::Pending(report)) => report
                .configuration
                .frontend_diagnostics
                .into_iter()
                .chain(report.configuration.diagnostics.iter().map(|d| d.to_json()))
                .collect(),
            Ok(_) => panic!("fault accepted: {mode}"),
        };
        assert!(
            diagnostics.iter().any(|d| d["code"] == expected),
            "{mode}: {diagnostics:?}"
        );
        assert_eq!(
            fs::read(root.0.join(".plugness/state/active.json")).unwrap(),
            active
        );
        assert!(plugness_core::snapshot_store::load_artifacts(&root.0, artifacts.digest()).is_ok());
        rows.push(json!({"mode":mode,"diagnostics":diagnostics,"activePreserved":true,"oldSnapshotReadable":true,"passed":true}));
    }
    if let Some(path) = std::env::var_os("PLUGNESS_PARITY_FRONTEND_REPORT") {
        fs::write(path,json!({"passed":true,"internalModes":rows,"network":{"status":"pending_verification","required":"local Docker bridge controls and network-none job: ci/run-parity-network-linux.ps1"}}).to_string()).unwrap();
    }
}

#[test]
#[ignore = "requires a controlled reachable endpoint outside the isolated job"]
fn network_control_endpoint_is_reachable() {
    let address = std::env::var("PLUGNESS_FRONTEND_NETWORK_ENDPOINT").expect("controlled endpoint");
    let endpoint = address.parse().unwrap();
    let stream = std::net::TcpStream::connect_timeout(&endpoint, Duration::from_secs(2))
        .expect("positive network control must connect");
    drop(stream);
    fs::write(
        std::env::var_os("PLUGNESS_NETWORK_CONTROL_PROOF").unwrap(),
        json!({"endpoint":address,"reachable":true,"phase":"positive-control"}).to_string(),
    )
    .unwrap();
}
#[test]
#[ignore = "requires no-network OS job plus positive control proof from a separate networked job"]
fn frontend_network_attempt_is_blocked_by_no_network_job() {
    let proof: serde_json::Value = serde_json::from_slice(
        &fs::read(std::env::var_os("PLUGNESS_NETWORK_CONTROL_PROOF").unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(proof["reachable"], true);
    assert_eq!(proof["phase"], "positive-control");
    let address = std::env::var("PLUGNESS_FRONTEND_NETWORK_ENDPOINT").unwrap();
    assert_eq!(proof["endpoint"], address);
    let root = Root::new("network");
    fs::write(
        root.0.join("fake-mode.json"),
        json!({"mode":"network","endpoint":address}).to_string(),
    )
    .unwrap();
    let mut child = spawn_with_limits(
        &root,
        Limits {
            compile: Duration::from_secs(4),
            light: Duration::from_secs(3),
            shutdown: Duration::from_millis(200),
            max_line: 8192,
            max_output: 8192,
        },
    );
    child.handshake("0.1.0").unwrap();
    child.compile(json!({"root":root.0})).unwrap();
    child.shutdown().unwrap();
    let observation: serde_json::Value =
        serde_json::from_slice(&fs::read(root.0.join("network-attempt.json")).unwrap()).unwrap();
    assert_eq!(observation["attempted"], true);
    assert_eq!(
        observation["connected"], false,
        "no-network job allowed the forbidden connection"
    );
    fs::write(
        std::env::var_os("PLUGNESS_PARITY_NETWORK_REPORT").unwrap(),
        json!({"mode":"network","passed":true,"control":proof,"observation":observation})
            .to_string(),
    )
    .unwrap();
}
