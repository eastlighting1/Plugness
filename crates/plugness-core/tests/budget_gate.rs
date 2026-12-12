//! Transactional persistence fixtures, not host stop or turn authorization.
use plugness_core::{
    budget_gate_store::{BudgetGate, GateState},
    sqlite_store::{Options, PATH, Store},
};
use plugness_ir::{
    budget::Scope,
    budget_configuration::{Limits, OnExhausted},
};
use plugness_types::DomainId;
use rusqlite::Connection;
use std::{fs, path::PathBuf};
struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new(cost: i64) -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-budget-gate-{}-{}-{}",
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
        f.db().execute_batch("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin,epoch,lease_owner,lease_expires) VALUES('default','task','fixture','running',1,1,'plugness',3,'worker',1000); INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'session','codex','fixture',1); INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES('default','lease','task','worker',1,999,1000);").unwrap();
        f.db()
            .execute(
                "UPDATE attempts SET fingerprint=?1",
                [format!("sha256:{}", "a".repeat(64))],
            )
            .unwrap();
        f.db().execute("INSERT INTO usage(domain,attempt_id,turn_no,task_id,session_id,started,ended,cost_micro_usd,day) VALUES('default','attempt',1,'task','session',1,2,?1,0)",[cost]).unwrap();
        f
    }
    fn db(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn request(mode: OnExhausted) -> BudgetGate<'static> {
        BudgetGate {
            task_id: "task",
            attempt_id: "attempt",
            expected_session_id: "session",
            lease_owner: "worker",
            expected_epoch: 3,
            clock: 10,
            applied_rev: 4,
            limits: Limits {
                session: Some(100),
                task: Some(100),
                domain: None,
                day: None,
            },
            on_exhausted: mode,
            waiting_timeout_ms: 50,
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
                .starts_with("plugness-budget-gate-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}
#[test]
fn exact_cap_waits_keeps_lease_and_never_repeats_transition() {
    let f = Fixture::new(100);
    let mut store = f.store();
    let request = Fixture::request(OnExhausted::Waiting);
    let result = store.apply_budget_gate(&f.domain, &request, &[]).unwrap();
    assert!(result.changed());
    assert!(matches!(result.state(), GateState::Waiting));
    assert!(!result.check().proceed);
    assert_eq!(result.check().binding_scope, Some(Scope::Session));
    assert_eq!(result.waiting_deadline(), Some(60));
    assert!(result.trail_seq().is_some());
    assert_eq!(
        f.state(),
        (
            "waiting".into(),
            Some("budget_exhausted".into()),
            Some(60),
            Some("worker".into()),
            Some(1000)
        )
    );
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
    assert!(store.apply_budget_gate(&f.domain, &request, &[]).is_err());
    assert_eq!(f.audits(), 1);
    assert_eq!(f.state().2, Some(60));
}
#[test]
fn failed_exhaustion_releases_bound_lease_without_claiming_attempt_exit() {
    let f = Fixture::new(101);
    let mut store = f.store();
    let request = Fixture::request(OnExhausted::Failed);
    let result = store.apply_budget_gate(&f.domain, &request, &[]).unwrap();
    assert!(matches!(result.state(), GateState::Failed));
    assert_eq!(
        f.state(),
        (
            "failed".into(),
            Some("budget_exhausted".into()),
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
        (10, "budget_exhausted".into())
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
    assert!(store.apply_budget_gate(&f.domain, &request, &[]).is_err());
    assert_eq!(f.audits(), 1);
}

#[test]
fn persisted_gate_deadline_survives_reopen_and_expires_without_new_configuration() {
    use plugness_core::budget_wait_store::ExpireBudgetWait;
    let f = Fixture::new(100);
    let gate = f
        .store()
        .apply_budget_gate(&f.domain, &Fixture::request(OnExhausted::Waiting), &[])
        .unwrap();
    assert_eq!(gate.waiting_deadline(), Some(60));
    let mut store = f.store();
    let mut request = ExpireBudgetWait {
        task_id: "task",
        expected_epoch: 3,
        clock: 59,
        applied_rev: 4,
    };
    assert!(
        !store
            .expire_budget_wait(&f.domain, &request, &[])
            .unwrap()
            .changed()
    );
    assert_eq!(f.audits(), 1);
    assert_eq!(f.state().2, Some(60));
    request.clock = 60;
    let expired = store.expire_budget_wait(&f.domain, &request, &[]).unwrap();
    assert!(expired.changed());
    assert_eq!(f.audits(), 2);
    assert_eq!(
        f.state(),
        (
            "failed".into(),
            Some("budget_exhausted".into()),
            None,
            None,
            None
        )
    );
    assert!(
        !store
            .expire_budget_wait(&f.domain, &request, &[])
            .unwrap()
            .changed()
    );
    assert_eq!(f.audits(), 2);
    let payload: String = f
        .db()
        .query_row(
            "SELECT payload FROM trail ORDER BY seq DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["from"], "waiting");
    assert_eq!(payload["to"], "failed");
    assert_eq!(payload["reason"], "budget_exhausted");
}
#[test]
fn positive_headroom_is_only_observation_and_changes_nothing() {
    let f = Fixture::new(99);
    let before = f.state();
    let result = f
        .store()
        .apply_budget_gate(&f.domain, &Fixture::request(OnExhausted::Waiting), &[])
        .unwrap();
    assert!(!result.changed());
    assert!(matches!(result.state(), GateState::Running));
    assert!(result.check().proceed);
    assert_eq!(result.check().headroom, Some(1));
    assert_eq!(result.trail_seq(), None);
    assert_eq!(f.state(), before);
    assert_eq!(f.audits(), 0);
}
#[test]
fn stale_identity_epoch_and_lease_refuse_before_mutation() {
    for fault in [
        "epoch",
        "session",
        "owner",
        "expired",
        "future-cost",
        "deadline-overflow",
        "missing",
        "ambiguous",
        "contract",
    ] {
        let f = Fixture::new(100);
        let mut request = Fixture::request(OnExhausted::Waiting);
        match fault {
            "epoch" => request.expected_epoch = 2,
            "session" => request.expected_session_id = "other",
            "owner" => request.lease_owner = "other",
            "expired" => request.clock = 1000,
            "future-cost" => request.clock = 1,
            "deadline-overflow" => {
                let max = plugness_ir::canonical::MAX_SAFE_INTEGER;
                f.db()
                    .execute("UPDATE tasks SET lease_expires=?1", [max])
                    .unwrap();
                f.db()
                    .execute("UPDATE leases SET expires=?1", [max])
                    .unwrap();
                request.clock = max - 1;
            }
            "missing" => {
                f.db().execute("DELETE FROM leases", []).unwrap();
            }
            "ambiguous" => {
                f.db().execute("INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires,released,release_reason) SELECT domain,'other-lease',task_id,owner,granted,lease_ms,expires,released,release_reason FROM leases",[]).unwrap();
            }
            _ => {
                f.db()
                    .execute("UPDATE tasks SET contract_version=2", [])
                    .unwrap();
            }
        }
        let before = f.state();
        assert!(
            f.store()
                .apply_budget_gate(&f.domain, &request, &[])
                .is_err(),
            "accepted stale {fault}"
        );
        assert_eq!(f.state(), before);
        assert_eq!(f.audits(), 0);
    }
}
#[test]
fn audit_failure_rolls_back_task_and_lease_release() {
    for mode in [OnExhausted::Waiting, OnExhausted::Failed] {
        let f = Fixture::new(100);
        let before = f.state();
        f.db().execute_batch("CREATE TRIGGER refuse_budget_audit BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(
            f.store()
                .apply_budget_gate(&f.domain, &Fixture::request(mode), &[])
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
}

#[test]
fn concurrent_exhaustion_has_one_transition_and_one_audit() {
    let f = Fixture::new(100);
    let mut first = f.store();
    let mut second = f.store();
    let barrier = std::sync::Barrier::new(2);
    let wins = std::thread::scope(|scope| {
        let worker = |store: &mut Store| {
            barrier.wait();
            store
                .apply_budget_gate(&f.domain, &Fixture::request(OnExhausted::Waiting), &[])
                .is_ok()
        };
        let a = scope.spawn(move || worker(&mut first));
        let b = scope.spawn(move || worker(&mut second));
        usize::from(a.join().unwrap()) + usize::from(b.join().unwrap())
    });
    assert_eq!(wins, 1);
    assert_eq!(f.audits(), 1);
    assert_eq!(f.state().0, "waiting");
    assert_eq!(f.state().2, Some(60));
}
#[test]
fn incomplete_or_invalid_usage_never_mutates_task_or_lease() {
    for change in [
        "cost_micro_usd=NULL",
        "ended=NULL",
        "cost_micro_usd=-1",
        "attempt_id='missing'",
    ] {
        let f = Fixture::new(100);
        let before = f.state();
        f.db()
            .execute(&format!("UPDATE usage SET {change}"), [])
            .unwrap();
        assert!(
            f.store()
                .apply_budget_gate(&f.domain, &Fixture::request(OnExhausted::Failed), &[])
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
}
