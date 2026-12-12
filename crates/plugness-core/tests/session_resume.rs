use plugness_core::session_resume::Error;
use plugness_core::sqlite_store::{Options, PATH, Store};
use plugness_types::DomainId;
use rusqlite::{Connection, params};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-resume-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let f = Self {
            root,
            domain: "default".parse().unwrap(),
        };
        drop(f.store());
        f
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn connection(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn task(&self, domain: &str, id: &str, state: &str) {
        self.connection().execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,?2,'fixture',?3,1,1,'plugness')", params![domain,id,state]).unwrap();
    }
    #[allow(clippy::too_many_arguments)]
    fn attempt(
        &self,
        domain: &str,
        task: &str,
        id: &str,
        session: &str,
        started: i64,
        outcome: Option<&str>,
    ) {
        self.connection().execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,ended,outcome) VALUES(?1,?2,?3,1,?4,'codex',?5,?6,?7,?8)", params![domain,id,task,session,format!("sha256:{}", "a".repeat(64)),started,outcome.map(|_|started+1),outcome]).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let path = self.root.canonicalize().unwrap();
        assert_eq!(path.parent(), Some(parent.as_path()));
        assert!(
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("plugness-resume-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn selects_latest_eligible_stored_session_without_host_latest_lookup() {
    let f = Fixture::new();
    f.task("default", "task", "queued");
    f.attempt("default", "task", "old", "host-old", 10, Some("lost"));
    f.attempt(
        "default",
        "task",
        "eligible",
        "host-exact:session",
        20,
        Some("aborted"),
    );
    f.attempt(
        "default",
        "task",
        "submitted",
        "host-most-recent",
        30,
        Some("submitted"),
    );
    let selected = f.store().select_session_resume(&f.domain, "task").unwrap();
    assert_eq!(selected.session_id(), "host-exact:session");
    assert_eq!(selected.attempt_id(), "eligible");
    assert_eq!(selected.task_id(), "task");
    let db = f.connection();
    assert_eq!(
        db.query_row("SELECT count(*) FROM attempts", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    assert_eq!(
        db.query_row("SELECT state FROM tasks", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "queued"
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM trail", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn invalid_latest_identity_and_ambiguous_time_never_fall_back() {
    let f = Fixture::new();
    f.task("default", "task", "queued");
    f.attempt("default", "task", "old", "old-session", 10, Some("lost"));
    f.attempt("default", "task", "new", "", 20, Some("lost"));
    assert!(f.store().select_session_resume(&f.domain, "task").is_err());
    f.attempt("default", "task", "tied", "another", 20, None);
    assert!(matches!(
        f.store().select_session_resume(&f.domain, "task"),
        Err(Error::AmbiguousLatest)
    ));
}

#[test]
fn refuses_missing_wrong_domain_nonqueued_and_submitted_only() {
    let f = Fixture::new();
    let mut store = f.store();
    assert!(store.select_session_resume(&f.domain, "absent").is_err());
    f.task("default", "claimed", "claimed");
    f.attempt("default", "claimed", "attempt", "s", 1, None);
    assert!(store.select_session_resume(&f.domain, "claimed").is_err());
    f.task("default", "empty", "queued");
    assert!(store.select_session_resume(&f.domain, "empty").is_err());
    f.task("default", "submitted", "queued");
    f.attempt(
        "default",
        "submitted",
        "submitted-attempt",
        "submitted-session",
        2,
        Some("submitted"),
    );
    assert!(store.select_session_resume(&f.domain, "submitted").is_err());
    f.task("other", "empty", "queued");
    f.attempt("other", "empty", "foreign", "foreign-session", 3, None);
    assert!(store.select_session_resume(&f.domain, "empty").is_err());
    assert!(
        store
            .select_session_resume(&"other".parse().unwrap(), "empty")
            .is_err()
    );
}

#[test]
fn readonly_connection_can_select_without_writing_or_claiming() {
    let f = Fixture::new();
    f.task("default", "task", "queued");
    f.attempt("default", "task", "attempt", "session", 1, None);
    let mut store = Store::open_readonly(&f.root, &f.domain, Options::default()).unwrap();
    assert_eq!(
        store
            .select_session_resume(&f.domain, "task")
            .unwrap()
            .session_id(),
        "session"
    );
    f.connection()
        .execute("UPDATE tasks SET state='claimed' WHERE task_id='task'", [])
        .unwrap();
    assert!(store.select_session_resume(&f.domain, "task").is_err());
}

#[test]
fn malformed_stored_values_are_not_normalized_into_valid_identity() {
    let f = Fixture::new();
    f.task("default", "task", "queued");
    f.attempt("default", "task", "attempt", "session", 1, None);
    let mut store = f.store();
    for value in [
        "session\0suffix".to_owned(),
        "x".repeat(129),
        "session/other".into(),
    ] {
        let malformed = Fixture::new();
        malformed.task("default", "task", "queued");
        malformed.attempt("default", "task", "attempt", &value, 1, None);
        assert!(matches!(
            malformed
                .store()
                .select_session_resume(&malformed.domain, "task"),
            Err(Error::InvalidRow)
        ));
    }
    f.connection()
        .execute(
            "UPDATE attempts SET fingerprint=?1",
            [format!("sha256:{}\0suffix", "a".repeat(64))],
        )
        .unwrap();
    assert!(matches!(
        store.select_session_resume(&f.domain, "task"),
        Err(Error::InvalidRow)
    ));
    assert!(matches!(
        store.select_session_resume(&f.domain, "../task"),
        Err(Error::InvalidTaskId)
    ));
    assert!(matches!(
        store.select_session_resume(&f.domain, "missing"),
        Err(Error::TaskNotFound)
    ));
}

#[test]
fn resume_claim_revalidates_selection_in_the_claim_transaction() {
    use plugness_core::session_store::Claim;
    for change in ["none", "epoch", "contract", "latest", "state"] {
        let f = Fixture::new();
        f.task("default", "task", "queued");
        f.attempt("default", "task", "old", "session", 10, Some("lost"));
        let mut store = f.store();
        let selection = store.select_session_resume(&f.domain, "task").unwrap();
        match change {
            "epoch" => {
                f.connection()
                    .execute("UPDATE tasks SET epoch=1", [])
                    .unwrap();
            }
            "contract" => {
                f.connection()
                    .execute("UPDATE tasks SET contract_version=2", [])
                    .unwrap();
            }
            "latest" => f.attempt("default", "task", "new", "new-session", 20, Some("lost")),
            "state" => {
                f.connection()
                    .execute("UPDATE tasks SET state='cancelled'", [])
                    .unwrap();
            }
            _ => (),
        }
        let result = store.claim_session_resume(
            &f.domain,
            &Claim {
                task_id: "task",
                owner: "resume",
                lease_id: "lease",
                clock: 100,
                lease_ms: 1000,
                max_concurrent: 1,
                budget_open: true,
            },
            &selection,
        );
        if change == "none" {
            assert_eq!(result.unwrap().attempt_count, 1);
        } else {
            assert!(result.is_err(), "{change}");
            assert_eq!(
                f.connection()
                    .query_row("SELECT COUNT(*) FROM leases", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
    }
}
