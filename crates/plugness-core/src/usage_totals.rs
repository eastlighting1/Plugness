//! Domain-scoped recorded usage, not evidence that every host turn was captured.
//! A returned snapshot is not a reservation or authorization to claim/start.
use crate::sqlite_store::{self, Store};
use plugness_ir::canonical::MAX_SAFE_INTEGER;
use plugness_types::DomainId;
use rusqlite::{TransactionBehavior, params};

#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidInput,
    InvalidRow,
    Overflow,
}
impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sql(value)
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub micro_usd: u64,
    pub estimated: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Totals {
    pub session: Usage,
    pub task: Usage,
    pub domain: Usage,
    pub day: Usage,
    pub utc_day: i64,
}
fn id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
impl Usage {
    fn add(&mut self, cost: u64, estimated: bool) -> Result<(), Error> {
        self.micro_usd = self
            .micro_usd
            .checked_add(cost)
            .filter(|n| *n <= MAX_SAFE_INTEGER as u64)
            .ok_or(Error::Overflow)?;
        self.estimated |= estimated;
        Ok(())
    }
}
impl Store {
    /// All four totals share one read snapshot. Missing/incomplete costs and
    /// invalid ownership/day evidence anywhere in this Domain fail closed.
    /// Other Domains are excluded. Caller clock is UTC epoch milliseconds.
    pub fn usage_totals(
        &mut self,
        domain: &DomainId,
        task_id: &str,
        session_id: &str,
        clock: i64,
    ) -> Result<Totals, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        self.settle_ended_turns(domain, task_id, clock);
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let totals = read_in(&tx, domain, task_id, session_id, clock)?;
        tx.commit()?;
        Ok(totals)
    }
    /// Totals for a tool call that runs inside a host turn. That turn is still
    /// open and has no cost yet, so it is left out and marks the totals as
    /// estimated. The gate before the next turn counts it. Every other
    /// incomplete row still fails closed.
    pub fn usage_totals_during_turn(
        &mut self,
        domain: &DomainId,
        task_id: &str,
        session_id: &str,
        clock: i64,
    ) -> Result<Totals, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        self.settle_ended_turns(domain, task_id, clock);
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let totals = read(&tx, domain, task_id, session_id, clock, true)?;
        tx.commit()?;
        Ok(totals)
    }
}

pub(crate) fn read_in(
    tx: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    task_id: &str,
    session_id: &str,
    clock: i64,
) -> Result<Totals, Error> {
    read(tx, domain, task_id, session_id, clock, false)
}
fn read(
    tx: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    task_id: &str,
    session_id: &str,
    clock: i64,
    skip_open_turns: bool,
) -> Result<Totals, Error> {
    if !id(task_id) || !id(session_id) || !(0..=MAX_SAFE_INTEGER).contains(&clock) {
        return Err(Error::InvalidInput);
    }
    let utc_day = clock / 86_400_000;
    let mut totals = Totals {
        session: Usage::default(),
        task: Usage::default(),
        domain: Usage::default(),
        day: Usage::default(),
        utc_day,
    };
    // Validation produces a bounded boolean, not arbitrary stored text.
    // Stream rows and use checked Rust sums rather than SQLite SUM, which
    // may coerce corrupt REAL/TEXT values or overflow its signed accumulator.
    let mut statement = tx.prepare(
        "SELECT u.cost_micro_usd,u.estimated,u.session_id=?2,u.task_id=?3,u.day,
             coalesce(typeof(u.cost_micro_usd)='integer' AND u.cost_micro_usd BETWEEN 0 AND ?4
             AND typeof(u.estimated)='integer' AND u.estimated IN (0,1)
             AND typeof(u.started)='integer' AND u.started BETWEEN 0 AND ?4
             AND typeof(u.ended)='integer' AND u.ended BETWEEN u.started AND ?4
             AND typeof(u.day)='integer' AND u.day=u.started/86400000
             AND typeof(u.turn_no)='integer' AND u.turn_no BETWEEN 1 AND ?4
             AND a.attempt_id IS NOT NULL AND u.task_id=a.task_id AND u.session_id=a.session_id
             AND typeof(u.task_id)='text' AND length(u.task_id) BETWEEN 1 AND 128
             AND instr(u.task_id,char(0))=0 AND u.task_id NOT GLOB '*[^A-Za-z0-9._:-]*'
             AND typeof(u.session_id)='text' AND length(u.session_id) BETWEEN 1 AND 128
             AND instr(u.session_id,char(0))=0 AND u.session_id NOT GLOB '*[^A-Za-z0-9._:-]*'
             AND typeof(u.attempt_id)='text' AND length(u.attempt_id) BETWEEN 1 AND 128
             AND instr(u.attempt_id,char(0))=0 AND u.attempt_id NOT GLOB '*[^A-Za-z0-9._:-]*',0),
             u.ended IS NULL AND u.cost_micro_usd IS NULL AND (a.ended IS NULL OR a.ended>?5-60000)
             AND a.attempt_id IS NOT NULL AND u.task_id=a.task_id AND u.session_id=a.session_id
             FROM usage u LEFT JOIN attempts a ON a.domain=u.domain AND a.attempt_id=u.attempt_id
             WHERE u.domain=?1",
    )?;
    let mut rows = statement.query(params![
        domain.as_str(),
        session_id,
        task_id,
        MAX_SAFE_INTEGER,
        clock
    ])?;
    while let Some(row) = rows.next()? {
        // Another task may be in the middle of a turn. Its cost counts as soon as
        // that turn ends. An open turn of this task means a missing record.
        if (skip_open_turns || !row.get::<_, bool>(3)?) && row.get::<_, bool>(6)? {
            totals.domain.estimated = true;
            totals.session.estimated |= row.get::<_, bool>(2)?;
            totals.task.estimated |= row.get::<_, bool>(3)?;
            totals.day.estimated |= row.get::<_, i64>(4)? == utc_day;
            continue;
        }
        if !row.get::<_, bool>(5)? {
            return Err(Error::InvalidRow);
        }
        let cost = row.get::<_, i64>(0)? as u64;
        let estimated = row.get::<_, bool>(1)?;
        totals.domain.add(cost, estimated)?;
        if row.get::<_, bool>(2)? {
            totals.session.add(cost, estimated)?;
        }
        if row.get::<_, bool>(3)? {
            totals.task.add(cost, estimated)?;
        }
        if row.get::<_, i64>(4)? == utc_day {
            totals.day.add(cost, estimated)?;
        }
    }
    drop(rows);
    drop(statement);

    Ok(totals)
}
