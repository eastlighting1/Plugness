//! M2 driver event pump. Every poll is bounded; loss, reinjection and submission
//! use the same Ledger and Delivery boundaries as direct core entry points.
use crate::{
    clock::Clock,
    ledger_transition::{Actor, Event, TransitionRequest},
    session_driver::{Driver, HostEvent},
    session_lifecycle::Running,
    sqlite_store::Store,
};
use std::time::{Duration, Instant};
#[derive(Debug)]
pub enum Error {
    Driver(&'static str),
    Ledger(crate::session_store::Error),
    Context(crate::session_lifecycle::Error),
    Deadline,
    Invalid,
}
pub struct Submission {
    pub output: serde_json::Value,
    pub summary: String,
}
pub enum Outcome {
    Submitted(Submission),
    Lost,
    Cancelled,
    BudgetExhausted,
}
pub struct Limits {
    pub poll: Duration,
    pub deadline: Duration,
    pub max_attempts: u64,
    pub retry_delay_ms: i64,
}
impl Running {
    /// P2 admission for a quiescent driver. Pausing does not interrupt an active
    /// turn; the caller invokes this only before its next host turn/start.
    /// The returned input has passed the Input Shield including operator steer.
    /// Host option changes still require the adapter's acknowledged P2 path.
    pub fn prepare_next_turn(
        &self,
        store: &mut Store,
        clock: &dyn Clock,
        input: &str,
        classifiers: &std::collections::BTreeMap<
            String,
            plugness_ir::input_shield::ClassifierResult,
        >,
        secrets: &[plugness_ir::trail_mask::Secret],
    ) -> Result<Option<plugness_ir::turn_shield::CheckedInput>, Error> {
        let now = clock.now_ms().map_err(Error::Driver)?;
        let pinned = crate::pinned_decision::Pinned::from_preflight(
            &self.prepared,
            crate::pinned_decision::Identity {
                session: self.session.parse().map_err(|_| Error::Invalid)?,
                domain: self.prepared.domain().clone(),
                role: if crate::multiagent::authority::delegated_tools(
                    store,
                    self.prepared.domain(),
                    self.prepared.task_id(),
                )
                .map_err(Error::Ledger)?
                .is_some()
                {
                    plugness_ir::tool_exposure::Role::Sub
                } else {
                    plugness_ir::tool_exposure::Role::Main
                },
                task: Some(self.prepared.task_id().into()),
            },
        )
        .map_err(|_| Error::Invalid)?;
        let view = pinned
            .read_turn_configuration()
            .map_err(|_| Error::Driver("live_read_failed"))?;
        if view.controls().stop {
            return Err(Error::Driver("stopped"));
        }
        let mut task = store
            .session_task(self.prepared.domain(), self.prepared.task_id())
            .map_err(Error::Ledger)?;
        if view.controls().pause {
            if task.state == "running" {
                store
                    .ledger_transition(
                        self.prepared.domain(),
                        &TransitionRequest {
                            task_id: self.prepared.task_id(),
                            clock: now,
                            actor: Actor::Core,
                            event: Event::Wait {
                                owner: self.owner.clone(),
                                reason: "paused".into(),
                                deadline: None,
                            },
                        },
                    )
                    .map_err(Error::Ledger)?;
            }
            return Ok(None);
        }
        if task.state == "waiting" && task.reason.as_deref() == Some("paused") {
            store
                .ledger_transition(
                    self.prepared.domain(),
                    &TransitionRequest {
                        task_id: self.prepared.task_id(),
                        clock: now,
                        actor: Actor::Core,
                        event: Event::Resume {
                            owner: self.owner.clone(),
                            event: "resume".into(),
                            budget_open: false,
                            stop_set: false,
                        },
                    },
                )
                .map_err(Error::Ledger)?;
            task = store
                .session_task(self.prepared.domain(), self.prepared.task_id())
                .map_err(Error::Ledger)?;
        }
        if task.state != "running" {
            return Ok(None);
        }
        if pinned
            .recorded_turn_count(store, now)
            .map_err(|_| Error::Driver("turn_count_failed"))?
            .started()
            >= view.configuration().max_turns()
        {
            return Ok(None);
        }
        let owner = crate::pinned_decision::BudgetGateOwner {
            attempt_id: &self.attempt,
            lease_owner: &self.owner,
            expected_epoch: task.epoch,
            clock: now,
        };
        if pinned.budget().is_some() {
            let gate = pinned
                .apply_budget_gate(store, &owner, secrets)
                .map_err(|_| Error::Driver("budget_gate_failed"))?;
            if gate.state() != crate::budget_gate_store::GateState::Running {
                return Ok(None);
            }
        }
        let (input, _) = pinned
            .check_turn_input(store, &owner, input, classifiers, secrets)
            .map_err(|_| Error::Driver("input_gate_failed"))?;
        if input.verdict() == plugness_ir::input_shield::Verdict::Block {
            Ok(None)
        } else {
            Ok(Some(input))
        }
    }
    /// A task is `waiting(approval)` while a person decides about one of its calls.
    fn follow_approval(
        &self,
        store: &mut Store,
        task: &crate::session_store::Task,
        now: i64,
    ) -> Result<(), Error> {
        let waits = task.state == "waiting" && task.reason.as_deref() == Some("approval");
        if !waits && task.state != "running" {
            return Ok(());
        }
        let (domain, id) = (self.prepared.domain(), self.prepared.task_id());
        let open = store
            .asks_person(domain, id, now)
            .map_err(|error| Error::Ledger(error.into()))?;
        let event = match (waits, open) {
            (false, true) => Event::Wait {
                owner: self.owner.clone(),
                reason: "approval".into(),
                deadline: None,
            },
            (true, false) => Event::Resume {
                owner: self.owner.clone(),
                event: "approval".into(),
                budget_open: false,
                stop_set: false,
            },
            _ => return Ok(()),
        };
        let request = TransitionRequest {
            task_id: id,
            clock: now,
            actor: Actor::Core,
            event,
        };
        match store.ledger_transition(domain, &request) {
            // The person answered in this very moment.
            Ok(_) | Err(crate::session_store::Error::Rejected("approval_missing")) => Ok(()),
            Err(error) => Err(Error::Ledger(error)),
        }
    }
    /// A write whose outcome is unknown: ask the service again now and then, and
    /// follow the answer of a person at once.
    fn settle_writes(
        &self,
        store: &mut Store,
        now: i64,
        settle: &mut Option<(Instant, Duration)>,
    ) -> Result<(), Error> {
        let (domain, task) = (self.prepared.domain(), self.prepared.task_id());
        let (next, step) = *settle.get_or_insert((
            Instant::now() + Duration::from_secs(5),
            Duration::from_secs(5),
        ));
        let answered = crate::connector_service::answered(store, domain, task)
            .map_err(Error::Driver)?
            .is_some();
        if answered || Instant::now() >= next {
            let step = (step * 2).min(Duration::from_secs(60));
            *settle = Some((Instant::now() + step, step));
            // What stays unknown stays in reconcile until its approval expires.
            let _ = crate::connector_service::recover(self.prepared.root(), store, domain, task, now);
        }
        crate::reconcile_sweep::sweep(store, domain, now).map_err(Error::Ledger)?;
        Ok(())
    }
    /// Returns the first submitted report. The caller must run Delivery before
    /// acceptance and may re-enter after a bounded Check repair transition.
    pub fn wait_submission(
        &self,
        store: &mut Store,
        driver: &mut dyn Driver,
        clock: &dyn Clock,
        limits: Limits,
    ) -> Result<Outcome, Error> {
        if limits.poll.is_zero()
            || limits.poll > Duration::from_secs(1)
            || limits.deadline.is_zero()
            || limits.deadline > Duration::from_secs(86400)
            || limits.max_attempts == 0
            || limits.retry_delay_ms < 0
        {
            return Err(Error::Invalid);
        }
        let started = Instant::now();
        let mut injection = 0u64;
        // A report that arrives while the task waits is delivered afterwards.
        let mut reported = None;
        let mut settle = None;
        let pinned = crate::pinned_decision::Pinned::from_preflight(
            &self.prepared,
            crate::pinned_decision::Identity {
                session: self.session.parse().map_err(|_| Error::Invalid)?,
                domain: self.prepared.domain().clone(),
                role: if crate::multiagent::authority::delegated_tools(
                    store,
                    self.prepared.domain(),
                    self.prepared.task_id(),
                )
                .map_err(Error::Ledger)?
                .is_some()
                {
                    plugness_ir::tool_exposure::Role::Sub
                } else {
                    plugness_ir::tool_exposure::Role::Main
                },
                task: Some(self.prepared.task_id().into()),
            },
        )
        .map_err(|_| Error::Invalid)?;
        loop {
            if self.network.as_ref().is_some_and(|proxy| !proxy.is_alive()) {
                driver.stop().map_err(|e| Error::Driver(e.reason))?;
                return Err(Error::Driver("egress_down"));
            }
            let now = clock.now_ms().map_err(Error::Driver)?;
            // P1 is observed on every bounded poll, including while the host is
            // idle. A published stop cannot wait for another tool callback.
            let view = pinned
                .read_turn_configuration()
                .map_err(|_| Error::Driver("live_read_failed"))?;
            if view.controls().stop {
                let task = store
                    .session_task(self.prepared.domain(), self.prepared.task_id())
                    .map_err(Error::Ledger)?;
                if matches!(task.state.as_str(), "running" | "waiting" | "claimed") {
                    store
                        .ledger_transition(
                            self.prepared.domain(),
                            &TransitionRequest {
                                task_id: self.prepared.task_id(),
                                clock: now,
                                actor: Actor::Core,
                                event: Event::Cancel {
                                    reason: "stopped".into(),
                                },
                            },
                        )
                        .map_err(Error::Ledger)?;
                }
            }
            let task = store
                .session_task(self.prepared.domain(), self.prepared.task_id())
                .map_err(Error::Ledger)?;
            if task.state == "cancelling" {
                driver.stop().map_err(|e| Error::Driver(e.reason))?;
                store
                    .ledger_transition(
                        self.prepared.domain(),
                        &TransitionRequest {
                            task_id: self.prepared.task_id(),
                            clock: now,
                            actor: Actor::Core,
                            event: Event::HostTerminated {
                                max_attempts: limits.max_attempts,
                                not_before: now,
                            },
                        },
                    )
                    .map_err(Error::Ledger)?;
                return Ok(Outcome::Cancelled);
            }
            if task.reason.as_deref()==Some("budget_exhausted") && matches!(task.state.as_str(),"waiting"|"failed") {
                driver.stop().map_err(|e|Error::Driver(e.reason))?;
                return Ok(Outcome::BudgetExhausted);
            }
            if task.state == "reconcile" {
                self.settle_writes(store, now, &mut settle)?;
            } else {
                settle = None;
            }
            if task.state == "failed" && task.reason.as_deref() == Some("unreconciled") {
                driver.stop().map_err(|e| Error::Driver(e.reason))?;
                return Err(Error::Driver("unreconciled"));
            }
            if !matches!(task.state.as_str(), "running" | "waiting" | "reconcile") {
                return Err(Error::Invalid);
            }
            if task.state == "running" {
                if let Some(submission) = reported.take() {
                    return Ok(Outcome::Submitted(submission));
                }
            }
            self.follow_approval(store, &task, now)?;
            if store
                .heartbeat_lease(
                    self.prepared.domain(),
                    self.prepared.task_id(),
                    &self.owner,
                    now,
                )
                .is_err()
            {
                driver.stop().map_err(|e| Error::Driver(e.reason))?;
                return Err(Error::Driver("lease_lost"));
            }
            let remaining = limits
                .deadline
                .checked_sub(started.elapsed())
                .filter(|d| !d.is_zero())
                .ok_or(Error::Deadline)?;
            let event = driver.next(limits.poll.min(remaining));
            match event {
                Ok(HostEvent::Idle) => (),
                Ok(HostEvent::Compacted) => {
                    injection = injection.checked_add(1).ok_or(Error::Invalid)?;
                    self.inject_current(store, driver, clock, &format!("reinject-{injection}"))
                        .map_err(Error::Context)?;
                }
                Ok(HostEvent::Submitted { output, summary }) => {
                    reported = Some(Submission { output, summary });
                }
                // The host lives, but its Agent repeats itself. The caller stops it.
                Err(error) if error.reason == "no_progress" => {
                    return Err(Error::Driver("no_progress"));
                }
                Ok(HostEvent::Exited) | Err(_) => {
                    // EOF alone does not prove descendants are gone. The adapter
                    // must confirm shutdown before the host-loss transition.
                    driver.stop().map_err(|e| Error::Driver(e.reason))?;
                    let now = clock.now_ms().map_err(Error::Driver)?;
                    let not_before = now
                        .checked_add(limits.retry_delay_ms)
                        .filter(|n| crate::session_store::time(*n))
                        .ok_or(Error::Invalid)?;
                    let waits = store
                        .session_task(self.prepared.domain(), self.prepared.task_id())
                        .map_err(Error::Ledger)?
                        .state
                        == "waiting";
                    store
                        .ledger_transition(
                            self.prepared.domain(),
                            &TransitionRequest {
                                task_id: self.prepared.task_id(),
                                clock: now,
                                actor: Actor::Core,
                                event: if waits {
                                    Event::WaitExpired { host_gone: true }
                                } else {
                                    Event::HostLost {
                                        confirmed_absent: true,
                                        max_attempts: limits.max_attempts,
                                        not_before,
                                    }
                                },
                            },
                        )
                        .map_err(Error::Ledger)?;
                    return Ok(Outcome::Lost);
                }
            }
        }
    }
}
