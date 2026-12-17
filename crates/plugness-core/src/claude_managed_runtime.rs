//! Claude's admitted turn boundary. A plan is committed only after the adapter
//! has obtained the matching host setter acknowledgement.
use super::{Error, fail};
use crate::{
    pinned_decision::{
        Admitted, BudgetGateOwner, BudgetTurn, CommittedInput, Identity, Pinned, Workspace,
    },
    sqlite_store::Store,
};
use plugness_ir::runtime_p2::{Method, ObservedP2, Strategy, Target};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Instant,
};

pub(super) struct Pending {
    pub model: String,
    /// The Class effort to apply, only when it differs from the current one.
    pub effort: Option<Option<String>>,
    checked: CommittedInput,
    observed: ObservedP2,
    items: Vec<Value>,
    delivered: crate::turn_messages::Delivered,
}
pub(super) struct Runtime {
    steer_no: u64,
    /// This host process has not yet received the inputs of its task.
    first: bool,
    admitted: Admitted,
    store: Store,
    domain: plugness_types::DomainId,
    session: String,
    task: String,
    attempt: String,
    owner: String,
    epoch: u64,
    applied: ObservedP2,
    effort: Option<String>,
    workcell: PathBuf,
    progress: plugness_ir::no_progress::Tracker,
    clock: i64,
    started: Instant,
    turns: u64,
    usage: Option<Box<crate::usage_store::PendingUsage>>,
    payload_mode: plugness_ir::retention_policy::PayloadMode,
}
fn diff_hash(path: &Path) -> Result<plugness_types::Sha256, Error> {
    let bytes = crate::workcell_diff::capture(path, crate::workcell_diff::SNAPSHOT_MAX_BYTES)
        .and_then(|b| b.encode())
        .map_err(|_| fail("claude_progress_observation_failed"))?;
    plugness_ir::canonical::sha256_hex(&bytes)
        .parse()
        .map_err(|_| fail("claude_progress_digest_failed"))
}
impl Runtime {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bind(
        prepared: &crate::session_preflight::Prepared,
        session: &str,
        attempt: &str,
        owner: &str,
        store: &mut Store,
        clock: i64,
        manifest: crate::manifest_document::Manifest,
        loaded: &[String],
        workcell: &Path,
        model: &str,
        effort: Option<&str>,
        effort_unsupported: bool,
        resumed: bool,
    ) -> Result<Self, Error> {
        // Pair the elapsed-time origin with the supplied clock before any work. A
        // lagging session clock would date repair input before its failed check.
        let started = Instant::now();
        let role = if crate::multiagent::authority::delegated_tools(
            store,
            prepared.domain(),
            prepared.task_id(),
        )
        .map_err(|_| fail("delegation_authority_failed"))?
        .is_some()
        {
            plugness_ir::tool_exposure::Role::Sub
        } else {
            plugness_ir::tool_exposure::Role::Main
        };
        let pinned = Pinned::from_preflight(
            prepared,
            Identity {
                session: session
                    .parse()
                    .map_err(|_| fail("claude_session_invalid"))?,
                domain: prepared.domain().clone(),
                role,
                task: Some(prepared.task_id().into()),
            },
        )
        .map_err(|_| fail("claude_pinned_configuration_failed"))?;
        // An omitted class effort leaves the choice to the host default.
        if let Some(required) = pinned.turn_configuration().effort() {
            match effort {
                // The qualified binary reported that the model takes none.
                None if effort_unsupported => {}
                None => return Err(fail("claude_initial_effort_unobserved")),
                Some(observed) if observed != required => {
                    return Err(fail("claude_initial_effort_mismatch"));
                }
                Some(_) => {}
            }
        }
        let shared = prepared.ir()["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["kind"] == "Blueprint" && r["name"] == prepared.blueprint().as_str())
            .and_then(|r| r["spec"]["shared"]["path"].as_str())
            .map(|p| {
                p.parse::<plugness_types::ProjectPath>()
                    .map(|p| prepared.root().join(p.as_str()))
                    .map_err(|_| fail("claude_shared_path_invalid"))
            })
            .transpose()?;
        let project = prepared.ir()["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["kind"] == "Project")
            .ok_or(fail("claude_project_missing"))?;
        let payload_mode = plugness_ir::retention_policy::Policy::from_spec(&project["spec"])
            .map_err(fail)?
            .payload;
        let admitted = pinned
            .admit(
                store,
                manifest,
                loaded,
                clock,
                0,
                Workspace {
                    workcell,
                    shared: shared.as_deref(),
                },
            )
            .map_err(|_| fail("claude_host_admission_failed"))?;
        let class_effort = admitted
            .pinned()
            .turn_configuration()
            .effort()
            .map(str::to_owned);
        let applied = admitted
            .initial_thread_baseline(
                workcell.to_str().ok_or(fail("claude_workcell_encoding"))?,
                model,
            )
            .map_err(fail)?;
        let epoch = store
            .session_task(prepared.domain(), prepared.task_id())
            .map_err(|_| fail("claude_session_task_failed"))?
            .epoch;
        admitted
            .record_thread_baseline(
                store,
                &BudgetGateOwner {
                    attempt_id: attempt,
                    lease_owner: owner,
                    expected_epoch: epoch,
                    clock,
                },
                &applied,
                if resumed {
                    Method::Resume
                } else {
                    Method::NewThread
                },
                &[],
            )
            .map_err(fail)?;
        let own_store = Store::open(prepared.root(), prepared.domain(), Default::default())
            .map_err(|_| fail("claude_runtime_store_failed"))?;
        let turns = own_store
            .connection
            .query_row(
                "SELECT count(*) FROM runtime_turns WHERE domain=?1 AND task_id=?2",
                rusqlite::params![prepared.domain().as_str(), prepared.task_id()],
                |r| r.get(0),
            )
            .map_err(|_| fail("claude_turn_count_failed"))?;
        Ok(Self {
            steer_no: 0,
            first: !resumed,
            admitted,
            store: own_store,
            domain: prepared.domain().clone(),
            session: session.into(),
            task: prepared.task_id().into(),
            attempt: attempt.into(),
            owner: owner.into(),
            epoch,
            applied,
            effort: class_effort,
            workcell: workcell.into(),
            progress: plugness_ir::no_progress::Tracker::new(diff_hash(workcell)?),
            clock,
            started,
            turns,
            usage: None,
            payload_mode,
        })
    }
    fn now(&self) -> i64 {
        self.clock
            .saturating_add(self.started.elapsed().as_millis().min(i64::MAX as u128) as i64)
    }
    /// The live revision, and the number of turns that were reserved.
    pub(super) fn position(&self) -> Option<(u64, u64, bool)> {
        let live = self.admitted.pinned().observe_runtime_p2().ok()?;
        Some((live.revision(), self.turns, self.usage.is_some()))
    }
    pub(super) fn prepare(&mut self, input: &str) -> Result<Pending, Error> {
        let clock = self.now();
        let current = self
            .admitted
            .pinned()
            .observe_runtime_p2()
            .map_err(|_| fail("claude_live_read_failed"))?;
        let (input, delivered) = crate::turn_messages::compose(
            &mut self.store,
            self.admitted.pinned(),
            &crate::turn_messages::Recipient {
                domain: &self.domain,
                task: &self.task,
                attempt: &self.attempt,
            },
            input.to_owned(),
            current.revision(),
            &mut self.steer_no,
            clock,
            self.first,
        )
        .map_err(fail)?;
        let input = input.as_str();
        let strategies = current
            .values()
            .keys()
            .map(|key| {
                (
                    key.clone(),
                    Strategy {
                        target: if key.ends_with(".model")
                            || key.ends_with(".effort")
                            || key.ends_with(":spec.class")
                        {
                            Target::Host
                        } else {
                            Target::Core
                        },
                        method: Method::RuntimeChange,
                    },
                )
            })
            .collect();
        let (plan, current) = self
            .admitted
            .pinned()
            .plan_turn(
                &mut self.store,
                &crate::pinned_decision::TurnPlanning {
                    last_applied: &self.applied,
                    strategies: &strategies,
                    user_input: input,
                    clock,
                    no_progress: Some(&self.progress),
                },
            )
            .map_err(|_| fail("claude_turn_plan_failed"))?;
        let effective = self
            .admitted
            .pinned()
            .turn_configuration()
            .effective_authorized(current.outcomes(), current.approved_keys())
            .map_err(fail)?;
        // Usage-backed counts are absent when no Budget is configured. The
        // adapter's persisted task-wide turn reservations still impose the cap.
        // Preserve the specified stop -> pause -> max_turns -> budget order.
        if current.controls().stop {
            return Err(fail("stopped"));
        }
        if current.controls().pause {
            return Err(fail("paused"));
        }
        if self.turns >= effective.max_turns() {
            return Err(fail("max_turns"));
        }
        if !plan.proceed() {
            return Err(fail(plan.reason()));
        }
        if plan.apply().iter().any(|c| c.key().contains("permission")) {
            return Err(fail("claude_permission_change_unsupported"));
        }
        let checked = self
            .admitted
            .prepare_turn_input(
                &mut self.store,
                &BudgetGateOwner {
                    attempt_id: &self.attempt,
                    lease_owner: &self.owner,
                    expected_epoch: self.epoch,
                    clock,
                },
                input,
                &BTreeMap::new(),
                &[],
            )
            .map_err(|_| fail("claude_input_gate_failed"))?;
        if checked.blocked() {
            return Err(fail("input_blocked"));
        }
        if self
            .admitted
            .pinned()
            .observe_runtime_p2()
            .map_err(|_| fail("claude_live_read_failed"))?
            .revision()
            != current.revision()
        {
            return Err(fail("claude_live_changed_during_prepare"));
        }
        Ok(Pending {
            model: effective.model().into(),
            effort: (effective.effort() != self.effort.as_deref())
                .then(|| effective.effort().map(str::to_owned)),
            checked,
            items: plan
                .apply()
                .iter()
                .map(|c| json!({"key":c.key(),"from":c.before(),"to":c.after()}))
                .collect(),
            observed: current,
            delivered,
        })
    }
    /// Called strictly after a matching setter ACK (or for an unchanged model).
    pub(super) fn commit(&mut self, pending: Pending) -> Result<String, Error> {
        let clock = self.now();
        self.admitted
            .validate_committed_input(&pending.checked, &self.store)
            .map_err(fail)?;
        if self
            .admitted
            .pinned()
            .observe_runtime_p2()
            .map_err(|_| fail("claude_live_read_failed"))?
            .revision()
            != pending.observed.revision()
        {
            return Err(fail("claude_live_changed_during_ack"));
        }
        if !pending.items.is_empty() {
            self.store
                .record_config_applied(
                    &self.domain,
                    &crate::config_applied_store::ConfigApplied {
                        task_id: &self.task,
                        attempt_id: &self.attempt,
                        expected_session_id: &self.session,
                        lease_owner: &self.owner,
                        expected_epoch: self.epoch,
                        clock,
                        revision: pending.observed.revision(),
                        snapshot_id: self.admitted.pinned().snapshot_id(),
                        items: &pending.items,
                        method: Method::RuntimeChange,
                        payload_mode: self.payload_mode,
                    },
                    &[],
                )
                .map_err(|_| fail("claude_config_applied_failed"))?;
        }
        if self.admitted.pinned().budget().is_some() {
            // Accounting has its own contiguous task-wide sequence, which can
            // differ from host turn reservations after an interrupted dispatch.
            let usage_turn = self
                .admitted
                .pinned()
                .recorded_turn_count(&mut self.store, clock)
                .map_err(|_| fail("claude_usage_turn_count_failed"))?
                .started()
                + 1;
            self.usage = match self
                .admitted
                .pinned()
                .begin_budget_turn(
                    &mut self.store,
                    &BudgetGateOwner {
                        attempt_id: &self.attempt,
                        lease_owner: &self.owner,
                        expected_epoch: self.epoch,
                        clock,
                    },
                    &BudgetTurn {
                        attempt_id: &self.attempt,
                        turn_no: usage_turn,
                        clock,
                        model: &pending.model,
                        input_bytes: pending.checked.input().len() as u64,
                    },
                    &[],
                )
                .map_err(|_| fail("claude_budget_gate_failed"))?
            {
                crate::usage_store::BeginBudgetTurn::Started(p) => Some(p),
                _ => return Err(fail("budget_exhausted")),
            };
        }
        self.store.connection.execute("INSERT INTO runtime_turns(domain,task_id,attempt_id,session_id,turn_no,started) VALUES(?1,?2,?3,?4,?5,?6)",rusqlite::params![self.domain.as_str(),self.task,self.attempt,self.session,self.turns+1,clock]).map_err(|_|fail("claude_turn_reservation_failed"))?;
        self.turns += 1;
        self.first = false;
        pending
            .delivered
            .acknowledge(
                &mut self.store,
                &crate::turn_messages::Recipient {
                    domain: &self.domain,
                    task: &self.task,
                    attempt: &self.attempt,
                },
                clock,
            )
            .map_err(fail)?;
        self.applied = pending.observed;
        if let Some(effort) = pending.effort {
            self.effort = effort;
        }
        Ok(pending.checked.input().into())
    }
    pub(super) fn complete(&mut self, usage: &super::Usage) -> Result<(), Error> {
        if let Some(pending) = self.usage.take() {
            let now = self.now();
            self.store
                .finish_usage(
                    &self.domain,
                    &pending,
                    Some(plugness_ir::budget::Tokens {
                        input: usage.input_tokens,
                        output: usage.output_tokens,
                        cache_read: usage.cache_read_input_tokens,
                        cache_write: usage.cache_creation_input_tokens,
                    }),
                    now,
                    &[],
                )
                .map_err(|_| fail("claude_usage_finish_failed"))?;
        }
        self.progress
            .complete_turn(diff_hash(&self.workcell)?)
            .map_err(|_| fail("claude_progress_update_failed"))?;
        Ok(())
    }
    /// Asks a person about a call that the committed decision `seq` left open.
    pub(super) fn ask(
        &mut self,
        seq: u64,
        tool: &str,
        input: &Value,
        reason: &str,
    ) -> Result<crate::service_agent_gate::Asked, &'static str> {
        let clock = crate::ipc_runtime::unix_millis().map_err(|_| "clock_unavailable")?;
        let digest = plugness_ir::canonical::hash(input)
            .map_err(|_| "session_invalid")?
            .parse()
            .map_err(|_| "session_invalid")?;
        let mode = self.admitted.decision_payload_storage()?;
        let summary = crate::approval_store::question(tool, reason, input, &mode);
        crate::service_agent_gate::Asked::open(
            &mut self.store,
            &self.domain,
            Some(&self.task),
            &crate::approval_store::CreateAsk {
                decision_seq: seq,
                session: &self.session.parse().map_err(|_| "session_invalid")?,
                tool,
                input_digest: &digest,
                snapshot_id: self.admitted.pinned().snapshot_id(),
                summary: &summary,
                clock,
                timeout_ms: self.admitted.approval_timeout_ms()?,
            },
        )
    }
    pub(super) fn answered(
        &mut self,
        asked: &crate::service_agent_gate::Asked,
    ) -> Result<bool, &'static str> {
        // A stopped session must not stay blocked on a person.
        self.admitted.approval_timeout_ms()?;
        let clock = crate::ipc_runtime::unix_millis().map_err(|_| "clock_unavailable")?;
        asked.answered(&mut self.store, &self.domain, clock)
    }
    pub(super) fn consume(
        &mut self,
        asked: &crate::service_agent_gate::Asked,
    ) -> Result<(), &'static str> {
        let clock = crate::ipc_runtime::unix_millis().map_err(|_| "clock_unavailable")?;
        asked.consume(&mut self.store, &self.domain, clock)
    }
    pub(super) fn observe_call(&mut self, tool: &str, input: &Value) -> Result<(), Error> {
        self.progress
            .observe_call(tool, input)
            .map_err(|_| fail("claude_progress_call_failed"))?;
        if self
            .admitted
            .pinned()
            .repeats(&self.progress)
            .map_err(|_| fail("claude_live_read_failed"))?
        {
            return Err(fail("no_progress"));
        }
        Ok(())
    }
    pub(super) fn finish_usage(&mut self) -> Result<(), Error> {
        if let Some(pending) = self.usage.take() {
            let now = self.now();
            self.store
                .finish_usage(&self.domain, &pending, None, now, &[])
                .map_err(|_| fail("claude_usage_finish_failed"))?;
        }
        Ok(())
    }
}
