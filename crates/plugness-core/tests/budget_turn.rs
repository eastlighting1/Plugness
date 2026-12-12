//! Atomic Budget/accounting boundary, not full host turn admission.
use plugness_core::{
    budget_gate_store::{BudgetGate, GateState},
    sqlite_store::{Options, PATH, Store},
    usage_store::{BeginBudgetTurn, StartUsage},
};
use plugness_ir::{
    budget::{ModelPrice, Prices, Tokens},
    budget_configuration::{Limits, OnExhausted},
};
use plugness_types::DomainId;
use rusqlite::Connection;
use std::{collections::BTreeMap, fs, path::PathBuf};
struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new(prior: Option<i64>) -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-budget-turn-{}-{}-{}",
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
        if let Some(cost) = prior {
            f.db().execute("INSERT INTO usage(domain,attempt_id,turn_no,task_id,session_id,started,ended,cost_micro_usd,day) VALUES('default','attempt',1,'task','session',1,2,?1,0)",[cost]).unwrap();
        }
        f
    }
    fn db(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn gate() -> BudgetGate<'static> {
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
                task: None,
                domain: None,
                day: None,
            },
            on_exhausted: OnExhausted::Waiting,
            waiting_timeout_ms: 50,
        }
    }
    fn counts(&self) -> (i64, i64) {
        self.db()
            .query_row(
                "SELECT (SELECT count(*) FROM usage),(SELECT count(*) FROM trail)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }
    fn state(&self) -> String {
        self.db()
            .query_row("SELECT state FROM tasks", [], |r| r.get(0))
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
                .starts_with("plugness-budget-turn-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}
fn prices() -> BTreeMap<String, ModelPrice> {
    BTreeMap::from([(
        "m".into(),
        ModelPrice {
            prices: Prices {
                input: 1_000_000,
                output: 1_000_000,
                cache_read: 1_000_000,
                cache_write: 1_000_000,
            },
            max_output_tokens: None,
        },
    )])
}
fn start(pricing: &BTreeMap<String, ModelPrice>, turn_no: u64) -> StartUsage<'_> {
    StartUsage {
        task_id: "task",
        attempt_id: "attempt",
        expected_session_id: "session",
        turn_no,
        clock: 10,
        model: "m",
        price_table_version: "v1",
        pricing,
        input_bytes: 2,
        applied_rev: 4,
    }
}
#[test]
fn exact_cap_commits_wait_without_starting_a_usage_row() {
    let f = Fixture::new(Some(100));
    let pricing = prices();
    let result = f
        .store()
        .begin_budget_turn(&f.domain, &Fixture::gate(), &start(&pricing, 2), &[])
        .unwrap();
    match result {
        BeginBudgetTurn::Exhausted(gate) => {
            assert!(gate.changed());
            assert!(matches!(gate.state(), GateState::Waiting));
            assert!(!gate.check().proceed);
        }
        BeginBudgetTurn::Started(_) => panic!("cap did not stop accounting start"),
    };
    assert_eq!(f.counts(), (1, 1));
    assert_eq!(f.state(), "waiting");
}
#[test]
fn positive_headroom_starts_then_reported_overshoot_blocks_the_next_turn() {
    let f = Fixture::new(Some(99));
    let pricing = prices();
    let mut store = f.store();
    let pending = match store
        .begin_budget_turn(&f.domain, &Fixture::gate(), &start(&pricing, 2), &[])
        .unwrap()
    {
        BeginBudgetTurn::Started(p) => p,
        _ => panic!("positive headroom unexpectedly exhausted"),
    };
    assert_eq!(f.counts(), (2, 1));
    assert_eq!(f.state(), "running");
    let recorded = store
        .finish_usage(
            &f.domain,
            &pending,
            Some(Tokens {
                input: 2,
                ..Default::default()
            }),
            11,
            &[],
        )
        .unwrap();
    assert_eq!(recorded.cost_micro_usd(), 2);
    let mut gate = Fixture::gate();
    gate.clock = 12;
    let mut request = start(&pricing, 3);
    request.clock = 12;
    assert!(matches!(
        store
            .begin_budget_turn(&f.domain, &gate, &request, &[])
            .unwrap(),
        BeginBudgetTurn::Exhausted(_)
    ));
    assert_eq!(f.counts(), (2, 3));
    assert_eq!(f.state(), "waiting");
}
#[test]
fn identity_time_revision_and_state_mismatches_never_half_start() {
    for fault in [
        "task", "attempt", "session", "clock", "revision", "epoch", "owner", "expired", "waiting",
        "failed",
    ] {
        let f = Fixture::new(None);
        let pricing = prices();
        let mut gate = Fixture::gate();
        let mut request = start(&pricing, 1);
        match fault {
            "task" => request.task_id = "other",
            "attempt" => request.attempt_id = "other",
            "session" => request.expected_session_id = "other",
            "clock" => request.clock = 11,
            "revision" => request.applied_rev = 5,
            "epoch" => gate.expected_epoch = 2,
            "owner" => gate.lease_owner = "other",
            "expired" => {
                gate.clock = 1000;
                request.clock = 1000;
            }
            "waiting" => {
                f.db()
                    .execute("UPDATE tasks SET state='waiting',reason='paused'", [])
                    .unwrap();
            }
            _ => {
                f.db().execute("UPDATE tasks SET state='failed',reason='budget_exhausted',lease_owner=NULL,lease_expires=NULL",[]).unwrap();
            }
        }
        let before = f.state();
        assert!(
            f.store()
                .begin_budget_turn(&f.domain, &gate, &request, &[])
                .is_err(),
            "accepted {fault}"
        );
        assert_eq!(f.counts(), (0, 0));
        assert_eq!(f.state(), before);
    }
}
#[test]
fn usage_audit_failure_and_start_validation_roll_back_the_whole_unit() {
    for bad_start in [false, true] {
        let f = Fixture::new(None);
        let pricing = prices();
        let mut request = start(&pricing, 1);
        if bad_start {
            request.turn_no = 2;
        } else {
            f.db().execute_batch("CREATE TRIGGER refuse_usage_start BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        }
        assert!(
            f.store()
                .begin_budget_turn(&f.domain, &Fixture::gate(), &request, &[])
                .is_err()
        );
        assert_eq!(f.counts(), (0, 0));
        assert_eq!(f.state(), "running");
    }
}
#[test]
fn concurrent_begin_has_exactly_one_incomplete_turn_and_start_audit() {
    let f = Fixture::new(None);
    let mut first = f.store();
    let mut second = f.store();
    let pricing = prices();
    let barrier = std::sync::Barrier::new(2);
    let wins = std::thread::scope(|scope| {
        let worker = |store: &mut Store| {
            barrier.wait();
            matches!(
                store.begin_budget_turn(&f.domain, &Fixture::gate(), &start(&pricing, 1), &[]),
                Ok(BeginBudgetTurn::Started(_))
            )
        };
        let a = scope.spawn(move || worker(&mut first));
        let b = scope.spawn(move || worker(&mut second));
        usize::from(a.join().unwrap()) + usize::from(b.join().unwrap())
    });
    assert_eq!(wins, 1);
    assert_eq!(f.counts(), (1, 1));
    assert_eq!(f.state(), "running");
}

#[test]
fn malformed_accounting_request_does_not_even_commit_exhaustion() {
    let f = Fixture::new(Some(100));
    let pricing = prices();
    let mut request = start(&pricing, 2);
    request.model = "";
    assert!(
        f.store()
            .begin_budget_turn(&f.domain, &Fixture::gate(), &request, &[])
            .is_err()
    );
    assert_eq!(f.counts(), (1, 0));
    assert_eq!(f.state(), "running");
}
