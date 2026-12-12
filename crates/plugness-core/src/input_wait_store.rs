//! Stored input deadline expiry (RT-LDG-24/32), not host termination.
//! Pending approvals are cancelled/timed out through verified lifecycle rules;
//! automatic settlement never creates an operator denial or execution grant.
use crate::{
    sqlite_store::{self, Store},
    trail_store,
};
use plugness_ir::{
    canonical::MAX_SAFE_INTEGER,
    trail_mask::{self, Secret},
    trail_record::Event,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::json;

pub struct InputWaitExpiry<'a> {
    pub task_id: &'a str,
    pub expected_epoch: u64,
    pub clock: i64,
    pub applied_rev: u64,
}
#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidInput,
    Conflict,
    InvalidRow,
    InvalidLease,
    Approval(crate::approval_store::Error),
    TooManyApprovals,
    Audit(&'static str),
}
impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sql(value)
    }
}
pub struct WaitExpiration {
    seq: Option<u64>,
}
impl WaitExpiration {
    pub fn changed(&self) -> bool {
        self.seq.is_some()
    }
    pub fn trail_seq(&self) -> Option<u64> {
        self.seq
    }
}
fn id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
impl Store {
    /// Future deadlines and already-failed input tasks are no-ops. No deadline
    /// is recalculated from current configuration. Expired leases are allowed.
    pub fn expire_input_wait(
        &mut self,
        domain: &DomainId,
        request: &InputWaitExpiry<'_>,
        secrets: &[Secret],
    ) -> Result<WaitExpiration, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        if !id(request.task_id)
            || request.expected_epoch > MAX_SAFE_INTEGER as u64
            || request.applied_rev > MAX_SAFE_INTEGER as u64
            || !(0..=MAX_SAFE_INTEGER).contains(&request.clock)
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let task:Option<(bool,bool,bool,Option<i64>)>=tx.query_row("SELECT state='waiting',state='failed',coalesce(((state='waiting' AND reason='input') OR (state='failed' AND reason='input_timeout')) AND typeof(epoch)='integer' AND epoch=?3 AND typeof(created)='integer' AND created BETWEEN 0 AND ?4 AND typeof(updated)='integer' AND updated BETWEEN created AND ?4 AND typeof(contract_version)='integer' AND contract_version BETWEEN 1 AND ?5 AND ((state='waiting' AND typeof(waiting_deadline)='integer' AND waiting_deadline BETWEEN created AND ?5) OR (state='failed' AND waiting_deadline IS NULL AND lease_owner IS NULL AND lease_expires IS NULL)),0),waiting_deadline FROM tasks WHERE domain=?1 AND task_id=?2",params![domain.as_str(),request.task_id,request.expected_epoch,request.clock,MAX_SAFE_INTEGER],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
        let (waiting, failed, valid, deadline) = task.ok_or(Error::Conflict)?;
        if !valid {
            return Err(Error::Conflict);
        }
        if failed {
            let pending:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM approvals WHERE domain=?1 AND task_id=?2 AND status='pending')",params![domain.as_str(),request.task_id],|r|r.get(0))?;
            if pending {
                return Err(Error::Conflict);
            }
            let open:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM leases WHERE domain=?1 AND task_id=?2 AND released IS NULL)",params![domain.as_str(),request.task_id],|r|r.get(0))?;
            if open {
                return Err(Error::InvalidLease);
            }
            tx.commit()?;
            return Ok(WaitExpiration { seq: None });
        }
        if !waiting {
            return Err(Error::Conflict);
        }
        let deadline = deadline.ok_or(Error::InvalidRow)?;
        let (count,valid_count):(i64,i64)=tx.query_row("SELECT count(*),coalesce(sum(CASE WHEN typeof(l.granted)='integer' AND l.granted BETWEEN 0 AND ?3 AND typeof(l.lease_ms)='integer' AND l.lease_ms BETWEEN 1 AND ?4 AND typeof(l.expires)='integer' AND l.expires BETWEEN l.granted AND ?4 AND l.release_reason IS NULL AND typeof(t.lease_expires)='integer' AND l.expires=t.lease_expires AND l.owner=t.lease_owner AND typeof(l.owner)='text' AND length(l.owner) BETWEEN 1 AND 128 AND instr(l.owner,char(0))=0 AND l.owner NOT GLOB '*[^A-Za-z0-9._:-]*' THEN 1 ELSE 0 END),0) FROM leases l JOIN tasks t ON t.domain=l.domain AND t.task_id=l.task_id WHERE l.domain=?1 AND l.task_id=?2 AND l.released IS NULL",params![domain.as_str(),request.task_id,request.clock,MAX_SAFE_INTEGER],|r|Ok((r.get(0)?,r.get(1)?)))?;
        if count != 1 || valid_count != 1 {
            return Err(Error::InvalidLease);
        }
        let attempts = {
            let mut statement=tx.prepare("SELECT substr(a.attempt_id,1,129),substr(a.session_id,1,129),coalesce(typeof(a.attempt_id)='text' AND instr(a.attempt_id,char(0))=0 AND typeof(a.session_id)='text' AND instr(a.session_id,char(0))=0 AND typeof(a.started)='integer' AND a.started BETWEEN 0 AND ?3 AND typeof(a.contract_version)='integer' AND a.contract_version=t.contract_version AND a.outcome IS NULL,0) FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.task_id=?2 AND a.ended IS NULL LIMIT 2")?;
            statement
                .query_map(
                    params![domain.as_str(), request.task_id, request.clock],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, bool>(2)?,
                        ))
                    },
                )?
                .collect::<Result<Vec<_>, _>>()?
        };
        if attempts.len() > 1 {
            return Err(Error::Conflict);
        }
        let (attempt, session) = match attempts.first() {
            Some((attempt, session, valid)) => {
                if !valid || !id(attempt) || !id(session) {
                    return Err(Error::InvalidRow);
                }
                (Some(attempt.clone()), Some(session.clone()))
            }
            None => (None, None),
        };
        if request.clock < deadline {
            tx.commit()?;
            return Ok(WaitExpiration { seq: None });
        }
        let pending = {
            let mut statement=tx.prepare("SELECT substr(approval_id,1,32),instr(approval_id,char(0))>0 FROM approvals WHERE domain=?1 AND task_id=?2 AND status='pending' ORDER BY requested,approval_id LIMIT 1001")?;
            statement
                .query_map(params![domain.as_str(), request.task_id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?
        };
        if pending.len() > 1000 {
            return Err(Error::TooManyApprovals);
        }
        for (id, nul) in pending {
            if nul || id.parse::<plugness_ir::approval::ApprovalId>().is_err() {
                return Err(Error::InvalidRow);
            }
            crate::approval_lifecycle::settle_pending_in(&tx, domain, &id, request.clock)
                .map_err(Error::Approval)?;
        }
        let changed=tx.execute("UPDATE tasks SET state='failed',reason='input_timeout',waiting_deadline=NULL,lease_owner=NULL,lease_expires=NULL,updated=?1 WHERE domain=?2 AND task_id=?3 AND state='waiting' AND reason='input' AND epoch=?4 AND waiting_deadline=?5",params![request.clock,domain.as_str(),request.task_id,request.expected_epoch,deadline])?;
        if changed != 1 {
            return Err(Error::Conflict);
        }
        let released=tx.execute("UPDATE leases SET released=?1,release_reason='input_timeout' WHERE domain=?2 AND task_id=?3 AND released IS NULL",params![request.clock,domain.as_str(),request.task_id])?;
        if released != 1 {
            return Err(Error::InvalidLease);
        }
        let event=Event {kind:"state_transition".into(),time:request.clock,session,task:Some(request.task_id.into()),attempt,actor:"plugness".into(),live_revision:request.applied_rev,payload:trail_mask::mask(&json!({"from":"waiting","to":"failed","reason":"input_timeout","waiting_deadline":deadline}),secrets).map_err(Error::Audit)?};
        let audit = trail_store::append_in(&tx, domain, &event).map_err(Error::Store)?;
        let seq = audit["seq"]
            .as_u64()
            .ok_or(Error::Audit("invalid sequence"))?;
        tx.commit()?;
        Ok(WaitExpiration { seq: Some(seq) })
    }
}
