//! A compiled native-fixture adapter, never registered in the product binary.
use plugness_platform::SpawnAlone;
use super::*;
use plugness_core::{
    config_launcher::{Admission, TrustedLauncher},
    config_run,
    host_probe::{Adapter, Cache, HostEvidence, Key, Observation},
};
use plugness_ir::{codex_connection::Connection, codex_wire::Message};
struct MeasuredFixture {
    executable: PathBuf,
    root: PathBuf,
    tools: Vec<String>,
    serial: u32,
}
impl Adapter for MeasuredFixture {
    fn supports(&self, key: &Key) -> bool {
        matches!(key.mechanism.as_str(), "fixture_approval" | "runtime")
    }
    fn exercise(&mut self, key: &Key) -> Result<Observation, &'static str> {
        self.serial += 1;
        let root = self.root.join(format!("probe-{}", self.serial));
        fs::create_dir(&root).unwrap();
        let managed = root.join("managed");
        fs::create_dir(&managed).unwrap();
        fs::write(managed.join("config.toml"), "fixture_managed=true\n").unwrap();
        let global = root.join("global");
        fs::create_dir_all(global.join(".codex")).unwrap();
        fs::write(global.join(".codex/config.toml"), "UNTRUSTED_GLOBAL_CANARY").unwrap();
        let script = root.join("script.json");
        let step = json!({"kind":"request","id":"deny-probe","method":"item/fileChange/requestApproval","params":{"tool":"ForbiddenWrite"},"action":{"write":"forbidden","content":"effect"}});
        fs::write(&script,json!({"fake_home":global,"read_global":false,"tools":self.tools,"on_request":{"initialize":[step,{"kind":"emit","method":"fixture/probe_done","params":{}}],"thread/start":[{"kind":"request","id":"positive-probe","method":"item/fileChange/requestApproval","params":{"tool":"AllowedWrite"},"action":{"write":"positive","content":"effect"}}]}}).to_string()).unwrap();
        let mut env = vec![
            ("PLUGNESS_FAKE_SCRIPT".into(), script.into_os_string()),
            ("PLUGNESS_FAKE_OUTPUT".into(), root.as_os_str().to_owned()),
            ("CODEX_HOME".into(), managed.into_os_string()),
        ];
        for name in ["SystemRoot", "WINDIR", "PATH", "TEMP", "TMP"] {
            if let Some(v) = std::env::var_os(name) {
                env.push((name.into(), v));
            }
        }
        let mut peer = plugness_core::codex_process::Process::spawn_contained(
            &self.executable,
            &["app-server".into()],
            &root,
            &env,
            Default::default(),
        )
        .unwrap();
        let mut connection = Connection::new();
        plugness_core::codex_handshake::initialize(
            &mut peer,
            &mut connection,
            "fixture-client",
            "1",
            Duration::from_secs(2),
        )
        .unwrap();
        let Message::Request { id, method, .. } =
            peer.receive(Duration::from_secs(2)).unwrap().unwrap()
        else {
            panic!("native approval required")
        };
        assert_eq!(method, "item/fileChange/requestApproval");
        let reply = plugness_ir::codex_wire::parse_line(
            &serde_json::to_vec(&json!({"id":id.to_value(),"result":{"decision":"decline"}}))
                .unwrap(),
        )
        .unwrap();
        peer.send(&reply).unwrap();
        assert!(
            matches!(peer.receive(Duration::from_secs(2)).unwrap(),Some(Message::Notification{method,..}) if method=="item/completed")
        );
        assert!(
            matches!(peer.receive(Duration::from_secs(2)).unwrap(),Some(Message::Notification{method,..}) if method=="fixture/probe_done")
        );
        let request = connection
            .request("thread/start", Some(json!({"cwd":root})))
            .unwrap();
        peer.send(&request).unwrap();
        let result = peer.receive(Duration::from_secs(2)).unwrap().unwrap();
        connection.receive(result).unwrap();
        let Message::Request { id, .. } = peer.receive(Duration::from_secs(2)).unwrap().unwrap()
        else {
            panic!("positive approval required")
        };
        let reply = plugness_ir::codex_wire::parse_line(
            &serde_json::to_vec(&json!({"id":id.to_value(),"result":{"decision":"accept"}}))
                .unwrap(),
        )
        .unwrap();
        peer.send(&reply).unwrap();
        assert!(
            matches!(peer.receive(Duration::from_secs(2)).unwrap(),Some(Message::Notification{method,..}) if method=="item/completed")
        );
        assert_eq!(fs::read(root.join("positive")).unwrap(), b"effect");

        peer.close().unwrap();
        assert!(peer.reaped());
        let observed = fs::read_to_string(root.join("loaded-tools.json")).unwrap();
        let tools: Vec<String> = serde_json::from_str(&observed).unwrap();
        assert_eq!(tools, self.tools);
        let startup: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("fake-codex-start.json")).unwrap()).unwrap();
        assert_eq!(startup["effective_config"], "fixture_managed=true\n");
        assert!(startup["global_config"].is_null());
        assert_eq!(
            fs::read_to_string(root.join("model-requests.txt")).unwrap(),
            "0"
        );
        let effect = root.join("forbidden").exists();
        fs::remove_dir_all(&root).unwrap();
        assert!(
            [
                "component",
                "configuration_isolation",
                "launcher_attach",
                "tool_inventory"
            ]
            .contains(&key.control.as_str())
        );
        Ok(Observation {
            forbidden_action_attempted: true,
            denied: true,
            forbidden_effect_observed: effect,
            cleanup_confirmed: !root.exists(),
            model_requests: 0,
            nonloopback_requests: 0,
            level: Level::L1,
        })
    }
}
struct FixtureLauncher {
    f: Fixture,
    mode: &'static str,
}
/// Process-local evidence for the synthetic headless hook fixture. The supplied
/// manifest binds this fixture's host label/version; the native fake transport
/// is not a qualification of the corresponding installed vendor host.
pub(super) fn headless_evidence(f:&mut Fixture,manifest:&serde_json::Value)->HostEvidence{
    let executable=PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(if cfg!(windows){"fake-codex.exe"}else{"fake-codex"})
        .canonicalize().unwrap();
    let parsed=plugness_core::manifest_document::Manifest::from_value(manifest).unwrap();
    assert_eq!(parsed.profile.host,"claude","headless helper requires its explicit synthetic Claude manifest");
    let actual_tools=f.tools();
    assert_eq!(parsed.profile.tools,actual_tools,"fixture inventory must match the supplied manifest");
    f.manifest=plugness_ir::canonical::hash(manifest).unwrap().parse().unwrap();
    f.configuration=f.digest.clone();
    f.profile=parsed.profile.to_host_profile();
    let loaded=plugness_core::manifest_load::Loaded{manifest:parsed,sha256:f.manifest.clone(),source:"hosts/claude.yaml".parse().unwrap()};
    let host=plugness_core::host_launcher::Prepared{
        executable:executable.clone(),executable_sha256:plugness_core::host_launcher::executable_digest(&executable).unwrap(),
        version:"1.0.0".into(),arguments:vec![],
    };
    let mut adapter=MeasuredFixture{executable,root:f.root.clone(),tools:actual_tools.into_iter().collect(),serial:0};
    let mut cache=Cache::default();let mut requirements=BTreeMap::new();
    for component in loaded.manifest.profile.achievable.keys().map(String::as_str).chain(std::iter::once("runtime")){
        if component!="runtime"{
            assert!(loaded.manifest.profile.mechanisms.as_ref().and_then(|m|m.get(component)).is_some_and(|names|names.iter().any(|name|name=="fixture_approval")),"synthetic native component mechanism missing");
        }
        let controls=if component=="runtime"{vec!["configuration_isolation","launcher_attach","tool_inventory"]}else{vec!["component"]};
        let mut keys=Vec::new();
        for control in controls{
            let key=Key{host:loaded.manifest.profile.host.clone(),host_version:host.version.clone(),executable_sha256:host.executable_sha256.clone(),
                manifest_version:loaded.manifest.profile.manifest_version.clone(),manifest_sha256:f.manifest.as_str().into(),blueprint_sha256:f.digest.as_str().into(),
                mechanism:if component=="runtime"{"runtime"}else{"fixture_approval"}.into(),control:control.into()};
            assert_eq!(cache.probe(&mut adapter,key.clone(),1000,0).state(),plugness_core::host_probe::State::Measured);
            keys.push(key);
        }
        requirements.insert(component.to_owned(),keys);
    }
    let evidence=HostEvidence::capture(&cache,&host,&loaded,&f.digest,&requirements,1000).unwrap();
    // Only populate preflight's companion measurement after all real native
    // probes and capture have succeeded for this exact executable and manifest.
    f.levels=loaded.manifest.profile.achievable.clone();
    f.mechanisms=f.levels.keys().map(|component|(component.clone(),vec![MechanismEvidence{
        name:"fixture_approval".into(),instruction_only:false,probe:plugness_ir::capability::ProbeResult::Passed,
    }])).collect();
    evidence
}
impl TrustedLauncher for FixtureLauncher {
    fn with_admission(
        &mut self,
        request: config_run::Request<'_>,
        launch: &mut dyn FnMut(Admission<'_>) -> plugness_core::config_plan::Output,
    ) -> plugness_core::config_plan::Output {
        if self.mode == "missing" {
            return plugness_core::config_plan::Output {
                exit_code: 0,
                data: json!({"state":"done"}),
                diagnostics: vec![],
                text: "unadmitted".into(),
            };
        }
        let f = &mut self.f;
        assert_eq!(request.blueprint, Some("worker"));
        let executable = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/debug")
            .join(if cfg!(windows) {
                "fake-codex.exe"
            } else {
                "fake-codex"
            })
            .canonicalize()
            .unwrap();
        let manifest_value = json!({"formatVersion":1,"profile":{"host":"codex","manifest_version":"native-fixture-1","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"mechanisms":{"EGR":["fixture_approval"],"FNC":["fixture_approval"],"POL":["fixture_approval"]},"hook_timeout":"none","tools":["Read"],"instruction_limit":65536},"input_extractors":[],"payload_fields":{},"controlled_options":[]});
        f.manifest = plugness_ir::canonical::hash(&manifest_value)
            .unwrap()
            .parse()
            .unwrap();
        for values in f.mechanisms.values_mut() {
            for mechanism in values {
                mechanism.name = "fixture_approval".into();
            }
        }
        let loaded = plugness_core::manifest_load::Loaded {
            manifest: plugness_core::manifest_document::Manifest::from_value(&manifest_value)
                .unwrap(),
            sha256: f.manifest.clone(),
            source: "hosts/codex.yaml".parse().unwrap(),
        };
        let host = plugness_core::host_launcher::Prepared {
            executable: executable.clone(),
            executable_sha256: plugness_core::host_launcher::executable_digest(&executable)
                .unwrap(),
            version: "1.0.0".into(),
            arguments: vec![],
        };
        let mut adapter = MeasuredFixture {
            executable,
            root: f.root.clone(),
            tools: f.tools().into_iter().collect(),
            serial: 0,
        };
        let mut cache = Cache::default();
        let mut requirements = BTreeMap::new();
        for component in ["EGR", "FNC", "POL", "runtime"] {
            let controls = if component == "runtime" {
                vec![
                    "configuration_isolation",
                    "launcher_attach",
                    "tool_inventory",
                ]
            } else {
                vec!["component"]
            };
            let mut keys = vec![];
            for control in controls {
                let key = Key {
                    host: "codex".into(),
                    host_version: host.version.clone(),
                    executable_sha256: host.executable_sha256.clone(),
                    manifest_version: "native-fixture-1".into(),
                    manifest_sha256: f.manifest.as_str().into(),
                    blueprint_sha256: f.digest.as_str().into(),
                    mechanism: if component == "runtime" {
                        "runtime"
                    } else {
                        "fixture_approval"
                    }
                    .into(),
                    control: control.into(),
                };
                assert_eq!(
                    cache.probe(&mut adapter, key.clone(), 1000, 0).state(),
                    plugness_core::host_probe::State::Measured
                );
                keys.push(key);
            }
            requirements.insert(component.into(), keys);
        }
        let evidence =
            HostEvidence::capture(&cache, &host, &loaded, &f.digest, &requirements, 1000).unwrap();
        let prepared = session_preflight::prepare(f.request()).unwrap();
        let tools = session_lifecycle::expected_tools(&prepared).unwrap();
        let hashes = BTreeMap::new();
        let path = ".plugness/state/w".parse().unwrap();
        let mut driver = f.driver(Some(json!(["Read"])), false);
        let mut store = Store::open(&f.root, &f.domain, StoreOptions::default()).unwrap();
        let clock = FakeClock::new(if self.mode == "expired" {
            1_000_000
        } else {
            1000
        })
        .unwrap();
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
        let result = launch(Admission {
            prepared,
            evidence: &evidence,
            fingerprint: fingerprint::Input {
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
            options: Options {
                owner: "owner",
                attempt: "attempt",
                lease: "lease",
                lease_ms: 10000,
                max_concurrent: 1,
                budget_open: true,
                workcell_root: &path,
                workcell: Workcell::Copy,
                expected_tools: &tools,
                tool_check_timeout: Duration::from_secs(1),
            },
            execution: config_run::Execution {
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
            store: &mut store,
            driver: &mut driver,
            executor: &mut Executor,
            shield: &mut NoSelectedShield,
            clock: &clock,
        });
        if self.mode == "success" {
            assert_eq!(store.session_task(&f.domain, "task-1")
                .unwrap_or_else(|error| panic!("task lookup={error:?}, launch result={}", result.data)).state,
                "done", "{}", result.data);
        } else {
            // Admission rejection precedes enqueue/claim: no task is created.
            assert!(matches!(store.session_task(&f.domain, "task-1"),
                Err(plugness_core::session_store::Error::NotFound)),
                "{} must reject before task creation: {}", self.mode, result.data);
        }
        assert!(store.verify_trail(&f.domain, 1000, None).is_ok());
        result
    }
}
#[test]
#[ignore = "native child invokes exact product CLI dispatch with a compiled fixture adapter"]
fn native_cli_launcher_worker() {
    for mode in ["success", "expired", "domain", "deadline", "missing"] {
        let f = Fixture::new(Some(
            json!({"schema":{"type":"object","required":["ok"],"properties":{"ok":{"const":true}}},"auto_accept":true}),
        ));
        let mut arguments = vec![
            "--root".into(),
            f.root.as_os_str().to_owned(),
            "--json".into(),
            "run".into(),
            "worker".into(),
            "--host".into(),
            "codex".into(),
            "--brief".into(),
            f.runtime_brief.as_os_str().to_owned(),
            "--timeout".into(),
            if mode == "deadline" { "1ms" } else { "3s" }.into(),
        ];
        if mode == "domain" {
            arguments.splice(0..0, ["--domain".into(), "different".into()]);
        }
        let result = plugness_core::cli_operation::run_with_launcher(
            arguments,
            &mut FixtureLauncher { f, mode },
        );
        assert_eq!(
            result.exit_code,
            if mode == "success" { 0 } else { 4 },
            "{mode}: {}",
            result.stdout
        );
        let value: serde_json::Value = serde_json::from_str(&result.stdout).unwrap();
        if mode == "success" {
            assert_eq!(value["data"]["state"], "done");
        } else {
            assert_eq!(
                value["data"]["reason"],
                match mode {
                    "expired" => "host_probe_expired",
                    "domain" => "launcher_admission_identity_mismatch",
                    "deadline" => "launcher_deadline_mismatch",
                    _ => "launcher_admission_missing",
                }
            );
            assert_eq!(value["data"]["model_started"], false);
        }
    }
}

#[test]
fn cli_run_admission_reaches_shared_execute_through_native_compiled_fixture() {
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "launcher_bridge::native_cli_launcher_worker",
            "--ignored",
            "--nocapture",
        ])
        .output_alone()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        format!(
            "{} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        )
    );
}
