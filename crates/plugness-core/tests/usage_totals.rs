//! Actual SQLite aggregation fixtures; no host accounting or claim authorization.
use plugness_core::{
    sqlite_store::{Options, PATH, Store},
    usage_totals::Error,
};
use plugness_types::DomainId;
use rusqlite::{Connection, params};
use std::{fs, path::PathBuf};
struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new() -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-usage-{}-{}-{}",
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
        f
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn sql(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        domain: &str,
        task: &str,
        session: &str,
        attempt: &str,
        started: i64,
        cost: i64,
        estimated: i64,
    ) {
        let c = self.sql();
        c.execute("INSERT OR IGNORE INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,?2,'fixture','queued',0,0,'plugness')",params![domain,task]).unwrap();
        c.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,ended,outcome) VALUES(?1,?2,?3,1,?4,'codex',?5,?6,?6,'lost')",params![domain,attempt,task,session,format!("sha256:{}","a".repeat(64)),started]).unwrap();
        c.execute("INSERT INTO usage(domain,attempt_id,turn_no,task_id,session_id,started,ended,cost_micro_usd,estimated,day) VALUES(?1,?2,1,?3,?4,?5,?5,?6,?7,?8)",params![domain,attempt,task,session,started,cost,estimated,started/86_400_000]).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let p = self.root.canonicalize().unwrap();
        let parent = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(p.parent(), Some(parent.as_path()));
        assert!(
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("plugness-usage-")
        );
        fs::remove_dir_all(p).unwrap();
    }
}
#[test]
fn scopes_span_attempts_and_midnight_but_never_domains() {
    let f = Fixture::new();
    f.row("default", "task:1", "session:1", "a1", 86_399_999, 10, 0);
    f.row("default", "task:1", "session:1", "a2", 86_400_000, 20, 1);
    f.row("default", "task:1", "session:2", "a3", 86_400_001, 30, 0);
    f.row("default", "other", "other-session", "a4", 86_400_002, 40, 0);
    f.row("other", "task:1", "session:1", "a5", 86_400_000, 1000, 1);
    let mut store = f.store();
    let t = store
        .usage_totals(&f.domain, "task:1", "session:1", 86_400_000)
        .unwrap();
    assert_eq!(
        (
            t.session.micro_usd,
            t.task.micro_usd,
            t.domain.micro_usd,
            t.day.micro_usd,
            t.utc_day
        ),
        (30, 60, 100, 90, 1)
    );
    assert!(t.session.estimated && t.task.estimated && t.domain.estimated && t.day.estimated);
    let previous = store
        .usage_totals(&f.domain, "task:1", "session:1", 86_399_999)
        .unwrap();
    assert_eq!(previous.day.micro_usd, 10);
    assert!(!previous.day.estimated);
    let absent = store
        .usage_totals(&f.domain, "missing", "missing", 0)
        .unwrap();
    assert_eq!(absent.session.micro_usd, 0);
    assert_eq!(absent.task.micro_usd, 0);
    assert_eq!(absent.domain.micro_usd, 100);
}
#[test]
fn readonly_snapshot_has_no_mutation_and_validates_inputs() {
    let f = Fixture::new();
    let c = f.sql();
    let mut store = Store::open_readonly(&f.root, &f.domain, Options::default()).unwrap();
    let before: i64 = c
        .query_row("SELECT count(*) FROM trail", [], |r| r.get(0))
        .unwrap();
    let t = store
        .usage_totals(&f.domain, &"t".repeat(128), &"s".repeat(128), 0)
        .unwrap();
    assert_eq!(t.domain.micro_usd, 0);
    assert!(!t.domain.estimated);
    for (task, session, clock) in [("", "s", 0), ("t", "bad/", 0), ("t", "s", -1)] {
        assert!(matches!(
            store.usage_totals(&f.domain, task, session, clock),
            Err(Error::InvalidInput)
        ));
    }
    assert!(matches!(
        store.usage_totals(&f.domain, &"t".repeat(129), "s", 0),
        Err(Error::InvalidInput)
    ));
    assert!(
        store
            .usage_totals(&"other".parse().unwrap(), "t", "s", 0)
            .is_err()
    );
    let after: i64 = c
        .query_row("SELECT count(*) FROM trail", [], |r| r.get(0))
        .unwrap();
    assert_eq!(before, after);
}
#[test]
fn malformed_domain_rows_fail_closed_including_unrelated_task_costs() {
    for change in [
        "cost_micro_usd=NULL",
        "cost_micro_usd=-1",
        "cost_micro_usd=1.5",
        "cost_micro_usd='bad'",
        "ended=NULL",
        "ended=0,started=1",
        "day=1",
        "estimated=1.5",
        "task_id='forged'",
        "session_id='forged'",
        "attempt_id='absent'",
    ] {
        let f = Fixture::new();
        f.row("default", "other-task", "other-session", "a", 1, 10, 0);
        let c = f.sql();
        c.pragma_update(None, "ignore_check_constraints", true)
            .unwrap();
        c.execute(&format!("UPDATE usage SET {change}"), [])
            .unwrap();
        assert!(
            matches!(
                f.store().usage_totals(&f.domain, "wanted", "wanted", 0),
                Err(Error::InvalidRow)
            ),
            "corruption was not refused: {change}"
        );
    }
    let f = Fixture::new();
    f.row("other", "task", "session", "a", 1, 10, 0);
    f.sql()
        .execute("UPDATE usage SET cost_micro_usd=NULL", [])
        .unwrap();
    assert_eq!(
        f.store()
            .usage_totals(&f.domain, "task", "session", 0)
            .unwrap()
            .domain
            .micro_usd,
        0
    );
}
#[test]
fn sums_above_canonical_safe_integer_are_rejected() {
    let f = Fixture::new();
    let max = plugness_ir::canonical::MAX_SAFE_INTEGER;
    f.row("default", "task", "session", "a1", 1, max, 0);
    let t = f
        .store()
        .usage_totals(&f.domain, "task", "session", 1)
        .unwrap();
    assert_eq!(t.domain.micro_usd, max as u64);
    f.row("default", "task", "session", "a2", 2, 1, 0);
    assert!(matches!(
        f.store().usage_totals(&f.domain, "task", "session", 2),
        Err(Error::Overflow)
    ));
}
