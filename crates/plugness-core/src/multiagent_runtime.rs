//! Routing/dispatch/cache operations against the same Domain ledger. The host
//! is handed an already claimed task; host admission remains the session runner.
use super::*;
pub struct Dispatch<'a> {
    pub owner: &'a str,
    pub lease_id: &'a str,
    pub clock: i64,
    pub operations: &'a Value,
    pub budget_open: bool,
    /// Only tasks that this task delegated.
    pub parent: Option<&'a str>,
}
#[derive(Debug)]
pub struct Amendment {
    /// The contract version that this amendment made.
    pub contract_version: u64,
    pub sequence: u64,
    pub live_revision: u64,
    pub text: String,
}
/// A daemon owns this factory and its driver map. Starting MUST use the normal
/// measured preflight/lifecycle; stopping returns true only after OS termination.
pub trait Hosts {
    /// Startup recovery uses an admitted owner rather than replaying a write or
    /// trusting a persisted PID. Implementations must perform the named step.
    fn recover_pending(
        &mut self,
        _root: &std::path::Path,
        _store: &mut Store,
        _domain: &DomainId,
        _task: &str,
        _clock: i64,
        _step: &str,
        _max_attempts:u64,
    ) -> Result<(), Error> {
        Err(Error::Rejected("trusted_recovery_owner_required"))
    }
    fn poll(&mut self, _store: &mut Store, _domain: &DomainId) -> Result<(), Error> {
        Ok(())
    }
    fn start_claimed(
        &mut self,
        store: &mut Store,
        domain: &DomainId,
        task: &session_store::Task,
    ) -> Result<(), Error>;
    fn stop(&mut self, task: &str) -> Result<bool, Error>;
    /// How many sessions the Scaler wants, given what the queue asks for now. A
    /// daemon keeps one answer for `scale.interval`.
    fn target(&mut self, now_wanted: u64, _operations: &Value, _clock: i64) -> u64 {
        now_wanted
    }
    /// The seats that the applied configuration declares. A seat is a Blueprint
    /// with a Handle, and one seat runs one session at a time.
    fn seats(&self) -> Seats {
        Seats::default()
    }
    /// True when nobody works on a claimed or running task any more, although
    /// its lease has not expired. Only confirmed absence counts.
    fn abandoned(&mut self, _task: &session_store::Task) -> Result<bool, Error> {
        Ok(false)
    }
}
#[derive(Clone, Default)]
pub struct Seats {
    handles: std::collections::BTreeMap<String, String>,
    /// `fixer`, `fixer-01` and `fixer-02` can stand in for each other if they
    /// differ in nothing but their Handle. In name order.
    equal: std::collections::BTreeMap<String, Vec<String>>,
    /// How long one call of each Connector may take, in milliseconds.
    pub(crate) connectors: std::collections::BTreeMap<String, i64>,
}
impl Seats {
    /// The longest time that this tool may be silent before it answers.
    fn call_limit(&self, tool: &str) -> i64 {
        self.connectors
            .iter()
            .filter(|(name, _)| {
                tool.rsplit("mcp__plugness__").next().is_some_and(|tool| {
                    tool.strip_prefix(name.as_str())
                        .is_some_and(|rest| rest.starts_with("__") || rest.starts_with('.'))
                })
            })
            .map(|(_, limit)| *limit)
            .max()
            .unwrap_or(0)
    }
    pub fn of(document: &Value, domain: &DomainId) -> Self {
        let mut seats = Self::default();
        let mut groups = std::collections::BTreeMap::<String, Vec<String>>::new();
        for resource in document["resources"].as_array().into_iter().flatten() {
            if resource["kind"] == "Connector" {
                let limit = resource["spec"]["timeout"].as_str().unwrap_or("30s");
                if let (Some(name), Ok(limit)) = (
                    resource["name"].as_str(),
                    limit.parse::<plugness_types::Duration>(),
                ) {
                    seats
                        .connectors
                        .insert(name.into(), i64::try_from(limit.as_millis()).unwrap_or(i64::MAX / 2));
                }
            }
            let (Some("Blueprint"), Some(name), Some(handle)) = (
                resource["kind"].as_str(),
                resource["name"].as_str(),
                resource["spec"]["handle"].as_str(),
            ) else {
                continue;
            };
            if handle.rsplit_once('@').map(|h| h.1) != Some(domain.as_str()) {
                continue;
            }
            let mut spec = resource["spec"].clone();
            if let Some(spec) = spec.as_object_mut() {
                spec.remove("handle");
            }
            seats.handles.insert(name.into(), handle.into());
            if let Ok(hash) = plugness_ir::canonical::hash(&spec) {
                let role = match name.rsplit_once('-') {
                    Some((role, number)) if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) => role,
                    _ => name,
                };
                groups.entry(format!("{role} {hash}")).or_default().push(name.into());
            }
        }
        for mut names in groups.into_values().filter(|names| names.len() > 1) {
            names.sort();
            for name in &names {
                seats.equal.insert(name.clone(), names.clone());
            }
        }
        seats
    }
    /// The Blueprint that answers for a Handle of this Domain.
    pub(crate) fn blueprint(&self, handle: &str) -> Option<&str> {
        self.handles
            .iter()
            .find(|(_, seat)| *seat == handle)
            .map(|(name, _)| name.as_str())
    }
    fn free(&self, tx: &Transaction<'_>, domain: &DomainId, blueprint: &str) -> Result<bool, Error> {
        let Some(handle) = self.handles.get(blueprint) else {
            return Ok(true);
        };
        // A claimed task gets its Handle only after its Workcell is ready. A task
        // that returned to the queue keeps its Handle for its next attempt.
        Ok(tx.query_row("SELECT NOT EXISTS(SELECT 1 FROM handles h WHERE h.domain=?1 AND h.handle=?2 AND h.session_id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM tasks t WHERE t.domain=h.domain AND t.task_id=h.task_id AND t.state='queued')) AND NOT EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND blueprint=?3 AND state IN ('claimed','running','waiting','checking','reconcile','cancelling'))",params![domain.as_str(),handle,blueprint],|r|r.get(0))?)
    }
    /// The seat that takes a queued task: its own, or a free equal one when no
    /// Main chose the seat. `None` keeps the task in the queue.
    fn choose(
        &self,
        tx: &Transaction<'_>,
        domain: &DomainId,
        blueprint: &str,
        chosen_by_main: bool,
    ) -> Result<Option<String>, Error> {
        if self.free(tx, domain, blueprint)? {
            return Ok(Some(blueprint.into()));
        }
        if !chosen_by_main {
            for other in self.equal.get(blueprint).into_iter().flatten() {
                if other != blueprint && self.free(tx, domain, other)? {
                    return Ok(Some(other.clone()));
                }
            }
        }
        Ok(None)
    }
}
/// A claim whose launcher never began returns to the queue as it was.
pub fn unclaim(
    store: &mut Store,
    domain: &DomainId,
    task: &str,
    max_attempts: u64,
) -> Result<(), Error> {
    use crate::ledger_transition::{Actor, Event, TransitionRequest};
    for stop in [true, false] {
        let now = crate::ipc_runtime::unix_millis().map_err(|_| invalid())?;
        let clock = now.max(store.session_task(domain, task)?.updated);
        let event = if stop {
            Event::Cancel {
                reason: "stalled".into(),
            }
        } else {
            Event::HostTerminated {
                max_attempts: max_attempts.max(1).saturating_add(1),
                not_before: clock,
            }
        };
        store.ledger_transition(
            domain,
            &TransitionRequest {
                task_id: task,
                clock,
                actor: Actor::Core,
                event,
            },
        )?;
    }
    Ok(())
}
/// A silent session is not a stalled one while the tasks that it delegated are
/// under way, while a Connector works for it, or while a person decides. Returns
/// the last time at which one of these was true.
pub(crate) fn occupied_until(
    store: &Store,
    domain: &DomainId,
    task: &str,
    seats: &Seats,
    clock: i64,
) -> Result<i64, Error> {
    let (open, settled): (bool, i64) = store.connection.query_row(
        "SELECT COALESCE(MAX(state NOT IN ('checking','done','failed','cancelled')),0),COALESCE(MAX(updated),0) FROM tasks WHERE domain=?1 AND parent_task_id=?2",
        params![domain.as_str(), task],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if open {
        return Ok(clock);
    }
    let call = store
        .connection
        .query_row(
            "SELECT e.time,COALESCE(json_extract(e.payload,'$.tool'),'') FROM trail e JOIN attempts a ON a.domain=e.domain AND a.session_id=e.session AND a.ended IS NULL WHERE e.domain=?1 AND a.task_id=?2 AND e.type='decision' AND json_extract(e.payload,'$.decision')!='deny' AND NOT EXISTS(SELECT 1 FROM trail h WHERE h.domain=e.domain AND h.session=e.session AND h.seq>e.seq AND NOT (h.type='host_event' AND json_extract(h.payload,'$.type')='connector')) ORDER BY e.seq DESC LIMIT 1",
            params![domain.as_str(), task],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?;
    let busy = call.map_or(0, |(since, tool)| match seats.call_limit(&tool) {
        0 => 0,
        limit => clock.min(since.saturating_add(limit)),
    });
    // Time that a person took to decide, or that passed before this step, is not
    // silence of the session.
    let moved: i64 = store.connection.query_row(
        "SELECT COALESCE(MAX(time),0) FROM trail WHERE domain=?1 AND task=?2 AND type IN ('state_transition','approval_decision','control')",
        params![domain.as_str(), task],
        |r| r.get(0),
    )?;
    Ok(settled.max(busy).max(moved))
}
pub struct Coordinator {
    pub worker: String,
    /// A Main without a daemon starts only the tasks that it delegated.
    pub parent: Option<String>,
}
impl Coordinator {
    pub fn tick(
        &self,
        store: &mut Store,
        domain: &DomainId,
        operations: &Value,
        clock: i64,
        budget_open: bool,
        hosts: &mut dyn Hosts,
    ) -> Result<Value, Error> {
        store.check_domain(domain)?;
        // Receiver effects are core-owned and transactional, independent of
        // whether capacity is available to start another host this tick.
        super::hub::consume(store, domain, clock, 100, &hosts.seats())?;
        hosts.poll(store, domain)?;
        let scale = &operations["scale"];
        let max = scale["max"].as_u64().unwrap_or(4);
        let k = scale["k"].as_u64().unwrap_or(1);
        let attempts = scale["retries"]["max"].as_u64().unwrap_or(3);
        let timeout = scale["idle_timeout"]
            .as_str()
            .unwrap_or("10m")
            .parse::<plugness_types::Duration>()
            .map_err(|_| invalid())?
            .as_millis() as i64;
        let backoff = crate::worker_pool::Backoff::of(operations);
        // The queue length is the unfinished work that needs an Agent. A task
        // that only waits for the tasks it delegated does not need another one,
        // and a delivered task waits for its decision without an Agent.
        let (queued, active): (u64, u64) = store.connection.query_row(
            "SELECT COALESCE(SUM(t.state='queued' AND (?2 IS NULL OR t.task_id IN (SELECT task_id FROM tasks d WHERE d.domain=?1 AND d.task_id IN (WITH RECURSIVE below(id) AS (SELECT task_id FROM tasks WHERE domain=?1 AND parent_task_id=?2 UNION SELECT c.task_id FROM tasks c JOIN below ON c.parent_task_id=below.id WHERE c.domain=?1) SELECT id FROM below)))),0), COALESCE(SUM(t.state NOT IN ('queued','checking') AND (?2 IS NULL OR t.task_id IN (SELECT task_id FROM tasks d WHERE d.domain=?1 AND d.task_id IN (WITH RECURSIVE below(id) AS (SELECT task_id FROM tasks WHERE domain=?1 AND parent_task_id=?2 UNION SELECT c.task_id FROM tasks c JOIN below ON c.parent_task_id=below.id WHERE c.domain=?1) SELECT id FROM below)))),0) FROM tasks t WHERE t.domain=?1 AND t.state IN ('queued','claimed','running','waiting','checking','reconcile','cancelling') AND (t.state='queued' OR NOT EXISTS(SELECT 1 FROM tasks c WHERE c.domain=t.domain AND c.parent_task_id=t.task_id AND c.state NOT IN ('done','failed','cancelled')))",
            params![domain.as_str(), self.parent],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let target = hosts.target(
            scale_target(queued.saturating_add(active), k, max)?,
            operations,
            clock,
        );
        let mut expired = store.sweep_leases(
            domain,
            clock,
            attempts,
            i64::try_from(backoff.base_ms).map_err(|_| invalid())?,
        )?;
        let open = {
            let mut q = store.connection.prepare(
                "SELECT task_id FROM tasks WHERE domain=?1 AND state IN ('claimed','running') ORDER BY task_id",
            )?;
            q.query_map([domain.as_str()], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?
        };
        for task in open {
            let current = store.session_task(domain, &task)?;
            if expired.contains(&task) || !hosts.abandoned(&current)? {
                continue;
            }
            match current.state.as_str() {
                "claimed" => unclaim(store, domain, &task, attempts)?,
                "running" => expired.push(task),
                _ => (),
            }
        }
        let running = {
            let mut q=store.connection.prepare("SELECT t.task_id,COALESCE(MAX(e.time),a.started),t.attempt_count FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id AND a.ended IS NULL LEFT JOIN trail e ON e.domain=t.domain AND e.session=a.session_id AND e.type IN ('decision','host_event','message','check_result','shield','egress') WHERE t.domain=?1 AND t.state='running' GROUP BY t.task_id ORDER BY a.started,t.task_id")?;
            q.query_map([domain.as_str()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, u64>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?
        };
        let mut stopped = Vec::new();
        let mut outstanding = Vec::new();
        let cancelling = {
            let mut q = store.connection.prepare(
                "SELECT task_id FROM tasks WHERE domain=?1 AND state='cancelling' AND (lease_owner IS NULL OR lease_owner=?2 OR lease_expires IS NULL OR lease_expires<=?3) ORDER BY task_id",
            )?;
            q.query_map(params![domain.as_str(), self.worker, clock], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?
        };
        for task in cancelling {
            if hosts.stop(&task)? {
                store.ledger_transition(
                    domain,
                    &crate::ledger_transition::TransitionRequest {
                        task_id: &task,
                        clock,
                        actor: crate::ledger_transition::Actor::Core,
                        event: crate::ledger_transition::Event::HostTerminated {
                            max_attempts: attempts,
                            not_before: clock,
                        },
                    },
                )?;
                stopped.push(task);
            } else {
                outstanding.push(task);
            }
        }
        for (task, last, count) in &running {
            // Another launcher owns a task with a live lease of its own.
            let current = store.session_task(domain, task)?;
            if current.lease_owner.as_deref() != Some(self.worker.as_str())
                && !expired.contains(task)
            {
                continue;
            }
            if !expired.contains(task)
                && (!idle("running", *last, clock, timeout)
                    || !idle("running", occupied_until(store, domain, task, &hosts.seats(), clock)?, clock, timeout))
            {
                continue;
            }
            if !hosts.stop(task)? {
                outstanding.push(task.clone());
                continue;
            }
            let tx = store
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            audit(
                &tx,
                domain,
                clock,
                "control",
                Some(task),
                0,
                json!({"action":"stop","source":"scaler","reason":if expired.contains(task){"lease_expired"}else{"idle"}}),
            )?;
            tx.commit()?;
            let next = backoff.after(task, *count, clock)?;
            let event = if *count >= attempts {
                crate::ledger_transition::Event::FailRunning {
                    reason: "retries_exhausted".into(),
                    max_attempts: attempts,
                }
            } else {
                crate::ledger_transition::Event::HostLost {
                    confirmed_absent: true,
                    max_attempts: attempts,
                    not_before: next,
                }
            };
            match store.ledger_transition(
                domain,
                &crate::ledger_transition::TransitionRequest {
                    task_id: task,
                    clock,
                    actor: crate::ledger_transition::Actor::Core,
                    event,
                },
            ) {
                Ok(_) => stopped.push(task.clone()),
                Err(Error::Rejected("write_unresolved")) => {
                    store.ledger_transition(
                        domain,
                        &crate::ledger_transition::TransitionRequest {
                            task_id: task,
                            clock,
                            actor: crate::ledger_transition::Actor::Core,
                            event: crate::ledger_transition::Event::WriteUnconfirmed,
                        },
                    )?;
                    outstanding.push(task.clone());
                }
                // The session itself noticed the lost lease first.
                Err(Error::Rejected(_)) if store.session_task(domain, task)?.state != "running" => {
                    stopped.push(task.clone());
                }
                Err(e) => return Err(e),
            }
        }
        let mut started = Vec::new();
        let mut failed = Vec::new();
        for _ in active..target {
            let lease = uuid()?;
            let Some(task) = store.dispatch_seated(
                domain,
                &Dispatch {
                    owner: &self.worker,
                    lease_id: &lease,
                    clock,
                    operations,
                    budget_open,
                    parent: self.parent.as_deref(),
                },
                &hosts.seats(),
            )?
            else {
                break;
            };
            match hosts.start_claimed(store, domain, &task) {
                Ok(()) => started.push(task.id),
                Err(_) => {
                    // A failed start may have spawned a host. Never leave it eligible
                    // for ordinary claimed-lease requeue until shutdown is confirmed.
                    let current = store.session_task(domain, &task.id)?;
                    let failure_clock = clock.max(current.updated);
                    if current.state == "claimed" {
                        if hosts.stop(&task.id).unwrap_or(false) {
                            store.fail_session_setup(
                                domain,
                                &task.id,
                                "host_start_failed",
                                failure_clock,
                            )?;
                        } else {
                            store.ledger_transition(
                                domain,
                                &crate::ledger_transition::TransitionRequest {
                                    task_id: &task.id,
                                    clock: failure_clock,
                                    actor: crate::ledger_transition::Actor::Core,
                                    event: crate::ledger_transition::Event::Cancel {
                                        reason: "stopped".into(),
                                    },
                                },
                            )?;
                            outstanding.push(task.id.clone());
                        }
                    } else if matches!(current.state.as_str(), "running" | "waiting" | "checking") {
                        store.ledger_transition(
                            domain,
                            &crate::ledger_transition::TransitionRequest {
                                task_id: &task.id,
                                clock: failure_clock,
                                actor: crate::ledger_transition::Actor::Core,
                                event: crate::ledger_transition::Event::Cancel {
                                    reason: "stopped".into(),
                                },
                            },
                        )?;
                        if hosts.stop(&task.id).unwrap_or(false) {
                            store.ledger_transition(
                                domain,
                                &crate::ledger_transition::TransitionRequest {
                                    task_id: &task.id,
                                    clock: failure_clock,
                                    actor: crate::ledger_transition::Actor::Core,
                                    event: crate::ledger_transition::Event::HostTerminated {
                                        max_attempts: attempts,
                                        not_before: failure_clock,
                                    },
                                },
                            )?;
                        } else {
                            outstanding.push(task.id.clone());
                        }
                    }
                    failed.push(task.id)
                }
            }
        }
        Ok(
            json!({"target":target,"started":started,"start_failed":failed,"stopped":stopped,"termination_pending":outstanding}),
        )
    }
}
impl Store {
    pub fn pending_amendments(
        &self,
        domain: &DomainId,
        task: &str,
        attempt: &str,
    ) -> Result<Vec<Amendment>, Error> {
        self.check_domain(domain)?;
        let valid:bool=self.connection.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND ended IS NULL)",params![domain.as_str(),task,attempt],|r|r.get(0))?;
        if !valid {
            return Err(Error::Rejected("stale_attempt"));
        }
        let after:u64=self.connection.query_row("SELECT COALESCE(MAX(json_extract(payload,'$.through_sequence')),0) FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND type='control' AND json_extract(payload,'$.operation')='amendments.delivered'",params![domain.as_str(),task,attempt],|r|r.get(0))?;
        let mut q=self.connection.prepare("SELECT seq,live_revision,payload FROM trail WHERE domain=?1 AND task=?2 AND seq>?3 AND type='message' AND json_extract(payload,'$.type')='amend' AND json_extract(payload,'$.source')='main-agent' ORDER BY seq LIMIT 128")?;
        let rows = q
            .query_map(params![domain.as_str(), task, after], |r| {
                Ok((
                    r.get::<_, u64>(0)?,
                    r.get::<_, u64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut out = Vec::new();
        for (sequence, live_revision, raw) in rows {
            let p: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
            let text = format!(
                "Task contract {} amendment ({}): {}",
                p["contract_version"], p["mode"], p["changes"]
            );
            let mut start = 0;
            while start < text.len() {
                let mut end = (start + 1900).min(text.len());
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                out.push(Amendment {
                    sequence,
                    contract_version: p["contract_version"].as_u64().ok_or_else(invalid)?,
                    live_revision,
                    text: text[start..end].into(),
                });
                start = end;
            }
        }
        Ok(out)
    }
    /// Only after every block through this sequence was injected successfully.
    pub fn acknowledge_amendments(
        &mut self,
        domain: &DomainId,
        task: &str,
        attempt: &str,
        through: u64,
        clock: i64,
    ) -> Result<(), Error> {
        self.check_domain(domain)?;
        if !session_store::time(clock) {
            return Err(invalid());
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM trail WHERE domain=?1 AND task=?2 AND seq=?3 AND type='message' AND json_extract(payload,'$.type')='amend') AND EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND task_id=?2 AND attempt_id=?4 AND ended IS NULL)",params![domain.as_str(),task,through,attempt],|r|r.get(0))?;
        if !valid {
            return Err(Error::Rejected("stale_amendment"));
        }
        trail_store::append_in(
            &tx,
            domain,
            &Event {
                kind: "control".into(),
                time: clock,
                session: None,
                task: Some(task.into()),
                attempt: Some(attempt.into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"operation":"amendments.delivered","through_sequence":through}),
            },
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn resolve_route(
        &mut self,
        domain: &DomainId,
        id: &str,
        blueprint: &str,
        operator: &crate::operator_auth::Operator<'_>,
        clock: i64,
    ) -> Result<Value, Error> {
        operator.run(||{
        self.check_domain(domain)?;blueprint.parse::<plugness_types::Name>().map_err(|_|invalid())?;
        let tx=self.connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (request,candidates):(String,String)=tx.query_row("SELECT request,candidates FROM route_requests WHERE domain=?1 AND approval_id=?2",params![domain.as_str(),id],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let request:Value=serde_json::from_str(&request).map_err(|_|invalid())?;
        let candidates:Value=serde_json::from_str(&candidates).map_err(|_|invalid())?;
        if !candidates.as_array().is_some_and(|a|a.iter().any(|v|v==blueprint)){return Err(Error::Rejected("blueprint_not_candidate"));}
        if !crate::approval_lifecycle::approve_route_in(&tx,domain,id,clock).map_err(|_|Error::Rejected("approval_invalid"))?{tx.commit()?;return Ok(json!({"state":"denied","reason":"timeout"}));}
        let task=crate::multiagent::service::queue_in(&tx,domain,blueprint,&crate::task_routing::contract(&request)?,"operator",clock)?;
        audit(&tx,domain,clock,"delegation",Some(&task),0,json!({"step":"route","basis":"review_decision","approval_id":id,"blueprint":blueprint}))?;
        tx.commit()?;Ok(json!({"task_id":task,"state":"queued","blueprint":blueprint}))
    }).map_err(|_|Error::Rejected("not_authorized"))?
    }
    pub fn dispatch_next(
        &mut self,
        domain: &DomainId,
        r: &Dispatch<'_>,
    ) -> Result<Option<session_store::Task>, Error> {
        self.dispatch_seated(domain, r, &Seats::default())
    }
    pub fn dispatch_seated(
        &mut self,
        domain: &DomainId,
        r: &Dispatch<'_>,
        seats: &Seats,
    ) -> Result<Option<session_store::Task>, Error> {
        self.check_domain(domain)?;
        if !session_store::id(r.owner)
            || !session_store::id(r.lease_id)
            || !session_store::time(r.clock)
        {
            return Err(invalid());
        }
        let dispatch = &r.operations["dispatch"];
        let limit = dispatch["max_concurrent"].as_u64().unwrap_or(4);
        let lease = dispatch["lease"]
            .as_str()
            .unwrap_or("10m")
            .parse::<plugness_types::Duration>()
            .map_err(|_| invalid())?
            .as_millis();
        let expires = r
            .clock
            .checked_add(lease.try_into().map_err(|_| invalid())?)
            .filter(|v| session_store::time(*v))
            .ok_or_else(invalid)?;
        if limit == 0 || lease == 0 {
            return Err(invalid());
        }
        // Policies add conditions per Blueprint. Without one, a queued task is
        // ready as soon as there is room.
        let none = Vec::new();
        let policies = match &dispatch["policies"] {
            Value::Null => &none,
            value => value.as_array().ok_or_else(invalid)?,
        };
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let occupied:u64=tx.query_row("SELECT COUNT(*) FROM tasks WHERE domain=?1 AND state IN ('claimed','running','waiting','checking','reconcile','cancelling')",[domain.as_str()],|r|r.get(0))?;
        if !r.budget_open || occupied >= limit {
            return Ok(None);
        }
        // `plugness run` claims its own new task within moments.
        let candidates = {
            let mut q=tx.prepare("SELECT task_id,blueprint,parent_task_id IS NOT NULL FROM tasks WHERE domain=?1 AND state='queued' AND not_before<=?2 AND (reason IS NULL OR reason!='dependency') AND (?3 IS NULL OR task_id IN (SELECT task_id FROM tasks d WHERE d.domain=?1 AND d.task_id IN (WITH RECURSIVE below(id) AS (SELECT task_id FROM tasks WHERE domain=?1 AND parent_task_id=?3 UNION SELECT c.task_id FROM tasks c JOIN below ON c.parent_task_id=below.id WHERE c.domain=?1) SELECT id FROM below))) AND NOT (attempt_count=0 AND created>?2-60000 AND EXISTS(SELECT 1 FROM task_contracts c WHERE c.domain=tasks.domain AND c.task_id=tasks.task_id AND json_extract(c.body,'$.run') IS NOT NULL)) ORDER BY created,task_id")?;
            q.query_map(params![domain.as_str(), r.clock, r.parent], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?))
            })?
            .collect::<Result<Vec<_>, _>>()?
        };
        for (task, bp, chosen_by_main) in candidates {
            let count:u64=tx.query_row("SELECT COUNT(*) FROM tasks WHERE domain=?1 AND blueprint=?2 AND state='queued' AND not_before<=?3",params![domain.as_str(),bp,r.clock],|r|r.get(0))?;
            let mut conditions = policies.iter().filter(|p| p["blueprint"] == bp).peekable();
            let id = match conditions.peek() {
                None => None,
                Some(_) => {
                    let met = conditions.find(|p| p["min_queue"].as_u64().unwrap_or(1) <= count);
                    let Some(policy) = met else { continue };
                    Some(string(policy, "id")?)
                }
            };
            let Some(seat) = seats.choose(&tx, domain, &bp, chosen_by_main)? else {
                continue;
            };
            tx.execute("UPDATE tasks SET state='claimed',reason=NULL,lease_owner=?3,lease_expires=?4,attempt_count=attempt_count+1,updated=?5,blueprint=?6 WHERE domain=?1 AND task_id=?2 AND state='queued'",params![domain.as_str(),task,r.owner,expires,r.clock,seat])?;
            tx.execute("INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires,policy_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![domain.as_str(),r.lease_id,task,r.owner,r.clock,lease,expires,id.unwrap_or("default")])?;
            session_store::advance_main_epoch_in(&tx, domain, &task, r.clock)?;
            audit(
                &tx,
                domain,
                r.clock,
                "state_transition",
                Some(&task),
                0,
                if seat == bp {
                    json!({"from":"queued","to":"claimed","policy_id":id,"lease_owner":r.owner,"lease_expires":expires})
                } else {
                    json!({"from":"queued","to":"claimed","policy_id":id,"lease_owner":r.owner,"lease_expires":expires,"blueprint":seat,"requested_blueprint":bp})
                },
            )?;
            let result = session_store::read(&tx, domain, &task)?;
            tx.commit()?;
            return Ok(Some(result));
        }
        tx.commit()?;
        Ok(None)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn route_request(
        &mut self,
        domain: &DomainId,
        routes: &Value,
        snapshot: &str,
        request: &Value,
        classified: Option<&str>,
        eligible: &[String],
        clock: i64,
        timeout_ms: i64,
    ) -> Result<Value, Error> {
        self.check_domain(domain)?;
        if !session_store::time(clock) || timeout_ms <= 0 {
            return Err(invalid());
        }
        let expires = clock
            .checked_add(timeout_ms)
            .filter(|v| session_store::time(*v))
            .ok_or_else(invalid)?;
        let mut result = route(
            routes,
            request["task_type"].as_str(),
            string(request, "text")?,
            classified,
        )?;
        let chosen = result["blueprint"].as_str();
        let allowed = chosen.is_none_or(|b| eligible.iter().any(|v| v == b));
        let digest = plugness_ir::canonical::hash(request).map_err(|_| invalid())?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        audit(
            &tx,
            domain,
            clock,
            "delegation",
            None,
            0,
            json!({"step":"route","basis":result["basis"],"blueprint":chosen,"request_digest":digest,"routes_snapshot_id":snapshot,"eligible":allowed,"candidates":routes["intent"]["classify"]["choices"]}),
        )?;
        if !allowed {
            tx.commit()?;
            return Err(Error::Rejected("blueprint_domain_denied"));
        }
        if chosen.is_none() && result["routing"] == "pending_review" {
            let seq = trail_store::next_sequence_in(&tx, domain)?;
            let id = plugness_ir::approval::ApprovalId::from_sequence(seq)
                .map_err(|_| invalid())?
                .as_str()
                .to_owned();
            let candidates: Vec<_> = eligible
                .iter()
                .filter(|bp| {
                    // Without a list of choices every Blueprint of the Domain
                    // can take the request.
                    routes["intent"]["classify"]["choices"]
                        .as_array()
                        .is_none_or(|c| c.iter().any(|c| c == bp.as_str()))
                })
                .collect();
            let summary = format!("Routing request sha256:{digest}");
            tx.execute("INSERT INTO approvals(domain,approval_id,kind,status,subject_digest,subject_summary,requested,expires) VALUES(?1,?2,'route_review','pending',?3,?4,?5,?6)",params![domain.as_str(),id,digest,summary,clock,expires])?;
            tx.execute("INSERT INTO route_requests(domain,approval_id,request,candidates) VALUES(?1,?2,?3,?4)",params![domain.as_str(),id,request.to_string(),json!(candidates).to_string()])?;
            audit(
                &tx,
                domain,
                clock,
                "approval_request",
                None,
                0,
                json!({"approval_id":id,"kind":"route_review","subject_digest":digest,"summary":summary,"expires":expires}),
            )?;
            result["approval_id"] = json!(id);
        }
        tx.commit()?;
        Ok(result)
    }
    /// TTL is read at every lookup. Shortening it takes effect immediately;
    /// extending it cannot resurrect an entry past its stored expiry.
    #[allow(clippy::too_many_arguments)]
    pub fn result_lookup(
        &mut self,
        domain: &DomainId,
        key: &str,
        bp: &Value,
        classes: &Value,
        ttl_ms: i64,
        clock: i64,
    ) -> Result<Option<Value>, Error> {
        self.check_domain(domain)?;
        if !cacheable(bp, classes) {
            return Ok(None);
        }
        let key = key.strip_prefix("sha256:").unwrap_or(key);
        key.parse::<plugness_types::Sha256>()
            .map_err(|_| invalid())?;
        if ttl_ms < 0 || !session_store::time(clock) {
            return Err(invalid());
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row:Option<(Vec<u8>,String,i64,i64)>=tx.query_row("SELECT result,blueprint_hash,created,expires FROM result_cache WHERE domain=?1 AND key=?2",params![domain.as_str(),key],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
        let Some((bytes, hash, created, expires)) = row else {
            return Ok(None);
        };
        if clock < created || expires <= clock || created.saturating_add(ttl_ms) <= clock {
            return Ok(None);
        }
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|_| Error::Rejected("cache_integrity"))?;
        audit(
            &tx,
            domain,
            clock,
            "cache_hit",
            None,
            0,
            json!({"key":key,"blueprint_hash":hash}),
        )?;
        tx.execute(
            "UPDATE result_cache SET hit_count=hit_count+1 WHERE domain=?1 AND key=?2",
            params![domain.as_str(), key],
        )?;
        tx.commit()?;
        Ok(Some(value))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn result_put(
        &mut self,
        domain: &DomainId,
        key: &str,
        blueprint_hash: &str,
        bp: &Value,
        classes: &Value,
        value: &Value,
        ttl_ms: i64,
        clock: i64,
    ) -> Result<bool, Error> {
        self.check_domain(domain)?;
        if !cacheable(bp, classes) {
            return Ok(false);
        }
        let key = key.strip_prefix("sha256:").unwrap_or(key);
        key.parse::<plugness_types::Sha256>()
            .map_err(|_| invalid())?;
        if ttl_ms < 0 || !session_store::time(clock) {
            return Err(invalid());
        }
        let expires = clock
            .checked_add(ttl_ms)
            .filter(|v| session_store::time(*v))
            .ok_or_else(invalid)?;
        let bytes = plugness_ir::canonical::to_vec(value).map_err(|_| invalid())?;
        if bytes.len() > 16 * 1024 * 1024 {
            return Err(invalid());
        }
        self.connection.execute("INSERT INTO result_cache(domain,key,blueprint_hash,data_version,plugness_version,result,created,expires) VALUES(?1,?2,?3,'',?4,?5,?6,?7) ON CONFLICT(domain,key) DO UPDATE SET blueprint_hash=excluded.blueprint_hash,result=excluded.result,created=excluded.created,expires=excluded.expires,hit_count=0",params![domain.as_str(),key,blueprint_hash,env!("CARGO_PKG_VERSION"),bytes,clock,expires])?;
        Ok(true)
    }
    pub fn result_purge(
        &mut self,
        domain: &DomainId,
        key: Option<&str>,
        blueprint_hash: Option<&str>,
    ) -> Result<u64, Error> {
        self.check_domain(domain)?;
        let key = key.map(|k| k.strip_prefix("sha256:").unwrap_or(k));
        Ok(self.connection.execute("DELETE FROM result_cache WHERE domain=?1 AND key NOT LIKE 'idem/%' AND (?2 IS NULL OR key=?2) AND (?3 IS NULL OR blueprint_hash=?3)",params![domain.as_str(),key,blueprint_hash])? as u64)
    }
}
