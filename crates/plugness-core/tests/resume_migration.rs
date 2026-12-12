use plugness_core::sqlite_store::{Options, PATH, Store};
use plugness_types::DomainId;
use rusqlite::{Connection, params};
use std::{fs, path::PathBuf};

struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn v1() -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-resume-migration-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        fs::create_dir(root.join(".plugness")).unwrap();
        plugness_platform::create_owned_directory(&root.join(".plugness/state")).unwrap();
        drop(plugness_platform::create_owned_file(&root.join(PATH)).unwrap());
        let f = Self {
            root,
            domain: "default".parse().unwrap(),
        };
        f.db()
            .execute_batch(include_str!("../migrations/0001.sql"))
            .unwrap();
        for domain in ["default", "other"] {
            for task in ["task", "second"] {
                f.db().execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,?2,'fixture','queued',0,0,'plugness')",params![domain,task]).unwrap();
            }
        }
        f
    }
    fn db(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn migrate(&self) -> Result<Store, plugness_core::sqlite_store::Error> {
        Store::open(&self.root, &self.domain, Options::default())
    }
    fn version(&self) -> i64 {
        self.db()
            .query_row(
                "SELECT value FROM schema_meta WHERE key='db_schema'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }
    fn attempt(&self, id: &str, ended: bool) -> rusqlite::Result<usize> {
        self.db().execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,ended,outcome) VALUES('default',?1,'task',1,'host-session','codex',?2,1,?3,?4)",params![id,format!("sha256:{}","a".repeat(64)),ended.then_some(2),ended.then_some("lost")])
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let root = self.root.canonicalize().unwrap();
        let temp = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(root.parent(), Some(temp.as_path()));
        assert!(
            root.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("plugness-resume-migration-")
        );
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn migrates_history_without_rewriting_rows_and_only_one_active_resume() {
    let f = Fixture::v1();
    f.attempt("old", true).unwrap();
    assert!(f.attempt("before", false).is_err());
    let store = f.migrate().unwrap();
    assert_eq!(store.schema_version(&f.domain).unwrap(), 6);
    assert!(f.db().prepare("SELECT policy_id FROM leases").is_ok());
    assert!(
        f.db()
            .prepare("SELECT tools,scope,budget FROM task_authority")
            .is_ok()
    );
    assert!(f.db().prepare("SELECT name FROM note_alerts").is_ok());
    f.attempt("resume", false).unwrap();
    assert!(f.attempt("duplicate", false).is_err());
    f.db()
        .execute(
            "UPDATE attempts SET ended=3,outcome='aborted' WHERE attempt_id='resume'",
            [],
        )
        .unwrap();
    f.attempt("again", false).unwrap();
    assert!(
        f.db()
            .execute(
                "UPDATE attempts SET ended=NULL,outcome=NULL WHERE attempt_id='old'",
                []
            )
            .is_err()
    );
    assert!(
        f.db()
            .execute(
                "UPDATE OR REPLACE attempts SET ended=NULL,outcome=NULL WHERE attempt_id='old'",
                []
            )
            .is_err()
    );
    assert!(f.db().execute("INSERT OR REPLACE INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','replacement','task',1,'host-session','codex','fixture',5)",[]).is_err());
    assert!(f.db().execute("INSERT OR REPLACE INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,ended,outcome) VALUES('default','old','task',1,'host-session','codex','fixture',5,6,'lost')",[]).is_err());
    assert_eq!(
        f.db()
            .query_row(
                "SELECT ended FROM attempts WHERE attempt_id='old'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        2
    );
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM attempts", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    drop(store);
    drop(f.migrate().unwrap());
    assert_eq!(f.version(), 6);
}

#[test]
fn readonly_old_schema_does_not_migrate() {
    let f = Fixture::v1();
    f.attempt("old", true).unwrap();
    let reader = Store::open_readonly(&f.root, &f.domain, Options::default()).unwrap();
    assert_eq!(reader.schema_version(&f.domain).unwrap(), 1);
    assert_eq!(f.version(), 1);
    assert!(f.attempt("resume", false).is_err());
}

#[test]
fn migration_failure_rolls_back_index_and_version_changes() {
    let f = Fixture::v1();
    f.attempt("old", true).unwrap();
    f.db().execute_batch("CREATE TRIGGER fail_version BEFORE UPDATE ON schema_meta BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(f.migrate().is_err());
    assert_eq!(f.version(), 1);
    assert!(f.attempt("resume", false).is_err());
    f.db().execute_batch("DROP TRIGGER fail_version;").unwrap();
    drop(f.migrate().unwrap());
    f.attempt("resume", false).unwrap();
}

#[test]
fn session_history_cannot_move_to_another_task_or_host() {
    let f = Fixture::v1();
    f.attempt("old", true).unwrap();
    drop(f.migrate().unwrap());
    let db = f.db();
    assert!(
        db.execute(
            "UPDATE attempts SET task_id='second' WHERE attempt_id='old'",
            []
        )
        .is_err()
    );
    assert!(
        db.execute(
            "UPDATE attempts SET session_id='new-id' WHERE attempt_id='old'",
            []
        )
        .is_err()
    );
    for (domain, task, host) in [
        ("default", "second", "codex"),
        ("default", "task", "claude"),
    ] {
        assert!(db.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES(?1,'invalid',?2,1,'host-session',?3,'fixture',3)",params![domain,task,host]).is_err());
    }
    f.attempt("resumed", false).unwrap();
    assert!(
        db.execute(
            "UPDATE attempts SET task_id='second' WHERE attempt_id='resumed'",
            []
        )
        .is_err()
    );
    assert!(
        db.execute(
            "UPDATE attempts SET host='claude' WHERE attempt_id='resumed'",
            []
        )
        .is_err()
    );
    assert!(db.execute("INSERT OR REPLACE INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','resumed','second',1,'host-session','codex','fixture',3)",[]).is_err());
    db.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('other','independent','second',1,'host-session','claude','fixture',3)",[]).unwrap();
}

#[test]
fn concurrent_migration_openers_observe_one_committed_schema() {
    let f = Fixture::v1();
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    drop(f.migrate().unwrap());
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
    });
    assert_eq!(f.version(), 6);
}

#[test]
fn current_version_does_not_hide_missing_history_guards() {
    let f = Fixture::v1();
    drop(f.migrate().unwrap());
    f.db()
        .execute_batch("DROP TRIGGER attempts_session_insert;")
        .unwrap();
    assert!(matches!(
        f.migrate(),
        Err(plugness_core::sqlite_store::Error::InvalidSchema)
    ));
    assert!(matches!(
        Store::open_readonly(&f.root, &f.domain, Options::default()),
        Err(plugness_core::sqlite_store::Error::InvalidSchema)
    ));
    assert_eq!(f.version(), 6);
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name='attempts_session_insert'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[test]
fn mixed_schema_versions_are_refused_without_silent_repair() {
    let f = Fixture::v1();
    f.db()
        .execute("UPDATE schema_meta SET value=2 WHERE key='db_schema'", [])
        .unwrap();
    assert!(matches!(
        f.migrate(),
        Err(plugness_core::sqlite_store::Error::InvalidSchema)
    ));
    assert_eq!(
        f.db()
            .query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "delete"
    );
    assert_eq!(
        f.db()
            .query_row(
                "SELECT value FROM schema_meta WHERE key='ledger_schema'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}
