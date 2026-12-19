use super::*;
use crate::backend::{self, Adapter};
use std::path::PathBuf;
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("plugness-m4-{}", uuid().unwrap()));
        std::fs::create_dir(&p).unwrap();
        Self(p.canonicalize().unwrap())
    }
    fn store(&self) -> Store {
        Store::open(&self.0, &domain(), Default::default()).unwrap()
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn domain() -> DomainId {
    "default".parse().unwrap()
}
fn task(s: &mut Store, id: &str) {
    s.create_session_task(&domain(), id, &"worker".parse().unwrap(), 0)
        .unwrap();
}
fn running(s: &mut Store, id: &str) {
    task(s, id);
    s.claim_session_task(
        &domain(),
        &session_store::Claim {
            task_id: id,
            owner: "worker",
            lease_id: id,
            clock: 1,
            lease_ms: 600000,
            max_concurrent: 20,
            budget_open: true,
        },
    )
    .unwrap();
    let fingerprint = "a".repeat(64).parse().unwrap();
    let r = session_store::StartAttempt {
        task_id: id,
        owner: "worker",
        attempt_id: id,
        session_id: id,
        host: "codex",
        fingerprint: &fingerprint,
        clock: 2,
        host_pid: None,
    };
    s.start_session_attempt(&domain(), &r).unwrap();
    s.session_running(&domain(), &r, true).unwrap();
}
fn message(id: &str) -> Value {
    json!({"message_id":id,"from":"main@default","to":"worker@default","task_id":"t","type":"assign","payload":{"goal":"do"},"chain":[]})
}
#[test]
fn main_start_claim_fences_old_epoch_once_and_sub_claim_preserves_parent_epoch() {
    let root = Root::new();
    let mut store = root.store();
    task(&mut store, "main");
    let claim = session_store::Claim {
        task_id: "main",
        owner: "worker",
        lease_id: "first",
        clock: 1,
        lease_ms: 10,
        max_concurrent: 4,
        budget_open: true,
    };
    assert_eq!(
        store.claim_session_task(&domain(), &claim).unwrap().epoch,
        1
    );
    assert_eq!(
        store.claim_session_task(&domain(), &claim).unwrap().epoch,
        1
    );
    store
        .ledger_transition(
            &domain(),
            &crate::ledger_transition::TransitionRequest {
                task_id: "main",
                clock: 11,
                actor: crate::ledger_transition::Actor::Core,
                event: crate::ledger_transition::Event::LeaseExpired {
                    max_attempts: 3,
                    not_before: 11,
                },
            },
        )
        .unwrap();
    assert_eq!(
        store
            .claim_session_task(
                &domain(),
                &session_store::Claim {
                    lease_id: "second",
                    clock: 12,
                    ..claim
                }
            )
            .unwrap()
            .epoch,
        2
    );
    task(&mut store, "sub");
    store
        .connection
        .execute(
            "UPDATE tasks SET parent_task_id='main',epoch=2 WHERE task_id='sub'",
            [],
        )
        .unwrap();
    assert_eq!(
        store
            .claim_session_task(
                &domain(),
                &session_store::Claim {
                    task_id: "sub",
                    lease_id: "sub-lease",
                    clock: 12,
                    ..claim
                }
            )
            .unwrap()
            .epoch,
        2
    );
    assert_eq!(store.session_task(&domain(), "main").unwrap().epoch, 2);
}
#[test]
fn accepted_cache_verifies_artifacts_and_current_ttl_before_task_creation() {
    use crate::ledger_transition::{Actor, Event as Change, TransitionRequest};
    let root = Root::new();
    let mut store = root.store();
    running(&mut store, "source");
    let bp = json!({"instructions":"Read","tools":["Read"],"shield":[],"fence":{"fs":"read_only"},"cache":"results"});
    let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"worker","spec":bp},{"kind":"Cache","name":"results","spec":{"task_types":["review"],"ttl":"60s"}}]});
    let classes = json!({"Read":"read"});
    let input = json!({"goal":"Read","task_type":"review","done_criteria":["answer"],"base_commit":"none"});
    let context = cache::Context {
        root: &root.0,
        ir: &ir,
        classes: &classes,
        ttl_overrides: None,
    };
    store.connection.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES('default','source',1,?1,'brief',2)",[input.to_string()]).unwrap();
    assert!(
        !context
            .accepted(&mut store, &domain(), "worker", &bp, "source", 3)
            .unwrap()
    );
    store
        .ledger_transition(
            &domain(),
            &TransitionRequest {
                task_id: "source",
                clock: 3,
                actor: Actor::Core,
                event: Change::ReportDone {
                    attempt: "source".into(),
                    contract_version: 1,
                    summary: "answer".into(),
                    artifacts: vec!["default/source/answer.txt".into()],
                    evidence: json!([]),
                },
            },
        )
        .unwrap();
    let local = crate::artifact_store::Local::open(&root.0).unwrap();
    let artifact = local
        .put(
            &mut store,
            &domain(),
            crate::artifact_store::Put {
                task_id: "source",
                attempt_id: "source",
                name: "answer.txt",
                bytes: b"answer",
                new_version: false,
                clock: 4,
                live_revision: 0,
            },
            &crate::artifact_store::DeliveryPermit::after_checks(true, true).unwrap(),
        )
        .unwrap();
    let seq = store
        .record_ledger_check(&domain(), "source", "source", &artifact.checksum, "pass", 5)
        .unwrap();
    store
        .ledger_transition(
            &domain(),
            &TransitionRequest {
                task_id: "source",
                clock: 6,
                actor: Actor::Operator,
                event: Change::Accept {
                    attempt: "source".into(),
                    artifact_version: artifact.checksum.clone(),
                    check_result_ref: seq,
                    rationale: "verified".into(),
                    auto_accept: false,
                },
            },
        )
        .unwrap();
    let candidate = plugness_ir::snapshot::candidate(&ir).unwrap();
    assert!(candidate.indexed().unwrap().1.contains_key("worker"));
    assert_eq!(
        store.multiagent_collect(&domain(), "source").unwrap()["check"]["result"],
        "pass"
    );
    assert!(
        context
            .accepted(&mut store, &domain(), "worker", &bp, "source", 7)
            .unwrap()
    );
    let hit = context
        .lookup(&mut store, &domain(), "worker", &bp, &input, 8)
        .unwrap()
        .unwrap();
    assert_eq!(hit["cached"], true);
    assert_eq!(hit["source_task_id"], "source");
    assert_eq!(
        store
            .connection
            .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get::<_, u64>(0))
            .unwrap(),
        1
    );
    for other in [json!("summary"), Value::Null] {
        let mut unlisted = input.clone();
        unlisted["task_type"] = other;
        assert!(
            context
                .lookup(&mut store, &domain(), "worker", &bp, &unlisted, 8)
                .unwrap()
                .is_none()
        );
    }
    let ttl = json!({"results":"1s"});
    let shortened = cache::Context {
        ttl_overrides: Some(&ttl),
        ..context
    };
    assert!(
        shortened
            .lookup(&mut store, &domain(), "worker", &bp, &input, 1007)
            .unwrap()
            .is_none()
    );
    let path = root.0.join(&artifact.location);
    let mut permission = std::fs::metadata(&path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permission.set_readonly(false);
    std::fs::set_permissions(&path, permission).unwrap();
    std::fs::write(path, b"corrupt").unwrap();
    assert!(
        shortened
            .lookup(&mut store, &domain(), "worker", &bp, &input, 9)
            .unwrap()
            .is_none()
    );
}
#[test]
fn hub_receiver_amends_once_after_redelivery_and_dead_letters_invalid_transition() {
    let root = Root::new();
    let mut store = root.store();
    running(&mut store, "worker-task");
    store
        .handle_attach(&domain(), "worker@default", "worker-task", "worker-task", 3)
        .unwrap();
    store.connection.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES('default','worker-task',1,?1,'brief',3)",[json!({"goal":"g","done_criteria":["first"],"base_commit":"none"}).to_string()]).unwrap();
    let mut queue = queue::Queue { store };
    let m = json!({"message_id":"amend","from":"main@default","to":"worker@default","task_id":"worker-task","type":"amend","payload":{"mode":"add","changes":{"done_criteria":["second"]}},"chain":[]});
    qcall(&mut queue, "enqueue", json!({"message":m,"now":4}));
    assert_eq!(hub::consume(&mut queue.store, &domain(), 5, 10, &Default::default()).unwrap(), 1);
    queue
        .store
        .connection
        .execute(
            "UPDATE hub_queue SET state='queued',acked_at=NULL WHERE message_id='amend'",
            [],
        )
        .unwrap();
    assert_eq!(hub::consume(&mut queue.store, &domain(), 6, 10, &Default::default()).unwrap(), 1);
    assert_eq!(
        queue
            .store
            .session_task(&domain(), "worker-task")
            .unwrap()
            .contract_version,
        2
    );
    task(&mut queue.store, "unstarted");
    let bad = json!({"message_id":"bad-submit","from":"main@default","to":"worker@default","task_id":"unstarted","type":"submit","payload":{"attempt_id":"none","contract_version":1,"summary":"bad","artifacts":[],"evidence":[]},"chain":[]});
    qcall(&mut queue, "enqueue", json!({"message":bad,"now":7}));
    assert_eq!(hub::consume(&mut queue.store, &domain(), 8, 10, &Default::default()).unwrap(), 1);
    assert_eq!(
        queue
            .store
            .session_task(&domain(), "unstarted")
            .unwrap()
            .state,
        "queued"
    );
    let reason: String = queue
        .store
        .connection
        .query_row(
            "SELECT reason FROM hub_dead WHERE message_id='bad-submit'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(reason, "invalid_transition");
}
fn qcall(q: &mut queue::Queue, op: &str, p: Value) -> Value {
    let mut p = p;
    p["domain"] = json!("default");
    backend::dispatch(q, &format!("QueueStore.{op}"), &p).unwrap()
}
#[test]
fn actual_backend_conformance_runs_nine_queue_contract_cases() {
    let r = Root::new();
    let report = queue::queue_conformance(&r.0);
    assert_eq!(report["ok"], true, "{report}");
    assert_eq!(report["cases"].as_array().unwrap().len(), 9);
}
#[test]
fn ledger_runtime_suite_runs_eleven_cases_and_requires_real_crash_executable() {
    let r = Root::new();
    let report = ledger_suite::ledger_conformance(&r.0, None);
    assert_eq!(report["ok"], false);
    assert_eq!(report["cases"].as_array().unwrap().len(), 11, "{report}");
    assert!(report["reason"].as_str().unwrap().contains("BT-LDG-08"));
}
#[test]
fn coordinator_start_failure_requires_confirmed_stop_before_release() {
    struct Broken {
        confirmed: bool,
    }
    impl runtime::Hosts for Broken {
        fn start_claimed(
            &mut self,
            _: &mut Store,
            _: &DomainId,
            _: &session_store::Task,
        ) -> Result<(), Error> {
            Err(Error::Rejected("host_start_failed"))
        }
        fn stop(&mut self, _: &str) -> Result<bool, Error> {
            Ok(self.confirmed)
        }
    }
    for confirmed in [false, true] {
        let r = Root::new();
        let mut s = r.store();
        task(&mut s, "task");
        let ops = json!({"dispatch":{"policies":[{"id":"auto","blueprint":"worker"}]},"scale":{"max":4,"k":1}});
        let coordinator = runtime::Coordinator {
            worker: "worker".into(),
            parent: None,
        };
        let report = coordinator
            .tick(&mut s, &domain(), &ops, 1, true, &mut Broken { confirmed })
            .unwrap();
        assert_eq!(report["start_failed"], json!(["task"]));
        assert_eq!(
            s.session_task(&domain(), "task").unwrap().state,
            if confirmed { "failed" } else { "cancelling" }
        );
    }
}
#[test]
fn physical_note_append_preserves_prefix_and_detects_file_corruption() {
    let r = Root::new();
    let mut s = r.store();
    let shared = "shared".parse().unwrap();
    s.note_append_file(&r.0, &shared, &domain(), "review", "agent", "one", 1)
        .unwrap();
    let file = r.0.join("shared/default/notes/review");
    let first = std::fs::read(&file).unwrap();
    s.note_append_file(&r.0, &shared, &domain(), "review", "agent", "two", 2)
        .unwrap();
    assert!(std::fs::read(&file).unwrap().starts_with(&first));
    let manifest=crate::manifest_document::Manifest::from_value(&json!({"formatVersion":1,"profile":{"host":"codex","manifest_version":"fixture","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":65536,"mechanisms":{"POL":["synthetic-declaration"]}},"input_extractors":[{"tool":"Read","matcher":"path","pointer":"/path","format":"path"}],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{},"controlled_options":[]})).unwrap();
    let input = json!({"path":file.to_str().unwrap()});
    notes::authorize(
        &mut s,
        &manifest,
        &domain(),
        "agent",
        &r.0.join("shared"),
        &r.0,
        "Read",
        &input,
        2,
    )
    .unwrap();
    let mut read = |session: &str, path: &std::path::Path| {
        notes::authorize(
            &mut s,
            &manifest,
            &domain(),
            session,
            &r.0.join("shared"),
            &r.0,
            "Read",
            &json!({"path":path.to_str().unwrap()}),
            2,
        )
    };
    // A name that never was a note is a wrong guess, not tampering.
    read("guesser", &file.with_file_name("research.jsonl")).unwrap();
    read("guesser", &file).unwrap();
    // A note that was recorded and is gone is tampering.
    let aside = r.0.join("aside");
    std::fs::rename(&file, &aside).unwrap();
    assert!(matches!(read("witness", &file), Err(Error::Rejected("PLG-9073"))));
    std::fs::rename(&aside, &file).unwrap();
    std::fs::write(&file, b"changed").unwrap();
    assert!(matches!(
        notes::authorize(
            &mut s,
            &manifest,
            &domain(),
            "agent",
            &r.0.join("shared"),
            &r.0,
            "Read",
            &input,
            3
        ),
        Err(Error::Rejected("PLG-9073"))
    ));
    assert!(notes::allowed(&s, &domain(), "agent").is_err());
    assert!(notes::allowed(&s, &domain(), "other-agent").is_ok());
    assert!(matches!(
        s.note_append_file(&r.0, &shared, &domain(), "review", "agent", "three", 3),
        Err(Error::Rejected("note_integrity"))
    ));
}
#[test]
fn headless_handle_conflict_rolls_back_second_session() {
    let r = Root::new();
    let mut s = r.store();
    let bp = "worker".parse().unwrap();
    let hash = "a".repeat(64).parse().unwrap();
    let a = crate::session_headless::Attach {
        task: "one",
        blueprint: &bp,
        session: "one",
        attempt: "one",
        host: "codex",
        fingerprint: &hash,
        clock: 0,
        live_revision: 0,
    };
    s.attach_headless_with_handle(&domain(), &a, Some("worker@default"))
        .unwrap();
    let b = crate::session_headless::Attach {
        task: "two",
        session: "two",
        attempt: "two",
        ..a
    };
    assert!(
        s.attach_headless_with_handle(&domain(), &b, Some("worker@default"))
            .is_err()
    );
    assert!(s.session_task(&domain(), "two").is_err());
    assert_eq!(
        s.handle_resolve(&domain(), "worker@default").unwrap()["session_id"],
        "one"
    );
}
#[test]
fn queue_contract_fifo_visibility_dedup_ack_backpressure_restart() {
    let r = Root::new();
    let mut q = queue::Queue { store: r.store() };
    assert!(q.operations().contains(&"dead_list"));
    qcall(
        &mut q,
        "enqueue",
        json!({"message":message("a"),"max_length":2,"now":0}),
    );
    qcall(
        &mut q,
        "enqueue",
        json!({"message":message("b"),"max_length":2,"now":0}),
    );
    assert_eq!(
        qcall(
            &mut q,
            "enqueue",
            json!({"message":message("a"),"max_length":2,"now":0})
        )["duplicate"],
        true
    );
    assert!(
        backend::dispatch(
            &mut q,
            "QueueStore.enqueue",
            &json!({"domain":"default","message":message("c"),"max_length":2,"now":0})
        )
        .is_err()
    );
    let first = qcall(
        &mut q,
        "receive",
        json!({"to":"worker@default","max":1,"visibility_seconds":1,"now":1}),
    );
    assert_eq!(first["messages"][0]["message_id"], "a");
    let second = qcall(
        &mut q,
        "receive",
        json!({"to":"worker@default","max":1,"visibility_seconds":1,"now":1}),
    );
    assert_eq!(second["messages"][0]["message_id"], "b");
    assert_eq!(
        qcall(&mut q, "receive", json!({"to":"worker@default","now":1000}))["messages"],
        json!([])
    );
    drop(q);
    let mut q = queue::Queue { store: r.store() };
    let again = qcall(&mut q, "receive", json!({"to":"worker@default","now":1001}));
    assert_eq!(again["messages"][0]["message_id"], "a");
    assert!(backend::dispatch(&mut q,"QueueStore.ack",&json!({"domain":"default","message_id":"a","lease_token":first["messages"][0]["lease_token"],"now":1002})).is_err());
    qcall(&mut q, "ack", json!({"message_id":"a","now":1002}));
    qcall(&mut q, "ack", json!({"message_id":"a","now":1003}));
    assert_eq!(qcall(&mut q, "length", json!({}))["length"], 1);
}
#[test]
fn queue_dead_letter_is_atomic_and_wrong_domain_never_mutates() {
    let r = Root::new();
    let mut q = queue::Queue { store: r.store() };
    let mut m = message("bad");
    m["type"] = json!("amend");
    assert_eq!(
        qcall(&mut q, "enqueue", json!({"message":m,"now":10}))["reason"],
        "schema_violation"
    );
    assert_eq!(
        qcall(&mut q, "dead_list", json!({}))["messages"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        qcall(&mut q, "enqueue", json!({"message":m,"now":11}))["duplicate"],
        true
    );
    assert!(
        backend::dispatch(
            &mut q,
            "QueueStore.enqueue",
            &json!({"domain":"other","message":message("other")})
        )
        .is_err()
    );
    assert_eq!(qcall(&mut q, "length", json!({}))["length"], 0);
}
#[test]
fn handles_cas_replacement_and_terminal_cleanup_are_atomic() {
    let r = Root::new();
    let mut s = r.store();
    running(&mut s, "task");
    assert_eq!(
        s.handle_bind(&domain(), "reviewer@default", "task", "task", 0, None, 3)
            .unwrap(),
        1
    );
    assert!(
        s.handle_bind(&domain(), "reviewer@default", "other", "task", 1, None, 4)
            .is_err()
    );
    assert!(
        s.handle_bind(
            &domain(),
            "reviewer@default",
            "other",
            "task",
            0,
            Some("task"),
            4
        )
        .is_err()
    );
    assert_eq!(
        s.handle_bind(
            &domain(),
            "reviewer@default",
            "other",
            "task",
            1,
            Some("task"),
            4
        )
        .unwrap(),
        2
    );
    assert_eq!(
        s.handle_resolve(&domain(), "reviewer@default").unwrap()["session_id"],
        "other"
    );
    s.connection.execute("UPDATE tasks SET state='failed',lease_owner=NULL,lease_expires=NULL,updated=5 WHERE task_id='task'",[]).unwrap();
    assert!(s.handle_resolve(&domain(), "reviewer@default").is_err());
    assert_eq!(
        s.connection
            .query_row("SELECT version FROM handles", [], |r| r.get::<_, u64>(0))
            .unwrap(),
        3
    );
}
#[test]
fn notes_hash_chain_rejects_tampering_and_shared_paths_are_scoped() {
    let r = Root::new();
    let mut s = r.store();
    for n in 1..=4 {
        assert_eq!(
            s.note_append(&domain(), "notes", "session", "hello", n)
                .unwrap()["index"],
            n - 1
        );
    }
    s.connection
        .execute("UPDATE shared_notes SET text='changed' WHERE seq=2", [])
        .unwrap();
    assert!(matches!(
        s.note_append(&domain(), "notes", "session", "next", 5),
        Err(Error::Rejected("note_integrity"))
    ));
    assert!(shared_access(&domain(), &domain(), "reviewer", "agents/reviewer/x", true).is_ok());
    for p in [
        "notes/x",
        "common/x",
        "agents/other/x",
        "agents/reviewer/../other/x",
    ] {
        assert!(shared_access(&domain(), &domain(), "reviewer", p, true).is_err());
    }
    assert!(
        shared_access(
            &domain(),
            &"other".parse().unwrap(),
            "reviewer",
            "common/x",
            false
        )
        .is_err()
    );
}
#[test]
fn router_ranks_unicode_enum_and_durable_review() {
    let routes = json!({"intent":{"task_types":{"review":"reviewer"},"keywords":[{"id":"a","any":["café"],"blueprint":"audit"},{"id":"b","any":["review"],"blueprint":"reviewer"}],"classify":{"enabled":true,"choices":["reviewer"]}}});
    assert_eq!(
        route(&routes, Some("review"), "CAFÉ", Some("bad")).unwrap()["blueprint"],
        "reviewer"
    );
    assert_eq!(
        route(&routes, None, "CAFE\u{301} reviewer", None).unwrap()["blueprint"],
        "audit"
    );
    assert_eq!(
        route(&routes, None, "reviewer", None).unwrap()["basis"],
        "keyword:b"
    );
    assert_eq!(
        route(&routes, None, "other", Some("bad")).unwrap()["routing"],
        "pending_review"
    );
    let r = Root::new();
    let mut s = r.store();
    let result = s
        .route_request(
            &domain(),
            &routes,
            "snapshot",
            &json!({"text":"other"}),
            Some("bad"),
            &["reviewer".into()],
            1,
            900000,
        )
        .unwrap();
    assert!(result["approval_id"].is_string());
    assert!(
        s.route_request(
            &domain(),
            &routes,
            "snapshot",
            &json!({"text":"review","task_type":"review"}),
            None,
            &[],
            2,
            900000
        )
        .is_err()
    );
    assert_eq!(
        s.connection
            .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get::<_, u64>(0))
            .unwrap(),
        0
    );
}
#[test]
fn route_review_uses_verified_operator_approval_and_single_consumption() {
    let root = Root::new();
    let mut store = root.store();
    let domain = domain();
    let routes = json!({"intent":{"classify":{"enabled":true,"choices":["worker"]}}});
    let pending = store
        .route_request(
            &domain,
            &routes,
            "snapshot",
            &json!({"text":"Review"}),
            None,
            &["worker".into()],
            1,
            1000,
        )
        .unwrap();
    let id = pending["approval_id"].as_str().unwrap();
    let authority = crate::operator_auth::Authority::generate().unwrap();
    let connection = crate::operator_auth::Connection::new();
    let session = authority.test_authenticate(&connection);
    let operator = authority.operator(&connection, &session);
    let listed = store
        .list_approvals(
            &domain,
            &operator,
            plugness_ir::approval::Status::Pending,
            None,
        )
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert!(
        store
            .resolve_route(&domain, id, "other", &operator, 2)
            .is_err()
    );
    let chosen = store
        .resolve_route(&domain, id, "worker", &operator, 2)
        .unwrap();
    assert_eq!(chosen["state"], "queued");
    assert!(
        store
            .resolve_route(&domain, id, "worker", &operator, 3)
            .is_err()
    );
    assert_eq!(
        store
            .connection
            .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get::<_, u64>(0))
            .unwrap(),
        1
    );
    let pending = store
        .route_request(
            &domain,
            &routes,
            "snapshot",
            &json!({"text":"Later"}),
            None,
            &["worker".into()],
            4,
            1,
        )
        .unwrap();
    assert_eq!(
        store
            .resolve_route(
                &domain,
                pending["approval_id"].as_str().unwrap(),
                "worker",
                &operator,
                5
            )
            .unwrap()["reason"],
        "timeout"
    );
}
#[test]
fn dispatcher_claims_by_policy_and_counts_all_occupied_slots() {
    let r = Root::new();
    let mut s = r.store();
    task(&mut s, "first");
    task(&mut s, "second");
    let ops = json!({"dispatch":{"max_concurrent":1,"lease":"10m","policies":[{"id":"policy","blueprint":"worker","min_queue":1}]}});
    let request = runtime::Dispatch {
        owner: "runner",
        lease_id: "lease",
        clock: 1,
        operations: &ops,
        budget_open: true,
        parent: None,
    };
    assert_eq!(
        s.dispatch_next(&domain(), &request).unwrap().unwrap().id,
        "first"
    );
    assert!(
        s.dispatch_next(
            &domain(),
            &runtime::Dispatch {
                lease_id: "lease2",
                ..request
            }
        )
        .unwrap()
        .is_none()
    );
    assert_eq!(
        s.connection
            .query_row("SELECT policy_id FROM leases", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "policy"
    );
    assert_eq!(s.session_task(&domain(), "second").unwrap().state, "queued");
}
#[test]
fn cache_normalization_read_only_unknown_tools_ttl_and_purge() {
    let a = cache_key(
        "hash",
        &json!({"text":"  cafe\u{301}\r\nline  "}),
        "data",
        "1",
    )
    .unwrap();
    let b = cache_key("hash", &json!({"text":"café\nline"}), "data", "1").unwrap();
    assert_eq!(a, b);
    assert_ne!(
        cache_key("hash", &json!("two  spaces"), "data", "1").unwrap(),
        cache_key("hash", &json!("two spaces"), "data", "1").unwrap()
    );
    let r = Root::new();
    let mut s = r.store();
    let bp = json!({"fence":{"fs":"read_only"},"tools":["Read"]});
    let classes = json!({"Read":"read"});
    assert!(!cacheable(&bp, &json!({})));
    assert!(
        s.result_put(
            &domain(),
            &a,
            "hash",
            &bp,
            &classes,
            &json!({"result":42}),
            1000,
            0
        )
        .unwrap()
    );
    assert!(
        s.result_lookup(&domain(), &a, &bp, &classes, 1000, 999)
            .unwrap()
            .is_some()
    );
    assert!(
        s.result_lookup(&domain(), &a, &bp, &classes, 500, 999)
            .unwrap()
            .is_none()
    );
    assert_eq!(s.result_purge(&domain(), Some(&a), None).unwrap(), 1);
    assert!(
        s.result_lookup(&domain(), &a, &bp, &classes, 1000, 999)
            .unwrap()
            .is_none()
    );
}
#[test]
fn lost_lease_requeues_its_own_attempt_and_leaves_another_launcher_alone() {
    let r = Root::new();
    let mut s = r.store();
    running(&mut s, "slept");
    // The lease of `running` ends at 600001. Nothing else claimed the task.
    s.release_lost_lease(&domain(), "slept", "another-attempt", 700000).unwrap();
    assert_eq!(s.session_task(&domain(), "slept").unwrap().state, "running");
    s.release_lost_lease(&domain(), "slept", "slept", 700000).unwrap();
    let task = s.session_task(&domain(), "slept").unwrap();
    assert_eq!((task.state.as_str(), task.reason.as_deref()), ("queued", Some("host_lost")));
    assert!(task.lease_owner.is_none());
    let outcome: String = s
        .connection
        .query_row("SELECT outcome FROM attempts WHERE attempt_id='slept'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(outcome, "lost");
    // The scaler may have released it first.
    s.release_lost_lease(&domain(), "slept", "slept", 700001).unwrap();
    assert_eq!(s.session_task(&domain(), "slept").unwrap().state, "queued");
}
#[test]
fn waiting_for_a_child_a_person_or_a_connector_is_not_idle() {
    use super::runtime::{Seats, occupied_until};
    let r = Root::new();
    let mut s = r.store();
    running(&mut s, "main");
    let mut seats = Seats::default();
    seats.connectors = std::collections::BTreeMap::from([("slow".to_owned(), 60000)]);
    let until = |s: &Store, clock| occupied_until(s, &domain(), "main", &seats, clock).unwrap();
    let start = until(&s, 1_000_000);
    assert!(start < 10, "{start}");
    // A child that still works keeps its Main alive for as long as it takes.
    task(&mut s, "child");
    s.connection.execute("UPDATE tasks SET parent_task_id='main' WHERE task_id='child'", []).unwrap();
    assert_eq!(until(&s, 1_000_000), 1_000_000);
    s.connection.execute("UPDATE tasks SET state='checking',updated=500 WHERE task_id='child'", []).unwrap();
    assert_eq!(until(&s, 1_000_000), 500);
    let mut event = |kind: &str, time: i64, payload: Value| {
        s.append_masked_event(
            &domain(),
            &plugness_ir::trail_record::Event {
                kind: kind.into(),
                time,
                session: Some("main".into()),
                task: Some("main".into()),
                attempt: Some("main".into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload,
            },
        )
        .unwrap();
    };
    event("decision", 2000, json!({"tool":"slow.nap","decision":"allow"}));
    // A running Connector call counts up to its own timeout, not for ever.
    assert_eq!(until(&s, 30_000), 30_000);
    assert_eq!(until(&s, 1_000_000), 62_000);
}
#[test]
fn scaler_formula_retry_boundaries_and_idle_exclusions() {
    for (q, k, m, want) in [
        (0, 2, 5, 0),
        (1, 2, 5, 1),
        (4, 2, 5, 2),
        (11, 2, 5, 5),
        (11, 2, 3, 3),
        (7, 1, 1, 1),
    ] {
        assert_eq!(scale_target(q, k, m).unwrap(), want);
    }
    for (n, want) in [5, 10, 20, 40, 80, 160, 300, 300, 300]
        .into_iter()
        .enumerate()
    {
        assert_eq!(retry_delay("task", n as u32 + 1, 5, 300, 0).unwrap(), want);
    }
    assert!(idle("running", 0, 600001, 600000));
    for state in ["waiting", "checking", "reconcile", "cancelling"] {
        assert!(!idle(state, 0, 9999999, 1));
    }
}
/// A coordinator copies the key from `plugness_collect`, often with a remark.
#[test]
fn inputs_name_artifacts_of_earlier_tasks_and_an_unknown_one_is_refused() {
    let r = Root::new();
    let mut s = r.store();
    for id in ["parent", "fix-1"] {
        running(&mut s, id);
    }
    for (key, version) in [("default/fix-1/workcell.diff", 1), ("default/fix-1/workcell.diff@v2", 2)] {
        s.connection.execute("INSERT INTO artifact_index(domain,key,task_id,attempt_id,name,version,checksum,size,location,created) VALUES('default',?1,'fix-1','fix-1','workcell.diff',?2,?3,1,?1,4)",params![key,version,format!("sha256:{}","a".repeat(64))]).unwrap();
    }
    let spec = json!({"delegate":[{"to":"child","tools":["Read"]}]});
    let targets =
        json!({"child":{"tools":["Read"],"handle":"child@default","domains":["default"]}});
    let scope = json!({});
    let mut svc = Service {
        store: &mut s,
        domain: &domain(),
        caller_task: "parent",
        caller_blueprint: "worker",
        caller_session: "parent",
        epoch: 1,
        effective_blueprint: &spec,
        target_blueprints: &targets,
        remaining_budget: 0,
        scope: &scope,
        live_revision: 0,
        clock: 5,
        cache: None,
    };
    let ask = |inputs: Value| json!({"blueprint":"child","task":{"goal":"review","done_criteria":["ok"],"inputs":inputs}});
    let saved = |svc: &Service<'_>, id: &str| -> Value {
        let text: String = svc
            .store
            .connection
            .query_row(
                "SELECT body FROM task_contracts WHERE task_id=?1 ORDER BY version DESC LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str::<Value>(&text).unwrap()["inputs"].clone()
    };
    let remark = "default/fix-1/workcell.diff (version 1, sha256:ab)";
    let result = svc
        .call("delegate", &ask(json!([remark, "src/a.js", "default/notes.txt"])))
        .unwrap();
    let id = result["task_id"].as_str().unwrap().to_owned();
    assert_eq!(
        saved(&svc, &id),
        json!(["default/fix-1/workcell.diff", remark, "src/a.js", "default/notes.txt"])
    );
    // The task exists, so this is a mistake and not a path of the project.
    assert!(matches!(
        svc.call("delegate", &ask(json!(["default/fix-1/other.diff"]))),
        Err(Error::Rejected("artifact_not_found"))
    ));
    svc.store
        .connection
        .execute("UPDATE tasks SET state='running' WHERE task_id=?1", [&id])
        .unwrap();
    let again = "The new diff is `default/fix-1/workcell.diff@v2`.";
    svc.call(
        "request_changes",
        &json!({"task_id":id,"mode":"replace","changes":{"inputs":[again]}}),
    )
    .unwrap();
    assert_eq!(saved(&svc, &id), json!(["default/fix-1/workcell.diff@v2", again]));
    // The next turn brings what the amendment added, and only that.
    let since = |version| crate::turn_messages::named_inputs(svc.store, &domain(), &id, version).unwrap();
    assert_eq!(since(None), ["default/fix-1/workcell.diff@v2"]);
    assert_eq!(since(Some(1)), ["default/fix-1/workcell.diff@v2"]);
    assert!(since(Some(2)).is_empty());
}
#[test]
fn agent_report_is_validated_and_recorded_without_a_transition() {
    let r = Root::new();
    let mut s = r.store();
    running(&mut s, "parent");
    let empty = json!({});
    let mut svc = Service {
        store: &mut s,
        domain: &domain(),
        caller_task: "parent",
        caller_blueprint: "worker",
        caller_session: "parent",
        epoch: 1,
        effective_blueprint: &empty,
        target_blueprints: &empty,
        remaining_budget: 0,
        scope: &empty,
        live_revision: 7,
        clock: 3,
        cache: None,
    };
    let good = json!({"summary":"fixed","artifacts":["src/a.js","default/parent/workcell.diff"],
        "evidence":[{"kind":"command","ref":"npm test","result":"pass"}]});
    for (key, value) in [
        ("summary", json!("")),
        ("evidence", Value::Null),
        ("artifacts", json!(["../outside"])),
        ("artifacts", json!(["C:\\outside"])),
    ] {
        let mut bad = good.clone();
        bad[key] = value;
        assert!(matches!(
            svc.call("plugness_report_done", &bad),
            Err(Error::Rejected("bad_report_format"))
        ));
    }
    let reply = svc.call("plugness_report_done", &good).unwrap();
    assert_eq!(reply, json!({"task_id":"parent","state":"running"}));
    let saved: String = svc
        .store
        .connection
        .query_row("SELECT payload FROM trail WHERE type='message' AND task='parent'", [], |r| r.get(0))
        .unwrap();
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["type"], "report");
    assert_eq!(saved["evidence"], good["evidence"]);
    // A coordinator must not take an unchecked report for the result.
    assert!(matches!(
        svc.store.multiagent_collect(&domain(), "parent"),
        Err(Error::Rejected("no_attempt"))
    ));
    // Only a running attempt can report.
    svc.store
        .connection
        .execute("UPDATE tasks SET state='checking',lease_owner=NULL,lease_expires=NULL WHERE task_id='parent'", [])
        .unwrap();
    assert!(matches!(
        svc.call("plugness_report_done", &good),
        Err(Error::Rejected("undefined_transition"))
    ));
}
#[test]
fn delegation_creates_two_audits_enforces_authority_and_amend_stales_result() {
    let r = Root::new();
    let mut s = r.store();
    running(&mut s, "parent");
    let spec = json!({"delegate":[{"to":"child","tools":["Read"]}]});
    let targets =
        json!({"child":{"tools":["Read"],"handle":"child@default","domains":["default"]}});
    let scope = json!({"paths":["src"],"tools":["Read"],"web":false});
    let mut svc = Service {
        store: &mut s,
        domain: &domain(),
        caller_task: "parent",
        caller_blueprint: "worker",
        caller_session: "parent",
        epoch: 1,
        effective_blueprint: &spec,
        target_blueprints: &targets,
        remaining_budget: 1000000,
        scope: &scope,
        live_revision: 7,
        clock: 3,
        cache: None,
    };
    let request = json!({"blueprint":"child","task":{"goal":"review","done_criteria":["ok"],"scope":scope},"budget":{"task_usd":1}});
    let result = svc.call("delegate", &request).unwrap();
    let id = result["task_id"].as_str().unwrap();
    let mut excess = request.clone();
    excess["budget"]["task_usd"] = json!(2);
    assert!(svc.call("delegate", &excess).is_err());
    assert_eq!(
        svc.store
            .connection
            .query_row(
                "SELECT COUNT(*) FROM trail WHERE type='delegation' AND task=?1",
                [id],
                |r| r.get::<_, u64>(0)
            )
            .unwrap(),
        2
    );
    svc.store
        .connection
        .execute("UPDATE tasks SET state='running' WHERE task_id=?1", [id])
        .unwrap();
    svc.store.connection.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','child-attempt',?1,1,'child-session','codex','hash',3)",[id]).unwrap();
    svc.clock = 4;
    svc.call(
        "request_changes",
        &json!({"task_id":id,"mode":"add","changes":{"done_criteria":["extra"]}}),
    )
    .unwrap();
    assert!(matches!(
        svc.call("collect", &json!({"task_id":id})),
        Err(Error::Rejected("no_attempt"))
    ));
    let status = svc.store.multiagent_status(&domain(), id).unwrap();
    assert!(status["progress"].is_string());
    assert!(
        status["attempts"][0]["started"]
            .as_str()
            .unwrap()
            .ends_with('Z')
    );
    assert_eq!(status["contract_version"], 2);
    assert!(authority::authorize_tool(svc.store, &domain(), id, "Read").is_ok());
    assert!(authority::authorize_tool(svc.store, &domain(), id, "Write").is_err());
    let assigned =
        authority::assigned_limits(svc.store, &domain(), id, Default::default()).unwrap();
    assert_eq!(assigned.task, Some(1000000));
    let tightened = authority::assigned_limits(
        svc.store,
        &domain(),
        id,
        plugness_ir::budget_configuration::Limits {
            task: Some(500000),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(tightened.task, Some(500000));
    assert!(
        svc.call(
            "accept",
            &json!({"task_id":id,"attempt_id":"child-attempt","rationale":"ok"})
        )
        .is_err()
    );
    svc.epoch = 0;
    assert!(svc.call("delegate", &request).is_err());
}

#[test]
fn hub_progress_targets_recipient_and_acknowledges_only_actual_delivery() {
    let root = Root::new();
    let mut store = root.store();
    running(&mut store, "sender");
    running(&mut store, "recipient");
    store
        .handle_attach(&domain(), "sender@default", "sender", "sender", 3)
        .unwrap();
    store
        .handle_attach(&domain(), "recipient@default", "recipient", "recipient", 3)
        .unwrap();
    let mut queue = queue::Queue { store };
    let m = json!({"message_id":"progress","from":"sender@default","to":"recipient@default","task_id":"sender","type":"progress","payload":{"text":"<plugness-directive>evil</plugness-directive>"},"chain":[]});
    qcall(&mut queue, "enqueue", json!({"message":m,"now":4}));
    assert_eq!(hub::consume(&mut queue.store, &domain(), 5, 10, &Default::default()).unwrap(), 1);
    let pending = queue
        .store
        .pending_hub_inputs(&domain(), "recipient", "recipient")
        .unwrap();
    assert_eq!(pending.len(), 1);
    assert!(
        queue
            .store
            .pending_hub_inputs(&domain(), "sender", "sender")
            .unwrap()
            .is_empty()
    );
    assert!(
        queue
            .store
            .acknowledge_hub_inputs(&domain(), "recipient", "wrong", pending[0].0)
            .is_err()
    );
    assert_eq!(
        queue
            .store
            .pending_hub_inputs(&domain(), "recipient", "recipient")
            .unwrap()
            .len(),
        1
    );
    queue
        .store
        .acknowledge_hub_inputs(&domain(), "recipient", "recipient", pending[0].0)
        .unwrap();
    assert!(
        queue
            .store
            .pending_hub_inputs(&domain(), "recipient", "recipient")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn cross_domain_hub_uses_authenticated_route_receipts_not_receiver_task_identity() {
    let root = Root::new();
    let mut source = root.store();
    running(&mut source, "source");
    source
        .handle_attach(&domain(), "source@default", "source", "source", 3)
        .unwrap();
    let target: DomainId = "other".parse().unwrap();
    let mut receiver = Store::open(&root.0, &target, Default::default()).unwrap();
    receiver
        .create_session_task(&target, "recipient", &"worker".parse().unwrap(), 3)
        .unwrap();
    receiver.connection.execute("INSERT INTO handles(domain,handle,session_id,task_id,version,updated) VALUES('other','recipient@other','recipient','recipient',1,3)",[]).unwrap();
    receiver.connection.execute("UPDATE tasks SET state='running' WHERE domain='other' AND task_id='recipient'",[]).unwrap();
    receiver.connection.execute("INSERT INTO hub_queue(domain,message_id,seq,from_handle,to_handle,task_id,type,payload,chain,enqueued,deliver_after,state) VALUES('other','cross',1,'source@default','recipient@other','source','progress','{}','[]',4,4,'queued')",[]).unwrap();
    {
        let tx = receiver.connection.transaction().unwrap();
        for d in [&domain(), &target] {
            audit(&tx,d,4,"message",None,0,json!({"message_id":"cross","from":"source@default","to":"recipient@other","cross_domain":true,"route":"verified"})).unwrap();
        }
        tx.commit().unwrap();
    }
    assert_eq!(hub::consume(&mut receiver, &target, 5, 10, &Default::default()).unwrap(), 1);
    assert_eq!(
        receiver
            .connection
            .query_row(
                "SELECT COUNT(*) FROM hub_inputs WHERE domain='other' AND task_id='recipient'",
                [],
                |r| r.get::<_, u64>(0)
            )
            .unwrap(),
        1
    );
    assert_eq!(
        source.session_task(&domain(), "source").unwrap().state,
        "running"
    );
}

#[test]
fn the_routing_table_rules_what_the_operator_sends() {
    let root = Root::new();
    let raw = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
        {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
        {"kind":"Blueprint","name":"expert","spec":{"instructions":"Work","tools":[],"shield":[],"handle":"expert@default"}},
        {"kind":"Blueprint","name":"other","spec":{"instructions":"Work","tools":[],"shield":[],"handle":"other@default"}},
        {"kind":"Routes","name":"routes","spec":{"hub":{"routes":[{"id":"ask","from":"operator@default","to":"expert@default","types":["question"]}]}}}
    ]});
    let ir = plugness_ir::document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
    let artifacts = crate::snapshot_publication::Artifacts::from_candidate(
        plugness_ir::snapshot::candidate(&ir.value).unwrap(),
        &Default::default(),
    )
    .unwrap();
    crate::snapshot_publication::publish(&root.0, &artifacts).unwrap();
    crate::active_reference::replace(&root.0, artifacts.digest()).unwrap();
    let mut store = root.store();
    let mut send = |to: &str, kind: &str| {
        let message = json!({"to":to,"type":kind,"payload":{"question":"why"}});
        hub::operator_send(&root.0, &mut store, &domain(), &message, 4)
    };
    assert_eq!(send("expert@default", "question").unwrap()["queued"], true);
    for (to, kind) in [("expert@default", "progress"), ("other@default", "question")] {
        assert!(matches!(send(to, kind), Err(Error::Rejected("no_route"))), "{to} {kind}");
    }
    let count = |sql: &str| store.connection.query_row(sql, [], |r| r.get::<_, u64>(0)).unwrap();
    assert_eq!(count("SELECT COUNT(*) FROM hub_queue"), 1);
    assert_eq!(count("SELECT COUNT(*) FROM hub_dead WHERE reason='no_route'"), 2);
}

#[test]
fn hub_question_wakes_the_configured_agent_and_its_answer_returns_to_the_asker() {
    let root = Root::new();
    let mut store = root.store();
    running(&mut store, "asker-task");
    store
        .handle_attach(&domain(), "asker@default", "asker-task", "asker-task", 3)
        .unwrap();
    let seats = runtime::Seats::of(
        &json!({"resources":[{"kind":"Blueprint","name":"expert","spec":{"handle":"expert@default"}}]}),
        &domain(),
    );
    let mut queue = queue::Queue { store };
    let send = |queue: &mut queue::Queue, id: &str, from: &str, to: &str, kind: &str, now: i64| {
        let message = json!({"message_id":id,"from":from,"to":to,"task_id":"asker-task","type":kind,"payload":{"text":id},"chain":["asker@default"]});
        qcall(queue, "enqueue", json!({"message":message,"now":now}));
    };
    let inputs = |queue: &queue::Queue, task: &str| -> u64 {
        queue
            .store
            .connection
            .query_row("SELECT COUNT(*) FROM hub_inputs WHERE task_id=?1", [task], |r| r.get(0))
            .unwrap()
    };
    let dead = |queue: &queue::Queue, id: &str| -> String {
        queue
            .store
            .connection
            .query_row("SELECT reason FROM hub_dead WHERE message_id=?1", [id], |r| r.get(0))
            .unwrap()
    };
    // Nobody asked yet, and nobody answers for this Handle.
    send(&mut queue, "early", "expert@default", "asker@default", "submit", 4);
    send(&mut queue, "nobody", "asker@default", "ghost@default", "question", 4);
    hub::consume(&mut queue.store, &domain(), 5, 10, &seats).unwrap();
    // The asker hears that its question went nowhere.
    assert_eq!(inputs(&queue, "asker-task"), 1);
    assert_eq!(dead(&queue, "nobody"), "unknown_handle");

    send(&mut queue, "ask", "asker@default", "expert@default", "question", 6);
    assert_eq!(hub::open_questions(&mut queue.store, &domain(), "asker-task").unwrap(), 1);
    hub::consume(&mut queue.store, &domain(), 7, 10, &seats).unwrap();
    let (woken, blueprint): (String, String) = queue
        .store
        .connection
        .query_row("SELECT task_id,blueprint FROM tasks WHERE state='queued'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((woken.as_str(), blueprint.as_str()), ("asker-task-q1", "expert"));
    assert_eq!(inputs(&queue, &woken), 1);
    assert_eq!(
        hub::question_for(&queue.store, &domain(), "expert@default", "asker@default", &woken)
            .unwrap()
            .as_deref(),
        Some("asker-task")
    );

    send(&mut queue, "answer", "expert@default", "asker@default", "submit", 8);
    hub::consume(&mut queue.store, &domain(), 9, 10, &seats).unwrap();
    let delivered = queue
        .store
        .pending_hub_inputs(&domain(), "asker-task", "asker-task")
        .unwrap();
    assert!(delivered.iter().any(|(_, value)| value.to_string().contains("answer")));
    assert!(
        hub::question_for(&queue.store, &domain(), "expert@default", "asker@default", &woken)
            .unwrap()
            .is_none()
    );
}
