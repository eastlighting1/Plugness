use plugness_core::{
    sqlite_store::{Options, PATH, Store},
    turn_count_store,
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
            "plugness-turn-count-{}-{}-{}",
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
        f.db().execute_batch("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task','main','running',0,0,'plugness'); INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,ended,outcome) VALUES('default','first','task',1,'session','codex','fixture',0,5,'lost'); INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','second','task',1,'session','codex','fixture',5);").unwrap();
        f
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn db(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn rows(&self) {
        self.db().execute_batch("INSERT INTO usage(domain,attempt_id,turn_no,task_id,session_id,started,day) VALUES('default','first',1,'task','session',1,0),('default','second',2,'task','session',6,0);").unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let path = self.root.canonicalize().unwrap();
        let base = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(path.parent(), Some(base.as_path()));
        assert!(
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("plugness-turn-count-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}
#[test]
fn task_count_survives_attempt_change_and_counts_incomplete_usage_readonly() {
    let f = Fixture::new();
    f.rows();
    let mut store = Store::open_readonly(&f.root, &f.domain, Options::default()).unwrap();
    assert_eq!(
        store
            .task_turn_count(&f.domain, "task", 6)
            .unwrap()
            .started(),
        2
    );
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM trail", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM usage WHERE cost_micro_usd IS NULL",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        2
    );
}
#[test]
fn ambiguous_or_corrupt_turn_history_is_not_a_usable_counter() {
    for fault in ["gap", "duplicate", "real", "future", "binding", "nul"] {
        let f = Fixture::new();
        f.rows();
        let sql = match fault {
            "gap" => "UPDATE usage SET turn_no=3 WHERE attempt_id='second'",
            "duplicate" => "UPDATE usage SET turn_no=1 WHERE attempt_id='second'",
            "real" => "UPDATE usage SET turn_no=2.5 WHERE attempt_id='second'",
            "future" => "UPDATE usage SET started=100 WHERE attempt_id='second'",
            "binding" => "UPDATE usage SET session_id='other' WHERE attempt_id='second'",
            _ => "UPDATE usage SET session_id='session'||char(0) WHERE attempt_id='second'",
        };
        f.db().execute(sql, []).unwrap();
        assert!(
            f.store().task_turn_count(&f.domain, "task", 10).is_err(),
            "accepted {fault}"
        );
    }
}
#[test]
fn empty_task_is_zero_but_missing_task_and_bad_identity_are_errors() {
    let f = Fixture::new();
    let mut store = f.store();
    assert_eq!(
        store
            .task_turn_count(&f.domain, "task", 10)
            .unwrap()
            .started(),
        0
    );
    assert!(matches!(
        store.task_turn_count(&f.domain, "missing", 10),
        Err(turn_count_store::Error::InvalidEvidence)
    ));
    assert!(store.task_turn_count(&f.domain, "task\0", 10).is_err());
    assert!(store.task_turn_count(&f.domain, "task", -1).is_err());
    assert!(
        store
            .task_turn_count(&"other".parse().unwrap(), "task", 10)
            .is_err()
    );
}
