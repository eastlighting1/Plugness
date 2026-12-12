//! Routing/dispatch/cache operations against the same Domain ledger. The host
//! is handed an already claimed task; host admission remains the session runner.
use super::*;
pub struct Dispatch<'a> {
    pub owner: &'a str,
    pub lease_id: &'a str,
    pub clock: i64,
    pub operations: &'a Value,
    pub budget_open: bool,
}
#[derive(Debug)]
pub struct Amendment {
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
}
pub struct Coordinator {
    pub worker: String,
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
        super::hub::consume(store, domain, clock, 100)?;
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
        let queued: u64 = store.connection.query_row(
            "SELECT COUNT(*) FROM tasks WHERE domain=?1 AND state='queued'",
            [domain.as_str()],
            |r| r.get(0),
        )?;
        let target = scale_target(queued, k, max)?;
        let expired = store.sweep_leases(domain, clock, attempts, 5000)?;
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
                "SELECT task_id FROM tasks WHERE domain=?1 AND state='cancelling' ORDER BY task_id",
            )?;
            q.query_map([domain.as_str()], |r| r.get::<_, String>(0))?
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
            if !idle("running", *last, clock, timeout) && !expired.contains(task) {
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
            if !hosts.stop(task)? {
                outstanding.push(task.clone());
                continue;
            }
            let next = clock
                .checked_add(
                    retry_delay(
                        task,
                        (*count).max(1).try_into().unwrap_or(u32::MAX),
                        5000,
                        300000,
                        100,
                    )?
                    .try_into()
                    .map_err(|_| invalid())?,
                )
                .ok_or_else(invalid)?;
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
                Err(e) => return Err(e),
            }
        }
        let active:u64=store.connection.query_row("SELECT COUNT(*) FROM tasks WHERE domain=?1 AND state IN ('claimed','running','waiting','checking','reconcile','cancelling')",[domain.as_str()],|r|r.get(0))?;
        let mut started = Vec::new();
        let mut failed = Vec::new();
        for _ in active..target {
            let lease = uuid()?;
            let Some(task) = store.dispatch_next(
                domain,
                &Dispatch {
                    owner: &self.worker,
                    lease_id: &lease,
                    clock,
                    operations,
                    budget_open,
                },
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
        let task=uuid()?;
        tx.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,?2,?3,'queued',?4,?4,'plugness')",params![domain.as_str(),task,blueprint,clock])?;
        tx.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,?2,1,?3,?4,?5)",params![domain.as_str(),task,request.to_string(),string(&request,"text")?,clock])?;
        audit(&tx,domain,clock,"delegation",Some(&task),0,json!({"step":"route","basis":"review_decision","approval_id":id,"blueprint":blueprint}))?;
        tx.commit()?;Ok(json!({"task_id":task,"state":"queued","blueprint":blueprint}))
    }).map_err(|_|Error::Rejected("not_authorized"))?
    }
    pub fn dispatch_next(
        &mut self,
        domain: &DomainId,
        r: &Dispatch<'_>,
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
        let policies = dispatch["policies"].as_array().ok_or_else(invalid)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let occupied:u64=tx.query_row("SELECT COUNT(*) FROM tasks WHERE domain=?1 AND state IN ('claimed','running','waiting','checking','reconcile','cancelling')",[domain.as_str()],|r|r.get(0))?;
        if !r.budget_open || occupied >= limit {
            return Ok(None);
        }
        let candidates = {
            let mut q=tx.prepare("SELECT task_id,blueprint FROM tasks WHERE domain=?1 AND state='queued' AND not_before<=?2 AND (reason IS NULL OR reason!='dependency') ORDER BY created,task_id")?;
            q.query_map(params![domain.as_str(), r.clock], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?
        };
        for (task, bp) in candidates {
            let count:u64=tx.query_row("SELECT COUNT(*) FROM tasks WHERE domain=?1 AND blueprint=?2 AND state='queued' AND not_before<=?3",params![domain.as_str(),bp,r.clock],|r|r.get(0))?;
            let policy = policies
                .iter()
                .find(|p| p["blueprint"] == bp && p["min_queue"].as_u64().unwrap_or(1) <= count);
            let Some(policy) = policy else { continue };
            let id = string(policy, "id")?;
            tx.execute("UPDATE tasks SET state='claimed',reason=NULL,lease_owner=?3,lease_expires=?4,attempt_count=attempt_count+1,updated=?5 WHERE domain=?1 AND task_id=?2 AND state='queued'",params![domain.as_str(),task,r.owner,expires,r.clock])?;
            tx.execute("INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires,policy_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![domain.as_str(),r.lease_id,task,r.owner,r.clock,lease,expires,id])?;
            session_store::advance_main_epoch_in(&tx, domain, &task, r.clock)?;
            audit(
                &tx,
                domain,
                r.clock,
                "state_transition",
                Some(&task),
                0,
                json!({"from":"queued","to":"claimed","policy_id":id,"lease_owner":r.owner,"lease_expires":expires}),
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
                    routes["intent"]["classify"]["choices"]
                        .as_array()
                        .is_some_and(|c| c.iter().any(|c| c == bp.as_str()))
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
