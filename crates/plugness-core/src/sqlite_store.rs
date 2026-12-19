//! SQLite schema and connection boundary. Domain is mandatory on public calls.
//! Runtime transitions, retention and OS permission verification are separate.
use crate::apply_backup;
use plugness_types::DomainId;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{
    fs, io,
    path::Path,
    time::{Duration, Instant},
};
pub const PATH: &str = ".plugness/state/plugness.db";
const MIGRATION: &str = include_str!("../migrations/0001.sql");
const MIGRATION_2: &str = include_str!("../migrations/0002.sql");
const MIGRATION_3: &str = include_str!("../migrations/0003.sql");
const MIGRATION_4: &str = include_str!("../migrations/0004.sql");
const MIGRATION_5: &str = include_str!("../migrations/0005.sql");
const MIGRATION_6: &str = include_str!("../migrations/0006.sql");
#[derive(Clone, Copy)]
pub struct Options {
    pub busy_timeout: Duration,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            busy_timeout: Duration::from_millis(5000),
        }
    }
}
pub struct Store {
    pub(crate) connection: Connection,
    domain: DomainId,
}
#[derive(Debug)]
pub enum Error {
    Trail(&'static str),
    RecordLimit,
    Io(io::Error),
    Path(apply_backup::Error),
    Sql(rusqlite::Error),
    UnsafePath,
    SchemaTooNew,
    InvalidSchema,
    WrongDomain,
    InvalidTimeout,
}
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sql(error)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct Configuration {
    pub journal_mode: String,
    pub synchronous: i64,
    pub foreign_keys: bool,
    pub busy_timeout_ms: i64,
}
fn versions(connection: &Connection) -> Result<u8, Error> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='schema_meta')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        let tables: i64 = connection.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
            [],
            |row| row.get(0),
        )?;
        if tables != 0 {
            return Err(Error::InvalidSchema);
        }
        return Ok(0);
    }
    let mut found = Vec::new();
    for (key, max) in [("db_schema", 6), ("trail_schema", 1), ("ledger_schema", 2)] {
        let value: Option<i64> = connection
            .query_row(
                "SELECT value FROM schema_meta WHERE domain='*' AND key=?1",
                [key],
                |row| row.get(0),
            )
            .optional()?;
        match value {
            Some(value) if value > max => return Err(Error::SchemaTooNew),
            Some(value) if value >= 1 => found.push(value),
            _ => return Err(Error::InvalidSchema),
        }
    }
    match found.as_slice() {
        [1, 1, 1] => Ok(1),
        [2, 1, 2] => {
            verify_schema_2(connection)?;
            Ok(2)
        }
        [version @ (3..=6), 1, 2] => {
            verify_schema_2(connection)?;
            let sql: String = connection.query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name='trail'",
                [],
                |r| r.get(0),
            )?;
            if !sql.contains("'artifact'") || !sql.contains("'index_build'") {
                return Err(Error::InvalidSchema);
            }
            if *version >= 4 {
                connection
                    .prepare("SELECT media_type FROM artifact_index LIMIT 0")
                    .map_err(|_| Error::InvalidSchema)?;
            }
            if *version >= 5 {
                for query in [
                    "SELECT policy_id FROM leases LIMIT 0",
                    "SELECT lease_token,lease_expires,acked_at FROM hub_queue LIMIT 0",
                    "SELECT body,brief FROM task_contracts LIMIT 0",
                    "SELECT hash FROM shared_notes LIMIT 0",
                    "SELECT tools,thread,budget,scope FROM task_authority LIMIT 0",
                    "SELECT name FROM note_alerts LIMIT 0",
                    "SELECT payload,delivered_attempt FROM hub_inputs LIMIT 0",
                ] {
                    connection
                        .prepare(query)
                        .map_err(|_| Error::InvalidSchema)?;
                }
            }
            if *version >= 6 {
                if !sql.contains("'alarm'") {
                    return Err(Error::InvalidSchema);
                }
                for query in [
                    "SELECT name,version,index_id FROM knowledge_versions LIMIT 0",
                    "SELECT session,version FROM knowledge_pins LIMIT 0",
                    "SELECT name,version FROM knowledge_current LIMIT 0",
                    "SELECT alarm,state,evaluated FROM watch_state LIMIT 0",
                    "SELECT alarm,time,payload,attempted FROM watch_notifications LIMIT 0",
                    "SELECT key,value FROM watch_bookkeeping LIMIT 0",
                    "SELECT session,flagged FROM input_shield_state LIMIT 0",
                ] {
                    connection
                        .prepare(query)
                        .map_err(|_| Error::InvalidSchema)?;
                }
            }
            Ok(*version as u8)
        }
        _ => Err(Error::InvalidSchema),
    }
}
fn compact_sql(sql: &str) -> String {
    sql.split_whitespace()
        .collect::<String>()
        .trim_end_matches(';')
        .to_ascii_lowercase()
}
fn verify_schema_2(connection: &Connection) -> Result<(), Error> {
    for (kind, name, start, end) in [
        (
            "index",
            "ux_attempts_session",
            "CREATE UNIQUE INDEX ux_attempts_session",
            ";",
        ),
        (
            "trigger",
            "attempts_session_insert",
            "CREATE TRIGGER attempts_session_insert",
            "\nEND;",
        ),
        (
            "trigger",
            "attempts_session_update",
            "CREATE TRIGGER attempts_session_update",
            "\nEND;",
        ),
    ] {
        let tail = MIGRATION_2.split_once(start).ok_or(Error::InvalidSchema)?.1;
        let expected = format!(
            "{start}{}{}",
            tail.split_once(end).ok_or(Error::InvalidSchema)?.0,
            end
        );
        let actual: Option<String> = connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type=?1 AND name=?2 AND tbl_name='attempts'",
                [kind, name],
                |r| r.get(0),
            )
            .optional()?;
        if actual.is_none_or(|sql| compact_sql(&sql) != compact_sql(&expected)) {
            return Err(Error::InvalidSchema);
        }
    }
    Ok(())
}
fn validate_migration_rows(connection: &Connection) -> Result<(), Error> {
    let inconsistent: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM attempts GROUP BY domain,session_id HAVING count(DISTINCT task_id)>1 OR count(DISTINCT host)>1 OR sum(ended IS NULL)>1) OR EXISTS(SELECT 1 FROM attempts WHERE domain IS NULL OR session_id IS NULL OR task_id IS NULL OR host NOT IN ('claude','codex') OR host IS NULL OR (ended IS NULL)!=(outcome IS NULL))",
        [], |r| r.get(0),
    )?;
    let foreign_key_violation = connection
        .prepare("PRAGMA foreign_key_check")?
        .query([])?
        .next()?
        .is_some();
    if inconsistent || foreign_key_violation {
        return Err(Error::InvalidSchema);
    }
    Ok(())
}
fn enable_wal(connection: &Connection, timeout: Duration) -> Result<(), Error> {
    // SQLite journal-mode transitions can return SQLITE_BUSY without invoking
    // the busy handler. Retry only that transient condition within one budget.
    let deadline = Instant::now() + timeout;
    loop {
        connection.busy_timeout(deadline.saturating_duration_since(Instant::now()))?;
        match connection.pragma_update(None, "journal_mode", "WAL") {
            Ok(()) => {
                connection.busy_timeout(timeout)?;
                return Ok(());
            }
            Err(error) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if error.sqlite_error_code() != Some(rusqlite::ErrorCode::DatabaseBusy)
                    || remaining.is_zero()
                {
                    return Err(Error::Sql(error));
                }
                std::thread::sleep(remaining.min(Duration::from_millis(5)));
            }
        }
    }
}
fn private_sqlite_file(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => plugness_platform::restrict_owned_sqlite_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match plugness_platform::create_owned_file(path) {
                Ok(file) => {
                    drop(file);
                    Ok(())
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    plugness_platform::restrict_owned_sqlite_file(path)
                }
                Err(e) => Err(e),
            }
        }
        Err(e) => Err(e),
    }
}
/// SQLite removes the WAL and SHM files when another process closes the last
/// connection. Such a file can vanish between any two calls here. Windows then
/// reports it as missing, access denied or shared. A file that stays unsafe is
/// still refused when the time is over.
fn sidecar(path: &Path, timeout: Duration, mut action: impl FnMut(&Path) -> io::Result<()>) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        let error = match action(path) {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        let transient = error.kind() == io::ErrorKind::NotFound
            || (cfg!(windows)
                && (error.kind() == io::ErrorKind::PermissionDenied
                    || matches!(error.raw_os_error(), Some(32 | 303))));
        if !transient || Instant::now() >= deadline {
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
impl Store {
    /// Isolated conformance fixture: the production schema and transaction APIs
    /// operate on a private in-memory database, never an operator's project.
    /// This provides state-machine observations, not crash-durability evidence.
    pub(crate) fn conformance_memory(domain:&DomainId)->Result<Self,Error>{
        let mut connection=Connection::open_in_memory()?;
        connection.pragma_update(None,"foreign_keys","ON")?;
        let tx=connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for migration in [MIGRATION,MIGRATION_2,MIGRATION_3,MIGRATION_4,MIGRATION_5,MIGRATION_6] {tx.execute_batch(migration)?;}
        if versions(&tx)?!=6{return Err(Error::InvalidSchema);}
        tx.commit()?;Ok(Self{connection,domain:domain.clone()})
    }
    /// Open an existing database for inspection without creating directories,
    /// initializing/migrating schema, or changing persistent journal settings.
    /// SQLite may access/create WAL shared-memory sidecars for a live WAL reader;
    /// this is read-only SQL access, not a guarantee of zero filesystem writes.
    /// Immutable mode is deliberately not used: committed live WAL data matters.
    pub fn open_readonly(root: &Path, domain: &DomainId, options: Options) -> Result<Self, Error> {
        if options.busy_timeout.as_millis() > i32::MAX as u128 {
            return Err(Error::InvalidTimeout);
        }
        let root = root.canonicalize().map_err(Error::Io)?;
        apply_backup::parents(&root, ".plugness/state", false).map_err(Error::Path)?;
        let path = root.join(PATH);
        let metadata = fs::symlink_metadata(&path).map_err(Error::Io)?;
        #[cfg(windows)]
        let redirected = {
            use std::os::windows::fs::MetadataExt;
            metadata.file_attributes() & 0x400 != 0
        };
        #[cfg(not(windows))]
        let redirected = metadata.file_type().is_symlink();
        if !metadata.is_file() || redirected {
            return Err(Error::UnsafePath);
        }
        let mut connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        connection.busy_timeout(options.busy_timeout)?;
        {
            let transaction = connection.transaction()?;
            if versions(&transaction)? == 0 {
                return Err(Error::InvalidSchema);
            }
            transaction.commit()?;
        }
        Ok(Self {
            connection,
            domain: domain.clone(),
        })
    }
    pub fn open(root: &Path, domain: &DomainId, options: Options) -> Result<Self, Error> {
        if options.busy_timeout.as_millis() > i32::MAX as u128 {
            return Err(Error::InvalidTimeout);
        }
        let root = root.canonicalize().map_err(Error::Io)?;
        crate::private_state::directory(&root, ".plugness/state").map_err(Error::Io)?;
        let path = root.join(PATH);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
            Ok(_) => return Err(Error::UnsafePath),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::Io(error)),
        }
        private_sqlite_file(&path).map_err(Error::Io)?;
        for suffix in ["-wal", "-shm"] {
            sidecar(&root.join(format!("{PATH}{suffix}")), options.busy_timeout, private_sqlite_file)
                .map_err(Error::Io)?;
        }
        let mut connection = Connection::open(&path)?;
        connection.busy_timeout(options.busy_timeout)?;
        // Refuse future/foreign schema before changing persistent DB settings.
        // Version rows and schema-2 objects must come from one snapshot: another
        // opener may commit the migration between independent autocommit reads.
        // End this read transaction before the journal-mode PRAGMA below.
        let schema_version = {
            let transaction = connection.transaction()?;
            let version = versions(&transaction)?;
            transaction.commit()?;
            version
        };
        enable_wal(&connection, options.busy_timeout)?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        for suffix in ["", "-wal", "-shm"] {
            let file = root.join(format!("{PATH}{suffix}"));
            sidecar(&file, options.busy_timeout, |file| match fs::symlink_metadata(file) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
                Ok(_) => plugness_platform::restrict_owned_sqlite_file(file),
            })
            .map_err(Error::Io)?;
        }
        // A current-schema opener is a reader until its actual operation writes.
        // Do not contend for SQLite's single writer merely to check migrations.
        // Older schemas still recheck under the migration write lock below.
        if schema_version != 6 {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if versions(&transaction)? == 0 {
                transaction.execute_batch(MIGRATION)?;
            }
            if versions(&transaction)? == 1 {
                validate_migration_rows(&transaction)?;
                transaction.execute_batch(MIGRATION_2)?;
            }
            if versions(&transaction)? == 2 {
                transaction.execute_batch(MIGRATION_3)?;
            }
            if versions(&transaction)? == 3 {
                transaction.execute_batch(MIGRATION_4)?;
            }
            if versions(&transaction)? == 4 {
                transaction.execute_batch(MIGRATION_5)?;
            }
            if versions(&transaction)? == 5 {
                transaction.execute_batch(MIGRATION_6)?;
            }
            if versions(&transaction)? != 6 {
                return Err(Error::InvalidSchema);
            }
            transaction.commit()?;
        }
        let store = Self {
            connection,
            domain: domain.clone(),
        };
        let configuration = store.configuration(domain)?;
        if configuration.journal_mode != "wal"
            || configuration.synchronous != 2
            || !configuration.foreign_keys
        {
            return Err(Error::InvalidSchema);
        }
        Ok(store)
    }
    pub(crate) fn check_domain(&self, domain: &DomainId) -> Result<(), Error> {
        if domain == &self.domain {
            Ok(())
        } else {
            Err(Error::WrongDomain)
        }
    }
    pub fn configuration(&self, domain: &DomainId) -> Result<Configuration, Error> {
        self.check_domain(domain)?;
        Ok(Configuration {
            journal_mode: self
                .connection
                .pragma_query_value(None, "journal_mode", |row| row.get(0))?,
            synchronous: self
                .connection
                .pragma_query_value(None, "synchronous", |row| row.get(0))?,
            foreign_keys: self
                .connection
                .pragma_query_value(None, "foreign_keys", |row| row.get(0))?,
            busy_timeout_ms: self
                .connection
                .pragma_query_value(None, "busy_timeout", |row| row.get(0))?,
        })
    }
    pub fn schema_version(&self, domain: &DomainId) -> Result<i64, Error> {
        self.check_domain(domain)?;
        self.connection
            .query_row(
                "SELECT value FROM schema_meta WHERE domain='*' AND key='db_schema'",
                [],
                |row| row.get(0),
            )
            .map_err(Error::Sql)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    #[test]
    fn concurrent_initial_open_returns_without_barrier_deadlock() {
        let root = Root::new();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(16));
        let handles = (0..16)
            .map(|_| {
                let path = root.0.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    let domain = "default".parse().unwrap();
                    Store::open(&path, &domain, Options::default())
                        .map(|store| store.schema_version(&domain).unwrap())
                })
            })
            .collect::<Vec<_>>();
        for handle in handles {
            assert_eq!(handle.join().unwrap().unwrap(), 6);
        }
    }
    #[test]
    fn migration_three_preserves_chain_bytes_and_allows_artifact_events() {
        let root = Root::new();
        let domain: DomainId = "default".parse().unwrap();
        crate::private_state::directory(&root.0.canonicalize().unwrap(), ".plugness/state")
            .unwrap();
        crate::private_state::new_file(&root.0.join(PATH)).unwrap();
        let connection = Connection::open(root.0.join(PATH)).unwrap();
        connection.execute_batch(MIGRATION).unwrap();
        connection.execute_batch(MIGRATION_2).unwrap();
        let mut old = Store {
            connection,
            domain: domain.clone(),
        };
        let event = plugness_ir::trail_record::Event {
            kind: "host_event".into(),
            time: 1,
            session: None,
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: serde_json::json!({"event":"before-migration"}),
        };
        let before = old.append_masked_event(&domain, &event).unwrap();
        drop(old);
        let mut current = Store::open(&root.0, &domain, Options::default()).unwrap();
        let hash: String = current
            .connection
            .query_row(
                "SELECT hash FROM trail WHERE domain='default' AND seq=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(before["hash"], hash);
        let mut artifact = event;
        artifact.kind = "artifact".into();
        artifact.time = 2;
        current.append_masked_event(&domain, &artifact).unwrap();
        assert_eq!(current.verify_trail(&domain, 10, None).unwrap(), 2);
        assert!(
            current
                .connection
                .execute("DELETE FROM trail WHERE domain='default'", [])
                .is_err()
        );
    }
    #[test]
    fn migration_six_preserves_schema_five_trail_and_accepts_alarm() {
        let root = Root::new();
        let domain: DomainId = "default".parse().unwrap();
        crate::private_state::directory(&root.0.canonicalize().unwrap(), ".plugness/state")
            .unwrap();
        crate::private_state::new_file(&root.0.join(PATH)).unwrap();
        let connection = Connection::open(root.0.join(PATH)).unwrap();
        for migration in [
            MIGRATION,
            MIGRATION_2,
            MIGRATION_3,
            MIGRATION_4,
            MIGRATION_5,
        ] {
            connection.execute_batch(migration).unwrap();
        }
        let mut old = Store {
            connection,
            domain: domain.clone(),
        };
        let mut event = plugness_ir::trail_record::Event {
            kind: "host_event".into(),
            time: 1,
            session: None,
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: serde_json::json!({"event":"before-m5"}),
        };
        let before = old.append_masked_event(&domain, &event).unwrap();
        drop(old);
        let mut current = Store::open(&root.0, &domain, Options::default()).unwrap();
        assert_eq!(current.schema_version(&domain).unwrap(), 6);
        let records = current
            .query_trail(&domain, &crate::trail_store::Query::default())
            .unwrap()
            .records;
        assert_eq!(records, vec![before]);
        event.kind = "alarm".into();
        event.time = 2;
        current.append_masked_event(&domain, &event).unwrap();
        assert_eq!(current.verify_trail(&domain, 10, None).unwrap(), 2);
        assert!(current.connection.execute("DELETE FROM trail", []).is_err());
    }
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-sqlite-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn readonly_missing_and_empty_database_never_initialize_storage() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        assert!(Store::open_readonly(&root.0, &domain, Options::default()).is_err());
        assert!(!root.0.join(".plugness").exists());
        fs::create_dir_all(root.0.join(".plugness/state")).unwrap();
        assert!(Store::open_readonly(&root.0, &domain, Options::default()).is_err());
        assert!(!root.0.join(PATH).exists());
        fs::write(root.0.join(PATH), []).unwrap();
        assert!(matches!(
            Store::open_readonly(&root.0, &domain, Options::default()),
            Err(Error::InvalidSchema)
        ));
        assert_eq!(fs::metadata(root.0.join(PATH)).unwrap().len(), 0);
    }
    #[test]
    fn readonly_foreign_schema_refusal_preserves_original_database_bytes() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        fs::create_dir_all(root.0.join(".plugness/state")).unwrap();
        let connection = Connection::open(root.0.join(PATH)).unwrap();
        connection
            .execute("CREATE TABLE unrelated(value TEXT)", [])
            .unwrap();
        connection
            .execute("INSERT INTO unrelated VALUES('preserved')", [])
            .unwrap();
        drop(connection);
        let before = fs::read(root.0.join(PATH)).unwrap();
        assert!(matches!(
            Store::open_readonly(&root.0, &domain, Options::default()),
            Err(Error::InvalidSchema)
        ));
        assert_eq!(fs::read(root.0.join(PATH)).unwrap(), before);
        assert!(!root.0.join(format!("{PATH}-wal")).exists());
        assert!(!root.0.join(format!("{PATH}-shm")).exists());
    }
    #[test]
    fn open_survives_another_connection_removing_the_sidecars() {
        let root = Root::new();
        let domain: DomainId = "default".parse().unwrap();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..60 {
                        drop(Store::open(&root.0, &domain, Options::default()).unwrap());
                    }
                });
            }
        });
    }
    #[test]
    fn readonly_observes_committed_live_wal_and_rejects_writes_and_newer_schema() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let mut writer = Store::open(&root.0, &domain, Options::default()).unwrap();
        writer
            .connection
            .pragma_update(None, "wal_autocheckpoint", 0)
            .unwrap();
        writer.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','committed','worker','queued',0,0,'plugness')", []).unwrap();
        let reader = Store::open_readonly(
            &root.0,
            &domain,
            Options {
                busy_timeout: Duration::from_millis(23),
            },
        )
        .unwrap();
        assert_eq!(reader.configuration(&domain).unwrap().busy_timeout_ms, 23);
        assert_eq!(reader.schema_version(&domain).unwrap(), 6);
        assert!(matches!(
            reader.schema_version(&"other".parse().unwrap()),
            Err(Error::WrongDomain)
        ));
        let count: i64 = reader
            .connection
            .query_row("SELECT count(*) FROM tasks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let write_error = reader
            .connection
            .execute("UPDATE schema_meta SET value=7", [])
            .unwrap_err();
        assert_eq!(
            write_error.sqlite_error_code(),
            Some(rusqlite::ErrorCode::ReadOnly)
        );
        let transaction = writer
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        transaction.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','uncommitted','worker','queued',0,0,'plugness')", []).unwrap();
        let count: i64 = reader
            .connection
            .query_row("SELECT count(*) FROM tasks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        transaction.commit().unwrap();
        let count: i64 = reader
            .connection
            .query_row("SELECT count(*) FROM tasks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
        writer
            .connection
            .execute("UPDATE schema_meta SET value=7 WHERE key='db_schema'", [])
            .unwrap();
        assert!(matches!(
            Store::open_readonly(&root.0, &domain, Options::default()),
            Err(Error::SchemaTooNew)
        ));
        assert_eq!(reader.schema_version(&domain).unwrap(), 7);
    }
    #[test]
    fn initializes_real_wal_database_and_reopens_without_reinitialization() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let store = Store::open(&root.0, &domain, Options::default()).unwrap();
        assert_eq!(
            store.configuration(&domain).unwrap(),
            Configuration {
                journal_mode: "wal".into(),
                synchronous: 2,
                foreign_keys: true,
                busy_timeout_ms: 5000
            }
        );
        assert_eq!(store.schema_version(&domain).unwrap(), 6);
        assert!(matches!(
            store.schema_version(&"other".parse().unwrap()),
            Err(Error::WrongDomain)
        ));
        let count: i64 = store
            .connection
            .query_row("SELECT count(*) FROM schema_meta", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 3);
        drop(store);
        let reopened = Store::open(&root.0, &domain, Options::default()).unwrap();
        assert_eq!(reopened.schema_version(&domain).unwrap(), 6);
    }
    #[test]
    fn rejects_newer_and_foreign_schema_without_overwriting_it() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let store = Store::open(&root.0, &domain, Options::default()).unwrap();
        store
            .connection
            .execute("UPDATE schema_meta SET value=7 WHERE key='db_schema'", [])
            .unwrap();
        drop(store);
        assert!(matches!(
            Store::open(&root.0, &domain, Options::default()),
            Err(Error::SchemaTooNew)
        ));
        let connection = Connection::open(root.0.join(PATH)).unwrap();
        let value: i64 = connection
            .query_row(
                "SELECT value FROM schema_meta WHERE key='db_schema'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(value, 7);
        let other = Root::new();
        crate::private_state::directory(&other.0.canonicalize().unwrap(), ".plugness/state")
            .unwrap();
        crate::private_state::new_file(&other.0.join(PATH)).unwrap();
        let connection = Connection::open(other.0.join(PATH)).unwrap();
        connection
            .execute("CREATE TABLE foreign_data (id INTEGER)", [])
            .unwrap();
        drop(connection);
        assert!(matches!(
            Store::open(&other.0, &domain, Options::default()),
            Err(Error::InvalidSchema)
        ));
    }
    #[test]
    fn dictionary_tables_domain_keys_foreign_keys_and_trail_guards_are_enforced() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let store = Store::open(&root.0, &domain, Options::default()).unwrap();
        for name in [
            "tasks",
            "attempts",
            "handles",
            "leases",
            "trail",
            "approvals",
            "hub_queue",
            "hub_dead",
            "result_cache",
            "artifact_index",
            "knowledge_fts",
            "usage",
            "metrics_buffer",
            "schema_meta",
        ] {
            let columns = store
                .connection
                .prepare(&format!("PRAGMA table_info({name})"))
                .unwrap()
                .query_map([], |row| {
                    Ok((row.get::<_, String>(1)?, row.get::<_, i64>(5)?))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert!(
                columns.iter().any(|(column, _)| column == "domain"),
                "{name}"
            );
            if name != "knowledge_fts" {
                assert!(
                    columns
                        .iter()
                        .any(|(column, pk)| column == "domain" && *pk == 1),
                    "{name}"
                );
            }
        }
        store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('a','same','worker','queued',0,0,'plugness'),('b','same','worker','queued',0,0,'plugness')",[]).unwrap();
        assert!(store.connection.execute("INSERT INTO tasks(domain,task_id,parent_task_id,blueprint,state,created,updated,origin) VALUES('c','child','same','worker','queued',0,0,'plugness')",[]).is_err());
        assert!(
            store
                .connection
                .execute("UPDATE tasks SET state='invalid'", [])
                .is_err()
        );
        store.connection.execute("INSERT INTO trail(domain,seq,type,time,actor,payload,payload_digest,prev_hash,hash) VALUES('a',1,'decision',0,'plugness','{}','digest','previous','hash')",[]).unwrap();
        for sql in [
            "DELETE FROM trail",
            "UPDATE trail SET hash='bad'",
            "UPDATE trail SET payload='changed'",
            "INSERT OR REPLACE INTO trail(domain,seq,type,time,actor,payload_digest,prev_hash,hash) VALUES('a',1,'decision',0,'plugness','bad','bad','bad')",
        ] {
            assert!(store.connection.execute(sql, []).is_err(), "{sql}");
        }
        store
            .connection
            .execute("UPDATE trail SET payload=NULL", [])
            .unwrap();
        let digest: String = store
            .connection
            .query_row(
                "SELECT payload_digest FROM trail WHERE domain='a' AND seq=1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(digest, "digest");
    }
    #[test]
    fn competing_writer_timeout_and_dropped_transaction_change_nothing() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let mut first = Store::open(&root.0, &domain, Options::default()).unwrap();
        let mut second = Store::open(
            &root.0,
            &domain,
            Options {
                busy_timeout: Duration::from_millis(5),
            },
        )
        .unwrap();
        let transaction = first
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        transaction.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','uncommitted','worker','queued',0,0,'plugness')",[]).unwrap();
        // Opening the already migrated WAL database must not acquire a writer
        // lock. Its readers see the committed snapshot while writes still obey
        // the configured busy deadline below.
        let opened_during_write = Store::open(
            &root.0,
            &domain,
            Options {
                busy_timeout: Duration::from_millis(5),
            },
        )
        .unwrap();
        let visible: i64 = opened_during_write
            .connection
            .query_row(
                "SELECT count(*) FROM tasks WHERE task_id='uncommitted'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(visible, 0);
        drop(opened_during_write);
        let error = second
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap_err();
        assert_eq!(
            error.sqlite_error_code(),
            Some(rusqlite::ErrorCode::DatabaseBusy)
        );
        drop(transaction);
        let count: i64 = second
            .connection
            .query_row(
                "SELECT count(*) FROM tasks WHERE domain='default'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        second
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap()
            .commit()
            .unwrap();
    }
}
