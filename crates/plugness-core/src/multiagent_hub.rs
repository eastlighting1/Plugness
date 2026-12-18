//! Core receiver: message effects, receipt and acknowledgement commit together.
use super::*;
use crate::ledger_transition::{Actor, Event as Change, TransitionRequest, transition_in};

/// A message from a person has this name in front of the Domain.
pub(crate) const OPERATOR: &str = "operator@";

/// Moves messages to their receivers. `seats` names the Blueprint that answers
/// for a Handle, so that a question can start an Agent that is not running.
pub fn consume(
    store: &mut Store,
    domain: &DomainId,
    clock: i64,
    max: u64,
    seats: &super::runtime::Seats,
) -> Result<u64, Error> {
    store.check_domain(domain)?;
    if max == 0 || max > 1000 {
        return Err(invalid());
    }
    let mut processed = 0;
    for _ in 0..max {
        let tx = store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row:Option<(String,String,String,String,String,String)>=tx.query_row("SELECT message_id,to_handle,task_id,type,payload,from_handle FROM hub_queue WHERE domain=?1 AND ((state='queued' AND deliver_after<=?2) OR (state='delivered' AND lease_expires<=?2)) ORDER BY seq LIMIT 1",params![domain.as_str(),clock],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional()?;
        let Some((id, to, task, kind, raw, from)) = row else {
            break;
        };
        let seen: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM hub_receipts WHERE domain=?1 AND message_id=?2)",
            params![domain.as_str(), id],
            |r| r.get(0),
        )?;
        let payload: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
        tx.execute_batch("SAVEPOINT hub_effect")?;
        let mut effect = if seen {
            Ok(None)
        } else {
            apply(&tx, domain, &id, &from, &to, &task, &kind, &payload, clock, seats)
        };
        let receiver = effect.as_mut().ok().and_then(Option::take);
        if let Err(error) = effect {
            if !matches!(
                error,
                Error::InvalidInput
                    | Error::NotFound
                    | Error::Rejected(_)
                    | Error::Sql(rusqlite::Error::QueryReturnedNoRows)
            ) {
                return Err(error);
            }
            tx.execute_batch("ROLLBACK TO hub_effect; RELEASE hub_effect")?;
            let count: u64 = tx.query_row(
                "SELECT COUNT(*) FROM hub_dead WHERE domain=?1",
                [domain.as_str()],
                |r| r.get(0),
            )?;
            if count >= 1000 {
                return Err(Error::Rejected("backpressure"));
            }
            let reason = match error {
                Error::Rejected(reason @ ("unknown_handle" | "no_question")) => reason,
                _ => "invalid_transition",
            };
            tx.execute("INSERT OR IGNORE INTO hub_dead(domain,message_id,raw,reason,dead_at) VALUES(?1,?2,?3,?5,?4)",params![domain.as_str(),id,json!({"message_id":id,"from":from,"to":to,"task_id":task,"type":kind,"payload":payload}).to_string(),clock,reason])?;
            if let ("question", Ok(asker)) = (kind.as_str(), from.parse::<Handle>()) {
                // The asker must not believe that an answer is coming.
                tx.execute("INSERT OR IGNORE INTO hub_inputs(domain,task_id,message_id,payload) SELECT ?1,?2,?3,?4 WHERE EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2)",params![asker.domain.as_str(),task,format!("{id}-closed"),json!({"from":to,"type":"progress","payload":{"notice":"The question was not delivered.","reason":reason}}).to_string()])?;
            }
            tx.execute(
                "DELETE FROM hub_queue WHERE domain=?1 AND message_id=?2",
                params![domain.as_str(), id],
            )?;
            audit(
                &tx,
                domain,
                clock,
                "message",
                Some(&task),
                0,
                json!({"message_id":id,"from":from,"to":to,"type":kind,"dead_letter":true,"reason":reason}),
            )?;
        } else {
            tx.execute_batch("RELEASE hub_effect")?;
            if let Some(receiver) = receiver {
                tx.execute("INSERT OR IGNORE INTO hub_inputs(domain,task_id,message_id,payload) VALUES(?1,?2,?3,?4)",params![domain.as_str(),receiver,id,json!({"from":from,"type":kind,"payload":payload}).to_string()])?;
            }
            tx.execute("INSERT OR IGNORE INTO hub_receipts(domain,message_id,task_id,processed) VALUES(?1,?2,?3,?4)",params![domain.as_str(),id,task,clock])?;
            crate::failpoints::hit("FP-HUB-ACK")
                .map_err(|_| Error::Rejected("injected_ack_failure"))?;
            tx.execute("UPDATE hub_queue SET state='acked',acked_at=?3,lease_token=NULL,lease_expires=NULL WHERE domain=?1 AND message_id=?2",params![domain.as_str(),id,clock])?;
            audit(
                &tx,
                domain,
                clock,
                "message",
                Some(&task),
                0,
                json!({"message_id":id,"from":from,"to":to,"received":true,"duplicate":seen,"acked":true,"type":kind}),
            )?;
        }
        tx.commit()?;
        processed += 1;
    }
    Ok(processed)
}

#[allow(clippy::too_many_arguments)] // Internal transaction plus the persisted message envelope.
fn apply(
    tx: &Transaction<'_>,
    domain: &DomainId,
    message_id: &str,
    from: &str,
    to: &str,
    task: &str,
    kind: &str,
    p: &Value,
    clock: i64,
    seats: &super::runtime::Seats,
) -> Result<Option<String>, Error> {
    handle(domain, to)?;
    let source: Handle = from.parse().map_err(|_| invalid())?;
    if source.domain != *domain {
        let authorized:bool=tx.query_row("SELECT COUNT(DISTINCT domain)=2 FROM trail WHERE domain IN (?1,?2) AND type='message' AND json_extract(payload,'$.message_id')=?3 AND json_extract(payload,'$.from')=?4 AND json_extract(payload,'$.to')=?5 AND json_extract(payload,'$.cross_domain')=1",params![source.domain.as_str(),domain.as_str(),message_id,from,to],|r|r.get(0))?;
        if !authorized || !matches!(kind, "question" | "progress" | "submit") {
            return Err(Error::Rejected("domain_mismatch"));
        }
    }
    if kind == "submit" && unanswered(tx, &source.domain, to, from, task)? > 0 {
        // The answer goes to the task that asked, whichever session it has now.
        let open: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2 AND state NOT IN ('done','failed','cancelled','cancelling'))",
            params![domain.as_str(), task],
            |r| r.get(0),
        )?;
        return if open {
            Ok(Some(task.into()))
        } else {
            Err(Error::Rejected("no_question"))
        };
    }
    if source.domain != *domain && kind == "submit" {
        return Err(Error::Rejected("no_question"));
    }
    if matches!(kind, "question" | "progress") {
        if !from.starts_with(OPERATOR) {
            let sent:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM tasks t LEFT JOIN handles h ON h.domain=t.domain AND h.task_id=t.task_id AND h.handle=?2 WHERE t.domain=?1 AND t.task_id=?3 AND (h.handle IS NOT NULL OR t.blueprint||'@'||t.domain=?2))",params![source.domain.as_str(),from,task],|r|r.get(0))?;
            if !sent {
                return Err(Error::Rejected("task_not_owned"));
            }
        }
        // A running receiver gets the message with its next turn.
        let running:Option<String>=tx.query_row("SELECT t.task_id FROM handles h JOIN tasks t ON t.domain=h.domain AND t.task_id=h.task_id WHERE h.domain=?1 AND h.handle=?2 AND h.session_id IS NOT NULL AND t.state IN ('claimed','running','waiting')",params![domain.as_str(),to],|r|r.get(0)).optional()?;
        if kind == "progress" {
            audit(
                tx,
                domain,
                clock,
                "message",
                Some(task),
                0,
                json!({"type":"progress","payload":p}),
            )?;
        }
        return match running {
            Some(receiver) => Ok(Some(receiver)),
            None if kind == "question" => {
                let blueprint = seats
                    .blueprint(to)
                    .ok_or(Error::Rejected("unknown_handle"))?;
                wake(tx, domain, blueprint, message_id, from, task, clock).map(Some)
            }
            None => Err(Error::Rejected("unknown_handle")),
        };
    }
    let target:Option<String>=tx.query_row("SELECT t.blueprint FROM handles h JOIN tasks t ON t.domain=h.domain AND t.task_id=h.task_id WHERE h.domain=?1 AND h.handle=?2 AND h.session_id IS NOT NULL AND t.state NOT IN ('done','failed','cancelled')",params![domain.as_str(),to],|r|r.get(0)).optional()?;
    let target = target.ok_or(Error::Rejected("unknown_handle"))?;
    if kind == "assign" {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2)",
            params![domain.as_str(), task],
            |r| r.get(0),
        )?;
        if exists {
            return Err(Error::Rejected("task_exists"));
        }
        let brief = super::service::delegation_brief(task, p)?;
        tx.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,?2,?3,'queued',?4,?4,'plugness')",params![domain.as_str(),task,target,clock])?;
        tx.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,?2,1,?3,?4,?5)",params![domain.as_str(),task,p.to_string(),brief,clock])?;
        audit(
            tx,
            domain,
            clock,
            "delegation",
            Some(task),
            0,
            json!({"step":"created","source":"hub","contract_version":1}),
        )?;
        return Ok(None);
    }
    let current = session_store::read(tx, domain, task)?;
    let recipient_scope:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM tasks t JOIN handles h ON h.domain=t.domain WHERE t.domain=?1 AND t.task_id=?2 AND h.handle=?3 AND (h.task_id=t.task_id OR h.task_id=t.parent_task_id OR t.blueprint=?4))",params![domain.as_str(),task,to,target],|r|r.get(0))?;
    if !recipient_scope {
        return Err(Error::Rejected("task_not_owned"));
    }
    let event = match kind {
        "cancel" => Some(Change::Cancel {
            reason: "cancel_requested".into(),
        }),
        "submit" => Some(Change::ReportDone {
            attempt: string(p, "attempt_id")?.into(),
            contract_version: p["contract_version"].as_u64().ok_or_else(invalid)?,
            summary: string(p, "summary")?.into(),
            artifacts: p["artifacts"]
                .as_array()
                .ok_or_else(invalid)?
                .iter()
                .map(|v| v.as_str().map(str::to_owned).ok_or_else(invalid))
                .collect::<Result<Vec<_>, _>>()?,
            evidence: p["evidence"].clone(),
        }),
        "amend" => {
            if !matches!(current.state.as_str(), "running" | "waiting" | "checking") {
                return Err(Error::Rejected("invalid_transition"));
            }
            let raw: String = tx.query_row(
                "SELECT body FROM task_contracts WHERE domain=?1 AND task_id=?2 AND version=?3",
                params![domain.as_str(), task, current.contract_version],
                |r| r.get(0),
            )?;
            let mut body: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
            let mode = string(p, "mode")?;
            if !matches!(mode, "add" | "replace") {
                return Err(invalid());
            }
            for (key, value) in p["changes"].as_object().ok_or_else(invalid)? {
                if !matches!(
                    key.as_str(),
                    "goal" | "inputs" | "done_criteria" | "answers"
                ) {
                    return Err(Error::Rejected("delegation_exceeds_authority"));
                }
                if mode == "add" {
                    if let (Some(old), Some(new)) = (body[key].as_array_mut(), value.as_array()) {
                        old.extend(new.iter().cloned());
                        continue;
                    }
                }
                body[key] = value.clone();
            }
            let version = current
                .contract_version
                .checked_add(1)
                .ok_or_else(invalid)?;
            let brief = super::service::delegation_brief(task, &body)?;
            tx.execute(
                "UPDATE tasks SET contract_version=?3,updated=?4 WHERE domain=?1 AND task_id=?2",
                params![domain.as_str(), task, version, clock],
            )?;
            tx.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,?2,?3,?4,?5,?6)",params![domain.as_str(),task,version,body.to_string(),brief,clock])?;
            audit(
                tx,
                domain,
                clock,
                "message",
                Some(task),
                0,
                json!({"type":"amend","mode":mode,"changes":p["changes"],"contract_version":version,"source":"main-agent"}),
            )?;
            None
        }
        _ => return Err(invalid()),
    };
    if let Some(event) = event {
        transition_in(
            tx,
            domain,
            &TransitionRequest {
                task_id: task,
                clock,
                actor: Actor::Core,
                event,
            },
        )?;
    }
    Ok(None)
}
/// How many questions of `asker` to `other` about `task` have no answer yet.
fn unanswered(
    connection: &rusqlite::Connection,
    domain: &DomainId,
    asker: &str,
    other: &str,
    task: &str,
) -> Result<u64, Error> {
    Ok(connection.query_row(
        "SELECT MAX(0,(SELECT COUNT(*) FROM hub_queue WHERE domain=?1 AND type='question' AND from_handle=?2 AND to_handle=?3 AND task_id=?4)-(SELECT COUNT(*) FROM hub_queue WHERE type='submit' AND from_handle=?3 AND to_handle=?2 AND task_id=?4 AND state='acked'))",
        params![domain.as_str(), asker, other, task],
        |r| r.get(0),
    )?)
}
/// The task that a message from `me` to `asker` answers: the one for which
/// `mine` was started, otherwise the oldest question without an answer.
pub(crate) fn question_for(
    store: &Store,
    domain: &DomainId,
    me: &str,
    asker: &str,
    mine: &str,
) -> Result<Option<String>, Error> {
    let origin = super::link::contract(store, domain, mine)?;
    if origin["hub"]["from"] == asker {
        if let Some(task) = origin["hub"]["task"].as_str() {
            if unanswered(&store.connection, domain, asker, me, task)? > 0 {
                return Ok(Some(task.into()));
            }
        }
    }
    let mut query = store.connection.prepare(
        "SELECT task_id FROM hub_queue WHERE domain=?1 AND type='question' AND from_handle=?2 AND to_handle=?3 AND state='acked' ORDER BY seq",
    )?;
    let tasks = query
        .query_map(params![domain.as_str(), asker, me], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    for task in tasks {
        if unanswered(&store.connection, domain, asker, me, &task)? > 0 {
            return Ok(Some(task));
        }
    }
    Ok(None)
}
/// Starts the Agent behind a Handle for one question. Its task has the name of
/// the asking task, so that both Domains record the matter under one name.
fn wake(
    tx: &Transaction<'_>,
    domain: &DomainId,
    blueprint: &str,
    message: &str,
    from: &str,
    about: &str,
    clock: i64,
) -> Result<String, Error> {
    let mut id = about.to_owned();
    for number in 1.. {
        let taken: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2)",
            params![domain.as_str(), id],
            |r| r.get(0),
        )?;
        if !taken {
            break;
        }
        id = format!("{}-q{number}", about.chars().take(112).collect::<String>());
    }
    let chain: String = tx.query_row(
        "SELECT chain FROM hub_queue WHERE domain=?1 AND message_id=?2",
        params![domain.as_str(), message],
        |r| r.get(0),
    )?;
    let chain: Value = serde_json::from_str(&chain).map_err(|_| invalid())?;
    let goal = if from.starts_with(OPERATOR) {
        "Answer the question of the operator. It follows as a message. Your last message is the answer.".to_owned()
    } else {
        format!("Answer the question of the Agent {from}. It follows as a message. Send the answer with plugness_hub_send (to: {from}, type: submit), then end.")
    };
    let body = json!({"goal":goal,"done_criteria":["The question is answered."],"inputs":[],
        "hub":{"message_id":message,"from":from,"task":about,"chain":chain}});
    let brief = super::service::delegation_brief(&id, &body)?;
    tx.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,?2,?3,'queued',?4,?4,'plugness')",params![domain.as_str(),id,blueprint,clock])?;
    tx.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,?2,1,?3,?4,?5)",params![domain.as_str(),id,body.to_string(),brief,clock])?;
    audit(
        tx,
        domain,
        clock,
        "delegation",
        Some(&id),
        0,
        json!({"step":"created","source":"hub","message_id":message,"from":from,"target":blueprint,"contract_version":1}),
    )?;
    Ok(id)
}
/// A question that started an Agent is finished with its answer: nobody has to
/// accept the delivery. Returns false for every other task.
pub(crate) fn accept_answer(
    store: &mut Store,
    domain: &DomainId,
    task: &str,
    clock: i64,
) -> Result<bool, Error> {
    let origin = super::link::contract(store, domain, task)?;
    if !origin["hub"]["from"].is_string() {
        return Ok(false);
    }
    let (attempt,seq,raw):(String,u64,String)=store.connection.query_row("SELECT attempt,seq,payload FROM trail WHERE domain=?1 AND task=?2 AND type='check_result' ORDER BY seq DESC LIMIT 1",params![domain.as_str(),task],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    let check: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
    store.ledger_transition(
        domain,
        &TransitionRequest {
            task_id: task,
            clock,
            actor: Actor::Core,
            event: Change::Accept {
                attempt,
                artifact_version: string(&check, "artifact_version")?.into(),
                check_result_ref: seq,
                rationale: "answer of a Hub question".into(),
                auto_accept: true,
            },
        },
    )?;
    Ok(true)
}
/// How many questions of a running task still wait for their answer. An Agent
/// that ended without one leaves a notice, so that the asker can go on.
pub(crate) fn open_questions(
    store: &mut Store,
    domain: &DomainId,
    task: &str,
) -> Result<u64, Error> {
    let asked = {
        let mut query = store.connection.prepare(
            "SELECT message_id,domain,from_handle,to_handle,state FROM hub_queue WHERE type='question' AND task_id=?1 AND substr(from_handle,instr(from_handle,'@')+1)=?2",
        )?;
        query
            .query_map(params![task, domain.as_str()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?
    };
    let mut open = 0;
    for (message, other, from, to, state) in asked {
        let there: DomainId = other.parse().map_err(|_| invalid())?;
        if from.starts_with(OPERATOR)
            || unanswered(&store.connection, &there, &from, &to, task)? == 0
        {
            continue;
        }
        if !matches!(state.as_str(), "queued" | "delivered") {
            // The task that received it: started for it, or already running.
            let ended:Option<bool>=store.connection.query_row("SELECT t.state IN ('done','failed','cancelled') OR (t.state='checking' AND EXISTS(SELECT 1 FROM trail r WHERE r.domain=t.domain AND r.task=t.task_id AND r.type='check_result' AND r.seq>COALESCE((SELECT MAX(seq) FROM trail s WHERE s.domain=t.domain AND s.task=t.task_id AND s.type='state_transition' AND json_extract(s.payload,'$.to')='checking'),0))) FROM hub_inputs i JOIN tasks t ON t.domain=i.domain AND t.task_id=i.task_id WHERE i.domain=?1 AND i.message_id=?2",params![other,message],|r|r.get(0)).optional()?;
            if ended.unwrap_or(true) {
                store.connection.execute("INSERT OR IGNORE INTO hub_inputs(domain,task_id,message_id,payload) VALUES(?1,?2,?3,?4)",params![domain.as_str(),task,format!("{message}-closed"),json!({"from":to,"type":"progress","payload":{"notice":"This Agent ended without an answer."}}).to_string()])?;
                continue;
            }
        }
        open += 1;
    }
    Ok(open)
}
/// The first row of the routing table that carries this message.
pub(crate) fn route<'a>(hub: &'a Value, from: &str, to: &str, kind: &str) -> Option<&'a Value> {
    hub["routes"].as_array()?.iter().find(|r| {
        r["from"] == from
            && r["to"] == to
            && r["types"]
                .as_array()
                .is_none_or(|a| a.iter().any(|v| v == kind))
    })
}
/// `plugness hub send`: a person sends one message as `operator@<domain>`. The
/// routing table rules it like the message of an Agent.
pub fn operator_send(
    root: &std::path::Path,
    store: &mut Store,
    domain: &DomainId,
    p: &Value,
    clock: i64,
) -> Result<Value, Error> {
    let to = string(p, "to")?;
    let target: Handle = to.parse().map_err(|_| invalid())?;
    if target.domain != *domain {
        return Err(Error::Rejected("domain_mismatch"));
    }
    let kind = string(p, "type")?;
    if !matches!(kind, "question" | "progress" | "amend" | "cancel" | "assign") || !p["payload"].is_object() {
        return Err(Error::Rejected("schema_violation"));
    }
    let snapshot = match crate::active_reference::read(root)
        .map_err(|_| Error::Rejected("snapshot_unavailable"))?
    {
        Some(active) => active,
        None => crate::development_ops::activate(root).map_err(Error::Rejected)?,
    };
    let ir = crate::snapshot_store::load_artifacts(root, &snapshot)
        .map_err(|_| Error::Rejected("snapshot_unavailable"))?;
    let resources = ir["resources"].as_array().ok_or(Error::Rejected("snapshot_unavailable"))?;
    if !resources.iter().any(|r| r["kind"] == "Blueprint" && r["spec"]["handle"] == to) {
        return Err(Error::Rejected("unknown_handle"));
    }
    let routes = resources.iter().find(|r| r["kind"] == "Routes").map_or(&Value::Null, |r| &r["spec"]["hub"]);
    let size = plugness_ir::canonical::to_vec(&p["payload"]).map_err(|_| invalid())?.len() as u64;
    if size > routes["max_payload_bytes"].as_u64().unwrap_or(65536).min(65536) {
        return Err(Error::Rejected("schema_violation"));
    }
    let id = uuid()?;
    let task = match (p["task_id"].as_str().or(p["task"].as_str()), kind) {
        (Some(task), _) => task.to_owned(),
        // A new matter needs no name; everything else is about one task.
        (None, "question" | "assign" | "progress") => uuid()?,
        (None, _) => return Err(invalid()),
    };
    let from = format!("{OPERATOR}{}", domain.as_str());
    let routed = route(routes, &from, to, kind).is_some();
    let message = json!({"message_id":id,"from":from,"to":to,"task_id":task,"type":kind,"payload":p["payload"],"chain":[]});
    let sent = queue::call_store(
        store,
        domain,
        if routed { "enqueue" } else { "dead_letter" },
        &json!({"message":message,"reason":"no_route","max_length":routes["queue_limit"].as_u64().unwrap_or(1000),"now":clock}),
        std::time::Instant::now() + std::time::Duration::from_secs(5),
    )
    .map_err(|_| Error::Rejected("backpressure"))?;
    if !routed {
        return Err(Error::Rejected("no_route"));
    }
    if sent["dead_letter"] == true {
        return Err(Error::Rejected("schema_violation"));
    }
    Ok(json!({"message_id":id,"queued":true,"task_id":task}))
}

pub(crate) fn question_deadline(
    tx: &rusqlite::Connection,    domain: &DomainId,
    task: &str,
    clock: i64,
) -> Result<i64, Error> {
    let unavailable = || Error::Rejected("live_unavailable");
    let database = tx.path().ok_or_else(unavailable)?;
    let root = std::path::Path::new(database)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .ok_or_else(unavailable)?;
    let (session,blueprint,sub):(String,String,bool)=tx.query_row("SELECT a.session_id,t.blueprint,t.parent_task_id IS NOT NULL FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.task_id=?2 AND a.ended IS NULL ORDER BY a.started DESC LIMIT 1",params![domain.as_str(),task],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    let session: plugness_types::Name = session.parse().map_err(|_| unavailable())?;
    let record = crate::session_record::read(root, domain, &session).map_err(|_| unavailable())?;
    let snapshot = record["snapshot_id"]
        .as_str()
        .ok_or_else(unavailable)?
        .parse()
        .map_err(|_| unavailable())?;
    let ir = crate::session_snapshot::load_record(root,&record,&snapshot).map_err(|_|unavailable())?;
    let config = plugness_ir::decision_configuration::Config::compile(
        &ir,
        &blueprint,
        plugness_ir::tool_exposure::Session {
            role: if sub {
                plugness_ir::tool_exposure::Role::Sub
            } else {
                plugness_ir::tool_exposure::Role::Main
            },
            task_bound: true,
        },
    )
    .map_err(|_| unavailable())?;
    let controls = plugness_ir::live_control::Controls::default();
    let live = crate::live_preparation::read(
        root,
        domain,
        &session,
        &crate::live_preparation::Context {
            catalog: config.catalog(),
            project: config.project(),
            blueprint: config.blueprint(),
            policies: config.policies(),
            start_controls: &controls,
        },
    )
    .map_err(|_| unavailable())?;
    let key = format!("Project/{}:spec.approvals.timeout", config.project_name());
    let timeout = live
        .values
        .get(&key)
        .map(|v| &v.value)
        .unwrap_or(&config.project()["approvals"]["timeout"])
        .as_str()
        .ok_or_else(unavailable)?
        .parse::<plugness_types::Duration>()
        .map_err(|_| unavailable())?;
    clock
        .checked_add(timeout.as_millis().try_into().map_err(|_| invalid())?)
        .filter(|t| session_store::time(*t))
        .ok_or_else(invalid)
}

impl Store {
    pub fn pending_hub_inputs(
        &self,
        domain: &DomainId,
        task: &str,
        attempt: &str,
    ) -> Result<Vec<(u64, String)>, Error> {
        self.check_domain(domain)?;
        let valid:bool=self.connection.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND ended IS NULL)",params![domain.as_str(),task,attempt],|r|r.get(0))?;
        if !valid {
            return Err(Error::Rejected("stale_attempt"));
        }
        // A new attempt also gets what an earlier one had received.
        let mut q=self.connection.prepare("SELECT seq,payload FROM hub_inputs WHERE domain=?1 AND task_id=?2 AND (delivered_attempt IS NULL OR delivered_attempt<>?3) ORDER BY seq LIMIT 128")?;
        Ok(q.query_map(params![domain.as_str(), task, attempt], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?)
    }
    pub fn acknowledge_hub_inputs(
        &mut self,
        domain: &DomainId,
        task: &str,
        attempt: &str,
        through: u64,
    ) -> Result<(), Error> {
        self.check_domain(domain)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND ended IS NULL)",params![domain.as_str(),task,attempt],|r|r.get(0))?;
        if !valid {
            return Err(Error::Rejected("stale_attempt"));
        }
        tx.execute("UPDATE hub_inputs SET delivered_attempt=?3 WHERE domain=?1 AND task_id=?2 AND seq<=?4 AND (delivered_attempt IS NULL OR delivered_attempt<>?3)",params![domain.as_str(),task,attempt,through])?;
        tx.commit()?;
        Ok(())
    }
}
