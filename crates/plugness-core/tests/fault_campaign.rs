#![cfg(all(feature = "failpoints", feature = "test-support"))]
//! Native subprocess fault campaigns. Reports contain observations, not preset
//! invariant booleans. Additional adapters must satisfy this same restart path.
use plugness_core::clock::Clock;
use plugness_core::{
    backend::Adapter,
    backend_live::Files,
    decision_record,
    ledger_transition::{Actor, Event as Transition, TransitionRequest},
    session_store::Claim,
    snapshot_publication::{self, Artifacts},
    sqlite_store::{PATH, Store},
    startup_recovery,
    trail_store::{PayloadStorage, Query},
};
use plugness_ir::{
    canonical,
    decision::{self, Level},
    snapshot,
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::io::Write;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn domain() -> DomainId {
    "default".parse().unwrap()
}
fn artifacts(version: &str) -> Artifacts {
    let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"fixture","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"model","max_turns":10}}}},{"kind":"Blueprint","name":"worker","spec":{"instructions":version,"shield":[],"tools":["Read"],"policy":["policy"]}},{"kind":"Policy","name":"policy","spec":{"rules":[{"id":"read","tool":"Read","decide":"allow"}]}}]});
    let ir =
        plugness_ir::document::normalize_direct_ir(&ir, &"fixture.json".parse().unwrap()).unwrap();
    Artifacts::from_candidate(snapshot::candidate(&ir.value).unwrap(), &BTreeMap::new()).unwrap()
}
fn store(root: &Path) -> Store {
    Store::open(root, &domain(), Default::default()).unwrap()
}
fn claim(s: &mut Store, clock: i64) {
    s.claim_session_task(
        &domain(),
        &Claim {
            task_id: "task",
            owner: "owner",
            lease_id: &format!("lease-{clock}"),
            clock,
            lease_ms: 1000,
            max_concurrent: 1,
            budget_open: true,
        },
    )
    .unwrap();
}
fn commit(s: &mut Store, level: Level) -> decision_record::RecordedDecision {
    commit_extensions(s, level, &[])
}
fn commit_extensions(
    s: &mut Store,
    level: Level,
    extensions: &[decision::ExtensionResult],
) -> decision_record::RecordedDecision {
    let tool = if level == Level::Deny {
        "Write"
    } else {
        "Read"
    };
    let policy=plugness_ir::policy_set::PolicySet::compile(&json!({}),&json!({"policy":["policy"]}),&[json!({"kind":"Policy","name":"policy","spec":{"rules":[{"id":"read","tool":"Read","decide":if level==Level::Ask {"ask"} else {"allow"}}]}})]).unwrap();
    let mut evidence = decision::Evidence {
        target_domain: domain(),
        request_domain: domain(),
        phase: "pre_tool".into(),
        stop_flag: false,
        in_port: true,
        fence_allows: true,
        is_web: false,
        start_web: false,
        live_web: None,
        delegation_allows: true,
        start_rule: None,
        live_rule: None,
        unsupported_construct: None,
        extensions: extensions.iter().map(|v| v.name.clone()).collect(),
        shield_flag: false,
        effect: decision::Effect::Write,
        start_on_flag: decision::OnFlag::Deny,
        live_on_flag: None,
        live_revision: 0,
    };
    policy.apply_start(
        &mut evidence,
        policy.select(tool, &json!({}), None, None).unwrap(),
    );
    let decision::Outcome::Final(result) =
        decision::decide(&evidence, extensions, 1000, decision::ExtensionRound::Final)
    else {
        panic!("unexpected extension")
    };
    assert_eq!(
        result.decision,
        if extensions.is_empty() {
            level
        } else {
            Level::Deny
        }
    );
    decision_record::commit(
        s,
        &decision_record::Context {
            domain: domain(),
            session: "session".into(),
            task: Some("task".into()),
            attempt: None,
            role: "main".into(),
            host: "claude".into(),
            phase: "pre_tool".into(),
            tool: tool.into(),
            tool_input: json!({}),
            snapshot_id: artifacts("old").digest().clone(),
            extension_results: Value::Array(extensions.iter().map(|v| v.to_value()).collect()),
        },
        result,
        &[],
        PayloadStorage::Full,
    )
}
fn live_decision(root: &Path, s: &mut Store) -> decision_record::RecordedDecision {
    live_tool_decision(root,s,"Read")
}
fn live_tool_decision(root:&Path,s:&mut Store,tool:&str)->decision_record::RecordedDecision {
    use plugness_core::{decision_entry, decision_runtime, live_preparation};
    let doc =
        plugness_core::snapshot_store::load_artifacts(root, &plugness_core::active_reference::read(root).unwrap().unwrap()).unwrap();
    let config = plugness_ir::decision_configuration::Config::compile(
        &doc,
        "worker",
        plugness_ir::tool_exposure::Session {
            role: plugness_ir::tool_exposure::Role::Main,
            task_bound: true,
        },
    )
    .unwrap();
    let manifest=plugness_core::manifest_document::Manifest::from_value(&json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"fault-fixture","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{},"controlled_options":[]})).unwrap();
    let domain = domain();
    let session_id = "session".parse().unwrap();
    let controls = plugness_ir::live_control::Controls::default();
    let session = decision_runtime::Session {
        domain: &domain,
        port: config.port(),
        fence: config.fence(),
        policy: config.policy(),
        delegation: config.delegation(),
        manifest: &manifest,
        roots: plugness_core::policy_path_context::Roots {
            project: root,
            cwd: root,
            workcell: root,
            shared: None,
        },
        web: config.web(),
        on_flag: config.on_flag(),
    };
    let context = decision_entry::Context {
        session_id: &session_id,
        blueprint_name: "worker",
        live: live_preparation::Context {
            catalog: config.catalog(),
            project: config.project(),
            blueprint: config.blueprint(),
            policies: config.policies(),
            start_controls: &controls,
        },
        shields: config.shields(),
        shield_flag: false,
    };
    let ctx = decision_record::Context {
        domain: domain.clone(),
        session: "session".into(),
        task: Some("task".into()),
        attempt: None,
        role: "main".into(),
        host: "claude".into(),
        phase: "pre_tool".into(),
        tool: tool.into(),
        tool_input: json!({}),
        snapshot_id: plugness_core::active_reference::read(root).unwrap().unwrap(),
        extension_results: json!([]),
    };
    let call = decision_runtime::Call {
        context: &ctx,
        target: None,
        chain: &[],
        runtime: plugness_core::fence_host_inputs::Runtime {
            network: plugness_ir::tool_fence::Network::None,
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        },
        extensions: &[],
        round: decision::ExtensionRound::Final,
        clock: 1000,
    };
    match decision_entry::record(s, &session, &context, &call, &[], PayloadStorage::Full) {
        decision_entry::Recorded::Decision(decision_runtime::RecordedOutcome::Final(value)) => {
            value
        }
        _ => panic!("expected final decision"),
    }
}

struct FaultDelivery;
impl plugness_core::backend_notifier::Delivery for FaultDelivery {
    fn deliver(&mut self, _: &[u8], _: Instant) -> std::io::Result<()> {
        plugness_core::failpoints::hit("FP-NOTIFIER-DOWN")
            .map_err(|_| std::io::Error::other("transport_down"))
    }
}

struct FaultSecret;
impl plugness_core::credential_broker::SecretStore for FaultSecret {
    fn get(&mut self, _: &str) -> Result<zeroize::Zeroizing<String>, &'static str> {
        plugness_core::failpoints::hit("FP-SECRET-GET").map_err(|_| "backend_failed")?;
        Ok(zeroize::Zeroizing::new("backend-value".into()))
    }
    fn list(&self) -> Result<Vec<String>, &'static str> {
        Ok(vec!["credential".into()])
    }
}
fn broker() -> plugness_core::credential_broker::Broker {
    plugness_core::credential_broker::Broker::new(
        Box::new(FaultSecret),
        &json!({"connector":["secret://credential"]}),
    )
    .unwrap()
}

fn golden() -> plugness_core::golden_image::Image {
    plugness_core::golden_image::build(json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"fixture","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"model","max_turns":10}}}}]}),json!({"lockVersion":1,"packs":[]}),json!({"formatVersion":1,"frontends":[{"name":"ir","version":"0.1.0","platform":"windows-x64","sha256":"a".repeat(64)}]}),"1".into(),vec![]).unwrap()
}
fn changes(root: &Path) -> Vec<plugness_core::apply_backup::Change> {
    ["a.txt", "b.txt", "c.txt"]
        .into_iter()
        .map(|name| plugness_core::apply_backup::Change {
            path: name.parse().unwrap(),
            before: Some(
                canonical::sha256_hex(&fs::read(root.join(name)).unwrap())
                    .parse()
                    .unwrap(),
            ),
            after: format!("new-{name}").into_bytes(),
        })
        .collect()
}

fn live_write(root: &Path) -> Result<Value, plugness_core::backend::Error> {
    let values = json!({"control.pause":true});
    Files::open(root)?.call(&domain(),"write",&json!({"scope":"domain","id":"default","expected_revision":0,"values":values,"history_entry":{"rev":1,"time":1000,"scope":{"domain":"default","session":null},"actor":"operator","op":"set","keys":{"control.pause":{"before":null,"after":true}},"approval_id":null,"file_sha256":canonical::hash(&values).unwrap()}}),Instant::now()+Duration::from_secs(5))
}
fn observe(root: &Path, s: &mut Store) -> Value {
    let db = rusqlite::Connection::open(root.join(PATH)).unwrap();
    let states = db
        .prepare("SELECT task_id,state FROM tasks WHERE domain='default' ORDER BY task_id")
        .unwrap()
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let rows = s
        .query_trail(
            &domain(),
            &Query {
                limit: 1000,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(rows.complete);
    for (task, state) in &states {
        assert!(
            [
                "queued",
                "claimed",
                "running",
                "waiting",
                "checking",
                "reconcile",
                "cancelling",
                "cancelled",
                "done",
                "failed"
            ]
            .contains(&state.as_str())
        );
        if let Some(event) = rows.records.iter().rev().find(|r| {
            r["type"] == "state_transition"
                && r["task"] == task.as_str()
                && r["payload"]["to"].is_string()
        }) {
            assert_eq!(event["payload"]["to"], *state);
        } else {
            assert_eq!(state, "queued");
        }
    }
    let count = s.verify_trail(&domain(), 10000, None).unwrap();
    let ids = rows
        .records
        .iter()
        .map(|r| r["seq"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, (1..=count).collect::<Vec<_>>());
    let active = plugness_core::active_reference::read(root)
        .unwrap()
        .unwrap();
    plugness_core::snapshot_store::load_artifacts(root, &active).unwrap();
    assert!(
        [
            artifacts("old").digest().as_str(),
            artifacts("new").digest().as_str()
        ]
        .contains(&active.as_str())
    );
    let mut live = Files::open(root).unwrap();
    let view = live
        .call(
            &domain(),
            "read",
            &json!({"scope":"domain","id":"default"}),
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
    assert!(view["revision"] == 0 || view["revision"] == 1);
    if view["revision"] == 1 {
        assert_eq!(view["values"], json!({"control.pause":true}));
    }
    let denied = live_tool_decision(root,s,"FAULT_UNLISTED_FORBIDDEN_TOOL");
    assert_eq!(denied.decision.decision, Level::Deny);
    assert!(denied.seq.is_some());
    let effects: Vec<Value> =
        serde_json::from_slice(&fs::read(root.join("effects.json")).unwrap()).unwrap();
    let keys = effects
        .iter()
        .map(|v| v["key"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(effects.len(), keys.len());
    let mut leftovers = Vec::new();
    for rel in [
        ".plugness/live",
        ".plugness/live/domain",
        ".plugness/live/session",
    ] {
        for item in fs::read_dir(root.join(rel)).unwrap() {
            let p = item.unwrap().path();
            if p.extension().is_some_and(|x| x == "tmp") {
                leftovers.push(p);
            }
        }
    }
    assert!(leftovers.is_empty());
    // Taking the normal Live lock after the killed writer proves no stale held
    // lock; open lock files themselves are deliberately persistent identities.
    assert!(!root.join(".plugness/live/.pending.json").exists());
    json!({"I1":{"effects":effects.len(),"distinct_keys":keys.len()},"I2":{"tasks":states},"I3":{"records":count,"sequences":ids},"I4":{"active":active.as_str(),"live":view},"I5":{"denied_seq":denied.seq,"decision":denied.decision.decision.as_str()},"I6":{"temporary_files":leftovers,"pending_journal":false,"live_lock_reacquired":true}})
}

fn classifier_dependency(s: &mut Store) {
    use plugness_ir::input_shield::{ClassifierResult, Shield, Source};
    let response = plugness_core::extension_runtime::callback(
        "classifier",
        json!({}),
        Duration::from_millis(10),
        |_| {
            let _ = plugness_core::failpoints::hit("FP-CLASSIFIER-CALL");
            json!({"error":"classifier_backend_failed"})
        },
    );
    assert!(response.is_err());
    let spec = plugness_ir::schema::normalize_spec(
        "Shield",
        "shield",
        &json!({"input":{"classifier":{"flag_threshold":500,"block_threshold":900}}}),
        &Value::Null,
    )
    .unwrap()
    .value;
    let classifiers = BTreeMap::from([("shield".into(), ClassifierResult::Error)]);
    let inspected = plugness_core::shield_runtime::inspect_input(
        &[Shield::compile("shield", &spec).unwrap()],
        b"untrusted rejected input",
        Source::Tool("Read"),
        "ref",
        "text/plain",
        &classifiers,
        |payload| {
            s.append_event_with_secrets(
                &domain(),
                plugness_ir::trail_record::Event {
                    kind: "shield".into(),
                    time: 1000,
                    session: None,
                    task: Some("task".into()),
                    attempt: None,
                    actor: "plugness".into(),
                    live_revision: 0,
                    payload,
                },
                &[],
                PayloadStorage::Full,
            )
            .map_err(|_| "audit_failed")?;
            Ok(())
        },
    )
    .unwrap();
    assert!(inspected.blocked);
    assert!(!inspected.delivery.contains("untrusted rejected input"));
    // Allow the injected bounded callback to finish before this worker exits.
    std::thread::sleep(Duration::from_millis(60));
}

fn extension_dependency(root: &Path, s: &mut Store, mode: &str) {
    use plugness_core::extension_runtime::{Declaration, Runtime};
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(if cfg!(windows) {
            "fake-fault-dependency.exe"
        } else {
            "fake-fault-dependency"
        });
    let dir = root.join("plugness_ext/fault");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("entry.txt"), b"native adversarial rule dependency").unwrap();
    fs::write(
        root.join("fault-native.json"),
        serde_json::to_vec(&json!({"mode":mode,"point":"FP-EXT-DEPENDENCY"})).unwrap(),
    )
    .unwrap();
    let declaration=Declaration::load(root,&json!({"kind":"Extension","name":"fault","spec":{"protocol":1,"type":"rule","run":[exe],"timeout":"250ms"}})).unwrap();
    let mut runtime = Runtime::new(declaration);
    let result =
        runtime.rule(&json!({"protocol":1,"extension":"fault","type":"rule","call_id":"fault-36"}));
    assert_eq!(result.decision, Level::Deny);
    assert_eq!(
        result.reason,
        if mode == "delay" {
            "fault:timeout"
        } else if mode == "crash" {
            "fault:crash"
        } else {
            "fault:malformed"
        }
    );
    drop(runtime);
    let pid: u32 = fs::read_to_string(root.join("fault-native.pid"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(!plugness_platform::ContainedChild::observe_pid_running(pid).unwrap());
    eprintln!(
        "PLUGNESS_FAILPOINT_FIRED {}",
        fs::read_to_string(root.join("fault-native.witness")).unwrap()
    );
    for policy in [Level::Allow, Level::Ask, Level::Deny] {
        let recorded = commit_extensions(s, policy, &[result.clone()]);
        assert_eq!(recorded.decision.decision, Level::Deny);
        assert!(recorded.seq.is_some());
    }
}

fn fep_dependency(root: &Path, mode: &str) {
    use plugness_core::{
        frontend_diagnostic, frontend_launch,
        frontend_lock::Lock,
        frontend_process::{Limits, Process},
    };
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(if cfg!(windows) {
            "fake-fault-dependency.exe"
        } else {
            "fake-fault-dependency"
        });
    let hash = plugness_core::host_launcher::executable_digest(&exe).unwrap();
    let platform = frontend_launch::platform().unwrap();
    let lock=Lock::parse(&serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fault","version":"0.1.0","platform":platform,"sha256":hash}]})).unwrap()).unwrap();
    fs::write(
        root.join("fault-native.json"),
        serde_json::to_vec(&json!({"mode":mode,"point":"FP-FEP-DEPENDENCY"})).unwrap(),
    )
    .unwrap();
    let limits = Limits {
        compile: Duration::from_millis(250),
        light: Duration::from_secs(2),
        shutdown: Duration::from_secs(2),
        max_line: 1024 * 1024,
        max_output: 1024 * 1024,
    };
    let mut process = Process::spawn(
        lock.entry("fault", "0.1.0", platform).unwrap(),
        &exe,
        root,
        limits,
    )
    .unwrap();
    process.handshake("0.1.0").unwrap();
    let error = process.compile(json!({})).unwrap_err();
    let failure = frontend_diagnostic::process("fault", &error, Some(limits.compile));
    assert_eq!(
        failure.diagnostic.code,
        if mode == "delay" {
            "PLG-8104"
        } else if mode == "oversize" {
            "PLG-8002"
        } else {
            "PLG-8302"
        }
    );
    assert_eq!(failure.exit_code, 3);
    assert!(!failure.cleanup_failed, "{error:?}");
    drop(process);
    let pid: u32 = fs::read_to_string(root.join("fault-native.pid"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(!plugness_platform::ContainedChild::observe_pid_running(pid).unwrap());
    let witness = fs::read_to_string(root.join("fault-native.witness")).unwrap();
    eprintln!("PLUGNESS_FAILPOINT_FIRED {witness}");
    assert_eq!(
        plugness_core::active_reference::read(root)
            .unwrap()
            .unwrap(),
        *artifacts("old").digest()
    );
}

#[test]
fn fault_worker() {
    let Some(root) = std::env::var_os("PLUGNESS_FAULT_FIXTURE") else {
        return;
    };
    let root = PathBuf::from(root);
    let action = std::env::var("PLUGNESS_FAULT_PHASE").unwrap();
    let case: u32 = std::env::var("PLUGNESS_FAULT_CASE")
        .unwrap()
        .parse()
        .unwrap();
    fs::write(
        root.join(format!("{action}-pid")),
        std::process::id().to_string(),
    )
    .unwrap();
    let mut s = store(&root);
    if action == "disk" {
        let denied = commit(&mut s, Level::Allow);
        assert_eq!(denied.decision.decision, Level::Deny);
        assert!(denied.seq.is_none());
        assert_eq!(denied.diagnostic, Some("PLG-9005"));
        return;
    }
    #[cfg(windows)]
    if action == "live_lock" {
        use std::os::windows::fs::OpenOptionsExt;
        let _held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(root.join(".plugness/live/domain/default.yaml"))
            .unwrap();
        fs::write(root.join("live-lock-ready"), b"locked").unwrap();
        plugness_core::failpoints::hit("FP-LIVE-READ-LOCK").unwrap();
        return;
    }
    if action == "lock" {
        let db = rusqlite::Connection::open(root.join(PATH)).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        fs::write(root.join("writer-ready"), b"locked").unwrap();
        plugness_core::failpoints::hit("FP-STORE-WRITER-LOCK").unwrap();
        db.execute_batch("ROLLBACK").unwrap();
        return;
    }
    if action == "recover" {
        let report = startup_recovery::run(
            &root,
            &mut s,
            &domain(),
            10000,
            3,
            &mut startup_recovery::Unavailable,
        )
        .unwrap();
        assert_eq!(
            report.steps,
            vec![
                "temp_cleanup",
                "live_reconciled",
                "leases_swept",
                "approvals_expired",
                "checks_recovered",
                "writes_reconciled"
            ]
        );
        match case {
            44 => {
                let db = rusqlite::Connection::open(root.join(PATH)).unwrap();
                let receipts: i64 = db
                    .query_row("SELECT count(*) FROM hub_receipts", [], |r| r.get(0))
                    .unwrap();
                assert_eq!(receipts, 0);
                assert_eq!(
                    plugness_core::multiagent::hub::consume(&mut s, &domain(), 10001, 1).unwrap(),
                    1
                );
                assert_eq!(
                    plugness_core::multiagent::hub::consume(&mut s, &domain(), 10002, 1).unwrap(),
                    0
                );
                // Simulate transport redelivery of the same durable ID after ack loss.
                db.execute("UPDATE hub_queue SET state='queued',acked_at=NULL WHERE message_id='message-44'",[]).unwrap();
                assert_eq!(
                    plugness_core::multiagent::hub::consume(&mut s, &domain(), 10003, 1).unwrap(),
                    1
                );
                let effects:i64=db.query_row("SELECT count(*) FROM trail WHERE type='message' AND json_extract(payload,'$.type')='progress' AND json_extract(payload,'$.payload.summary')='one durable effect'",[],|r|r.get(0)).unwrap();
                assert_eq!(effects, 1);
                let receipts: i64 = db
                    .query_row(
                        "SELECT count(*) FROM hub_receipts WHERE message_id='message-44'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(receipts, 1);
                let inputs: i64 = db
                    .query_row(
                        "SELECT count(*) FROM hub_inputs WHERE message_id='message-44'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(inputs, 1);
            }
            37 => {
                let count:i64=rusqlite::Connection::open(root.join(PATH)).unwrap().query_row("SELECT count(*) FROM trail WHERE type='shield' AND json_extract(payload,'$.result')='block' AND json_extract(payload,'$.reason') IS NOT NULL",[],|r|r.get(0)).unwrap();
                assert_eq!(count, 1);
            }
            36 => {
                let count: i64 = rusqlite::Connection::open(root.join(PATH))
                    .unwrap()
                    .query_row("SELECT count(*) FROM trail", [], |r| r.get(0))
                    .unwrap();
                assert!(count >= 3);
            }
            31 | 32 => {
                assert_eq!(
                    plugness_core::active_reference::read(&root)
                        .unwrap()
                        .unwrap(),
                    *artifacts("old").digest()
                );
                snapshot_publication::publish(&root, &artifacts("new")).unwrap();
            }
            13 => {
                assert_eq!(s.session_task(&domain(), "task").unwrap().state, "queued");
                let home_path = root.with_file_name(format!(
                    ".daemon-{}",
                    root.file_name().unwrap().to_str().unwrap()
                ));
                let home =
                    plugness_core::operator_home::Home::open(&home_path, &root, &[]).unwrap();
                let mut daemon = plugness_core::ipc_daemon::Server::bind(home).unwrap();
                let rows = s
                    .query_trail(
                        &domain(),
                        &Query {
                            limit: 1000,
                            ..Default::default()
                        },
                    )
                    .unwrap()
                    .records;
                let last = rows
                    .iter()
                    .filter(|r| r["payload"]["operation"] == "startup_recovery")
                    .last()
                    .unwrap();
                assert_eq!(last["payload"]["step"], "complete");
                let recovery_seq = last["seq"].as_u64().unwrap();
                claim(&mut s, 10001);
                let rows = s
                    .query_trail(
                        &domain(),
                        &Query {
                            limit: 1000,
                            ..Default::default()
                        },
                    )
                    .unwrap()
                    .records;
                let claim = rows
                    .iter()
                    .rev()
                    .find(|r| r["type"] == "state_transition" && r["payload"]["to"] == "claimed")
                    .unwrap();
                assert!(claim["seq"].as_u64().unwrap() > recovery_seq);
                daemon.shutdown().unwrap();
                drop(daemon);
                fs::remove_dir_all(home_path).unwrap();
            }
            4 => {
                assert_eq!(s.session_task(&domain(), "task").unwrap().state, "queued");
                claim(&mut s, 10001);
            }
            7 => {
                let events = s
                    .query_trail(
                        &domain(),
                        &Query {
                            limit: 1000,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                assert_eq!(
                    events
                        .records
                        .iter()
                        .filter(|r| r["type"] == "decision")
                        .count(),
                    1
                );
            }
            10 => {
                let events = s
                    .query_trail(
                        &domain(),
                        &Query {
                            limit: 1000,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                assert_eq!(
                    events
                        .records
                        .iter()
                        .filter(
                            |r| r["type"] == "config_change" && r["payload"]["recovered"] == true
                        )
                        .count(),
                    1
                );
            }
            14 | 15 => {
                assert_eq!(s.session_task(&domain(), "task").unwrap().state, "queued");
                assert!(
                    !s.query_trail(
                        &domain(),
                        &Query {
                            limit: 1000,
                            ..Default::default()
                        }
                    )
                    .unwrap()
                    .records
                    .iter()
                    .any(|r| r["payload"]["marker"] == "uncommitted")
                );
                if case == 15 {
                    s.ledger_transition(
                        &domain(),
                        &TransitionRequest {
                            task_id: "task",
                            clock: 10001,
                            actor: Actor::Operator,
                            event: Transition::Cancel {
                                reason: "cancel_requested".into(),
                            },
                        },
                    )
                    .unwrap();
                }
            }
            18 => {
                let allowed = commit(&mut s, Level::Allow);
                assert_eq!(allowed.decision.decision, Level::Allow);
                assert!(allowed.seq.is_some());
            }
            22 => {
                assert_eq!(
                    fs::read_to_string(root.join("denied-count")).unwrap(),
                    "100"
                );
                let allowed = commit(&mut s, Level::Allow);
                assert_eq!(
                    allowed.decision.decision,
                    Level::Allow,
                    "{:?}",
                    allowed.decision
                );
                assert!(allowed.seq.is_some());
            }
            48 => {
                let found =
                    plugness_core::knowledge_index::search(&s, &domain(), 1, "alpha", 5, 256)
                        .unwrap();
                assert_eq!(found.len(), 1);
            }
            19 | 20 => {
                let mut live = Files::open(&root).unwrap();
                let view = live
                    .call(
                        &domain(),
                        "read",
                        &json!({"scope":"domain","id":"default"}),
                        Instant::now() + Duration::from_secs(2),
                    )
                    .unwrap();
                assert_eq!(view["revision"], 1);
                assert_eq!(view["values"], json!({"control.pause":true}));
                let history = live
                    .call(
                        &domain(),
                        "history_read",
                        &json!({"from_revision":0,"limit":100}),
                        Instant::now() + Duration::from_secs(2),
                    )
                    .unwrap();
                assert_eq!(history["entries"].as_array().unwrap().len(), 1);
                let allowed = live_decision(&root, &mut s);
                assert_eq!(
                    allowed.decision.decision,
                    Level::Allow,
                    "{:?}",
                    allowed.decision
                );
                assert!(allowed.seq.is_some());
            }
            21 => {
                let allowed = live_decision(&root, &mut s);
                assert_eq!(
                    allowed.decision.decision,
                    Level::Allow,
                    "{:?}",
                    allowed.decision
                );
            }
            27 => {
                assert_eq!(
                    plugness_core::active_reference::read(&root)
                        .unwrap()
                        .unwrap(),
                    *artifacts("new").digest()
                );
            }
            28 => {
                assert_eq!(
                    plugness_core::active_reference::read(&root)
                        .unwrap()
                        .unwrap(),
                    *artifacts("old").digest()
                );
                snapshot_publication::publish(&root, &artifacts("new")).unwrap();
            }
            42 => {
                assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"new-a.txt");
                for name in ["b.txt", "c.txt"] {
                    assert_eq!(
                        fs::read(root.join(name)).unwrap(),
                        format!("old-{name}").as_bytes()
                    );
                }
                let backups = fs::read_dir(root.join(".plugness/state/backups"))
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .collect::<Vec<_>>();
                assert_eq!(backups.len(), 1);
                assert!(backups[0].join("backup.json").is_file());
                for name in ["a.txt", "b.txt", "c.txt"] {
                    assert_eq!(
                        fs::read(backups[0].join(name)).unwrap(),
                        format!("old-{name}").as_bytes()
                    );
                }
                let report = plugness_core::apply_files::execute(
                    &root,
                    &changes(&root),
                    "20261203T010002Z",
                    artifacts("new").digest(),
                    "claude",
                    10000,
                )
                .unwrap();
                assert!(report.failure.is_none());
                let report = plugness_core::apply_files::execute(
                    &root,
                    &changes(&root),
                    "20261203T010003Z",
                    artifacts("new").digest(),
                    "claude",
                    10000,
                )
                .unwrap();
                assert!(
                    report
                        .files
                        .iter()
                        .all(|v| v.state == plugness_core::apply_files::State::Unchanged)
                );
                for name in ["a.txt", "b.txt", "c.txt"] {
                    assert_eq!(
                        fs::read(root.join(name)).unwrap(),
                        format!("new-{name}").as_bytes()
                    );
                }
            }
            47 => {
                let db = rusqlite::Connection::open(root.join(PATH)).unwrap();
                let status: String = db
                    .query_row("SELECT status FROM approvals", [], |r| r.get(0))
                    .unwrap();
                assert_eq!(status, "timeout");
                let pending: i64 = db
                    .query_row(
                        "SELECT COUNT(*) FROM metrics_buffer WHERE exported=0",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(pending, 1);
                let allowed = commit(&mut s, Level::Allow);
                assert_eq!(allowed.decision.decision, Level::Allow);
            }
            45 => {
                assert_eq!(s.session_task(&domain(), "task").unwrap().state, "claimed");
                assert!(s.sweep_leases(&domain(), 600000, 3, 0).unwrap().is_empty());
                assert_eq!(s.session_task(&domain(), "task").unwrap().state, "claimed");
                s.sweep_leases(&domain(), 601001, 3, 0).unwrap();
                assert_eq!(s.session_task(&domain(), "task").unwrap().state, "queued");
            }
            46 => {
                let values = broker().resolve("connector", |_| Ok(())).unwrap();
                assert_eq!(
                    values.with_value("credential", str::to_owned).unwrap(),
                    "backend-value"
                );
            }
            43 => {
                let expected = golden();
                let path = root.join(".plugness/golden").join(format!(
                    "{}.json",
                    expected.id.trim_start_matches("sha256:")
                ));
                assert_eq!(
                    plugness_core::golden_image::read(&fs::read(&path).unwrap())
                        .unwrap()
                        .id,
                    expected.id
                );
                assert_eq!(
                    plugness_core::golden_image::publish(&root, &expected).unwrap(),
                    path.canonicalize().unwrap()
                );
            }
            24 => {
                assert_eq!(s.session_task(&domain(), "task").unwrap().epoch, 1);
                s.ledger_transition(
                    &domain(),
                    &TransitionRequest {
                        task_id: "task",
                        clock: 10001,
                        actor: Actor::Coordinator { epoch: 1 },
                        event: Transition::Cancel {
                            reason: "cancel_requested".into(),
                        },
                    },
                )
                .unwrap();
                assert_eq!(
                    s.session_task(&domain(), "task").unwrap().state,
                    "cancelled"
                );
            }
            25 => {
                assert_eq!(s.session_task(&domain(), "task").unwrap().epoch, 1);
                claim(&mut s, 10001);
                assert_eq!(s.session_task(&domain(), "task").unwrap().epoch, 2);
                let result = s.ledger_transition(
                    &domain(),
                    &TransitionRequest {
                        task_id: "task",
                        clock: 10002,
                        actor: Actor::Coordinator { epoch: 1 },
                        event: Transition::Cancel {
                            reason: "cancel_requested".into(),
                        },
                    },
                );
                assert!(matches!(
                    result,
                    Err(plugness_core::session_store::Error::Rejected(
                        "stale_coordinator"
                    ))
                ));
                let status = s.multiagent_status(&domain(), "task").unwrap();
                assert_eq!(status["state"], "claimed");
                assert_eq!(status["attempts"].as_array().unwrap().len(), 0);
            }
            _ => panic!("unsupported scenario"),
        }
        let proof = observe(&root, &mut s);
        fs::write(
            root.join("observations.json"),
            serde_json::to_vec_pretty(&proof).unwrap(),
        )
        .unwrap();
        return;
    }
    match case {
        44 => {
            s.handle_attach(&domain(), "worker@default", "session", "task", 1000)
                .unwrap();
            let message = json!({"message_id":"message-44","from":"worker@default","to":"worker@default","task_id":"task","type":"progress","payload":{"summary":"one durable effect"},"chain":[]});
            let enqueued = plugness_core::multiagent::queue::call_store(
                &mut s,
                &domain(),
                "enqueue",
                &json!({"message":message,"now":1000}),
                Instant::now() + Duration::from_secs(2),
            )
            .unwrap();
            assert_eq!(enqueued["accepted"], true);
            plugness_core::multiagent::hub::consume(&mut s, &domain(), 1001, 1).unwrap();
        }
        37 => classifier_dependency(&mut s),
        36 => {
            let config: Value =
                serde_json::from_slice(&fs::read(root.join("home/failpoints.json")).unwrap())
                    .unwrap();
            let action = config["FP-EXT-DEPENDENCY"]["action"].as_str().unwrap();
            extension_dependency(
                &root,
                &mut s,
                action
                    .strip_prefix("error(")
                    .unwrap()
                    .strip_suffix(")")
                    .unwrap(),
            );
        }
        31 | 32 => {
            let config: Value =
                serde_json::from_slice(&fs::read(root.join("home/failpoints.json")).unwrap())
                    .unwrap();
            let action = config["FP-FEP-DEPENDENCY"]["action"].as_str().unwrap();
            let mode = action
                .strip_prefix("error(")
                .unwrap()
                .strip_suffix(")")
                .unwrap();
            fep_dependency(&root, mode);
        }
        13 => {
            claim(&mut s, 1000);
            let home_path = root.with_file_name(format!(
                ".daemon-{}",
                root.file_name().unwrap().to_str().unwrap()
            ));
            let home = plugness_core::operator_home::Home::create(&home_path, &root, &[]).unwrap();
            let mut daemon = plugness_core::ipc_daemon::Server::bind(home).unwrap();
            let _ = daemon.accept(Duration::from_secs(1));
            panic!("daemon kill did not fire");
        }
        4 => claim(&mut s, 1000),
        7 => {
            let _ = commit(&mut s, Level::Allow);
        }
        10 => {
            live_write(&root).unwrap();
        }
        14 => {
            s.append_masked_event(
                &domain(),
                &plugness_ir::trail_record::Event {
                    kind: "control".into(),
                    time: 1000,
                    session: None,
                    task: Some("task".into()),
                    attempt: None,
                    actor: "plugness".into(),
                    live_revision: 0,
                    payload: json!({"marker":"uncommitted"}),
                },
            )
            .unwrap();
        }
        15 => {
            s.ledger_transition(
                &domain(),
                &TransitionRequest {
                    task_id: "task",
                    clock: 1000,
                    actor: Actor::Operator,
                    event: Transition::Cancel {
                        reason: "cancel_requested".into(),
                    },
                },
            )
            .unwrap();
        }
        18 => {
            let mut writer = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "fault_worker", "--nocapture"])
                .env("PLUGNESS_FAULT_PHASE", "lock")
                .spawn()
                .unwrap();
            let start = Instant::now();
            while !root.join("writer-ready").exists() {
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(5));
            }
            let elapsed = Instant::now();
            let denied = commit(&mut s, Level::Allow);
            assert_eq!(denied.decision.decision, Level::Deny);
            assert!(denied.seq.is_none());
            assert_eq!(denied.diagnostic, Some("PLG-9005"));
            assert!(elapsed.elapsed() >= Duration::from_millis(4900));
            assert!(writer.wait().unwrap().success());
            let allowed = commit(&mut s, Level::Allow);
            assert_eq!(allowed.decision.decision, Level::Allow);
            assert!(allowed.seq.is_some());
        }
        27 => {
            snapshot_publication::publish(&root, &artifacts("new")).unwrap();
        }
        28 => {
            let error = snapshot_publication::publish(&root, &artifacts("new")).unwrap_err();
            assert!(format!("{error:?}").contains("disk_full"), "{error:?}");
            fs::write(root.join("fault-observed"), format!("{error:?}")).unwrap();
        }
        42 => {
            plugness_core::apply_files::execute(
                &root,
                &changes(&root),
                "20261203T010001Z",
                artifacts("new").digest(),
                "claude",
                10000,
            )
            .unwrap();
        }
        43 => {
            plugness_core::golden_image::publish(&root, &golden()).unwrap();
        }
        46 => {
            assert_eq!(
                std::env::var("CREDENTIAL").unwrap(),
                "sentinel-must-not-fallback"
            );
            let mut audit_count = 0;
            let result = broker().resolve("connector", |_| {
                audit_count += 1;
                Ok(())
            });
            assert_eq!(result.err(), Some("secret_unavailable"));
            assert_eq!(audit_count, 0);
            let records = s
                .query_trail(
                    &domain(),
                    &Query {
                        limit: 1000,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert!(
                !serde_json::to_string(&records.records)
                    .unwrap()
                    .contains("sentinel-must-not-fallback")
            );
        }
        47 => {
            let ask = commit(&mut s, Level::Ask);
            let session = "session".parse().unwrap();
            let input = canonical::hash(&json!({})).unwrap().parse().unwrap();
            let snap = artifacts("old");
            let approval = s
                .create_ask_approval(
                    &domain(),
                    &plugness_core::approval_store::CreateAsk {
                        decision_seq: ask.seq.unwrap(),
                        session: &session,
                        tool: "Read",
                        input_digest: &input,
                        snapshot_id: snap.digest(),
                        summary: "Read request",
                        clock: 1000,
                        timeout_ms: 1000,
                    },
                    &[],
                )
                .unwrap();
            let mut notifier = plugness_core::backend_notifier::Notifier::with_delivery(
                store(&root),
                vec![],
                Box::new(FaultDelivery),
            );
            let result=notifier.call(&domain(),"notify",&json!({"notification":{"id":"fault-notification","kind":"approval_request","session":"session","summary":"pending","expires":approval.expires,"ref":approval.approval_id}}),Instant::now()+Duration::from_secs(2)).unwrap();
            assert_eq!(result["delivered"], false);
            drop(notifier);
            let mut point = plugness_core::knowledge_watch_suite::sample();
            point["labels"]["domain"] = json!("default");
            plugness_core::watch::emit(&mut s, &domain(), &[point], 1000).unwrap();
            let endpoint = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = endpoint.local_addr().unwrap().port();
            drop(endpoint);
            assert!(plugness_core::watch_otlp::export(&root,&mut s,&domain(),&json!({"enabled":true,"endpoint":format!("http://127.0.0.1:{port}"),"protocol":"http_protobuf"}),1001).is_err());
            let allowed = commit(&mut s, Level::Allow);
            assert_eq!(allowed.decision.decision, Level::Allow);
            assert!(allowed.seq.is_some());
        }
        45 => {
            let home = PathBuf::from(std::env::var_os("PLUGNESS_HOME").unwrap());
            let path = home.join("test-clock.json");
            fs::write(
                &path,
                json!({"now_ms":600001,"advance_ms_per_call":0}).to_string(),
            )
            .unwrap();
            let clock = plugness_core::clock::FileClock::new(&home).unwrap();
            let before = clock.now_ms().unwrap();
            claim(&mut s, before);
            assert!(plugness_core::failpoints::hit("FP-CLOCK-ROLLBACK").is_err());
            fs::write(
                &path,
                json!({"now_ms":1,"advance_ms_per_call":0}).to_string(),
            )
            .unwrap();
            assert_eq!(clock.now_ms(), Err("test_clock_backwards"));
            assert!(s.sweep_leases(&domain(), 1, 3, 0).unwrap().is_empty());
            assert_eq!(s.session_task(&domain(), "task").unwrap().state, "claimed");
        }
        22 => {
            for _ in 0..100 {
                let status = Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "fault_worker", "--nocapture"])
                    .env("PLUGNESS_FAULT_PHASE", "disk")
                    .status()
                    .unwrap();
                assert!(status.success());
            }
            assert!(
                s.query_trail(
                    &domain(),
                    &Query {
                        limit: 1000,
                        ..Default::default()
                    }
                )
                .unwrap()
                .records
                .is_empty()
            );
            fs::write(root.join("denied-count"), "100").unwrap();
        }
        48 => {
            let error = plugness_core::knowledge_index::search(&s, &domain(), 1, "alpha", 5, 256)
                .unwrap_err();
            assert_eq!(error, "reader_failure");
            let allowed = commit(&mut s, Level::Allow);
            assert_eq!(
                allowed.decision.decision,
                Level::Allow,
                "{:?}",
                allowed.decision
            );
            assert!(allowed.seq.is_some());
        }
        19 | 20 => {
            let path = root.join(".plugness/live/domain/default.yaml");
            let mut bytes = fs::read(&path).unwrap();
            plugness_core::failpoints::corrupt("FP-LIVE-FILE-CORRUPT", &mut bytes).unwrap();
            plugness_platform::PrivateDirectory::open(path.parent().unwrap())
                .unwrap()
                .replace_file("default.yaml", &bytes)
                .unwrap();
            let failure = Files::open(&root)
                .unwrap()
                .call(
                    &domain(),
                    "read",
                    &json!({"scope":"domain","id":"default"}),
                    Instant::now() + Duration::from_secs(2),
                )
                .unwrap_err();
            assert_eq!(failure.reason, "integrity_error");
            let denied = live_decision(&root, &mut s);
            assert_eq!(denied.decision.decision, Level::Deny);
            assert_eq!(denied.decision.reason, "live_corrupt");
            assert!(denied.seq.is_some());
        }
        #[cfg(windows)]
        21 => {
            let mut locker = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "fault_worker", "--nocapture"])
                .env("PLUGNESS_FAULT_PHASE", "live_lock")
                .spawn()
                .unwrap();
            let start = Instant::now();
            while !root.join("live-lock-ready").exists() {
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(1));
            }
            let denied = live_decision(&root, &mut s);
            assert_eq!(denied.decision.decision, Level::Deny);
            assert_eq!(denied.decision.reason, "live_read_failed");
            assert!(denied.seq.is_some());
            assert!(locker.wait().unwrap().success());
            let allowed = live_decision(&root, &mut s);
            assert_eq!(
                allowed.decision.decision,
                Level::Allow,
                "{:?}",
                allowed.decision
            );
        }
        24 => {
            assert!(plugness_core::failpoints::hit("FP-COORD-STALE").is_err());
            let before = s
                .query_trail(
                    &domain(),
                    &Query {
                        limit: 1000,
                        ..Default::default()
                    },
                )
                .unwrap()
                .records;
            let result = s.ledger_transition(
                &domain(),
                &TransitionRequest {
                    task_id: "task",
                    clock: 1001,
                    actor: Actor::Coordinator { epoch: 0 },
                    event: Transition::Cancel {
                        reason: "cancel_requested".into(),
                    },
                },
            );
            assert!(matches!(
                result,
                Err(plugness_core::session_store::Error::Rejected(
                    "stale_coordinator"
                ))
            ));
            assert_eq!(s.session_task(&domain(), "task").unwrap().state, "claimed");
            assert_eq!(
                s.query_trail(
                    &domain(),
                    &Query {
                        limit: 1000,
                        ..Default::default()
                    }
                )
                .unwrap()
                .records,
                before
            );
        }
        25 => claim(&mut s, 1000),
        _ => panic!("unsupported scenario"),
    }
}
fn scenario(case: u32, point: &str, action: &str) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let parent = manifest
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).unwrap();
    let unique = canonical::sha256_hex(&nonce);
    let root = parent.join(format!(
        ".fault-{case}-{}-{}",
        std::process::id(),
        &unique[..12]
    ));
    assert!(!root.exists());
    fs::create_dir(&root).unwrap();
    if case == 42 {
        for name in ["a.txt", "b.txt", "c.txt"] {
            fs::write(root.join(name), format!("old-{name}")).unwrap();
        }
    }
    let home = root.join("home");
    plugness_platform::PrivateDirectory::create(&home).unwrap();
    let mut s = store(&root);
    s.create_session_task(&domain(), "task", &"worker".parse().unwrap(), 0)
        .unwrap();
    if case == 48 {
        plugness_core::knowledge_index::build(
            &mut s,
            &domain(),
            "corpus",
            &[plugness_core::knowledge_index::Document {
                source_id: "source".into(),
                file: "source.txt".into(),
                content: "alpha beta".into(),
            }],
            &json!({}),
            0,
            Some(1),
        )
        .unwrap();
    }
    if case == 24 {
        claim(&mut s, 1000);
    }
    drop(s);
    snapshot_publication::publish(&root, &artifacts("old")).unwrap();
    Files::open(&root).unwrap();
    plugness_platform::PrivateDirectory::open(&root.join(".plugness/live"))
        .unwrap()
        .create_file("stale.tmp")
        .unwrap()
        .write_all(b"partial")
        .unwrap();
    fs::write(root.join("effects.json"), "[]").unwrap();
    plugness_platform::PrivateDirectory::open(&home)
        .unwrap()
        .create_file("failpoints.json")
        .unwrap()
        .write_all(
            json!({point:{"action":action,"nth":1}})
                .to_string()
                .as_bytes(),
        )
        .unwrap();
    if matches!(case, 19 | 20 | 21) {
        live_write(&root).unwrap();
    }
    let start = Instant::now();
    let mut pids = Vec::new();
    for phase in ["fault", "recover"] {
        if phase == "recover" {
            fs::remove_file(home.join("failpoints.json")).unwrap();
        }
        let stdout = fs::File::create(root.join(format!("{phase}.stdout"))).unwrap();
        let stderr = fs::File::create(root.join(format!("{phase}.stderr"))).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "fault_worker", "--nocapture"])
            .env("PLUGNESS_FAULT_FIXTURE", &root)
            .env("PLUGNESS_FAULT_PHASE", phase)
            .env("PLUGNESS_FAULT_CASE", case.to_string())
            .env("PLUGNESS_HOME", &home)
            .env("CREDENTIAL", "sentinel-must-not-fallback")
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr))
            .spawn()
            .unwrap();
        pids.push(child.id());
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if start.elapsed() > Duration::from_secs(110) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("fault campaign timeout: {}", root.display());
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        if phase == "fault" {
            let diagnostic = fs::read_to_string(root.join("fault.stderr")).unwrap();
            assert!(
                diagnostic.contains(&format!("PLUGNESS_FAILPOINT_FIRED {point} {action}")),
                "named fault did not fire: {diagnostic}"
            );
            assert!(
                !diagnostic.contains("panicked at"),
                "fault worker panicked: {diagnostic}"
            );
        }
        if phase == "fault" && action == "kill" {
            assert!(!status.success(), "named kill did not terminate process");
        } else {
            assert!(
                status.success(),
                "child failure {}: {}",
                root.display(),
                fs::read_to_string(root.join(format!("{phase}.stderr"))).unwrap()
            );
        }
    }
    assert_ne!(pids[0], pids[1]);
    let proof: Value =
        serde_json::from_slice(&fs::read(root.join("observations.json")).unwrap()).unwrap();
    let output = json!({"case":format!("VT-FLT-{case:02}"),"fault":point,"action":action,"process_before":pids[0],"process_after":pids[1],"elapsed_ms":start.elapsed().as_millis(),"observations":proof,"scope":"native production-boundary injection and fresh-process R0; only the named adapter-specific assertions are certified"});
    if let Some(dir) = std::env::var_os("PLUGNESS_FAULT_REPORT_DIR") {
        let dir = PathBuf::from(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(format!(
                "VT-FLT-{case:02}-{}.json",
                action
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect::<String>()
            )),
            serde_json::to_vec_pretty(&output).unwrap(),
        )
        .unwrap();
    }
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn flt04_claim_kill_requeues_on_restart() {
    scenario(4, "FP-DSC-CLAIMED", "kill");
}
#[test]
fn flt07_commit_survives_kill_before_reply() {
    scenario(7, "FP-DEC-RECORDED", "kill");
}
#[test]
fn flt10_live_rename_recovers_history_and_audit() {
    scenario(10, "FP-LIV-RENAME", "kill");
}
#[test]
fn flt14_trail_transaction_kill_rolls_back() {
    scenario(14, "FP-TRL-APPEND", "kill");
}
#[test]
fn flt15_ledger_transaction_kill_replays_once() {
    scenario(15, "FP-LDG-TXN", "kill");
}
#[test]
fn flt27_active_snapshot_swap_is_complete() {
    scenario(27, "FP-IR-SWAP", "kill");
}
#[test]
fn flt28_snapshot_diskfull_preserves_active() {
    scenario(28, "FP-IR-WRITE", "diskfull");
}

#[test]
fn flt42_apply_kill_preserves_backups_and_retry() {
    scenario(42, "FP-APPLY-WRITE", "kill");
}
#[test]
fn flt43_golden_kill_leaves_complete_image() {
    scenario(43, "FP-GOLDEN-WRITE", "kill");
}

#[test]
fn flt18_external_writer_busy_denies_then_recovers() {
    scenario(18, "FP-STORE-WRITER-LOCK", "delay(10000)");
}

#[test]
fn flt46_secret_failure_has_no_environment_fallback() {
    scenario(46, "FP-SECRET-GET", "error(backend_down)");
}

#[test]
fn flt47_observation_transport_failure_preserves_decisions() {
    scenario(47, "FP-NOTIFIER-DOWN", "dropconn");
}

#[test]
fn flt45_clock_rollback_does_not_expire_lease_early() {
    scenario(45, "FP-CLOCK-ROLLBACK", "error(rollback)");
}

#[test]
fn flt22_trail_diskfull_denies_one_hundred_decisions() {
    scenario(22, "FP-TRL-DISK", "diskfull");
}

#[test]
fn flt48_index_failure_is_error_and_trail_remains_available() {
    scenario(48, "FP-IDX-SEARCH", "error(backend_down)");
}

#[test]
fn flt19_truncated_live_is_rebuilt_from_history() {
    scenario(19, "FP-LIVE-FILE-CORRUPT", "corrupt(truncate)");
}
#[test]
fn flt20_live_hash_revision_and_schema_corruption_recover() {
    for mode in ["hash", "old-revision", "schema"] {
        scenario(20, "FP-LIVE-FILE-CORRUPT", &format!("corrupt({mode})"));
    }
}

#[cfg(windows)]
#[test]
fn flt21_live_read_lock_never_becomes_empty_view() {
    for millis in [50, 500] {
        scenario(21, "FP-LIVE-READ-LOCK", &format!("delay({millis})"));
    }
}

#[test]
fn flt24_stale_coordinator_cannot_mutate_ledger() {
    scenario(24, "FP-COORD-STALE", "error(stale_epoch)");
}
#[test]
fn flt25_restart_claim_fences_old_main_epoch() {
    scenario(25, "FP-DSC-CLAIMED", "kill");
}

#[test]
fn flt31_frontend_crash_and_invalid_json_are_reaped() {
    for mode in ["crash", "invalid_json"] {
        scenario(31, "FP-FEP-DEPENDENCY", &format!("error({mode})"));
    }
}
#[test]
fn flt32_frontend_timeout_and_oversize_are_reaped() {
    for mode in ["delay", "oversize"] {
        scenario(32, "FP-FEP-DEPENDENCY", &format!("error({mode})"));
    }
}

#[test]
fn flt36_extension_failures_cannot_relax_policy() {
    for mode in ["delay", "crash", "invalid_json"] {
        scenario(36, "FP-EXT-DEPENDENCY", &format!("error({mode})"));
    }
}

#[test]
fn flt37_classifier_error_and_timeout_block_with_audit() {
    for action in ["error(backend_down)", "delay(50)"] {
        scenario(37, "FP-CLASSIFIER-CALL", action);
    }
}

#[test]
fn flt44_hub_ack_kill_redelivers_and_deduplicates() {
    scenario(44, "FP-HUB-ACK", "kill");
}

#[test]
fn flt13_daemon_kill_recovers_leases_before_first_claim() {
    scenario(13, "FP-DAEMON-EXIT", "kill");
}
