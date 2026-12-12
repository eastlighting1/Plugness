use plugness_core::{
    attempt_store::{FinishAttempt, Outcome},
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
            "plugness-attempt-end-{}-{}-{}",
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
        f.db().execute_batch("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task','fixture','running',1,1,'plugness'); INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'host-session','codex','fixture',10);").unwrap();
        f.db()
            .execute(
                "UPDATE attempts SET fingerprint=?1",
                [format!("sha256:{}", "a".repeat(64))],
            )
            .unwrap();
        f
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn db(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn request(outcome: Outcome, clock: i64) -> FinishAttempt<'static> {
        FinishAttempt {
            task_id: "task",
            attempt_id: "attempt",
            expected_session_id: "host-session",
            outcome,
            clock,
        }
    }
    fn counts(&self) -> (i64, i64) {
        self.db().query_row("SELECT (SELECT count(*) FROM attempts WHERE ended IS NOT NULL),(SELECT count(*) FROM trail)",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap()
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
                .starts_with("plugness-attempt-end-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn completion_and_audit_commit_once_and_replay_preserves_original_result() {
    let f = Fixture::new();
    let mut store = f.store();
    let result = store
        .finish_attempt(&f.domain, &Fixture::request(Outcome::Lost, 20), &[])
        .unwrap();
    assert!(result.applied());
    assert_eq!(result.ended(), 20);
    assert_eq!(result.outcome(), Outcome::Lost);
    assert_eq!(result.trail_seq(), Some(1));
    let repeated = store
        .finish_attempt(&f.domain, &Fixture::request(Outcome::Submitted, 30), &[])
        .unwrap();
    assert!(!repeated.applied());
    assert_eq!(repeated.ended(), 20);
    assert_eq!(repeated.outcome(), Outcome::Lost);
    assert_eq!(repeated.trail_seq(), None);
    assert_eq!(f.counts(), (1, 1));
    assert_eq!(store.verify_trail(&f.domain, 10, None).unwrap(), 1);
    assert_eq!(
        f.db()
            .query_row("SELECT state FROM tasks", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "running"
    );
    let payload: String = f
        .db()
        .query_row("SELECT payload FROM trail", [], |r| r.get(0))
        .unwrap();
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["event"], "attempt_end");
    assert_eq!(payload["outcome"], "lost");
}

#[test]
fn wrong_binding_and_time_leave_rows_and_trail_unchanged() {
    let f = Fixture::new();
    let mut store = f.store();
    for field in ["task", "attempt", "session"] {
        let mut r = Fixture::request(Outcome::Aborted, 20);
        match field {
            "task" => r.task_id = "other",
            "attempt" => r.attempt_id = "other",
            _ => r.expected_session_id = "other",
        };
        assert!(store.finish_attempt(&f.domain, &r, &[]).is_err());
    }
    assert!(
        store
            .finish_attempt(
                &"other".parse().unwrap(),
                &Fixture::request(Outcome::Lost, 20),
                &[]
            )
            .is_err()
    );
    assert!(
        store
            .finish_attempt(&f.domain, &Fixture::request(Outcome::Lost, 9), &[])
            .is_err()
    );
    assert_eq!(f.counts(), (0, 0));
}

#[test]
fn failed_audit_insert_rolls_back_completion_and_allows_retry() {
    let f = Fixture::new();
    let mut store = f.store();
    f.db().execute_batch("CREATE TRIGGER fail_audit BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(
        store
            .finish_attempt(&f.domain, &Fixture::request(Outcome::Aborted, 20), &[])
            .is_err()
    );
    assert_eq!(f.counts(), (0, 0));
    f.db().execute_batch("DROP TRIGGER fail_audit;").unwrap();
    assert!(
        store
            .finish_attempt(&f.domain, &Fixture::request(Outcome::Aborted, 21), &[])
            .unwrap()
            .applied()
    );
    assert_eq!(f.counts(), (1, 1));
}

#[test]
fn concurrent_completions_choose_one_outcome_and_one_audit() {
    let f = Fixture::new();
    let first = f.store();
    let second = f.store();
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let mut jobs = Vec::new();
        for (mut store, outcome) in [(first, Outcome::Lost), (second, Outcome::Aborted)] {
            let barrier = &barrier;
            let domain = &f.domain;
            jobs.push(scope.spawn(move || {
                barrier.wait();
                store
                    .finish_attempt(domain, &Fixture::request(outcome, 20), &[])
                    .unwrap()
            }));
        }
        jobs.into_iter()
            .map(|j| j.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(results.iter().filter(|r| r.applied()).count(), 1);
    assert_eq!(results[0].outcome(), results[1].outcome());
    assert_eq!(f.counts(), (1, 1));
}

#[test]
fn readonly_store_cannot_complete_an_attempt() {
    let f = Fixture::new();
    let mut store = Store::open_readonly(&f.root, &f.domain, Options::default()).unwrap();
    assert!(
        store
            .finish_attempt(&f.domain, &Fixture::request(Outcome::Lost, 20), &[])
            .is_err()
    );
    assert_eq!(f.counts(), (0, 0));
}

#[test]
fn audit_masks_known_fingerprint_value_before_storage() {
    let f = Fixture::new();
    let mut store = f.store();
    let secret = format!("sha256:{}", "a".repeat(64));
    let secrets = [plugness_ir::trail_mask::Secret {
        name: "fingerprint-secret".into(),
        value: secret.clone(),
    }];
    store
        .finish_attempt(
            &f.domain,
            &Fixture::request(Outcome::Submitted, 20),
            &secrets,
        )
        .unwrap();
    let payload: String = f
        .db()
        .query_row("SELECT payload FROM trail", [], |r| r.get(0))
        .unwrap();
    assert!(!payload.contains(&secret));
    assert!(payload.contains("fingerprint-secret"));
    assert_eq!(store.verify_trail(&f.domain, 10, None).unwrap(), 1);
}

#[test]
fn corrupt_fingerprint_and_invalid_masking_configuration_cannot_end_attempt() {
    let f = Fixture::new();
    let mut store = f.store();
    f.db()
        .execute(
            "UPDATE attempts SET fingerprint=?1",
            [format!("sha256:{}\0suffix", "a".repeat(64))],
        )
        .unwrap();
    assert!(matches!(
        store.finish_attempt(&f.domain, &Fixture::request(Outcome::Lost, 20), &[]),
        Err(plugness_core::attempt_store::Error::InvalidRow)
    ));
    assert_eq!(f.counts(), (0, 0));
    f.db()
        .execute(
            "UPDATE attempts SET fingerprint=?1",
            [format!("sha256:{}", "a".repeat(64))],
        )
        .unwrap();
    let invalid = [plugness_ir::trail_mask::Secret {
        name: String::new(),
        value: "secret".into(),
    }];
    assert!(matches!(
        store.finish_attempt(&f.domain, &Fixture::request(Outcome::Lost, 20), &invalid),
        Err(plugness_core::attempt_store::Error::Audit(_))
    ));
    assert_eq!(f.counts(), (0, 0));
}
