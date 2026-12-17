//! Turn accounting with a pinned price basis recoverable from verified start evidence.
//! No prompt text, host coverage, authenticated database anchor or claim grant.
use crate::{
    sqlite_store::{self, Store},
    trail_store,
};
use plugness_ir::{
    budget::{self, ModelPrice, SelectedPrice, Tokens},
    canonical::{self, MAX_SAFE_INTEGER},
    trail_mask::{self, Secret},
    trail_record::Event,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::json;
use std::{collections::BTreeMap, sync::Mutex};

pub struct RecoverUsage<'a> {
    pub task_id: &'a str,
    pub attempt_id: &'a str,
    pub expected_session_id: &'a str,
    pub turn_no: u64,
}
pub struct StartUsage<'a> {
    pub task_id: &'a str,
    pub attempt_id: &'a str,
    pub expected_session_id: &'a str,
    pub turn_no: u64,
    pub clock: i64,
    pub model: &'a str,
    pub price_table_version: &'a str,
    pub pricing: &'a BTreeMap<String, ModelPrice>,
    pub input_bytes: u64,
    pub applied_rev: u64,
}
#[derive(Debug)]
pub enum Error {
    Gate(crate::budget_gate_store::Error),
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidInput,
    BindingMismatch,
    InactiveAttempt,
    AlreadyStarted,
    InvalidRow,
    Conflict,
    InvalidClock,
    Budget(budget::Error),
    Audit(&'static str),
}
/// Accounting/admission boundary only; other host and policy gates remain due.
pub enum BeginBudgetTurn {
    Started(Box<PendingUsage>),
    Exhausted(crate::budget_gate_store::GateResult),
}
impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sql(value)
    }
}
struct Finished {
    reported: Option<Tokens>,
    ended: i64,
}
/// Canonical database path + start audit binding is not protection against
/// privileged replacement of the database. No Clone/Debug/public constructor.
pub struct PendingUsage {
    database: String,
    domain: DomainId,
    task: String,
    attempt: String,
    session: String,
    turn: u64,
    started: i64,
    model: String,
    version: String,
    input_bytes: u64,
    revision: u64,
    price: SelectedPrice,
    audit_seq: u64,
    audit_hash: String,
    finished: Mutex<Option<Finished>>,
}
pub struct RecordedUsage {
    applied: bool,
    cost: u64,
    estimated: bool,
    trail_seq: Option<u64>,
}
impl RecordedUsage {
    pub fn applied(&self) -> bool {
        self.applied
    }
    pub fn cost_micro_usd(&self) -> u64 {
        self.cost
    }
    pub fn estimated(&self) -> bool {
        self.estimated
    }
    pub fn trail_seq(&self) -> Option<u64> {
        self.trail_seq
    }
}
fn id(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
fn text(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}
fn safe(n: u64) -> bool {
    n <= MAX_SAFE_INTEGER as u64
}
fn unsigned(value: &serde_json::Value) -> Result<u64, Error> {
    value.as_u64().filter(|n| safe(*n)).ok_or(Error::InvalidRow)
}
fn clock(n: i64) -> bool {
    (0..=MAX_SAFE_INTEGER).contains(&n)
}
fn token_counts(t: Tokens) -> bool {
    [t.input, t.output, t.cache_read, t.cache_write]
        .into_iter()
        .all(safe)
}
fn database(store: &Store) -> Result<String, Error> {
    // Store constructors canonicalize the project root before opening this
    // filename. Preserve that established identity; do not re-resolve a path
    // that might now name a replacement file. This is not an OS file-ID proof.
    store
        .connection
        .path()
        .map(str::to_owned)
        .ok_or(Error::BindingMismatch)
}
fn audit_seq(a: &serde_json::Value) -> Result<u64, Error> {
    a["seq"]
        .as_u64()
        .ok_or(Error::Audit("invalid audit sequence"))
}
struct Stored {
    task: String,
    session: String,
    model: Option<String>,
    version: Option<String>,
    started: i64,
    day: i64,
    revision: i64,
    ended: Option<i64>,
    input: Option<i64>,
    output: Option<i64>,
    read: Option<i64>,
    write: Option<i64>,
    cost: Option<i64>,
    estimated: i64,
    nul: bool,
}

fn read_usage(
    tx: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    attempt: &str,
    turn: u64,
) -> Result<Stored, Error> {
    tx.query_row("SELECT substr(task_id,1,129),substr(session_id,1,129),substr(model,1,257),substr(price_table_version,1,65),started,day,applied_rev,ended,tokens_input,tokens_output,tokens_cache_read,tokens_cache_write,cost_micro_usd,estimated,instr(task_id,char(0))>0 OR instr(session_id,char(0))>0 OR instr(coalesce(model,''),char(0))>0 OR instr(coalesce(price_table_version,''),char(0))>0 FROM usage WHERE domain=?1 AND attempt_id=?2 AND turn_no=?3",params![domain.as_str(),attempt,turn],|r|Ok(Stored{task:r.get(0)?,session:r.get(1)?,model:r.get(2)?,version:r.get(3)?,started:r.get(4)?,day:r.get(5)?,revision:r.get(6)?,ended:r.get(7)?,input:r.get(8)?,output:r.get(9)?,read:r.get(10)?,write:r.get(11)?,cost:r.get(12)?,estimated:r.get(13)?,nul:r.get(14)?})).optional()?.ok_or(Error::BindingMismatch)
}
type AttemptState = (String, String, i64, Option<i64>, Option<String>, bool);
impl Store {
    /// Gate evaluation and accounting start share one writer transaction. An
    /// incomplete Domain usage row conservatively blocks another start; no
    /// estimated-cost reservation or full host execution grant is introduced.
    pub fn begin_budget_turn(
        &mut self,
        domain: &DomainId,
        gate: &crate::budget_gate_store::BudgetGate<'_>,
        start: &StartUsage<'_>,
        secrets: &[Secret],
    ) -> Result<BeginBudgetTurn, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        self.settle_ended_turns(domain, start.task_id, start.clock);
        if gate.task_id != start.task_id
            || gate.attempt_id != start.attempt_id
            || gate.expected_session_id != start.expected_session_id
            || gate.clock != start.clock
            || gate.applied_rev != start.applied_rev
        {
            return Err(Error::BindingMismatch);
        }
        validate_start(start)?;
        let database = database(self)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result =
            crate::budget_gate_store::apply_in(&tx, domain, gate, secrets).map_err(Error::Gate)?;
        if !result.check().proceed {
            tx.commit()?;
            return Ok(BeginBudgetTurn::Exhausted(result));
        }
        let pending = start_in(&tx, database, domain, start, secrets)?;
        tx.commit()?;
        Ok(BeginBudgetTurn::Started(Box::new(pending)))
    }
    /// A killed process leaves its turn open. Such a turn gets the conservative
    /// estimate, or no later turn of the domain could pass its budget gate.
    /// A turn of another task keeps a minute, because its process may still be
    /// about to report it. A row without intact evidence stays as it is, and the
    /// totals refuse it.
    pub(crate) fn settle_ended_turns(&mut self, domain: &DomainId, task: &str, now: i64) {
        let rows = (|| -> rusqlite::Result<Vec<(String, String, String, u64)>> {
            let mut statement = self.connection.prepare("SELECT u.task_id,u.attempt_id,u.session_id,u.turn_no FROM usage u JOIN attempts a ON a.domain=u.domain AND a.attempt_id=u.attempt_id WHERE u.domain=?1 AND u.ended IS NULL AND a.ended IS NOT NULL AND (u.task_id=?2 OR a.ended<=?3-60000) LIMIT 256")?;
            statement
                .query_map(params![domain.as_str(), task, now], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })?
                .collect()
        })();
        for (task, attempt, session, turn_no) in rows.unwrap_or_default() {
            let request = RecoverUsage {
                task_id: &task,
                attempt_id: &attempt,
                expected_session_id: &session,
                turn_no,
            };
            if let Ok(pending) = self.recover_usage(domain, &request) {
                let _ = self.finish_usage(domain, &pending, None, now, &[]);
            }
        }
    }
    /// Recovers only incomplete rows with one intact, verified start record.
    /// This validates individual Trail hashes, not an external chain anchor.
    pub fn recover_usage(
        &mut self,
        domain: &DomainId,
        request: &RecoverUsage<'_>,
    ) -> Result<PendingUsage, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        if !id(request.task_id)
            || !id(request.attempt_id)
            || !id(request.expected_session_id)
            || request.turn_no == 0
            || !safe(request.turn_no)
        {
            return Err(Error::InvalidInput);
        }
        let database = database(self)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let row = read_usage(&tx, domain, request.attempt_id, request.turn_no)?;
        if row.nul
            || !clock(row.started)
            || !clock(row.revision)
            || row.day != row.started / 86_400_000
        {
            return Err(Error::InvalidRow);
        }
        if row.task != request.task_id || row.session != request.expected_session_id {
            return Err(Error::BindingMismatch);
        }
        if row.ended.is_some() {
            return Err(Error::Conflict);
        }
        if row.input.is_some()
            || row.output.is_some()
            || row.read.is_some()
            || row.write.is_some()
            || row.cost.is_some()
            || row.estimated != 0
        {
            return Err(Error::InvalidRow);
        }
        let model = row
            .model
            .filter(|v| text(v, 256))
            .ok_or(Error::InvalidRow)?;
        let version = row
            .version
            .filter(|v| text(v, 64))
            .ok_or(Error::InvalidRow)?;
        let identity:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND attempt_id=?2 AND task_id=?3 AND session_id=?4 AND typeof(started)='integer' AND started BETWEEN 0 AND ?5)",params![domain.as_str(),request.attempt_id,request.task_id,request.expected_session_id,row.started],|r|r.get(0))?;
        if !identity {
            return Err(Error::BindingMismatch);
        }
        // Do not filter by JSON event: redacted/malformed evidence must not be
        // hidden in favor of another usable record. Bound candidates and bytes.
        let candidates = {
            let mut statement = tx.prepare("SELECT seq,length(CAST(payload AS BLOB)) FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND session=?4 AND type='host_event' AND time=?5 ORDER BY seq LIMIT 257")?;
            statement
                .query_map(
                    params![
                        domain.as_str(),
                        request.task_id,
                        request.attempt_id,
                        request.expected_session_id,
                        row.started
                    ],
                    |r| Ok((r.get::<_, u64>(0)?, r.get::<_, Option<u64>>(1)?)),
                )?
                .collect::<Result<Vec<_>, _>>()?
        };
        if candidates.len() > 256 {
            return Err(Error::Conflict);
        }
        let mut selected = None;
        for (seq, len) in candidates {
            if len.is_none_or(|n| n > 65_536) {
                return Err(Error::InvalidRow);
            }
            let audit = trail_store::read_in(&tx, domain, seq)
                .map_err(Error::Store)?
                .ok_or(Error::BindingMismatch)?;
            let payload = audit["payload"].as_object().ok_or(Error::InvalidRow)?;
            let event = payload
                .get("event")
                .and_then(|v| v.as_str())
                .ok_or(Error::InvalidRow)?;
            if event.contains("[REDACTED:") {
                return Err(Error::InvalidRow);
            }
            if event != "usage_start" {
                continue;
            }
            let turn = payload
                .get("turn_no")
                .and_then(|v| v.as_u64())
                .filter(|n| *n > 0 && safe(*n))
                .ok_or(Error::InvalidRow)?;
            if turn != request.turn_no {
                continue;
            }
            if selected.is_some() {
                return Err(Error::Conflict);
            }
            let keys = [
                "event",
                "turn_no",
                "model",
                "price_table_version",
                "input_bytes",
                "price_basis_digest",
                "accounting_schema",
                "price_basis",
            ];
            if keys.iter().any(|k| !payload.contains_key(*k))
                || payload
                    .keys()
                    .any(|k| !keys.contains(&k.as_str()) && k != "clock_regressed")
                || payload
                    .get("clock_regressed")
                    .is_some_and(|v| v.as_bool() != Some(true))
                || audit["actor"] != "plugness"
                || audit["domain"] != domain.as_str()
                || audit["session"] != request.expected_session_id
                || audit["task"] != request.task_id
                || audit["attempt"] != request.attempt_id
                || audit["type"] != "host_event"
                || audit["time"].as_i64() != Some(row.started)
                || audit["live_revision"].as_i64() != Some(row.revision)
                || payload["model"] != model
                || payload["price_table_version"] != version
                || payload["accounting_schema"].as_u64() != Some(1)
            {
                return Err(Error::BindingMismatch);
            }
            let input_bytes = unsigned(&payload["input_bytes"])?;
            let basis = &payload["price_basis"];
            let fields = basis.as_object().ok_or(Error::InvalidRow)?;
            let names = [
                "input",
                "output",
                "cache_read",
                "cache_write",
                "max_output_tokens",
                "estimated",
            ];
            if fields.len() != names.len() || names.iter().any(|k| !fields.contains_key(*k)) {
                return Err(Error::InvalidRow);
            }
            let digest = canonical::hash(basis).map_err(|_| Error::InvalidRow)?;
            if payload["price_basis_digest"].as_str() != Some(digest.as_str()) {
                return Err(Error::BindingMismatch);
            }
            let max_output_tokens = if basis["max_output_tokens"].is_null() {
                None
            } else {
                Some(unsigned(&basis["max_output_tokens"])?)
            };
            if max_output_tokens.is_some_and(|n| !(1..=10_000_000).contains(&n)) {
                return Err(Error::InvalidRow);
            }
            let price = SelectedPrice {
                prices: budget::Prices {
                    input: unsigned(&basis["input"])?,
                    output: unsigned(&basis["output"])?,
                    cache_read: unsigned(&basis["cache_read"])?,
                    cache_write: unsigned(&basis["cache_write"])?,
                },
                max_output_tokens,
                estimated: basis["estimated"].as_bool().ok_or(Error::InvalidRow)?,
            };
            selected = Some((
                input_bytes,
                price,
                seq,
                audit["hash"].as_str().ok_or(Error::InvalidRow)?.to_owned(),
            ));
        }
        let (input_bytes, price, audit_seq, audit_hash) = selected.ok_or(Error::BindingMismatch)?;
        let pending = PendingUsage {
            database,
            domain: domain.clone(),
            task: row.task,
            attempt: request.attempt_id.into(),
            session: row.session,
            turn: request.turn_no,
            started: row.started,
            model,
            version,
            input_bytes,
            revision: row.revision as u64,
            price,
            audit_seq,
            audit_hash,
            finished: Mutex::new(None),
        };
        tx.commit()?;
        Ok(pending)
    }
    pub fn start_usage(
        &mut self,
        domain: &DomainId,
        request: &StartUsage<'_>,
        secrets: &[Secret],
    ) -> Result<PendingUsage, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        let database = database(self)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let pending = start_in(&tx, database, domain, request, secrets)?;
        tx.commit()?;
        Ok(pending)
    }
    /// The attempt may already have ended: this finalizes a turn captured while
    /// it was active, without claiming physical host termination or retry safety.
    pub fn finish_usage(
        &mut self,
        domain: &DomainId,
        pending: &PendingUsage,
        reported: Option<Tokens>,
        now: i64,
        secrets: &[Secret],
    ) -> Result<RecordedUsage, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        if domain != &pending.domain || database(self)? != pending.database {
            return Err(Error::BindingMismatch);
        }
        if !clock(now) || now < pending.started {
            return Err(Error::InvalidClock);
        }
        let usage = budget::usage(
            reported,
            pending.input_bytes,
            pending.price.max_output_tokens,
        )
        .map_err(Error::Budget)?;
        if !token_counts(usage.tokens) {
            return Err(Error::Budget(budget::Error::BudgetOverflow));
        }
        let cost = budget::cost(&usage.tokens, &pending.price.prices).map_err(Error::Budget)?;
        let estimated = usage.estimated || pending.price.estimated;
        let mut completed = pending.finished.lock().map_err(|_| Error::Conflict)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let audit = trail_store::read_in(&tx, domain, pending.audit_seq)
            .map_err(Error::Store)?
            .ok_or(Error::BindingMismatch)?;
        if audit["hash"].as_str() != Some(&pending.audit_hash) || audit["payload"].is_null() {
            return Err(Error::BindingMismatch);
        }
        let identity:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND attempt_id=?2 AND task_id=?3 AND session_id=?4)",params![domain.as_str(),pending.attempt,pending.task,pending.session],|r|r.get(0))?;
        if !identity {
            return Err(Error::BindingMismatch);
        }
        let row = read_usage(&tx, domain, &pending.attempt, pending.turn)?;
        if row.nul
            || row.task != pending.task
            || row.session != pending.session
            || row.model.as_deref() != Some(&pending.model)
            || row.version.as_deref() != Some(&pending.version)
            || row.started != pending.started
            || row.day != pending.started / 86_400_000
            || row.revision != pending.revision as i64
        {
            return Err(Error::BindingMismatch);
        }
        let t = usage.tokens;
        if let Some(ended) = row.ended {
            if !clock(ended)
                || ended < pending.started
                || row.input != Some(t.input as i64)
                || row.output != Some(t.output as i64)
                || row.read != Some(t.cache_read as i64)
                || row.write != Some(t.cache_write as i64)
                || row.cost != Some(cost as i64)
                || row.estimated != i64::from(estimated)
                || completed
                    .as_ref()
                    .is_none_or(|c| c.reported != reported || c.ended != ended)
            {
                return Err(Error::Conflict);
            }
            tx.commit()?;
            return Ok(RecordedUsage {
                applied: false,
                cost,
                estimated,
                trail_seq: None,
            });
        }
        if completed.is_some()
            || row.input.is_some()
            || row.output.is_some()
            || row.read.is_some()
            || row.write.is_some()
            || row.cost.is_some()
            || row.estimated != 0
        {
            return Err(Error::InvalidRow);
        }
        let count=tx.execute("UPDATE usage SET ended=?1,tokens_input=?2,tokens_output=?3,tokens_cache_read=?4,tokens_cache_write=?5,cost_micro_usd=?6,estimated=?7 WHERE domain=?8 AND attempt_id=?9 AND turn_no=?10 AND ended IS NULL AND cost_micro_usd IS NULL",params![now,t.input,t.output,t.cache_read,t.cache_write,cost,i64::from(estimated),domain.as_str(),pending.attempt,pending.turn])?;
        if count != 1 {
            return Err(Error::Conflict);
        }
        let payload = if reported.is_none() {
            json!({"turn":pending.turn,"estimated_micro_usd":cost,"estimated":true})
        } else {
            json!({"event":"usage_end","turn_no":pending.turn,"cost_micro_usd":cost,"estimated":estimated})
        };
        let event = Event {
            kind: if reported.is_none() {
                "usage_unknown"
            } else {
                "host_event"
            }
            .into(),
            time: now,
            session: Some(pending.session.clone()),
            task: Some(pending.task.clone()),
            attempt: Some(pending.attempt.clone()),
            actor: "plugness".into(),
            live_revision: pending.revision,
            payload: trail_mask::mask(&payload, secrets).map_err(Error::Audit)?,
        };
        let audit = trail_store::append_in(&tx, domain, &event).map_err(Error::Store)?;
        let seq = audit_seq(&audit)?;
        tx.commit()?;
        *completed = Some(Finished {
            reported,
            ended: now,
        });
        Ok(RecordedUsage {
            applied: true,
            cost,
            estimated,
            trail_seq: Some(seq),
        })
    }
}

fn start_in(
    tx: &rusqlite::Transaction<'_>,
    database: String,
    domain: &DomainId,
    request: &StartUsage<'_>,
    secrets: &[Secret],
) -> Result<PendingUsage, Error> {
    let price = validate_start(request)?;
    let attempt:Option<AttemptState>=tx.query_row(
            "SELECT substr(task_id,1,129),substr(session_id,1,129),started,ended,substr(outcome,1,129),instr(task_id,char(0))>0 OR instr(session_id,char(0))>0 OR instr(coalesce(outcome,''),char(0))>0 FROM attempts WHERE domain=?1 AND attempt_id=?2",
            params![domain.as_str(),request.attempt_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)),
        ).optional()?;
    let (task, session, started, ended, outcome, nul) = attempt.ok_or(Error::InactiveAttempt)?;
    if nul || !id(&task) || !id(&session) || !clock(started) {
        return Err(Error::InvalidRow);
    }
    if task != request.task_id || session != request.expected_session_id {
        return Err(Error::BindingMismatch);
    }
    if ended.is_some() || outcome.is_some() {
        return Err(Error::InactiveAttempt);
    }
    if request.clock < started {
        return Err(Error::InvalidClock);
    }
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM usage WHERE domain=?1 AND attempt_id=?2 AND turn_no=?3)",
        params![domain.as_str(), request.attempt_id, request.turn_no],
        |r| r.get(0),
    )?;
    if exists {
        return Err(Error::AlreadyStarted);
    }
    let (maximum,incomplete):(i64,bool)=tx.query_row(
            "SELECT coalesce(max(turn_no),0),coalesce(max(ended IS NULL OR cost_micro_usd IS NULL),0) FROM usage WHERE domain=?1 AND task_id=?2",
            params![domain.as_str(),request.task_id],|r|Ok((r.get(0)?,r.get(1)?)),
        )?;
    if !clock(maximum) || maximum == MAX_SAFE_INTEGER {
        return Err(Error::InvalidRow);
    }
    if incomplete || request.turn_no != maximum as u64 + 1 {
        return Err(Error::Conflict);
    }
    let day = request.clock / 86_400_000;
    tx.execute("INSERT INTO usage(domain,attempt_id,turn_no,task_id,session_id,started,model,price_table_version,day,applied_rev) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![domain.as_str(),request.attempt_id,request.turn_no,request.task_id,request.expected_session_id,request.clock,request.model,request.price_table_version,day,request.applied_rev])?;
    let price_basis = json!({"input":price.prices.input,"output":price.prices.output,"cache_read":price.prices.cache_read,"cache_write":price.prices.cache_write,"max_output_tokens":price.max_output_tokens,"estimated":price.estimated});
    let basis = canonical::hash(&price_basis).map_err(|_| Error::InvalidInput)?;
    let event=Event {kind:"host_event".into(),time:request.clock,session:Some(session.clone()),task:Some(task.clone()),attempt:Some(request.attempt_id.into()),actor:"plugness".into(),live_revision:request.applied_rev,
            payload:trail_mask::mask(&json!({"event":"usage_start","turn_no":request.turn_no,"model":request.model,"price_table_version":request.price_table_version,"input_bytes":request.input_bytes,"price_basis_digest":basis,"accounting_schema":1,"price_basis":price_basis}),secrets).map_err(Error::Audit)?};
    let audit = trail_store::append_in(tx, domain, &event).map_err(Error::Store)?;
    let pending = PendingUsage {
        database,
        domain: domain.clone(),
        task,
        attempt: request.attempt_id.into(),
        session,
        turn: request.turn_no,
        started: request.clock,
        model: request.model.into(),
        version: request.price_table_version.into(),
        input_bytes: request.input_bytes,
        revision: request.applied_rev,
        price,
        audit_seq: audit_seq(&audit)?,
        audit_hash: audit["hash"].as_str().ok_or(Error::InvalidRow)?.into(),
        finished: Mutex::new(None),
    };
    Ok(pending)
}

fn validate_start(request: &StartUsage<'_>) -> Result<SelectedPrice, Error> {
    if !id(request.task_id)
        || !id(request.attempt_id)
        || !id(request.expected_session_id)
        || request.turn_no == 0
        || !safe(request.turn_no)
        || !safe(request.input_bytes)
        || !safe(request.applied_rev)
        || !text(request.model, 256)
        || !text(request.price_table_version, 64)
    {
        return Err(Error::InvalidInput);
    }
    if !clock(request.clock) {
        return Err(Error::InvalidClock);
    }
    let price = budget::select_prices(request.pricing, request.model).map_err(Error::Budget)?;
    if ![
        price.prices.input,
        price.prices.output,
        price.prices.cache_read,
        price.prices.cache_write,
    ]
    .into_iter()
    .all(safe)
    {
        return Err(Error::Budget(budget::Error::BudgetOverflow));
    }
    Ok(price)
}
