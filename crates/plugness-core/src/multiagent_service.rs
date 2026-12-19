use super::*;
use crate::ledger_transition::{Actor, Event as Transition, TransitionRequest};

/// Construct only from authenticated session identity and admitted (start
/// intersect current Live) configuration. None of these authority fields is
/// deserializable from the request payload.
pub struct Service<'a> {
    pub store: &'a mut Store,
    pub domain: &'a DomainId,
    pub caller_task: &'a str,
    pub caller_blueprint: &'a str,
    pub caller_session: &'a str,
    pub epoch: u64,
    pub effective_blueprint: &'a Value,
    pub target_blueprints: &'a Value,
    pub remaining_budget: u64,
    pub scope: &'a Value,
    pub live_revision: u64,
    pub clock: i64,
    pub cache: Option<&'a super::cache::Context<'a>>,
}
fn array_strings(v: &Value) -> Result<Vec<String>, Error> {
    v.as_array()
        .ok_or_else(invalid)?
        .iter()
        .map(|v| v.as_str().map(str::to_owned).ok_or_else(invalid))
        .collect()
}
// Match the public TaskType grammar without accepting an ignored/malformed label.
pub(crate) fn request_task_type(p: &Value) -> Result<Option<&str>, Error> {
    p.get("task_type").map(|v| {
        let value = v.as_str().ok_or_else(invalid)?;
        if value.is_empty() || value.len() > 64
            || !value.as_bytes()[0].is_ascii_lowercase()
            || !value.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
        { return Err(invalid()); }
        Ok(value)
    }).transpose()
}
pub(crate) fn typed_contract(task: &Value, task_type: Option<&str>) -> Result<Value, Error> {
    // The request has one source for type; stored contracts carry it in their body.
    if task.get("task_type").is_some() { return Err(invalid()); }
    let mut task = task.clone();
    if let Some(kind) = task_type {
        task.as_object_mut().ok_or_else(invalid)?.insert("task_type".into(), json!(kind));
    }
    Ok(task)
}
fn subset(request: &Value, authority: &Value) -> bool {
    match (request, authority) {
        (Value::Array(a), Value::Array(b)) => a.iter().all(|v| b.contains(v)),
        (Value::Object(a), Value::Object(b)) => a
            .iter()
            .all(|(k, v)| b.get(k).is_some_and(|bound| subset(v, bound))),
        (Value::Number(a), Value::Number(b)) => {
            a.as_u64().zip(b.as_u64()).is_some_and(|(a, b)| a <= b)
        }
        _ => request == authority,
    }
}
/// The artifact that `text` names, in the spelling of the index.
fn artifact_key(
    connection: &rusqlite::Connection,
    domain: &DomainId,
    text: &str,
) -> Result<Option<String>, Error> {
    if !text.starts_with(&format!("{}/", domain.as_str())) {
        return Ok(None);
    }
    Ok(connection
        .query_row(
            "SELECT key FROM artifact_index WHERE domain=?1 AND lower(key)=lower(?2)",
            params![domain.as_str(), text],
            |r| r.get(0),
        )
        .optional()?)
}
/// Agents copy an artifact key together with its version or a remark. List the
/// key itself before such an entry, so that the content reaches the next task.
/// An entry that can only mean a missing artifact is an error of the caller:
/// skipping it would leave the next Agent without the work that it must judge.
fn list_named_artifacts(
    connection: &rusqlite::Connection,
    domain: &DomainId,
    inputs: &mut Value,
) -> Result<(), Error> {
    let Some(entries) = inputs.as_array_mut() else {
        return Ok(());
    };
    let mut listed: Vec<Value> = Vec::new();
    for entry in std::mem::take(entries) {
        let Some(text) = entry.as_str().map(str::trim) else {
            listed.push(entry);
            continue;
        };
        if let Some(key) = artifact_key(connection, domain, text)? {
            if !listed.contains(&json!(key)) {
                listed.push(json!(key));
            }
            continue;
        }
        let mut found = false;
        for word in text.split_whitespace() {
            let word = word.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-'));
            if let Some(key) = artifact_key(connection, domain, word)? {
                found = true;
                if !listed.contains(&json!(key)) {
                    listed.push(json!(key));
                }
            }
        }
        let rest = text.strip_prefix(&format!("{}/", domain.as_str()));
        if let Some(rest) = rest.filter(|_| !found) {
            let known: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2)",
                params![domain.as_str(), rest.split('/').next().unwrap_or_default()],
                |r| r.get(0),
            )?;
            if known {
                return Err(Error::Rejected("artifact_not_found"));
            }
        }
        listed.push(entry);
    }
    *entries = listed;
    Ok(())
}
/// Creates a queued task with the first version of its contract.
pub(crate) fn queue_in(
    tx: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    target: &str,
    task: &Value,
    source: &str,
    clock: i64,
) -> Result<String, Error> {
    let mut task = task.clone();
    if let Some(inputs) = task.get_mut("inputs") {
        list_named_artifacts(tx, domain, inputs)?;
    }
    let task = &task;
    let task_id = uuid()?;
    let brief = delegation_brief(&task_id, task)?;
    tx.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,?2,?3,'queued',?4,?4,'plugness')",params![domain.as_str(),task_id,target,clock])?;
    tx.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,?2,1,?3,?4,?5)",params![domain.as_str(),task_id,task.to_string(),brief,clock])?;
    for step in ["created", "assigned"] {
        audit(
            tx,
            domain,
            clock,
            "delegation",
            Some(&task_id),
            0,
            json!({"step":step,"target":target,"task_id":task_id,"contract_version":1,"source":source,"contract_digest":plugness_ir::canonical::hash(task).map_err(|_|invalid())?}),
        )?;
    }
    Ok(task_id)
}
/// Operator service boundary. The shared authenticated dispatcher holds its
/// operator capability through this call; it must never expose this to agents.
pub fn operator_call(
    root: &std::path::Path,
    store: &mut Store,
    domain: &DomainId,
    method: &str,
    p: &Value,
    clock: i64,
) -> Result<Value, Error> {
    store.check_domain(domain)?;
    if !session_store::time(clock) {
        return Err(invalid());
    }
    match method {
        "task.delegate" => {
            let snapshot = match crate::active_reference::read(root)
                .map_err(|_| Error::Rejected("snapshot_unavailable"))?
            {
                Some(active) => active,
                None => crate::development_ops::activate(root).map_err(Error::Rejected)?,
            };
            let ir = crate::snapshot_store::load_artifacts(root, &snapshot)
                .map_err(|_| Error::Rejected("snapshot_unavailable"))?;
            let target = string(p, "blueprint")?;
            let bp = &ir["resources"]
                .as_array()
                .and_then(|rs| {
                    rs.iter()
                        .find(|r| r["kind"] == "Blueprint" && r["name"] == target)
                })
                .ok_or(Error::Rejected("blueprint_not_found"))?["spec"];
            if !bp["domains"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v == domain.as_str()))
            {
                return Err(Error::Rejected("domain_mismatch"));
            }
            let task = if p["task"].is_object() {
                p["task"].clone()
            } else {
                json!({"goal":p["goal"],"inputs":p.get("input").cloned().unwrap_or(json!([])),"done_criteria":p.get("done").cloned().unwrap_or(json!([])),"scope":p.get("scope").cloned().unwrap_or(json!({})),"base_commit":p.get("base_commit").cloned().unwrap_or(json!("HEAD"))})
            };
            if string(&task, "goal")?.is_empty()
                || task["done_criteria"].as_array().is_none_or(Vec::is_empty)
            {
                return Err(invalid());
            }
            let task = typed_contract(&task, request_task_type(p)?)?;
            delegation_brief("-", &task)?;
            if let Some(hit) =
                cache::intake(root, store, domain, &snapshot, &ir, target, &task, clock)
            {
                return Ok(hit);
            }
            let tx = store
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let task_id = queue_in(&tx, domain, target, &task, "operator", clock)?;
            tx.commit()?;
            Ok(
                json!({"task_id":task_id,"state":"queued","contract_version":1,"handle":bp["handle"]}),
            )
        }
        "task.collect" => store.multiagent_collect(domain, string(p, "task_id")?),
        "task.cancel" => {
            let task = store.ledger_transition(
                domain,
                &TransitionRequest {
                    task_id: string(p, "task_id")?,
                    clock,
                    actor: Actor::Operator,
                    event: Transition::Cancel {
                        reason: "cancel_requested".into(),
                    },
                },
            )?;
            Ok(json!({"task_id":task.id,"state":task.state}))
        }
        "task.accept" => {
            let task = string(p, "task_id")?;
            let attempt = p["attempt_id"]
                .as_str()
                .or_else(|| p["attempt"].as_str())
                .ok_or_else(invalid)?;
            let check:Option<(u64,String)>=store.connection.query_row("SELECT seq,payload FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND type='check_result' ORDER BY seq DESC LIMIT 1",params![domain.as_str(),task,attempt],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
            let (seq, raw) = check.ok_or(Error::Rejected("check_not_passed"))?;
            let check: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
            let task = store.ledger_transition(
                domain,
                &TransitionRequest {
                    task_id: task,
                    clock,
                    actor: Actor::Operator,
                    event: Transition::Accept {
                        attempt: attempt.into(),
                        artifact_version: string(&check, "artifact_version")?.into(),
                        check_result_ref: seq,
                        rationale: string(p, "rationale")?.into(),
                        auto_accept: false,
                    },
                },
            )?;
            cache::remember(root, store, domain, &task.id, clock);
            Ok(json!({"task_id":task.id,"state":task.state}))
        }
        "task.request_changes" => {
            let task = string(p, "task_id")?;
            let mode = string(p, "mode")?;
            if !matches!(mode, "add" | "replace") {
                return Err(invalid());
            }
            let mut changes = p["changes"].as_object().ok_or_else(invalid)?.clone();
            if let Some(inputs) = changes.get_mut("inputs") {
                list_named_artifacts(&store.connection, domain, inputs)?;
            }
            let changes = &changes;
            let tx = store
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let before = session_store::read(&tx, domain, task)?;
            if !matches!(before.state.as_str(), "running" | "checking") {
                return Err(Error::Rejected("undefined_transition"));
            }
            let raw: String = tx.query_row(
                "SELECT body FROM task_contracts WHERE domain=?1 AND task_id=?2 AND version=?3",
                params![domain.as_str(), task, before.contract_version],
                |r| r.get(0),
            )?;
            let mut body: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
            let old = body.clone();
            for (key, value) in changes {
                if !matches!(
                    key.as_str(),
                    "goal" | "inputs" | "done_criteria" | "scope" | "budget"
                ) {
                    return Err(invalid());
                }
                if mode == "add" && body[key].is_array() && value.is_array() {
                    body[key]
                        .as_array_mut()
                        .unwrap()
                        .extend(value.as_array().unwrap().iter().cloned());
                } else {
                    body[key] = value.clone();
                }
            }
            let version = before.contract_version + 1;
            tx.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,?2,?3,?4,?4,?5)",params![domain.as_str(),task,version,body.to_string(),clock])?;
            tx.execute("UPDATE tasks SET contract_version=?3,state='running',reason=NULL,updated=?4 WHERE domain=?1 AND task_id=?2",params![domain.as_str(),task,version,clock])?;
            rebind_lease(&tx, domain, task, clock)?;
            audit(
                &tx,
                domain,
                clock,
                "message",
                Some(task),
                0,
                json!({"type":"amend","source":"main-agent","mode":mode,"changes":changes,"old":old,"new":body,"contract_version":version}),
            )?;
            tx.commit()?;
            // A `run` ends when it has delivered. Its task then returns to the
            // queue, where the daemon or `run --resume` continues the session.
            if before.state == "checking"
                && !crate::startup_host_recovery::owner_alive(root, domain, task)?
            {
                crate::startup_host_recovery::recover_task(
                    root,
                    store,
                    domain,
                    task,
                    clock,
                    u64::MAX,
                )?;
            }
            let state = store.session_task(domain, task)?.state;
            Ok(json!({"task_id":task,"state":state,"contract_version":version}))
        }
        _ => Err(Error::Rejected("unsupported_operation")),
    }
}
/// A delivered task keeps its granted lease but shows none. It shows it again
/// once it runs, so that a dispatcher knows who is responsible for it.
fn rebind_lease(
    tx: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    task: &str,
    clock: i64,
) -> Result<(), Error> {
    tx.execute("UPDATE tasks SET (lease_owner,lease_expires)=(SELECT owner,expires FROM leases WHERE domain=?1 AND task_id=?2 AND released IS NULL AND expires>?3 ORDER BY granted DESC LIMIT 1) WHERE domain=?1 AND task_id=?2",params![domain.as_str(),task,clock])?;
    Ok(())
}
impl Service<'_> {
    pub fn hub_send(&mut self, routes: &Value, p: &Value) -> Result<Value, Error> {
        self.caller()?;
        let from = self.effective_blueprint["handle"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{}@{}", self.caller_blueprint, self.domain.as_str()));
        handle(self.domain, &from)?;
        let to = string(p, "to")?;
        let target: Handle = to.parse().map_err(|_| invalid())?;
        let kind = string(p, "type")?;
        let payload = &p["payload"];
        let route = super::hub::route(&routes["hub"], &from, to, kind);
        let max = routes["hub"]["queue_limit"].as_u64().unwrap_or(1000);
        let cap = routes["hub"]["max_payload_bytes"]
            .as_u64()
            .unwrap_or(65536)
            .min(65536);
        let valid = matches!(kind, "question" | "progress" | "submit")
            && !from.starts_with(super::hub::OPERATOR)
            && payload.is_object()
            && plugness_ir::canonical::to_vec(payload)
                .map_err(|_| invalid())?
                .len() as u64
                <= cap;
        // An answer belongs to the task that asked.
        let question = if kind == "submit" {
            super::hub::question_for(self.store, self.domain, &from, to, self.caller_task)?
        } else {
            None
        };
        let cross = target.domain != *self.domain;
        let inherited:Option<String>=self.store.connection.query_row("SELECT chain FROM hub_queue WHERE domain=?1 AND to_handle=?2 AND task_id=?3 AND type<>'submit' AND state IN ('delivered','acked') ORDER BY seq DESC LIMIT 1",params![self.domain.as_str(),from,self.caller_task],|r|r.get(0)).optional()?;
        let mut chain: Vec<String> = inherited
            .map(|raw| serde_json::from_str(&raw).map_err(|_| invalid()))
            .transpose()?
            .unwrap_or_default();
        if chain.is_empty() {
            chain = super::link::contract(self.store, self.domain, self.caller_task)?["hub"]["chain"]
                .as_array()
                .map(|v| v.iter().filter_map(|h| h.as_str().map(str::to_owned)).collect())
                .unwrap_or_default();
        }
        let cycle = chain.iter().any(|h| h == &from) || chain.len() >= 16;
        let active:bool=self.store.connection.query_row("SELECT EXISTS(SELECT 1 FROM handles h JOIN tasks t ON t.domain=h.domain AND t.task_id=h.task_id WHERE h.domain=?1 AND h.handle=?2 AND h.session_id IS NOT NULL AND t.state NOT IN ('done','failed','cancelled'))",params![target.domain.as_str(),to],|r|r.get(0))?;
        // A question starts an Agent that is configured but not running.
        let seat = self
            .target_blueprints
            .as_object()
            .is_some_and(|all| all.values().any(|spec| spec["handle"] == to));
        let reason = if !valid {
            Some("schema_violation")
        } else if cycle {
            Some("link_cycle")
        } else if route.is_none() {
            Some("no_route")
        } else if cross && route.is_none_or(|r| r["cross_domain"] != true) {
            Some("domain_mismatch")
        } else if kind == "submit" && question.is_none() {
            Some("no_question")
        } else if !active && !(kind == "question" && seat) && kind != "submit" {
            Some("unknown_handle")
        } else {
            None
        };
        let id = uuid()?;

        let task = p["task_id"].as_str().unwrap_or(self.caller_task);
        self.owns(task)?;
        let task = question.as_deref().unwrap_or(task);
        chain.push(from.clone());
        let message = json!({"message_id":id,"from":from,"to":to,"task_id":task,"type":kind,"payload":payload,"chain":chain});
        if let Some(reason) = reason {
            queue::call_store(
                self.store,
                self.domain,
                "dead_letter",
                &json!({"message":message,"reason":reason,"max_length":max,"now":self.clock}),
                std::time::Instant::now() + std::time::Duration::from_secs(5),
            )
            .map_err(|_| Error::Rejected("hub_unavailable"))?;
            // The message is kept for a person; the sender learns why.
            return Err(Error::Rejected(reason));
        }
        if !cross {
            return queue::call_store(
                self.store,
                self.domain,
                "enqueue",
                &json!({"message":message,"max_length":max,"now":self.clock}),
                std::time::Instant::now() + std::time::Duration::from_secs(5),
            )
            .map_err(|_| Error::Rejected("hub_unavailable"));
        }
        // Explicit cross-Domain routes enqueue into the receiver's partition while
        // both Domains get an atomic audit. No unrestricted cross-Domain backend API.
        let tx = self
            .store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let d = target.domain.as_str();
        let count: u64 = tx.query_row(
            "SELECT COUNT(*) FROM hub_queue WHERE domain=?1 AND state!='acked'",
            [d],
            |r| r.get(0),
        )?;
        if count >= max {
            return Err(Error::Rejected("backpressure"));
        }
        let seq: u64 = tx.query_row(
            "SELECT COALESCE(MAX(seq),0)+1 FROM hub_queue WHERE domain=?1",
            [d],
            |r| r.get(0),
        )?;
        tx.execute("INSERT INTO hub_queue(domain,message_id,seq,from_handle,to_handle,task_id,type,payload,chain,enqueued,deliver_after,state) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10,'queued')",params![d,id,seq,from,to,task,kind,payload.to_string(),json!(chain).to_string(),self.clock])?;
        for domain in [self.domain, &target.domain] {
            audit(
                &tx,
                domain,
                self.clock,
                "message",
                Some(task),
                self.live_revision,
                json!({"message_id":id,"from":from,"to":to,"type":kind,"route":route.unwrap()["id"],"cross_domain":true}),
            )?;
        }
        tx.commit()?;
        Ok(json!({"accepted":true,"queued":true,"message_id":id}))
    }
    pub(crate) fn caller(&mut self) -> Result<(), Error> {
        self.store.check_domain(self.domain)?;
        if !session_store::time(self.clock) {
            return Err(invalid());
        }
        let task = self.store.session_task(self.domain, self.caller_task)?;
        if task.blueprint != self.caller_blueprint
            || !matches!(
                task.state.as_str(),
                "running" | "waiting" | "checking" | "cancelling"
            )
        {
            return Err(Error::Rejected("caller_inactive"));
        }
        let n:u64=self.store.connection.query_row("SELECT COUNT(*) FROM attempts WHERE domain=?1 AND task_id=?2 AND session_id=?3 AND ended IS NULL",params![self.domain.as_str(),self.caller_task,self.caller_session],|r|r.get(0))?;
        if n != 1 {
            return Err(Error::Rejected("caller_session_mismatch"));
        }
        let root_epoch:u64=self.store.connection.query_row("WITH RECURSIVE a(task_id,parent_task_id,epoch) AS (SELECT task_id,parent_task_id,epoch FROM tasks WHERE domain=?1 AND task_id=?2 UNION ALL SELECT t.task_id,t.parent_task_id,t.epoch FROM tasks t JOIN a ON t.task_id=a.parent_task_id WHERE t.domain=?1) SELECT epoch FROM a WHERE parent_task_id IS NULL",params![self.domain.as_str(),self.caller_task],|r|r.get(0))?;
        if root_epoch != self.epoch {
            return Err(Error::Rejected("stale_coordinator"));
        }
        Ok(())
    }
    fn owns(&self, task: &str) -> Result<(), Error> {
        let n:u64=self.store.connection.query_row("SELECT COUNT(*) FROM tasks WHERE domain=?1 AND task_id=?2 AND (parent_task_id=?3 OR task_id=?3)",params![self.domain.as_str(),task,self.caller_task],|r|r.get(0))?;
        if n == 1 {
            Ok(())
        } else {
            Err(Error::Rejected("task_not_owned"))
        }
    }
    pub fn call(&mut self, method: &str, p: &Value) -> Result<Value, Error> {
        self.caller()?;
        if self
            .store
            .session_task(self.domain, self.caller_task)?
            .state
            == "cancelling"
            && !matches!(
                method,
                "report_done" | "plugness_report_done" | "status" | "plugness_status"
            )
        {
            return Err(Error::Rejected("caller_stopping"));
        }
        match method {
            "delegate" | "plugness_delegate" => self.delegate(p),
            "shared.note_append" | "plugness_note_append" => self.store.note_append(
                self.domain,
                string(p, "name")?,
                self.caller_session,
                string(p, "text")?,
                self.clock,
            ),
            "status" | "plugness_status" => {
                let t = string(p, "task_id")?;
                self.owns(t)?;
                Ok(json!({"tasks":[self.store.multiagent_status(self.domain,t)?]}))
            }
            "collect" | "plugness_collect" => {
                let t = string(p, "task_id")?;
                self.owns(t)?;
                self.store.multiagent_collect(self.domain, t)
            }
            "request_changes" | "plugness_request_changes" => self.amend(p),
            "cancel" | "plugness_cancel" => {
                let t = string(p, "task_id")?;
                self.owns(t)?;
                let task = self.store.ledger_transition(
                    self.domain,
                    &TransitionRequest {
                        task_id: t,
                        clock: self.clock,
                        actor: Actor::Coordinator { epoch: self.epoch },
                        event: Transition::Cancel {
                            reason: "cancel_requested".into(),
                        },
                    },
                )?;
                Ok(json!({"task_id":task.id,"state":task.state}))
            }
            "report_done" | "plugness_report_done" => {
                let t = p["task_id"].as_str().unwrap_or(self.caller_task);
                if t != self.caller_task {
                    return Err(Error::Rejected("task_not_owned"));
                }
                let (attempt,contract):(String,u64)=self.store.connection.query_row("SELECT attempt_id,contract_version FROM attempts WHERE domain=?1 AND task_id=?2 AND session_id=?3 AND ended IS NULL",params![self.domain.as_str(),t,self.caller_session],|r|Ok((r.get(0)?,r.get(1)?)))?;
                let artifacts = array_strings(&p["artifacts"])?;
                let current = self.store.session_task(self.domain, t)?;
                if contract < current.contract_version || current.state == "cancelling" {
                    let prefix = format!("{}/{}/", self.domain.as_str(), t);
                    if artifacts.iter().any(|key| {
                        !key.starts_with(&prefix)
                            || key
                                .split('/')
                                .any(|s| s.is_empty() || s == ".." || s == ".")
                    }) {
                        return Err(invalid());
                    }
                    let late = current.state == "cancelling";
                    let tx = self
                        .store
                        .connection
                        .transaction_with_behavior(TransactionBehavior::Immediate)?;
                    tx.execute("UPDATE attempts SET artifact_keys=?4 WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND ended IS NULL",params![self.domain.as_str(),t,attempt,json!(artifacts).to_string()])?;
                    if late {
                        tx.execute("UPDATE artifact_index SET late=1 WHERE domain=?1 AND task_id=?2 AND attempt_id=?3",params![self.domain.as_str(),t,attempt])?;
                    }
                    trail_store::append_in(
                        &tx,
                        self.domain,
                        &Event {
                            kind: "message".into(),
                            time: self.clock,
                            session: Some(self.caller_session.into()),
                            task: Some(t.into()),
                            attempt: Some(attempt.clone()),
                            actor: "agent".into(),
                            live_revision: self.live_revision,
                            payload: json!({"type":"submit","summary":string(p,"summary")?,"artifacts":artifacts,"evidence":p["evidence"],"stale":contract<current.contract_version,"late":late}),
                        },
                    )?;
                    tx.commit()?;
                    return Ok(
                        json!({"state":current.state,"stale":contract<current.contract_version,"late":late}),
                    );
                }
                // The run that owns this attempt is still reading the turn. It
                // makes T06 with the files it captured when the turn ends, so
                // the report is recorded here and changes no state.
                let task = self.store.record_agent_report(
                    self.domain,
                    &crate::ledger_transition::AgentReport {
                        task_id: t,
                        session: self.caller_session,
                        attempt: &attempt,
                        contract_version: contract,
                        summary: string(p, "summary")?,
                        artifacts: &artifacts,
                        evidence: &p["evidence"],
                        live_revision: self.live_revision,
                        clock: self.clock,
                    },
                )?;
                Ok(json!({"task_id":task.id,"state":task.state}))
            }
            "accept" | "plugness_accept" => {
                let t = string(p, "task_id")?;
                self.owns(t)?;
                let attempt = string(p, "attempt_id")?;
                let check:Option<(u64,String)>=self.store.connection.query_row("SELECT seq,payload FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND type='check_result' ORDER BY seq DESC LIMIT 1",params![self.domain.as_str(),t,attempt],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
                let (seq, raw) = check.ok_or(Error::Rejected("acceptance_invalid"))?;
                let check: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
                let task = self.store.ledger_transition(
                    self.domain,
                    &TransitionRequest {
                        task_id: t,
                        clock: self.clock,
                        actor: Actor::Coordinator { epoch: self.epoch },
                        event: Transition::Accept {
                            attempt: attempt.into(),
                            artifact_version: string(&check, "artifact_version")?.into(),
                            check_result_ref: seq,
                            rationale: string(p, "rationale")?.into(),
                            auto_accept: false,
                        },
                    },
                )?;
                if let Some(cache) = self.cache {
                    if let Some(bp) = self.target_blueprints.get(&task.blueprint) {
                        let _ = cache.accepted(
                            self.store,
                            self.domain,
                            &task.blueprint,
                            bp,
                            &task.id,
                            self.clock,
                        );
                    }
                }
                Ok(json!({"task_id":task.id,"state":task.state}))
            }
            _ => Err(Error::Rejected("unsupported_operation")),
        }
    }
    fn delegate(&mut self, p: &Value) -> Result<Value, Error> {
        let target = string(p, "blueprint")?;
        let sub: bool = self.store.connection.query_row(
            "SELECT parent_task_id IS NOT NULL FROM tasks WHERE domain=?1 AND task_id=?2",
            params![self.domain.as_str(), self.caller_task],
            |r| r.get(0),
        )?;
        if sub {
            return Err(Error::Rejected("delegate_denied"));
        }
        let entry = self.effective_blueprint["delegate"]
            .as_array()
            .and_then(|a| a.iter().find(|v| v["to"] == target))
            .ok_or(Error::Rejected("delegate_denied"))?;

        let task_type = request_task_type(p)?;
        let allowed_types = match entry.get("task_types") {
            None => Vec::new(),
            Some(value) => array_strings(value)?,
        };
        // Legacy entries without types accept only untyped requests. A declared
        // allowlist cannot be bypassed by omitting the request type.
        if match task_type {
            Some(kind) => !allowed_types.iter().any(|allowed| allowed == kind),
            None => !allowed_types.is_empty(),
        } {
            return Err(Error::Rejected("delegate_denied"));
        }

        let bp = self
            .target_blueprints
            .get(target)
            .ok_or(Error::Rejected("delegate_denied"))?;
        if bp["domains"]
            .as_array()
            .is_some_and(|domains| !domains.iter().any(|d| d == self.domain.as_str()))
        {
            return Err(Error::Rejected("domain_mismatch"));
        }
        let tools = array_strings(&entry["tools"])?;
        if tools.iter().any(|t| {
            t == "*"
                || !bp["tools"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == t))
        }) {
            return Err(Error::Rejected("delegate_denied"));
        }
        let task = &p["task"];
        let o = task.as_object().ok_or_else(invalid)?;
        if o.keys().any(|k| {
            !matches!(
                k.as_str(),
                "goal" | "inputs" | "done_criteria" | "scope" | "base_commit"
            )
        }) || string(task, "goal")?.is_empty()
            || task.get("done_criteria").is_none()
        {
            return Err(invalid());
        }
        if task
            .get("scope")
            .is_some_and(|scope| !subset(scope, self.scope))
        {
            return Err(Error::Rejected("delegation_exceeds_authority"));
        }

        if let Some(budget) = p.get("budget") {
            let limits = budget.as_object().ok_or_else(invalid)?;
            for (key, value) in limits {
                if !matches!(key.as_str(), "session_usd" | "task_usd" | "day_usd") {
                    return Err(invalid());
                }
                let amount = value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string())
                    .parse::<plugness_types::UsdAmount>()
                    .map_err(|_| invalid())?
                    .checked_micro_usd()
                    .ok_or_else(invalid)?;
                if amount == 0 || amount > self.remaining_budget {
                    return Err(Error::Rejected("delegation_exceeds_authority"));
                }
            }
        }
        let mut contract = typed_contract(task, task_type)?;
        if let Some(inputs) = contract.get_mut("inputs") {
            list_named_artifacts(&self.store.connection, self.domain, inputs)?;
        }
        let task = &contract;
        let id = child_id(&self.store.connection, self.domain, self.caller_task)?;
        // All delegation authority and input checks precede a possible hit.
        delegation_brief(&id, task)?;
        if let Some(cache) = self.cache {
            match cache.lookup(self.store, self.domain, target, bp, task, self.clock) {
                Ok(Some(hit)) => return Ok(hit),
                Ok(None) => (),
                Err(_) => {
                    let tx = self
                        .store
                        .connection
                        .transaction_with_behavior(TransactionBehavior::Immediate)?;
                    audit(
                        &tx,
                        self.domain,
                        self.clock,
                        "control",
                        Some(self.caller_task),
                        self.live_revision,
                        json!({"operation":"cache.lookup","result":"miss","reason":"cache_error","blueprint":target}),
                    )?;
                    tx.commit()?;
                }
            }
        }
        let tx = self
            .store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Recheck coordinator under the writer lock; no TOCTOU across task creation.
        let parent = session_store::read(&tx, self.domain, self.caller_task)?;
        if parent.epoch != self.epoch
            || !matches!(parent.state.as_str(), "running" | "waiting" | "checking")
        {
            return Err(Error::Rejected("stale_coordinator"));
        }
        let brief = delegation_brief(&id, task)?;
        tx.execute("INSERT INTO tasks(domain,task_id,parent_task_id,blueprint,state,epoch,created,updated,origin) VALUES(?1,?2,?3,?4,'queued',?5,?6,?6,'plugness')",params![self.domain.as_str(),id,self.caller_task,target,self.epoch,self.clock])?;
        tx.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,?2,1,?3,?4,?5)",params![self.domain.as_str(),id,task.to_string(),brief,self.clock])?;
        tx.execute("INSERT INTO task_authority(domain,task_id,tools,thread,budget,scope) VALUES(?1,?2,?3,?4,?5,?6)",params![self.domain.as_str(),id,json!(tools).to_string(),entry["thread"].to_string(),p["budget"].to_string(),self.scope.to_string()])?;
        audit(
            &tx,
            self.domain,
            self.clock,
            "delegation",
            Some(&id),
            self.live_revision,
            json!({"step":"created","target":target,"task_id":id,"task_type":task_type,"contract_version":1,"parent":self.caller_task}),
        )?;
        audit(
            &tx,
            self.domain,
            self.clock,
            "delegation",
            Some(&id),
            self.live_revision,
            json!({"step":"assigned","target":target,"task_id":id,"task_type":task_type,"contract_version":1,"tools":tools,"thread":entry["thread"],"budget":p["budget"],"contract_digest":plugness_ir::canonical::hash(task).map_err(|_|invalid())?}),
        )?;
        tx.commit()?;
        Ok(json!({"task_id":id,"handle":bp["handle"],"contract_version":1,"state":"queued"}))
    }
    fn amend(&mut self, p: &Value) -> Result<Value, Error> {
        let task = string(p, "task_id")?;
        self.owns(task)?;
        let mode = string(p, "mode")?;
        if !matches!(mode, "add" | "replace") {
            return Err(invalid());
        }
        let changes = p["changes"].as_object().ok_or_else(invalid)?;
        if changes.keys().any(|k| {
            !matches!(
                k.as_str(),
                "goal" | "inputs" | "done_criteria" | "scope" | "answers" | "budget"
            )
        }) {
            return Err(invalid());
        }
        if changes.get("scope").is_some_and(|s| !subset(s, self.scope)) {
            return Err(Error::Rejected("delegation_exceeds_authority"));
        }
        if let Some(budget) = changes.get("budget") {
            for (key, value) in budget.as_object().ok_or_else(invalid)? {
                if !matches!(key.as_str(), "session_usd" | "task_usd" | "day_usd") {
                    return Err(invalid());
                }
                let amount = value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string())
                    .parse::<plugness_types::UsdAmount>()
                    .map_err(|_| invalid())?
                    .checked_micro_usd()
                    .ok_or_else(invalid)?;
                if amount == 0 || amount > self.remaining_budget {
                    return Err(Error::Rejected("delegation_exceeds_authority"));
                }
            }
        }
        let mut changes = changes.clone();
        if let Some(inputs) = changes.get_mut("inputs") {
            list_named_artifacts(&self.store.connection, self.domain, inputs)?;
        }
        let changes = &changes;
        let tx = self
            .store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let before = session_store::read(&tx, self.domain, task)?;
        if !matches!(before.state.as_str(), "running" | "checking" | "waiting") {
            return Err(Error::Rejected("undefined_transition"));
        }
        let epoch: u64 = tx.query_row(
            "SELECT epoch FROM tasks WHERE domain=?1 AND task_id=?2",
            params![self.domain.as_str(), self.caller_task],
            |r| r.get(0),
        )?;
        if epoch != self.epoch {
            return Err(Error::Rejected("stale_coordinator"));
        }
        let raw: String = tx.query_row(
            "SELECT body FROM task_contracts WHERE domain=?1 AND task_id=?2 AND version=?3",
            params![self.domain.as_str(), task, before.contract_version],
            |r| r.get(0),
        )?;
        let mut body: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
        let old = body.clone();
        for (key, value) in changes {
            if mode == "add" && body[key].is_array() && value.is_array() {
                body[key]
                    .as_array_mut()
                    .unwrap()
                    .extend(value.as_array().unwrap().iter().cloned());
            } else {
                body[key] = value.clone();
            }
        }
        let version = before.contract_version + 1;
        let brief = delegation_brief(task, &body)?;
        tx.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,?2,?3,?4,?5,?6)",params![self.domain.as_str(),task,version,body.to_string(),brief,self.clock])?;
        tx.execute("UPDATE tasks SET contract_version=?3,state='running',reason=NULL,waiting_deadline=NULL,updated=?4 WHERE domain=?1 AND task_id=?2",params![self.domain.as_str(),task,version,self.clock])?;
        rebind_lease(&tx, self.domain, task, self.clock)?;
        audit(
            &tx,
            self.domain,
            self.clock,
            "message",
            Some(task),
            self.live_revision,
            json!({"type":"amend","mode":mode,"changes":changes,"old":old,"new":body,"source":"main-agent","contract_version":version}),
        )?;
        tx.commit()?;
        Ok(json!({"task_id":task,"contract_version":version,"state":"running"}))
    }
}
impl Store {
    pub fn multiagent_status(&mut self, domain: &DomainId, t: &str) -> Result<Value, Error> {
        let mut v = self.ledger_status(domain, t)?;
        let count = v["attempts"].as_array().map_or(0, Vec::len);
        v["progress"] = json!(format!(
            "State: {}; attempts: {}; check failures: {}",
            v["state"].as_str().unwrap_or("unknown"),
            count,
            v["check_failures"].as_u64().unwrap_or(0)
        ));
        if let Some(attempts) = v["attempts"].as_array_mut() {
            for a in attempts {
                for field in ["started", "ended"] {
                    if let Some(ms) = a[field].as_i64() {
                        a[field] =
                            json!(crate::extension_runtime::rfc3339(ms).map_err(|_| invalid())?);
                    }
                }
            }
        }
        Ok(v)
    }
    pub fn multiagent_collect(&mut self, domain: &DomainId, task: &str) -> Result<Value, Error> {
        let status = self.ledger_status(domain, task)?;
        let current = status["contract_version"].as_u64().ok_or_else(invalid)?;
        let last = status["attempts"]
            .as_array()
            .and_then(|v| v.last())
            .ok_or(Error::Rejected("no_attempt"))?;
        let attempt = last["attempt_id"].as_str().ok_or_else(invalid)?;
        let version = last["contract_version"].as_u64().ok_or_else(invalid)?;
        let submission:Option<String>=self.connection.query_row("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND type='message' AND json_extract(payload,'$.type')='submit' ORDER BY seq DESC LIMIT 1",params![domain.as_str(),task,attempt],|r|r.get(0)).optional()?;
        let submission: Value =
            serde_json::from_str(&submission.ok_or(Error::Rejected("no_attempt"))?)
                .map_err(|_| invalid())?;
        let check:Option<String>=self.connection.query_row("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND type='check_result' ORDER BY seq DESC LIMIT 1",params![domain.as_str(),task,attempt],|r|r.get(0)).optional()?;
        let check: Value = check
            .map(|s| serde_json::from_str(&s).map_err(|_| invalid()))
            .transpose()?
            .unwrap_or(json!({"result":"pending"}));
        let mut q=self.connection.prepare("SELECT key,checksum,version,late FROM artifact_index WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 ORDER BY key")?;
        let rows=q.query_map(params![domain.as_str(),task,attempt],|r|Ok((json!({"key":r.get::<_,String>(0)?,"checksum":r.get::<_,String>(1)?,"version":r.get::<_,u64>(2)?.to_string()}),r.get::<_,bool>(3)?)))?.collect::<Result<Vec<_>,_>>()?;
        let late = rows.iter().any(|(_, late)| *late) || submission["late"] == true;
        let artifacts: Vec<Value> = rows.into_iter().map(|(v, _)| v).collect();
        let unchecked = check.get("unchecked").cloned().unwrap_or(json!([]));
        let mut result = json!({"task_id":task,"attempt_id":attempt,"state":status["state"],"submission":{"summary":submission["summary"].as_str().unwrap_or(""),"evidence":submission["evidence"].as_array().cloned().unwrap_or_default()},"artifacts":artifacts,"check":{"result":check["result"],"detail":check["detail"].as_str().unwrap_or("")},"unchecked":unchecked,"stale":version<current,"late":late});
        if version < current {
            result["stale_detail"] =
                json!({"attempt_contract_version":version,"current_contract_version":current});
        }
        Ok(result)
    }
}

/// Fixed core template for structured delegation intake. No caller-selected files.
pub fn delegation_brief(id: &str, task: &Value) -> Result<String, Error> {
    let criteria = array_strings(&task["done_criteria"])?;
    if criteria.is_empty()
        || criteria.iter().any(|s| s.trim().is_empty())
        || string(task, "goal")?.trim().is_empty()
    {
        return Err(invalid());
    }
    let base = task["base_commit"].as_str().unwrap_or("HEAD");
    if !(matches!(base, "HEAD" | "none")
        || matches!(base.len(), 40 | 64) && base.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(invalid());
    }
    let values = json!({"task_id":id,"goal":task["goal"],"done_criteria":criteria,"base_commit":base,"inputs":task["inputs"].to_string(),"scope":task["scope"].to_string()});
    let brief = crate::brief_runtime::render("# Task {{task_id}}\n# Goal\n{{goal}}\n# Done criteria\n{{#each done_criteria}}- {{this}}\n{{/each}}# Base commit\n{{base_commit}}\n# Inputs\n{{inputs}}\n# Scope\n{{scope}}\n",&["task_id","goal","done_criteria","base_commit"],&["inputs","scope"],values.as_object().unwrap()).map_err(|_|invalid())?;
    match request_task_type(task)? {
        Some(kind) => Ok(format!("# Task type\n{kind}\n{brief}")),
        None => Ok(brief),
    }
}
