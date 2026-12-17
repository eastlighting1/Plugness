//! Synthetic child protocol tests using locally pinned Codex wire shapes.
//! No model/network/authentication or complete progress-driver admission claims.
use crate::{
    codex_approval_transport::Owner,
    codex_process::{Limits, Process},
    manifest_document::Manifest,
    pinned_decision::{Admitted, BudgetGateOwner, Identity, Pinned, Workspace},
    snapshot_publication::{self, Artifacts},
    sqlite_store::{Options, Store},
};
use plugness_ir::{
    document, snapshot,
    tool_exposure::{Role, Session},
    tool_port::Port,
};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::PathBuf, process::Command, time::Duration};
const WAIT: Duration = Duration::from_secs(3);
#[test]
fn dynamic_read_callback_round_trip_uses_registered_active_turn_and_result_format() {
    use plugness_ir::codex_wire::{Id, Message};
    for scenario in ["dynamic-read-content", "dynamic-read-structured"] {
        let fixture = Fixture::new();
        let admitted = fixture.admitted();
        let (mut owner, _) = Owner::start_session(fixture.process(scenario), &admitted,
            "Read", "fixture-client", "1", WAIT).unwrap();
        owner.enable_dynamic_tools(&crate::codex_file_tools::definitions()).unwrap();
        owner.start_thread(fixture.root.to_str().unwrap(), "m").unwrap();
        owner.receive(WAIT).unwrap().unwrap();
        fixture.start(&mut owner, &admitted, "synthetic committed input");
        owner.receive(WAIT).unwrap().unwrap();
        owner.receive(WAIT).unwrap().unwrap();
        let request = owner.receive(WAIT).unwrap().unwrap();
        assert!(matches!(&request, Message::Request { id: Id::String(id), method, .. }
            if id == "dynamic-read" && method == "item/tool/call"));
        let id = Id::String("dynamic-read".into());
        let call = owner.take_dynamic_call(&id).unwrap();
        assert_eq!(call.thread_id, "fixture-thread");
        assert_eq!(call.turn_id, "fixture-turn");
        assert_eq!(call.call_id, "dynamic-call-1");
        assert_eq!(call.endpoint(), "Read");
        assert_eq!(call.arguments, json!({"path":"src/main.rs"}));
        // This is a transport fixture, not a claim that a real file was read.
        owner.complete_dynamic_call(&id,
            Ok(json!({"content":"synthetic file content","sha256":"a".repeat(64)}))).unwrap();
        owner.receive(WAIT).unwrap().unwrap();
        assert!(owner.tracker().unwrap().turn().unwrap().status.is_terminal());
        let marker = owner.receive(WAIT).unwrap().unwrap();
        assert!(matches!(marker, Message::Notification { method, .. }
            if method == "fixture/dynamicReplyVerified"));
        assert_eq!(owner.take_dynamic_call(&id).unwrap_err().cause, "dynamic_call_not_pending");
        assert!(owner.direct_child_reaped());
    }
}
#[test]
fn dynamic_completion_requires_a_registered_call_and_explicit_opt_in() {
    use plugness_ir::codex_wire::Id;
    let fixture = Fixture::new();
    let admitted = fixture.admitted();
    let (mut owner, _) = Owner::start_session(fixture.process("started-first"), &admitted,
        "Read", "fixture-client", "1", WAIT).unwrap();
    owner.enable_dynamic_tools(&crate::codex_file_tools::definitions()).unwrap();
    let error = owner.complete_dynamic_call(&Id::Integer(999), Ok(json!({"content":"forged"}))).unwrap_err();
    assert_eq!(error.cause, "dynamic_call_not_pending");
    assert!(owner.direct_child_reaped());

    let (mut owner, _) = Owner::start_session(fixture.process("started-first"), &admitted,
        "Read", "fixture-client", "1", WAIT).unwrap();
    owner.enable_dynamic_tools(&crate::codex_file_tools::definitions()).unwrap();
    assert_eq!(owner.enable_dynamic_tools(&crate::codex_file_tools::definitions()).unwrap_err().cause, "dynamic_configuration_state");
    assert!(owner.direct_child_reaped());
}
#[test]
fn control_stop_requests_interrupt_refuses_new_approval_and_honors_grace() {
    let fixture = Fixture::new();
    let admitted = fixture.admitted();
    let (mut owner, _) = Owner::start_session(
        fixture.process("stop-grace"),
        &admitted,
        "Read",
        "fixture-client",
        "1",
        WAIT,
    )
    .unwrap();
    owner
        .start_thread(fixture.root.to_str().unwrap(), "m")
        .unwrap();
    owner.receive(WAIT).unwrap();
    fixture.start(&mut owner, &admitted, "synthetic input");
    owner.receive(WAIT).unwrap();
    owner.receive(WAIT).unwrap();
    let started = std::time::Instant::now();
    owner
        .stop_with_grace(&mut fixture.store(), Duration::from_millis(150))
        .unwrap();
    assert!(started.elapsed() >= Duration::from_millis(150));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(owner.direct_child_reaped());
}
#[test]
fn session_bridge_records_events_before_exposing_them_and_routes_approvals() {
    for mode in [None, Some("full"), Some("hash_only")] {
    use crate::codex_session_bridge::{Event, Session};
    let fixture = Fixture::new();
    let admitted = fixture.admitted_with_retention(mode);
    let (mut owner, _) = Owner::start_session(
        fixture.process("started-first"),
        &admitted,
        "Read",
        "fixture-client",
        "1",
        WAIT,
    )
    .unwrap();
    owner
        .start_thread(fixture.root.to_str().unwrap(), "m")
        .unwrap();
    owner.receive(WAIT).unwrap();
    fixture.start(&mut owner, &admitted, "synthetic input");
    let context = crate::decision_record::Context {
        domain: "default".parse().unwrap(),
        session: "session".into(),
        task: Some("task".into()),
        attempt: Some("attempt".into()),
        role: "main".into(),
        host: "codex".into(),
        phase: "approval_request".into(),
        tool: "Read".into(),
        tool_input: serde_json::Value::Null,
        snapshot_id: admitted.snapshot_id().clone(),
        extension_results: json!([]),
    };
    let mut session = Session::new(owner, context).unwrap();
    let mut store = fixture.store();
    let environment = crate::pinned_decision::HostEnvironment {
        cwd: &fixture.root,
        shield_flag: false,
    };
    for index in 0..3 {
        let event = session
            .poll(
                &mut store,
                &environment,
                crate::fence_host_inputs::Runtime {
                    network: plugness_ir::tool_fence::Network::None,
                    exec_filesystem_enforced: true,
                    exec_network_enforced: true,
                },
                42,
                0,
                WAIT,
                &[],
            )
            .unwrap();
        if index == 2 {
            assert!(matches!(event, Event::Approval(_)));
        }
    }
    let rows = store
        .query_trail(
            &"default".parse().unwrap(),
            &crate::trail_store::Query::default(),
        )
        .unwrap();
    assert!(rows.records.iter().any(|r| r["type"] == "host_event"));
    assert!(rows.records.iter().any(|r| r["type"] == "decision"));
    for row in rows.records.iter().filter(|r|r["type"]=="decision"||r["type"]=="host_event") {
        let body=&row["payload"];
        match mode {
            Some("hash_only")=>assert!(body.is_null()),
            Some("full")=>{if row["type"]=="decision"{assert!(body["tool_input"].is_object());}else{assert!(body.get("params").is_some());}},
            None=>{if row["type"]=="decision"{assert_eq!(body["input_summary"]["redacted"],true);assert!(body.get("tool_input").is_none());}else{assert_eq!(body["params_summary"]["redacted"],true);assert!(body.get("params").is_none());assert!(body["params_digest"].is_string());}},
            _=>unreachable!(),
        }
    }
    session.close(&mut store).unwrap();
    }
}
#[test]
fn session_bridge_audit_failure_closes_before_any_later_approval() {
    let fixture = Fixture::new();
    let admitted = fixture.admitted();
    let (mut owner, _) = Owner::start_session(
        fixture.process("started-first"),
        &admitted,
        "Read",
        "fixture-client",
        "1",
        WAIT,
    )
    .unwrap();
    owner
        .start_thread(fixture.root.to_str().unwrap(), "m")
        .unwrap();
    owner.receive(WAIT).unwrap();
    fixture.start(&mut owner, &admitted, "synthetic input");
    let context = crate::decision_record::Context {
        domain: "default".parse().unwrap(),
        session: "session".into(),
        task: Some("task".into()),
        attempt: Some("attempt".into()),
        role: "main".into(),
        host: "codex".into(),
        phase: "approval_request".into(),
        tool: "Read".into(),
        tool_input: serde_json::Value::Null,
        snapshot_id: admitted.snapshot_id().clone(),
        extension_results: json!([]),
    };
    let mut session = crate::codex_session_bridge::Session::new(owner, context).unwrap();
    let mut store = Store::open_readonly(
        &fixture.root,
        &"default".parse().unwrap(),
        Options::default(),
    )
    .unwrap();
    let environment = crate::pinned_decision::HostEnvironment {
        cwd: &fixture.root,
        shield_flag: false,
    };
    let result = session.poll(
        &mut store,
        &environment,
        crate::fence_host_inputs::Runtime {
            network: plugness_ir::tool_fence::Network::None,
            exec_filesystem_enforced: true,
            exec_network_enforced: true,
        },
        42,
        0,
        WAIT,
        &[],
    );
    assert!(matches!(result, Err("host_event_audit_failed")));
    assert!(matches!(
        session.poll(
            &mut store,
            &environment,
            crate::fence_host_inputs::Runtime {
                network: plugness_ir::tool_fence::Network::None,
                exec_filesystem_enforced: true,
                exec_network_enforced: true
            },
            43,
            0,
            WAIT,
            &[]
        ),
        Ok(crate::codex_session_bridge::Event::Host(
            crate::session_driver::HostEvent::Exited
        ))
    ));
}
struct Fixture {
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-session-owner-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self { root }
    }
    fn admitted(&self) -> Admitted { self.admitted_with_retention(None) }
    fn admitted_with_retention(&self, mode: Option<&str>) -> Admitted {
        let blueprint = json!({"instructions":"Work","tools":["Read"],"domains":["default"],"shield":["guard"],"policy":["base"],"web":"on","fence":{"shell":"on"}});
        let mut input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"main","spec":blueprint},{"kind":"Shield","name":"guard","spec":{"on_flag":"deny","input":{"patterns":[{"id":"flag","regex":"FLAG","action":"flag"},{"id":"block","regex":"BLOCK","action":"block"}]}}},{"kind":"Policy","name":"base","spec":{"rules":[{"id":"allow","tool":"Read","decide":"allow"}]}}]});
        if let Some(mode)=mode {input["resources"][0]["spec"]["retention"]=json!({"payload":mode});}
        input["resources"][1]["spec"]["check"]=json!("output");
        input["resources"].as_array_mut().unwrap().push(json!({"kind":"Check","name":"output","spec":{
            "schema":{"type":"object","properties":{"summary":{"type":"string"}},"required":["summary"],"additionalProperties":false}}}));
        let normalized =
            document::normalize_direct_ir(&input, &"fixture.json".parse().unwrap()).unwrap();
        let artifacts = Artifacts::from_candidate(
            snapshot::candidate(&normalized.value).unwrap(),
            &BTreeMap::new(),
        )
        .unwrap();
        snapshot_publication::publish(&self.root, &artifacts).unwrap();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&self.root, &domain, Options::default()).unwrap();
        let db = rusqlite::Connection::open(self.root.join(crate::sqlite_store::PATH)).unwrap();
        db.execute_batch("INSERT OR IGNORE INTO tasks(domain,task_id,blueprint,state,created,updated,origin,epoch,lease_owner,lease_expires) VALUES('default','task','main','running',1,1,'plugness',3,'worker',1000); INSERT OR IGNORE INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'session','codex','fixture',1); INSERT OR IGNORE INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES('default','lease','task','worker',1,999,1000);").unwrap();
        db.execute(
            "UPDATE attempts SET fingerprint=?1",
            [format!("sha256:{}", "a".repeat(64))],
        )
        .unwrap();
        let manifest=Manifest::from_value(&json!({"formatVersion":1,"profile":{"host":"codex","manifest_version":"fixture","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":100},"input_extractors":[{"tool":"Read","matcher":"argv","pointer":"/params/command","format":"posix_command"}],"tool_metadata":{"Read":{"kind":"shell","effect":"exec"}},"payload_fields":{},"controlled_options":[]})).unwrap();
        let tools = Port::compile(
            &json!({}),
            &blueprint,
            Session {
                role: Role::Main,
                task_bound: true,
            },
        )
        .unwrap()
        .tools()
        .iter()
        .cloned()
        .collect::<Vec<_>>();
        Pinned::load(
            &self.root,
            artifacts.digest(),
            "main",
            Identity {
                session: "session".parse().unwrap(),
                domain,
                role: Role::Main,
                task: Some("task".into()),
            },
        )
        .unwrap()
        .admit(
            &mut store,
            manifest,
            &tools,
            10,
            0,
            Workspace {
                workcell: &self.root,
                shared: None,
            },
        )
        .unwrap()
    }
    fn process(&self, scenario: &str) -> Process {
        let exe = PathBuf::from(
            std::env::var_os("PLUGNESS_TEST_CODEX_EXE")
                .expect("test-fixtures needs executable from cargo compiler-artifact"),
        );
        assert!(exe.is_absolute() && exe.is_file());
        let mut command = Command::new(exe);
        command
            .arg("session-flow")
            .env("PLUGNESS_FIXTURE_SESSION_SCENARIO", scenario);
        Process::spawn(&mut command, Limits::default()).unwrap()
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &"default".parse().unwrap(), Options::default()).unwrap()
    }
    fn start(&self, owner: &mut Owner<'_>, admitted: &Admitted, text: &str) {
        let mut store = self.store();
        if owner.applied_revision().is_none() {
            owner
                .commit_thread_baseline(&mut store, &Self::ownership(), &[])
                .unwrap();
        }
        let input = admitted
            .prepare_turn_input(
                &mut store,
                &BudgetGateOwner {
                    attempt_id: "attempt",
                    lease_owner: "worker",
                    expected_epoch: 3,
                    clock: 20,
                },
                text,
                &BTreeMap::new(),
                &[],
            )
            .unwrap();
        owner.start_turn_input(input, &store).unwrap();
    }
    fn ownership() -> BudgetGateOwner<'static> {
        BudgetGateOwner {
            attempt_id: "attempt",
            lease_owner: "worker",
            expected_epoch: 3,
            clock: 19,
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let path = self.root.canonicalize().unwrap();
        let parent = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(path.parent(), Some(parent.as_path()));
        assert!(
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("plugness-session-owner-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}
#[test]
fn server_thread_and_turn_ids_bind_callbacks_in_either_lifecycle_order() {
    for scenario in ["started-first", "response-first", "resume"] {
        let fixture = Fixture::new();
        let admitted = fixture.admitted();
        let process = fixture.process(scenario);
        let connection = process.connection_id();
        let (mut owner, _) =
            Owner::start_session(process, &admitted, "Read", "fixture-client", "1", WAIT).unwrap();
        assert_eq!(owner.connection_id(), connection);
        assert!(owner.thread_id().is_none());
        if matches!(scenario, "resume" | "history-resume") {
            owner
                .resume_thread("fixture-thread", fixture.root.to_str().unwrap(), "m")
                .unwrap();
        } else {
            owner
                .start_thread(fixture.root.to_str().unwrap(), "m")
                .unwrap();
        }
        owner.receive(WAIT).unwrap().unwrap();
        assert_eq!(owner.thread_id(), Some("fixture-thread"));
        assert!(owner.tracker().unwrap().turn().is_none());
        fixture.start(&mut owner, &admitted, "synthetic input");
        owner.receive(WAIT).unwrap().unwrap();
        owner.receive(WAIT).unwrap().unwrap();
        assert_eq!(owner.tracker().unwrap().turn().unwrap().id, "fixture-turn");
        owner.receive(WAIT).unwrap().unwrap();
        assert_eq!(owner.pending_count(), 1);
        assert_eq!(owner.connection_id(), connection);
        owner.close().unwrap();
        assert!(owner.is_closed());
    }
}
#[test]
fn premature_and_wrong_callback_ids_fail_closed() {
    for scenario in [
        "premature",
        "wrong-thread",
        "wrong-turn",
        "conflicting-turn-response",
    ] {
        let fixture = Fixture::new();
        let admitted = fixture.admitted();
        let (mut owner, _) = Owner::start_session(
            fixture.process(scenario),
            &admitted,
            "Read",
            "fixture-client",
            "1",
            WAIT,
        )
        .unwrap();
        owner
            .start_thread(fixture.root.to_str().unwrap(), "m")
            .unwrap();
        if scenario != "premature" {
            owner.receive(WAIT).unwrap().unwrap();
            fixture.start(&mut owner, &admitted, "synthetic input");
            owner.receive(WAIT).unwrap().unwrap();
            if scenario != "conflicting-turn-response" {
                owner.receive(WAIT).unwrap().unwrap();
            }
        }
        assert!(owner.receive(WAIT).is_err(), "accepted {scenario}");
        assert!(owner.is_closed());
        assert_eq!(owner.pending_count(), 0);
    }
}
#[test]
fn relaxed_policy_and_active_resume_response_cannot_bind_a_session() {
    for scenario in ["relaxed-policy", "active-resume", "wrong-resume"] {
        let fixture = Fixture::new();
        let admitted = fixture.admitted();
        let (mut owner, _) = Owner::start_session(
            fixture.process(scenario),
            &admitted,
            "Read",
            "fixture-client",
            "1",
            WAIT,
        )
        .unwrap();
        if scenario != "relaxed-policy" {
            owner
                .resume_thread("fixture-thread", fixture.root.to_str().unwrap(), "m")
                .unwrap();
        } else {
            owner
                .start_thread(fixture.root.to_str().unwrap(), "m")
                .unwrap();
        }
        assert!(owner.receive(WAIT).is_err(), "accepted {scenario}");
        assert!(owner.is_closed());
        assert!(owner.thread_id().is_none());
    }
}

#[test]
fn terminal_turn_rejects_new_callback_and_cannot_decide_pending_callback() {
    use crate::{
        decision_record::Context, decision_runtime::Call, fence_host_inputs::Runtime,
        pinned_decision::HostEnvironment, trail_store::PayloadStorage,
    };
    use plugness_ir::{codex_approval::Parsed, decision::ExtensionRound, tool_fence::Network};
    for scenario in ["terminal-before-callback", "pending-then-terminal"] {
        let fixture = Fixture::new();
        let admitted = fixture.admitted();
        let (mut owner, _) = Owner::start_session(
            fixture.process(scenario),
            &admitted,
            "Read",
            "fixture-client",
            "1",
            WAIT,
        )
        .unwrap();
        owner
            .start_thread(fixture.root.to_str().unwrap(), "m")
            .unwrap();
        owner.receive(WAIT).unwrap().unwrap();
        fixture.start(&mut owner, &admitted, "fixture");
        owner.receive(WAIT).unwrap().unwrap();
        owner.receive(WAIT).unwrap().unwrap();
        if scenario == "terminal-before-callback" {
            owner.receive(WAIT).unwrap().unwrap();
            assert!(owner.receive(WAIT).is_err());
            assert!(owner.is_closed());
        } else {
            let parsed = Parsed::parse(&owner.receive(WAIT).unwrap().unwrap()).unwrap();
            assert_eq!(owner.pending_count(), 1);
            owner.receive(WAIT).unwrap().unwrap();
            let domain = "default".parse().unwrap();
            let mut store = Store::open(&fixture.root, &domain, Options::default()).unwrap();
            let context = Context {
                domain,
                session: "session".into(),
                task: Some("task".into()),
                attempt: Some("attempt".into()),
                role: "main".into(),
                host: "codex".into(),
                phase: "approval_request".into(),
                tool: "Read".into(),
                tool_input: parsed.decision_input(),
                snapshot_id: admitted.snapshot_id().clone(),
                extension_results: json!([]),
            };
            let call = Call {
                context: &context,
                target: None,
                chain: &[],
                runtime: Runtime {
                    network: Network::None,
                    exec_filesystem_enforced: true,
                    exec_network_enforced: true,
                },
                extensions: &[],
                round: ExtensionRound::First,
                clock: 20,
            };
            let environment = HostEnvironment {
                cwd: &fixture.root,
                shield_flag: false,
            };
            assert!(
                owner
                    .decide(
                        parsed.id(),
                        &mut store,
                        &environment,
                        &call,
                        &[],
                        PayloadStorage::Full
                    )
                    .is_err()
            );
            assert!(owner.is_closed());
        }
    }
}
#[test]
fn same_connection_starts_second_turn_only_after_terminal_without_pending_callback() {
    let fixture = Fixture::new();
    let admitted = fixture.admitted();
    let process = fixture.process("two-turns");
    let id = process.connection_id();
    let (mut owner, _) =
        Owner::start_session(process, &admitted, "Read", "fixture-client", "1", WAIT).unwrap();
    owner
        .start_thread(fixture.root.to_str().unwrap(), "m")
        .unwrap();
    owner.receive(WAIT).unwrap().unwrap();
    fixture.start(&mut owner, &admitted, "first");
    for _ in 0..3 {
        owner.receive(WAIT).unwrap().unwrap();
    }
    assert_eq!(owner.pending_count(), 0);
    fixture.start(&mut owner, &admitted, "second");
    for _ in 0..3 {
        owner.receive(WAIT).unwrap().unwrap();
    }
    assert_eq!(
        owner.tracker().unwrap().turn().unwrap().id,
        "fixture-turn-2"
    );
    assert_eq!(owner.pending_count(), 1);
    assert_eq!(owner.connection_id(), id);
    owner.close().unwrap();
}

#[test]
fn blocked_foreign_and_stale_attempt_receipts_never_start_a_turn() {
    for case in ["blocked", "foreign", "stale-attempt"] {
        let fixture = Fixture::new();
        let admitted = fixture.admitted();
        let foreign = Fixture::new();
        let foreign_admitted = foreign.admitted();
        let (mut owner, _) = Owner::start_session(
            fixture.process("started-first"),
            &admitted,
            "Read",
            "fixture-client",
            "1",
            WAIT,
        )
        .unwrap();
        owner
            .start_thread(fixture.root.to_str().unwrap(), "m")
            .unwrap();
        owner.receive(WAIT).unwrap().unwrap();
        owner
            .commit_thread_baseline(&mut fixture.store(), &Fixture::ownership(), &[])
            .unwrap();
        let mut store = if case == "foreign" {
            foreign.store()
        } else {
            fixture.store()
        };
        let authority = if case == "foreign" {
            &foreign_admitted
        } else {
            &admitted
        };
        let input = authority
            .prepare_turn_input(
                &mut store,
                &BudgetGateOwner {
                    attempt_id: "attempt",
                    lease_owner: "worker",
                    expected_epoch: 3,
                    clock: 20,
                },
                if case == "blocked" { "BLOCK" } else { "safe" },
                &BTreeMap::new(),
                &[],
            )
            .unwrap();
        if case == "stale-attempt" {
            store
                .connection
                .execute("UPDATE attempts SET ended=21,outcome='aborted'", [])
                .unwrap();
        }
        assert!(
            owner.start_turn_input(input, &store).is_err(),
            "accepted {case}"
        );
        assert!(owner.tracker().unwrap().turn().is_none());
        owner.close().unwrap();
    }
}

#[test]
fn committed_flag_cannot_be_downgraded_by_false_environment_flag() {
    use crate::{
        codex_approval_transport::Status, decision_record::Context, decision_runtime::Call,
        fence_host_inputs::Runtime, pinned_decision::HostEnvironment, trail_store::PayloadStorage,
    };
    use plugness_ir::{
        codex_approval::Parsed,
        decision::{ExtensionRound, Level},
        tool_fence::Network,
    };
    let fixture = Fixture::new();
    let admitted = fixture.admitted();
    let (mut owner, _) = Owner::start_session(
        fixture.process("started-first"),
        &admitted,
        "Read",
        "fixture-client",
        "1",
        WAIT,
    )
    .unwrap();
    owner
        .start_thread(fixture.root.to_str().unwrap(), "m")
        .unwrap();
    owner.receive(WAIT).unwrap().unwrap();
    fixture.start(&mut owner, &admitted, "FLAG");
    owner.receive(WAIT).unwrap().unwrap();
    owner.receive(WAIT).unwrap().unwrap();
    let parsed = Parsed::parse(&owner.receive(WAIT).unwrap().unwrap()).unwrap();
    let context = Context {
        domain: "default".parse().unwrap(),
        session: "session".into(),
        task: Some("task".into()),
        attempt: Some("attempt".into()),
        role: "main".into(),
        host: "codex".into(),
        phase: "approval_request".into(),
        tool: "Read".into(),
        tool_input: parsed.decision_input(),
        snapshot_id: admitted.snapshot_id().clone(),
        extension_results: json!([]),
    };
    let call = Call {
        context: &context,
        target: None,
        chain: &[],
        runtime: Runtime {
            network: Network::None,
            exec_filesystem_enforced: true,
            exec_network_enforced: true,
        },
        extensions: &[],
        round: ExtensionRound::First,
        clock: 21,
    };
    let mut store = fixture.store();
    let result = owner
        .decide(
            parsed.id(),
            &mut store,
            &HostEnvironment {
                cwd: &fixture.root,
                shield_flag: false,
            },
            &call,
            &[],
            PayloadStorage::Full,
        )
        .unwrap();
    assert!(matches!(
        result,
        Status::Sent {
            decision: Level::Deny,
            ..
        }
    ));
    let payload: String = store
        .connection
        .query_row(
            "SELECT payload FROM trail WHERE type='decision' ORDER BY seq DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&payload).unwrap()["reason"],
        json!("shield_flag")
    );
    owner.close().unwrap();
}

#[test]
fn initial_ack_is_required_and_successful_baseline_audits_the_actual_method() {
    for scenario in ["no-ack", "started-first", "resume", "history-resume"] {
        let fixture = Fixture::new();
        let admitted = fixture.admitted();
        let (mut owner, _) = Owner::start_session(
            fixture.process(if scenario == "no-ack" {
                "started-first"
            } else {
                scenario
            }),
            &admitted,
            "Read",
            "fixture-client",
            "1",
            WAIT,
        )
        .unwrap();
        let mut store = fixture.store();
        if scenario == "no-ack" {
            assert!(
                owner
                    .commit_thread_baseline(&mut store, &Fixture::ownership(), &[])
                    .is_err()
            );
            assert!(owner.is_closed());
            assert_eq!(owner.applied_revision(), None);
            assert_eq!(
                store
                    .connection
                    .query_row(
                        "SELECT count(*) FROM trail WHERE type='config_applied'",
                        [],
                        |r| r.get::<_, i64>(0)
                    )
                    .unwrap(),
                0
            );
            continue;
        }
        if matches!(scenario, "resume" | "history-resume") {
            owner
                .resume_thread("fixture-thread", fixture.root.to_str().unwrap(), "m")
                .unwrap();
        } else {
            owner
                .start_thread(fixture.root.to_str().unwrap(), "m")
                .unwrap();
        }
        assert_eq!(owner.applied_revision(), None);
        owner.receive(WAIT).unwrap().unwrap();
        owner
            .commit_thread_baseline(&mut store, &Fixture::ownership(), &[])
            .unwrap();
        assert_eq!(owner.applied_revision(), Some(0));
        let raw: String = store
            .connection
            .query_row(
                "SELECT payload FROM trail WHERE type='config_applied'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            payload["method"],
            json!(if matches!(scenario, "resume" | "history-resume") {
                "resume"
            } else {
                "new_thread"
            })
        );
        assert_eq!(payload["revision"], json!(0));
        owner.close().unwrap();
    }
}

#[test]
fn baseline_audit_failure_and_wrong_requested_model_cannot_advance_owner() {
    for fail_audit in [false, true] {
        let fixture = Fixture::new();
        let admitted = fixture.admitted();
        let (mut owner, _) = Owner::start_session(
            fixture.process("started-first"),
            &admitted,
            "Read",
            "fixture-client",
            "1",
            WAIT,
        )
        .unwrap();
        let mut store = fixture.store();
        if fail_audit {
            owner
                .start_thread(fixture.root.to_str().unwrap(), "m")
                .unwrap();
            owner.receive(WAIT).unwrap().unwrap();
            store.connection.execute_batch("CREATE TRIGGER refuse_baseline BEFORE INSERT ON trail WHEN NEW.type='config_applied' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
            assert!(
                owner
                    .commit_thread_baseline(&mut store, &Fixture::ownership(), &[])
                    .is_err()
            );
        } else {
            assert!(
                owner
                    .start_thread(fixture.root.to_str().unwrap(), "wrong-model")
                    .is_err()
            );
            assert!(owner.thread_id().is_none());
        }
        assert!(owner.is_closed());
        assert_eq!(owner.applied_revision(), None);
        assert_eq!(
            store
                .connection
                .query_row(
                    "SELECT count(*) FROM trail WHERE type='config_applied'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }
}

#[test]
fn input_audited_before_config_baseline_cannot_start_a_turn() {
    let fixture = Fixture::new();
    let admitted = fixture.admitted();
    let (mut owner, _) = Owner::start_session(
        fixture.process("started-first"),
        &admitted,
        "Read",
        "fixture-client",
        "1",
        WAIT,
    )
    .unwrap();
    owner
        .start_thread(fixture.root.to_str().unwrap(), "m")
        .unwrap();
    owner.receive(WAIT).unwrap().unwrap();
    let mut store = fixture.store();
    let input = admitted
        .prepare_turn_input(
            &mut store,
            &BudgetGateOwner {
                attempt_id: "attempt",
                lease_owner: "worker",
                expected_epoch: 3,
                clock: 18,
            },
            "safe",
            &BTreeMap::new(),
            &[],
        )
        .unwrap();
    owner
        .commit_thread_baseline(&mut store, &Fixture::ownership(), &[])
        .unwrap();
    assert_eq!(owner.applied_revision(), Some(0));
    let ordered: bool = store.connection.query_row(
        "SELECT (SELECT max(seq) FROM trail WHERE type='shield') < (SELECT min(seq) FROM trail WHERE type='config_applied')",
        [], |r| r.get(0),
    ).unwrap();
    assert!(ordered);
    assert!(owner.start_turn_input(input, &store).is_err());
    assert!(owner.is_closed());
    assert!(owner.tracker().unwrap().turn().is_none());
}

#[test]
fn resumed_owner_reads_history_and_quarantines_unpaired_writes_before_actions(){
    for (status,pending) in [("completed",false),("inProgress",false),("completed",true)] {
        let fixture=Fixture::new();let admitted=fixture.admitted();let mut store=fixture.store();let domain="default".parse().unwrap();
        if pending{store.append_masked_event(&domain,&plugness_ir::trail_record::Event{kind:"write_intent".into(),time:10,session:Some("session".into()),task:Some("task".into()),attempt:Some("attempt".into()),actor:"plugness".into(),live_revision:0,payload:json!({"idempotency_key":"once","item_id":"write-fault"})}).unwrap();}
        let executable=PathBuf::from(std::env::var_os("PLUGNESS_TEST_CODEX_EXE").unwrap());let mut command=Command::new(executable);
        command.arg("fault-recovery").arg(json!({"phase":"read","result":{"thread":{"id":"thread-fault","cwd":fixture.root,"turns":[{"id":"turn-fault","status":status,"items":[]}]}}}).to_string());
        let process=Process::spawn(&mut command,Limits::default()).unwrap();let (mut owner,_)=Owner::start_session(process,&admitted,"Read","fixture-client","1",WAIT).unwrap();
        let result=owner.reconcile_stored_thread(&mut store,&domain,"task","session","thread-fault",fixture.root.to_str().unwrap(),20);
        assert_eq!(result.is_ok(),status=="completed"&&!pending,"{result:?}");
        if pending{assert_eq!(store.session_task(&domain,"task").unwrap().state,"reconcile");assert!(owner.is_closed());}
        if status=="inProgress"{assert_eq!(result.unwrap_err().cause,"recovery_turn_pending");assert!(owner.is_closed());}
        owner.close().unwrap();assert!(owner.direct_child_reaped());assert!(store.inspect_trail(&domain,1000,None).unwrap().ok);
    }
}
