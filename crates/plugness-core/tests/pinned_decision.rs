use plugness_core::{
    decision_entry::{Evaluation, Recorded},
    decision_record,
    decision_runtime::{Call, RecordedOutcome},
    fence_host_inputs::Runtime,
    manifest_document::Manifest,
    pinned_decision::{AdmissionError, HostEnvironment, Identity, LoadError, Pinned, Workspace},
    snapshot_publication::{self, Artifacts},
    sqlite_store::{Options, Store},
    trail_store::{PayloadStorage, Query},
};
use plugness_ir::{
    decision::{ExtensionRound, Level, Outcome},
    document, snapshot,
    tool_exposure::{Role, Session as RoleSession},
    tool_fence::Network,
    tool_port::Port,
};
use plugness_types::Sha256;
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

#[cfg(feature = "test-fixtures")]
#[test]
fn m4_pinned_extension_process_final_decision_and_busy_timeout_restoration() {
    use std::time::Duration;
    for (mode, base, tamper, expected) in [
        ("normal", "allow", false, Level::Allow),
        ("normal", "deny", false, Level::Deny),
        ("malformed", "allow", false, Level::Deny),
        ("exit", "allow", false, Level::Deny),
        ("normal", "allow", true, Level::Deny),
        ("callback", "allow", false, Level::Allow),
        ("callback", "deny", false, Level::Deny),
        ("callback-malformed", "allow", false, Level::Deny),
    ] {
        let f = Fixture::new();
        fs::create_dir_all(f.root.join("plugness_ext/fixture")).unwrap();
        fs::write(
            f.root.join("plugness_ext/fixture/extension.yaml"),
            b"fixture\n",
        )
        .unwrap();
        let extension = json!({"kind":"Extension","name":"fixture","spec":{"type":"rule","protocol":1,"run":[env!("CARGO_BIN_EXE_plugness-test-extension"),mode],"timeout":"250ms","mode":"command"}});
        let hash = plugness_core::extension_runtime::Declaration::load(&f.root, &extension)
            .unwrap()
            .hash;
        let raw = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"policy":["base"],"shield":[],"web":"on"}},{"kind":"Policy","name":"base","spec":{"rules":[{"id":"read","tool":"Read","decide":base}],"extensions":["fixture"]}},extension]});
        let ir = document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
        let artifacts =
            Artifacts::from_candidate(snapshot::candidate(&ir.value).unwrap(), &BTreeMap::new())
                .unwrap();
        snapshot_publication::publish(&f.root, &artifacts).unwrap();
        let digest = artifacts.digest().clone();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(
            &f.root,
            &domain,
            Options {
                busy_timeout: Duration::from_millis(137),
            },
        )
        .unwrap();
        let projection = json!({"snapshot_id":format!("sha256:{}",digest.as_str()),"live_revision_at_start":0,"host":{"name":"claude"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"},"extension_code_hashes":{"fixture":hash}});
        let record = json!({"session_id":"session","domain":"default","blueprint":"main","snapshot_id":digest.as_str(),"task_id":"task","attempt_id":"attempt","host":"claude","workcell":{"mode":"copy","path":f.root,"base_commit":"none"},"fingerprint":projection,"fingerprint_sha256":plugness_ir::canonical::hash(&projection).unwrap(),"brief_sha256":"b".repeat(64),"launched_by":"plugness","live_revision_at_start":0,"copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
        plugness_core::session_record::create(
            &f.root,
            &domain,
            &"session".parse().unwrap(),
            &record,
        )
        .unwrap();
        let admitted = Pinned::load(&f.root, &digest, "main", identity("default"))
            .unwrap()
            .admit(&mut store, f.manifest(), &f.loaded(), 40, 0, f.workspace())
            .unwrap();
        if tamper {
            fs::write(
                f.root.join("plugness_ext/fixture/extension.yaml"),
                b"changed\n",
            )
            .unwrap();
        }
        let counter = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let called = counter.clone();
        let malformed = mode == "callback-malformed";
        let _registration = if mode.starts_with("callback") {
            Some(
                plugness_core::callback_registry::register_in_process(
                    &f.root,
                    "fixture",
                    "rule",
                    std::sync::Arc::new(move |_| {
                        called.fetch_add(1, Ordering::SeqCst);
                        if malformed {
                            json!({"decision":"allow","reason":"callback","extra":true})
                        } else {
                            json!({"decision":"allow","reason":"callback"})
                        }
                    }),
                )
                .unwrap(),
            )
        } else {
            None
        };
        let context = request(&digest);
        let result = admitted
            .record_with_timeout(
                &mut store,
                &f.environment(),
                &call(&context),
                &[],
                PayloadStorage::Full,
                Duration::from_millis(1500),
            )
            .unwrap();
        let Recorded::Decision(RecordedOutcome::Final(decision)) = result else {
            panic!("extension did not reach committed final decision")
        };
        assert_eq!(
            decision.decision.decision, expected,
            "{mode}/{base}/{tamper}"
        );
        assert!(decision.seq.is_some());
        if mode.starts_with("callback") && base == "allow" {
            assert_eq!(counter.load(Ordering::SeqCst), 1);
        }
        assert_eq!(store.configuration(&domain).unwrap().busy_timeout_ms, 137);
        let rows = store
            .query_trail(
                &domain,
                &Query {
                    kind: Some("decision".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(rows.records.len(), 1);
        assert_eq!(
            rows.records[0]["payload"]["decision"],
            match expected {
                Level::Allow => "allow",
                Level::Deny => "deny",
                Level::Ask => "ask",
            }
        );
        if base == "allow" && mode == "normal" && !tamper {
            assert!(rows.records[0]["payload"].to_string().contains("fixture"));
        }
        let callback_count = counter.load(Ordering::SeqCst);
        let replay =
            plugness_core::trail_replay::run(&f.root, &mut store, &domain, "session").unwrap();
        assert_eq!(replay["replayed"], 1, "{replay}");
        assert_eq!(replay["completeness"], "full", "{replay}");
        assert_eq!(replay["mismatches"], json!([]), "{replay}");
        assert_eq!(
            counter.load(Ordering::SeqCst),
            callback_count,
            "replay must not invoke extensions"
        );
        if mode == "normal" && base == "allow" && !tamper {
            let mut live = plugness_core::backend_live::Files::open(&f.root).unwrap();
            let values = json!({"control.stop":true});
            let params = json!({"domain":"default","scope":"domain","id":"default","expected_revision":0,"values":values,"history_entry":{"rev":1,"time":43,"scope":{"domain":"default","session":null},"actor":"operator","op":"set","keys":{"control.stop":{"before":null,"after":true}},"approval_id":null,"file_sha256":plugness_ir::canonical::hash(&values).unwrap()}});
            plugness_core::backend::dispatch(&mut live, "LiveStore.write", &params).unwrap();
            drop(live);
            let mut next = call(&context);
            next.clock = 44;
            let Recorded::Decision(RecordedOutcome::Final(stopped)) = admitted
                .record_with_timeout(
                    &mut store,
                    &f.environment(),
                    &next,
                    &[],
                    PayloadStorage::Full,
                    Duration::from_millis(1500),
                )
                .unwrap()
            else {
                panic!("final stop");
            };
            assert_eq!(stopped.decision.reason, "stopped");
            let replay =
                plugness_core::trail_replay::run(&f.root, &mut store, &domain, "session").unwrap();
            assert_eq!(replay["replayed"], 2, "{replay}");
            assert_eq!(
                replay["mismatches"],
                json!([]),
                "historical revision zero must not read today's stop: {replay}"
            );
            let corrupt =
                rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
            assert!(
                corrupt
                    .execute("UPDATE trail SET hash=?1 WHERE seq=1", ["0".repeat(64)])
                    .is_err()
            );
            corrupt
                .execute_batch("DROP TRIGGER trail_no_update")
                .unwrap();
            corrupt
                .execute("UPDATE trail SET hash=?1 WHERE seq=1", ["0".repeat(64)])
                .unwrap();
            assert!(
                plugness_core::trail_replay::run(&f.root, &mut store, &domain, "session").is_err()
            );
        }
    }
}
#[test]
fn claude_hook_maps_payload_and_commits_before_allow_or_ask() {
    for policy in ["allow", "ask", "deny"] {
        let fixture = Fixture::new();
        let digest = fixture.publish(policy);
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&fixture.root, &domain, Options::default()).unwrap();
        let admitted = Pinned::load(&fixture.root, &digest, "main", identity("default"))
            .unwrap()
            .admit(
                &mut store,
                fixture.manifest(),
                &fixture.loaded(),
                40,
                0,
                fixture.workspace(),
            )
            .unwrap_or_else(|_| panic!("admit"));
        let mut manifest = fixture.manifest();
        manifest.payload_fields.insert(
            "PreToolUse".into(),
            BTreeMap::from([
                ("session_id".into(), "/sid".into()),
                ("tool_name".into(), "/name".into()),
                ("tool_input".into(), "/input".into()),
            ]),
        );
        let payload =
            serde_json::to_vec(&json!({"sid":"session","name":"Read","input":{}})).unwrap();
        let runtime = || Runtime {
            network: Network::None,
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        };
        let reply = plugness_core::claude_hook_runtime::pre_tool(
            &admitted,
            &manifest,
            &mut store,
            &fixture.environment(),
            request(&digest),
            &payload,
            runtime(),
            42,
            &[],
        );
        assert_eq!(
            reply.value["hookSpecificOutput"]["permissionDecision"],
            policy
        );
        assert_eq!(reply.exit_code, if policy == "deny" { 2 } else { 0 });
        let db = rusqlite::Connection::open(fixture.root.join(plugness_core::sqlite_store::PATH))
            .unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM trail WHERE type='decision'",
                [],
                |r| r.get::<_, u64>(0)
            )
            .unwrap(),
            1
        );
        let malformed = plugness_core::claude_hook_runtime::pre_tool(
            &admitted,
            &manifest,
            &mut store,
            &fixture.environment(),
            request(&digest),
            b"{",
            runtime(),
            43,
            &[],
        );
        assert_eq!(malformed.exit_code, 2);
        let mut readonly =
            Store::open_readonly(&fixture.root, &domain, Options::default()).unwrap();
        assert_eq!(
            plugness_core::claude_hook_runtime::pre_tool(
                &admitted,
                &manifest,
                &mut readonly,
                &fixture.environment(),
                request(&digest),
                &payload,
                runtime(),
                44,
                &[]
            )
            .exit_code,
            2
        );
    }
}
// verifies: RT-DEC-17
#[test]
fn execution_callback_observes_committed_trail_and_never_runs_after_write_failure() {
    use plugness_core::decision_execute::{Execution, execute};
    for level in ["allow", "ask", "deny"] {
        let fixture = Fixture::new();
        let digest = fixture.publish(level);
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&fixture.root, &domain, Options::default()).unwrap();
        let admitted = Pinned::load(&fixture.root, &digest, "main", identity("default"))
            .unwrap()
            .admit(
                &mut store,
                fixture.manifest(),
                &fixture.loaded(),
                40,
                0,
                fixture.workspace(),
            )
            .unwrap_or_else(|_| panic!("admit"));
        let context = request(&digest);
        let mut called = 0;
        let result = execute(
            &admitted,
            &mut store,
            &fixture.environment(),
            &call(&context),
            &[],
            PayloadStorage::Full,
            |actual| {
                called += 1;
                assert_eq!(actual.tool, context.tool);
                let db = rusqlite::Connection::open_with_flags(
                    fixture.root.join(plugness_core::sqlite_store::PATH),
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )
                .unwrap();
                let rows: i64 = db
                    .query_row(
                        "SELECT count(*) FROM trail WHERE type='decision'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert_eq!(rows, 1);
            },
        )
        .unwrap();
        assert_eq!(called, usize::from(level == "allow"));
        assert_eq!(
            matches!(result, Execution::Executed { .. }),
            level == "allow"
        );
        let mut readonly =
            Store::open_readonly(&fixture.root, &domain, Options::default()).unwrap();
        let result = execute(
            &admitted,
            &mut readonly,
            &fixture.environment(),
            &call(&context),
            &[],
            PayloadStorage::Full,
            |_| panic!("must not execute without Trail commit"),
        )
        .unwrap();
        assert!(
            matches!(result,Execution::RecordedOnly(Recorded::Decision(RecordedOutcome::Final(ref r))) if r.seq.is_none() && r.decision.reason=="trail_write_failed")
        );
    }
}

#[test]
fn committed_input_binds_admission_database_and_exact_audit_even_hash_only() {
    use plugness_core::pinned_decision::BudgetGateOwner;
    for payload_mode in ["redacted", "hash_only"] {
        let fixture = Fixture::new();
        let blueprint =
            json!({"instructions":"Work","tools":["Read"],"domains":["default"],"shield":[]});
        let raw = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":10}},"retention":{"payload":payload_mode}}},
            {"kind":"Blueprint","name":"main","spec":blueprint}
        ]});
        let normalized =
            document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
        let artifacts = Artifacts::from_candidate(
            snapshot::candidate(&normalized.value).unwrap(),
            &BTreeMap::new(),
        )
        .unwrap();
        snapshot_publication::publish(&fixture.root, &artifacts).unwrap();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&fixture.root, &domain, Options::default()).unwrap();
        let loaded = Port::compile(
            &json!({}),
            &blueprint,
            RoleSession {
                role: Role::Main,
                task_bound: true,
            },
        )
        .unwrap()
        .tools()
        .iter()
        .cloned()
        .collect::<Vec<_>>();
        let admit = |store: &mut Store| {
            let mut who = identity("default");
            who.task = Some("task".into());
            Pinned::load(&fixture.root, artifacts.digest(), "main", who)
                .unwrap()
                .admit(
                    store,
                    fixture.manifest(),
                    &loaded,
                    1,
                    0,
                    fixture.workspace(),
                )
                .unwrap_or_else(|_| panic!("admit"))
        };
        let admitted = admit(&mut store);
        let db = rusqlite::Connection::open(fixture.root.join(plugness_core::sqlite_store::PATH))
            .unwrap();
        db.execute_batch("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin,epoch,lease_owner,lease_expires) VALUES('default','task','main','running',0,0,'plugness',1,'worker',1000);
            INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'session','claude','fixture',0);
            INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES('default','lease','task','worker',0,1000,1000);").unwrap();
        let owner = BudgetGateOwner {
            attempt_id: "attempt",
            lease_owner: "worker",
            expected_epoch: 1,
            clock: 10,
        };
        let receipt = admitted
            .prepare_turn_input(&mut store, &owner, "safe input", &BTreeMap::new(), &[])
            .unwrap();
        admitted.validate_committed_input(&receipt, &store).unwrap();
        let other_admission = admit(&mut store);
        assert!(
            other_admission
                .validate_committed_input(&receipt, &store)
                .is_err()
        );
        let other_fixture = Fixture::new();
        let mut other_store =
            Store::open(&other_fixture.root, &domain, Options::default()).unwrap();
        assert!(
            admitted
                .validate_committed_input(&receipt, &other_store)
                .is_err()
        );
        assert!(
            admitted
                .prepare_turn_input(
                    &mut other_store,
                    &owner,
                    "safe input",
                    &BTreeMap::new(),
                    &[]
                )
                .is_err()
        );
        if payload_mode == "hash_only" {
            assert!(
                db.query_row(
                    "SELECT payload IS NULL FROM trail WHERE type='shield'",
                    [],
                    |r| r.get::<_, bool>(0)
                )
                .unwrap()
            );
        }
        // Simulate privileged corruption beyond the ordinary append-only API.
        db.execute_batch("DROP TRIGGER trail_no_delete").unwrap();
        db.execute("DELETE FROM trail WHERE type='shield'", [])
            .unwrap();
        assert!(admitted.validate_committed_input(&receipt, &store).is_err());
    }
}

#[cfg(feature = "test-fixtures")]
#[test]
fn approval_owner_commits_before_single_response_and_preserves_ask() {
    use plugness_core::{
        codex_approval_decision::Scope,
        codex_approval_transport::{Owner, Status},
        codex_process::{Limits, Process},
    };
    use plugness_ir::{
        codex_approval::Parsed,
        codex_wire::{Id, Message},
    };
    use std::{process::Command, time::Duration};
    for scenario in [
        "allow",
        "ask",
        "ask_timeout",
        "ask_external_timeout",
        "ask_cancel",
        "ask_store_failure",
        "readonly",
        "file",
        "duplicate",
        "cancel",
    ] {
        let fixture = Fixture::new();
        let digest = fixture.publish_with_timeout(
            if scenario.starts_with("ask") {
                "ask"
            } else {
                "allow"
            },
            true,
            if matches!(scenario, "ask_timeout" | "ask_external_timeout") {
                "1s"
            } else {
                "15m"
            },
        );
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&fixture.root, &domain, Options::default()).unwrap();
        let manifest = Manifest::from_value(&json!({
            "formatVersion":1,"profile":{"host":"codex","manifest_version":"test","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":100},
            "input_extractors":[{"tool":"Read","matcher":"argv","pointer":"/params/command","format":"posix_command"}],"tool_metadata":{"Read":{"kind":"shell","effect":"exec"}},"payload_fields":{},"controlled_options":[]
        })).unwrap();
        let admitted = Pinned::load(&fixture.root, &digest, "main", identity("default"))
            .unwrap()
            .admit(
                &mut store,
                manifest,
                &fixture.loaded(),
                40,
                0,
                fixture.workspace(),
            )
            .unwrap();
        let scope = Scope {
            admitted: &admitted,
            thread: "thread",
            turn: "turn",
            tool: "Read",
        };
        let params = json!({"threadId":"thread","turnId":"turn","itemId":"item","command":"pwd","cwd":fixture.root});
        let mut command = Command::new(env!("CARGO_BIN_EXE_plugness-test-codex"));
        command
            .arg("approval-bridge")
            .env("PLUGNESS_FIXTURE_APPROVAL_PARAMS", params.to_string())
            .env(
                "PLUGNESS_FIXTURE_EXPECT_DECISION",
                if matches!(
                    scenario,
                    "readonly" | "file" | "ask_timeout" | "ask_external_timeout"
                ) {
                    "decline"
                } else {
                    "accept"
                },
            );
        if scenario == "file" {
            command.env(
                "PLUGNESS_FIXTURE_APPROVAL_METHOD",
                plugness_ir::codex_approval::FILE_METHOD,
            );
        }
        if matches!(scenario, "cancel" | "ask_cancel") {
            command.env("PLUGNESS_FIXTURE_CANCEL_BEFORE_RESPONSE", "1");
        }
        let process = Process::spawn(&mut command, Limits::default()).unwrap();
        let original_connection = process.connection_id();
        let (mut owner, _) = Owner::start(
            process,
            scope,
            "fixture-client",
            "1",
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(owner.connection_id(), original_connection);
        let message = owner.receive(Duration::from_secs(5)).unwrap().unwrap();
        let parsed = Parsed::parse(&message).unwrap();
        assert_eq!(parsed.id(), &Id::String("fixture-approval".into()));
        assert_eq!(owner.pending_count(), 1);
        let mut context = request(&digest);
        context.host = "codex".into();
        context.phase = "approval_request".into();
        context.tool_input = parsed.decision_input();
        let mut call = call(&context);
        call.runtime.exec_filesystem_enforced = true;
        call.runtime.exec_network_enforced = true;
        let environment = fixture.environment();
        if scenario == "cancel" {
            assert!(
                matches!(owner.receive(Duration::from_secs(5)).unwrap(), Some(Message::Notification { method, .. }) if method == "serverRequest/resolved")
            );
            assert_eq!(owner.pending_count(), 0);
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
            assert!(
                store
                    .query_trail(&domain, &Query::default())
                    .unwrap()
                    .records
                    .is_empty()
            );
            continue;
        }
        let mut readonly =
            Store::open_readonly(&fixture.root, &domain, Options::default()).unwrap();
        let selected_store = if scenario == "readonly" {
            &mut readonly
        } else {
            &mut store
        };
        if scenario == "ask_store_failure" {
            let db =
                rusqlite::Connection::open(fixture.root.join(plugness_core::sqlite_store::PATH))
                    .unwrap();
            db.execute_batch("CREATE TRIGGER reject_approval BEFORE INSERT ON approvals BEGIN SELECT RAISE(ABORT,'fixture refusal'); END;").unwrap();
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
            assert_eq!(
                store
                    .query_trail(&domain, &Query::default())
                    .unwrap()
                    .records
                    .len(),
                1
            );
            continue;
        }
        let status = owner
            .decide(
                parsed.id(),
                selected_store,
                &environment,
                &call,
                &[],
                PayloadStorage::Full,
            )
            .unwrap();
        if scenario.starts_with("ask") {
            assert_eq!(status, Status::AwaitApproval, "scenario {scenario}");
            assert_eq!(owner.pending_count(), 1);
            assert_eq!(
                owner
                    .decide(
                        parsed.id(),
                        &mut store,
                        &environment,
                        &call,
                        &[],
                        PayloadStorage::Full
                    )
                    .unwrap(),
                Status::AwaitApproval
            );
            assert_eq!(
                store
                    .query_trail(&domain, &Query::default())
                    .unwrap()
                    .records
                    .len(),
                2
            );
            assert_eq!(owner.approval_id(parsed.id()), Some("apr-2"));
            if scenario == "ask" {
                // Idle is expected while a human is deciding, not fatal I/O.
                assert!(matches!(
                    owner.poll(&mut store, Duration::from_millis(50)).unwrap(),
                    plugness_core::codex_process::Poll::Idle
                ));
                assert!(!owner.is_closed());
                owner.close_with_store(&mut store).unwrap();
                assert!(owner.is_closed());
            } else if scenario == "ask_cancel" {
                assert!(
                    matches!(owner.poll(&mut store, Duration::from_secs(1)).unwrap(), plugness_core::codex_process::Poll::Message(message) if matches!(*message, Message::Notification { ref method, .. } if method == "serverRequest/resolved"))
                );
                assert_eq!(owner.pending_count(), 0);
                owner.close_with_store(&mut store).unwrap();
            } else {
                if scenario == "ask_external_timeout" {
                    let mut external =
                        Store::open(&fixture.root, &domain, Options::default()).unwrap();
                    assert_eq!(
                        external
                            .expire_approvals(&domain, call.clock + 1000, 10)
                            .unwrap()
                            .changed
                            .len(),
                        1
                    );
                }
                let deadline = std::time::Instant::now() + Duration::from_secs(5);
                let mut complete = false;
                while std::time::Instant::now() < deadline {
                    match owner.poll(&mut store, Duration::from_millis(100)).unwrap() {
                        plugness_core::codex_process::Poll::Message(message) => {
                            if matches!(*message, Message::Notification { ref method, .. } if method == "fixture/complete")
                            {
                                complete = true;
                            }
                        }
                        plugness_core::codex_process::Poll::Closed => break,
                        plugness_core::codex_process::Poll::Idle => (),
                    }
                }
                assert!(complete && owner.is_closed());
            }
            let rows = store.query_trail(&domain, &Query::default()).unwrap();
            assert_eq!(rows.records.len(), 3);
            assert_eq!(rows.records[2]["type"], "approval_decision");
            assert_eq!(
                rows.records[2]["payload"]["outcome"],
                if matches!(scenario, "ask_timeout" | "ask_external_timeout") {
                    "timeout"
                } else {
                    "cancelled"
                }
            );
            continue;
        }
        let expected = if matches!(scenario, "readonly" | "file") {
            Level::Deny
        } else {
            Level::Allow
        };
        assert_eq!(
            status,
            Status::Sent {
                decision: expected,
                seq: if scenario == "readonly" {
                    None
                } else {
                    Some(1)
                }
            }
        );
        assert_eq!(owner.pending_count(), 0);
        assert_eq!(
            store
                .query_trail(&domain, &Query::default())
                .unwrap()
                .records
                .len(),
            usize::from(scenario != "readonly")
        );
        if scenario == "duplicate" {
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
            assert_eq!(
                store
                    .query_trail(&domain, &Query::default())
                    .unwrap()
                    .records
                    .len(),
                1
            );
            continue;
        }
        assert!(
            matches!(owner.receive(Duration::from_secs(5)).unwrap(), Some(Message::Notification { method, .. }) if method == "serverRequest/resolved")
        );
        assert!(
            matches!(owner.receive(Duration::from_secs(5)).unwrap(), Some(Message::Notification { method, .. }) if method == "fixture/complete")
        );
        assert!(owner.receive(Duration::from_secs(5)).unwrap().is_none());
        assert_eq!(owner.connection_id(), original_connection);
        assert!(owner.is_closed());
    }
}

#[test]
fn codex_approval_binding_records_exact_input_and_fails_closed() {
    use plugness_core::codex_approval_decision::Scope;
    use plugness_ir::{
        codex_approval::{COMMAND_METHOD, FILE_METHOD, Parsed},
        codex_wire::{Id, Message},
    };
    for (policy, expected) in [("allow", Level::Allow), ("ask", Level::Ask)] {
        let fixture = Fixture::new();
        let digest = fixture.publish_with_shell(policy, true);
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&fixture.root, &domain, Options::default()).unwrap();
        // Synthetic tool mapping and observed inventory, not a real Codex claim.
        let manifest = Manifest::from_value(&json!({
            "formatVersion":1,"profile":{"host":"codex","manifest_version":"test","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":100},
            "input_extractors":[{"tool":"Read","matcher":"argv","pointer":"/params/command","format":"posix_command"}],"tool_metadata":{"Read":{"kind":"shell","effect":"exec"}},"payload_fields":{},"controlled_options":[]
        })).unwrap();
        let admitted = Pinned::load(&fixture.root, &digest, "main", identity("default"))
            .unwrap()
            .admit(
                &mut store,
                manifest,
                &fixture.loaded(),
                40,
                0,
                fixture.workspace(),
            )
            .unwrap();
        let scope = Scope {
            admitted: &admitted,
            thread: "thread",
            turn: "turn",
            tool: "Read",
        };
        let parsed = |method: &str| {
            Parsed::parse(&Message::Request {
            id: Id::Integer(i64::MIN), method: method.into(),
            params: Some(json!({"threadId":"thread","turnId":"turn","itemId":"item","command":"pwd","cwd":fixture.root})), extra: Default::default(),
        }).unwrap()
        };
        let approval = parsed(COMMAND_METHOD);
        let mut context = request(&digest);
        context.host = "codex".into();
        context.phase = "approval_request".into();
        context.tool_input = approval.decision_input();
        let environment = fixture.environment();
        fn bound_call(context: &decision_record::Context) -> Call<'_> {
            let mut result = call(context);
            result.runtime.exec_filesystem_enforced = true;
            result.runtime.exec_network_enforced = true;
            result
        }
        let Recorded::Decision(RecordedOutcome::Final(record)) = scope
            .record(
                &approval,
                &mut store,
                &environment,
                &bound_call(&context),
                &[],
                PayloadStorage::Full,
            )
            .unwrap()
        else {
            panic!("final")
        };
        assert_eq!(record.decision.decision, expected, "{:?}", record.decision);
        assert_eq!(record.seq, Some(1));
        let rows = store.query_trail(&domain, &Query::default()).unwrap();
        assert_eq!(
            rows.records[0]["payload"]["tool_input"],
            approval.decision_input()
        );

        context.tool_input["params"]["command"] = json!("other");
        assert!(
            scope
                .record(
                    &approval,
                    &mut store,
                    &environment,
                    &bound_call(&context),
                    &[],
                    PayloadStorage::Full
                )
                .is_err()
        );
        context.tool_input = approval.decision_input();
        let wrong_scope = Scope {
            turn: "other",
            ..scope
        };
        assert!(
            wrong_scope
                .record(
                    &approval,
                    &mut store,
                    &environment,
                    &bound_call(&context),
                    &[],
                    PayloadStorage::Full
                )
                .is_err()
        );
        assert_eq!(
            store
                .query_trail(&domain, &Query::default())
                .unwrap()
                .records
                .len(),
            1
        );

        let unsupported = parsed(FILE_METHOD);
        context.tool_input = unsupported.decision_input();
        let Recorded::Decision(RecordedOutcome::Final(record)) = scope
            .record(
                &unsupported,
                &mut store,
                &environment,
                &bound_call(&context),
                &[],
                PayloadStorage::Full,
            )
            .unwrap()
        else {
            panic!("deny")
        };
        assert_eq!(record.decision.decision, Level::Deny);
        assert_eq!(record.decision.reason, "enforcement_below_required");
        assert_eq!(record.seq, Some(2));
        context.tool_input = approval.decision_input();
        let mut readonly =
            Store::open_readonly(&fixture.root, &domain, Options::default()).unwrap();
        let Recorded::Decision(RecordedOutcome::Final(record)) = scope
            .record(
                &approval,
                &mut readonly,
                &environment,
                &bound_call(&context),
                &[],
                PayloadStorage::Full,
            )
            .unwrap()
        else {
            panic!("failed commit")
        };
        assert_eq!(record.decision.decision, Level::Deny);
        assert_eq!(record.decision.reason, "trail_write_failed");
        assert_eq!(record.seq, None);
    }
}
struct Fixture {
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-pinned-decision-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }
    fn manifest(&self) -> Manifest {
        Manifest::from_value(&json!({
            "formatVersion":1,"profile":{"host":"claude","manifest_version":"test","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":100},
            "input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{},"controlled_options":[]
        })).unwrap()
    }
    fn loaded(&self) -> Vec<String> {
        // Synthetic observed inventory exercises admission, not a real host claim.
        Port::compile(
            &json!({}),
            &json!({"instructions":"Work","tools":["Read"],"shield":[],"web":"on"}),
            RoleSession {
                role: Role::Main,
                task_bound: false,
            },
        )
        .unwrap()
        .tools()
        .iter()
        .cloned()
        .collect()
    }
    fn publish(&self, decide: &str) -> Sha256 {
        self.publish_with_shell(decide, false)
    }
    fn publish_with_shell(&self, decide: &str, shell: bool) -> Sha256 {
        self.publish_with_timeout(decide, shell, "15m")
    }
    fn publish_with_timeout(&self, decide: &str, shell: bool, timeout: &str) -> Sha256 {
        let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"},{"id":"other"}],"classes":{"standard":{"model":"m","max_turns":20}},"approvals":{"timeout":timeout}}},
            {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"policy":["base"],"shield":[],"web":"on","fence":{"shell":if shell {"on"} else {"off"}}}},
            {"kind":"Policy","name":"base","spec":{"rules":[{"id":"read","tool":"Read","decide":decide}]}}
        ]});
        let normalized =
            document::normalize_direct_ir(&input, &"config.json".parse().unwrap()).unwrap();
        let artifacts = Artifacts::from_candidate(
            snapshot::candidate(&normalized.value).unwrap(),
            &BTreeMap::new(),
        )
        .unwrap();
        snapshot_publication::publish(&self.root, &artifacts).unwrap();
        artifacts.digest().clone()
    }
    fn environment(&self) -> HostEnvironment<'_> {
        HostEnvironment {
            cwd: &self.root,
            shield_flag: false,
        }
    }
    fn workspace(&self) -> Workspace<'_> {
        Workspace {
            workcell: &self.root,
            shared: None,
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
fn identity(domain: &str) -> Identity {
    Identity {
        session: "session".parse().unwrap(),
        domain: domain.parse().unwrap(),
        role: Role::Main,
        task: None,
    }
}
fn request(digest: &Sha256) -> decision_record::Context {
    decision_record::Context {
        domain: "default".parse().unwrap(),
        session: "session".into(),
        task: None,
        attempt: None,
        role: "main".into(),
        host: "claude".into(),
        phase: "pre_tool".into(),
        tool: "Read".into(),
        tool_input: json!({}),
        snapshot_id: digest.clone(),
        extension_results: json!([]),
    }
}
fn call(context: &decision_record::Context) -> Call<'_> {
    Call {
        context,
        target: None,
        chain: &[],
        runtime: Runtime {
            network: Network::None,
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        },
        extensions: &[],
        round: ExtensionRound::First,
        clock: 42,
    }
}

#[test]
fn explicit_pin_survives_active_change_and_corrupt_pin_never_falls_back() {
    let fixture = Fixture::new();
    let allow = fixture.publish("allow");
    let deny = fixture.publish("deny");
    assert_ne!(allow, deny);
    // active.json now names deny, but loading allow must use its explicit artifacts.
    let pinned = Pinned::load(&fixture.root, &allow, "main", identity("default")).unwrap();
    assert_eq!(pinned.snapshot_id(), &allow);
    let mut store = Store::open(
        &fixture.root,
        &"default".parse().unwrap(),
        Options::default(),
    )
    .unwrap();
    let pinned = pinned
        .admit(
            &mut store,
            fixture.manifest(),
            &fixture.loaded(),
            40,
            0,
            fixture.workspace(),
        )
        .unwrap_or_else(|_| panic!("admission expected"));
    let environment = fixture.environment();
    let request = request(&allow);
    let Evaluation::Decision(Outcome::Final(decision)) =
        pinned.evaluate(&environment, &call(&request)).unwrap()
    else {
        panic!("final decision expected")
    };
    assert_eq!(decision.decision, Level::Allow);
    let Recorded::Decision(RecordedOutcome::Final(recorded)) = pinned
        .record(
            &mut store,
            &environment,
            &call(&request),
            &[],
            PayloadStorage::Full,
        )
        .unwrap()
    else {
        panic!("record expected")
    };
    assert_eq!(recorded.decision.decision, Level::Allow);
    assert_eq!(recorded.seq, Some(1));
    let active = Pinned::load(&fixture.root, &deny, "main", identity("default")).unwrap();
    let active = active
        .admit(
            &mut store,
            fixture.manifest(),
            &fixture.loaded(),
            40,
            0,
            fixture.workspace(),
        )
        .unwrap_or_else(|_| panic!("admission expected"));
    let Evaluation::Decision(Outcome::Final(decision)) = active
        .evaluate(&environment, &call(&self_request(&deny)))
        .unwrap()
    else {
        panic!("final decision expected")
    };
    assert_eq!(decision.decision, Level::Deny);
    fs::write(
        fixture
            .root
            .join(format!(".plugness/state/snapshots/{}.json", allow.as_str())),
        b"{}",
    )
    .unwrap();
    assert!(matches!(
        Pinned::load(&fixture.root, &allow, "main", identity("default")),
        Err(LoadError::Snapshot(_))
    ));
    assert!(Pinned::load(&fixture.root, &deny, "main", identity("default")).is_ok());
}

// Separate name avoids shadowing the request constructor in the first test.
fn self_request(digest: &Sha256) -> decision_record::Context {
    request(digest)
}

#[test]
fn bound_identity_mismatches_return_errors_without_decisions_or_trail_rows() {
    let fixture = Fixture::new();
    let digest = fixture.publish("allow");
    let pinned = Pinned::load(&fixture.root, &digest, "main", identity("default")).unwrap();
    assert!(matches!(
        Pinned::load(&fixture.root, &digest, "main", identity("other")),
        Err(LoadError::Domain)
    ));
    let mut invalid_task = identity("default");
    invalid_task.task = Some("../invalid".into());
    assert!(matches!(
        Pinned::load(&fixture.root, &digest, "main", invalid_task),
        Err(LoadError::Configuration("invalid_task_identity"))
    ));
    let environment = fixture.environment();
    let mut store = Store::open(
        &fixture.root,
        &"default".parse().unwrap(),
        Options::default(),
    )
    .unwrap();
    let pinned = pinned
        .admit(
            &mut store,
            fixture.manifest(),
            &fixture.loaded(),
            40,
            0,
            fixture.workspace(),
        )
        .unwrap_or_else(|_| panic!("admission expected"));
    for (field, expected) in [
        ("snapshot", "snapshot_mismatch"),
        ("session", "session_mismatch"),
        ("domain", "session_mismatch"),
        ("role", "role_task_mismatch"),
        ("task", "role_task_mismatch"),
        ("host", "host_mismatch"),
    ] {
        let mut request = request(&digest);
        match field {
            "snapshot" => request.snapshot_id = "b".repeat(64).parse().unwrap(),
            "session" => request.session = "other".into(),
            "domain" => request.domain = "other".parse().unwrap(),
            "role" => request.role = "sub".into(),
            "task" => request.task = Some("task1".into()),
            "host" => request.host = "codex".into(),
            _ => unreachable!(),
        }
        assert!(
            matches!(pinned.evaluate(&environment,&call(&request)),Err(error) if error == expected),
            "{field}"
        );
        assert!(
            matches!(pinned.record(&mut store,&environment,&call(&request),&[],PayloadStorage::Full),Err(error) if error == expected),
            "{field}"
        );
    }
    assert_eq!(
        store
            .verify_trail(&"default".parse().unwrap(), 10, None)
            .unwrap(),
        0
    );
}

#[test]
fn admission_mismatch_audits_missing_and_extra_tools_even_when_audit_cannot_write() {
    let fixture = Fixture::new();
    let digest = fixture.publish("allow");
    let domain = "default".parse().unwrap();
    let mut store = Store::open(&fixture.root, &domain, Options::default()).unwrap();
    let mut wrong = fixture.loaded();
    wrong.retain(|name| name != "Read");
    wrong.push("Write".into());
    let pinned = Pinned::load(&fixture.root, &digest, "main", identity("default")).unwrap();
    let Err(AdmissionError::Mismatch(check)) = pinned.admit(
        &mut store,
        fixture.manifest(),
        &wrong,
        41,
        7,
        fixture.workspace(),
    ) else {
        panic!("mismatch must block admission")
    };
    assert!(!check.comparison.ok);
    assert_eq!(check.comparison.missing, vec!["Read"]);
    assert_eq!(check.comparison.unexpected, vec!["Write"]);
    assert_eq!(check.audit_seq, Some(1));
    assert!(!check.audit_failed);
    let page = store.query_trail(&domain, &Query::default()).unwrap();
    assert_eq!(page.records.len(), 1);
    let row = &page.records[0];
    assert_eq!(row["type"], "host_event");
    assert_eq!(row["session"], "session");
    assert_eq!(row["live_revision"], 7);
    assert_eq!(row["payload"]["event"], "tool_mismatch");
    assert_eq!(row["payload"]["summary"]["missing"], json!(["Read"]));
    assert_eq!(row["payload"]["summary"]["unexpected"], json!(["Write"]));

    let mut readonly = Store::open_readonly(&fixture.root, &domain, Options::default()).unwrap();
    let pinned = Pinned::load(&fixture.root, &digest, "main", identity("default")).unwrap();
    let Err(AdmissionError::Mismatch(check)) = pinned.admit(
        &mut readonly,
        fixture.manifest(),
        &wrong,
        42,
        7,
        fixture.workspace(),
    ) else {
        panic!("audit failure must not permit admission")
    };
    assert!(!check.comparison.ok);
    assert!(check.audit_failed);
    assert_eq!(check.audit_seq, None);
    assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 1);
    let pinned = Pinned::load(&fixture.root, &digest, "main", identity("default")).unwrap();
    let missing = fixture.root.join("missing-workcell");
    assert!(matches!(
        pinned.admit(
            &mut store,
            fixture.manifest(),
            &fixture.loaded(),
            43,
            7,
            Workspace {
                workcell: &missing,
                shared: None
            }
        ),
        Err(AdmissionError::Invalid(_))
    ));
}

#[test]
fn held_sqlite_writer_bounds_direct_decision_and_restores_connection_timeout() {
    use std::time::{Duration, Instant};
    let fixture = Fixture::new();
    let digest = fixture.publish("allow");
    let domain = "default".parse().unwrap();
    let mut store = Store::open(
        &fixture.root,
        &domain,
        Options {
            busy_timeout: Duration::from_millis(4321),
        },
    )
    .unwrap();
    let admitted = Pinned::load(&fixture.root, &digest, "main", identity("default"))
        .unwrap()
        .admit(
            &mut store,
            fixture.manifest(),
            &fixture.loaded(),
            40,
            0,
            fixture.workspace(),
        )
        .unwrap_or_else(|_| panic!("admit"));
    let mut blocker =
        rusqlite::Connection::open(fixture.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    let transaction = blocker
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .unwrap();
    let context = request(&digest);
    let start = Instant::now();
    let result = admitted.record_with_timeout(
        &mut store,
        &fixture.environment(),
        &call(&context),
        &[],
        PayloadStorage::Full,
        Duration::from_millis(40),
    );
    assert!(matches!(result, Err("decision_timeout")));
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "blocked beyond the decision budget: {:?}",
        start.elapsed()
    );
    assert_eq!(store.configuration(&domain).unwrap().busy_timeout_ms, 4321);
    transaction.rollback().unwrap();
    assert_eq!(
        blocker
            .query_row(
                "SELECT COUNT(*) FROM trail WHERE type='decision'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    for invalid in [Duration::ZERO, Duration::from_secs(2)] {
        assert!(matches!(
            admitted.record_with_timeout(
                &mut store,
                &fixture.environment(),
                &call(&context),
                &[],
                PayloadStorage::Full,
                invalid
            ),
            Err("invalid_decision_timeout")
        ));
        assert_eq!(store.configuration(&domain).unwrap().busy_timeout_ms, 4321);
    }
    let Recorded::Decision(RecordedOutcome::Final(recorded)) = admitted
        .record(
            &mut store,
            &fixture.environment(),
            &call(&context),
            &[],
            PayloadStorage::Full,
        )
        .unwrap()
    else {
        panic!("expected recorded decision")
    };
    assert_eq!(recorded.decision.decision, Level::Allow);
    assert!(recorded.seq.is_some());
    assert_eq!(store.configuration(&domain).unwrap().busy_timeout_ms, 4321);
}
