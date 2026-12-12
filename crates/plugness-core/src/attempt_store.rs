//! RT-LDG-31 exactly-once persisted attempt completion, not proof of host exit.
//! Outcome classification belongs to the trusted driver. No task, lease, retry,
//! Workcell, or host is changed by this operation; it is not exposed over IPC.
use crate::{
    sqlite_store::{self, Store},
    trail_store,
};
use plugness_ir::{
    canonical::MAX_SAFE_INTEGER,
    trail_mask::{self, Secret},
    trail_record::Event,
};
use plugness_types::{DomainId, Sha256};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Submitted,
    Aborted,
    Lost,
}
impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::Aborted => "aborted",
            Self::Lost => "lost",
        }
    }
    fn parse(value: &str) -> Option<Self> {
        match value {
            "submitted" => Some(Self::Submitted),
            "aborted" => Some(Self::Aborted),
            "lost" => Some(Self::Lost),
            _ => None,
        }
    }
}
pub struct FinishAttempt<'a> {
    pub task_id: &'a str,
    pub attempt_id: &'a str,
    pub expected_session_id: &'a str,
    pub outcome: Outcome,
    pub clock: i64,
}
pub struct Completion {
    applied: bool,
    outcome: Outcome,
    ended: i64,
    trail_seq: Option<u64>,
}
impl Completion {
    pub fn applied(&self) -> bool {
        self.applied
    }
    pub fn outcome(&self) -> Outcome {
        self.outcome
    }
    pub fn ended(&self) -> i64 {
        self.ended
    }
    /// First completion's committed record only; a repeat never replays an audit.
    pub fn trail_seq(&self) -> Option<u64> {
        self.trail_seq
    }
}
#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidInput,
    NotFound,
    BindingMismatch,
    InvalidRow,
    InvalidClock,
    Audit(&'static str),
}
impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sql(value)
    }
}
fn id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
fn time(value: i64) -> bool {
    (0..=MAX_SAFE_INTEGER).contains(&value)
}
struct Row {
    task: String,
    session: String,
    started: i64,
    ended: Option<i64>,
    outcome: Option<String>,
    host: String,
    fingerprint: String,
    nul: bool,
}
impl Store {
    /// Exact domain/task/attempt/session binding, first-end CAS and masked audit
    /// commit together. A second end returns the stored outcome unchanged even
    /// if the newly requested outcome differs. No host termination is inferred.
    pub fn finish_attempt(
        &mut self,
        domain: &DomainId,
        request: &FinishAttempt<'_>,
        secrets: &[Secret],
    ) -> Result<Completion, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        if !id(request.task_id) || !id(request.attempt_id) || !id(request.expected_session_id) {
            return Err(Error::InvalidInput);
        }
        if !time(request.clock) {
            return Err(Error::InvalidClock);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row = tx.query_row(
            "SELECT substr(task_id,1,129),substr(session_id,1,129),started,ended,substr(outcome,1,129),substr(host,1,129),substr(fingerprint,1,129),instr(task_id,char(0))>0 OR instr(session_id,char(0))>0 OR instr(coalesce(outcome,''),char(0))>0 OR instr(host,char(0))>0 OR instr(fingerprint,char(0))>0 FROM attempts WHERE domain=?1 AND attempt_id=?2",
            params![domain.as_str(), request.attempt_id], |r| Ok(Row {
                task:r.get(0)?,session:r.get(1)?,started:r.get(2)?,ended:r.get(3)?,outcome:r.get(4)?,host:r.get(5)?,fingerprint:r.get(6)?,nul:r.get(7)?,
            }),
        ).optional()?.ok_or(Error::NotFound)?;
        if row.nul
            || !id(&row.task)
            || !id(&row.session)
            || !time(row.started)
            || !matches!(row.host.as_str(), "claude" | "codex")
            || row
                .fingerprint
                .strip_prefix("sha256:")
                .and_then(|s| s.parse::<Sha256>().ok())
                .is_none()
        {
            return Err(Error::InvalidRow);
        }
        if row.task != request.task_id || row.session != request.expected_session_id {
            return Err(Error::BindingMismatch);
        }
        match (row.ended, row.outcome.as_deref()) {
            (Some(ended), Some(outcome)) if time(ended) && ended >= row.started => {
                let outcome = Outcome::parse(outcome).ok_or(Error::InvalidRow)?;
                tx.commit()?;
                return Ok(Completion {
                    applied: false,
                    outcome,
                    ended,
                    trail_seq: None,
                });
            }
            (None, None) => (),
            _ => return Err(Error::InvalidRow),
        }
        if request.clock < row.started {
            return Err(Error::InvalidClock);
        }
        let changed = tx.execute(
            "UPDATE attempts SET ended=?1,outcome=?2 WHERE domain=?3 AND task_id=?4 AND attempt_id=?5 AND session_id=?6 AND ended IS NULL AND outcome IS NULL",
            params![request.clock,request.outcome.as_str(),domain.as_str(),request.task_id,request.attempt_id,request.expected_session_id],
        )?;
        if changed != 1 {
            return Err(Error::InvalidRow);
        }
        let event = Event {
            kind:"host_event".into(),time:request.clock,session:Some(row.session),task:Some(row.task),attempt:Some(request.attempt_id.into()),
            actor:"plugness".into(),live_revision:0,
            payload:trail_mask::mask(&json!({"event":"attempt_end","outcome":request.outcome.as_str(),"host":row.host,"fingerprint":row.fingerprint}), secrets).map_err(Error::Audit)?,
        };
        let audit = trail_store::append_in(&tx, domain, &event).map_err(Error::Store)?;
        let seq = audit["seq"]
            .as_u64()
            .ok_or(Error::Audit("invalid committed audit sequence"))?;
        tx.commit()?;
        Ok(Completion {
            applied: true,
            outcome: request.outcome,
            ended: request.clock,
            trail_seq: Some(seq),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outcome_and_input_boundaries_are_closed() {
        for outcome in [Outcome::Submitted, Outcome::Aborted, Outcome::Lost] {
            assert_eq!(Outcome::parse(outcome.as_str()), Some(outcome));
        }
        assert!(Outcome::parse("done").is_none());
        assert!(id("host:session-1"));
        assert!(!id("session\0suffix"));
        assert!(!id(&"a".repeat(129)));
        assert!(!time(-1));
        assert!(!time(MAX_SAFE_INTEGER + 1));
    }
}
