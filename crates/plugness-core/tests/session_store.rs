use plugness_core::{
    session_store::{Claim, StartAttempt},
    sqlite_store::{Options, Store},
};
use plugness_types::{DomainId, Name, Sha256};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Barrier,
        atomic::{AtomicU64, Ordering},
    },
};
struct Fixture {
    root: PathBuf,
    parent: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&parent).unwrap();
        let parent = parent.canonicalize().unwrap();
        let root = parent.join(format!(
            "m2-session-store-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self { root, parent }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(self.root.parent(), Some(self.parent.as_path()));
        assert_eq!(self.root.canonicalize().unwrap(), self.root);
        fs::remove_dir_all(&self.root).unwrap();
    }
}
fn domain_id() -> DomainId {
    "default".parse().unwrap()
}
fn blueprint() -> Name {
    "worker".parse().unwrap()
}
#[test]
fn runtime_binding_failure_uses_owned_audited_t13_and_closes_attempt() {
    let fixture=Fixture::new();let domain=domain_id();
    let mut store=Store::open(&fixture.root,&domain,Options::default()).unwrap();
    store.create_session_task(&domain,"task",&blueprint(),0).unwrap();
    store.claim_session_task(&domain,&Claim {task_id:"task",owner:"worker",lease_id:"lease",clock:10,
        lease_ms:100,max_concurrent:1,budget_open:true}).unwrap();
    let hash:Sha256="a".repeat(64).parse().unwrap();
    let attempt=StartAttempt {task_id:"task",owner:"worker",attempt_id:"attempt",session_id:"session",
        host:"codex",fingerprint:&hash,clock:10,host_pid:None};
    store.start_session_attempt(&domain,&attempt).unwrap();store.session_running(&domain,&attempt,true).unwrap();
    assert!(store.fail_session_setup(&domain,"task","setup_failed",11).is_err());
    for (owner,attempt,session) in [("foreign","attempt","session"),("worker","other","session"),("worker","attempt","other")] {
        assert!(store.fail_running_session_setup(&domain,"task",owner,attempt,session,11).is_err());
    }
    let connection=rusqlite::Connection::open(fixture.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    connection.execute_batch("CREATE TRIGGER reject_binding_audit BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'injected'); END;").unwrap();
    assert!(store.fail_running_session_setup(&domain,"task","worker","attempt","session",11).is_err());
    assert_eq!(store.session_task(&domain,"task").unwrap().state,"running");
    connection.execute_batch("DROP TRIGGER reject_binding_audit").unwrap();
    store.fail_running_session_setup(&domain,"task","worker","attempt","session",11).unwrap();
    let task=store.session_task(&domain,"task").unwrap();
    assert_eq!(task.state,"failed");assert_eq!(task.reason.as_deref(),Some("setup_failed"));assert!(task.lease_owner.is_none());
    let state:(i64,String)=connection.query_row("SELECT ended,outcome FROM attempts WHERE attempt_id='attempt'",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_eq!(state,(11,"aborted".into()));
    let trigger:String=connection.query_row("SELECT json_extract(payload,'$.trigger') FROM trail WHERE type='state_transition' ORDER BY seq DESC LIMIT 1",[],|r|r.get(0)).unwrap();
    assert_eq!(trigger,"T13");
    assert!(store.fail_running_session_setup(&domain,"task","worker","attempt","session",12).is_err());
}
#[test]
fn headless_attach_is_atomic_idempotent_and_identity_bound() {
    use plugness_core::session_headless::Attach;
    let f = Fixture::new();
    let domain = domain_id();
    let mut store = Store::open(&f.root, &domain, Options::default()).unwrap();
    let blueprint = blueprint();
    let fp: Sha256 = "1".repeat(64).parse().unwrap();
    let request = Attach {
        task: "host-task",
        blueprint: &blueprint,
        session: "host-session",
        attempt: "a1",
        host: "claude",
        fingerprint: &fp,
        clock: 10,
        live_revision: 0,
    };
    let first = store.attach_headless(&domain, &request).unwrap();
    assert!(first.created);
    let retry = Attach {
        attempt: "a2",
        clock: 11,
        ..request
    };
    let found = store.attach_headless(&domain, &retry).unwrap();
    assert!(!found.created);
    assert_eq!(found.attempt, "a1");
    let task = store.session_task(&domain, "host-task").unwrap();
    assert_eq!(task.state, "running");
    assert_eq!(task.attempt_count, 1);
    assert!(task.lease_owner.is_none());
    assert!(
        store
            .attach_headless(
                &domain,
                &Attach {
                    task: "different",
                    ..retry
                }
            )
            .is_err()
    );
    let conn = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    let events: u64 = conn
        .query_row(
            "SELECT COUNT(*) FROM trail WHERE type='session_start'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(events, 1);
    conn.execute_batch("CREATE TRIGGER block_attach BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    let failed = Attach {
        task: "rolled-back",
        session: "s2",
        attempt: "a3",
        ..retry
    };
    assert!(store.attach_headless(&domain, &failed).is_err());
    assert!(store.session_task(&domain, "rolled-back").is_err());
}
#[test]
fn session_claim_is_single_winner_and_same_owner_retry_does_not_increment() {
    let f = Fixture::new();
    let domain = domain_id();
    let mut store = Store::open(&f.root, &domain, Options::default()).unwrap();
    store
        .create_session_task(&domain, "task", &blueprint(), 0)
        .unwrap();
    let barrier = Arc::new(Barrier::new(8));
    let threads = (0..8)
        .map(|n| {
            let root = f.root.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let domain = domain_id();
                let mut store = Store::open(&root, &domain, Options::default()).unwrap();
                let owner = format!("worker-{n}");
                let lease = format!("lease-{n}");
                barrier.wait();
                store
                    .claim_session_task(
                        &domain,
                        &Claim {
                            task_id: "task",
                            owner: &owner,
                            lease_id: &lease,
                            clock: 10,
                            lease_ms: 100,
                            max_concurrent: 1,
                            budget_open: true,
                        },
                    )
                    .ok()
                    .map(|_| owner)
            })
        })
        .collect::<Vec<_>>();
    let winners = threads
        .into_iter()
        .filter_map(|t| t.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(winners.len(), 1);
    let task = store
        .claim_session_task(
            &domain,
            &Claim {
                task_id: "task",
                owner: &winners[0],
                lease_id: "retry",
                clock: 20,
                lease_ms: 100,
                max_concurrent: 1,
                budget_open: true,
            },
        )
        .unwrap();
    assert_eq!(task.attempt_count, 1);
    assert_eq!(task.lease_expires, Some(110));
}
#[test]
fn attempt_starts_only_under_claim_and_running_requires_tools_and_valid_lease() {
    let f = Fixture::new();
    let domain = domain_id();
    let mut store = Store::open(&f.root, &domain, Options::default()).unwrap();
    store
        .create_session_task(&domain, "task", &blueprint(), 0)
        .unwrap();
    let hash: Sha256 = "a".repeat(64).parse().unwrap();
    let mut attempt = StartAttempt {
        task_id: "task",
        owner: "worker",
        attempt_id: "attempt",
        session_id: "session",
        host: "codex",
        fingerprint: &hash,
        clock: 10,
        host_pid: None,
    };
    assert!(store.start_session_attempt(&domain, &attempt).is_err());
    store
        .claim_session_task(
            &domain,
            &Claim {
                task_id: "task",
                owner: "worker",
                lease_id: "lease",
                clock: 10,
                lease_ms: 100,
                max_concurrent: 1,
                budget_open: true,
            },
        )
        .unwrap();
    store.start_session_attempt(&domain, &attempt).unwrap();
    assert!(store.session_running(&domain, &attempt, false).is_err());
    assert_eq!(
        store.session_task(&domain, "task").unwrap().state,
        "claimed"
    );
    store.session_running(&domain, &attempt, true).unwrap();
    store.session_running(&domain, &attempt, true).unwrap();
    assert_eq!(
        store.session_task(&domain, "task").unwrap().attempt_count,
        1
    );
    attempt.clock = 110;
    assert!(store.session_running(&domain, &attempt, true).is_err());
}
#[test]
fn trail_failure_rolls_back_claim_and_lease() {
    let f = Fixture::new();
    let domain = domain_id();
    let mut store = Store::open(&f.root, &domain, Options::default()).unwrap();
    store
        .create_session_task(&domain, "task", &blueprint(), 0)
        .unwrap();
    let raw = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    raw.execute_batch("CREATE TRIGGER reject_test_trail BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'injected audit failure'); END;").unwrap();
    assert!(
        store
            .claim_session_task(
                &domain,
                &Claim {
                    task_id: "task",
                    owner: "worker",
                    lease_id: "lease",
                    clock: 10,
                    lease_ms: 100,
                    max_concurrent: 1,
                    budget_open: true
                }
            )
            .is_err()
    );
    let task = store.session_task(&domain, "task").unwrap();
    assert_eq!(task.state, "queued");
    assert_eq!(task.attempt_count, 0);
    assert_eq!(
        raw.query_row("SELECT count(*) FROM leases", [], |r| r.get::<_, u64>(0))
            .unwrap(),
        0
    );
    drop(raw);
}
