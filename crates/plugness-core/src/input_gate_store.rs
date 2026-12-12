//! Trusted-core user-input Shield persistence. A recorded pass/flag is not a
//! host execution grant; classifiers, snapshot binding and all other gates are
//! the driver's responsibility. No attempt termination is inferred.
use crate::{
    sqlite_store::{self, Store},
    trail_store,
};
use plugness_ir::{
    canonical::MAX_SAFE_INTEGER,
    input_shield::Verdict,
    retention_policy::PayloadMode,
    trail_mask::{self, Secret},
    trail_record::Event,
    turn_shield::CheckedInput,
};
use plugness_types::DomainId;
use rusqlite::{TransactionBehavior, params};
use serde_json::{Value, json};

pub const MAX_SHIELDS: usize = plugness_ir::document::MAX_RESOURCES;
pub struct InputGate<'a> {
    pub task_id: &'a str,
    pub attempt_id: &'a str,
    pub expected_session_id: &'a str,
    pub lease_owner: &'a str,
    pub expected_epoch: u64,
    pub clock: i64,
    pub waiting_timeout_ms: u64,
    pub input: &'a CheckedInput,
    pub payload_mode: PayloadMode,
}
#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidInput,
    Conflict,
    InvalidLease,
    Audit(&'static str),
}
impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sql(value)
    }
}
pub struct InputGateResult {
    verdict: Verdict,
    seqs: Vec<u64>,
    audits: Vec<(u64, String)>,
    deadline: Option<i64>,
}
impl InputGateResult {
    pub(crate) fn audits(&self) -> &[(u64, String)] {
        &self.audits
    }
    pub fn verdict(&self) -> Verdict {
        self.verdict
    }
    /// Shield records first, followed by the transition only when blocked.
    pub fn trail_seqs(&self) -> &[u64] {
        &self.seqs
    }
    pub fn waiting_deadline(&self) -> Option<i64> {
        self.deadline
    }
}
fn id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
fn verdict(value: Verdict) -> &'static str {
    match value {
        Verdict::Pass => "pass",
        Verdict::Flag => "flag",
        Verdict::Block => "block",
    }
}
impl Store {
    pub fn apply_input_gate(
        &mut self,
        domain: &DomainId,
        request: &InputGate<'_>,
        secrets: &[Secret],
    ) -> Result<InputGateResult, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        if !id(request.task_id)
            || !id(request.attempt_id)
            || !id(request.expected_session_id)
            || !id(request.lease_owner)
            || request.expected_epoch > MAX_SAFE_INTEGER as u64
            || request.input.revision() > MAX_SAFE_INTEGER as u64
            || !(0..=MAX_SAFE_INTEGER).contains(&request.clock)
            || request.waiting_timeout_ms == 0
            || request.waiting_timeout_ms > 315_360_000_000
            || request.input.assessments().len() > MAX_SHIELDS
        {
            return Err(Error::InvalidInput);
        }
        let deadline = if request.input.verdict() == Verdict::Block {
            Some(
                (request.clock as u64)
                    .checked_add(request.waiting_timeout_ms)
                    .filter(|n| *n <= MAX_SAFE_INTEGER as u64)
                    .ok_or(Error::InvalidInput)? as i64,
            )
        } else {
            None
        };
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id WHERE t.domain=?1 AND t.task_id=?2 AND t.state='running' AND t.reason IS NULL AND t.waiting_deadline IS NULL AND typeof(t.epoch)='integer' AND t.epoch=?3 AND t.lease_owner=?4 AND typeof(t.lease_expires)='integer' AND t.lease_expires>?5 AND t.lease_expires<=?8 AND typeof(t.updated)='integer' AND t.updated BETWEEN 0 AND ?5 AND typeof(t.created)='integer' AND t.created BETWEEN 0 AND t.updated AND typeof(t.contract_version)='integer' AND t.contract_version BETWEEN 1 AND ?8 AND a.attempt_id=?6 AND a.session_id=?7 AND a.ended IS NULL AND a.outcome IS NULL AND typeof(a.started)='integer' AND a.started BETWEEN 0 AND ?5 AND typeof(a.contract_version)='integer' AND a.contract_version=t.contract_version)",params![domain.as_str(),request.task_id,request.expected_epoch,request.lease_owner,request.clock,request.attempt_id,request.expected_session_id,MAX_SAFE_INTEGER],|r|r.get(0))?;
        if !valid {
            return Err(Error::Conflict);
        }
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
        let mut seqs = Vec::new();
        let mut audits = Vec::new();
        let mut append = |kind: &str, payload: Value| -> Result<(), Error> {
            let event = Event {
                kind: kind.into(),
                time: request.clock,
                session: Some(request.expected_session_id.into()),
                task: Some(request.task_id.into()),
                attempt: Some(request.attempt_id.into()),
                actor: "plugness".into(),
                live_revision: request.input.revision(),
                payload: trail_mask::mask(&payload, secrets).map_err(Error::Audit)?,
            };
            let storage = if request.payload_mode == PayloadMode::HashOnly {
                trail_store::PayloadStorage::HashOnly
            } else {
                trail_store::PayloadStorage::Full
            };
            let record =
                trail_store::append_mode(&tx, domain, &event, storage).map_err(Error::Store)?;
            let seq = record["seq"]
                .as_u64()
                .ok_or(Error::Audit("invalid sequence"))?;
            let hash = record["hash"]
                .as_str()
                .ok_or(Error::Audit("invalid hash"))?;
            seqs.push(seq);
            audits.push((seq, hash.to_owned()));
            Ok(())
        };
        let base = |name: Option<&str>,
                    result: Verdict,
                    rule_ids: &[String],
                    score: Option<u16>| {
            let mut payload = json!({"direction":"input","source":"user","result":verdict(result),"rule_ids":rule_ids,"score_milli":score,"sha256":request.input.sha256().as_str(),"bytes":request.input.byte_count(),"live_revision":request.input.revision(),"shield":name});
            if request.payload_mode != PayloadMode::Redacted {
                payload["body"] = json!(request.input.input());
            }
            payload
        };
        if request.input.assessments().is_empty() {
            append("shield", base(None, request.input.verdict(), &[], None))?;
        } else {
            for (name, assessment) in request.input.assessments() {
                let mut payload = base(
                    Some(name),
                    assessment.verdict(),
                    assessment.rule_ids(),
                    assessment.classifier_score(),
                );
                payload["reason"] = json!(assessment.reason());
                append("shield", payload)?;
            }
        }
        tx.execute("INSERT INTO input_shield_state(domain,session,flagged) VALUES(?1,?2,?3) ON CONFLICT(domain,session) DO UPDATE SET flagged=excluded.flagged",params![domain.as_str(),request.expected_session_id,request.input.verdict()!=Verdict::Pass])?;
        if let Some(deadline) = deadline {
            let changed=tx.execute("UPDATE tasks SET state='waiting',reason='input',waiting_deadline=?1,updated=?2 WHERE domain=?3 AND task_id=?4 AND state='running' AND epoch=?5 AND lease_owner=?6 AND lease_expires>?2",params![deadline,request.clock,domain.as_str(),request.task_id,request.expected_epoch,request.lease_owner])?;
            if changed != 1 {
                return Err(Error::Conflict);
            }
            append(
                "state_transition",
                json!({"from":"running","to":"waiting","reason":"input","waiting_deadline":deadline}),
            )?;
        }
        tx.commit()?;
        Ok(InputGateResult {
            verdict: request.input.verdict(),
            seqs,
            audits,
            deadline,
        })
    }
}
