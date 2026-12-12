//! Session-facing Ledger operations. Each state change and its Trail are atomic.
use crate::{
    sqlite_store::{self, Store},
    trail_store,
};
use plugness_ir::trail_record::Event;
use plugness_types::{DomainId, Name, Sha256};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::json;

#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidInput,
    Rejected(&'static str),
    NotFound,
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sql(e)
    }
}
impl From<sqlite_store::Error> for Error {
    fn from(e: sqlite_store::Error) -> Self {
        Self::Store(e)
    }
}
pub(crate) fn id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
pub(crate) fn time(t: i64) -> bool {
    (0..=plugness_ir::canonical::MAX_SAFE_INTEGER).contains(&t)
}
#[derive(Clone, Debug)]
pub struct Task {
    pub id: String,
    pub blueprint: String,
    pub state: String,
    pub reason: Option<String>,
    pub contract_version: u64,
    pub attempt_count: u64,
    pub lease_owner: Option<String>,
    pub lease_expires: Option<i64>,
    pub not_before: i64,
    pub epoch: u64,
    pub updated: i64,
}
pub(crate) fn read(tx: &Transaction<'_>, domain: &DomainId, task: &str) -> Result<Task, Error> {
    tx.query_row("SELECT task_id,blueprint,state,reason,contract_version,attempt_count,lease_owner,lease_expires,not_before,epoch,updated FROM tasks WHERE domain=?1 AND task_id=?2",
        params![domain.as_str(),task], |r| Ok(Task{id:r.get(0)?,blueprint:r.get(1)?,state:r.get(2)?,reason:r.get(3)?,contract_version:r.get(4)?,attempt_count:r.get(5)?,lease_owner:r.get(6)?,lease_expires:r.get(7)?,not_before:r.get(8)?,epoch:r.get(9)?,updated:r.get(10)?}))
        .optional()?.ok_or(Error::NotFound)
}
#[allow(clippy::too_many_arguments)] // Explicit transition coordinates share the caller's transaction.
pub(crate) fn record(
    tx: &Transaction<'_>,
    domain: &DomainId,
    task: &str,
    from: &str,
    to: &str,
    reason: Option<&str>,
    trigger: &str,
    clock: i64,
) -> Result<(), Error> {
    trail_store::append_in(
        tx,
        domain,
        &Event {
            kind: "state_transition".into(),
            time: clock,
            session: None,
            task: Some(task.into()),
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: json!({"task":task,"from":from,"to":to,"reason":reason,"trigger":trigger,"actor":"plugness","attempt":null}),
        },
    )?;
    Ok(())
}
pub struct Claim<'a> {
    pub task_id: &'a str,
    pub owner: &'a str,
    pub lease_id: &'a str,
    pub clock: i64,
    pub lease_ms: i64,
    pub max_concurrent: u64,
    /// Result of the trusted Budget boundary, never deserialized from agent input.
    pub budget_open: bool,
}
pub struct StartAttempt<'a> {
    pub task_id: &'a str,
    pub owner: &'a str,
    pub attempt_id: &'a str,
    pub session_id: &'a str,
    pub host: &'a str,
    pub fingerprint: &'a Sha256,
    pub clock: i64,
    pub host_pid: Option<u32>,
}
/// A new Main start intent fences every earlier coordinator before its token
/// and host are created. The idempotent claim path never calls this twice.
pub(crate) fn advance_main_epoch_in(
    tx: &Transaction<'_>,
    domain: &DomainId,
    task: &str,
    clock: i64,
) -> Result<(), Error> {
    let (parent, old): (Option<String>, u64) = tx.query_row(
        "SELECT parent_task_id,epoch FROM tasks WHERE domain=?1 AND task_id=?2",
        params![domain.as_str(), task],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if parent.is_none() {
        let next = old
            .checked_add(1)
            .filter(|n| *n <= plugness_ir::canonical::MAX_SAFE_INTEGER as u64)
            .ok_or(Error::InvalidInput)?;
        tx.execute(
            "UPDATE tasks SET epoch=?3 WHERE domain=?1 AND task_id=?2",
            params![domain.as_str(), task, next],
        )?;
        trail_store::append_in(
            tx,
            domain,
            &Event {
                kind: "control".into(),
                time: clock,
                session: None,
                task: Some(task.into()),
                attempt: None,
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"operation":"epoch.bump","old":old,"epoch":next,"cause":"main_start"}),
            },
        )?;
    }
    Ok(())
}
impl Store {
    pub fn session_task(&mut self, domain: &DomainId, task: &str) -> Result<Task, Error> {
        self.check_domain(domain)?;
        if !id(task) {
            return Err(Error::InvalidInput);
        }
        let tx = self.connection.transaction()?;
        let result = read(&tx, domain, task)?;
        tx.commit()?;
        Ok(result)
    }
    /// Called only after snapshot/capability/probe validation. Repeats never reset state.
    pub fn create_session_task(
        &mut self,
        domain: &DomainId,
        task: &str,
        blueprint: &Name,
        clock: i64,
    ) -> Result<Task, Error> {
        self.check_domain(domain)?;
        if !id(task) || !time(clock) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,?2,?3,'queued',?4,?4,'plugness') ON CONFLICT(domain,task_id) DO NOTHING",params![domain.as_str(),task,blueprint.as_str(),clock])?;
        let found = read(&tx, domain, task)?;
        if found.blueprint != blueprint.as_str() {
            return Err(Error::Rejected("task_identity_mismatch"));
        }
        tx.commit()?;
        Ok(found)
    }
    pub fn claim_session_task(
        &mut self,
        domain: &DomainId,
        request: &Claim<'_>,
    ) -> Result<Task, Error> {
        self.claim_session_checked(domain, request, None)
    }
    pub fn claim_session_resume(
        &mut self,
        domain: &DomainId,
        request: &Claim<'_>,
        selection: &crate::session_resume::Selection,
    ) -> Result<Task, Error> {
        self.claim_session_checked(domain, request, Some(selection))
    }
    fn claim_session_checked(
        &mut self,
        domain: &DomainId,
        request: &Claim<'_>,
        selection: Option<&crate::session_resume::Selection>,
    ) -> Result<Task, Error> {
        self.check_domain(domain)?;
        if !id(request.task_id)
            || !id(request.owner)
            || !id(request.lease_id)
            || !time(request.clock)
            || request.lease_ms <= 0
            || request.max_concurrent == 0
        {
            return Err(Error::InvalidInput);
        }
        let expires = request
            .clock
            .checked_add(request.lease_ms)
            .filter(|t| time(*t))
            .ok_or(Error::InvalidInput)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let before = read(&tx, domain, request.task_id)?;
        if let Some(selection) = selection {
            if selection.domain() != domain
                || selection.task_id() != request.task_id
                || before.epoch != selection.epoch()
                || before.contract_version != selection.task_contract_version()
            {
                return Err(Error::Rejected("resume_conflict"));
            }
            let matches:u64=tx.query_row("SELECT COUNT(*) FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND session_id=?4 AND host=?5 AND contract_version=?6 AND fingerprint=?7 AND started=?8 AND (ended IS NULL OR outcome IN ('lost','aborted')) AND started=(SELECT MAX(started) FROM attempts WHERE domain=?1 AND task_id=?2 AND (ended IS NULL OR outcome IN ('lost','aborted')))",params![domain.as_str(),request.task_id,selection.attempt_id(),selection.session_id(),selection.host(),selection.contract_version(),format!("sha256:{}",selection.fingerprint().as_str()),selection.started()],|r|r.get(0))?;
            let same_latest:u64=tx.query_row("SELECT COUNT(*) FROM attempts WHERE domain=?1 AND task_id=?2 AND started=?3 AND (ended IS NULL OR outcome IN ('lost','aborted'))",params![domain.as_str(),request.task_id,selection.started()],|r|r.get(0))?;
            if matches != 1 || same_latest != 1 {
                return Err(Error::Rejected("resume_conflict"));
            }
        }
        if request.clock < before.updated {
            return Err(Error::Rejected("clock_regressed"));
        }
        if before.state == "claimed"
            && before.lease_owner.as_deref() == Some(request.owner)
            && before.lease_expires.is_some_and(|t| t > request.clock)
        {
            tx.commit()?;
            return Ok(before);
        }
        if before.state != "queued" || before.not_before > request.clock {
            return Err(Error::Rejected("claim_conflict"));
        }
        if !request.budget_open {
            return Err(Error::Rejected("budget_closed"));
        }
        let occupied:u64=tx.query_row("SELECT COUNT(*) FROM tasks WHERE domain=?1 AND state IN ('claimed','running','waiting','checking','reconcile','cancelling')",[domain.as_str()],|r|r.get(0))?;
        if occupied >= request.max_concurrent {
            return Err(Error::Rejected("concurrency_full"));
        }
        let changed=tx.execute("UPDATE tasks SET state='claimed',reason=NULL,lease_owner=?3,lease_expires=?4,attempt_count=attempt_count+1,updated=?5 WHERE domain=?1 AND task_id=?2 AND state='queued' AND not_before<=?5",params![domain.as_str(),request.task_id,request.owner,expires,request.clock])?;
        if changed != 1 {
            return Err(Error::Rejected("claim_conflict"));
        }
        tx.execute("INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![domain.as_str(),request.lease_id,request.task_id,request.owner,request.clock,request.lease_ms,expires])?;
        advance_main_epoch_in(&tx, domain, request.task_id, request.clock)?;
        record(
            &tx,
            domain,
            request.task_id,
            "queued",
            "claimed",
            None,
            "T01",
            request.clock,
        )?;
        let result = read(&tx, domain, request.task_id)?;
        tx.commit()?;
        crate::failpoints::hit("FP-DSC-CLAIMED")
            .map_err(|_| Error::Rejected("injected_claim_failure"))?;
        Ok(result)
    }
    /// Step 9: task remains claimed until the observed tool set is accepted at step 11.
    pub fn start_session_attempt(
        &mut self,
        domain: &DomainId,
        request: &StartAttempt<'_>,
    ) -> Result<(), Error> {
        self.check_domain(domain)?;
        if [
            request.task_id,
            request.owner,
            request.attempt_id,
            request.session_id,
        ]
        .iter()
        .any(|s| !id(s))
            || !matches!(request.host, "claude" | "codex")
            || !time(request.clock)
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let task = read(&tx, domain, request.task_id)?;
        if request.clock < task.updated {
            return Err(Error::Rejected("clock_regressed"));
        }
        if task.state != "claimed"
            || task.lease_owner.as_deref() != Some(request.owner)
            || task.lease_expires.is_none_or(|t| t <= request.clock)
        {
            return Err(Error::Rejected("lease_lost"));
        }
        tx.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,last_heartbeat,host_pid) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8,?9)",params![domain.as_str(),request.attempt_id,request.task_id,task.contract_version,request.session_id,request.host,format!("sha256:{}",request.fingerprint.as_str()),request.clock,request.host_pid])?;
        tx.commit()?;
        Ok(())
    }
    pub fn session_running(
        &mut self,
        domain: &DomainId,
        request: &StartAttempt<'_>,
        tools_matched: bool,
    ) -> Result<(), Error> {
        self.check_domain(domain)?;
        if !time(request.clock)
            || [
                request.task_id,
                request.owner,
                request.attempt_id,
                request.session_id,
            ]
            .iter()
            .any(|s| !id(s))
        {
            return Err(Error::InvalidInput);
        }
        if !tools_matched {
            return Err(Error::Rejected("tool_mismatch"));
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let task = read(&tx, domain, request.task_id)?;
        let bound:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND session_id=?4 AND ended IS NULL)",params![domain.as_str(),request.task_id,request.attempt_id,request.session_id],|r|r.get(0))?;
        if request.clock < task.updated {
            return Err(Error::Rejected("clock_regressed"));
        }
        if !bound
            || task.lease_owner.as_deref() != Some(request.owner)
            || task.lease_expires.is_none_or(|t| t <= request.clock)
        {
            return Err(Error::Rejected("lease_lost"));
        }
        if task.state == "running" {
            tx.commit()?;
            return Ok(());
        }
        if task.state != "claimed" {
            return Err(Error::Rejected("undefined_transition"));
        }
        tx.execute(
            "UPDATE tasks SET state='running',updated=?3 WHERE domain=?1 AND task_id=?2",
            params![domain.as_str(), request.task_id, request.clock],
        )?;
        record(
            &tx,
            domain,
            request.task_id,
            "claimed",
            "running",
            None,
            "T02",
            request.clock,
        )?;
        tx.commit()?;
        Ok(())
    }
    /// A host may fail binding after T02. Preserve T19's claimed-only meaning;
    /// use the existing Core T13 transition, fenced to this exact live attempt.
    pub fn fail_running_session_setup(&mut self,domain:&DomainId,task:&str,owner:&str,
        attempt:&str,session:&str,clock:i64)->Result<(),Error> {
        self.check_domain(domain)?;
        if !time(clock) || [task,owner,attempt,session].iter().any(|value|!id(value)) {return Err(Error::InvalidInput);}
        let tx=self.connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let before=read(&tx,domain,task)?;
        let bound:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND session_id=?4 AND ended IS NULL)",
            params![domain.as_str(),task,attempt,session],|row|row.get(0))?;
        if !bound || before.lease_owner.as_deref()!=Some(owner) {return Err(Error::Rejected("attempt_inactive"));}
        crate::ledger_transition::transition_in(&tx,domain,&crate::ledger_transition::TransitionRequest {
            task_id:task,clock,actor:crate::ledger_transition::Actor::Core,
            event:crate::ledger_transition::Event::FailRunning {reason:"setup_failed".into(),max_attempts:before.attempt_count},
        })?;
        tx.commit()?;Ok(())
    }
    pub fn fail_session_setup(
        &mut self,
        domain: &DomainId,
        task: &str,
        reason: &str,
        clock: i64,
    ) -> Result<(), Error> {
        self.check_domain(domain)?;
        if !time(clock)
            || !matches!(
                reason,
                "setup_failed"
                    | "handle_in_use"
                    | "host_start_failed"
                    | "tool_mismatch"
                    | "retries_exhausted"
                    | "resume_failed"
            )
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let before = read(&tx, domain, task)?;
        if before.state != "claimed" {
            return Err(Error::Rejected("undefined_transition"));
        }
        tx.execute("UPDATE tasks SET state='failed',reason=?3,updated=?4,lease_owner=NULL,lease_expires=NULL WHERE domain=?1 AND task_id=?2",params![domain.as_str(),task,reason,clock])?;
        tx.execute("UPDATE leases SET released=?3,release_reason=?4 WHERE domain=?1 AND task_id=?2 AND released IS NULL",params![domain.as_str(),task,clock,reason])?;
        tx.execute("UPDATE attempts SET ended=?3,outcome='aborted' WHERE domain=?1 AND task_id=?2 AND ended IS NULL",params![domain.as_str(),task,clock])?;
        record(
            &tx,
            domain,
            task,
            "claimed",
            "failed",
            Some(reason),
            "T19",
            clock,
        )?;
        tx.commit()?;
        Ok(())
    }
}
