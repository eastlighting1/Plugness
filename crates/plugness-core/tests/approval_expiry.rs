use plugness_core::{
    approval_store::CreateAsk,
    decision_record::{self, Context},
    sqlite_store::{Options, PATH, Store},
    trail_store::{PayloadStorage, Query},
};
use plugness_ir::{
    approval::Status,
    canonical,
    decision::{Decision, Level},
};
use plugness_types::{DomainId, Name, Sha256};
use rusqlite::Connection;
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Barrier,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "plugness-approval-expiry-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn store(&self, domain: &DomainId) -> Store {
        Store::open(&self.0, domain, Options::default()).unwrap()
    }
    fn sql(&self) -> Connection {
        Connection::open(self.0.join(PATH)).unwrap()
    }
    fn states(&self, domain: &DomainId) -> Vec<String> {
        let connection = self.sql();
        connection
            .prepare("SELECT status FROM approvals WHERE domain=?1 ORDER BY approval_id")
            .unwrap()
            .query_map([domain.as_str()], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn create(store: &mut Store, domain: &DomainId, session: &str, timeout_ms: u64) -> String {
    create_bound(store, domain, session, timeout_ms, None)
}
fn create_bound(
    store: &mut Store,
    domain: &DomainId,
    session: &str,
    timeout_ms: u64,
    task: Option<&str>,
) -> String {
    let session: Name = session.parse().unwrap();
    let snapshot: Sha256 = "a".repeat(64).parse().unwrap();
    let input = json!({"command":"echo test"});
    let digest: Sha256 = canonical::hash(&input).unwrap().parse().unwrap();
    let context = Context {
        domain: domain.clone(),
        session: session.as_str().into(),
        task: task.map(str::to_owned),
        attempt: None,
        role: "main".into(),
        host: "codex".into(),
        phase: "approval_request".into(),
        tool: "Shell".into(),
        tool_input: input,
        snapshot_id: snapshot.clone(),
        extension_results: json!([]),
    };
    let decision = Decision {
        decision: Level::Ask,
        reason: "review".into(),
        rule_id: Some("base/review".into()),
        live_revision: 1,
        stages: vec![],
        time: 10,
    };
    let seq = decision_record::commit(store, &context, decision, &[], PayloadStorage::Full)
        .seq
        .unwrap();
    store
        .create_ask_approval(
            domain,
            &CreateAsk {
                decision_seq: seq,
                session: &session,
                tool: "Shell",
                input_digest: &digest,
                snapshot_id: &snapshot,
                summary: "review",
                clock: 20,
                timeout_ms,
            },
            &[],
        )
        .unwrap()
        .approval_id
}

#[test]
fn expiry_boundary_batches_are_bounded_and_never_repeat_a_terminal_event() {
    let root = Root::new();
    let domain = "default".parse().unwrap();
    let mut store = root.store(&domain);
    for _ in 0..3 {
        create(&mut store, &domain, "session", 10);
    }
    let early = store.expire_approvals(&domain, 29, 1).unwrap();
    assert!(early.changed.is_empty());
    assert!(!early.remaining);
    for remaining in [true, true, false] {
        let batch = store.expire_approvals(&domain, 30, 1).unwrap();
        assert_eq!(batch.changed.len(), 1);
        assert_eq!(batch.changed[0].status, Status::Timeout);
        assert_eq!(batch.remaining, remaining);
        let page = store.query_trail(&domain, &Query::default()).unwrap();
        let event = page
            .records
            .iter()
            .find(|row| row["seq"] == batch.changed[0].audit_seq)
            .unwrap();
        assert_eq!(event["type"], "approval_decision");
        assert_eq!(event["actor"], "plugness");
        assert_eq!(
            event["payload"]["approval_id"],
            batch.changed[0].approval_id
        );
        assert_eq!(event["payload"]["outcome"], "timeout");
        assert_eq!(event["payload"]["decided_by"], "plugness");
    }
    assert!(
        store
            .expire_approvals(&domain, 31, 1000)
            .unwrap()
            .changed
            .is_empty()
    );
    assert_eq!(root.states(&domain), vec!["timeout"; 3]);
    assert_eq!(store.verify_trail(&domain, 20, None).unwrap(), 9);
    for limit in [0, 1001] {
        assert!(store.expire_approvals(&domain, 30, limit).is_err());
    }
}

#[test]
fn cancellation_is_session_and_domain_scoped_with_expiry_taking_precedence() {
    let root = Root::new();
    let domain = "default".parse().unwrap();
    let other = "other".parse().unwrap();
    let mut store = root.store(&domain);
    let mut other_store = root.store(&other);
    let expired = create(&mut store, &domain, "target", 10);
    let active = create(&mut store, &domain, "target", 100);
    create(&mut store, &domain, "untouched", 100);
    create(&mut other_store, &other, "target", 100);
    let target = "target".parse().unwrap();
    let batch = store
        .cancel_session_approvals(&domain, &target, 30, 100)
        .unwrap();
    assert_eq!(batch.changed.len(), 2);
    assert!(!batch.remaining);
    assert_eq!(
        batch
            .changed
            .iter()
            .find(|outcome| outcome.approval_id == expired)
            .unwrap()
            .status,
        Status::Timeout
    );
    assert_eq!(
        batch
            .changed
            .iter()
            .find(|outcome| outcome.approval_id == active)
            .unwrap()
            .status,
        Status::Cancelled
    );
    assert_eq!(
        root.states(&domain),
        vec!["timeout", "cancelled", "pending"]
    );
    assert_eq!(root.states(&other), vec!["pending"]);
    assert!(
        store
            .cancel_session_approvals(&other, &target, 30, 100)
            .is_err()
    );
    assert!(
        store
            .cancel_session_approvals(&domain, &target, 31, 100)
            .unwrap()
            .changed
            .is_empty()
    );
    assert_eq!(store.verify_trail(&domain, 20, None).unwrap(), 8);
    assert_eq!(other_store.verify_trail(&other, 20, None).unwrap(), 2);
}

#[test]
fn second_audit_insert_failure_rolls_back_the_entire_expiry_batch() {
    let root = Root::new();
    let domain = "default".parse().unwrap();
    let mut store = root.store(&domain);
    create(&mut store, &domain, "session", 10);
    create(&mut store, &domain, "session", 10);
    let sql = root.sql();
    sql.execute_batch("CREATE TRIGGER fail_second_expiry BEFORE INSERT ON trail WHEN NEW.type='approval_decision' AND (SELECT count(*) FROM trail WHERE type='approval_decision')=1 BEGIN SELECT RAISE(ABORT,'fixture failure'); END").unwrap();
    assert!(store.expire_approvals(&domain, 30, 10).is_err());
    assert_eq!(root.states(&domain), vec!["pending"; 2]);
    assert_eq!(store.verify_trail(&domain, 20, None).unwrap(), 4);
    sql.execute_batch("DROP TRIGGER fail_second_expiry")
        .unwrap();
    assert_eq!(
        store
            .expire_approvals(&domain, 30, 10)
            .unwrap()
            .changed
            .len(),
        2
    );
    assert_eq!(store.verify_trail(&domain, 20, None).unwrap(), 6);
}

#[test]
fn racing_expiry_and_cancellation_produce_exactly_one_terminal_transition() {
    let root = Root::new();
    let domain = "default".parse().unwrap();
    let mut store = root.store(&domain);
    create(&mut store, &domain, "session", 10);
    let mut expiry = root.store(&domain);
    let mut cancellation = root.store(&domain);
    let barrier = Barrier::new(2);
    let counts = std::thread::scope(|scope| {
        let one = scope.spawn(|| {
            barrier.wait();
            expiry
                .expire_approvals(&domain, 30, 10)
                .unwrap()
                .changed
                .len()
        });
        let two = scope.spawn(|| {
            barrier.wait();
            cancellation
                .cancel_session_approvals(&domain, &"session".parse().unwrap(), 30, 10)
                .unwrap()
                .changed
                .len()
        });
        [one.join().unwrap(), two.join().unwrap()]
    });
    assert_eq!(counts.iter().sum::<usize>(), 1);
    assert_eq!(root.states(&domain), vec!["timeout"]);
    assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 3);
}

#[test]
fn inconsistent_request_audit_prevents_terminal_update() {
    let root = Root::new();
    let domain = "default".parse().unwrap();
    let mut store = root.store(&domain);
    create(&mut store, &domain, "session", 10);
    root.sql()
        .execute(
            "UPDATE approvals SET subject_summary='tampered summary'",
            [],
        )
        .unwrap();
    assert!(store.expire_approvals(&domain, 30, 10).is_err());
    assert!(
        store
            .cancel_session_approvals(&domain, &"session".parse().unwrap(), 29, 10)
            .is_err()
    );
    assert_eq!(root.states(&domain), vec!["pending"]);
    assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 2);
}

#[test]
fn task_cancel_settles_approvals_with_verifiable_audit_in_same_transaction() {
    use plugness_core::ledger_transition::{Actor, Event, TransitionRequest};
    let root = Root::new();
    let domain = "default".parse().unwrap();
    let mut store = root.store(&domain);
    store
        .attach_headless(
            &domain,
            &plugness_core::session_headless::Attach {
                task: "task",
                blueprint: &"worker".parse().unwrap(),
                session: "session",
                attempt: "attempt",
                host: "claude",
                fingerprint: &"a".repeat(64).parse().unwrap(),
                clock: 0,
                live_revision: 0,
            },
        )
        .unwrap();
    let approval = create_bound(&mut store, &domain, "session", 100, Some("task"));
    let subject: String = root
        .sql()
        .query_row(
            "SELECT subject_digest FROM approvals WHERE approval_id=?1",
            [&approval],
            |r| r.get(0),
        )
        .unwrap();
    root.sql().execute_batch("CREATE TRIGGER refuse_cancel_audit BEFORE INSERT ON trail WHEN NEW.type='approval_decision' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(
        store
            .ledger_transition(
                &domain,
                &TransitionRequest {
                    task_id: "task",
                    clock: 30,
                    actor: Actor::Core,
                    event: Event::Cancel {
                        reason: "stopped".into()
                    }
                }
            )
            .is_err()
    );
    assert_eq!(
        store.session_task(&domain, "task").unwrap().state,
        "running"
    );
    assert_eq!(root.states(&domain), vec!["pending"]);
    root.sql()
        .execute_batch("DROP TRIGGER refuse_cancel_audit")
        .unwrap();
    store
        .ledger_transition(
            &domain,
            &TransitionRequest {
                task_id: "task",
                clock: 30,
                actor: Actor::Core,
                event: Event::Cancel {
                    reason: "stopped".into(),
                },
            },
        )
        .unwrap();
    let inspected = store
        .inspect_ask_approval(
            &domain,
            &approval.parse().unwrap(),
            &subject.parse().unwrap(),
            30,
        )
        .unwrap();
    assert_eq!(inspected.status, Status::Cancelled);
    let rows = store.query_trail(&domain, &Query::default()).unwrap();
    assert_eq!(
        rows.records
            .iter()
            .filter(|row| row["type"] == "approval_decision"
                && row["payload"]["approval_id"] == approval)
            .count(),
        1
    );
    assert_eq!(
        store.session_task(&domain, "task").unwrap().state,
        "cancelling"
    );
}
