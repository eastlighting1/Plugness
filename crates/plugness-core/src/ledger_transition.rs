//! Trusted core Ledger entry points. No event is deserialized from agent input.
//! All mutations and audit records share one immediate writer transaction.
use crate::{
    session_store::{self, Error, Task},
    sqlite_store::Store,
    trail_store,
};
use plugness_ir::trail_record::Event as TrailEvent;
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Value, json};

fn settle_task_approvals(
    tx: &Transaction<'_>,
    domain: &DomainId,
    task: &str,
    clock: i64,
) -> Result<(), Error> {
    let ids = {
        let mut statement=tx.prepare("SELECT approval_id FROM approvals WHERE domain=?1 AND task_id=?2 AND status='pending' ORDER BY requested,approval_id")?;
        statement
            .query_map(params![domain.as_str(), task], |row| {
                row.get::<_, String>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?
    };
    for id in ids {
        crate::approval_lifecycle::settle_pending_in(tx, domain, &id, clock)
            .map_err(|_| Error::Rejected("approval_settlement_failed"))?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub enum Actor {
    Core,
    Operator,
    Coordinator { epoch: u64 },
}
impl Actor {
    fn name(&self) -> &'static str {
        match self {
            Self::Core => "plugness",
            Self::Operator => "operator",
            Self::Coordinator { .. } => "agent",
        }
    }
}
#[derive(Clone, Debug)]
pub enum Event {
    LeaseExpired {
        max_attempts: u64,
        not_before: i64,
    },
    Wait {
        owner: String,
        reason: String,
        deadline: Option<i64>,
    },
    Resume {
        owner: String,
        event: String,
        budget_open: bool,
        stop_set: bool,
    },
    ReportDone {
        attempt: String,
        contract_version: u64,
        summary: String,
        artifacts: Vec<String>,
        evidence: Value,
    },
    CheckRetry {
        attempt: String,
        retry_limit: u64,
        feedback: String,
    },
    RequestChanges {
        mode: String,
        feedback: String,
    },
    CheckFailed {
        attempt: String,
        retry_limit: u64,
        persistent_error: bool,
    },
    Accept {
        attempt: String,
        artifact_version: String,
        check_result_ref: u64,
        rationale: String,
        auto_accept: bool,
    },
    WriteUnconfirmed,
    Reconciled,
    ReconcileTimedOut,
    FailRunning {
        reason: String,
        max_attempts: u64,
    },
    Cancel {
        reason: String,
    },
    HostTerminated {
        max_attempts: u64,
        not_before: i64,
    },
    WaitExpired {
        host_gone: bool,
    },
    HostLost {
        confirmed_absent: bool,
        max_attempts: u64,
        not_before: i64,
    },
}
pub struct TransitionRequest<'a> {
    pub task_id: &'a str,
    pub clock: i64,
    pub actor: Actor,
    pub event: Event,
}
fn reject(cause: &'static str) -> Error {
    Error::Rejected(cause)
}
fn state(task: &Task, expected: &str) -> Result<(), Error> {
    if task.state != expected {
        Err(reject("undefined_transition"))
    } else {
        Ok(())
    }
}
// Keep the owning transaction and each immutable Trail coordinate explicit.
#[allow(clippy::too_many_arguments)]
fn audit(
    tx: &Transaction<'_>,
    domain: &DomainId,
    task: &str,
    attempt: Option<&str>,
    actor: &Actor,
    kind: &str,
    payload: Value,
    clock: i64,
) -> Result<Value, Error> {
    Ok(trail_store::append_in(
        tx,
        domain,
        &TrailEvent {
            kind: kind.into(),
            time: clock,
            session: None,
            task: Some(task.into()),
            attempt: attempt.map(str::to_owned),
            actor: actor.name().into(),
            live_revision: 0,
            payload,
        },
    )?)
}
fn attempt(
    tx: &Transaction<'_>,
    domain: &DomainId,
    task: &Task,
    id: &str,
) -> Result<(u64, u64), Error> {
    let row:Option<(u64,u64)>=tx.query_row("SELECT contract_version,check_failures FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND ended IS NULL",params![domain.as_str(),task.id,id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    let row = row.ok_or_else(|| reject("stale_attempt"))?;
    if row.0 != task.contract_version {
        return Err(reject("stale_contract"));
    }
    Ok(row)
}
/// What an Agent says about its own work before its turn ends.
pub(crate) struct AgentReport<'a> {
    pub task_id: &'a str,
    pub session: &'a str,
    pub attempt: &'a str,
    pub contract_version: u64,
    pub summary: &'a str,
    /// Artifact keys of the task, or paths in the Workcell.
    pub artifacts: &'a [String],
    pub evidence: &'a Value,
    pub live_revision: u64,
    pub clock: i64,
}
impl Store {
    /// Record the completion report of a running attempt. The state does not
    /// change: the owning run delivers the finished turn and makes T06 there,
    /// so a report can neither skip the Output Check nor end the session. It is
    /// not a submission: `multiagent_collect` must not show unchecked work.
    pub(crate) fn record_agent_report(
        &mut self,
        domain: &DomainId,
        report: &AgentReport<'_>,
    ) -> Result<Task, Error> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let task = session_store::read(&tx, domain, report.task_id)?;
        state(&task, "running")?;
        attempt(&tx, domain, &task, report.attempt)?;
        if report.contract_version != task.contract_version {
            return Err(reject("stale_contract"));
        }
        if report.summary.is_empty()
            || report.evidence.is_null()
            || report
                .artifacts
                .iter()
                .any(|path| path.parse::<plugness_types::ProjectPath>().is_err())
        {
            return Err(reject("bad_report_format"));
        }
        trail_store::append_in(
            &tx,
            domain,
            &TrailEvent {
                kind: "message".into(),
                time: report.clock,
                session: Some(report.session.into()),
                task: Some(report.task_id.into()),
                attempt: Some(report.attempt.into()),
                actor: "agent".into(),
                live_revision: report.live_revision,
                payload: json!({"type":"report","summary":report.summary,
                    "artifacts":report.artifacts,"evidence":report.evidence}),
            },
        )?;
        tx.commit()?;
        Ok(task)
    }
}
fn unmatched(tx: &Transaction<'_>, domain: &DomainId, task: &str) -> Result<bool, Error> {
    Ok(tx.query_row("SELECT EXISTS(SELECT 1 FROM trail i WHERE i.domain=?1 AND i.task=?2 AND i.type='write_intent' AND NOT EXISTS(SELECT 1 FROM trail r WHERE r.domain=i.domain AND r.task=i.task AND r.type='write_result' AND json_extract(r.payload,'$.idempotency_key')=json_extract(i.payload,'$.idempotency_key')))",params![domain.as_str(),task],|r|r.get(0))?)
}
fn lease(
    tx: &Transaction<'_>,
    domain: &DomainId,
    task: &str,
    owner: Option<&str>,
    clock: i64,
) -> Result<(String, i64), Error> {
    let row:Option<(String,i64)>=tx.query_row("SELECT owner,expires FROM leases WHERE domain=?1 AND task_id=?2 AND released IS NULL ORDER BY granted DESC LIMIT 1",params![domain.as_str(),task],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    row.filter(|(o, e)| *e > clock && owner.is_none_or(|expected| o == expected))
        .ok_or_else(|| reject("lease_lost"))
}
fn finish(
    tx: &Transaction<'_>,
    domain: &DomainId,
    task: &str,
    clock: i64,
    outcome: &str,
    reason: &str,
) -> Result<(), Error> {
    tx.execute(
        "UPDATE attempts SET ended=?3,outcome=?4 WHERE domain=?1 AND task_id=?2 AND ended IS NULL",
        params![domain.as_str(), task, clock, outcome],
    )?;
    tx.execute("UPDATE leases SET released=?3,release_reason=?4 WHERE domain=?1 AND task_id=?2 AND released IS NULL",params![domain.as_str(),task,clock,reason])?;
    Ok(())
}

/// Bind acceptance to current indexed immutable files, not a producer's hash assertion.
fn verify_artifacts(
    tx: &Transaction<'_>,
    domain: &DomainId,
    task: &str,
    attempt: &str,
    expected: &str,
) -> Result<(), Error> {
    let keys: String = tx.query_row(
        "SELECT artifact_keys FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3",
        params![domain.as_str(), task, attempt],
        |r| r.get(0),
    )?;
    let keys: Vec<String> = serde_json::from_str(&keys).map_err(|_| reject("bad_report_format"))?;
    if keys.is_empty() {
        return Err(reject("artifact_missing"));
    }
    let database = tx.path().ok_or_else(|| reject("artifact_unavailable"))?;
    let root = std::path::Path::new(database)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .ok_or_else(|| reject("artifact_unavailable"))?;
    let root = root
        .canonicalize()
        .map_err(|_| reject("artifact_unavailable"))?;
    let mut manifest = Vec::new();
    for key in keys {
        let row:Option<(u64,String,u64,String,u64)>=tx.query_row("SELECT a.version,a.checksum,a.size,a.location,(SELECT MAX(b.version) FROM artifact_index b WHERE b.domain=a.domain AND b.task_id=a.task_id AND lower(b.name)=lower(a.name)) FROM artifact_index a WHERE a.domain=?1 AND a.task_id=?2 AND a.attempt_id=?3 AND a.key=?4",params![domain.as_str(),task,attempt,key],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
        let (version, checksum, size, location, latest) =
            row.ok_or_else(|| reject("artifact_missing"))?;
        if version != latest {
            return Err(reject("version_mismatch"));
        }
        let relative = location
            .parse()
            .map_err(|_| reject("artifact_invalid_path"))?;
        let bytes = crate::apply_backup::observe(&root, &relative, size.saturating_add(1))
            .map_err(|_| reject("artifact_unavailable"))?
            .ok_or_else(|| reject("artifact_missing"))?;
        if bytes.len() as u64 != size
            || format!("sha256:{}", plugness_ir::canonical::sha256_hex(&bytes)) != checksum
        {
            return Err(reject("artifact_checksum_mismatch"));
        }
        manifest.push(json!({"key":key,"version":version,"checksum":checksum}));
    }
    let actual = artifact_version(&manifest)?;
    if actual != expected.trim_start_matches("sha256:") {
        return Err(reject("version_mismatch"));
    }
    Ok(())
}
/// Canonical version binding shared by the delivery plan and durable acceptance.
pub fn artifact_version(records: &[Value]) -> Result<String, Error> {
    if records.is_empty() {
        return Err(Error::InvalidInput);
    }
    let mut records = records.to_vec();
    records.sort_by(|a, b| a["key"].as_str().cmp(&b["key"].as_str()));
    if records.len() == 1 {
        Ok(records[0]["checksum"]
            .as_str()
            .ok_or(Error::InvalidInput)?
            .trim_start_matches("sha256:")
            .to_owned())
    } else {
        Ok(plugness_ir::canonical::sha256_hex(
            &plugness_ir::canonical::to_vec(&json!(records)).map_err(|_| Error::InvalidInput)?,
        ))
    }
}
impl Store {
    pub fn record_ledger_check(
        &mut self,
        domain: &DomainId,
        task_id: &str,
        attempt_id: &str,
        artifact_version: &str,
        result: &str,
        clock: i64,
    ) -> Result<u64, Error> {
        self.check_domain(domain)?;
        if !session_store::time(clock)
            || artifact_version.is_empty()
            || !["pass", "fail", "error"].contains(&result)
        {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let task = session_store::read(&tx, domain, task_id)?;
        let latest:i64=tx.query_row("SELECT COALESCE(MAX(last_heartbeat),0) FROM attempts WHERE domain=?1 AND task_id=?2 AND ended IS NULL",params![domain.as_str(),task_id],|r|r.get(0))?;
        if clock < task.updated || clock < latest {
            return Err(reject("clock_backwards"));
        }
        state(&task, "checking")?;
        attempt(&tx, domain, &task, attempt_id)?;
        let next: u64 = tx.query_row(
            "SELECT COALESCE(MAX(seq),0)+1 FROM trail WHERE domain=?1",
            [domain.as_str()],
            |r| r.get(0),
        )?;
        audit(
            &tx,
            domain,
            task_id,
            Some(attempt_id),
            &Actor::Core,
            "check_result",
            json!({"result":result,"artifact_version":artifact_version,"check_result_ref":next}),
            clock,
        )?;
        tx.commit()?;
        Ok(next)
    }
    pub fn heartbeat_lease(
        &mut self,
        domain: &DomainId,
        task_id: &str,
        owner: &str,
        clock: i64,
    ) -> Result<i64, Error> {
        self.check_domain(domain)?;
        if !session_store::time(clock) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let task = session_store::read(&tx, domain, task_id)?;
        if ![
            "claimed",
            "running",
            "waiting",
            "checking",
            "reconcile",
            "cancelling",
        ]
        .contains(&task.state.as_str())
        {
            return Err(reject("lease_lost"));
        }
        lease(&tx, domain, task_id, Some(owner), clock)?;
        let latest:i64=tx.query_row("SELECT COALESCE(MAX(last_heartbeat),0) FROM attempts WHERE domain=?1 AND task_id=?2 AND ended IS NULL",params![domain.as_str(),task_id],|r|r.get(0))?;
        if clock < task.updated || clock < latest {
            return Err(reject("clock_backwards"));
        }
        let duration:i64=tx.query_row("SELECT lease_ms FROM leases WHERE domain=?1 AND task_id=?2 AND owner=?3 AND released IS NULL ORDER BY granted DESC LIMIT 1",params![domain.as_str(),task_id,owner],|r|r.get(0))?;
        let expires = clock
            .checked_add(duration)
            .filter(|n| session_store::time(*n))
            .ok_or(Error::InvalidInput)?;
        tx.execute("UPDATE leases SET expires=?4 WHERE domain=?1 AND task_id=?2 AND owner=?3 AND released IS NULL",params![domain.as_str(),task_id,owner,expires])?;
        if matches!(task.state.as_str(), "claimed" | "running" | "waiting") {
            tx.execute(
                "UPDATE tasks SET lease_expires=?3 WHERE domain=?1 AND task_id=?2",
                params![domain.as_str(), task_id, expires],
            )?;
        }
        tx.execute("UPDATE attempts SET last_heartbeat=?3 WHERE domain=?1 AND task_id=?2 AND ended IS NULL",params![domain.as_str(),task_id,clock])?;
        tx.commit()?;
        Ok(expires)
    }
    /// Sweeping never guesses that a host is dead. Claimed leases can requeue;
    /// running tasks are returned to the driver for confirmed recovery.
    pub fn sweep_leases(
        &mut self,
        domain: &DomainId,
        clock: i64,
        max_attempts: u64,
        backoff_ms: i64,
    ) -> Result<Vec<String>, Error> {
        self.check_domain(domain)?;
        if !session_store::time(clock) || backoff_ms < 0 {
            return Err(Error::InvalidInput);
        }
        let next = clock
            .checked_add(backoff_ms)
            .filter(|n| session_store::time(*n))
            .ok_or(Error::InvalidInput)?;
        let rows: Vec<(String, String)> = {
            let mut stmt=self.connection.prepare("SELECT DISTINCT t.task_id,t.state FROM tasks t JOIN leases l ON t.domain=l.domain AND t.task_id=l.task_id WHERE t.domain=?1 AND t.state IN ('claimed','running','waiting','checking','reconcile','cancelling') AND l.released IS NULL AND l.expires<=?2 ORDER BY t.task_id")?;
            stmt.query_map(params![domain.as_str(), clock], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<Result<_, _>>()?
        };
        let mut recovery = Vec::new();
        for (task, state) in rows {
            if state != "claimed" {
                recovery.push(task);
            } else {
                match self.ledger_transition(
                    domain,
                    &TransitionRequest {
                        task_id: &task,
                        clock,
                        actor: Actor::Core,
                        event: Event::LeaseExpired {
                            max_attempts,
                            not_before: next,
                        },
                    },
                ) {
                    Ok(_) => {}
                    Err(Error::Rejected("undefined_transition" | "lease_not_expired")) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(recovery)
    }
    /// The lease of this attempt ran out, because the computer slept or the
    /// launcher stood still, and its host is confirmed to be gone. Nobody is at
    /// fault, so the task waits for another attempt. A task that another launcher
    /// took in the meantime is left alone.
    pub fn release_lost_lease(
        &mut self,
        domain: &DomainId,
        task_id: &str,
        attempt: &str,
        clock: i64,
    ) -> Result<(), Error> {
        let task = self.session_task(domain, task_id)?;
        let active: Option<String> = self
            .connection
            .query_row(
                "SELECT attempt_id FROM attempts WHERE domain=?1 AND task_id=?2 AND ended IS NULL",
                params![domain.as_str(), task_id],
                |r| r.get(0),
            )
            .optional()?;
        if active.as_deref() != Some(attempt) {
            return Ok(());
        }
        let clock = clock.max(task.updated);
        let event = match task.state.as_str() {
            "running" => Event::HostLost {
                confirmed_absent: true,
                max_attempts: task.attempt_count.saturating_add(1),
                not_before: clock,
            },
            "waiting" => Event::WaitExpired { host_gone: true },
            _ => return Ok(()),
        };
        let mut send = |event| {
            self.ledger_transition(
                domain,
                &TransitionRequest {
                    task_id,
                    clock,
                    actor: Actor::Core,
                    event,
                },
            )
        };
        match send(event) {
            Err(Error::Rejected("write_unresolved")) => send(Event::WriteUnconfirmed),
            result => result,
        }
        .map(|_| ())
    }
    pub fn ledger_transition(
        &mut self,
        domain: &DomainId,
        request: &TransitionRequest<'_>,
    ) -> Result<Task, Error> {
        self.check_domain(domain)?;
        if !session_store::id(request.task_id) || !session_store::time(request.clock) {
            return Err(Error::InvalidInput);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = transition_in(&tx, domain, request)?;
        tx.commit()?;
        Ok(result)
    }
}
pub(crate) fn transition_in(
    tx: &Transaction<'_>,
    domain: &DomainId,
    request: &TransitionRequest<'_>,
) -> Result<Task, Error> {
    if !session_store::id(request.task_id) || !session_store::time(request.clock) {
        return Err(Error::InvalidInput);
    }
    let before = session_store::read(tx, domain, request.task_id)?;
    if request.clock < before.updated {
        return Err(reject("clock_backwards"));
    }
    if let Actor::Coordinator { epoch } = request.actor {
        let root_epoch:u64=tx.query_row("WITH RECURSIVE ancestry(task_id,parent_task_id,epoch) AS (SELECT task_id,parent_task_id,epoch FROM tasks WHERE domain=?1 AND task_id=?2 UNION ALL SELECT t.task_id,t.parent_task_id,t.epoch FROM tasks t JOIN ancestry a ON t.task_id=a.parent_task_id WHERE t.domain=?1) SELECT epoch FROM ancestry WHERE parent_task_id IS NULL",params![domain.as_str(),request.task_id],|r|r.get(0))?;
        if epoch != root_epoch {
            return Err(reject("stale_coordinator"));
        }
    }
    let mut reason = None;
    let mut not_before = None;
    let mut deadline = None;
    let (to, trigger) = match &request.event {
        Event::LeaseExpired {
            max_attempts,
            not_before: next,
        } => {
            state(&before, "claimed")?;
            if before.lease_expires.is_none_or(|n| n > request.clock) {
                return Err(reject("lease_not_expired"));
            }
            not_before = Some(*next);
            finish(
                tx,
                domain,
                request.task_id,
                request.clock,
                "aborted",
                "lease_expired",
            )?;
            if before.attempt_count >= *max_attempts {
                reason = Some("retries_exhausted".into());
                ("failed", "T19")
            } else {
                ("queued", "T03")
            }
        }
        Event::Wait {
            owner,
            reason: why,
            deadline: until,
        } => {
            state(&before, "running")?;
            if ![
                "approval",
                "input",
                "paused",
                "budget_exhausted",
                "dependency",
            ]
            .contains(&why.as_str())
            {
                return Err(reject("bad_reason"));
            }
            lease(tx, domain, request.task_id, Some(owner), request.clock)?;
            if why == "approval" {
                let pending:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM approvals WHERE domain=?1 AND task_id=?2 AND status='pending' AND expires>?3)",params![domain.as_str(),request.task_id,request.clock],|r|r.get(0))?;
                if !pending {
                    return Err(reject("approval_missing"));
                }
            }
            if matches!(why.as_str(), "input" | "budget_exhausted") && until.is_none() {
                return Err(reject("bad_deadline"));
            }
            deadline = *until;
            reason = Some(why.clone());
            ("waiting", "T04")
        }
        Event::Resume {
            owner,
            event,
            budget_open,
            stop_set,
        } => {
            state(&before, "waiting")?;
            if *stop_set {
                return Err(reject("stopped"));
            }
            let expected = match before.reason.as_deref() {
                Some("input") => "input",
                Some("approval") => "approval",
                Some("paused") => "resume",
                Some("budget_exhausted") => "budget_raise",
                Some("dependency") => "dependency",
                _ => return Err(reject("event_mismatch")),
            };
            if event != expected {
                return Err(reject("event_mismatch"));
            }
            if expected == "budget_raise" && !*budget_open {
                return Err(reject("budget_closed"));
            }
            if expected == "approval" {
                // A refused or expired question also ends the wait: the Agent gets the
                // refusal of that call and goes on.
                let approved:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM approvals WHERE domain=?1 AND task_id=?2 AND kind='ask' AND status!='pending') AND NOT EXISTS(SELECT 1 FROM approvals WHERE domain=?1 AND task_id=?2 AND kind='ask' AND status='pending' AND expires>?3)",params![domain.as_str(),request.task_id,request.clock],|r|r.get(0))?;
                if !approved {
                    return Err(reject("approval_missing"));
                }
            }
            lease(tx, domain, request.task_id, Some(owner), request.clock)?;
            ("running", "T05")
        }
        Event::ReportDone {
            attempt: id,
            contract_version,
            summary,
            artifacts,
            evidence,
        } => {
            state(&before, "running")?;
            attempt(tx, domain, &before, id)?;
            if *contract_version != before.contract_version {
                return Err(reject("stale_contract"));
            }
            let prefix = format!("{}/{}/", domain.as_str(), request.task_id);
            if summary.is_empty()
                || evidence.is_null()
                || artifacts.iter().any(|key| {
                    !key.starts_with(&prefix)
                        || key[prefix.len()..].is_empty()
                        || key
                            .split('/')
                            .any(|s| s == ".." || s == "." || s.is_empty())
                })
            {
                return Err(reject("bad_report_format"));
            }
            tx.execute("UPDATE attempts SET artifact_keys=?4 WHERE domain=?1 AND task_id=?2 AND attempt_id=?3",params![domain.as_str(),request.task_id,id,serde_json::to_string(artifacts).unwrap()])?;
            audit(
                tx,
                domain,
                request.task_id,
                Some(id),
                &request.actor,
                "message",
                json!({"type":"submit","summary":summary,"artifacts":artifacts,"evidence":evidence}),
                request.clock,
            )?;
            ("checking", "T06")
        }
        Event::CheckRetry {
            attempt: id,
            retry_limit,
            feedback,
        } => {
            state(&before, "checking")?;
            let (_, failures) = attempt(tx, domain, &before, id)?;
            if failures >= *retry_limit {
                return Err(reject("retry_limit_reached"));
            }
            tx.execute("UPDATE attempts SET check_failures=check_failures+1 WHERE domain=?1 AND attempt_id=?2",params![domain.as_str(),id])?;
            audit(
                tx,
                domain,
                request.task_id,
                Some(id),
                &request.actor,
                "message",
                json!({"type":"feedback","text":feedback}),
                request.clock,
            )?;
            ("running", "T07")
        }
        Event::RequestChanges { mode, feedback } => {
            state(&before, "checking")?;
            if !matches!(mode.as_str(), "add" | "replace") {
                return Err(reject("bad_mode"));
            }
            tx.execute("UPDATE tasks SET contract_version=contract_version+1 WHERE domain=?1 AND task_id=?2",params![domain.as_str(),request.task_id])?;
            audit(
                tx,
                domain,
                request.task_id,
                None,
                &request.actor,
                "message",
                json!({"type":"amend","mode":mode,"changes":feedback}),
                request.clock,
            )?;
            ("running", "T07")
        }
        Event::CheckFailed {
            attempt: id,
            retry_limit,
            persistent_error,
        } => {
            state(&before, "checking")?;
            let (_, failures) = attempt(tx, domain, &before, id)?;
            if failures < *retry_limit && !*persistent_error {
                return Err(reject("retries_remaining"));
            }
            reason = Some(
                if *persistent_error {
                    "check_error"
                } else {
                    "check_failed"
                }
                .into(),
            );
            if *persistent_error {
                let expires = request
                    .clock
                    .checked_add(600000)
                    .filter(|n| session_store::time(*n))
                    .ok_or(Error::InvalidInput)?;
                let approval_seq=trail_store::next_sequence_in(tx,domain)?;
                let approval_id=plugness_ir::approval::ApprovalId::from_sequence(approval_seq)
                    .map_err(|_|Error::InvalidInput)?.as_str().to_owned();
                let subject_digest=plugness_ir::canonical::sha256_hex(&plugness_ir::canonical::to_vec(&json!({"task":request.task_id,"attempt":id,"reason":"check_error","requested":request.clock})).map_err(|_|Error::InvalidInput)?);
                tx.execute("INSERT INTO approvals(domain,approval_id,kind,task_id,status,subject_digest,subject_summary,requested,expires) VALUES(?1,?2,'ask',?3,'pending',?4,'Output Check error',?5,?6)",params![domain.as_str(),approval_id,request.task_id,subject_digest,request.clock,expires])?;
                audit(
                    tx,
                    domain,
                    request.task_id,
                    Some(id),
                    &Actor::Core,
                    "approval_request",
                    json!({"approval_id":approval_id,"kind":"ask","subject_digest":subject_digest,
                        "summary":"Output Check error","expires":expires,"reason":"check_error"}),
                    request.clock,
                )?;
            }
            finish(
                tx,
                domain,
                request.task_id,
                request.clock,
                "submitted",
                reason.as_deref().unwrap(),
            )?;
            ("failed", "T09")
        }
        Event::Accept {
            attempt: id,
            artifact_version,
            check_result_ref,
            rationale,
            auto_accept,
        } => {
            state(&before, "checking")?;
            attempt(tx, domain, &before, id)?;
            if matches!(request.actor, Actor::Core) && !*auto_accept {
                return Err(reject("acceptance_invalid"));
            }
            let check:Option<String>=tx.query_row("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND type='check_result' ORDER BY seq DESC LIMIT 1",params![domain.as_str(),request.task_id,id],|r|r.get(0)).optional()?;
            let value: Value = check
                .and_then(|s| serde_json::from_str(&s).ok())
                .ok_or_else(|| reject("check_not_pass"))?;
            if value["result"] != "pass" {
                return Err(reject("check_not_pass"));
            }
            if value["artifact_version"] != *artifact_version
                || value["check_result_ref"] != *check_result_ref
            {
                return Err(reject("version_mismatch"));
            }
            verify_artifacts(tx, domain, request.task_id, id, artifact_version)?;
            audit(
                tx,
                domain,
                request.task_id,
                Some(id),
                &request.actor,
                "acceptance",
                json!({"attempt_id":id,"artifact_version":artifact_version,"check_result_ref":check_result_ref,"accepted_by":request.actor.name(),"rationale":rationale,"auto_accept":auto_accept}),
                request.clock,
            )?;
            finish(
                tx,
                domain,
                request.task_id,
                request.clock,
                "submitted",
                "accepted",
            )?;
            ("done", "T08")
        }
        Event::WriteUnconfirmed => {
            state(&before, "running")?;
            if !unmatched(tx, domain, request.task_id)? {
                return Err(reject("no_unmatched_write"));
            }
            reason = Some("write_unconfirmed".into());
            ("reconcile", "T10")
        }
        Event::Reconciled | Event::ReconcileTimedOut => {
            state(&before, "reconcile")?;
            if matches!(request.event, Event::ReconcileTimedOut) {
                let expired:Option<(String,String)>=tx.query_row("SELECT approval_id,status FROM approvals WHERE domain=?1 AND task_id=?2 AND kind='reconcile' AND CAST(substr(approval_id,5) AS INTEGER)>COALESCE((SELECT MAX(seq) FROM trail WHERE domain=?1 AND task=?2 AND type='state_transition' AND json_extract(payload,'$.trigger') IN ('T10','T23')),0) AND (status='timeout' OR (status='pending' AND expires<=?3)) ORDER BY CAST(substr(approval_id,5) AS INTEGER) DESC LIMIT 1",params![domain.as_str(),request.task_id,request.clock],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
                let Some((id, status)) = expired else {
                    return Err(reject("reconcile_not_timed_out"));
                };
                if status == "pending" {
                    crate::approval_lifecycle::settle_pending_in(tx, domain, &id, request.clock)
                        .map_err(|_| reject("approval_settlement_failed"))?;
                }
            }
            if matches!(request.event, Event::Reconciled) && unmatched(tx, domain, request.task_id)?
            {
                return Err(reject("write_unresolved"));
            }
            if matches!(request.event, Event::Reconciled) {
                let ids = {
                    let mut q=tx.prepare("SELECT approval_id FROM approvals WHERE domain=?1 AND task_id=?2 AND kind='reconcile' AND status='pending'")?;
                    q.query_map(params![domain.as_str(), request.task_id], |r| {
                        r.get::<_, String>(0)
                    })?
                    .collect::<Result<Vec<_>, _>>()?
                };
                for id in ids {
                    crate::approval_lifecycle::settle_pending_in(tx, domain, &id, request.clock)
                        .map_err(|_| reject("approval_settlement_failed"))?;
                }
            }
            let cancelled:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM trail WHERE domain=?1 AND task=?2 AND type='state_transition' AND json_extract(payload,'$.trigger')='T23')",params![domain.as_str(),request.task_id],|r|r.get(0))?;
            if cancelled {
                reason = Some("cancelled".into());
                finish(
                    tx,
                    domain,
                    request.task_id,
                    request.clock,
                    "aborted",
                    "cancelled",
                )?;
                ("cancelled", "T24")
            } else if matches!(request.event, Event::ReconcileTimedOut) {
                reason = Some("unreconciled".into());
                finish(
                    tx,
                    domain,
                    request.task_id,
                    request.clock,
                    "lost",
                    "unreconciled",
                )?;
                ("failed", "T12")
            } else {
                if unmatched(tx, domain, request.task_id)? {
                    return Err(reject("write_unresolved"));
                }
                ("running", "T11")
            }
        }
        Event::FailRunning {
            reason: why,
            max_attempts,
        } => {
            state(&before, "running")?;
            if ![
                "no_progress",
                "max_turns",
                "host_lost",
                "apply_failed",
                "retries_exhausted",
                "setup_failed",
            ]
            .contains(&why.as_str())
            {
                return Err(reject("bad_reason"));
            }
            if why == "host_lost" && before.attempt_count < *max_attempts {
                return Err(reject("retries_remaining"));
            }
            reason = Some(why.clone());
            finish(
                tx,
                domain,
                request.task_id,
                request.clock,
                if why == "host_lost" {
                    "lost"
                } else {
                    "aborted"
                },
                why,
            )?;
            ("failed", "T13")
        }
        Event::Cancel { reason: why } => {
            let trigger = match before.state.as_str() {
                "queued" => "T14",
                "claimed" => "T15",
                "running" => "T16",
                "waiting" => "T17",
                _ => return Err(reject("cancel_not_allowed")),
            };
            if !["cancel_requested", "stopped", "stalled"].contains(&why.as_str()) {
                return Err(reject("bad_reason"));
            }
            reason = Some(why.clone());
            settle_task_approvals(tx, domain, request.task_id, request.clock)?;
            if before.state == "claimed" {
                tx.execute("UPDATE leases SET released=?3,release_reason='cancel' WHERE domain=?1 AND task_id=?2 AND released IS NULL",params![domain.as_str(),request.task_id,request.clock])?;
            }
            ("cancelling", trigger)
        }
        Event::HostTerminated {
            max_attempts,
            not_before: next,
        } => {
            state(&before, "cancelling")?;
            if unmatched(tx, domain, request.task_id)? {
                reason = Some("write_unconfirmed".into());
                ("reconcile", "T23")
            } else if before.reason.as_deref() == Some("stalled") {
                not_before = Some(*next);
                finish(
                    tx,
                    domain,
                    request.task_id,
                    request.clock,
                    "aborted",
                    "stalled",
                )?;
                if before.attempt_count < *max_attempts {
                    ("queued", "T22")
                } else {
                    reason = Some("retries_exhausted".into());
                    ("failed", "T25")
                }
            } else {
                finish(
                    tx,
                    domain,
                    request.task_id,
                    request.clock,
                    "aborted",
                    "cancelled",
                )?;
                ("cancelled", "T18")
            }
        }
        Event::WaitExpired { host_gone } => {
            state(&before, "waiting")?;
            let until: Option<i64> = tx.query_row(
                "SELECT waiting_deadline FROM tasks WHERE domain=?1 AND task_id=?2",
                params![domain.as_str(), request.task_id],
                |r| r.get(0),
            )?;
            if !*host_gone && until.is_none_or(|t| t > request.clock) {
                return Err(reject("deadline_not_expired"));
            }
            reason = Some(
                if *host_gone {
                    "host_lost"
                } else if before.reason.as_deref() == Some("input") {
                    "input_timeout"
                } else {
                    "budget_exhausted"
                }
                .into(),
            );
            finish(
                tx,
                domain,
                request.task_id,
                request.clock,
                "lost",
                reason.as_deref().unwrap(),
            )?;
            settle_task_approvals(tx, domain, request.task_id, request.clock)?;
            ("failed", "T20")
        }
        Event::HostLost {
            confirmed_absent,
            max_attempts,
            not_before: next,
        } => {
            state(&before, "running")?;
            if !*confirmed_absent {
                return Err(reject("host_not_confirmed_absent"));
            }
            if unmatched(tx, domain, request.task_id)? {
                reason=Some("write_unconfirmed".into());
                ("reconcile","T10")
            } else {
            let exhausted = before.attempt_count >= *max_attempts;
            reason = Some(if exhausted { "retries_exhausted" } else { "host_lost" }.into());
            if !exhausted { not_before = Some(*next); }
            finish(
                tx,
                domain,
                request.task_id,
                request.clock,
                "lost",
                reason.as_deref().unwrap(),
            )?;
            if exhausted { ("failed", "T13") } else { ("queued", "T21") }
            }
        }
    };
    if not_before.is_some_and(|n| !session_store::time(n) || n < request.clock)
        || deadline.is_some_and(|n| !session_store::time(n) || n < request.clock)
    {
        return Err(Error::InvalidInput);
    }
    let binding = if matches!(to, "running" | "waiting") {
        Some(lease(tx, domain, request.task_id, None, request.clock)?)
    } else {
        None
    };
    tx.execute("UPDATE tasks SET state=?3,reason=?4,updated=?5,waiting_deadline=?6,not_before=COALESCE(?7,not_before),lease_owner=?8,lease_expires=?9 WHERE domain=?1 AND task_id=?2",params![domain.as_str(),request.task_id,to,reason,request.clock,deadline,not_before,binding.as_ref().map(|x|x.0.as_str()),binding.as_ref().map(|x|x.1)])?;
    audit(
        tx,
        domain,
        request.task_id,
        None,
        &request.actor,
        "state_transition",
        json!({"task":request.task_id,"from":before.state,"to":to,"reason":reason,"trigger":trigger,"actor":request.actor.name(),"attempt":null}),
        request.clock,
    )?;
    if trigger == "T14" {
        tx.execute(
            "UPDATE tasks SET state='cancelled',reason='cancelled' WHERE domain=?1 AND task_id=?2",
            params![domain.as_str(), request.task_id],
        )?;
        session_store::record(
            tx,
            domain,
            request.task_id,
            "cancelling",
            "cancelled",
            Some("cancelled"),
            "T18",
            request.clock,
        )?;
    }
    let result = session_store::read(tx, domain, request.task_id)?;
    crate::failpoints::hit("FP-LDG-TXN").map_err(|_| Error::InvalidInput)?;
    Ok(result)
}
