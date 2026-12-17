//! Atomic pending Ask creation from an actual committed decision. No operator
//! authentication, approval decision, grant consumption or host permission here.
use crate::{
    sqlite_store::{self, Store},
    trail_store,
};
use plugness_ir::{
    approval::{ApprovalId, AskSubject, Status, validate_summary},
    canonical::MAX_SAFE_INTEGER,
    trail_mask::{self, Secret},
    trail_record::Event,
};
use plugness_types::{DomainId, Name, Sha256};
use rusqlite::{TransactionBehavior, params};
use serde_json::{Value, json};

/// What a person reads before deciding: the tool, its arguments and the rule.
/// Long values are cut here; secrets are masked when the request is stored.
pub(crate) fn question(tool: &str, reason: &str, input: &Value, mode: &crate::trail_store::PayloadStorage) -> String {
    fn plain(value: &Value) -> String {
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Object(fields) => {
                let fields: Vec<_> = fields
                    .iter()
                    .map(|(key, value)| format!("{key}: {}", plain(value)))
                    .collect();
                return format!("{{{}}}", fields.join(", "));
            }
            other => other.to_string(),
        };
        let text: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        // The end of a long path or command matters as much as its start.
        let length = text.chars().count();
        if length <= 240 {
            return text;
        }
        let start: String = text.chars().take(160).collect();
        let end: String = text.chars().skip(length - 79).collect();
        format!("{start}…{end}")
    }
    let arguments = match mode {
        crate::trail_store::PayloadStorage::HashOnly => String::new(),
        _ => format!(" {}", plain(input)),
    };
    let reason = reason.strip_prefix("rule:").map_or_else(
        || reason.to_owned(),
        |rule| format!("rule {rule}"),
    );
    let tail = if reason.is_empty() { String::new() } else { format!("  {reason}") };
    let room = 500usize.saturating_sub(tool.chars().count() + tail.chars().count() + 1);
    let shown = if arguments.chars().count() > room {
        arguments.chars().take(room).chain(['…']).collect()
    } else {
        arguments
    };
    format!("{tool}{shown}{tail}").chars().take(500).collect()
}
pub struct CreateAsk<'a> {
    pub decision_seq: u64,
    pub session: &'a Name,
    pub tool: &'a str,
    pub input_digest: &'a Sha256,
    pub snapshot_id: &'a Sha256,
    pub summary: &'a str,
    pub clock: i64,
    pub timeout_ms: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub approval_id: String,
    pub status: Status,
    pub subject_digest: Sha256,
    pub subject_summary: String,
    pub requested: i64,
    pub expires: i64,
}
#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Invalid(&'static str),
    Unauthorized(crate::operator_auth::Error),
}
impl From<sqlite_store::Error> for Error {
    fn from(error: sqlite_store::Error) -> Self {
        Self::Store(error)
    }
}
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(error.into())
    }
}
fn optional_text<'a>(value: &'a Value, field: &str) -> Result<Option<&'a str>, Error> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        _ => Err(Error::Invalid("invalid_decision_binding")),
    }
}
impl Store {
    /// Whether a person still has to decide about a call of this task.
    pub(crate) fn asks_person(
        &self,
        domain: &DomainId,
        task: &str,
        clock: i64,
    ) -> Result<bool, sqlite_store::Error> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM approvals WHERE domain=?1 AND task_id=?2 AND kind='ask' AND status='pending' AND expires>?3)",
            rusqlite::params![domain.as_str(), task, clock],
            |row| row.get(0),
        )?)
    }
    pub fn create_ask_approval(
        &mut self,
        domain: &DomainId,
        request: &CreateAsk<'_>,
        secrets: &[Secret],
    ) -> Result<Approval, Error> {
        self.check_domain(domain)?;
        if !(1..=MAX_SAFE_INTEGER as u64).contains(&request.decision_seq)
            || !(-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&request.clock)
            || !(1..=MAX_SAFE_INTEGER as u64).contains(&request.timeout_ms)
        {
            return Err(Error::Invalid("invalid_approval_request"));
        }
        let expires = request
            .clock
            .checked_add(request.timeout_ms as i64)
            .filter(|value| *value <= MAX_SAFE_INTEGER)
            .ok_or(Error::Invalid("invalid_expiry"))?;
        // Mask the complete string before applying the display bound. Truncating
        // first could leak a prefix of a secret crossing the character boundary.
        let summary = trail_mask::mask(&json!(request.summary), secrets).map_err(Error::Invalid)?;
        let summary = summary.as_str().ok_or(Error::Invalid("invalid_summary"))?;
        validate_summary(summary).map_err(Error::Invalid)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let source = trail_store::read_in(&tx, domain, request.decision_seq)?
            .ok_or(Error::Invalid("decision_not_found"))?;
        let payload = &source["payload"];
        if source["type"] != "decision"
            || payload["decision"] != "ask"
            || source["session"] != request.session.as_str()
            || payload["session"] != request.session.as_str()
            || payload["domain"] != domain.as_str()
            || payload["tool"] != request.tool
            || payload["input_digest"] != request.input_digest.as_str()
            || payload["snapshot_id"] != format!("sha256:{}", request.snapshot_id.as_str())
        {
            return Err(Error::Invalid("decision_binding_mismatch"));
        }
        // decision_record places task/attempt in the hashed event envelope,
        // not its payload. Preserve that authoritative binding for sub-agents.
        let task = optional_text(&source, "task")?;
        let attempt = optional_text(&source, "attempt")?;
        if (payload.get("task").is_some() && optional_text(payload, "task")? != task)
            || (payload.get("attempt").is_some() && optional_text(payload, "attempt")? != attempt)
        {
            return Err(Error::Invalid("decision_binding_mismatch"));
        }
        let subject = AskSubject {
            domain,
            session: request.session,
            tool: request.tool,
            input_digest: request.input_digest,
            snapshot_id: request.snapshot_id,
            decision_seq: request.decision_seq,
            rule_id: optional_text(payload, "rule_id")?,
            role: payload["role"]
                .as_str()
                .ok_or(Error::Invalid("invalid_role"))?,
            task,
            attempt,
            host: payload["host"]
                .as_str()
                .ok_or(Error::Invalid("invalid_host"))?,
            phase: payload["phase"]
                .as_str()
                .ok_or(Error::Invalid("invalid_phase"))?,
        }
        .digest()
        .map_err(Error::Invalid)?;
        let existing = {
            let mut statement = tx.prepare("SELECT approval_id,status,subject_summary,requested,expires,session_id,task_id FROM approvals WHERE domain=?1 AND kind='ask' AND subject_digest=?2 LIMIT 2")?;
            statement
                .query_map(params![domain.as_str(), subject.as_str()], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, Option<String>>(6)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?
        };
        if existing.len() > 1 {
            return Err(Error::Invalid("ambiguous_approval"));
        }
        if let Some((id, status, summary, requested, expires, session, stored_task)) =
            existing.into_iter().next()
        {
            let parsed: ApprovalId = id.parse().map_err(Error::Invalid)?;
            let status: Status = status.parse().map_err(Error::Invalid)?;
            let audit = trail_store::read_in(&tx, domain, parsed.sequence())?
                .ok_or(Error::Invalid("approval_audit_missing"))?;
            if session.as_deref() != Some(request.session.as_str())
                || stored_task.as_deref() != task
                || audit["type"] != "approval_request"
                || audit["session"] != request.session.as_str()
                || audit["payload"]["approval_id"] != id
                || audit["payload"]["subject_digest"] != subject.as_str()
                || audit["payload"]["decision_seq"] != request.decision_seq
                || audit["payload"]["summary"] != summary
                || audit["time"] != requested
                || audit["payload"]["expires"] != expires
            {
                return Err(Error::Invalid("approval_audit_mismatch"));
            }
            if status == Status::Pending && request.clock >= expires {
                crate::approval_lifecycle::settle_pending_in(&tx, domain, &id, request.clock)?;
                tx.commit()?;
                return Err(Error::Invalid("approval_expired"));
            }
            tx.commit()?;
            return Ok(Approval {
                approval_id: id,
                status,
                subject_digest: subject,
                subject_summary: summary,
                requested,
                expires,
            });
        }
        let seq = trail_store::next_sequence_in(&tx, domain)?;
        let id = ApprovalId::from_sequence(seq)
            .map_err(Error::Invalid)?
            .as_str()
            .to_owned();
        tx.execute("INSERT INTO approvals(domain,approval_id,kind,session_id,task_id,status,subject_digest,subject_summary,requested,expires) VALUES(?1,?2,'ask',?3,?4,'pending',?5,?6,?7,?8)", params![domain.as_str(),id,request.session.as_str(),task,subject.as_str(),summary,request.clock,expires])?;
        let event = Event {
            kind: "approval_request".into(),
            time: request.clock,
            session: Some(request.session.as_str().into()),
            task: task.map(str::to_owned),
            attempt: attempt.map(str::to_owned),
            actor: "plugness".into(),
            live_revision: source["live_revision"]
                .as_u64()
                .ok_or(Error::Invalid("invalid_revision"))?,
            payload: json!({"approval_id":id,"kind":"ask","subject_digest":subject.as_str(),"summary":summary,"expires":expires,"decision_seq":request.decision_seq}),
        };
        let audit = trail_store::append_in(&tx, domain, &event)?;
        if audit["seq"] != seq {
            return Err(Error::Invalid("approval_sequence_mismatch"));
        }
        tx.commit()?;
        Ok(Approval {
            approval_id: id,
            status: Status::Pending,
            subject_digest: subject,
            subject_summary: summary.into(),
            requested: request.clock,
            expires,
        })
    }
}
