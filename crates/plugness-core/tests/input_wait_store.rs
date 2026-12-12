//! Persisted input wait deadlines only; no host termination or current-config claim.
use plugness_core::{
    input_wait_store::InputWaitExpiry,
    sqlite_store::{Options, PATH, Store},
};
use plugness_types::DomainId;
use rusqlite::Connection;
use std::{fs, path::PathBuf};
struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new() -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-input-wait-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let f = Self {
            root,
            domain: "default".parse().unwrap(),
        };
        drop(f.store());
        f.db().execute_batch("INSERT INTO tasks(domain,task_id,blueprint,state,reason,created,updated,origin,epoch,lease_owner,lease_expires,waiting_deadline) VALUES('default','task','fixture','waiting','input',1,10,'plugness',3,'worker',20,60); INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'session','codex','fixture',1); INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES('default','lease','task','worker',1,19,20);").unwrap();
        f.db()
            .execute(
                "UPDATE attempts SET fingerprint=?1",
                [format!("sha256:{}", "a".repeat(64))],
            )
            .unwrap();
        f
    }
    fn db(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn request(clock: i64) -> InputWaitExpiry<'static> {
        InputWaitExpiry {
            task_id: "task",
            expected_epoch: 3,
            clock,
            applied_rev: 7,
        }
    }
    fn state(
        &self,
    ) -> (
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<i64>,
    ) {
        self.db()
            .query_row(
                "SELECT state,reason,waiting_deadline,lease_owner,lease_expires FROM tasks",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap()
    }
    fn audits(&self) -> i64 {
        self.db()
            .query_row("SELECT count(*) FROM trail", [], |r| r.get(0))
            .unwrap()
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
                .starts_with("plugness-input-wait-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}
#[test]
fn persisted_deadline_exact_boundary_expires_even_with_expired_lease() {
    let f = Fixture::new();
    let mut store = f.store();
    let before = f.state();
    let early = store
        .expire_input_wait(&f.domain, &Fixture::request(59), &[])
        .unwrap();
    assert!(!early.changed());
    assert_eq!(early.trail_seq(), None);
    assert_eq!(f.state(), before);
    assert_eq!(f.audits(), 0);
    let expired = store
        .expire_input_wait(&f.domain, &Fixture::request(60), &[])
        .unwrap();
    assert!(expired.changed());
    assert!(expired.trail_seq().is_some());
    assert_eq!(
        f.state(),
        (
            "failed".into(),
            Some("input_timeout".into()),
            None,
            None,
            None
        )
    );
    assert_eq!(
        f.db()
            .query_row("SELECT released,release_reason FROM leases", [], |r| Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?
            )))
            .unwrap(),
        (60, "input_timeout".into())
    );
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM attempts WHERE ended IS NULL AND outcome IS NULL",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    let again = store
        .expire_input_wait(&f.domain, &Fixture::request(61), &[])
        .unwrap();
    assert!(!again.changed());
    assert_eq!(again.trail_seq(), None);
    assert_eq!(f.audits(), 1);
}
#[test]
fn wrong_state_reason_or_epoch_never_mutates() {
    for change in [
        "state='running',reason=NULL,waiting_deadline=NULL",
        "reason='budget_exhausted'",
        "epoch=4",
        "state='failed',reason='budget_exhausted',waiting_deadline=NULL,lease_owner=NULL,lease_expires=NULL",
    ] {
        let f = Fixture::new();
        f.db()
            .execute(&format!("UPDATE tasks SET {change}"), [])
            .unwrap();
        let before = f.state();
        assert!(
            f.store()
                .expire_input_wait(&f.domain, &Fixture::request(60), &[])
                .is_err()
        );
        assert_eq!(f.state(), before);
        assert_eq!(f.audits(), 0);
    }
}
#[test]
fn malformed_deadline_or_lease_evidence_is_not_treated_as_timeout() {
    for fault in [
        "null-deadline",
        "negative-deadline",
        "fractional-deadline",
        "missing-lease",
        "different-expiry",
        "duplicate-lease",
        "wrong-owner",
    ] {
        let f = Fixture::new();
        let c = f.db();
        match fault {
            "null-deadline" => {
                c.execute("UPDATE tasks SET waiting_deadline=NULL", [])
                    .unwrap();
            }
            "negative-deadline" => {
                c.execute("UPDATE tasks SET waiting_deadline=-1", [])
                    .unwrap();
            }
            "fractional-deadline" => {
                c.execute("UPDATE tasks SET waiting_deadline=1.5", [])
                    .unwrap();
            }
            "missing-lease" => {
                c.execute("DELETE FROM leases", []).unwrap();
            }
            "different-expiry" => {
                c.execute("UPDATE leases SET expires=21", []).unwrap();
            }
            "duplicate-lease" => {
                c.execute("INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires,released,release_reason) SELECT domain,'other',task_id,owner,granted,lease_ms,expires,released,release_reason FROM leases",[]).unwrap();
            }
            _ => {
                c.execute("UPDATE leases SET owner='wrong'", []).unwrap();
            }
        }
        assert!(
            f.store()
                .expire_input_wait(&f.domain, &Fixture::request(60), &[])
                .is_err(),
            "accepted malformed {fault}"
        );
        assert_eq!(
            c.query_row("SELECT state FROM tasks", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "waiting"
        );
        assert_eq!(f.audits(), 0);
    }
}
#[test]
fn timeout_audit_failure_rolls_back_task_and_lease() {
    let f = Fixture::new();
    let before = f.state();
    f.db().execute_batch("CREATE TRIGGER refuse_expiry_audit BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(
        f.store()
            .expire_input_wait(&f.domain, &Fixture::request(60), &[])
            .is_err()
    );
    assert_eq!(f.state(), before);
    assert_eq!(f.audits(), 0);
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM leases WHERE released IS NULL",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}
#[test]
fn concurrent_timeout_commits_once_and_the_other_call_is_idempotent() {
    let f = Fixture::new();
    let mut first = f.store();
    let mut second = f.store();
    let barrier = std::sync::Barrier::new(2);
    let changed = std::thread::scope(|scope| {
        let worker = |store: &mut Store| {
            barrier.wait();
            store
                .expire_input_wait(&f.domain, &Fixture::request(60), &[])
                .unwrap()
                .changed()
        };
        let a = scope.spawn(move || worker(&mut first));
        let b = scope.spawn(move || worker(&mut second));
        usize::from(a.join().unwrap()) + usize::from(b.join().unwrap())
    });
    assert_eq!(changed, 1);
    assert_eq!(f.audits(), 1);
    assert_eq!(f.state().0, "failed");
}

impl Fixture {
    fn approval(&self, store: &mut Store, timeout_ms: u64, task_bound: bool) -> String {
        use plugness_core::{
            approval_store::CreateAsk,
            decision_record::{self, Context},
            trail_store::PayloadStorage,
        };
        use plugness_ir::{
            canonical,
            decision::{Decision, Level},
        };
        let input = serde_json::json!({"command":"echo fixture"});
        let digest = canonical::hash(&input).unwrap().parse().unwrap();
        let session: plugness_types::Name = "session".parse().unwrap();
        let context = Context {
            domain: self.domain.clone(),
            session: "session".into(),
            task: task_bound.then(|| "task".into()),
            attempt: task_bound.then(|| "attempt".into()),
            role: "main".into(),
            host: "codex".into(),
            phase: "approval_request".into(),
            tool: "Shell".into(),
            tool_input: input,
            snapshot_id: "a".repeat(64).parse().unwrap(),
            extension_results: serde_json::json!([]),
        };
        let decision = Decision {
            decision: Level::Ask,
            reason: "review".into(),
            rule_id: Some("fixture/review".into()),
            live_revision: 0,
            stages: vec![],
            time: 20,
        };
        let seq = decision_record::commit(store, &context, decision, &[], PayloadStorage::Full)
            .seq
            .unwrap();
        store
            .create_ask_approval(
                &self.domain,
                &CreateAsk {
                    decision_seq: seq,
                    session: &session,
                    tool: "Shell",
                    input_digest: &digest,
                    snapshot_id: &context.snapshot_id,
                    summary: "fixture",
                    clock: 20,
                    timeout_ms,
                },
                &[],
            )
            .unwrap()
            .approval_id
    }
    fn approval_status(&self, id: &str) -> String {
        self.db()
            .query_row(
                "SELECT status FROM approvals WHERE approval_id=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
    }
}
#[test]
fn task_pending_approvals_are_denied_atomically_by_cancel_or_their_own_timeout() {
    let f = Fixture::new();
    let mut store = f.store();
    let expired = f.approval(&mut store, 30, true);
    let active = f.approval(&mut store, 100, true);
    let unrelated = f.approval(&mut store, 100, false);
    let before = f.audits();
    store
        .expire_input_wait(&f.domain, &Fixture::request(60), &[])
        .unwrap();
    assert_eq!(f.approval_status(&expired), "timeout");
    assert_eq!(f.approval_status(&active), "cancelled");
    assert_eq!(f.approval_status(&unrelated), "pending");
    assert_eq!(f.audits(), before + 3);
}
#[test]
fn approval_audit_failure_rolls_back_timeout_and_all_approval_settlements() {
    let f = Fixture::new();
    let mut store = f.store();
    let first = f.approval(&mut store, 30, true);
    let second = f.approval(&mut store, 100, true);
    let before = f.audits();
    let before_state = f.state();
    // Fail after one approval decision has been inserted, exercising whole-batch rollback.
    f.db().execute_batch("CREATE TRIGGER refuse_second_settlement BEFORE INSERT ON trail WHEN NEW.type='approval_decision' AND EXISTS(SELECT 1 FROM trail WHERE type='approval_decision') BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(
        store
            .expire_input_wait(&f.domain, &Fixture::request(60), &[])
            .is_err()
    );
    assert_eq!(f.approval_status(&first), "pending");
    assert_eq!(f.approval_status(&second), "pending");
    assert_eq!(f.state(), before_state);
    assert_eq!(f.audits(), before);
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM leases WHERE released IS NULL",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}

#[test]
fn finished_attempt_allows_task_only_timeout_without_reclassifying_exit() {
    let f = Fixture::new();
    f.db()
        .execute("UPDATE attempts SET ended=5,outcome='lost'", [])
        .unwrap();
    f.store()
        .expire_input_wait(&f.domain, &Fixture::request(60), &[])
        .unwrap();
    let row: (Option<String>, Option<String>, String) = f
        .db()
        .query_row(
            "SELECT session,attempt,task FROM trail WHERE type='state_transition'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(row, (None, None, "task".into()));
    assert_eq!(
        f.db()
            .query_row("SELECT ended,outcome FROM attempts", [], |r| Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?
            )))
            .unwrap(),
        (5, "lost".into())
    );
}
#[test]
fn failed_task_with_unsettled_approval_is_not_reported_as_clean_repeat() {
    let f = Fixture::new();
    let mut store = f.store();
    store
        .expire_input_wait(&f.domain, &Fixture::request(60), &[])
        .unwrap();
    let pending = f.approval(&mut store, 100, true);
    let before = f.audits();
    assert!(
        store
            .expire_input_wait(&f.domain, &Fixture::request(61), &[])
            .is_err()
    );
    assert_eq!(f.approval_status(&pending), "pending");
    assert_eq!(f.audits(), before);
}
