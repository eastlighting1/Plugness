//! Trusted-core persistence at a between-turn boundary. Caller binds effective
//! configuration and host quiescence; passing this check grants no turn/claim.
//! Failed is task persistence only: driver cleanup and attempt end remain due.
use crate::{
    sqlite_store::{self, Store},
    trail_store, usage_totals,
};
use plugness_ir::{
    budget::{self, Balance, Check, FourScopes, Scope},
    budget_configuration::{Limits, OnExhausted},
    canonical::MAX_SAFE_INTEGER,
    trail_mask::{self, Secret},
    trail_record::Event,
};
use plugness_types::DomainId;
use rusqlite::{TransactionBehavior, params};
use serde_json::json;

pub struct BudgetGate<'a> {
    pub task_id: &'a str,
    pub attempt_id: &'a str,
    pub expected_session_id: &'a str,
    pub lease_owner: &'a str,
    pub expected_epoch: u64,
    pub clock: i64,
    pub applied_rev: u64,
    pub limits: Limits,
    pub on_exhausted: OnExhausted,
    pub waiting_timeout_ms: u64,
}
#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidInput,
    Conflict,
    InvalidLease,
    Totals(usage_totals::Error),
    Arithmetic(budget::Error),
    Audit(&'static str),
}
impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sql(value)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateState {
    Running,
    Waiting,
    Failed,
}
pub struct GateResult {
    state: GateState,
    check: Check,
    deadline: Option<i64>,
    seq: Option<u64>,
}
impl GateResult {
    pub fn changed(&self) -> bool {
        self.seq.is_some()
    }
    pub fn state(&self) -> GateState {
        self.state
    }
    pub fn check(&self) -> &Check {
        &self.check
    }
    pub fn waiting_deadline(&self) -> Option<i64> {
        self.deadline
    }
    pub fn trail_seq(&self) -> Option<u64> {
        self.seq
    }
}
fn id(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
impl Store {
    pub fn apply_budget_gate(
        &mut self,
        domain: &DomainId,
        request: &BudgetGate<'_>,
        secrets: &[Secret],
    ) -> Result<GateResult, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        self.settle_ended_turns(domain, request.task_id, request.clock);
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = apply_in(&tx, domain, request, secrets)?;
        tx.commit()?;
        Ok(result)
    }
}

pub(crate) fn apply_in(
    tx: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    request: &BudgetGate<'_>,
    secrets: &[Secret],
) -> Result<GateResult, Error> {
    if !id(request.task_id)
        || !id(request.attempt_id)
        || !id(request.expected_session_id)
        || !id(request.lease_owner)
        || request.expected_epoch > MAX_SAFE_INTEGER as u64
        || request.applied_rev > MAX_SAFE_INTEGER as u64
        || !(0..=MAX_SAFE_INTEGER).contains(&request.clock)
        || request.waiting_timeout_ms == 0
        || request.waiting_timeout_ms > 315_360_000_000
    {
        return Err(Error::InvalidInput);
    }
    // SQL predicates yield bounded evidence; never truncate arbitrary stored
    // IDs or coerce corrupt REAL timestamps to accepted integers.
    let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id WHERE t.domain=?1 AND t.task_id=?2 AND t.state='running' AND t.reason IS NULL AND t.waiting_deadline IS NULL AND typeof(t.epoch)='integer' AND t.epoch=?3 AND t.lease_owner=?4 AND typeof(t.lease_expires)='integer' AND t.lease_expires>?5 AND t.lease_expires<=?8 AND typeof(t.updated)='integer' AND t.updated BETWEEN 0 AND ?5 AND typeof(t.created)='integer' AND t.created BETWEEN 0 AND t.updated AND typeof(t.contract_version)='integer' AND t.contract_version BETWEEN 1 AND ?8 AND a.attempt_id=?6 AND a.session_id=?7 AND a.ended IS NULL AND a.outcome IS NULL AND typeof(a.started)='integer' AND a.started BETWEEN 0 AND ?5 AND typeof(a.contract_version)='integer' AND a.contract_version=t.contract_version)",params![domain.as_str(),request.task_id,request.expected_epoch,request.lease_owner,request.clock,request.attempt_id,request.expected_session_id,MAX_SAFE_INTEGER],|r|r.get(0))?;
    if !valid {
        return Err(Error::Conflict);
    }
    // Reject ambiguous active attempt identity, including another session.
    let attempts: i64 = tx.query_row(
        "SELECT count(*) FROM attempts WHERE domain=?1 AND task_id=?2 AND ended IS NULL",
        params![domain.as_str(), request.task_id],
        |r| r.get(0),
    )?;
    if attempts != 1 {
        return Err(Error::Conflict);
    }
    let (leases,valid_leases):(i64,i64)=tx.query_row("SELECT count(*),coalesce(sum(CASE WHEN owner=?3 AND typeof(granted)='integer' AND granted BETWEEN 0 AND ?4 AND typeof(lease_ms)='integer' AND lease_ms BETWEEN 1 AND ?5 AND typeof(expires)='integer' AND expires>?4 AND expires<=?5 AND expires=(SELECT lease_expires FROM tasks WHERE domain=?1 AND task_id=?2) AND release_reason IS NULL THEN 1 ELSE 0 END),0) FROM leases WHERE domain=?1 AND task_id=?2 AND released IS NULL",params![domain.as_str(),request.task_id,request.lease_owner,request.clock,MAX_SAFE_INTEGER],|r|Ok((r.get(0)?,r.get(1)?)))?;
    if leases != 1 || valid_leases != 1 {
        return Err(Error::InvalidLease);
    }
    let future:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM usage WHERE domain=?1 AND attempt_id=?2 AND (started>?3 OR ended>?3))",params![domain.as_str(),request.attempt_id,request.clock],|r|r.get(0))?;
    if future {
        return Err(Error::InvalidInput);
    }
    let totals = usage_totals::read_in(
        tx,
        domain,
        request.task_id,
        request.expected_session_id,
        request.clock,
    )
    .map_err(Error::Totals)?;
    let limits = request.limits;
    let scopes = FourScopes {
        session: Balance {
            limit: limits.session,
            used: totals.session.micro_usd,
        },
        task: Balance {
            limit: limits.task,
            used: totals.task.micro_usd,
        },
        domain: Balance {
            limit: limits.domain,
            used: totals.domain.micro_usd,
        },
        day: Balance {
            limit: limits.day,
            used: totals.day.micro_usd,
        },
    };
    let check = budget::check(&scopes).map_err(Error::Arithmetic)?;
    if check.proceed {
        return Ok(GateResult {
            state: GateState::Running,
            check,
            deadline: None,
            seq: None,
        });
    }
    let scope = check.binding_scope.ok_or(Error::InvalidInput)?;
    let balance = match scope {
        Scope::Session => scopes.session,
        Scope::Task => scopes.task,
        Scope::Domain => scopes.domain,
        Scope::Day => scopes.day,
    };
    let limit = balance.limit.ok_or(Error::InvalidInput)?;
    let overrun = balance.used.checked_sub(limit).ok_or(Error::InvalidInput)?;
    let (state, state_name, deadline) = match request.on_exhausted {
        OnExhausted::Waiting => {
            let deadline = (request.clock as u64)
                .checked_add(request.waiting_timeout_ms)
                .filter(|n| *n <= MAX_SAFE_INTEGER as u64)
                .ok_or(Error::InvalidInput)?;
            (GateState::Waiting, "waiting", Some(deadline as i64))
        }
        OnExhausted::Failed => (GateState::Failed, "failed", None),
    };
    let changed=tx.execute("UPDATE tasks SET state=?1,reason='budget_exhausted',waiting_deadline=?2,updated=?3,lease_owner=CASE WHEN ?1='failed' THEN NULL ELSE lease_owner END,lease_expires=CASE WHEN ?1='failed' THEN NULL ELSE lease_expires END WHERE domain=?4 AND task_id=?5 AND state='running' AND epoch=?6 AND lease_owner=?7 AND lease_expires>?3",params![state_name,deadline,request.clock,domain.as_str(),request.task_id,request.expected_epoch,request.lease_owner])?;
    if changed != 1 {
        return Err(Error::Conflict);
    }
    if state == GateState::Failed {
        let released=tx.execute("UPDATE leases SET released=?1,release_reason='budget_exhausted' WHERE domain=?2 AND task_id=?3 AND owner=?4 AND released IS NULL",params![request.clock,domain.as_str(),request.task_id,request.lease_owner])?;
        if released != 1 {
            return Err(Error::InvalidLease);
        }
    }
    let event=Event {kind:"state_transition".into(),time:request.clock,session:Some(request.expected_session_id.into()),task:Some(request.task_id.into()),attempt:Some(request.attempt_id.into()),actor:"plugness".into(),live_revision:request.applied_rev,payload:trail_mask::mask(&json!({"from":"running","to":state_name,"reason":"budget_exhausted","binding_scope":scope.as_str(),"used":balance.used,"limit":limit,"overrun":overrun}),secrets).map_err(Error::Audit)?};
    let audit = trail_store::append_in(tx, domain, &event).map_err(Error::Store)?;
    let seq = audit["seq"]
        .as_u64()
        .ok_or(Error::Audit("invalid sequence"))?;
    Ok(GateResult {
        state,
        check,
        deadline,
        seq: Some(seq),
    })
}
