//! What happens to a session between host turns: pausing, an exhausted budget
//! and the time in which the delegating Agent decides about a delivery.
use crate::{
    clock::Clock,
    ledger_transition::{Actor, Event, TransitionRequest},
    session_driver::{Driver, HostEvent},
    session_lifecycle::Running,
    session_loop::Error,
    sqlite_store::Store,
};
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Eq)]
pub enum Ready {
    /// The next turn may start.
    Turn,
    /// Stop, cancellation or loss: the event pump performs the transition.
    Ended,
    BudgetExhausted,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Accepted,
    ChangesRequested,
    Ended,
}
impl Running {
    /// The session role follows from the stored parent, never from the host.
    pub(crate) fn pinned(
        &self,
        store: &mut Store,
    ) -> Result<crate::pinned_decision::Pinned, Error> {
        crate::pinned_decision::Pinned::from_preflight(
            &self.prepared,
            crate::pinned_decision::Identity {
                session: self.session.parse().map_err(|_| Error::Invalid)?,
                domain: self.prepared.domain().clone(),
                role: role(store, &self.prepared)?,
                task: Some(self.prepared.task_id().into()),
            },
        )
        .map_err(|_| Error::Invalid)
    }
    fn transition(&self, store: &mut Store, clock: i64, event: Event) -> Result<(), Error> {
        store
            .ledger_transition(
                self.prepared.domain(),
                &TransitionRequest {
                    task_id: self.prepared.task_id(),
                    clock,
                    actor: Actor::Core,
                    event,
                },
            )
            .map(|_| ())
            .map_err(Error::Ledger)
    }
    fn beat(&self, store: &mut Store, now: i64) -> Result<(), Error> {
        store
            .heartbeat_lease(
                self.prepared.domain(),
                self.prepared.task_id(),
                &self.owner,
                now,
            )
            .map(|_| ())
            .map_err(|_| Error::Driver("lease_lost"))
    }
    /// Holds the next turn while the session is paused or its budget is used
    /// up, and keeps the lease alive meanwhile.
    pub fn wait_turn(
        &self,
        store: &mut Store,
        driver: &mut dyn Driver,
        clock: &dyn Clock,
        deadline: Duration,
    ) -> Result<Ready, Error> {
        let started = Instant::now();
        let pinned = self.pinned(store)?;
        loop {
            if started.elapsed() >= deadline {
                return Err(Error::Deadline);
            }
            let now = clock.now_ms().map_err(Error::Driver)?;
            let view = pinned
                .read_turn_configuration()
                .map_err(|_| Error::Driver("live_read_failed"))?;
            let task = store
                .session_task(self.prepared.domain(), self.prepared.task_id())
                .map_err(Error::Ledger)?;
            if view.controls().stop {
                return Ok(Ready::Ended);
            }
            let paused = view.controls().pause;
            let resumed = |event: &str, open: bool| Event::Resume {
                owner: self.owner.clone(),
                event: event.into(),
                budget_open: open,
                stop_set: false,
            };
            match (task.state.as_str(), task.reason.as_deref()) {
                ("running", _) if !paused => return Ok(Ready::Turn),
                ("running", _) => self.transition(
                    store,
                    now,
                    Event::Wait {
                        owner: self.owner.clone(),
                        reason: "paused".into(),
                        deadline: None,
                    },
                )?,
                ("waiting", Some("paused")) if !paused => {
                    self.transition(store, now, resumed("resume", false))?;
                }
                ("waiting", Some("budget_exhausted")) => {
                    let open = !paused
                        && pinned
                            .observe_budget(store, now)
                            .is_ok_and(|seen| seen.check().proceed);
                    if open {
                        self.transition(store, now, resumed("budget_raise", true))?;
                    } else if store
                        .expire_budget_wait(
                            self.prepared.domain(),
                            &crate::budget_wait_store::ExpireBudgetWait {
                                task_id: self.prepared.task_id(),
                                expected_epoch: task.epoch,
                                clock: now,
                                applied_rev: view.revision(),
                            },
                            &[],
                        )
                        .is_ok_and(|result| result.changed())
                    {
                        driver.stop().map_err(|e| Error::Driver(e.reason))?;
                        return Ok(Ready::BudgetExhausted);
                    }
                }
                ("waiting", _) => (),
                ("failed", Some("budget_exhausted")) => return Ok(Ready::BudgetExhausted),
                _ => return Ok(Ready::Ended),
            }
            self.beat(store, now)?;
            self.quiet(driver)?;
        }
    }
    /// Between turns a host has nothing to report. Its end still counts.
    fn quiet(&self, driver: &mut dyn Driver) -> Result<(), Error> {
        match driver.next(Duration::from_millis(200)) {
            Ok(HostEvent::Idle | HostEvent::Compacted) => Ok(()),
            Ok(HostEvent::Submitted { .. }) => Err(Error::Driver("turn_outside_boundary")),
            Ok(HostEvent::Exited) => Err(Error::Driver("host_exited_between_turns")),
            Err(error) => Err(Error::Driver(error.reason)),
        }
    }
    /// A delegated task stays with its host until the delegating Agent has
    /// decided, so that requested changes continue the same conversation.
    pub fn wait_decision(
        &self,
        store: &mut Store,
        driver: &mut dyn Driver,
        clock: &dyn Clock,
        deadline: Duration,
    ) -> Result<Decision, Error> {
        let started = Instant::now();
        let pinned = self.pinned(store)?;
        loop {
            if started.elapsed() >= deadline {
                return Err(Error::Deadline);
            }
            let now = clock.now_ms().map_err(Error::Driver)?;
            let stop = pinned
                .read_turn_configuration()
                .map_err(|_| Error::Driver("live_read_failed"))?
                .controls()
                .stop;
            let task = store
                .session_task(self.prepared.domain(), self.prepared.task_id())
                .map_err(Error::Ledger)?;
            match task.state.as_str() {
                "done" => return Ok(Decision::Accepted),
                "running" | "waiting" => return Ok(Decision::ChangesRequested),
                "checking" if stop => return Ok(Decision::Ended),
                "checking" => (),
                _ => return Ok(Decision::Ended),
            }
            self.beat(store, now)?;
            self.quiet(driver)?;
        }
    }
}
/// One delegated task as its delegating Agent sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delegated {
    pub task: String,
    pub blueprint: String,
    pub state: String,
    pub reason: Option<String>,
    pub version: u64,
    /// The delegating Agent ended this task itself.
    pub acted: bool,
    /// `checking` with a finished check: the delegating Agent has to decide.
    pub decision_due: bool,
}
impl Delegated {
    fn open(&self) -> bool {
        !self.decision_due && !matches!(self.state.as_str(), "done" | "failed" | "cancelled")
    }
    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({"task_id":self.task,"blueprint":self.blueprint,
            "state":if self.decision_due{"awaiting_acceptance"}else{&self.state},"reason":self.reason})
    }
}
pub fn delegated(
    store: &Store,
    domain: &plugness_types::DomainId,
    task: &str,
) -> Result<Vec<Delegated>, crate::session_store::Error> {
    let mut query = store.connection.prepare(
        "SELECT task_id,blueprint,state,reason,contract_version,COALESCE((SELECT MAX(seq) FROM trail c WHERE c.domain=t.domain AND c.task=t.task_id AND c.type='check_result'),0)>COALESCE((SELECT MAX(seq) FROM trail s WHERE s.domain=t.domain AND s.task=t.task_id AND s.type='state_transition' AND json_extract(s.payload,'$.to')='checking'),0),COALESCE((SELECT json_extract(payload,'$.actor')='agent' FROM trail s WHERE s.domain=t.domain AND s.task=t.task_id AND s.type='state_transition' AND json_extract(s.payload,'$.to') IS NOT NULL ORDER BY seq DESC LIMIT 1),0) FROM tasks t WHERE domain=?1 AND parent_task_id=?2 ORDER BY state IN ('done','failed','cancelled'),updated DESC,task_id LIMIT 60",
    )?;
    Ok(query
        .query_map(rusqlite::params![domain.as_str(), task], |r| {
            let state: String = r.get(2)?;
            Ok(Delegated {
                task: r.get(0)?,
                blueprint: r.get(1)?,
                decision_due: state == "checking" && r.get::<_, bool>(5)?,
                state,
                reason: r.get(3)?,
                version: r.get(4)?,
                acted: r.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?)
}
pub fn decision_due(
    store: &Store,
    domain: &plugness_types::DomainId,
    task: &str,
) -> Result<bool, crate::session_store::Error> {
    Ok(store.connection.query_row(
        "SELECT COALESCE((SELECT MAX(seq) FROM trail WHERE domain=?1 AND task=?2 AND type='check_result'),0)>COALESCE((SELECT MAX(seq) FROM trail WHERE domain=?1 AND task=?2 AND type='state_transition' AND json_extract(payload,'$.to')='checking'),0)",
        rusqlite::params![domain.as_str(), task],
        |r| r.get(0),
    )?)
}
/// What a delegating Agent knew when its last turn started.
#[derive(Default)]
pub struct Known(Vec<Delegated>);
impl Running {
    /// Injection names are unique within a session, also after it continued.
    pub(crate) fn next_injection(&self, store: &Store, kind: &str) -> Result<String, Error> {
        let count: u64 = store
            .connection
            .query_row(
                "SELECT COUNT(*) FROM trail WHERE domain=?1 AND session=?2 AND type='host_event' AND json_extract(payload,'$.event')='reinject'",
                rusqlite::params![self.prepared.domain().as_str(), self.session],
                |r| r.get(0),
            )
            .map_err(|_| Error::Invalid)?;
        Ok(format!("{kind}-{}", count + 1))
    }
    pub fn known(&self, store: &Store) -> Result<Known, Error> {
        Ok(Known(
            delegated(store, self.prepared.domain(), self.prepared.task_id())
                .map_err(Error::Ledger)?,
        ))
    }
    /// An instruction that came during the turn in which the Agent finished. The
    /// Agent reads it before its result counts, as long as it has a turn left.
    pub fn unread_steer(&self, store: &mut Store) -> Result<bool, Error> {
        let view = self
            .pinned(store)?
            .read_turn_configuration()
            .map_err(|_| Error::Driver("live_read_failed"))?;
        let steered = self.steered.lock().map_err(|_| Error::Invalid)?;
        if view.controls().stop || view.controls().steer.iter().all(|d| steered.contains(&d.id)) {
            return Ok(false);
        }
        let turns: u64 = store
            .connection
            .query_row(
                "SELECT COUNT(*) FROM runtime_turns WHERE domain=?1 AND task_id=?2",
                rusqlite::params![self.prepared.domain().as_str(), self.prepared.task_id()],
                |r| r.get(0),
            )
            .map_err(|_| Error::Invalid)?;
        Ok(turns < view.configuration().max_turns())
    }
    /// An Agent that ends its turn after a Hub question waits for the answer and
    /// then continues. Messages that came during the turn continue it as well.
    /// Returns false when nothing is left to read or to wait for.
    pub fn wait_answers(
        &self,
        store: &mut Store,
        driver: &mut dyn Driver,
        clock: &dyn Clock,
        deadline: Duration,
    ) -> Result<bool, Error> {
        let started = Instant::now();
        let pinned = self.pinned(store)?;
        let (domain, id) = (self.prepared.domain(), self.prepared.task_id());
        loop {
            let now = clock.now_ms().map_err(Error::Driver)?;
            let view = pinned
                .read_turn_configuration()
                .map_err(|_| Error::Driver("live_read_failed"))?;
            let task = store.session_task(domain, id).map_err(Error::Ledger)?;
            let waits = task.state == "waiting" && task.reason.as_deref() == Some("input");
            if view.controls().stop || !matches!(task.state.as_str(), "running" | "waiting") {
                // The event pump performs the stop.
                return Ok(true);
            }
            let open = crate::multiagent::hub::open_questions(store, domain, id)
                .map_err(Error::Ledger)?;
            let arrived = !store
                .pending_hub_inputs(domain, id, &self.attempt)
                .map_err(Error::Ledger)?
                .is_empty();
            if arrived || open == 0 {
                if waits {
                    self.transition(
                        store,
                        now,
                        Event::Resume {
                            owner: self.owner.clone(),
                            event: "input".into(),
                            budget_open: false,
                            stop_set: false,
                        },
                    )?;
                }
                return Ok(arrived);
            }
            if started.elapsed() >= deadline {
                return Err(Error::Deadline);
            }
            if task.state == "running" {
                let until =
                    crate::multiagent::hub::question_deadline(&store.connection, domain, id, now)
                        .map_err(Error::Ledger)?;
                self.transition(
                    store,
                    now,
                    Event::Wait {
                        owner: self.owner.clone(),
                        reason: "input".into(),
                        deadline: Some(until),
                    },
                )?;
            } else if waits
                && store
                    .expire_input_wait(
                        domain,
                        &crate::input_wait_store::InputWaitExpiry {
                            task_id: id,
                            expected_epoch: task.epoch,
                            clock: now,
                            applied_rev: view.revision(),
                        },
                        &[],
                    )
                    .is_ok_and(|result| result.changed())
            {
                driver.stop().map_err(|e| Error::Driver(e.reason))?;
                return Err(Error::Driver("input_timeout"));
            }
            self.beat(store, now)?;
            self.quiet(driver)?;
        }
    }
    /// An Agent that ends its turn while delegated tasks are open has not
    /// finished. It continues when one of them needs a decision or has ended.
    /// Returns false when nothing is left that the Agent has not seen.
    pub fn wait_delegated(
        &self,
        store: &mut Store,
        driver: &mut dyn Driver,
        clock: &dyn Clock,
        deadline: Duration,
        known: &Known,
    ) -> Result<bool, Error> {
        let started = Instant::now();
        let pinned = self.pinned(store)?;
        loop {
            let tasks = self.known(store)?.0;
            if tasks.iter().any(|t| !t.open() && !t.acted && !known.0.contains(t)) {
                return Ok(true);
            }
            if tasks.iter().all(|t| !t.open()) {
                return Ok(false);
            }
            if started.elapsed() >= deadline {
                return Err(Error::Deadline);
            }
            let now = clock.now_ms().map_err(Error::Driver)?;
            let stop = pinned
                .read_turn_configuration()
                .map_err(|_| Error::Driver("live_read_failed"))?
                .controls()
                .stop;
            let state = store
                .session_task(self.prepared.domain(), self.prepared.task_id())
                .map_err(Error::Ledger)?
                .state;
            if stop || !matches!(state.as_str(), "running" | "waiting") {
                // The event pump performs the stop.
                return Ok(true);
            }
            self.beat(store, now)?;
            self.quiet(driver)?;
        }
    }
}
pub(crate) fn role(
    store: &Store,
    prepared: &crate::session_preflight::Prepared,
) -> Result<plugness_ir::tool_exposure::Role, Error> {
    Ok(
        if crate::multiagent::authority::delegated_tools(
            store,
            prepared.domain(),
            prepared.task_id(),
        )
        .map_err(Error::Ledger)?
        .is_some()
        {
            plugness_ir::tool_exposure::Role::Sub
        } else {
            plugness_ir::tool_exposure::Role::Main
        },
    )
}
