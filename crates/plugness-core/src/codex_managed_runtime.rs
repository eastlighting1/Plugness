//! Admitted production bridge. Every model input is checked and committed before
//! transport dispatch; acknowledged configuration is recorded after host ACK.
use super::{Error, HostEvent, fail};
use crate::{
    codex_approval_transport::{Owner, Status},
    codex_process::{Poll, Process},
    decision_record::Context,
    pinned_decision::{
        Admitted, BudgetGateOwner, BudgetTurn, HostEnvironment, Identity, Pinned, Workspace,
    },
    sqlite_store::Store,
    trail_store::PayloadStorage,
};
use plugness_ir::{
    codex_connection::Connection,
    codex_wire::{Id, Message},
    runtime_p2::{Method, ObservedP2, Strategy, Target},
    trail_record::Event,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// A recoverable host transport notice is not a new turn or a retry request
/// from Core. Keep the existing budget, deadline, replay guard and turn state.
fn recoverable_error(value:&Value,tracker:Option<&plugness_ir::codex_turn_state::Tracker>)->Result<(),Error> {
    let tracker=tracker.ok_or_else(||fail("host_error_scope"))?;
    let turn=tracker.turn().ok_or_else(||fail("host_error_scope"))?;
    if tracker.needs_reconciliation() || turn.status.is_terminal()
        || value["threadId"].as_str()!=Some(tracker.thread_id())
        || value["turnId"].as_str()!=Some(turn.id.as_str()) {
        return Err(fail("host_error_scope"));
    }
    if !value["error"].is_object() || value["error"]["message"].as_str().is_none() {
        return Err(fail("host_error_shape"));
    }
    match value["willRetry"].as_bool() {
        Some(true)=>Ok(()),
        Some(false)=>Err(fail("host_reported_error")),
        None=>Err(fail("host_error_shape")),
    }
}

pub(super) struct Runtime {
    owner: Owner<'static>,
    admitted: Arc<Admitted>,
    store: Store,
    context: Context,
    lease_owner: String,
    epoch: u64,
    workcell: PathBuf,
    root: PathBuf,
    clock: i64,
    started: Instant,
    applied: ObservedP2,
    progress: plugness_ir::no_progress::Tracker,
    usage: Option<Box<crate::usage_store::PendingUsage>>,
    output: Option<Value>,
    waiting: BTreeMap<Id, Value>,
    turns: u64,
    steer_no: u64,
    stop_grace: Duration,
}
fn diff_hash(path: &Path) -> Result<plugness_types::Sha256, Error> {
    let bytes = crate::workcell_diff::capture(path, crate::workcell_diff::SNAPSHOT_MAX_BYTES)
        .and_then(|b| b.encode())
        .map_err(|_| fail("progress_observation_failed"))?;
    plugness_ir::canonical::sha256_hex(&bytes)
        .parse()
        .map_err(|_| fail("progress_digest_failed"))
}
impl Runtime {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bind(
        prepared: &crate::session_preflight::Prepared,
        session: &str,
        attempt: &str,
        lease_owner: &str,
        store: &mut Store,
        clock: i64,
        manifest: crate::manifest_document::Manifest,
        tool: String,
        inventory: &BTreeSet<String>,
        workcell: &Path,
        resume: Option<&str>,
        process: Process,
        connection: Connection,
        native_dynamic: bool,
    ) -> Result<Self, Error> {
        // Keep the elapsed-time origin paired with the supplied fresh clock.
        // Thread startup and baseline hashing are part of elapsed runtime time.
        let started=Instant::now();
        let delegated = crate::multiagent::authority::delegated_tools(
            store,
            prepared.domain(),
            prepared.task_id(),
        )
        .map_err(|_| fail("delegation_authority_failed"))?;
        let role = if delegated.is_some() {
            plugness_ir::tool_exposure::Role::Sub
        } else {
            plugness_ir::tool_exposure::Role::Main
        };
        let pinned = Pinned::from_preflight(
            prepared,
            Identity {
                session: session.parse().map_err(|_| fail("invalid_session"))?,
                domain: prepared.domain().clone(),
                role,
                task: Some(prepared.task_id().into()),
            },
        )
        .map_err(|_| fail("pinned_configuration_failed"))?;
        let model = pinned.turn_configuration().model().to_owned();
        let shared = prepared.ir()["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["kind"] == "Blueprint" && r["name"] == prepared.blueprint().as_str())
            .and_then(|r| r["spec"]["shared"]["path"].as_str())
            .map(|relative| -> Result<PathBuf, Error> {
                let relative: plugness_types::ProjectPath =
                    relative.parse().map_err(|_| fail("shared_path_invalid"))?;
                let mut path = prepared.root().to_owned();
                let mut bindings = vec![
                    plugness_platform::DirectoryBinding::open(&path)
                        .map_err(|_| fail("shared_path_unsafe"))?,
                ];
                for part in relative.as_str().split('/') {
                    path.push(part);
                    match std::fs::create_dir(&path) {
                        Ok(()) => (),
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                        Err(_) => return Err(fail("shared_directory_failed")),
                    };
                    bindings.push(
                        plugness_platform::DirectoryBinding::open(&path)
                            .map_err(|_| fail("shared_path_unsafe"))?,
                    );
                }
                Ok(path)
            })
            .transpose()?;
        let admitted = Arc::new(
            pinned
                .admit(
                    store,
                    manifest,
                    &inventory.iter().cloned().collect::<Vec<_>>(),
                    clock,
                    0,
                    Workspace {
                        workcell,
                        shared: shared.as_deref(),
                    },
                )
                .map_err(|_| fail("host_admission_failed"))?,
        );
        let epoch = store
            .session_task(prepared.domain(), prepared.task_id())
            .map_err(|_| fail("session_task_failed"))?
            .epoch;
        let baseline = admitted
            .initial_thread_baseline(
                workcell.to_str().ok_or_else(|| fail("workcell_encoding"))?,
                &model,
            )
            .map_err(fail)?;
        let mut owner =
            Owner::adopt_initialized(process, connection, admitted.clone(), tool.clone())
                .map_err(|_| fail("host_admission_failed"))?;
        let cwd = workcell.to_str().ok_or_else(|| fail("workcell_encoding"))?;
        if native_dynamic {
            let blueprint=prepared.ir()["resources"].as_array().into_iter().flatten()
                .find(|resource|resource["kind"]=="Blueprint"&&resource["name"]==prepared.blueprint().as_str())
                .ok_or_else(||fail("dynamic_blueprint_missing"))?;
            let services=crate::codex_service_tools::definitions(&blueprint["spec"],
                plugness_ir::tool_exposure::Session{role,task_bound:true}).map_err(fail)?;
            owner.enable_dynamic_tools(&services).map_err(|_| fail("dynamic_tools_configuration"))?;
        }
        let resumed_thread=resume.map(|session|store.connection.query_row("SELECT json_extract(payload,'$.thread_id') FROM trail WHERE domain=?1 AND session=?2 AND type='host_event' AND json_extract(payload,'$.type')='managed_thread_binding' AND json_extract(payload,'$.snapshot_id')=?3 ORDER BY seq DESC LIMIT 1",rusqlite::params![prepared.domain().as_str(),session,prepared.snapshot().as_str()],|r|r.get::<_,String>(0)).map_err(|_|fail("host_thread_binding_missing"))).transpose()?;
        if let Some(id)=resumed_thread.as_deref(){
            owner.reconcile_stored_thread(store,prepared.domain(),prepared.task_id(),session,id,cwd,clock).map_err(|e|fail(e.cause))?;
        }
        let thread_request = match resumed_thread.as_deref() {
            Some(id) => owner.resume_thread(id, cwd, &model),
            None => owner.start_thread(cwd, &model),
        }
        .map_err(|error| fail(error.cause))?;
        let deadline = Instant::now() + Duration::from_secs(5);
        while owner.thread_id().is_none() {
            if Instant::now() >= deadline {
                return Err(fail("thread_start_timeout"));
            }
            match owner
                .poll(store, Duration::from_millis(50))
                .map_err(|error| fail(error.cause))?
            {
                Poll::Closed => return Err(fail("host_exited")),
                Poll::Message(m) if matches!(m.as_ref(), Message::Request { .. }) => {
                    return Err(fail("approval_before_thread"));
                }
                Poll::Message(m) => {
                    if let Message::Response{id,result:Ok(value),..}=m.as_ref(){
                        if id==&thread_request{
                            crate::eval_controls::native_event(prepared.root(),prepared.domain().as_str(),session,"thread/initialized",value,clock);
                        }
                    }
                }
                _ => {}
            }
        }
        store.append_event_with_secrets(prepared.domain(),Event{kind:"host_event".into(),time:clock,session:Some(session.into()),task:Some(prepared.task_id().into()),attempt:Some(attempt.into()),actor:"plugness".into(),live_revision:0,payload:json!({"type":"managed_thread_binding","thread_id":owner.thread_id(),"snapshot_id":prepared.snapshot().as_str()})},&[],PayloadStorage::Full).map_err(|_|fail("thread_binding_audit_failed"))?;
        owner
            .commit_thread_baseline(
                store,
                &BudgetGateOwner {
                    attempt_id: attempt,
                    lease_owner,
                    expected_epoch: epoch,
                    clock,
                },
                &[],
            )
            .map_err(|_| fail("thread_baseline_failed"))?;
        let context = Context {
            domain: prepared.domain().clone(),
            session: session.into(),
            task: Some(prepared.task_id().into()),
            attempt: Some(attempt.into()),
            role: if delegated.is_some() { "sub" } else { "main" }.into(),
            host: "codex".into(),
            phase: "approval_request".into(),
            tool,
            tool_input: Value::Null,
            snapshot_id: prepared.snapshot().clone(),
            extension_results: json!([]),
        };
        let own_store = Store::open(prepared.root(), prepared.domain(), Default::default())
            .map_err(|_| fail("runtime_store_failed"))?;
        let turns = own_store
            .connection
            .query_row(
                "SELECT count(*) FROM runtime_turns WHERE domain=?1 AND task_id=?2",
                rusqlite::params![prepared.domain().as_str(), prepared.task_id()],
                |r| r.get(0),
            )
            .map_err(|_| fail("turn_count_failed"))?;
        Ok(Self {
            owner,
            admitted,
            store: own_store,
            context,
            lease_owner: lease_owner.into(),
            epoch,
            workcell: workcell.into(),
            root: prepared.root().to_owned(),
            clock,
            started,
            applied: baseline,
            progress: plugness_ir::no_progress::Tracker::new(diff_hash(workcell)?),
            usage: None,
            output: None,
            waiting: BTreeMap::new(),
            turns,
            steer_no: 0,
            stop_grace: Duration::from_millis(
                prepared.ir()["resources"]
                    .as_array()
                    .and_then(|resources| resources.iter().find(|r| r["kind"] == "Project"))
                    .and_then(|r| r["spec"]["control"]["stop_grace"].as_str())
                    .unwrap_or("10s")
                    .parse::<plugness_types::Duration>()
                    .map_err(|_| fail("stop_grace_invalid"))?
                    .as_millis(),
            ),
        })
    }
    fn now(&self) -> i64 {
        self.clock
            .saturating_add(self.started.elapsed().as_millis().min(i64::MAX as u128) as i64)
    }
    pub(super) fn reaped(&self) -> bool {
        self.owner.direct_child_reaped()
    }
    pub(super) fn close(&mut self) -> Result<(), Error> {
        let stopped = self
            .admitted
            .pinned()
            .read_turn_configuration()
            .map(|view| view.controls().stop)
            .unwrap_or(false);
        let result = if stopped {
            self.owner.stop_with_grace(&mut self.store, self.stop_grace)
        } else {
            self.owner.close_with_store(&mut self.store)
        };
        result.map_err(|_| fail("host_close_failed"))?;
        self.finish_usage()
    }
    fn finish_usage(&mut self) -> Result<(), Error> {
        if let Some(pending) = self.usage.take() {
            let now = self.now();
            self.store
                .finish_usage(&self.context.domain, &pending, None, now, &[])
                .map_err(|_| fail("usage_finish_failed"))?;
        }
        Ok(())
    }
    fn event(&mut self, payload: Value) -> Result<(), Error> {
        let clock = self.now();
        self.store
            .append_event_with_secrets(
                &self.context.domain,
                Event {
                    kind: "host_event".into(),
                    time: clock,
                    session: Some(self.context.session.clone()),
                    task: self.context.task.clone(),
                    attempt: self.context.attempt.clone(),
                    actor: "plugness".into(),
                    live_revision: self.applied.revision(),
                    payload,
                },
                &[],
                PayloadStorage::Full,
            )
            .map_err(|_| fail("host_event_audit_failed"))?;
        Ok(())
    }
    pub(super) fn inject(&mut self, input: &str) -> Result<(), Error> {
        let result = self.inject_inner(input);
        if let Err(error) = &result {
            let _ = self.event(json!({"type":"input_delivery_failed","reason":error.reason}));
            let _ = self.close();
        }
        result
    }
    pub(super) fn compact(&mut self) -> Result<(), Error> {
        self.event(json!({"type":"compaction_requested"}))?;
        self.owner.compact_thread().map_err(|_|fail("compaction_request_failed"))?;
        Ok(())
    }
    fn inject_inner(&mut self, input: &str) -> Result<(), Error> {
        let clock = self.now();
        let view = self
            .admitted
            .pinned()
            .read_turn_configuration()
            .map_err(|_| fail("live_read_failed"))?;
        if view.controls().stop {
            return Err(fail("session_stopped"));
        }
        if self.owner.tracker().is_some_and(|t| t.can_steer()) {
            let attempt = self
                .context
                .attempt
                .as_deref()
                .ok_or_else(|| fail("attempt_required"))?;
            let lease = BudgetGateOwner {
                attempt_id: attempt,
                lease_owner: &self.lease_owner,
                expected_epoch: self.epoch,
                clock,
            };
            let checked = self
                .admitted
                .prepare_reinjection_input(&mut self.store, &lease, input, &BTreeMap::new(), &[])
                .map_err(|_| fail("input_gate_failed"))?;
            let id = self
                .owner
                .steer_committed_input(checked, &self.store)
                .map_err(|_| fail("turn_steer_failed"))?;
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if Instant::now() >= deadline {
                    return Err(fail("turn_steer_timeout"));
                }
                match self
                    .owner
                    .poll(&mut self.store, Duration::from_millis(50))
                    .map_err(|_| fail("turn_steer_failed"))?
                {
                    Poll::Closed => return Err(fail("host_exited")),
                    Poll::Message(m) => {
                        if matches!(m.as_ref(),Message::Response{id:response,result:Ok(_),..} if response==&id)
                        {
                            return Ok(());
                        }
                        self.handle(m.as_ref())?;
                    }
                    _ => {}
                }
            }
        }
        if view.controls().pause {
            return Err(fail("session_paused"));
        }
        if self.turns >= view.configuration().max_turns() {
            return Err(fail("max_turns"));
        }
        let model = view.configuration().model().to_owned();
        let effort = view.configuration().effort().map(str::to_owned);
        let task_owned = self
            .context
            .task
            .clone()
            .ok_or_else(|| fail("task_required"))?;
        let attempt_owned = self
            .context
            .attempt
            .clone()
            .ok_or_else(|| fail("attempt_required"))?;
        let task = task_owned.as_str();
        let attempt = attempt_owned.as_str();
        let amendments = self
            .store
            .pending_amendments(&self.context.domain, task, attempt)
            .map_err(|_| fail("amendment_read_failed"))?;
        let hub_inputs = self
            .store
            .pending_hub_inputs(&self.context.domain, task, attempt)
            .map_err(|_| fail("hub_input_read_failed"))?;
        let mut input = input.to_owned();
        if self.turns==0 {
            let files=crate::codex_native_runtime::workcell_file_inventory(&self.workcell).map_err(fail)?;
            input.push_str("\nCore-provided Workcell file names (read file content through Read):\n");
            input.push_str(&serde_json::to_string(&files).map_err(|_|fail("workcell_inventory_encoding"))?);
        }
        for (_, text) in &hub_inputs {
            let message: Value =
                serde_json::from_str(text).map_err(|_| fail("hub_input_invalid"))?;
            let source = message["from"]
                .as_str()
                .ok_or_else(|| fail("hub_input_invalid"))?;
            let checked = self
                .admitted
                .pinned()
                .inspect_external_input(
                    &mut self.store,
                    text.as_bytes(),
                    plugness_ir::input_shield::Source::Agent(source),
                    "hub-message",
                    "application/json",
                    clock,
                    &[],
                )
                .map_err(fail)?;
            input.push('\n');
            input.push_str(&checked.delivery);
        }
        for amendment in amendments.iter().rev() {
            self.steer_no = self
                .steer_no
                .checked_add(1)
                .ok_or_else(|| fail("steer_counter_overflow"))?;
            let id = format!("steer-{}", self.steer_no);
            input = plugness_ir::turn_input::render(
                &input,
                view.revision().max(amendment.live_revision),
                &[plugness_ir::turn_input::Directive {
                    id: &id,
                    text: &amendment.text,
                    rev: amendment.live_revision,
                    source: plugness_ir::turn_input::Source::MainAgent,
                }],
            )
            .map_err(|_| fail("amendment_input_failed"))?
            .input()
            .to_owned();
        }
        let current = self
            .admitted
            .pinned()
            .observe_runtime_p2()
            .map_err(|_| fail("live_read_failed"))?;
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
                    user_input: &input,
                    clock,
                    no_progress: Some(&self.progress),
                },
            )
            .map_err(|_| fail("turn_plan_failed"))?;
        if !plan.proceed() {
            return Err(fail(plan.reason()));
        }
        let lease = BudgetGateOwner {
            attempt_id: attempt,
            lease_owner: &self.lease_owner,
            expected_epoch: self.epoch,
            clock,
        };
        let checked = self
            .admitted
            .prepare_turn_input(&mut self.store, &lease, &input, &BTreeMap::new(), &[])
            .map_err(|_| fail("input_gate_failed"))?;
        if checked.blocked() {
            return Err(fail("input_blocked"));
        }
        if self.admitted.pinned().budget().is_some() {
            let turn_no = self
                .admitted
                .pinned()
                .recorded_turn_count(&mut self.store, clock)
                .map_err(|_| fail("turn_count_failed"))?
                .started()
                + 1;
            self.usage = match self
                .admitted
                .pinned()
                .begin_budget_turn(
                    &mut self.store,
                    &lease,
                    &BudgetTurn {
                        attempt_id: attempt,
                        turn_no,
                        clock,
                        model: &model,
                        input_bytes: checked.input().len() as u64,
                    },
                    &[],
                )
                .map_err(|_| fail("budget_gate_failed"))?
            {
                crate::usage_store::BeginBudgetTurn::Started(p) => Some(p),
                _ => return Err(fail("budget_exhausted")),
            };
        }
        self.store.connection.execute("INSERT INTO runtime_turns(domain,task_id,attempt_id,session_id,turn_no,started) VALUES(?1,?2,?3,?4,?5,?6)",rusqlite::params![self.context.domain.as_str(),task,attempt,self.context.session,self.turns+1,clock]).map_err(|_|fail("turn_reservation_failed"))?;
        let request = self
            .owner
            .start_committed_turn(checked, &self.store, &model, effort.as_deref())
            .map_err(|error| fail(error.cause))?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if Instant::now() >= deadline {
                return Err(fail("turn_start_timeout"));
            }
            match self
                .owner
                .poll(&mut self.store, Duration::from_millis(50))
                .map_err(|_| fail("turn_start_failed"))?
            {
                Poll::Closed => return Err(fail("host_exited")),
                Poll::Message(m) => {
                    if matches!(m.as_ref(),Message::Response{id,result:Ok(_),..} if id==&request) {
                        break;
                    }
                    self.handle(m.as_ref())?;
                }
                _ => {}
            }
        }
        let items = plan
            .apply()
            .iter()
            .map(|c| json!({"key":c.key(),"from":c.before(),"to":c.after()}))
            .collect::<Vec<_>>();
        if !items.is_empty() {
            self.store
                .record_config_applied(
                    &self.context.domain,
                    &crate::config_applied_store::ConfigApplied {
                        task_id: task,
                        attempt_id: attempt,
                        expected_session_id: &self.context.session,
                        lease_owner: &self.lease_owner,
                        expected_epoch: self.epoch,
                        clock: self.now(),
                        revision: current.revision(),
                        snapshot_id: &self.context.snapshot_id,
                        items: &items,
                        method: Method::RuntimeChange,
                        payload_mode: plugness_ir::retention_policy::PayloadMode::Redacted,
                    },
                    &[],
                )
                .map_err(|_| fail("config_applied_failed"))?;
        }
        if let Some(last) = amendments.last() {
            self.store
                .acknowledge_amendments(
                    &self.context.domain,
                    task,
                    attempt,
                    last.sequence,
                    self.now(),
                )
                .map_err(|_| fail("amendment_ack_failed"))?;
        }
        if let Some((through, _)) = hub_inputs.last() {
            self.store
                .acknowledge_hub_inputs(&self.context.domain, task, attempt, *through)
                .map_err(|_| fail("hub_input_ack_failed"))?;
        }
        self.applied = current;
        self.turns += 1;
        self.event(json!({"type":"managed_turn_start","turn":self.turns}))?;
        Ok(())
    }
    fn decide(&mut self, id: &Id, input: Value) -> Result<(), Error> {
        crate::multiagent::authority::authorize_tool(
            &self.store,
            &self.context.domain,
            self.context
                .task
                .as_deref()
                .ok_or_else(|| fail("task_required"))?,
            &self.context.tool,
        )
        .map_err(|_| fail("delegated_tool_denied"))?;
        self.context.tool_input = input.clone();
        let clock = self.now();
        let call = crate::decision_runtime::Call {
            context: &self.context,
            target: None,
            chain: &[],
            runtime: crate::fence_host_inputs::Runtime {
                network: plugness_ir::tool_fence::Network::Unknown,
                exec_filesystem_enforced: false,
                exec_network_enforced: false,
            },
            extensions: &[],
            round: plugness_ir::decision::ExtensionRound::First,
            clock,
        };
        let mode = self.owner.decision_payload_storage().map_err(|_|fail("retention_configuration"))?;
        let status = self
            .owner
            .decide(
                id,
                &mut self.store,
                &HostEnvironment {
                    cwd: &self.workcell,
                    shield_flag: false,
                },
                &call,
                &[],
                mode,
            )
            .map_err(|_| fail("approval_failed"))?;
        if status == Status::AwaitApproval {
            self.waiting.insert(id.clone(), input);
        } else {
            self.waiting.remove(id);
        }
        Ok(())
    }
    fn handle(&mut self, message: &Message) -> Result<HostEvent, Error> {
        match message {
            Message::Request { id, method, .. } if method == "item/tool/call" => {
                let call = self.owner.take_dynamic_call(id)
                    .map_err(|_| fail("dynamic_call_not_registered"))?;
                self.progress.observe_call(&call.tool, &call.arguments)
                    .map_err(|_| fail("progress_observation_failed"))?;
                let clock = self.now();
                let result = if matches!(call.tool.as_str(), "Read" | "apply_patch") {
                    crate::codex_file_tools::execute(&self.admitted,
                        &mut self.store, &self.context, &call.tool, &call.arguments, clock)
                } else if plugness_ir::tool_exposure::MCP_TOOLS.contains(&call.tool.as_str()) {
                    // The Owner accepts only session-registered dynamic names;
                    // the service adapter independently resolves the compiled
                    // catalog, authenticates this running session, and applies
                    // its Gate/schema/role authority. No model-supplied identity
                    // or direct operator service dispatch is accepted here.
                    crate::codex_service_tools::execute(&self.root, &self.context.domain,
                        &self.context.session, &call.tool, &call.arguments, clock)
                } else {
                    Err("dynamic_tool_not_in_compiled_catalog")
                };
                if matches!(result, Err("file_tool_audit" | "file_tool_publish")) {
                    return Err(fail("dynamic_write_requires_reconciliation"));
                }
                self.owner.complete_dynamic_call(id, result)
                    .map_err(|_| fail("dynamic_call_response_failed"))?;
                Ok(HostEvent::Idle)
            }
            Message::Request { id, .. } => {
                let parsed = plugness_ir::codex_approval::Parsed::parse(message)
                    .map_err(|_| fail("approval_envelope"))?;
                let input = parsed.decision_input();
                self.progress
                    .observe_call(&self.context.tool, &input)
                    .map_err(|_| fail("progress_observation_failed"))?;
                self.decide(id, input)?;
                Ok(HostEvent::Idle)
            }
            Message::Notification { method, params, .. } => {
                let value = params.as_ref().unwrap_or(&Value::Null);
                let clock = self.now();
                crate::eval_controls::native_event(&self.root,self.context.domain.as_str(),&self.context.session,method,value,clock);
                let (payload, mode) = crate::trail_store::host_payload(json!({"method":method}), "params", value, self.owner.decision_payload_storage().map_err(|_|fail("retention_configuration"))?).map_err(|_|fail("host_event_audit_failed"))?;
                self.store
                    .append_event_with_secrets(
                        &self.context.domain,
                        Event {
                            kind: "host_event".into(),
                            time: clock,
                            session: Some(self.context.session.clone()),
                            task: self.context.task.clone(),
                            attempt: self.context.attempt.clone(),
                            actor: "host".into(),
                            live_revision: self.applied.revision(),
                            payload,
                        },
                        &[],
                        mode,
                    )
                    .map_err(|_| fail("host_event_audit_failed"))?;
                match method.as_str() {
                    "thread/compacted" => Ok(HostEvent::Compacted),
                    "item/completed" if value["item"]["type"] == "agentMessage" => {
                        let text = value["item"]["text"]
                            .as_str()
                            .filter(|t| t.len() <= 1024 * 1024)
                            .ok_or_else(|| fail("invalid_final_output"))?;
                        self.output = Some(
                            plugness_ir::document::parse_unique_json(text.as_bytes())
                                .unwrap_or_else(|_| json!({"text":text})),
                        );
                        Ok(HostEvent::Idle)
                    }
                    "turn/completed" => {
                        self.finish_usage()?;
                        if value["turn"]["status"] != "completed" {
                            return Err(fail("turn_not_completed"));
                        }
                        self.progress
                            .complete_turn(diff_hash(&self.workcell)?)
                            .map_err(|_| fail("progress_observation_failed"))?;
                        let output = self
                            .output
                            .take()
                            .ok_or_else(|| fail("missing_final_output"))?;
                        Ok(HostEvent::Submitted {
                            summary: output.to_string(),
                            output,
                        })
                    }
                    "error" => {
                        recoverable_error(value,self.owner.tracker())?;
                        Ok(HostEvent::Idle)
                    },
                    _ => Ok(HostEvent::Idle),
                }
            }
            _ => Ok(HostEvent::Idle),
        }
    }
    pub(super) fn next(&mut self, timeout: Duration) -> Result<HostEvent, Error> {
        let result = (|| {
            for (id, input) in self.waiting.clone() {
                self.decide(&id, input)?;
            }
            match self
                .owner
                .poll(&mut self.store, timeout)
                .map_err(|_| fail("host_poll_failed"))?
            {
                Poll::Idle => Ok(HostEvent::Idle),
                Poll::Closed => {
                    self.finish_usage()?;
                    Ok(HostEvent::Exited)
                }
                Poll::Message(m) => self.handle(m.as_ref()),
            }
        })();
        if result.is_err() {
            let _ = self.close();
        }
        result
    }
}

#[cfg(test)]
mod retry_notification_tests {
    use super::*;
    use plugness_ir::codex_turn_state::{Tracker,Event as TurnEvent,TerminalStatus,TurnStatus};
    fn active()->Tracker {
        let mut tracker=Tracker::new("thread").unwrap();
        tracker.request_start().unwrap();
        tracker.apply(TurnEvent::StartAccepted{thread_id:"thread".into(),turn_id:"turn".into()}).unwrap();
        tracker.apply(TurnEvent::TurnStarted{thread_id:"thread".into(),turn_id:"turn".into()}).unwrap();
        tracker
    }
    fn notice()->Value {json!({"threadId":"thread","turnId":"turn","willRetry":true,
        "error":{"message":"synthetic temporary transport failure"}})}
    #[test]
    fn retry_notice_preserves_active_turn_until_real_terminal_event() {
        let mut tracker=active();
        for _ in 0..3 {recoverable_error(&notice(),Some(&tracker)).unwrap();}
        assert_eq!(tracker.turn().unwrap().status,TurnStatus::Running);
        assert!(!tracker.can_start());
        tracker.apply(TurnEvent::TurnCompleted{thread_id:"thread".into(),turn_id:"turn".into(),
            status:TerminalStatus::Completed}).unwrap();
        assert_eq!(tracker.turn().unwrap().status,TurnStatus::Completed);
        assert_eq!(recoverable_error(&notice(),Some(&tracker)).unwrap_err().reason,"host_error_scope");
    }
    #[test]
    fn terminal_malformed_or_foreign_error_never_becomes_idle_retry() {
        let tracker=active();
        let mut terminal=notice();terminal["willRetry"]=json!(false);
        assert_eq!(recoverable_error(&terminal,Some(&tracker)).unwrap_err().reason,"host_reported_error");
        for (field,value) in [("willRetry",Value::Null),("willRetry",json!("true")),
            ("threadId",json!("other")),("turnId",json!("old")),("error",json!({}))] {
            let mut malformed=notice();malformed[field]=value;
            assert!(recoverable_error(&malformed,Some(&tracker)).is_err());
        }
        assert!(recoverable_error(&notice(),None).is_err());
        let mut disconnected=active();disconnected.disconnect();
        assert!(recoverable_error(&notice(),Some(&disconnected)).is_err());
    }
}
