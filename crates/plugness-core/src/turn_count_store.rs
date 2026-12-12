//! Task-wide recorded turn starts (RT-TRN-07). Not proof input reached a host.
use crate::sqlite_store::{self, Store};
use plugness_ir::canonical::MAX_SAFE_INTEGER;
use plugness_types::DomainId;
use rusqlite::{TransactionBehavior, params};

#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidInput,
    InvalidEvidence,
}
impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sql(value)
    }
}
pub struct TurnCount {
    started: u64,
}
impl TurnCount {
    pub fn started(&self) -> u64 {
        self.started
    }
}
fn id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
impl Store {
    /// Read every recorded start across attempts in one snapshot. Incomplete
    /// usage still counts; duplicate/gapped turn numbers do not become a count.
    pub fn task_turn_count(
        &mut self,
        domain: &DomainId,
        task: &str,
        clock: i64,
    ) -> Result<TurnCount, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let count = read_in(&tx, domain, task, clock)?;
        tx.commit()?;
        Ok(count)
    }
}
pub(crate) fn read_in(
    tx: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    task: &str,
    clock: i64,
) -> Result<TurnCount, Error> {
    if !id(task) || !(0..=MAX_SAFE_INTEGER).contains(&clock) {
        return Err(Error::InvalidInput);
    }
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2)",
        params![domain.as_str(), task],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(Error::InvalidEvidence);
    }
    let mut statement=tx.prepare("SELECT u.turn_no,coalesce(typeof(u.turn_no)='integer' AND u.turn_no BETWEEN 1 AND ?3 AND typeof(u.started)='integer' AND u.started BETWEEN 0 AND ?4 AND a.attempt_id IS NOT NULL AND a.task_id=u.task_id AND a.session_id=u.session_id AND typeof(a.started)='integer' AND a.started BETWEEN 0 AND u.started AND typeof(u.attempt_id)='text' AND length(u.attempt_id) BETWEEN 1 AND 128 AND instr(u.attempt_id,char(0))=0 AND u.attempt_id NOT GLOB '*[^A-Za-z0-9._:-]*' AND typeof(u.session_id)='text' AND length(u.session_id) BETWEEN 1 AND 128 AND instr(u.session_id,char(0))=0 AND u.session_id NOT GLOB '*[^A-Za-z0-9._:-]*',0) FROM usage u LEFT JOIN attempts a ON a.domain=u.domain AND a.attempt_id=u.attempt_id WHERE u.domain=?1 AND u.task_id=?2 ORDER BY u.turn_no")?;
    let mut rows = statement.query(params![domain.as_str(), task, MAX_SAFE_INTEGER, clock])?;
    let mut count = 0u64;
    while let Some(row) = rows.next()? {
        if !row.get::<_, bool>(1)? {
            return Err(Error::InvalidEvidence);
        }
        count = count
            .checked_add(1)
            .filter(|n| *n <= MAX_SAFE_INTEGER as u64)
            .ok_or(Error::InvalidEvidence)?;
        if row.get::<_, u64>(0)? != count {
            return Err(Error::InvalidEvidence);
        }
    }
    Ok(TurnCount { started: count })
}
