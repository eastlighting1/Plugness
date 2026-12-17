//! Internally coherent decision configuration from an explicit snapshot pin.
//! The caller must authenticate the supplied session identity and host evidence.
use crate::{
    decision_entry,
    decision_runtime::{Call, Session},
    live_preparation,
    manifest_document::Manifest,
    policy_path_context::Roots,
    snapshot_store,
    sqlite_store::Store,
    trail_store::PayloadStorage,
};
use plugness_ir::{
    decision_configuration::Config,
    live_control::Controls,
    tool_exposure::{Role, Session as RoleSession},
    trail_mask::Secret,
};
use plugness_types::{DomainId, Name, Sha256};
use std::path::{Path, PathBuf};

pub struct Identity {
    pub session: Name,
    pub domain: DomainId,
    pub role: Role,
    pub task: Option<String>,
}
struct Environment<'a> {
    pub manifest: &'a Manifest,
    pub cwd: &'a Path,
    pub workcell: &'a Path,
    pub shared: Option<&'a Path>,
    pub own: Option<PathBuf>,
    pub shield_flag: bool,
}
pub struct Pinned {
    root: PathBuf,
    digest: Sha256,
    identity: Identity,
    config: Config,
    controls: Controls,
    extension_resources: std::collections::BTreeMap<String, serde_json::Value>,
    /// The Project and its Extensions: what a replaced backend needs.
    infrastructure: serde_json::Value,
    extension_runtimes:
        std::sync::Mutex<std::collections::BTreeMap<String, crate::extension_runtime::Runtime>>,
}
pub struct HostEnvironment<'a> {
    pub cwd: &'a Path,
    pub shield_flag: bool,
}
pub struct Workspace<'a> {
    pub workcell: &'a Path,
    pub shared: Option<&'a Path>,
}
/// Accounting inputs only; no caller price table, scope identity, or Live revision.
pub struct BudgetTurn<'a> {
    pub attempt_id: &'a str,
    pub turn_no: u64,
    pub clock: i64,
    pub model: &'a str,
    pub input_bytes: u64,
}
/// Trusted driver ownership evidence for a between-turn Budget check.
pub struct BudgetGateOwner<'a> {
    pub attempt_id: &'a str,
    pub lease_owner: &'a str,
    pub expected_epoch: u64,
    pub clock: i64,
}
#[derive(Debug)]
pub enum BudgetError {
    Disabled,
    TaskRequired,
    Stopped,
    Paused,
    Live(live_preparation::ReadError),
    Usage(crate::usage_store::Error),
    Projection(&'static str),
    Totals(crate::usage_totals::Error),
    Arithmetic(plugness_ir::budget::Error),
    Gate(crate::budget_gate_store::Error),
}
#[derive(Debug)]
pub enum TurnConfigurationError {
    Live(live_preparation::ReadError),
    Projection(&'static str),
    TaskRequired,
    Count(crate::turn_count_store::Error),
    P2(plugness_ir::runtime_p2::Error),
    Plan(plugness_ir::turn_plan::Error),
    Usage(crate::usage_totals::Error),
}
pub struct TurnPlanning<'a> {
    pub last_applied: &'a plugness_ir::runtime_p2::ObservedP2,
    pub strategies: &'a std::collections::BTreeMap<String, plugness_ir::runtime_p2::Strategy>,
    pub user_input: &'a str,
    pub clock: i64,
    pub no_progress: Option<&'a plugness_ir::no_progress::Tracker>,
}
#[derive(Debug)]
pub enum InputGateError {
    Configuration(&'static str),
    Observation(TurnConfigurationError),
    Check(plugness_ir::turn_shield::Error),
    Store(crate::input_gate_store::Error),
}
/// Committed input from this admission's own snapshot and Live view. No public
/// constructor, Clone, Debug or deserialization; it is not a full turn grant.
pub struct CommittedInput {
    admission: std::sync::Arc<()>,
    input: plugness_ir::turn_shield::CheckedInput,
    database: String,
    snapshot: Sha256,
    domain: DomainId,
    session: Name,
    task: String,
    attempt: String,
    epoch: u64,
    lease_owner: String,
    checked_at: i64,
    audits: Vec<(u64, String)>,
}
impl CommittedInput {
    pub fn audit_sequence(&self) -> u64 {
        self.audits[0].0
    }
    pub fn input(&self) -> &str {
        self.input.input()
    }
    pub fn flagged(&self) -> bool {
        self.input.verdict() == plugness_ir::input_shield::Verdict::Flag
    }
    pub fn blocked(&self) -> bool {
        self.input.verdict() == plugness_ir::input_shield::Verdict::Block
    }
    pub fn attempt_id(&self) -> &str {
        &self.attempt
    }
}
/// One prepared configuration observation, not a dispatch capability.
pub struct TurnConfigurationView {
    revision: u64,
    controls: plugness_ir::live_control::EffectiveControls,
    configuration: plugness_ir::turn_configuration::EffectiveTurn,
}
impl TurnConfigurationView {
    /// Render directives from this exact captured view; Input Shield is separate.
    pub fn render_input(
        &self,
        user_input: &str,
    ) -> Result<plugness_ir::turn_input::Rendered, plugness_ir::turn_input::Error> {
        plugness_ir::turn_input::from_controls(user_input, self.revision, &self.controls)
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn controls(&self) -> &plugness_ir::live_control::EffectiveControls {
        &self.controls
    }
    pub fn configuration(&self) -> &plugness_ir::turn_configuration::EffectiveTurn {
        &self.configuration
    }
    pub fn approval_pending(&self) -> bool {
        self.controls.class_pending || self.configuration.approval_pending()
    }
}
/// A read observation, never a reservation or a turn/claim authorization.
pub struct BudgetObservation {
    revision: u64,
    limits: plugness_ir::budget_configuration::Limits,
    totals: crate::usage_totals::Totals,
    check: plugness_ir::budget::Check,
    approval_pending: bool,
}
impl BudgetObservation {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn limits(&self) -> plugness_ir::budget_configuration::Limits {
        self.limits
    }
    pub fn totals(&self) -> &crate::usage_totals::Totals {
        &self.totals
    }
    pub fn check(&self) -> &plugness_ir::budget::Check {
        &self.check
    }
    pub fn approval_pending(&self) -> bool {
        self.approval_pending
    }
}
pub struct Admitted {
    input_admission: std::sync::Arc<()>,
    pinned: Pinned,
    manifest: Manifest,
    workcell: PathBuf,
    shared: Option<PathBuf>,
}
#[derive(Debug)]
pub enum AdmissionError {
    Invalid(&'static str),
    Mismatch(Box<crate::tool_port_check::Check>),
}
impl Admitted {
    pub(crate) fn blueprint_instructions(&self) -> Result<&str, &'static str> {
        self.pinned.config.blueprint()["instructions"].as_str().ok_or("blueprint_instructions_missing")
    }
    pub(crate) fn output_schema(&self) -> Option<&serde_json::Value> {
        self.pinned.config.turn().output_schema()
    }
    pub(crate) fn workcell(&self) -> &Path { &self.workcell }
    pub(crate) fn allows_tool(&self, tool: &str) -> bool { self.pinned.config.port().contains(tool) }
    /// The configured name of a function offered to Codex, if this session has it.
    pub(crate) fn offered(&self, name: &str) -> Option<String> {
        crate::codex_tools::declared(self.pinned.config.blueprint(), name)
            .filter(|declared| self.allows_tool(declared))
    }
    #[cfg(windows)]
    pub(crate) fn writable(&self) -> Result<Vec<plugness_types::ProjectPath>, &'static str> {
        self.pinned.config.fence().writable().into_iter()
            .map(|path| path.parse().map_err(|_| "fence_path_invalid")).collect()
    }
    pub(crate) fn pinned(&self) -> &Pinned {
        &self.pinned
    }
    pub(crate) fn matches_event_context(&self, context: &crate::decision_record::Context) -> bool {
        context.snapshot_id == self.pinned.digest
            && context.domain == self.pinned.identity.domain
            && context.session == self.pinned.identity.session.as_str()
            && context.task == self.pinned.identity.task
            && context.role
                == match self.pinned.identity.role {
                    Role::Main => "main",
                    Role::Sub => "sub",
                }
            && context.host == self.manifest.profile.host
    }
    pub(crate) fn initial_thread_baseline(
        &self,
        cwd: &str,
        model: &str,
    ) -> Result<plugness_ir::runtime_p2::ObservedP2, &'static str> {
        if model != self.pinned.config.turn().model()
            // In a container the Workcell has this one fixed name.
            || cwd != crate::claude_container::WORK
                && Path::new(cwd)
                    .canonicalize()
                    .map_err(|_| "invalid_thread_cwd")?
                    != self.workcell
        {
            return Err("thread_snapshot_options_mismatch");
        }
        plugness_ir::runtime_p2::ObservedP2::capture(
            self.pinned.config.catalog(),
            0,
            &std::collections::BTreeMap::new(),
            &plugness_ir::live_control::EffectiveControls {
                stop: false,
                pause: false,
                steer: Vec::new(),
                class_pending: false,
            },
        )
        .map_err(|_| "invalid_thread_baseline")
    }
    pub(crate) fn record_thread_baseline(
        &self,
        store: &mut Store,
        owner: &BudgetGateOwner<'_>,
        baseline: &plugness_ir::runtime_p2::ObservedP2,
        method: plugness_ir::runtime_p2::Method,
        secrets: &[Secret],
    ) -> Result<u64, &'static str> {
        if baseline.revision() != 0
            || !baseline
                .matches_catalog(self.pinned.config.catalog())
                .map_err(|_| "invalid_baseline")?
            || !matches!(
                method,
                plugness_ir::runtime_p2::Method::NewThread
                    | plugness_ir::runtime_p2::Method::Resume
            )
            || Path::new(store.connection.path().ok_or("missing_database")?)
                != self.pinned.root.join(crate::sqlite_store::PATH)
        {
            return Err("thread_baseline_mismatch");
        }
        let turn = self.pinned.config.turn();
        let items = [
            serde_json::json!({"key":format!("Project/{}:spec.classes.{}.model",self.pinned.config.project_name(),turn.class_name()),"from":null,"to":turn.model()}),
        ];
        let retention =
            plugness_ir::retention_policy::Policy::from_spec(self.pinned.config.project())?;
        let record = store
            .record_config_applied(
                &self.pinned.identity.domain,
                &crate::config_applied_store::ConfigApplied {
                    task_id: self
                        .pinned
                        .identity
                        .task
                        .as_deref()
                        .ok_or("task_required")?,
                    attempt_id: owner.attempt_id,
                    expected_session_id: self.pinned.identity.session.as_str(),
                    lease_owner: owner.lease_owner,
                    expected_epoch: owner.expected_epoch,
                    clock: owner.clock,
                    revision: 0,
                    snapshot_id: &self.pinned.digest,
                    items: &items,
                    method,
                    payload_mode: retention.payload,
                },
                secrets,
            )
            .map_err(|_| "thread_baseline_audit_failed")?;
        Ok(record.seq())
    }
    pub fn prepare_turn_input(
        &self,
        store: &mut Store,
        owner: &BudgetGateOwner<'_>,
        user_input: &str,
        classifiers: &std::collections::BTreeMap<
            String,
            plugness_ir::input_shield::ClassifierResult,
        >,
        secrets: &[Secret],
    ) -> Result<CommittedInput, InputGateError> {
        self.prepare_input(store, owner, user_input, classifiers, secrets, false)
    }
    pub(crate) fn prepare_reinjection_input(
        &self,
        store: &mut Store,
        owner: &BudgetGateOwner<'_>,
        user_input: &str,
        classifiers: &std::collections::BTreeMap<
            String,
            plugness_ir::input_shield::ClassifierResult,
        >,
        secrets: &[Secret],
    ) -> Result<CommittedInput, InputGateError> {
        self.prepare_input(store, owner, user_input, classifiers, secrets, true)
    }
    fn prepare_input(
        &self,
        store: &mut Store,
        owner: &BudgetGateOwner<'_>,
        user_input: &str,
        classifiers: &std::collections::BTreeMap<
            String,
            plugness_ir::input_shield::ClassifierResult,
        >,
        secrets: &[Secret],
        reinjection: bool,
    ) -> Result<CommittedInput, InputGateError> {
        let database = store
            .connection
            .path()
            .ok_or(InputGateError::Configuration("missing_database"))?
            .to_owned();
        if Path::new(&database) != self.pinned.root.join(crate::sqlite_store::PATH) {
            return Err(InputGateError::Configuration("input_database_mismatch"));
        }
        let (input, committed) =
            self.pinned
                .check_input(store, owner, user_input, classifiers, secrets, reinjection)?;
        Ok(CommittedInput {
            admission: self.input_admission.clone(),
            input,
            database,
            snapshot: self.pinned.digest.clone(),
            domain: self.pinned.identity.domain.clone(),
            session: self.pinned.identity.session.clone(),
            task: self
                .pinned
                .identity
                .task
                .clone()
                .ok_or(InputGateError::Configuration("task_required"))?,
            attempt: owner.attempt_id.into(),
            epoch: owner.expected_epoch,
            lease_owner: owner.lease_owner.into(),
            checked_at: owner.clock,
            audits: committed.audits().to_vec(),
        })
    }
    /// Validate in-process evidence before a driver consumes it. File identity
    /// here is the opened database path, not protection against privileged replacement.
    pub fn validate_committed_input(
        &self,
        input: &CommittedInput,
        store: &Store,
    ) -> Result<(), &'static str> {
        if !std::sync::Arc::ptr_eq(&input.admission, &self.input_admission)
            || input.blocked()
            || input.database != store.connection.path().ok_or("missing_database")?
            || Path::new(&input.database) != self.pinned.root.join(crate::sqlite_store::PATH)
            || input.snapshot != self.pinned.digest
            || input.domain != self.pinned.identity.domain
            || input.session != self.pinned.identity.session
            || Some(input.task.as_str()) != self.pinned.identity.task.as_deref()
            || input.audits.is_empty()
        {
            return Err("input_receipt_mismatch");
        }
        store
            .check_domain(&input.domain)
            .map_err(|_| "input_domain_mismatch")?;
        let tx = store
            .connection
            .unchecked_transaction()
            .map_err(|_| "input_receipt_read")?;
        for (seq, hash) in &input.audits {
            let record = crate::trail_store::read_in(&tx, &input.domain, *seq)
                .map_err(|_| "input_audit_invalid")?
                .ok_or("input_audit_missing")?;
            if record["hash"].as_str() != Some(hash)
                || record["type"] != "shield"
                || record["session"].as_str() != Some(input.session.as_str())
                || record["task"].as_str() != Some(input.task.as_str())
                || record["attempt"].as_str() != Some(input.attempt.as_str())
                || record["live_revision"].as_u64() != Some(input.input.revision())
            {
                return Err("input_audit_mismatch");
            }
        }
        let active: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id WHERE t.domain=?1 AND t.task_id=?2 AND t.state='running' AND t.epoch=?3 AND t.lease_owner=?4 AND t.lease_expires>?5 AND a.attempt_id=?6 AND a.session_id=?7 AND a.ended IS NULL AND a.outcome IS NULL)",
            rusqlite::params![input.domain.as_str(),input.task,input.epoch,input.lease_owner,input.checked_at,input.attempt,input.session.as_str()],|r|r.get(0)).map_err(|_|"input_receipt_read")?;
        if !active {
            return Err("input_attempt_inactive");
        }
        tx.commit().map_err(|_| "input_receipt_read")
    }
    /// Capture the effective timeout for a new request. Persist the resulting
    /// deadline at creation; later Live changes must not rewrite that deadline.
    pub fn approval_timeout_ms(&self) -> Result<u64, &'static str> {
        let pinned = &self.pinned;
        let prepared = live_preparation::read(
            &pinned.root,
            &pinned.identity.domain,
            &pinned.identity.session,
            &pinned.context(false).live,
        )
        .map_err(|error| match error {
            live_preparation::ReadError::ReadFailed => "live_read_failed",
            live_preparation::ReadError::Corrupt(_) => "live_corrupt",
            live_preparation::ReadError::RecoveryRequired => "live_recovery_required",
        })?;
        if prepared.controls.stop {
            return Err("stopped");
        }
        // Project.approvals is immutable as an object; the timeout leaf alone
        // has free/P1 metadata. prepare validates all keys including shadowed ones.
        let key = format!(
            "Project/{}:spec.approvals.timeout",
            pinned.config.project_name()
        );
        let value = prepared
            .values
            .get(&key)
            .map(|outcome| &outcome.value)
            .unwrap_or(&pinned.config.project()["approvals"]["timeout"]);
        value
            .as_str()
            .ok_or("invalid_approval_timeout")?
            .parse::<plugness_types::Duration>()
            .map(|duration| duration.as_millis())
            .map_err(|_| "invalid_approval_timeout")
    }
    pub(crate) fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    /// Adapter preflight rejection uses the same pinned identity and Trail
    /// boundary as runtime decisions. It can never manufacture an allow.
    pub(crate) fn record_rejection(
        &self,
        store: &mut Store,
        environment: &HostEnvironment<'_>,
        call: &Call<'_>,
        secrets: &[Secret],
        mode: PayloadStorage,
    ) -> Result<decision_entry::Recorded, &'static str> {
        use plugness_ir::decision::{Decision, Level, Outcome};
        let environment = self.environment(environment);
        self.pinned.validate(&environment, call)?;
        Ok(decision_entry::Recorded::Decision(
            crate::decision_runtime::record_outcome(
                store,
                &self.pinned.session(&environment),
                call,
                Outcome::Final(Decision {
                    decision: Level::Deny,
                    reason: "enforcement_below_required".into(),
                    rule_id: None,
                    live_revision: 0,
                    // Adapter preflight did not evaluate Live or ordered stages.
                    stages: vec![],
                    time: call.clock,
                }),
                secrets,
                mode,
                Some(self.pinned.identity.session.as_str()),
            ),
        ))
    }
    pub fn snapshot_id(&self) -> &Sha256 {
        self.pinned.snapshot_id()
    }
    fn environment<'a>(&'a self, environment: &'a HostEnvironment<'a>) -> Environment<'a> {
        Environment {
            manifest: &self.manifest,
            cwd: environment.cwd,
            workcell: &self.workcell,
            shared: self.shared.as_deref(),
            own: self.pinned.own(self.shared.as_deref()),
            shield_flag: environment.shield_flag,
        }
    }
    pub fn evaluate(
        &self,
        environment: &HostEnvironment<'_>,
        call: &Call<'_>,
    ) -> Result<decision_entry::Evaluation, &'static str> {
        self.pinned.evaluate(&self.environment(environment), call)
    }
    pub(crate) fn decision_payload_storage(&self) -> Result<PayloadStorage, &'static str> {
        crate::trail_store::retention_storage(self.pinned.config.project())
    }
    pub fn record(
        &self,
        store: &mut Store,
        environment: &HostEnvironment<'_>,
        call: &Call<'_>,
        secrets: &[Secret],
        mode: PayloadStorage,
    ) -> Result<decision_entry::Recorded, &'static str> {
        self.record_with_timeout(
            store,
            environment,
            call,
            secrets,
            mode,
            std::time::Duration::from_millis(500),
        )
    }
    /// Bound direct decision calls as well as backend-dispatched calls. A late
    /// result is never returned as permission, even if its audit committed.
    #[allow(clippy::too_many_arguments)]
    pub fn record_with_timeout(
        &self,
        store: &mut Store,
        environment: &HostEnvironment<'_>,
        call: &Call<'_>,
        secrets: &[Secret],
        mode: PayloadStorage,
        timeout: std::time::Duration,
    ) -> Result<decision_entry::Recorded, &'static str> {
        if timeout.is_zero() || timeout >= std::time::Duration::from_secs(2) {
            return Err("invalid_decision_timeout");
        }
        let started = std::time::Instant::now();
        let persisted_flag:bool=store.connection.query_row("SELECT EXISTS(SELECT 1 FROM input_shield_state WHERE domain=?1 AND session=?2 AND flagged=1)",rusqlite::params![self.pinned.identity.domain.as_str(),self.pinned.identity.session.as_str()],|r|r.get(0)).map_err(|_|"shield_state_unavailable")?;
        let effective_environment = HostEnvironment {
            cwd: environment.cwd,
            shield_flag: environment.shield_flag || persisted_flag,
        };
        let environment = &effective_environment;
        let previous: u64 = store
            .connection
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .map_err(|_| "decision_timeout_configuration")?;
        store
            .connection
            .busy_timeout(timeout)
            .map_err(|_| "decision_timeout_configuration")?;
        let result = (|| {
            self.pinned.validate(&self.environment(environment), call)?;
            let restriction = (|| {
                if self
                    .manifest
                    .tool_metadata
                    .get(&call.context.tool)
                    .is_some_and(|m| m.effect == plugness_ir::decision::Effect::Write)
                {
                    let specs = self.pinned.effective_shield_specs()?;
                    if !specs.is_empty()
                        || !secrets.is_empty()
                        || self.pinned.config.blueprint()["secrets"]
                            .as_object()
                            .is_some_and(|m| !m.is_empty())
                    {
                        let mut broker = crate::credential_broker::from_snapshot(
                            self.pinned.origin(),
                            self.pinned.config.project(),
                            self.pinned.config.blueprint(),
                            &self.workcell,
                            self.shared.as_deref(),
                        )?;
                        let held = broker.inventory()?;
                        let mut findings = held.with_secrets(|held| {
                            self.pinned
                                .scan_output(&call.context.tool_input, &[], held, call.clock)
                        })?;
                        findings.extend(
                            crate::shield_runtime::scan(
                                &serde_json::to_vec(&call.context.tool_input)
                                    .map_err(|_| "invalid_input")?,
                                "tool_input",
                                secrets,
                                &serde_json::json!([]),
                            )?
                            .into_iter()
                            .filter(|f| f.secret_name.is_some()),
                        );
                        store.append_event_with_secrets(&self.pinned.identity.domain,plugness_ir::trail_record::Event{kind:"shield".into(),time:call.clock,session:Some(self.pinned.identity.session.as_str().into()),task:self.pinned.identity.task.clone(),attempt:None,actor:"plugness".into(),live_revision:self.pinned.observe_runtime_p2().map_err(|_|"shield_live_unavailable")?.revision(),payload:serde_json::json!({"direction":"output","phase":"pre_tool","result":if findings.is_empty(){"pass"}else{"block"},"findings":findings.iter().map(crate::shield_runtime::Finding::value).collect::<Vec<_>>()})},secrets,PayloadStorage::Full).map_err(|_|"shield_audit_failed")?;
                        if !findings.is_empty() {
                            return Err("output_scan:violation");
                        }
                    }
                }
                crate::multiagent::notes::allowed(
                    store,
                    &self.pinned.identity.domain,
                    self.pinned.identity.session.as_str(),
                )
                .map_err(|_| "note_integrity_failed")?;
                if let Some(task) = self.pinned.identity.task.as_deref() {
                    if !call.context.tool.starts_with("plugness_") {
                        crate::multiagent::authority::authorize_tool(
                            store,
                            &self.pinned.identity.domain,
                            task,
                            &call.context.tool,
                        )
                        .map_err(|_| "delegation_tool_denied")?;
                        crate::multiagent::authority::authorize_scope(
                            store,
                            &self.manifest,
                            &self.pinned.identity.domain,
                            task,
                            environment.cwd,
                            &self.workcell,
                            &call.context.tool,
                            &call.context.tool_input,
                            self.shared.as_deref(),
                        )
                        .map_err(|_| "delegation_scope_denied")?;
                    }
                }
                if let Some(shared) = self.shared.as_deref() {
                    crate::multiagent::notes::authorize(
                        store,
                        &self.manifest,
                        &self.pinned.identity.domain,
                        self.pinned.identity.session.as_str(),
                        shared,
                        environment.cwd,
                        &call.context.tool,
                        &call.context.tool_input,
                        call.clock,
                    )
                    .map_err(|_| "note_integrity_failed")?;
                    let owner = self.pinned.config.blueprint()["shared"]["write_subdir"]
                        .as_str()
                        .unwrap_or(self.pinned.config.blueprint_name());
                    crate::multiagent::authority::authorize_shared(
                        &self.manifest,
                        &self.pinned.identity.domain,
                        owner,
                        shared,
                        environment.cwd,
                        &call.context.tool,
                        &call.context.tool_input,
                    )
                    .map_err(|_| "shared_access_denied")?;
                }
                Ok::<(), &'static str>(())
            })();
            if let Err(reason) = restriction {
                let live = live_preparation::read(
                    &self.pinned.root,
                    &self.pinned.identity.domain,
                    &self.pinned.identity.session,
                    &self.pinned.context(environment.shield_flag).live,
                )
                .map_err(|_| "live_read_failed")?;
                let decision = plugness_ir::decision::Decision {
                    decision: plugness_ir::decision::Level::Deny,
                    reason: reason.into(),
                    rule_id: None,
                    live_revision: live.revision,
                    stages: vec![],
                    time: call.clock,
                };
                return Ok(decision_entry::Recorded::Decision(
                    crate::decision_runtime::RecordedOutcome::Final(
                        crate::decision_record::commit(
                            store,
                            call.context,
                            decision,
                            secrets,
                            mode,
                        ),
                    ),
                ));
            }
            let mut result =
                self.pinned
                    .record(store, &self.environment(environment), call, secrets, mode);
            if let Ok(decision_entry::Recorded::Decision(
                crate::decision_runtime::RecordedOutcome::NeedsExtensions(
                    plugness_ir::decision::Outcome::NeedsExtensions {
                        names,
                        live_revision,
                        ..
                    },
                ),
            )) = &result
            {
                let mut answers = Vec::new();
                let mut engines = self
                    .pinned
                    .extension_runtimes
                    .try_lock()
                    .map_err(|_| "extension_capacity")?;
                for name in names {
                    let result =
                        (|| -> Result<plugness_ir::decision::ExtensionResult, &'static str> {
                            if started.elapsed() >= timeout {
                                return Err("extension_timeout");
                            }
                            if !engines.contains_key(name) {
                                let resource = self
                                    .pinned
                                    .extension_resources
                                    .get(name)
                                    .ok_or("extension_not_declared")?;
                                let declaration = crate::extension_runtime::Declaration::load(
                                    &self.pinned.root,
                                    resource,
                                )?;
                                if declaration.kind != "rule" {
                                    return Err("extension_type");
                                }
                                let record = crate::session_record::read(
                                    &self.pinned.root,
                                    &self.pinned.identity.domain,
                                    &self.pinned.identity.session,
                                )
                                .map_err(|_| "extension_session_record_invalid")?;
                                if record["fingerprint"]["extension_code_hashes"][name]
                                    != declaration.hash
                                {
                                    return Err("extension_fingerprint_mismatch");
                                }
                                engines.insert(
                                    name.clone(),
                                    crate::extension_runtime::Runtime::new(declaration),
                                );
                            }
                            let request = serde_json::json!({"protocol":1,"extension":name,"call_id":format!("{}-{}-{}",call.context.session,call.clock,answers.len()),"type":"rule","request":{"domain":call.context.domain.as_str(),"session":call.context.session,"role":call.context.role,"host":call.context.host,"phase":call.context.phase,"tool":call.context.tool,"input":call.context.tool_input,"chain":call.chain,"snapshot_id":call.context.snapshot_id.as_str(),"live_revision":live_revision},"clock":crate::extension_runtime::rfc3339(call.clock)?});
                            let engine = engines.get_mut(name).ok_or("extension_missing")?;
                            if !engine.declaration().unchanged() {
                                return Err("extension_hash_mismatch");
                            }
                            let remaining = timeout
                                .saturating_sub(started.elapsed())
                                .min(engine.declaration().timeout);
                            if let Some(answer) = crate::callback_registry::invoke(
                                &self.pinned.root,
                                name,
                                "rule",
                                request.clone(),
                                remaining,
                            ) {
                                let value = answer?;
                                return Ok(plugness_ir::decision::ExtensionResult {
                                    name: name.clone(),
                                    decision: match value["decision"].as_str() {
                                        Some("allow") => plugness_ir::decision::Level::Allow,
                                        Some("ask") => plugness_ir::decision::Level::Ask,
                                        _ => plugness_ir::decision::Level::Deny,
                                    },
                                    reason: value["reason"]
                                        .as_str()
                                        .unwrap_or("")
                                        .chars()
                                        .take(1024)
                                        .collect(),
                                });
                            }
                            Ok(engine.rule_bounded(&request, remaining))
                        })();
                    answers.push(result.unwrap_or_else(|reason| {
                        plugness_ir::decision::ExtensionResult::failure(
                            name.clone(),
                            if reason == "extension_timeout" {
                                plugness_ir::decision::ExtensionFailure::Timeout
                            } else {
                                plugness_ir::decision::ExtensionFailure::Malformed
                            },
                        )
                    }));
                }
                drop(engines);
                let mut context = call.context.clone();
                context.extension_results =
                    serde_json::json!(answers.iter().map(|a| a.to_value()).collect::<Vec<_>>());
                let final_call = Call {
                    context: &context,
                    target: call.target,
                    chain: call.chain,
                    runtime: crate::fence_host_inputs::Runtime {
                        network: call.runtime.network,
                        exec_filesystem_enforced: call.runtime.exec_filesystem_enforced,
                        exec_network_enforced: call.runtime.exec_network_enforced,
                    },
                    extensions: &answers,
                    round: plugness_ir::decision::ExtensionRound::Final,
                    clock: call.clock,
                };
                result = self.pinned.record(
                    store,
                    &self.environment(environment),
                    &final_call,
                    secrets,
                    mode,
                );
            }
            result
        })();
        crate::watch::observe_decision_latency(
            &self.pinned.root,
            &self.pinned.identity.domain,
            self.pinned.config.blueprint_name(),
            self.pinned.identity.session.as_str(),
            i64::try_from(started.elapsed().as_micros()).unwrap_or(i64::MAX),
            call.clock,
        );
        if matches!(&result,Ok(decision_entry::Recorded::Decision(crate::decision_runtime::RecordedOutcome::Final(record))) if record.diagnostic==Some("PLG-9005"))
        {
            crate::watch::observe(
                &self.pinned.root,
                "plugness.trail.write_failure.count",
                1,
                &self.pinned.identity.domain,
                self.pinned.config.blueprint_name(),
                self.pinned.identity.session.as_str(),
                call.clock,
                &[],
            );
        }
        store
            .connection
            .busy_timeout(std::time::Duration::from_millis(previous))
            .map_err(|_| "decision_timeout_restore")?;
        if started.elapsed() >= timeout {
            return Err("decision_timeout");
        }
        // Record first, then act: an adapter for the Trail has to hold the
        // record before the permission leaves this function.
        let mut result = result;
        if let Ok(decision_entry::Recorded::Decision(
            crate::decision_runtime::RecordedOutcome::Final(record),
        )) = &mut result
        {
            if record.decision.decision == plugness_ir::decision::Level::Allow
                && crate::external_sync::trail(
                    &self.pinned.root,
                    &self.pinned.infrastructure,
                    store,
                    &self.pinned.identity.domain,
                    std::time::Duration::from_secs(1),
                )
                .is_err()
            {
                record.decision.decision = plugness_ir::decision::Level::Deny;
                record.decision.reason = "trail_backend_unavailable".into();
                record.diagnostic = Some("PLG-9005");
                let _ = store.append_masked_event(
                    &self.pinned.identity.domain,
                    &plugness_ir::trail_record::Event {
                        kind: "host_event".into(),
                        time: crate::ipc_runtime::unix_millis().unwrap_or(0),
                        session: Some(self.pinned.identity.session.as_str().into()),
                        task: self.pinned.identity.task.clone(),
                        attempt: None,
                        actor: "plugness".into(),
                        live_revision: 0,
                        payload: serde_json::json!({"event":"decision_withheld","reason":"trail_backend_unavailable"}),
                    },
                );
            }
        }
        result
    }
}
/// The Domain whose `paths` hold the file of a Connector. A Connector outside
/// every Domain's own directories belongs to the whole Project.
fn domain_of(
    document: &serde_json::Value,
    origins: &serde_json::Value,
    connector: &str,
) -> Option<plugness_types::DomainId> {
    let source = origins[format!("Connector/{connector}")]["spec.type"]["source"].as_str()?;
    let project = document["resources"]
        .as_array()?
        .iter()
        .find(|r| r["kind"] == "Project")?;
    project["spec"]["domains"]
        .as_array()?
        .iter()
        .find(|domain| {
            domain["paths"].as_array().is_some_and(|paths| {
                paths.iter().filter_map(serde_json::Value::as_str).any(|path| {
                    source
                        .strip_prefix(path.trim_end_matches('/'))
                        .is_some_and(|rest| rest.starts_with('/'))
                })
            })
        })?["id"]
        .as_str()?
        .parse()
        .ok()
}
#[derive(Debug)]
pub enum LoadError {
    Root,
    Snapshot(snapshot_store::LoadError),
    Configuration(&'static str),
    Domain,
}
impl Pinned {
    pub(crate) fn shared_area(&self) -> Result<Option<crate::shared_area::Area>, &'static str> {
        crate::shared_area::Area::of(
            &self.root,
            &self.identity.domain,
            self.config.blueprint_name(),
            self.config.blueprint(),
        )
    }
    /// Present before the first call, so that a read never depends on which
    /// Agent started first.
    fn shared_directory(&self) -> Result<Option<PathBuf>, &'static str> {
        self.shared_area()?
            .map(|area| area.create().map(|()| area.root()))
            .transpose()
    }
    fn own(&self, shared: Option<&Path>) -> Option<PathBuf> {
        shared?;
        Some(self.shared_area().ok()??.own())
    }
    pub(crate) fn blueprint_name(&self) -> &str {
        self.config.blueprint_name()
    }
    pub(crate) fn delegation_target_in_domain(&self,target:&str)->bool{
        let Ok(document)=crate::session_snapshot::load_session(&self.root,&self.identity.domain,&self.identity.session,&self.digest) else{return false};
        let Some(resource)=document["resources"].as_array().and_then(|resources|resources.iter().find(|r|r["kind"]=="Blueprint"&&r["name"]==target)) else{return false};
        resource["spec"].get("domains").and_then(serde_json::Value::as_array).is_none_or(|domains|domains.iter().any(|domain|domain==self.identity.domain.as_str()))
    }
    /// Only the fixed-template gateway may use this boundary; its transport
    /// enforces its declared target independently of a vendor's native Fence.
    pub(crate) fn connector_projection(
        self,
        host: &str,
        workcell: &Path,
        tool: &str,
    ) -> Result<Admitted, &'static str> {
        let wire = crate::connector_service::wire_name(tool).ok_or("not_in_port")?;
        let (name, operation) = wire.split_once("__").ok_or("not_in_port")?;
        if !self.config.port().contains(tool) {
            return Err("not_in_port");
        }
        let document = crate::session_snapshot::load_session(&self.root,&self.identity.domain,&self.identity.session,&self.digest)?;
        let resource = document["resources"]
            .as_array()
            .and_then(|r| {
                r.iter()
                    .find(|r| r["kind"] == "Connector" && r["name"] == name)
            })
            .ok_or("connector_missing")?;
        let declaration = resource["spec"]["tools"]
            .as_array()
            .and_then(|a| a.iter().find(|t| t["name"] == operation))
            .ok_or("not_in_port")?;
        let kind = if resource["spec"]["type"] == "http" {
            "web"
        } else {
            "other"
        };
        let effect = if declaration["write"] == true {
            "write"
        } else {
            "read"
        };
        let owner = domain_of(&document, &snapshot_store::load_origins(&self.root, &self.digest)?, name);
        let mut admitted = self.service_projection(host, workcell)?;
        let mut source = admitted.manifest.replay_source().clone();
        source["profile"]["tools"] = serde_json::json!([tool]);
        source["tool_metadata"] = serde_json::json!({tool:{"kind":kind,"effect":effect}});
        admitted.manifest =
            Manifest::from_value(&source).map_err(|_| "connector_manifest_invalid")?;
        admitted.manifest.mark_framework_connector(tool);
        if let Some(owner) = owner {
            admitted.manifest.mark_owner(tool, owner);
        }
        Ok(admitted)
    }
    /// One file tool that Core itself executes for a host without it. The
    /// compiled host manifest supplies its metadata and path extractor.
    pub(crate) fn core_file_projection(
        self,
        host: &str,
        workcell: &Path,
        tool: &str,
    ) -> Result<Admitted, &'static str> {
        if !self.config.port().contains(tool) {
            return Err("not_in_port");
        }
        let mut admitted = self.service_projection(host, workcell)?;
        let full = crate::manifest_yaml::decode(match host {
            "claude" => include_bytes!("../../../hosts/claude.yaml"),
            _ => return Err("invalid_host"),
        })
        .map_err(|_| "service_manifest_invalid")?;
        let mut source = admitted.manifest.replay_source().clone();
        source["profile"]["tools"] = serde_json::json!([tool]);
        source["tool_metadata"] = serde_json::json!({tool:full["tool_metadata"][tool]});
        source["input_extractors"] = full["input_extractors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|extractor| extractor["tool"] == tool)
            .cloned()
            .collect();
        admitted.manifest =
            Manifest::from_value(&source).map_err(|_| "service_manifest_invalid")?;
        Ok(admitted)
    }
    /// Only the authenticated service facade may construct this projection.
    /// It authorizes evaluation of core RPCs, never admission of a host tool.
    pub(crate) fn service_projection(
        self,
        host: &str,
        workcell: &Path,
    ) -> Result<Admitted, &'static str> {
        let bytes: &[u8] = match host {
            "claude" => include_bytes!("../../../hosts/claude.yaml"),
            "codex" => include_bytes!("../../../hosts/codex.yaml"),
            _ => return Err("invalid_host"),
        };
        let mut value =
            crate::manifest_yaml::decode(bytes).map_err(|_| "service_manifest_invalid")?;
        value["profile"]["tools"] = serde_json::json!([]);
        value["tool_metadata"] = serde_json::json!({});
        value["input_extractors"] = serde_json::json!([]);
        let manifest = Manifest::from_value(&value).map_err(|_| "service_manifest_invalid")?;
        if !workcell.is_absolute() {
            return Err("service_workspace_invalid");
        }
        let shared = self.shared_directory()?;
        Ok(Admitted {
            input_admission: std::sync::Arc::new(()),
            pinned: self,
            manifest,
            workcell: workcell.to_path_buf(),
            shared,
        })
    }
    /// The driver supplies an actually observed inventory. A successful set
    /// comparison alone does not certify host isolation or issuer authenticity.
    pub fn admit(
        self,
        store: &mut Store,
        manifest: Manifest,
        loaded: &[String],
        clock: i64,
        live_revision: u64,
        workspace: Workspace<'_>,
    ) -> Result<Admitted, AdmissionError> {
        let max = plugness_ir::canonical::MAX_SAFE_INTEGER;
        if !(-max..=max).contains(&clock) || live_revision > max as u64 {
            return Err(AdmissionError::Invalid("invalid_admission_metadata"));
        }
        if !matches!(manifest.profile.host.as_str(), "claude" | "codex") {
            return Err(AdmissionError::Invalid("invalid_host"));
        }
        let check = crate::tool_port_check::check_loaded(
            store,
            &self.identity.domain,
            self.identity.session.as_str(),
            self.config.port(),
            loaded,
            clock,
            live_revision,
        )
        .map_err(AdmissionError::Invalid)?;
        if !check.comparison.ok {
            return Err(AdmissionError::Mismatch(Box::new(check)));
        }
        let directory = |path: &Path| {
            if !path.is_absolute() {
                return Err(AdmissionError::Invalid("workspace_not_absolute"));
            }
            let path = path
                .canonicalize()
                .map_err(|_| AdmissionError::Invalid("workspace_unavailable"))?;
            if !path.is_dir() {
                return Err(AdmissionError::Invalid("workspace_not_directory"));
            }
            Ok(path)
        };
        let workcell = directory(workspace.workcell)?;
        let own = self.shared_directory().map_err(AdmissionError::Invalid)?;
        let shared = workspace.shared.or(own.as_deref()).map(directory).transpose()?;
        Ok(Admitted {
            input_admission: std::sync::Arc::new(()),
            pinned: self,
            manifest,
            workcell,
            shared,
        })
    }
    /// Loads the explicit generation; active.json is never consulted.
    pub fn load(
        root: &Path,
        digest: &Sha256,
        blueprint: &str,
        identity: Identity,
    ) -> Result<Self, LoadError> {
        if identity
            .task
            .as_ref()
            .is_some_and(|task| !crate::brief_runtime::valid_task_id(task))
        {
            return Err(LoadError::Configuration("invalid_task_identity"));
        }
        let root = root.canonicalize().map_err(|_| LoadError::Root)?;
        let document = match crate::session_record::read(&root,&identity.domain,&identity.session){
            Ok(record)=>crate::session_snapshot::load_record(&root,&record,digest).map_err(LoadError::Configuration)?,
            Err(crate::session_record::Error::Missing)=>snapshot_store::load_artifacts(&root,digest).map_err(LoadError::Snapshot)?,
            Err(_)=>return Err(LoadError::Configuration("session_record_invalid")),
        };
        Self::from_document(&root, digest, blueprint, identity, &document)
    }
    /// Internal runtime path uses the already admitted preflight generation.
    /// This also permits a golden session without consulting configuration files.
    pub(crate) fn from_preflight(
        prepared: &crate::session_preflight::Prepared,
        identity: Identity,
    ) -> Result<Self, LoadError> {
        Self::from_document(
            prepared.root(),
            prepared.snapshot(),
            prepared.blueprint().as_str(),
            identity,
            prepared.ir(),
        )
    }
    pub(crate) fn from_document(
        root: &Path,
        digest: &Sha256,
        blueprint: &str,
        identity: Identity,
        document: &serde_json::Value,
    ) -> Result<Self, LoadError> {
        if identity
            .task
            .as_ref()
            .is_some_and(|task| !crate::brief_runtime::valid_task_id(task))
        {
            return Err(LoadError::Configuration("invalid_task_identity"));
        }
        let root = root.canonicalize().map_err(|_| LoadError::Root)?;
        let config = Config::compile(
            document,
            blueprint,
            RoleSession {
                role: identity.role,
                task_bound: identity.task.is_some(),
            },
        )
        .map_err(LoadError::Configuration)?;
        if !config.allows_domain(&identity.domain) {
            return Err(LoadError::Domain);
        }
        Ok(Self {
            root,
            digest: digest.clone(),
            identity,
            config,
            controls: Controls::default(),
            infrastructure: serde_json::json!({"resources":document["resources"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r["kind"] == "Extension" || r["kind"] == "Project")
                .collect::<Vec<_>>()}),
            extension_resources: document["resources"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r["kind"] == "Extension")
                .filter_map(|r| r["name"].as_str().map(|n| (n.to_owned(), r.clone())))
                .collect(),
            extension_runtimes: std::sync::Mutex::new(std::collections::BTreeMap::new()),
        })
    }
    fn origin(&self) -> crate::credential_broker::Origin<'_> {
        crate::credential_broker::Origin {
            root: &self.root,
            document: &self.infrastructure,
        }
    }
    pub fn snapshot_id(&self) -> &Sha256 {
        &self.digest
    }
    /// Historical replay reads verified records only; it never admits a host,
    /// runs an extension, or writes a new decision.
    pub(crate) fn replay(
        &self,
        manifest: &Manifest,
        cwd: &Path,
        workspace: Workspace<'_>,
        shield_flag: bool,
        inspection: &crate::live_inspection::Inspection,
        call: &Call<'_>,
        egress_available: bool,
    ) -> Result<plugness_ir::decision::Outcome, &'static str> {
        let environment = Environment {
            manifest,
            cwd,
            workcell: workspace.workcell,
            shared: workspace.shared,
            own: self.own(workspace.shared),
            shield_flag,
        };
        self.validate(&environment, call)?;
        let context = self.context(shield_flag);
        let prepared = live_preparation::prepare_authenticated(
            &self.root,
            &self.identity.domain,
            &self.identity.session,
            &context.live,
            inspection,
        )
        .map_err(|_| "historical_live_invalid")?;
        let resolved = plugness_ir::live_decision_inputs::resolve(
            &plugness_ir::live_decision_inputs::Context {
                blueprint_name: context.blueprint_name,
                blueprint: context.live.blueprint,
                shields: context.shields,
                effective: &prepared.values,
            },
        )
        .map_err(|_| "historical_live_invalid")?;
        let live = crate::decision_runtime::Live {
            revision: prepared.revision,
            stop: prepared.controls.stop,
            shield_flag,
            web: Some(resolved.web),
            on_flag: resolved.on_flag,
            policy: Some(&prepared.policy),
            delegation: Some(&resolved.delegation),
        };
        Ok(crate::decision_runtime::evaluate_with_egress(
            &self.session(&environment),
            &live,
            call,
            egress_available,
        ))
    }
    pub fn budget(&self) -> Option<&plugness_ir::budget_configuration::BudgetConfig> {
        self.config.budget()
    }
    pub fn turn_configuration(&self) -> &plugness_ir::turn_configuration::TurnConfiguration {
        self.config.turn()
    }
    /// Selected output policy uses a fresh authenticated Live capture at P1.
    pub fn effective_shield_specs(&self) -> Result<Vec<serde_json::Value>, &'static str> {
        let observed = self
            .observe_runtime_p2()
            .map_err(|_| "shield_live_unavailable")?;
        let schema = plugness_ir::schema::resource_schema("Shield").ok_or("shield_schema")?;
        let mut selected = Vec::new();
        for reference in self.config.blueprint()["shield"]
            .as_array()
            .ok_or("shield_refs")?
        {
            let name = reference.as_str().ok_or("shield_refs")?;
            let resource = self
                .config
                .shields()
                .iter()
                .find(|s| s["name"] == name)
                .ok_or("shield_missing")?;
            let prefix = format!("Shield/{name}:");
            let values = observed
                .outcomes()
                .iter()
                .filter_map(|(key, value)| {
                    key.strip_prefix(&prefix)
                        .map(|key| (key.to_owned(), value.value.clone()))
                })
                .collect();
            selected.push(
                schema
                    .apply_live_values(&resource["spec"], &values)
                    .map_err(|_| "shield_live_invalid")?,
            );
        }
        Ok(selected)
    }
    fn shield_extension(
        &self,
        kind: &str,
        request: serde_json::Value,
        clock: i64,
    ) -> Result<serde_json::Value, &'static str> {
        let name = self.config.project()["backends"][kind]["extension"]
            .as_str()
            .ok_or("shield_backend_unavailable")?;
        let resource = self
            .extension_resources
            .get(name)
            .ok_or("extension_not_declared")?;
        let mut declaration = crate::extension_runtime::Declaration::load(&self.root, resource)?;
        if declaration.kind != kind {
            return Err("extension_type");
        }
        let record =
            crate::session_record::read(&self.root, &self.identity.domain, &self.identity.session)
                .map_err(|_| "extension_session_record_invalid")?;
        if record["fingerprint"]["extension_code_hashes"][name] != declaration.hash {
            return Err("extension_fingerprint_mismatch");
        }
        declaration.timeout =
            declaration
                .timeout
                .min(std::time::Duration::from_millis(if kind == "classifier" {
                    500
                } else {
                    10000
                }));
        let timeout = declaration.timeout;
        let mut envelope = serde_json::json!({"protocol":1,"extension":name,"call_id":format!("{}-{kind}-{clock}",self.identity.session.as_str()),"type":kind});
        if kind == "classifier" {
            envelope["text"] = request["text"].clone();
        } else {
            let text = request["target"]["text"]
                .as_str()
                .ok_or("scanner_request")?;
            envelope["kind"] = serde_json::json!("output");
            envelope["content_ref"] = serde_json::json!(format!(
                "data:application/octet-stream;base64,{}",
                plugness_ir::trail_mask::base64_encoding(text)
            ));
        }
        if let Some(result) =
            crate::callback_registry::invoke(&self.root, name, kind, envelope.clone(), timeout)
        {
            return result;
        }
        crate::extension_runtime::Runtime::new(declaration).call(&envelope)
    }
    fn classify_input(
        &self,
        bytes: &[u8],
        clock: i64,
    ) -> std::collections::BTreeMap<String, plugness_ir::input_shield::ClassifierResult> {
        use plugness_ir::input_shield::ClassifierResult;
        let result = self.shield_extension(
            "classifier",
            serde_json::json!({"text":String::from_utf8_lossy(bytes)}),
            clock,
        );
        let score = result
            .ok()
            // IF-EXT-08 returns a map without a configured label selector.
            // Apply the strictest returned score; empty/malformed maps block.
            .and_then(|v| {
                v["scores"]
                    .as_object()
                    .and_then(|m| m.values().filter_map(serde_json::Value::as_i64).max())
            })
            .filter(|n| (0..=1000).contains(n))
            .map_or(ClassifierResult::Error, ClassifierResult::Score);
        self.config
            .shields()
            .iter()
            .filter_map(|s| {
                s["spec"]["input"]
                    .get("classifier")
                    .map(|_| (s["name"].as_str().unwrap_or("").to_owned(), score))
            })
            .collect()
    }
    pub fn scan_output(
        &self,
        output: &serde_json::Value,
        files: &[crate::session_delivery::File],
        secrets: &[Secret],
        clock: i64,
    ) -> Result<Vec<crate::shield_runtime::Finding>, &'static str> {
        let mut specs = self.effective_shield_specs()?;
        let external = specs.iter().any(|s| s["output"]["external"] == true);
        for spec in &mut specs {
            spec["output"]["external"] = serde_json::json!(false);
        }
        let mut findings = crate::shield_runtime::inspect_output(&specs, output, files, secrets)?;
        if external && findings.is_empty() {
            let mut targets = vec![(
                "response".to_owned(),
                serde_json::to_string(output).map_err(|_| "invalid_output")?,
            )];
            for file in files {
                targets.extend(crate::shield_runtime::external_texts(file)?);
            }
            for (location, text) in targets {
                let response=self.shield_extension("scanner",serde_json::json!({"domain":self.identity.domain.as_str(),"target":{"kind":"text","text":text},"context":{"secret_names":secrets.iter().map(|s|&s.name).collect::<Vec<_>>()}}),clock)?;
                crate::extension_runtime::validate_response("scanner", &response)?;
                for finding in response["findings"].as_array().ok_or("scanner_response")? {
                    let rule = finding["rule"]
                        .as_str()
                        .filter(|s| {
                            s.len() <= 128
                                && s.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
                        })
                        .ok_or("scanner_response")?;
                    findings.push(crate::shield_runtime::Finding {
                        rule: format!("external:{rule}"),
                        location: location.clone(),
                        secret_name: None,
                    });
                }
            }
        }
        Ok(findings)
    }
    /// Authenticated caller supplies the source identity; the body is released
    /// only after all Shield audit writes succeed.
    #[allow(clippy::too_many_arguments)] // Explicit source, clock and secret provenance.
    pub fn inspect_external_input(
        &self,
        store: &mut Store,
        bytes: &[u8],
        source: plugness_ir::input_shield::Source<'_>,
        reference: &str,
        mime: &str,
        clock: i64,
        secrets: &[Secret],
    ) -> Result<crate::shield_runtime::InputResult, &'static str> {
        let observed = self
            .observe_runtime_p2()
            .map_err(|_| "shield_live_unavailable")?;
        let shields = self.config.input_shields(&observed)?;
        let classifiers = self.classify_input(bytes, clock);
        let mut result = crate::shield_runtime::inspect_input(
            &shields,
            bytes,
            source,
            reference,
            mime,
            &classifiers,
            |payload| {
                store
                    .append_event_with_secrets(
                        &self.identity.domain,
                        plugness_ir::trail_record::Event {
                            kind: "shield".into(),
                            time: clock,
                            session: Some(self.identity.session.as_str().into()),
                            task: self.identity.task.clone(),
                            attempt: None,
                            actor: "plugness".into(),
                            live_revision: observed.revision(),
                            payload,
                        },
                        secrets,
                        PayloadStorage::Full,
                    )
                    .map_err(|_| "shield_audit_failed")?;
                Ok(())
            },
        )?;
        if self.config.blueprint()["secrets"]
            .as_object()
            .is_some_and(|m| !m.is_empty())
        {
            let record = crate::session_record::read(
                &self.root,
                &self.identity.domain,
                &self.identity.session,
            )
            .map_err(|_| "secret_session_invalid")?;
            let workcell = Path::new(
                record["workcell"]["path"]
                    .as_str()
                    .ok_or("secret_workcell_invalid")?,
            );
            let mut broker = crate::credential_broker::from_snapshot(
                self.origin(),
                self.config.project(),
                self.config.blueprint(),
                workcell,
                Some(&self.root),
            )?;
            let credentials = broker.inventory()?;
            let masked = credentials.mask(&serde_json::json!(result.delivery))?;
            result.delivery = masked.as_str().ok_or("mask_failed")?.to_owned();
        }
        result.delivery =
            plugness_ir::trail_mask::mask(&serde_json::json!(result.delivery), secrets)?
                .as_str()
                .ok_or("mask_failed")?
                .to_owned();
        store.connection.execute("INSERT INTO input_shield_state(domain,session,flagged) VALUES(?1,?2,?3) ON CONFLICT(domain,session) DO UPDATE SET flagged=CASE WHEN ?4 THEN excluded.flagged ELSE max(flagged,excluded.flagged) END",rusqlite::params![self.identity.domain.as_str(),self.identity.session.as_str(),result.flagged||result.blocked,matches!(source,plugness_ir::input_shield::Source::User)]).map_err(|_|"shield_state_unavailable")?;
        Ok(result)
    }
    /// Inspect assembled input and commit its audit before any possible delivery.
    /// Caller still owns host application, progress gates and classifier provenance.
    pub fn check_turn_input(
        &self,
        store: &mut Store,
        owner: &BudgetGateOwner<'_>,
        user_input: &str,
        classifiers: &std::collections::BTreeMap<
            String,
            plugness_ir::input_shield::ClassifierResult,
        >,
        secrets: &[Secret],
    ) -> Result<
        (
            plugness_ir::turn_shield::CheckedInput,
            crate::input_gate_store::InputGateResult,
        ),
        InputGateError,
    > {
        self.check_input(store, owner, user_input, classifiers, secrets, false)
    }
    fn check_input(
        &self,
        store: &mut Store,
        owner: &BudgetGateOwner<'_>,
        user_input: &str,
        classifiers: &std::collections::BTreeMap<
            String,
            plugness_ir::input_shield::ClassifierResult,
        >,
        secrets: &[Secret],
        reinjection: bool,
    ) -> Result<
        (
            plugness_ir::turn_shield::CheckedInput,
            crate::input_gate_store::InputGateResult,
        ),
        InputGateError,
    > {
        let observed = self
            .observe_runtime_p2()
            .map_err(InputGateError::Observation)?;
        if observed.controls().stop || (!reinjection && observed.controls().pause) {
            return Err(InputGateError::Configuration("turn_control_blocked"));
        }
        let task = self
            .identity
            .task
            .as_deref()
            .ok_or(InputGateError::Configuration("task_required"))?;
        let timeout_key = format!(
            "Project/{}:spec.approvals.timeout",
            self.config.project_name()
        );
        let timeout = observed
            .outcomes()
            .get(&timeout_key)
            .map(|o| &o.value)
            .unwrap_or(&self.config.project()["approvals"]["timeout"])
            .as_str()
            .ok_or(InputGateError::Configuration("invalid_approval_timeout"))?
            .parse::<plugness_types::Duration>()
            .map_err(|_| InputGateError::Configuration("invalid_approval_timeout"))?;
        let retention = plugness_ir::retention_policy::Policy::from_spec(self.config.project())
            .map_err(InputGateError::Configuration)?;
        let runtime_classifiers;
        let classifiers = if self.config.project()["backends"]["classifier"]
            .get("extension")
            .is_some()
        {
            let rendered = plugness_ir::turn_input::from_controls(
                user_input,
                observed.revision(),
                observed.controls(),
            )
            .map_err(|_| InputGateError::Configuration("turn_input"))?;
            runtime_classifiers = self.classify_input(rendered.input().as_bytes(), owner.clock);
            &runtime_classifiers
        } else {
            classifiers
        };
        let input = plugness_ir::turn_shield::CheckedInput::prepare(
            &self.config,
            &observed,
            user_input,
            classifiers,
        )
        .map_err(InputGateError::Check)?;
        let result = store
            .apply_input_gate(
                &self.identity.domain,
                &crate::input_gate_store::InputGate {
                    task_id: task,
                    attempt_id: owner.attempt_id,
                    expected_session_id: self.identity.session.as_str(),
                    lease_owner: owner.lease_owner,
                    expected_epoch: owner.expected_epoch,
                    clock: owner.clock,
                    waiting_timeout_ms: timeout.as_millis(),
                    payload_mode: retention.payload,
                    input: &input,
                },
                secrets,
            )
            .map_err(InputGateError::Store)?;
        Ok((input, result))
    }
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }
    pub fn observe_runtime_p2(
        &self,
    ) -> Result<plugness_ir::runtime_p2::ObservedP2, TurnConfigurationError> {
        let prepared = live_preparation::read(
            &self.root,
            &self.identity.domain,
            &self.identity.session,
            &self.context(false).live,
        )
        .map_err(TurnConfigurationError::Live)?;
        plugness_ir::runtime_p2::ObservedP2::capture_authorized(
            self.config.catalog(),
            prepared.revision,
            &prepared.values,
            &prepared.controls,
            &prepared.approved_keys,
        )
        .map_err(TurnConfigurationError::P2)
    }
    /// Whether the Agent repeated one call as often as its Check permits.
    pub(crate) fn repeats(
        &self,
        tracker: &plugness_ir::no_progress::Tracker,
    ) -> Result<bool, &'static str> {
        if tracker.same_call_count() < 2 || self.config.turn().no_progress().is_none() {
            return Ok(false);
        }
        let current = self.observe_runtime_p2().map_err(|_| "live_read_failed")?;
        let effective = self
            .config
            .turn()
            .effective_authorized(current.outcomes(), current.approved_keys())?;
        Ok(effective
            .no_progress()
            .is_some_and(|limits| tracker.check(limits).same_call))
    }
    /// Read current Live and recorded task evidence to compute a pure plan.
    /// Separate read snapshots are not a dispatch transaction or host ACK.
    pub fn plan_turn(
        &self,
        store: &mut Store,
        request: &TurnPlanning<'_>,
    ) -> Result<
        (
            plugness_ir::turn_plan::TurnPlan,
            plugness_ir::runtime_p2::ObservedP2,
        ),
        TurnConfigurationError,
    > {
        let current = self.observe_runtime_p2()?;
        let turns = self.recorded_turn_count(store, request.clock)?.started();
        let settings = self
            .config
            .turn()
            .effective_authorized(current.outcomes(), current.approved_keys())
            .map_err(TurnConfigurationError::Projection)?;
        let early = plugness_ir::turn_gates::evaluate(&plugness_ir::turn_gates::Inputs {
            controls: current.controls(),
            turns_started: turns,
            start_max_turns: self.config.turn().max_turns(),
            live_max_turns: Some(settings.max_turns()),
            budget: None,
            budget_exhaustion: plugness_ir::budget_configuration::OnExhausted::Waiting,
            no_progress: None,
        })
        .map_err(|e| TurnConfigurationError::Plan(plugness_ir::turn_plan::Error::Gates(e)))?;
        let costs = if early.proceed() && self.budget().is_some() {
            let task = self
                .identity
                .task
                .as_deref()
                .ok_or(TurnConfigurationError::TaskRequired)?;
            let totals = store
                .usage_totals(
                    &self.identity.domain,
                    task,
                    self.identity.session.as_str(),
                    request.clock,
                )
                .map_err(TurnConfigurationError::Usage)?;
            Some(plugness_ir::turn_plan::Costs {
                session: totals.session.micro_usd,
                task: totals.task.micro_usd,
                domain: totals.domain.micro_usd,
                day: totals.day.micro_usd,
            })
        } else {
            None
        };
        let plan = plugness_ir::turn_plan::plan_turn(&plugness_ir::turn_plan::Inputs {
            snapshot: &self.config,
            last_applied: request.last_applied,
            current: &current,
            strategies: request.strategies,
            user_input: request.user_input,
            turns_started: turns,
            costs,
            no_progress: request.no_progress,
        })
        .map_err(TurnConfigurationError::Plan)?;
        Ok((plan, current))
    }
    /// Recorded task-global starts across attempts, not a host dispatch grant.
    pub fn recorded_turn_count(
        &self,
        store: &mut Store,
        clock: i64,
    ) -> Result<crate::turn_count_store::TurnCount, TurnConfigurationError> {
        let task = self
            .identity
            .task
            .as_deref()
            .ok_or(TurnConfigurationError::TaskRequired)?;
        store
            .task_turn_count(&self.identity.domain, task, clock)
            .map_err(TurnConfigurationError::Count)
    }
    /// Resolve Class and Check from the explicit pin and one captured Live view.
    /// Stop/pause are returned for ordered gate evaluation rather than hidden.
    pub fn read_turn_configuration(&self) -> Result<TurnConfigurationView, TurnConfigurationError> {
        let prepared = live_preparation::read(
            &self.root,
            &self.identity.domain,
            &self.identity.session,
            &self.context(false).live,
        )
        .map_err(TurnConfigurationError::Live)?;
        let configuration = self
            .config
            .turn()
            .effective_authorized(&prepared.values, &prepared.approved_keys)
            .map_err(TurnConfigurationError::Projection)?;
        Ok(TurnConfigurationView {
            revision: prepared.revision,
            controls: prepared.controls,
            configuration,
        })
    }
    /// Compare recorded costs with this pin's prepared Live limits. File-backed
    /// Live capture and the SQLite snapshot are separate observations; neither
    /// reserves headroom. The driver must revalidate at actual admission.
    pub fn observe_budget(
        &self,
        store: &mut Store,
        clock: i64,
    ) -> Result<BudgetObservation, BudgetError> {
        use plugness_ir::budget::{self, Balance, FourScopes};
        let budget = self.budget().ok_or(BudgetError::Disabled)?;
        let task = self
            .identity
            .task
            .as_deref()
            .ok_or(BudgetError::TaskRequired)?;
        let prepared = live_preparation::read(
            &self.root,
            &self.identity.domain,
            &self.identity.session,
            &self.context(false).live,
        )
        .map_err(BudgetError::Live)?;
        if prepared.controls.stop {
            return Err(BudgetError::Stopped);
        }
        if prepared.controls.pause {
            return Err(BudgetError::Paused);
        }
        let mut effective = budget
            .effective_limits_authorized(
                &prepared.values,
                self.config.project_budget_limits(),
                &prepared.approved_keys,
            )
            .map_err(BudgetError::Projection)?;
        effective.limits = crate::multiagent::authority::assigned_limits(
            store,
            &self.identity.domain,
            task,
            effective.limits,
        )
        .map_err(|_| BudgetError::Projection("assignment_budget_invalid"))?;
        let totals = store
            .usage_totals(
                &self.identity.domain,
                task,
                self.identity.session.as_str(),
                clock,
            )
            .map_err(BudgetError::Totals)?;
        let limits = effective.limits;
        for (scope, limit, used) in [
            ("session", limits.session, totals.session.micro_usd),
            ("task", limits.task, totals.task.micro_usd),
            ("domain", limits.domain, totals.domain.micro_usd),
            ("day", limits.day, totals.day.micro_usd),
        ] {
            if let Some(limit) = limit.filter(|n| *n > 0) {
                let ratio =
                    (u128::from(used) * 1000 / u128::from(limit)).min(i64::MAX as u128) as i64;
                crate::watch::observe(
                    &self.root,
                    "plugness.budget.used_ratio",
                    ratio,
                    &self.identity.domain,
                    self.config.blueprint_name(),
                    self.identity.session.as_str(),
                    clock,
                    &[("scope", scope)],
                );
            }
        }
        let check = budget::check(&FourScopes {
            session: Balance {
                limit: limits.session,
                used: totals.session.micro_usd,
            },
            task: Balance {
                limit: limits.task,
                used: totals.task.micro_usd,
            },
            domain: Balance {
                limit: limits.domain,
                used: totals.domain.micro_usd,
            },
            day: Balance {
                limit: limits.day,
                used: totals.day.micro_usd,
            },
        })
        .map_err(BudgetError::Arithmetic)?;
        Ok(BudgetObservation {
            revision: prepared.revision,
            limits,
            totals,
            check,
            approval_pending: effective.approval_pending,
        })
    }
    /// Persist exhaustion using freshly projected limits and a writer-transaction
    /// usage check. A non-exhausted result is not permission to start a turn:
    /// other gates and Live changes still require the driver's admission path.
    pub fn apply_budget_gate(
        &self,
        store: &mut Store,
        owner: &BudgetGateOwner<'_>,
        secrets: &[Secret],
    ) -> Result<crate::budget_gate_store::GateResult, BudgetError> {
        let budget = self.budget().ok_or(BudgetError::Disabled)?;
        let task = self
            .identity
            .task
            .as_deref()
            .ok_or(BudgetError::TaskRequired)?;
        let prepared = live_preparation::read(
            &self.root,
            &self.identity.domain,
            &self.identity.session,
            &self.context(false).live,
        )
        .map_err(BudgetError::Live)?;
        if prepared.controls.stop {
            return Err(BudgetError::Stopped);
        }
        if prepared.controls.pause {
            return Err(BudgetError::Paused);
        }
        let mut effective = budget
            .effective_limits_authorized(
                &prepared.values,
                self.config.project_budget_limits(),
                &prepared.approved_keys,
            )
            .map_err(BudgetError::Projection)?;
        effective.limits = crate::multiagent::authority::assigned_limits(
            store,
            &self.identity.domain,
            task,
            effective.limits,
        )
        .map_err(|_| BudgetError::Projection("assignment_budget_invalid"))?;
        store
            .apply_budget_gate(
                &self.identity.domain,
                &crate::budget_gate_store::BudgetGate {
                    task_id: task,
                    attempt_id: owner.attempt_id,
                    expected_session_id: self.identity.session.as_str(),
                    lease_owner: owner.lease_owner,
                    expected_epoch: owner.expected_epoch,
                    clock: owner.clock,
                    applied_rev: prepared.revision,
                    limits: effective.limits,
                    on_exhausted: budget.on_exhausted(),
                    waiting_timeout_ms: budget.waiting_timeout_ms(),
                },
                secrets,
            )
            .map_err(BudgetError::Gate)
    }
    /// Couple the Budget persistence check and accounting start. Other progress
    /// gates and the actual host dispatch remain the trusted driver's job.
    pub fn begin_budget_turn(
        &self,
        store: &mut Store,
        owner: &BudgetGateOwner<'_>,
        turn: &BudgetTurn<'_>,
        secrets: &[Secret],
    ) -> Result<crate::usage_store::BeginBudgetTurn, BudgetError> {
        if owner.attempt_id != turn.attempt_id || owner.clock != turn.clock {
            return Err(BudgetError::Usage(
                crate::usage_store::Error::BindingMismatch,
            ));
        }
        let budget = self.budget().ok_or(BudgetError::Disabled)?;
        let task = self
            .identity
            .task
            .as_deref()
            .ok_or(BudgetError::TaskRequired)?;
        let prepared = live_preparation::read(
            &self.root,
            &self.identity.domain,
            &self.identity.session,
            &self.context(false).live,
        )
        .map_err(BudgetError::Live)?;
        if prepared.controls.stop {
            return Err(BudgetError::Stopped);
        }
        if prepared.controls.pause {
            return Err(BudgetError::Paused);
        }
        let mut effective = budget
            .effective_limits_authorized(
                &prepared.values,
                self.config.project_budget_limits(),
                &prepared.approved_keys,
            )
            .map_err(BudgetError::Projection)?;
        effective.limits = crate::multiagent::authority::assigned_limits(
            store,
            &self.identity.domain,
            task,
            effective.limits,
        )
        .map_err(|_| BudgetError::Projection("assignment_budget_invalid"))?;
        store
            .begin_budget_turn(
                &self.identity.domain,
                &crate::budget_gate_store::BudgetGate {
                    task_id: task,
                    attempt_id: owner.attempt_id,
                    expected_session_id: self.identity.session.as_str(),
                    lease_owner: owner.lease_owner,
                    expected_epoch: owner.expected_epoch,
                    clock: owner.clock,
                    applied_rev: prepared.revision,
                    limits: effective.limits,
                    on_exhausted: budget.on_exhausted(),
                    waiting_timeout_ms: budget.waiting_timeout_ms(),
                },
                &crate::usage_store::StartUsage {
                    task_id: task,
                    attempt_id: turn.attempt_id,
                    expected_session_id: self.identity.session.as_str(),
                    turn_no: turn.turn_no,
                    clock: turn.clock,
                    model: turn.model,
                    price_table_version: budget.pricing_version(),
                    pricing: budget.pricing(),
                    input_bytes: turn.input_bytes,
                    applied_rev: prepared.revision,
                },
                secrets,
            )
            .map_err(BudgetError::Usage)
    }
    /// Bind accounting to this explicit snapshot and identity. This does not
    /// authenticate host usage or authorize a turn/claim: Budget headroom and
    /// all other admission gates must still be checked by the session driver.
    pub fn start_budget_usage(
        &self,
        store: &mut Store,
        turn: &BudgetTurn<'_>,
        secrets: &[Secret],
    ) -> Result<crate::usage_store::PendingUsage, BudgetError> {
        let budget = self.budget().ok_or(BudgetError::Disabled)?;
        let task = self
            .identity
            .task
            .as_deref()
            .ok_or(BudgetError::TaskRequired)?;
        let prepared = live_preparation::read(
            &self.root,
            &self.identity.domain,
            &self.identity.session,
            &self.context(false).live,
        )
        .map_err(BudgetError::Live)?;
        if prepared.controls.stop {
            return Err(BudgetError::Stopped);
        }
        if prepared.controls.pause {
            return Err(BudgetError::Paused);
        }
        store
            .start_usage(
                &self.identity.domain,
                &crate::usage_store::StartUsage {
                    task_id: task,
                    attempt_id: turn.attempt_id,
                    expected_session_id: self.identity.session.as_str(),
                    turn_no: turn.turn_no,
                    clock: turn.clock,
                    model: turn.model,
                    price_table_version: budget.pricing_version(),
                    pricing: budget.pricing(),
                    input_bytes: turn.input_bytes,
                    applied_rev: prepared.revision,
                },
                secrets,
            )
            .map_err(BudgetError::Usage)
    }
    fn validate(&self, environment: &Environment<'_>, call: &Call<'_>) -> Result<(), &'static str> {
        if call.context.snapshot_id != self.digest {
            return Err("snapshot_mismatch");
        }
        if call.context.session != self.identity.session.as_str()
            || call.context.domain != self.identity.domain
        {
            return Err("session_mismatch");
        }
        let role = match self.identity.role {
            Role::Main => "main",
            Role::Sub => "sub",
        };
        if call.context.role != role || call.context.task != self.identity.task {
            return Err("role_task_mismatch");
        }
        if call.context.host != environment.manifest.profile.host {
            return Err("host_mismatch");
        }
        Ok(())
    }
    fn session<'a>(&'a self, environment: &'a Environment<'a>) -> Session<'a> {
        Session {
            domain: &self.identity.domain,
            port: self.config.port(),
            fence: self.config.fence(),
            policy: self.config.policy(),
            delegation: self.config.delegation(),
            manifest: environment.manifest,
            roots: Roots {
                project: &self.root,
                cwd: environment.cwd,
                workcell: environment.workcell,
                shared: environment.shared,
                own: environment.own.as_deref(),
            },
            web: self.config.web(),
            on_flag: self.config.on_flag(),
        }
    }
    fn context(&self, shield_flag: bool) -> decision_entry::Context<'_> {
        decision_entry::Context {
            session_id: &self.identity.session,
            blueprint_name: self.config.blueprint_name(),
            live: live_preparation::Context {
                catalog: self.config.catalog(),
                project: self.config.project(),
                blueprint: self.config.blueprint(),
                policies: self.config.policies(),
                start_controls: &self.controls,
            },
            shields: self.config.shields(),
            shield_flag,
        }
    }
    /// Binding errors return no decision/permission and precede Live reads.
    fn evaluate(
        &self,
        environment: &Environment<'_>,
        call: &Call<'_>,
    ) -> Result<decision_entry::Evaluation, &'static str> {
        self.validate(environment, call)?;
        Ok(decision_entry::evaluate(
            &self.session(environment),
            &self.context(environment.shield_flag),
            call,
        ))
    }
    fn record(
        &self,
        store: &mut Store,
        environment: &Environment<'_>,
        call: &Call<'_>,
        secrets: &[Secret],
        mode: PayloadStorage,
    ) -> Result<decision_entry::Recorded, &'static str> {
        self.validate(environment, call)?;
        Ok(decision_entry::record(
            store,
            &self.session(environment),
            &self.context(environment.shield_flag),
            call,
            secrets,
            mode,
        ))
    }
}
