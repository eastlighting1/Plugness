//! Transactional approval decisions, consumption and automatic settlement.
use crate::{approval_store::Error, sqlite_store::Store, trail_store};
use plugness_ir::{
    approval::{self, ApprovalId, Kind, Record, Response, Status},
    canonical::MAX_SAFE_INTEGER,
    trail_mask::{self, Secret},
    trail_record::Event,
};
use plugness_types::{DomainId, Name};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::json;

#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub approval_id: String,
    pub status: Status,
    pub audit_seq: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Batch {
    pub changed: Vec<Outcome>,
    pub remaining: bool,
}
/// Verified persistent state only; this observation grants no execution right.
#[derive(Debug, PartialEq, Eq)]
pub struct Inspection {
    pub status: Status,
    pub expired: bool,
    pub audit_seq: u64,
}
#[derive(Clone, Copy)]
pub enum OperatorDecision {
    Approve,
    Deny,
}
pub struct OperatorRequest<'a> {
    pub decision: OperatorDecision,
    pub clock: i64,
    pub reason: Option<&'a str>,
    pub secrets: &'a [Secret],
}
/// Operator-visible, creation-masked summary. No raw tool input is returned.
pub struct ListedApproval {
    pub request_id: String,
    pub session: String,
    /// `blueprint@domain` of the Agent that asks.
    pub handle: Option<String>,
    pub domain: String,
    pub tool: String,
    pub summary: String,
    pub created: i64,
    pub expires: i64,
    pub status: Status,
}
impl ListedApproval {
    pub fn to_value(&self) -> serde_json::Value {
        json!({"request_id":self.request_id,"session":self.session,"handle":self.handle,"domain":self.domain,
            "tool":self.tool,"summary":self.summary,"created":self.created,"expires":self.expires,
            "status":if self.status == Status::Timeout { "timed_out" } else { self.status.as_str() }})
    }
}
/// One committed consumption, not a transferable host permission. Runtime must
/// bind the original callback/connection and consume before its single reply.
#[derive(Debug)]
pub struct Consumption {
    id: String,
    subject: plugness_types::Sha256,
    consumed: i64,
    approval_seq: u64,
}
impl Consumption {
    pub fn approval_id(&self) -> &str {
        &self.id
    }
    pub fn subject_digest(&self) -> &plugness_types::Sha256 {
        &self.subject
    }
    pub fn consumed_at(&self) -> i64 {
        self.consumed
    }
    pub fn approval_audit_seq(&self) -> u64 {
        self.approval_seq
    }
}
struct Stored {
    record: Record,
    session: Option<String>,
    task: Option<String>,
    attempt: Option<String>,
    revision: u64,
    decided_by: Option<String>,
}
/// Verify immutable creation evidence and state consistency before CAS.
fn loaded(tx: &Transaction<'_>, domain: &DomainId, id: &str) -> Result<Stored, Error> {
    let raw = tx.query_row(
        "SELECT kind,status,subject_digest,subject_summary,requested,expires,session_id,task_id,decided,decided_by,consumed FROM approvals WHERE domain=?1 AND approval_id=?2",
        params![domain.as_str(),id], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,i64>(4)?,r.get::<_,i64>(5)?,r.get::<_,Option<String>>(6)?,r.get::<_,Option<String>>(7)?,r.get::<_,Option<i64>>(8)?,r.get::<_,Option<String>>(9)?,r.get::<_,Option<i64>>(10)?)),
    ).optional()?.ok_or(Error::Invalid("approval_not_found"))?;
    let (
        kind,
        status,
        digest,
        summary,
        requested,
        expires,
        session,
        task,
        decided,
        decided_by,
        consumed,
    ) = raw;
    let kind: Kind = kind.parse().map_err(Error::Invalid)?;
    let status: Status = status.parse().map_err(Error::Invalid)?;
    let id: ApprovalId = id.parse().map_err(Error::Invalid)?;
    let record = Record {
        id,
        kind,
        status,
        subject_digest: digest
            .parse()
            .map_err(|_| Error::Invalid("invalid_subject_digest"))?,
        requested,
        expires,
        decided,
        consumed,
    };
    record.validate().map_err(Error::Invalid)?;
    if status == Status::Pending && decided_by.is_some() {
        return Err(Error::Invalid("invalid_approval_state"));
    }
    let audit = trail_store::read_in(tx, domain, record.id.sequence())?
        .ok_or(Error::Invalid("approval_audit_missing"))?;
    if audit["type"] != "approval_request"
        || audit["actor"] != "plugness"
        || audit["session"].as_str() != session.as_deref()
        || audit["task"].as_str() != task.as_deref()
        || audit["time"] != requested
        || audit["payload"]["approval_id"] != record.id.as_str()
        || audit["payload"]["kind"] != kind.as_str()
        || audit["payload"]["subject_digest"] != digest
        || audit["payload"]["summary"] != summary
        || audit["payload"]["expires"] != expires
    {
        return Err(Error::Invalid("approval_audit_mismatch"));
    }
    Ok(Stored {
        record,
        session,
        task,
        attempt: audit["attempt"].as_str().map(str::to_owned),
        revision: audit["live_revision"]
            .as_u64()
            .ok_or(Error::Invalid("invalid_revision"))?,
        decided_by,
    })
}
fn verified_decision_in(
    tx: &Transaction<'_>,
    domain: &DomainId,
    current: &Stored,
) -> Result<u64, Error> {
    let (actor, outcome) = match current.record.status {
        Status::Approved | Status::Consumed => ("operator", "approved"),
        Status::Denied => ("operator", "denied"),
        Status::Timeout => ("plugness", "timeout"),
        Status::Cancelled => ("plugness", "cancelled"),
        Status::Pending => return Err(Error::Invalid("approval_not_decided")),
    };
    let id = &current.record.id;
    let sequences = {
        let mut statement = tx.prepare("SELECT seq FROM trail WHERE domain=?1 AND type='approval_decision' AND json_extract(payload,'$.approval_id')=?2 ORDER BY seq DESC LIMIT 2")?;
        statement
            .query_map(params![domain.as_str(), id.as_str()], |row| {
                row.get::<_, u64>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?
    };
    if sequences.len() != 1
        || sequences[0] <= id.sequence()
        || current.decided_by.as_deref() != Some(actor)
    {
        return Err(Error::Invalid("approval_decision_audit_missing"));
    }
    let seq = sequences[0];
    let audit = trail_store::read_in(tx, domain, seq)?
        .ok_or(Error::Invalid("approval_decision_audit_missing"))?;
    if audit["type"] != "approval_decision"
        || audit["actor"] != actor
        || audit["time"].as_i64() != current.record.decided
        || audit["session"].as_str() != current.session.as_deref()
        || audit["task"].as_str() != current.task.as_deref()
        || audit["attempt"].as_str() != current.attempt.as_deref()
        || audit["live_revision"].as_u64() != Some(current.revision)
        || audit["payload"]["approval_id"] != id.as_str()
        || audit["payload"]["decided_by"] != actor
        || audit["payload"]["outcome"] != outcome
        || audit["payload"]["subject_digest"] != current.record.subject_digest.as_str()
    {
        return Err(Error::Invalid("approval_decision_audit_mismatch"));
    }
    Ok(seq)
}
pub(crate) fn settle_pending_in(
    tx: &Transaction<'_>,
    domain: &DomainId,
    id: &str,
    clock: i64,
) -> Result<Outcome, Error> {
    if id.starts_with("check-error-") {
        let migrated=repair_legacy_check_error(tx,domain,id,clock)?;
        return settle_pending_in(tx,domain,&migrated,clock);
    }
    let before = loaded(tx, domain, id)?;
    // Cancellation before expiry; timeout takes precedence at/after expiry.
    // Neither branch can produce an approved state or a permission receipt.
    let after =
        approval::respond(&before.record, Response::Cancel, clock).map_err(Error::Invalid)?;
    commit_decision_in(tx, domain, before, after, clock, "plugness", None)
}
/// Repair only expired legacy Check-error alerts with verified Core provenance.
/// The caller immediately settles the repaired row; it never grants permission.
fn repair_legacy_check_error(tx:&Transaction<'_>,domain:&DomainId,id:&str,clock:i64)->Result<String,Error> {
    let invalid=||Error::Invalid("legacy_check_approval_invalid");
    let row:(String,String,i64,i64)=tx.query_row(
        "SELECT task_id,subject_digest,requested,expires FROM approvals WHERE domain=?1 AND approval_id=?2 AND kind='ask' AND status='pending' AND session_id IS NULL AND subject_summary='Output Check error' AND decided IS NULL AND decided_by IS NULL AND consumed IS NULL",
        params![domain.as_str(),id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?.ok_or_else(invalid)?;
    let (task,digest,requested,expires)=row;
    if requested<0 || expires!=requested.checked_add(600000).ok_or_else(invalid)? || clock<expires {return Err(invalid());}
    let terminal:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2 AND state='failed' AND reason='check_error')",params![domain.as_str(),task],|r|r.get(0))?;
    if !terminal {return Err(invalid());}
    let sequences:Vec<u64>={let mut q=tx.prepare("SELECT seq FROM trail WHERE domain=?1 AND type='approval_request' AND json_extract(payload,'$.approval_id')=?2")?;
        q.query_map(params![domain.as_str(),id],|r|r.get(0))?.collect::<Result<_,_>>()?};
    if sequences.len()!=1 {return Err(invalid());}
    let original=trail_store::read_in(tx,domain,sequences[0])?.ok_or_else(invalid)?;
    let attempt=original["attempt"].as_str().ok_or_else(invalid)?;
    let expected_digest=plugness_ir::canonical::hash(&json!({"task":task,"attempt":attempt,"reason":"check_error","requested":requested})).map_err(|_|invalid())?;
    if original["actor"]!="plugness" || original["task"]!=task || !original["session"].is_null()
        || original["time"]!=requested || original["payload"]["reason"]!="check_error"
        || id!=format!("check-error-{attempt}-{requested}") || digest!=expected_digest {return Err(invalid());}
    let ended:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND ended IS NOT NULL AND outcome='submitted')",params![domain.as_str(),task,attempt],|r|r.get(0))?;
    if !ended {return Err(invalid());}
    let seq=trail_store::next_sequence_in(tx,domain)?;
    let canonical=ApprovalId::from_sequence(seq).map_err(Error::Invalid)?.as_str().to_owned();
    let audit=trail_store::append_in(tx,domain,&Event {kind:"approval_request".into(),time:requested,
        session:None,task:Some(task),attempt:Some(attempt.into()),actor:"plugness".into(),live_revision:0,
        payload:json!({"approval_id":canonical,"kind":"ask","subject_digest":digest,"summary":"Output Check error",
            "expires":expires,"reason":"check_error","legacy_approval_id":id,"legacy_request_seq":sequences[0],"repaired_at":clock})})?;
    if audit["seq"]!=seq {return Err(invalid());}
    if tx.execute("UPDATE approvals SET approval_id=?3 WHERE domain=?1 AND approval_id=?2 AND status='pending'",params![domain.as_str(),id,canonical])?!=1 {return Err(invalid());}
    Ok(canonical)
}
pub(crate) fn approve_route_in(
    tx: &Transaction<'_>,
    domain: &DomainId,
    id: &str,
    clock: i64,
) -> Result<bool, Error> {
    let before = loaded(tx, domain, id)?;
    if before.record.kind != Kind::RouteReview {
        return Err(Error::Invalid("approval_kind_mismatch"));
    }
    if before.record.status == Status::Pending {
        let after =
            approval::respond(&before.record, Response::Approve, clock).map_err(Error::Invalid)?;
        let approved = after.status == Status::Approved;
        commit_decision_in(
            tx,
            domain,
            before,
            after,
            clock,
            if approved { "operator" } else { "plugness" },
            None,
        )?;
        if !approved {
            return Ok(false);
        }
    } else {
        if before.record.status != Status::Approved || before.record.expires <= clock {
            return Err(Error::Invalid("approval_not_available"));
        }
        verified_decision_in(tx, domain, &before)?;
    }
    if tx.execute("UPDATE approvals SET status='consumed',consumed=?3 WHERE domain=?1 AND approval_id=?2 AND status='approved'",params![domain.as_str(),id,clock])?!=1{return Err(Error::Invalid("approval_already_consumed"));}
    Ok(true)
}
fn commit_decision_in(
    tx: &Transaction<'_>,
    domain: &DomainId,
    before: Stored,
    after: Record,
    clock: i64,
    actor: &str,
    reason: Option<&serde_json::Value>,
) -> Result<Outcome, Error> {
    let id = after.id.as_str();
    let count = tx.execute(
        "UPDATE approvals SET status=?1,decided=?2,decided_by=?5 WHERE domain=?3 AND approval_id=?4 AND status='pending' AND decided IS NULL AND consumed IS NULL",
        params![after.status.as_str(),clock,domain.as_str(),id,actor],
    )?;
    if count != 1 {
        return Err(Error::Invalid("approval_already_decided"));
    }
    let mut event = Event {
        kind: "approval_decision".into(),
        time: clock,
        session: before.session,
        task: before.task,
        attempt: before.attempt,
        actor: actor.into(),
        live_revision: before.revision,
        payload: json!({"approval_id":id,"outcome":after.status.as_str(),"decided_by":actor,"subject_digest":after.subject_digest.as_str()}),
    };
    if let Some(reason) = reason {
        event.payload["operator_reason"] = reason.clone();
    }
    let audit = trail_store::append_in(tx, domain, &event)?;
    Ok(Outcome {
        approval_id: id.into(),
        status: after.status,
        audit_seq: audit["seq"]
            .as_u64()
            .ok_or(Error::Invalid("invalid_sequence"))?,
    })
}
impl Store {
    /// Called only after operator authorization and LiveSchema validation. The
    /// canonical subject binds scope, snapshot, key and exact proposed value.
    pub(crate) fn request_live_change(
        &mut self,
        domain: &DomainId,
        session: Option<&Name>,
        subject: &serde_json::Value,
        summary: &str,
        change: &serde_json::Value,
        clock: i64,
        ttl: i64,
    ) -> Result<String, Error> {
        self.check_domain(domain)?;
        approval::validate_summary(summary).map_err(Error::Invalid)?;
        let digest = plugness_ir::canonical::hash(subject)
            .map_err(|_| Error::Invalid("invalid_live_subject"))?;
        let expires = clock
            .checked_add(ttl)
            .filter(|t| ttl > 0 && *t <= MAX_SAFE_INTEGER)
            .ok_or(Error::Invalid("invalid_expiry"))?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let seq = trail_store::next_sequence_in(&tx, domain)?;
        let id = ApprovalId::from_sequence(seq).map_err(Error::Invalid)?;
        tx.execute("INSERT INTO approvals(domain,approval_id,kind,session_id,task_id,status,subject_digest,subject_summary,requested,expires) VALUES(?1,?2,'live_change',?3,NULL,'pending',?4,?5,?6,?7)",params![domain.as_str(),id.as_str(),session.map(Name::as_str),digest,summary,clock,expires])?;
        trail_store::append_in(
            &tx,
            domain,
            &Event {
                kind: "approval_request".into(),
                time: clock,
                session: session.map(|s| s.as_str().into()),
                task: None,
                attempt: None,
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"approval_id":id.as_str(),"kind":"live_change","subject_digest":digest,"summary":summary,"change":change,"expires":expires}),
            },
        )?;
        tx.commit()?;
        Ok(id.as_str().into())
    }
    pub(crate) fn consume_live_change(
        &mut self,
        domain: &DomainId,
        id: &ApprovalId,
        subject: &serde_json::Value,
        clock: i64,
    ) -> Result<(), Error> {
        self.check_domain(domain)?;
        let digest: plugness_types::Sha256 = plugness_ir::canonical::hash(subject)
            .map_err(|_| Error::Invalid("invalid_live_subject"))?
            .parse()
            .map_err(|_| Error::Invalid("invalid_live_subject"))?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = loaded(&tx, domain, id.as_str())?;
        if current.record.kind != Kind::LiveChange {
            return Err(Error::Invalid("approval_kind_mismatch"));
        }
        approval::consume(&current.record, &digest, clock).map_err(Error::Invalid)?;
        verified_decision_in(&tx, domain, &current)?;
        let n=tx.execute("UPDATE approvals SET status='consumed',consumed=?1 WHERE domain=?2 AND approval_id=?3 AND status='approved' AND consumed IS NULL",params![clock,domain.as_str(),id.as_str()])?;
        if n != 1 {
            return Err(Error::Invalid("approval_already_consumed"));
        }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn verify_live_change(
        &mut self,
        domain: &DomainId,
        id: &ApprovalId,
        subject: &serde_json::Value,
    ) -> Result<(), Error> {
        self.check_domain(domain)?;
        let digest = plugness_ir::canonical::hash(subject)
            .map_err(|_| Error::Invalid("invalid_live_subject"))?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let current = loaded(&tx, domain, id.as_str())?;
        if current.record.kind != Kind::LiveChange
            || current.record.status != Status::Consumed
            || current.record.subject_digest.as_str() != digest
        {
            return Err(Error::Invalid("approval_subject_mismatch"));
        }
        verified_decision_in(&tx, domain, &current)?;
        tx.commit()?;
        Ok(())
    }
    /// Read a bounded snapshot while holding the live operator authorization
    /// guard. This does not expire pending rows or append any audit event.
    pub fn list_approvals(
        &mut self,
        domain: &DomainId,
        operator: &crate::operator_auth::Operator<'_>,
        status: Status,
        session: Option<&Name>,
    ) -> Result<Vec<ListedApproval>, Error> {
        operator.run(|| {
            self.check_domain(domain)?;
            if !matches!(status, Status::Pending | Status::Approved | Status::Denied | Status::Timeout) {
                return Err(Error::Invalid("invalid_approval_list_status"));
            }
            let tx = self.connection.transaction_with_behavior(TransactionBehavior::Deferred)?;
            let ids = {
                let mut statement = tx.prepare("SELECT approval_id FROM approvals WHERE domain=?1 AND status=?2 AND (?3 IS NULL OR session_id=?3) ORDER BY requested,approval_id LIMIT 1001")?;
                statement.query_map(params![domain.as_str(),status.as_str(),session.map(Name::as_str)], |row| row.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()?
            };
            if ids.len() > 1000 { return Err(Error::Invalid("approval_list_busy")); }
            let mut rows = Vec::with_capacity(ids.len());
            // Reserve space for the IPC result envelope and ordinary request ID.
            let mut bytes = 1024usize;
            for id in ids {
                let current = loaded(&tx, domain, &id)?;
                if matches!(current.record.kind, Kind::LiveChange | Kind::Reconcile) {
                    if current.record.status != Status::Pending { verified_decision_in(&tx,domain,&current)?; }
                    let creation=trail_store::read_in(&tx,domain,current.record.id.sequence())?.ok_or(Error::Invalid("approval_audit_missing"))?;
                    let row=ListedApproval{handle:None,request_id:id,session:current.session.clone().unwrap_or_default(),domain:domain.as_str().into(),tool:if current.record.kind == Kind::LiveChange {"live_change"} else {"reconcile"}.into(),summary:creation["payload"]["summary"].as_str().ok_or(Error::Invalid("invalid_summary"))?.into(),created:current.record.requested,expires:current.record.expires,status:current.record.status};
                    bytes=bytes.checked_add(serde_json::to_vec(&row.to_value()).map_err(|_|Error::Invalid("approval_list_busy"))?.len()+1).ok_or(Error::Invalid("approval_list_busy"))?;
                    if bytes>plugness_ir::ipc_wire::MAX_LINE_BYTES{return Err(Error::Invalid("approval_list_busy"));}
                    rows.push(row);continue;
                }
                if current.record.kind == Kind::RouteReview {
                    if current.record.status != Status::Pending { verified_decision_in(&tx,domain,&current)?; }
                    let creation=trail_store::read_in(&tx,domain,current.record.id.sequence())?.ok_or(Error::Invalid("approval_audit_missing"))?;
                    let row=ListedApproval{handle:None,request_id:id,session:String::new(),domain:domain.as_str().into(),tool:"route_review".into(),summary:crate::task_routing::summary(&tx,domain,current.record.id.as_str()).map_or_else(||creation["payload"]["summary"].as_str().map(str::to_owned).ok_or(Error::Invalid("invalid_summary")),Ok)?,created:current.record.requested,expires:current.record.expires,status:current.record.status};
                    bytes+=serde_json::to_vec(&row.to_value()).map_err(|_|Error::Invalid("approval_list_busy"))?.len()+1;
                    if bytes>plugness_ir::ipc_wire::MAX_LINE_BYTES{return Err(Error::Invalid("approval_list_busy"));}
                    rows.push(row);continue;
                }
                if current.record.kind != Kind::Ask { return Err(Error::Invalid("approval_kind_unsupported")); }
                if current.record.status != Status::Pending { verified_decision_in(&tx,domain,&current)?; }
                let creation = trail_store::read_in(&tx,domain,current.record.id.sequence())?.ok_or(Error::Invalid("approval_audit_missing"))?;
                let seq = creation["payload"]["decision_seq"].as_u64().filter(|seq| *seq > 0 && *seq < current.record.id.sequence()).ok_or(Error::Invalid("decision_binding_mismatch"))?;
                let source = trail_store::read_in(&tx,domain,seq)?.ok_or(Error::Invalid("decision_not_found"))?;
                let payload = &source["payload"];
                let session: Name = current.session.as_deref().ok_or(Error::Invalid("decision_binding_mismatch"))?.parse().map_err(|_|Error::Invalid("decision_binding_mismatch"))?;
                let text = |key: &str| payload[key].as_str().ok_or(Error::Invalid("decision_binding_mismatch"));
                let optional = |key: &str| match payload.get(key) { None | Some(serde_json::Value::Null) => Ok(None), Some(serde_json::Value::String(value)) => Ok(Some(value.as_str())), _ => Err(Error::Invalid("decision_binding_mismatch")) };
                let input = text("input_digest")?.parse().map_err(|_|Error::Invalid("decision_binding_mismatch"))?;
                let snapshot = text("snapshot_id")?.strip_prefix("sha256:").ok_or(Error::Invalid("decision_binding_mismatch"))?.parse().map_err(|_|Error::Invalid("decision_binding_mismatch"))?;
                let tool = text("tool")?;
                if source["type"] != "decision" || payload["decision"] != "ask"
                    || payload["domain"] != domain.as_str() || payload["session"] != session.as_str()
                    || source["session"] != session.as_str()
                    || source["task"].as_str() != current.task.as_deref()
                    || source["attempt"].as_str() != current.attempt.as_deref()
                { return Err(Error::Invalid("decision_binding_mismatch")); }
                let digest = approval::AskSubject { domain, session:&session, tool,
                    input_digest:&input, snapshot_id:&snapshot, decision_seq:seq,
                    rule_id:optional("rule_id")?, role:text("role")?, task:current.task.as_deref(),
                    attempt:current.attempt.as_deref(), host:text("host")?, phase:text("phase")?,
                }.digest().map_err(Error::Invalid)?;
                if digest != current.record.subject_digest { return Err(Error::Invalid("decision_binding_mismatch")); }
                let summary = creation["payload"]["summary"].as_str().ok_or(Error::Invalid("invalid_summary"))?;
                approval::validate_summary(summary).map_err(Error::Invalid)?;
                let handle = match current.task.as_deref() {
                    Some(task) => tx.query_row("SELECT blueprint FROM tasks WHERE domain=?1 AND task_id=?2",params![domain.as_str(),task],|row|row.get::<_,String>(0)).optional()?.map(|blueprint|format!("{blueprint}@{}",domain.as_str())),
                    None => None,
                };
                let row = ListedApproval { handle, request_id:id, session:session.as_str().into(), domain:domain.as_str().into(), tool:tool.into(), summary:summary.into(), created:current.record.requested, expires:current.record.expires, status:current.record.status };
                bytes = bytes.checked_add(serde_json::to_vec(&row.to_value()).map_err(|_|Error::Invalid("approval_list_busy"))?.len()+1).ok_or(Error::Invalid("approval_list_busy"))?;
                if bytes > plugness_ir::ipc_wire::MAX_LINE_BYTES { return Err(Error::Invalid("approval_list_busy")); }
                rows.push(row);
            }
            tx.commit()?;
            Ok(rows)
        }).map_err(Error::Unauthorized)?
    }
    /// Observe an original Ask and persist a pending timeout atomically. A
    /// terminal row is accepted only with its unique matching decision audit.
    pub fn inspect_ask_approval(
        &mut self,
        domain: &DomainId,
        id: &ApprovalId,
        subject: &plugness_types::Sha256,
        clock: i64,
    ) -> Result<Inspection, Error> {
        self.check_domain(domain)?;
        if !(-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&clock) {
            return Err(Error::Invalid("invalid_approval_clock"));
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = loaded(&tx, domain, id.as_str())?;
        if current.record.kind != Kind::Ask {
            return Err(Error::Invalid("approval_kind_mismatch"));
        }
        if &current.record.subject_digest != subject {
            return Err(Error::Invalid("approval_subject_mismatch"));
        }
        if clock < current.record.decided.unwrap_or(current.record.requested) {
            return Err(Error::Invalid("approval_clock_regressed"));
        }
        let expired = clock >= current.record.expires;
        let (status, audit_seq) = if current.record.status == Status::Pending {
            if expired {
                let outcome = settle_pending_in(&tx, domain, id.as_str(), clock)?;
                (outcome.status, outcome.audit_seq)
            } else {
                (Status::Pending, id.sequence())
            }
        } else {
            (
                current.record.status,
                verified_decision_in(&tx, domain, &current)?,
            )
        };
        tx.commit()?;
        Ok(Inspection {
            status,
            expired,
            audit_seq,
        })
    }
    /// Consume only the originally held Ask, not Live changes or Claude retry
    /// grants. No operator identity string or caller-made receipt is accepted.
    pub fn consume_ask_approval(
        &mut self,
        domain: &DomainId,
        id: &ApprovalId,
        subject: &plugness_types::Sha256,
        clock: i64,
    ) -> Result<Consumption, Error> {
        self.check_domain(domain)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let before = loaded(&tx, domain, id.as_str())?;
        if before.record.kind != Kind::Ask {
            return Err(Error::Invalid("approval_kind_mismatch"));
        }
        let after = approval::consume(&before.record, subject, clock).map_err(Error::Invalid)?;
        let sequences = {
            let mut statement = tx.prepare("SELECT seq FROM trail WHERE domain=?1 AND type='approval_decision' AND json_extract(payload,'$.approval_id')=?2 ORDER BY seq DESC LIMIT 2")?;
            statement
                .query_map(params![domain.as_str(), id.as_str()], |row| {
                    row.get::<_, u64>(0)
                })?
                .collect::<Result<Vec<_>, _>>()?
        };
        if sequences.len() != 1
            || sequences[0] <= id.sequence()
            || before.decided_by.as_deref() != Some("operator")
        {
            return Err(Error::Invalid("approval_decision_audit_missing"));
        }
        let approval_seq = sequences[0];
        let audit = trail_store::read_in(&tx, domain, approval_seq)?
            .ok_or(Error::Invalid("approval_decision_audit_missing"))?;
        if audit["actor"] != "operator"
            || audit["time"].as_i64() != before.record.decided
            || audit["session"].as_str() != before.session.as_deref()
            || audit["task"].as_str() != before.task.as_deref()
            || audit["attempt"].as_str() != before.attempt.as_deref()
            || audit["live_revision"].as_u64() != Some(before.revision)
            || audit["payload"]["decided_by"] != "operator"
            || audit["payload"]["outcome"] != "approved"
            || audit["payload"]["subject_digest"] != subject.as_str()
        {
            return Err(Error::Invalid("approval_decision_audit_mismatch"));
        }
        let changed = tx.execute("UPDATE approvals SET status='consumed',consumed=?1 WHERE domain=?2 AND approval_id=?3 AND status='approved' AND consumed IS NULL AND subject_digest=?4 AND decided=?5 AND expires>?1", params![clock,domain.as_str(),id.as_str(),subject.as_str(),before.record.decided])?;
        if changed != 1 {
            return Err(Error::Invalid("approval_already_consumed"));
        }
        tx.commit()?;
        Ok(Consumption {
            id: id.as_str().into(),
            subject: after.subject_digest,
            consumed: clock,
            approval_seq,
        })
    }
    /// Authorization guard remains held through the synchronous SQLite commit.
    /// An unauthorized call neither changes state nor appends approval_decision.
    pub fn decide_approval(
        &mut self,
        domain: &DomainId,
        id: &ApprovalId,
        operator: &crate::operator_auth::Operator<'_>,
        decision: OperatorDecision,
        clock: i64,
    ) -> Result<Outcome, Error> {
        self.decide_approval_request(
            domain,
            id,
            operator,
            &OperatorRequest {
                decision,
                clock,
                reason: None,
                secrets: &[],
            },
        )
    }
    pub fn decide_approval_request(
        &mut self,
        domain: &DomainId,
        id: &ApprovalId,
        operator: &crate::operator_auth::Operator<'_>,
        request: &OperatorRequest<'_>,
    ) -> Result<Outcome, Error> {
        operator
            .run(|| {
                let clock = request.clock;
                let reason = request
                    .reason
                    .map(|reason| {
                        trail_mask::mask(&json!(reason), request.secrets).map_err(Error::Invalid)
                    })
                    .transpose()?;
                self.check_domain(domain)?;
                let tx = self
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                let before = loaded(&tx, domain, id.as_str())?;
                let response = match request.decision {
                    OperatorDecision::Approve => Response::Approve,
                    OperatorDecision::Deny => Response::Deny,
                };
                let after =
                    approval::respond(&before.record, response, clock).map_err(Error::Invalid)?;
                let actor = if after.status == Status::Timeout {
                    "plugness"
                } else {
                    "operator"
                };
                let outcome =
                    commit_decision_in(&tx, domain, before, after, clock, actor, reason.as_ref())?;
                tx.commit()?;
                Ok(outcome)
            })
            .map_err(Error::Unauthorized)?
    }
    /// The task whose unknown write this request is about.
    pub(crate) fn reconcile_request_task(
        &self,
        domain: &DomainId,
        id: &str,
    ) -> Result<Option<String>, Error> {
        use rusqlite::OptionalExtension;
        Ok(self
            .connection
            .query_row(
                "SELECT task_id FROM approvals WHERE domain=?1 AND approval_id=?2 AND kind='reconcile'",
                params![domain.as_str(), id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }
    /// Runtime-owned callback cancellation. Binding prevents applying a stale
    /// callback to a different request. This API never returns an allow grant.
    pub fn cancel_bound_approval(
        &mut self,
        domain: &DomainId,
        id: &ApprovalId,
        subject: &plugness_types::Sha256,
        clock: i64,
    ) -> Result<Outcome, Error> {
        self.check_domain(domain)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = loaded(&tx, domain, id.as_str())?;
        if &current.record.subject_digest != subject {
            return Err(Error::Invalid("approval_subject_mismatch"));
        }
        if matches!(current.record.status, Status::Timeout | Status::Cancelled) {
            // Another sweep may have won. Reuse only its verified denial audit,
            // never a bare table status or a claimed operator approval.
            let sequences = {
                let mut statement = tx.prepare("SELECT seq FROM trail WHERE domain=?1 AND type='approval_decision' AND json_extract(payload,'$.approval_id')=?2 ORDER BY seq DESC LIMIT 2")?;
                statement
                    .query_map(params![domain.as_str(), id.as_str()], |row| {
                        row.get::<_, u64>(0)
                    })?
                    .collect::<Result<Vec<_>, _>>()?
            };
            if sequences.len() != 1 || current.decided_by.as_deref() != Some("plugness") {
                return Err(Error::Invalid("approval_decision_audit_missing"));
            }
            let audit_seq = sequences[0];
            let audit = trail_store::read_in(&tx, domain, audit_seq)?
                .ok_or(Error::Invalid("approval_decision_audit_missing"))?;
            if audit["actor"] != "plugness"
                || audit["time"].as_i64() != current.record.decided
                || audit["session"].as_str() != current.session.as_deref()
                || audit["task"].as_str() != current.task.as_deref()
                || audit["attempt"].as_str() != current.attempt.as_deref()
                || audit["payload"]["decided_by"] != "plugness"
                || audit["payload"]["outcome"] != current.record.status.as_str()
                || audit["payload"]["subject_digest"] != subject.as_str()
            {
                return Err(Error::Invalid("approval_decision_audit_mismatch"));
            }
            tx.commit()?;
            return Ok(Outcome {
                approval_id: id.as_str().into(),
                status: current.record.status,
                audit_seq,
            });
        }
        let outcome = settle_pending_in(&tx, domain, id.as_str(), clock)?;
        tx.commit()?;
        Ok(outcome)
    }
    /// One bounded transactional sweep. Runtime schedules this using monotonic
    /// waits; wall-clock rollback errors do not authorize an outstanding call.
    pub fn expire_approvals(
        &mut self,
        domain: &DomainId,
        clock: i64,
        limit: u32,
    ) -> Result<Batch, Error> {
        self.settle_approvals(domain, None, clock, limit)
    }
    /// On stop/cancel/end, call until remaining=false before declaring all rows
    /// settled. The runtime must independently refuse any open host requests.
    pub fn cancel_session_approvals(
        &mut self,
        domain: &DomainId,
        session: &Name,
        clock: i64,
        limit: u32,
    ) -> Result<Batch, Error> {
        self.settle_approvals(domain, Some(session), clock, limit)
    }
    fn settle_approvals(
        &mut self,
        domain: &DomainId,
        session: Option<&Name>,
        clock: i64,
        limit: u32,
    ) -> Result<Batch, Error> {
        self.check_domain(domain)?;
        if !(-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&clock) || !(1..=1000).contains(&limit)
        {
            return Err(Error::Invalid("invalid_approval_sweep"));
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let ids = {
            let mut statement = tx.prepare("SELECT approval_id FROM approvals WHERE domain=?1 AND status='pending' AND ((?2 IS NULL AND expires<=?3) OR (?2 IS NOT NULL AND session_id=?2)) ORDER BY expires,approval_id LIMIT ?4")?;
            statement
                .query_map(
                    params![domain.as_str(), session.map(Name::as_str), clock, limit],
                    |row| row.get::<_, String>(0),
                )?
                .collect::<Result<Vec<_>, _>>()?
        };
        let changed = ids
            .iter()
            .map(|id| settle_pending_in(&tx, domain, id, clock))
            .collect::<Result<Vec<_>, _>>()?;
        let remaining:bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM approvals WHERE domain=?1 AND status='pending' AND ((?2 IS NULL AND expires<=?3) OR (?2 IS NOT NULL AND session_id=?2)))",params![domain.as_str(),session.map(Name::as_str),clock],|row|row.get(0))?;
        tx.commit()?;
        Ok(Batch { changed, remaining })
    }
}
