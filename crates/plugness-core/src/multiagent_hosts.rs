//! Production daemon factory over admitted session preflight and real drivers.
//! Admission is registered by the trusted launcher; queue payloads never supply
//! capability evidence, executable paths, host options or output-check engines.
use super::*;
use crate::{
    clock::Clock,
    session_driver::Driver,
    session_lifecycle::{Options, Running},
    session_preflight::Prepared,
};
use std::{collections::BTreeMap, time::Duration};

pub struct Plan<'a> {
    pub prepared: Prepared,
    pub fingerprint: plugness_ir::fingerprint::Input<'a>,
    pub options: Options<'a>,
    pub execution: crate::config_run::Execution<'a>,
    pub driver: Box<dyn Driver + 'a>,
    pub cache: Option<&'a cache::Context<'a>>,
}
struct Active<'a> {
    run: Running,
    driver: Box<dyn Driver + 'a>,
    execution: crate::config_run::Execution<'a>,
    complete: bool,
    cache: Option<&'a cache::Context<'a>>,
}
pub struct ManagedHosts<
    'a,
    E: crate::output_check::Executor,
    S: crate::session_delivery::OutputShield,
> {
    pending: BTreeMap<String, Plan<'a>>,
    active: BTreeMap<String, Active<'a>>,
    failed: BTreeMap<String, Box<dyn Driver + 'a>>,
    absent: std::collections::BTreeSet<String>,
    clock: &'a dyn Clock,
    executor: E,
    shield: S,
}
impl<'a, E: crate::output_check::Executor, S: crate::session_delivery::OutputShield>
    ManagedHosts<'a, E, S>
{
    pub fn new(clock: &'a dyn Clock, executor: E, shield: S) -> Self {
        Self {
            pending: BTreeMap::new(),
            active: BTreeMap::new(),
            failed: BTreeMap::new(),
            absent: Default::default(),
            clock,
            executor,
            shield,
        }
    }
    pub fn register(&mut self, plan: Plan<'a>) -> Result<(), Error> {
        let id = plan.prepared.task_id().to_owned();
        if self.pending.contains_key(&id) || self.active.contains_key(&id) {
            return Err(Error::Rejected("task_already_registered"));
        }
        plan.prepared
            .recheck()
            .map_err(|_| Error::Rejected("preflight_invalid"))?;
        self.pending.insert(id, plan);
        Ok(())
    }
    pub fn running(&self, task: &str) -> Option<&Running> {
        self.active.get(task).map(|v| &v.run)
    }
}
impl<E: crate::output_check::Executor, S: crate::session_delivery::OutputShield> runtime::Hosts
    for ManagedHosts<'_, E, S>
{
    fn recover_pending(
        &mut self,
        root: &std::path::Path,
        store: &mut Store,
        domain: &DomainId,
        task: &str,
        clock: i64,
        step: &str,
        max_attempts:u64,
    ) -> Result<(), Error> {
        match step {
            "lost_host" => crate::startup_host_recovery::recover_task(root,store,domain,task,clock,max_attempts),
            "check" => crate::session_delivery::recover(
                root,
                store,
                domain,
                task,
                &mut self.executor,
                &mut self.shield,
                self.clock,
            )
            .map_err(|_| Error::Rejected("delivery_recovery_failed")),
            "reconcile" => crate::connector_service::recover(root, store, domain, task, clock)
                .map_err(Error::Rejected),
            _ => Err(Error::Rejected("trusted_recovery_owner_required")),
        }
    }
    fn start_claimed(
        &mut self,
        store: &mut Store,
        domain: &DomainId,
        task: &session_store::Task,
    ) -> Result<(), Error> {
        let Some(mut plan) = self.pending.remove(&task.id) else {
            self.absent.insert(task.id.clone());
            return Err(Error::Rejected("trusted_host_measurement_required"));
        };
        if plan.prepared.domain() != domain
            || plan.prepared.blueprint().as_str() != task.blueprint
            || task.lease_owner.as_deref() != Some(plan.options.owner)
        {
            self.absent.insert(task.id.clone());
            return Err(Error::Rejected("claimed_plan_mismatch"));
        }
        let contract: Option<String> = store
            .connection
            .query_row(
                "SELECT body FROM task_contracts WHERE domain=?1 AND task_id=?2 AND version=?3",
                params![domain.as_str(), task.id, task.contract_version],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(raw) = contract {
            let body: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
            if ["goal", "done_criteria"]
                .iter()
                .any(|key| body[*key] != plan.prepared.brief().values[*key])
            {
                self.absent.insert(task.id.clone());
                return Err(Error::Rejected("prepared_contract_stale"));
            }
        }
        let run = match crate::session_lifecycle::start(
            plan.prepared,
            plan.fingerprint,
            plan.options,
            store,
            plan.driver.as_mut(),
            self.clock,
        ) {
            Ok(run) => run,
            Err(_) => {
                self.failed.insert(task.id.clone(), plan.driver);
                return Err(Error::Rejected("host_start_failed"));
            }
        };
        let injected = run.inject_current(store, plan.driver.as_mut(), self.clock, "brief");
        self.active.insert(
            task.id.clone(),
            Active {
                run,
                driver: plan.driver,
                execution: plan.execution,
                complete: false,
                cache: plan.cache,
            },
        );
        injected.map_err(|_| Error::Rejected("brief_injection_failed"))?;
        Ok(())
    }
    fn stop(&mut self, task: &str) -> Result<bool, Error> {
        if let Some(active) = self.active.get_mut(task) {
            active
                .driver
                .stop()
                .map_err(|_| Error::Rejected("host_shutdown_unconfirmed"))?;
            active.complete = true;
            return Ok(true);
        }
        if let Some(driver) = self.failed.get_mut(task) {
            driver
                .stop()
                .map_err(|_| Error::Rejected("host_shutdown_unconfirmed"))?;
            return Ok(true);
        }
        Ok(self.absent.contains(task))
    }
    fn poll(&mut self, store: &mut Store, domain: &DomainId) -> Result<(), Error> {
        for active in self
            .active
            .values_mut()
            .filter(|v| !v.complete && v.run.prepared.domain() == domain)
        {
            let state = store
                .session_task(domain, active.run.prepared.task_id())?
                .state;
            if matches!(state.as_str(), "done" | "failed" | "cancelled") {
                active
                    .driver
                    .stop()
                    .map_err(|_| Error::Rejected("host_shutdown_unconfirmed"))?;
                active.complete = true;
                continue;
            }
            if !matches!(state.as_str(), "running" | "cancelling") {
                continue;
            }
            let outcome = active.run.wait_submission(
                store,
                active.driver.as_mut(),
                self.clock,
                crate::session_loop::Limits {
                    poll: Duration::from_millis(1),
                    deadline: Duration::from_millis(10),
                    max_attempts: active.execution.poll.max_attempts,
                    retry_delay_ms: active.execution.poll.retry_delay_ms,
                },
            );
            match outcome {
                Err(crate::session_loop::Error::Deadline) => (),
                Ok(
                    crate::session_loop::Outcome::Cancelled | crate::session_loop::Outcome::Lost | crate::session_loop::Outcome::BudgetExhausted,
                ) => active.complete = true,
                Err(_) => return Err(Error::Rejected("host_poll_failed")),
                Ok(crate::session_loop::Outcome::Submitted(submission)) => {
                    let mode = match &active.execution.finish {
                        crate::session_finish::Mode::Copy => crate::session_finish::Mode::Copy,
                        crate::session_finish::Mode::CopyGit { git, hooks } => {
                            crate::session_finish::Mode::CopyGit { git, hooks }
                        }
                        crate::session_finish::Mode::Git {
                            base,
                            head,
                            git,
                            hooks,
                        } => crate::session_finish::Mode::Git {
                            base,
                            head,
                            git,
                            hooks,
                        },
                    };
                    let result = crate::session_finish::finish(
                        &active.run,
                        store,
                        active.driver.as_mut(),
                        crate::session_finish::Submitted {
                            output: &submission.output,
                            summary: &submission.summary,
                            artifacts: active.execution.artifacts,
                            handoff: active.execution.handoff,
                        },
                        mode,
                        active.execution.workcell_root,
                        &mut self.executor,
                        &mut self.shield,
                        self.clock,
                    )
                    .map_err(|_| Error::Rejected("delivery_failed"))?;
                    match result {
                        crate::session_delivery::Outcome::Repair => active
                            .run
                            .inject_current(
                                store,
                                active.driver.as_mut(),
                                self.clock,
                                "check-repair",
                            )
                            .map_err(|_| Error::Rejected("repair_injection_failed"))?,
                        crate::session_delivery::Outcome::Done { .. } => {
                            if let Some(cache) = active.cache {
                                let name = active.run.prepared.blueprint().as_str();
                                if let Some(bp) = active.run.prepared.ir()["resources"]
                                    .as_array()
                                    .and_then(|r| {
                                        r.iter()
                                            .find(|r| r["kind"] == "Blueprint" && r["name"] == name)
                                    })
                                {
                                    let _ = cache.accepted(
                                        store,
                                        domain,
                                        name,
                                        &bp["spec"],
                                        active.run.prepared.task_id(),
                                        self.clock.now_ms().map_err(|_| invalid())?,
                                    );
                                }
                            }
                            active.complete = true;
                        }
                        crate::session_delivery::Outcome::Failed => active.complete = true,
                        _ => (),
                    }
                }
            }
        }
        Ok(())
    }
}
