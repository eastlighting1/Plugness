//! Agent Link: one Agent calls another one like a tool and gets its answer.
//! The called Agent runs its own session with its own tools and boundary. The
//! call ends with the checked answer; nobody has to accept it.
use super::*;
use plugness_ir::delegation::Rules;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(300);
/// What `plugness_delegate` results and answers can hold at most.
const SUMMARY: usize = 2048;

/// The Blueprints that called each other up to this caller, the caller last.
pub(crate) fn chain(
    store: &Store,
    domain: &DomainId,
    task: &str,
    blueprint: &str,
) -> Result<Vec<String>, Error> {
    let mut chain = contract(store, domain, task)?["link"]["chain"]
        .as_array()
        .map(|names| names.iter().filter_map(|n| n.as_str().map(str::to_owned)).collect())
        .unwrap_or_else(Vec::new);
    chain.push(blueprint.into());
    Ok(chain)
}
pub(crate) fn contract(store: &Store, domain: &DomainId, task: &str) -> Result<Value, Error> {
    let raw: Option<String> = store
        .connection
        .query_row(
            "SELECT body FROM task_contracts WHERE domain=?1 AND task_id=?2 ORDER BY version DESC LIMIT 1",
            params![domain.as_str(), task],
            |r| r.get(0),
        )
        .optional()?;
    raw.map_or(Ok(Value::Null), |raw| serde_json::from_str(&raw).map_err(|_| invalid()))
}
/// The Blueprint behind a Blueprint name or a Handle.
pub(crate) fn target(blueprints: &Value, to: &str) -> Option<String> {
    let all = blueprints.as_object()?;
    if all.contains_key(to) {
        return Some(to.into());
    }
    all.iter()
        .find(|(_, spec)| spec["handle"] == to)
        .map(|(name, _)| name.clone())
}
/// Why a link call was refused, in the words of the link rules.
pub(crate) fn refusal(blueprint: &str, spec: &Value, to: &str, chain: &[String]) -> Option<&'static str> {
    Rules::compile(blueprint, spec).ok()?.evaluate(to, chain, None).cause
}

impl Service<'_> {
    /// Both Agents' names as other Agents see them.
    fn address(&self, blueprint: &str) -> String {
        self.target_blueprints[blueprint]["handle"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{blueprint}@{}", self.domain.as_str()))
    }
    pub(crate) fn link(
        &mut self,
        to: &str,
        input: &Value,
        base_commit: Option<&str>,
    ) -> Result<Value, Error> {
        self.caller()?;
        let chain = chain(self.store, self.domain, self.caller_task, self.caller_blueprint)?;
        if let Some(cause) = refusal(self.caller_blueprint, self.effective_blueprint, to, &chain) {
            return Err(Error::Rejected(cause));
        }
        let spec = self.target_blueprints.get(to).ok_or(Error::Rejected("invalid_target"))?;
        if spec["domains"]
            .as_array()
            .is_some_and(|domains| !domains.iter().any(|d| d == self.domain.as_str()))
        {
            return Err(Error::Rejected("domain_mismatch"));
        }
        let (from, called) = (self.address(self.caller_blueprint), self.address(to));
        // An Agent that waits for this answer through the Hub cannot be called.
        let origin = contract(self.store, self.domain, self.caller_task)?;
        let mut path = origin["hub"]["chain"].as_array().cloned().unwrap_or_default();
        if path.iter().any(|handle| *handle == called) {
            return Err(Error::Rejected("link_cycle"));
        }
        path.extend(chain.iter().map(|name| json!(self.address(name))));
        let id = child_id(&self.store.connection, self.domain, self.caller_task)?;
        let mut body = json!({
            "goal": format!("Answer one request of the Agent {from}. The request follows as a message. Reply with the answer only."),
            "done_criteria": ["The request is answered."],
            "inputs": [],
            "link": {"from": from, "chain": chain},
        });
        if let Some(base) = base_commit {
            body["base_commit"] = json!(base);
        }
        let brief = super::service::delegation_brief(&id, &body)?;
        let message = json!({"from":from,"type":"request","payload":input});
        let tx = self
            .store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO tasks(domain,task_id,parent_task_id,blueprint,state,epoch,created,updated,origin) VALUES(?1,?2,?3,?4,'queued',?5,?6,?6,'plugness')",params![self.domain.as_str(),id,self.caller_task,to,self.epoch,self.clock])?;
        tx.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,?2,1,?3,?4,?5)",params![self.domain.as_str(),id,body.to_string(),brief,self.clock])?;
        tx.execute("INSERT INTO task_authority(domain,task_id,tools,thread,budget,scope) VALUES(?1,?2,?3,?4,'null','{}')",params![self.domain.as_str(),id,spec["tools"].to_string(),json!("fresh").to_string()])?;
        tx.execute("INSERT INTO hub_inputs(domain,task_id,message_id,payload) VALUES(?1,?2,?2,?3)",params![self.domain.as_str(),id,message.to_string()])?;
        audit(
            &tx,
            self.domain,
            self.clock,
            "delegation",
            Some(self.caller_task),
            self.live_revision,
            json!({"step":"link","caller":from,"callee":called,"chain":path,"depth":chain.len(),"task_id":id,
                "input_digest":plugness_ir::canonical::hash(input).map_err(|_|invalid())?}),
        )?;
        tx.commit()?;
        let outcome = self.answer(&id);
        if outcome.is_err() {
            // Nobody reads a late answer.
            self.tick()?;
            let _ = self.call("cancel", &json!({"task_id":id}));
        }
        self.tick()?;
        let result = match &outcome {
            Ok(_) => "ok",
            Err(Error::Rejected(reason)) => reason,
            Err(_) => "error",
        };
        let tx = self
            .store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        audit(
            &tx,
            self.domain,
            self.clock,
            "delegation",
            Some(self.caller_task),
            self.live_revision,
            json!({"step":"link_end","caller":from,"callee":called,"task_id":id,"result":result}),
        )?;
        tx.commit()?;
        let answer = outcome?;
        Ok(json!({"from":called,"task_id":id,"truncated":answer.chars().count()>=SUMMARY,"answer":answer}))
    }
    fn tick(&mut self) -> Result<(), Error> {
        self.clock = crate::ipc_runtime::unix_millis()
            .map_err(|_| Error::Rejected("clock_unavailable"))?
            .max(self.clock);
        Ok(())
    }
    fn answer(&mut self, id: &str) -> Result<String, Error> {
        let begun = Instant::now();
        loop {
            let task = self.store.session_task(self.domain, id)?;
            match task.state.as_str() {
                "done" => {
                    let result = self.store.multiagent_collect(self.domain, id)?;
                    return Ok(result["submission"]["summary"].as_str().unwrap_or_default().into());
                }
                "failed" | "cancelled" => return Err(Error::Rejected("link_failed")),
                "checking" if crate::task_turns::decision_due(self.store, self.domain, id)? => {
                    self.tick()?;
                    let result = self.store.multiagent_collect(self.domain, id)?;
                    self.call("accept", &json!({"task_id":id,"attempt_id":result["attempt_id"],"rationale":"answer of a link call"}))?;
                    continue;
                }
                _ => (),
            }
            let caller = self.store.session_task(self.domain, self.caller_task)?;
            if !matches!(caller.state.as_str(), "running" | "waiting") {
                return Err(Error::Rejected("caller_stopping"));
            }
            if begun.elapsed() >= WAIT {
                return Err(Error::Rejected("link_timeout"));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}
