//! Single-owner, commit-before-response approval transport.
use crate::{
    approval_store::{self, CreateAsk},
    codex_approval_decision::Scope,
    codex_handshake,
    codex_process::{self, ConnectionId, Process},
    decision_entry::Recorded,
    decision_runtime::{Call, RecordedOutcome},
    pinned_decision::{Admitted, BudgetGateOwner, CommittedInput, HostEnvironment},
    sqlite_store::Store,
    trail_store::PayloadStorage,
};
use plugness_ir::{
    approval::{ApprovalId, Status as ApprovalStatus},
    canonical,
    codex_approval::{Parsed, Reply},
    codex_approval_pending::Ledger,
    codex_connection::Connection,
    codex_turn_events,
    codex_turn_state::Tracker,
    codex_wire::{Id, Message, RpcError},
    decision::Level,
    runtime_p2::{Method, ObservedP2},
    trail_mask::Secret,
};
use plugness_types::{DomainId, Name, Sha256};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct Error {
    pub cause: &'static str,
    pub transport: Option<Box<codex_process::Error>>,
    pub cleanup: Option<Box<codex_process::Error>>,
    pub approval: Option<Box<approval_store::Error>>,
}
struct Wait {
    approval_id: ApprovalId,
    subject: Sha256,
    domain: DomainId,
    requested: i64,
    started: Instant,
    deadline: Instant,
    basis: Value,
}
impl Wait {
    fn clock(&self) -> i64 {
        self.requested
            .saturating_add(self.started.elapsed().as_millis().min(i64::MAX as u128) as i64)
            .min(canonical::MAX_SAFE_INTEGER)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Sent {
        decision: Level,
        seq: Option<u64>,
    },
    AwaitApproval,
    NeedsExtensions,
    RecoveryRequired,
    Resolved {
        decision: Level,
        approval_id: String,
        approval_audit_seq: u64,
        recheck_seq: Option<u64>,
    },
}
/// Owns its process for its entire lifetime: no process extraction/replacement,
/// raw send API, external decision receipt, or ledger reset is exposed.
pub struct Owner<'a> {
    process: Process,
    connection: Connection,
    scope: OwnedScope<'a>,
    session_mode: bool,
    turn_input: Option<CommittedInput>,
    turn_shield_flag: bool,
    thread_request: Option<ThreadRequest>,
    pending_baseline: Option<(ObservedP2, Method)>,
    applied_baseline: Option<ObservedP2>,
    baseline_audit_seq: Option<u64>,
    turn_request: Option<Id>,
    steer_request: Option<Id>,
    tracker: Option<Tracker>,
    pending: Ledger,
    awaiting_human: BTreeMap<Id, Wait>,
    dynamic_definitions: Option<Value>,
    dynamic_guard: Option<crate::codex_dynamic_call::Guard>,
    dynamic_turn: Option<String>,
    dynamic_pending: BTreeMap<Id, PendingDynamic>,
}
struct PendingDynamic {
    call: crate::codex_dynamic_call::Call,
    taken: bool,
}
enum Admission<'a> {
    Borrowed(&'a Admitted),
    Owned(std::sync::Arc<Admitted>),
}
impl std::ops::Deref for Admission<'_> {
    type Target = Admitted;
    fn deref(&self) -> &Admitted {
        match self {
            Self::Borrowed(a) => a,
            Self::Owned(a) => a,
        }
    }
}
struct OwnedScope<'a> {
    admitted: Admission<'a>,
    tool: String,
    thread: Option<String>,
    turn: Option<String>,
}
impl OwnedScope<'_> {
    fn record(
        &self,
        request: &Parsed,
        store: &mut Store,
        environment: &HostEnvironment<'_>,
        call: &Call<'_>,
        secrets: &[Secret],
        mode: PayloadStorage,
    ) -> Result<Recorded, &'static str> {
        Scope {
            admitted: &self.admitted,
            tool: &self.tool,
            thread: self.thread.as_deref().ok_or("unbound_thread")?,
            turn: self.turn.as_deref().ok_or("unbound_turn")?,
        }
        .record(request, store, environment, call, secrets, mode)
    }
}
struct ThreadRequest {
    id: Id,
    expected: Option<String>,
    cwd: String,
    model: String,
    approval_policy: &'static str,
    baseline: ObservedP2,
    method: Method,
}
fn bounded_text(text: &str, max: usize) -> bool {
    !text.is_empty() && text.len() <= max && !text.chars().any(char::is_control)
}
pub(crate) fn same_thread_directory(observed:&Value,requested:&str)->bool {
    let Some(observed)=observed.as_str() else {return false;};
    if observed==requested {return true;}
    // Current Windows Codex returns a normal drive path for a verbatim cwd.
    // Accept aliases only after binding both existing directories safely.
    let Ok(left)=plugness_platform::DirectoryBinding::open(std::path::Path::new(observed)) else {return false;};
    let Ok(right)=plugness_platform::DirectoryBinding::open(std::path::Path::new(requested)) else {return false;};
    left.path()==right.path()
}
fn validate_thread_response(
    value: &Value,
    request: &ThreadRequest,
) -> Result<String, &'static str> {
    let thread = &value["thread"];
    let id = thread["id"]
        .as_str()
        .filter(|s| bounded_text(s, 4096))
        .ok_or("thread_identity")?;
    if request
        .expected
        .as_deref()
        .is_some_and(|expected| expected != id)
    {
        return Err("thread_identity");
    }
    if value["approvalPolicy"] != request.approval_policy
        || value["approvalsReviewer"] != "user"
        || !same_thread_directory(&value["cwd"],&request.cwd)
        || value["model"] != request.model
        || value["sandbox"]["type"] != "readOnly"
        || value["sandbox"]
            .get("networkAccess")
            .is_some_and(|v| v.as_bool() != Some(false))
        || !value["modelProvider"]
            .as_str()
            .is_some_and(|s| bounded_text(s, 4096))
    {
        return Err("thread_profile_mismatch");
    }
    if !same_thread_directory(&thread["cwd"],&request.cwd)
        || thread["modelProvider"] != value["modelProvider"]
        || !thread["cliVersion"]
            .as_str()
            .is_some_and(|s| bounded_text(s, 4096))
        || thread["createdAt"].as_i64().is_none_or(|n| n < 0)
        || thread["updatedAt"].as_i64().is_none_or(|n| n < 0)
        || !thread["ephemeral"].is_boolean()
        || !thread["preview"].is_string()
        || !(thread["source"].is_string() || thread["source"].is_object())
    {
        return Err("thread_response_shape");
    }
    let turns = thread["turns"]
        .as_array()
        .ok_or("thread_reconciliation_required")?;
    if thread["status"]["type"] != "idle"
        || turns.len() > plugness_ir::codex_turn_state::MAX_TURNS
        || (request.expected.is_none() && !turns.is_empty())
    {
        return Err("thread_reconciliation_required");
    }
    let mut ids = std::collections::BTreeSet::new();
    for turn in turns {
        let id = turn["id"]
            .as_str()
            .filter(|s| bounded_text(s, 4096))
            .ok_or("thread_history_identity")?;
        if !ids.insert(id)
            || !matches!(
                turn["status"].as_str(),
                Some("completed" | "interrupted" | "failed")
            )
            || !turn["items"].is_array()
        {
            return Err("thread_reconciliation_required");
        }
    }
    Ok(id.into())
}
impl<'a> Owner<'a> {
    /// Transfer the initialized transport once, after actual inventory admission.
    pub(crate) fn adopt_initialized(
        process: Process,
        connection: Connection,
        admitted: std::sync::Arc<Admitted>,
        tool: String,
    ) -> Result<Owner<'static>, Error> {
        if admitted.manifest().profile.host != "codex"
            || !admitted.manifest().profile.tools.contains(&tool)
            || connection.state() != plugness_ir::codex_connection::State::Ready
        {
            return Err(Error {
                cause: "invalid_session_admission",
                transport: None,
                cleanup: None,
                approval: None,
            });
        }
        Ok(Owner {
            process,
            connection,
            scope: OwnedScope {
                admitted: Admission::Owned(admitted),
                tool,
                thread: None,
                turn: None,
            },
            session_mode: true,
            turn_input: None,
            turn_shield_flag: false,
            thread_request: None,
            pending_baseline: None,
            applied_baseline: None,
            baseline_audit_seq: None,
            turn_request: None,
            steer_request: None,
            tracker: None,
            pending: Ledger::new(),
            awaiting_human: BTreeMap::new(),
            dynamic_definitions: None,
            dynamic_guard: None,
            dynamic_turn: None,
            dynamic_pending: BTreeMap::new(),
        })
    }
    /// Opt in only after actual inventory admission and experimental handshake.
    /// The definitions are Core-owned and intersect the admitted Tool Port.
    pub(crate) fn enable_dynamic_tools(&mut self, definitions: &Value) -> Result<(), Error> {
        if !self.session_mode || self.scope.thread.is_some() || self.thread_request.is_some()
            || self.dynamic_definitions.is_some() {
            return Err(self.fail("dynamic_configuration_state", None));
        }
        let Some(all) = definitions.as_array() else { return Err(self.fail("dynamic_tool_definitions", None)); };
        let mut names = std::collections::BTreeSet::new();
        let mut offered = Vec::new();
        for definition in all {
            let Some(name) = definition["name"].as_str().filter(|name| names.insert(*name)) else {
                return Err(self.fail("dynamic_tool_definitions", None));
            };
            if self.scope.admitted.offered(name).is_some() { offered.push(definition.clone()); }
        }
        if offered.is_empty() { return Err(self.fail("dynamic_tools_not_admitted", None)); }
        self.dynamic_definitions = Some(Value::Array(offered));
        Ok(())
    }
    pub(crate) fn take_dynamic_call(&mut self, id: &Id) -> Result<crate::codex_dynamic_call::Call, Error> {
        let Some(pending) = self.dynamic_pending.get_mut(id) else {
            return Err(self.fail("dynamic_call_not_pending", None));
        };
        if pending.taken { return Err(self.fail("dynamic_call_already_taken", None)); }
        pending.taken = true;
        Ok(pending.call.clone())
    }
    /// The Core runtime calls this after its Policy/Fence audit and execution.
    /// No raw response sender or unregistered completion is exposed.
    pub(crate) fn complete_dynamic_call(&mut self, id: &Id, result: Result<Value, &'static str>) -> Result<(), Error> {
        let Some(pending) = self.dynamic_pending.remove(id) else {
            return Err(self.fail("dynamic_call_not_pending", None));
        };
        if !pending.taken { return Err(self.fail("dynamic_call_not_taken", None)); }
        let value = dynamic_response(&pending.call, result)
            .map_err(|reason| self.fail(reason, None))?;
        let response = Message::Response { id: id.clone(), result: Ok(value), extra: Default::default() };
        self.process.send(&response).map_err(|error| self.fail("dynamic_reply_transport", Some(error)))
    }
    pub(crate) fn start_committed_turn(
        &mut self,
        input: CommittedInput,
        store: &Store,
        model: &str,
        effort: Option<&str>,
    ) -> Result<Id, Error> {
        let current = self
            .scope
            .admitted
            .pinned()
            .read_turn_configuration()
            .map_err(|_| self.fail("live_read_failed", None))?;
        if current.configuration().model() != model || current.configuration().effort() != effort {
            return Err(self.fail("turn_options_mismatch", None));
        }
        self.send_turn_input(input, store, Some((model, effort)))
    }
    pub(crate) fn steer_committed_input(
        &mut self,
        input: CommittedInput,
        store: &Store,
    ) -> Result<Id, Error> {
        self.scope
            .admitted
            .validate_committed_input(&input, store)
            .map_err(|cause| self.fail(cause, None))?;
        if input.blocked()
            || self.steer_request.is_some()
            || self.tracker.as_ref().is_none_or(|t| !t.can_steer())
        {
            return Err(self.fail("invalid_turn_steer", None));
        }
        let turn = self
            .tracker
            .as_ref()
            .and_then(|t| t.turn())
            .map(|t| t.id.clone())
            .ok_or_else(|| self.fail("missing_turn", None))?;
        let message=self.connection.request("turn/steer",Some(json!({"threadId":self.scope.thread,"expectedTurnId":turn,"input":[{"type":"text","text":input.input(),"text_elements":[]}]}))).map_err(|_|self.fail("protocol",None))?;
        let Message::Request { id, .. } = &message else {
            unreachable!()
        };
        let id = id.clone();
        self.steer_request = Some(id.clone());
        self.turn_shield_flag |= input.flagged();
        self.process
            .send(&message)
            .map_err(|e| self.fail("transport", Some(e)))?;
        Ok(id)
    }
    pub(crate) fn matches_event_context(&self, context: &crate::decision_record::Context) -> bool {
        self.scope.admitted.matches_event_context(context) && context.tool == self.scope.tool
    }
    pub fn start(
        mut process: Process,
        scope: Scope<'a>,
        client_name: &str,
        client_version: &str,
        timeout: Duration,
    ) -> Result<(Self, codex_handshake::Initialized), codex_handshake::Error> {
        let mut connection = Connection::new();
        let initialized = codex_handshake::initialize(
            &mut process,
            &mut connection,
            client_name,
            client_version,
            timeout,
        )?;
        Ok((
            Self {
                process,
                connection,
                scope: OwnedScope {
                    admitted: Admission::Borrowed(scope.admitted),
                    tool: scope.tool.into(),
                    thread: Some(scope.thread.into()),
                    turn: Some(scope.turn.into()),
                },
                session_mode: false,
                turn_input: None,
                turn_shield_flag: false,
                thread_request: None,
                pending_baseline: None,
                applied_baseline: None,
                baseline_audit_seq: None,
                turn_request: None,
                steer_request: None,
                tracker: None,
                pending: Ledger::new(),
                awaiting_human: BTreeMap::new(),
            dynamic_definitions: None,
            dynamic_guard: None,
            dynamic_turn: None,
            dynamic_pending: BTreeMap::new(),
            },
            initialized,
        ))
    }
    /// Fixed read-only/untrusted transport profile, not configured Fence parity.
    /// No production turn sender is exposed until all progress gates exist.
    pub fn start_session(
        mut process: Process,
        admitted: &'a Admitted,
        tool: &'a str,
        client_name: &str,
        client_version: &str,
        timeout: Duration,
    ) -> Result<(Self, codex_handshake::Initialized), codex_handshake::Error> {
        if admitted.manifest().profile.host != "codex"
            || !admitted.manifest().profile.tools.contains(tool)
        {
            return Err(codex_handshake::Error {
                cause: "invalid_session_admission",
                transport: None,
                protocol: None,
                cleanup: process.close().err().map(Box::new),
            });
        }
        let (mut owner, initialized) = Self::start(
            process,
            Scope {
                admitted,
                tool,
                thread: "",
                turn: "",
            },
            client_name,
            client_version,
            timeout,
        )?;
        owner.scope.thread = None;
        owner.scope.turn = None;
        owner.session_mode = true;
        Ok((owner, initialized))
    }
    /// A resumed native connection must observe the stored thread and durable
    /// intents before thread/resume can enable any subsequent model turn.
    pub(crate) fn reconcile_stored_thread(&mut self, store:&mut Store, domain:&DomainId, task:&str, session:&str, thread:&str, cwd:&str, clock:i64)->Result<(),Error>{
        if !self.session_mode || self.scope.thread.is_some() || self.thread_request.is_some(){return Err(self.fail("invalid_recovery_state",None))}
        let observed=crate::codex_recovery::read(&mut self.process,&mut self.connection,thread,cwd,Duration::from_secs(5)).map_err(|reason|self.fail(reason,None))?;
        let mut tracker=Tracker::new(thread).map_err(|_|self.fail("recovery_thread_identity",None))?;tracker.disconnect();
        let safe=crate::codex_recovery::reconcile(store,domain,task,session,clock,&mut tracker,observed).map_err(|reason|self.fail(reason,None))?;
        if !safe{return Err(self.fail(if tracker.can_start(){"recovery_write_pending"}else{"recovery_turn_pending"},None))}
        Ok(())
    }
    pub fn thread_id(&self) -> Option<&str> {
        self.scope.thread.as_deref()
    }
    pub fn tracker(&self) -> Option<&Tracker> {
        self.tracker.as_ref()
    }
    pub fn applied_revision(&self) -> Option<u64> {
        self.applied_baseline.as_ref().map(ObservedP2::revision)
    }
    /// Commit only a server-acknowledged initial baseline; persistence failure
    /// closes the owner without advancing its applied revision.
    pub fn commit_thread_baseline(
        &mut self,
        store: &mut Store,
        owner: &BudgetGateOwner<'_>,
        secrets: &[Secret],
    ) -> Result<(), Error> {
        if !self.session_mode
            || self.scope.thread.is_none()
            || self.thread_request.is_some()
            || self.turn_request.is_some()
            || self.tracker.as_ref().is_none_or(|t| !t.can_start())
            || self.applied_baseline.is_some()
        {
            return Err(self.fail("invalid_baseline_commit", None));
        }
        let Some((baseline, method)) = self.pending_baseline.take() else {
            return Err(self.fail("missing_baseline_ack", None));
        };
        let seq = self
            .scope
            .admitted
            .record_thread_baseline(store, owner, &baseline, method, secrets)
            .map_err(|_| self.fail("baseline_persistence", None))?;
        self.applied_baseline = Some(baseline);
        self.baseline_audit_seq = Some(seq);
        Ok(())
    }
    pub fn start_thread(&mut self, cwd: &str, model: &str) -> Result<Id, Error> {
        self.thread_request(cwd, model, None)
    }
    pub(crate) fn compact_thread(&mut self) -> Result<Id, Error> {
        if !self.session_mode || self.pending_count()!=0 {
            return Err(self.fail("compaction_not_ready",None));
        }
        let thread=self.scope.thread.clone().ok_or_else(||self.fail("thread_missing",None))?;
        let message=self.connection.request("thread/compact/start",Some(json!({"threadId":thread})))
            .map_err(|_|self.fail("compaction_protocol",None))?;
        let Message::Request{id,..}=&message else{unreachable!()};
        let id=id.clone();
        self.process.send(&message).map_err(|error|self.fail("compaction_transport",Some(error)))?;
        Ok(id)
    }
    pub fn resume_thread(&mut self, thread_id: &str, cwd: &str, model: &str) -> Result<Id, Error> {
        if !bounded_text(thread_id, 4096) {
            return Err(self.fail("invalid_thread_id", None));
        }
        self.thread_request(cwd, model, Some(thread_id))
    }
    fn thread_request(
        &mut self,
        cwd: &str,
        model: &str,
        resume: Option<&str>,
    ) -> Result<Id, Error> {
        if !self.session_mode
            || self.scope.thread.is_some()
            || self.thread_request.is_some()
            || !bounded_text(cwd, 32766)
            || !(std::path::Path::new(cwd).is_absolute() || cwd == crate::claude_container::WORK)
            || !bounded_text(model, 256)
        {
            return Err(self.fail("invalid_thread_start", None));
        }
        let baseline = self
            .scope
            .admitted
            .initial_thread_baseline(cwd, model)
            .map_err(|cause| self.fail(cause, None))?;
        // Dynamic file effects are authorized by Core, never by a native
        // approval prompt. Legacy transports retain their original contract.
        let approval_policy=if self.dynamic_definitions.is_some(){"never"}else{"untrusted"};
        let mut params = json!({"cwd":cwd,"model":model,"approvalPolicy":approval_policy,"approvalsReviewer":"user","sandbox":"read-only"});
        let mut instructions=self.scope.admitted.blueprint_instructions().map(str::to_owned)
            .map_err(|reason|self.fail(reason,None))?;
        if self.dynamic_definitions.is_some() {
            instructions.push_str("\n\nPlugness managed tool contract:\nThe native Codex process uses a read-only sandbox and has no shell or editing tool of its own. The supplied functions are implemented by Plugness Core, outside native execution; they are the only way to read, search, change or run anything here. Paths are relative to the current Workcell. Read returns the content and its SHA-256, which apply_patch requires and Write requires for an existing file. Core checks the admitted Tool Port, Policy, Fence, and audit before any effect. A read-only native sandbox does not itself mean that a supplied function is unavailable or allowed: its actual result decides. A call may wait until a person has approved it. Respect denials; never bypass them or request native sandbox escalation. The plugness_* tools are authenticated Core services, also subject to session authority and policy. Follow the Blueprint instructions above, including its requested output format; do not claim an edit succeeded unless the tool confirmed it.");
        }
        if let Some(area)=self.scope.admitted.pinned().shared_area().map_err(|reason|self.fail(reason,None))? {
            instructions.push_str(&area.instructions());
        }
        params["developerInstructions"]=json!(instructions);
        if let Some(schema)=self.scope.admitted.output_schema() {
            let instructions=params["developerInstructions"].as_str().expect("authored instructions");
            params["developerInstructions"]=json!(format!("{instructions}\n\nThe final response must satisfy this pinned Check JSON schema exactly. Do not add fields forbidden by the schema. Core independently validates the response and runs the configured checks:\n{schema}"));
        }
        if let Some(definitions) = &self.dynamic_definitions {
            // A resumed thread keeps the functions it was started with. The
            // gateway compares every later request with the observed inventory.
            if resume.is_none() { params["dynamicTools"] = definitions.clone(); }
        }
        if let Some(thread) = resume {
            params["threadId"] = json!(thread)
        }
        let message = self
            .connection
            .request(
                if resume.is_some() {
                    "thread/resume"
                } else {
                    "thread/start"
                },
                Some(params),
            )
            .map_err(|_| self.fail("protocol", None))?;
        let Message::Request { id, .. } = &message else {
            unreachable!()
        };
        let id = id.clone();
        self.thread_request = Some(ThreadRequest {
            id: id.clone(),
            expected: resume.map(str::to_owned),
            cwd: cwd.into(),
            model: model.into(),
            approval_policy,
            baseline,
            method: if resume.is_some() {
                Method::Resume
            } else {
                Method::NewThread
            },
        });
        self.process
            .send(&message)
            .map_err(|e| self.fail("transport", Some(e)))?;
        Ok(id)
    }
    #[cfg(all(test, feature = "test-fixtures"))]
    pub(crate) fn start_turn_input(
        &mut self,
        input: CommittedInput,
        store: &Store,
    ) -> Result<Id, Error> {
        self.send_turn_input(input, store, None)
    }
    fn send_turn_input(
        &mut self,
        input: CommittedInput,
        store: &Store,
        options: Option<(&str, Option<&str>)>,
    ) -> Result<Id, Error> {
        self.scope
            .admitted
            .validate_committed_input(&input, store)
            .map_err(|cause| self.fail(cause, None))?;
        if input.blocked() {
            return Err(self.fail("blocked_turn_input", None));
        }
        let text = input.input();
        if text.is_empty()
            || text.len() > 1024 * 1024
            || !self.session_mode
            || self.applied_baseline.is_none()
            || self
                .baseline_audit_seq
                .is_none_or(|seq| input.audit_sequence() <= seq)
            || self.turn_request.is_some()
            || self.pending.pending_count() != 0
            || !self.awaiting_human.is_empty()
        {
            return Err(self.fail("invalid_turn_start", None));
        }
        let Some(tracker) = self.tracker.as_mut() else {
            return Err(self.fail("unbound_thread", None));
        };
        tracker
            .request_start()
            .map_err(|_| self.fail("turn_state", None))?;
        self.scope.turn = None;
        let mut params = json!({"threadId":self.scope.thread,"input":[{"type":"text","text":text,"text_elements":[]}]});
        if let Some(schema)=self.scope.admitted.output_schema() {
            params["outputSchema"]=schema.clone();
        }
        if let Some((model, effort)) = options {
            params["model"] = json!(model);
            if let Some(effort) = effort {
                params["effort"] = json!(effort);
            }
        }
        let message = self
            .connection
            .request("turn/start", Some(params))
            .map_err(|_| self.fail("protocol", None))?;
        let Message::Request { id, .. } = &message else {
            unreachable!()
        };
        let id = id.clone();
        self.turn_request = Some(id.clone());
        self.turn_shield_flag = input.flagged();
        self.turn_input = Some(input);
        self.process
            .send(&message)
            .map_err(|e| self.fail("transport", Some(e)))?;
        Ok(id)
    }
    pub fn connection_id(&self) -> ConnectionId {
        self.process.connection_id()
    }
    pub(crate) fn direct_child_reaped(&self) -> bool {
        self.process.reaped()
    }
    pub fn is_closed(&self) -> bool {
        self.process.is_closed()
    }
    pub fn pending_count(&self) -> usize {
        self.pending.pending_count()
    }
    pub fn close(&mut self) -> Result<(), codex_process::Error> {
        if let Some(tracker) = self.tracker.as_mut() {
            tracker.disconnect();
        }
        self.turn_input = None;
        self.turn_shield_flag = false;
        self.pending_baseline = None;
        self.applied_baseline = None;
        self.baseline_audit_seq = None;
        self.thread_request = None;
        self.connection.close();
        self.pending.close();
        self.dynamic_pending.clear();
        self.dynamic_guard = None;
        self.dynamic_turn = None;
        // Retain durable bindings for close_with_store even after transport
        // failure. Dropping the owner cannot synchronously borrow a Store.
        self.process.close()
    }
    fn fail(&mut self, cause: &'static str, transport: Option<codex_process::Error>) -> Error {
        Error {
            cause,
            transport: transport.map(Box::new),
            cleanup: self.close().err().map(Box::new),
            approval: None,
        }
    }
    fn approval_failure(&mut self, error: approval_store::Error) -> Error {
        Error {
            approval: Some(Box::new(error)),
            ..self.fail("approval_store_failed", None)
        }
    }
    pub fn approval_id(&self, id: &Id) -> Option<&str> {
        self.awaiting_human
            .get(id)
            .map(|wait| wait.approval_id.as_str())
    }
    /// Settle durable requests, refuse remaining callbacks, then close. Repeated calls may
    /// finish remaining cancellations after a transient Store failure.
    pub fn close_with_store(&mut self, store: &mut Store) -> Result<(), Error> {
        self.refuse_waiting(store)?;
        self.close().map_err(|e| self.fail("cleanup", Some(e)))
    }
    /// A control stop refuses callbacks immediately, requests interruption once,
    /// and allows voluntary exit until the immutable grace deadline.
    pub(crate) fn stop_with_grace(
        &mut self,
        store: &mut Store,
        grace: Duration,
    ) -> Result<(), Error> {
        self.refuse_waiting(store)?;
        if self.tracker.as_ref().and_then(Tracker::turn).is_some_and(|turn|turn.status.is_terminal()) {
            return self.close().map_err(|e|self.fail("cleanup",Some(e)));
        }
        if !self.process.is_closed() {
            if let (Some(thread), Some(turn)) = (self.scope.thread.clone(), self.scope.turn.clone())
            {
                if let Some(tracker)=self.tracker.as_mut(){
                    if !tracker.stop_unconfirmed(){tracker.request_interrupt().map_err(|_|self.fail("interrupt_state",None))?;}
                }
                let request = self
                    .connection
                    .request(
                        "turn/interrupt",
                        Some(json!({"threadId":thread,"turnId":turn})),
                    )
                    .map_err(|_| self.fail("interrupt_request", None))?;
                self.process
                    .send(&request)
                    .map_err(|e| self.fail("interrupt_send", Some(e)))?;
            }
            let started = std::time::Instant::now();
            while started.elapsed() < grace {
                let remaining = grace
                    .saturating_sub(started.elapsed())
                    .min(Duration::from_millis(20));
                match self
                    .process
                    .poll(remaining)
                    .map_err(|e| self.fail("interrupt_poll", Some(e)))?
                {
                    codex_process::Poll::Closed => break,
                    codex_process::Poll::Idle => (),
                    codex_process::Poll::Message(message) => {
                        if let Message::Request { .. } = &*message {
                            let parsed = Parsed::parse(&message)
                                .map_err(|_| self.fail("stopped_request_invalid", None))?;
                            let Reply::Response(reply) = parsed.answer(Level::Deny) else {
                                unreachable!()
                            };
                            self.process
                                .send(&reply)
                                .map_err(|e| self.fail("stopped_refuse", Some(e)))?;
                        }
                        // Stopping cannot accept output, new work, or late results.
                    }
                }
            }
        }
        self.close().map_err(|e| self.fail("cleanup", Some(e)))
    }
    fn refuse_waiting(&mut self, store: &mut Store) -> Result<(), Error> {
        let ids: Vec<_> = self.awaiting_human.keys().cloned().collect();
        for id in ids {
            let parsed = if self.process.is_closed() {
                None
            } else {
                Some(
                    self.pending
                        .get(&id)
                        .cloned()
                        .map_err(|_| self.fail("approval_not_pending", None))?,
                )
            };
            self.cancel_wait(store, &id)?;
            if let Some(parsed) = parsed {
                self.pending
                    .complete(&parsed)
                    .map_err(|_| self.fail("approval_not_pending", None))?;
                let Reply::Response(message) = parsed.answer(Level::Deny) else {
                    unreachable!()
                };
                self.process
                    .send(&message)
                    .map_err(|e| self.fail("transport", Some(e)))?;
            }
        }
        Ok(())
    }
    fn cancel_wait(&mut self, store: &mut Store, id: &Id) -> Result<(), Error> {
        if let Some(wait) = self.awaiting_human.get(id) {
            let inspected = store
                .inspect_ask_approval(&wait.domain, &wait.approval_id, &wait.subject, wait.clock())
                .map_err(|e| self.approval_failure(e))?;
            if inspected.status == ApprovalStatus::Pending {
                let wait = &self.awaiting_human[id];
                store
                    .cancel_bound_approval(
                        &wait.domain,
                        &wait.approval_id,
                        &wait.subject,
                        wait.clock(),
                    )
                    .map_err(|e| self.approval_failure(e))?;
            }
            // An approved request remains approved/unused in storage. Closing
            // its callback does not invent an approved->cancelled transition.
            self.awaiting_human.remove(id);
        }
        Ok(())
    }
    fn expire_waits(&mut self, store: &mut Store) -> Result<(), Error> {
        let now = Instant::now();
        let ids: Vec<_> = self
            .awaiting_human
            .iter()
            .filter(|(_, wait)| now >= wait.deadline)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            let parsed = self
                .pending
                .get(&id)
                .cloned()
                .map_err(|_| self.fail("approval_not_pending", None))?;
            // Persist timeout before declining. Any failure closes without an
            // acceptance; the durable pending row remains for recovery.
            self.cancel_wait(store, &id)?;
            self.pending
                .complete(&parsed)
                .map_err(|_| self.fail("approval_not_pending", None))?;
            let Reply::Response(message) = parsed.answer(Level::Deny) else {
                unreachable!()
            };
            self.process
                .send(&message)
                .map_err(|e| self.fail("transport", Some(e)))?;
        }
        Ok(())
    }
    /// Drive human waits with nonfatal bounded polling. The driver must keep
    /// calling this; no detached timer or unauthenticated approval is created.
    pub fn poll(
        &mut self,
        store: &mut Store,
        timeout: Duration,
    ) -> Result<codex_process::Poll, Error> {
        if self.process.is_closed() {
            self.close_with_store(store)?;
            return Ok(codex_process::Poll::Closed);
        }
        self.expire_waits(store)?;
        let duration = self
            .awaiting_human
            .values()
            .map(|wait| wait.deadline.saturating_duration_since(Instant::now()))
            .fold(timeout.min(Duration::from_secs(1)), Duration::min);
        let polled = match self.process.poll(duration) {
            Ok(polled) => polled,
            Err(error) => {
                let mut error = self.fail("transport", Some(error));
                if let Err(settlement) = self.close_with_store(store) {
                    error.approval = settlement.approval;
                }
                return Err(error);
            }
        };
        match polled {
            codex_process::Poll::Message(message) => {
                self.handle_message(&message, Some(store))?;
                self.expire_waits(store)?;
                Ok(codex_process::Poll::Message(message))
            }
            codex_process::Poll::Idle => {
                self.expire_waits(store)?;
                Ok(codex_process::Poll::Idle)
            }
            codex_process::Poll::Closed => {
                self.close_with_store(store)?;
                Ok(codex_process::Poll::Closed)
            }
        }
    }
    fn reject(&mut self, id: &Id, cause: &'static str) -> Error {
        let response = Message::Response {
            id: id.clone(),
            result: Err(RpcError {
                code: -32000,
                message: cause.into(),
                data: None,
                extra: Default::default(),
            }),
            extra: Default::default(),
        };
        let transport = self.process.send(&response).err();
        self.fail(cause, transport)
    }
    /// Registers only requests actually received on the owned connection.
    /// Notifications, including resolved callbacks, never receive a response.
    pub fn receive(&mut self, timeout: Duration) -> Result<Option<Message>, Error> {
        if !self.awaiting_human.is_empty() {
            return Err(Error {
                cause: "approval_poll_required",
                transport: None,
                cleanup: None,
                approval: None,
            });
        }
        let message = self
            .process
            .receive(timeout)
            .map_err(|e| self.fail("transport", Some(e)))?;
        let Some(message) = message else {
            self.close().map_err(|e| self.fail("cleanup", Some(e)))?;
            return Ok(None);
        };
        self.handle_message(&message, None)?;
        Ok(Some(message))
    }
    fn handle_message(
        &mut self,
        message: &Message,
        store: Option<&mut Store>,
    ) -> Result<(), Error> {
        self.connection
            .receive(message.clone())
            .map_err(|_| self.fail("protocol", None))?;
        if self.session_mode {
            self.session_message(message)?;
        }
        match message {
            Message::Request { id, method, .. } if method == "item/tool/call" => {
                if !self.session_mode || self.turn_input.is_none()
                    || self.dynamic_definitions.is_none()
                    || self.tracker.as_ref().and_then(|tracker| tracker.turn())
                        .is_none_or(|turn| turn.status.is_terminal())
                    || self.dynamic_pending.contains_key(id)
                    || self.dynamic_pending.len() >= 32 {
                    return Err(self.reject(id, "dynamic_scope_mismatch"));
                }
                let call = self.dynamic_guard.as_mut()
                    .ok_or("dynamic_guard_missing").and_then(|guard| guard.accept(message))
                    .map_err(|reason| self.reject(id, reason))?;
                let allowed = call.namespace.as_deref().is_none_or(|namespace| namespace == "functions")
                    && self.dynamic_definitions.as_ref().and_then(Value::as_array)
                        .is_some_and(|definitions| definitions.iter().any(|definition| definition["name"] == call.tool))
                    && self.scope.admitted.offered(&call.tool).is_some();
                if !allowed { return Err(self.reject(id, "dynamic_tool_not_admitted")); }
                self.dynamic_pending.insert(id.clone(), PendingDynamic { call, taken: false });
            }
            Message::Request { id, .. } => {
                let parsed =
                    Parsed::parse(message).map_err(|_| self.reject(id, "approval_envelope"))?;
                if (self.session_mode && self.turn_input.is_none())
                    || Some(parsed.thread_id()) != self.scope.thread.as_deref()
                    || Some(parsed.turn_id()) != self.scope.turn.as_deref()
                    || (self.session_mode
                        && self
                            .tracker
                            .as_ref()
                            .and_then(|t| t.turn())
                            .is_none_or(|t| t.status.is_terminal()))
                {
                    return Err(self.reject(id, "approval_scope_mismatch"));
                }
                self.pending
                    .register(parsed)
                    .map_err(|_| self.fail("approval_registration", None))?;
            }
            Message::Notification { method, .. } if method == "serverRequest/resolved" => {
                let resolved = self
                    .pending
                    .resolve_notification(message)
                    .map_err(|_| self.fail("approval_resolution", None))?;
                if let Some(resolved) = resolved {
                    if let Some(store) = store {
                        self.cancel_wait(store, resolved.id())?;
                    }
                }
            }
            _ => (),
        }
        Ok(())
    }
    fn session_message(&mut self, message: &Message) -> Result<(), Error> {
        if let Message::Response { id, result, .. } = message {
            if self.steer_request.as_ref() == Some(id) {
                let value = result
                    .as_ref()
                    .map_err(|_| self.fail("steer_remote_error", None))?;
                if value["turnId"].as_str() != self.scope.turn.as_deref() {
                    return Err(self.fail("steer_turn_mismatch", None));
                }
                self.steer_request = None;
                return Ok(());
            }
            if self.thread_request.as_ref().is_some_and(|r| &r.id == id) {
                let request = self.thread_request.take().expect("matched request");
                let value = result
                    .as_ref()
                    .map_err(|_| self.fail("thread_remote_error", None))?;
                let thread = validate_thread_response(value, &request)
                    .map_err(|cause| self.fail(cause, None))?;
                self.tracker =
                    Some(Tracker::new(&thread).map_err(|_| self.fail("thread_identity", None))?);
                for historical in value["thread"]["turns"]
                    .as_array()
                    .expect("validated history")
                {
                    use plugness_ir::codex_turn_state::{Event, TerminalStatus};
                    let turn_id = historical["id"]
                        .as_str()
                        .expect("validated history identity")
                        .to_owned();
                    self.tracker
                        .as_mut()
                        .expect("created tracker")
                        .request_start()
                        .map_err(|_| self.fail("thread_history_state", None))?;
                    self.tracker
                        .as_mut()
                        .expect("created tracker")
                        .apply(Event::StartAccepted {
                            thread_id: thread.clone(),
                            turn_id: turn_id.clone(),
                        })
                        .map_err(|_| self.fail("thread_history_state", None))?;
                    self.tracker
                        .as_mut()
                        .expect("created tracker")
                        .apply(Event::TurnStarted {
                            thread_id: thread.clone(),
                            turn_id: turn_id.clone(),
                        })
                        .map_err(|_| self.fail("thread_history_state", None))?;
                    let status = match historical["status"].as_str() {
                        Some("completed") => TerminalStatus::Completed,
                        Some("interrupted") => TerminalStatus::Interrupted,
                        _ => TerminalStatus::Failed,
                    };
                    self.tracker
                        .as_mut()
                        .expect("created tracker")
                        .apply(Event::TurnCompleted {
                            thread_id: thread.clone(),
                            turn_id,
                            status,
                        })
                        .map_err(|_| self.fail("thread_history_state", None))?;
                }
                if self.dynamic_definitions.is_some() {
                    self.dynamic_guard = Some(crate::codex_dynamic_call::Guard::new(&thread)
                        .map_err(|reason| self.fail(reason, None))?);
                }
                self.scope.thread = Some(thread);
                self.pending_baseline = Some((request.baseline, request.method));
                return Ok(());
            }
            if self.turn_request.as_ref() == Some(id) {
                let thread = self
                    .scope
                    .thread
                    .clone()
                    .ok_or_else(|| self.fail("unbound_thread", None))?;
                let parsed = codex_turn_events::start_response(message, id, &thread)
                    .map_err(|_| self.fail("turn_response", None))?;
                self.apply_turn_event(parsed.event)?;
                self.turn_request = None;
                return Ok(());
            }
            return Err(self.fail("unexpected_session_response", None));
        }
        if let Some(parsed) = codex_turn_events::notification(message)
            .map_err(|_| self.fail("turn_notification", None))?
        {
            self.apply_turn_event(parsed.event)?;
        }
        Ok(())
    }
    fn apply_turn_event(
        &mut self,
        event: plugness_ir::codex_turn_state::Event,
    ) -> Result<(), Error> {
        let Some(tracker) = self.tracker.as_mut() else {
            return Err(self.fail("premature_turn_event", None));
        };
        tracker
            .apply(event)
            .map_err(|_| self.fail("turn_state", None))?;
        self.scope.turn = self
            .tracker
            .as_ref()
            .and_then(|t| t.turn())
            .map(|t| t.id.clone());
        let terminal = self.tracker.as_ref().and_then(|tracker| tracker.turn())
            .is_some_and(|turn| turn.status.is_terminal());
        if self.dynamic_guard.is_some() {
            if terminal {
                if !self.dynamic_pending.is_empty() { return Err(self.fail("dynamic_calls_unsettled", None)); }
                if let Some(turn) = self.dynamic_turn.take() {
                    self.dynamic_guard.as_mut().expect("checked guard").finish_turn(&turn)
                        .map_err(|reason| self.fail(reason, None))?;
                }
            } else if let Some(turn) = self.scope.turn.clone() {
                if self.dynamic_turn.as_deref() != Some(turn.as_str()) {
                    if self.dynamic_turn.is_some() { return Err(self.fail("dynamic_turn_overlap", None)); }
                    self.dynamic_guard.as_mut().expect("checked guard").begin_turn(&turn)
                        .map_err(|reason| self.fail(reason, None))?;
                    self.dynamic_turn = Some(turn);
                }
            }
        }
        if terminal {
            self.turn_input = None;
            self.turn_shield_flag = false;
        }
        Ok(())
    }
    pub(crate) fn decision_payload_storage(&self) -> Result<PayloadStorage, &'static str> {
        self.scope.admitted.decision_payload_storage()
    }
    pub fn decide(
        &mut self,
        id: &Id,
        store: &mut Store,
        environment: &HostEnvironment<'_>,
        call: &Call<'_>,
        secrets: &[Secret],
        mode: PayloadStorage,
    ) -> Result<Status, Error> {
        if self.session_mode
            && self
                .tracker
                .as_ref()
                .and_then(|t| t.turn())
                .is_none_or(|t| t.status.is_terminal())
        {
            self.close_with_store(store)?;
            return Err(self.fail("inactive_turn", None));
        }
        let effective_environment = if self.session_mode {
            let Some(input) = self.turn_input.as_ref() else {
                return Err(self.fail("missing_turn_input", None));
            };
            if let Err(cause) = self.scope.admitted.validate_committed_input(input, store) {
                return Err(self.fail(cause, None));
            }
            if call.context.attempt.as_deref() != Some(input.attempt_id()) {
                return Err(self.fail("input_attempt_mismatch", None));
            }
            // Flag observations remain effective for the entire bound turn.
            self.turn_shield_flag |= input.flagged() || environment.shield_flag;
            HostEnvironment {
                cwd: environment.cwd,
                shield_flag: self.turn_shield_flag,
            }
        } else {
            HostEnvironment {
                cwd: environment.cwd,
                shield_flag: environment.shield_flag,
            }
        };
        let environment = &effective_environment;
        let parsed = self
            .pending
            .get(id)
            .cloned()
            .map_err(|_| self.fail("approval_not_pending", None))?;
        let approved = if let Some(wait) = self.awaiting_human.get(id) {
            let inspected = store
                .inspect_ask_approval(
                    &wait.domain,
                    &wait.approval_id,
                    &wait.subject,
                    wait.clock().max(call.clock),
                )
                .map_err(|e| self.approval_failure(e))?;
            match inspected.status {
                ApprovalStatus::Pending => return Ok(Status::AwaitApproval),
                ApprovalStatus::Consumed => {
                    return Err(self.fail("approval_already_consumed", None));
                }
                _ => (),
            }
            if inspected.status != ApprovalStatus::Approved || inspected.expired {
                let wait = self.awaiting_human.remove(id).expect("bound wait");
                self.reply(&parsed, Level::Deny)?;
                return Ok(Status::Resolved {
                    decision: Level::Deny,
                    approval_id: wait.approval_id.as_str().into(),
                    approval_audit_seq: inspected.audit_seq,
                    recheck_seq: None,
                });
            }
            Some(inspected.audit_seq)
        } else {
            None
        };
        let started = Instant::now();
        let recorded = self
            .scope
            .record(&parsed, store, environment, call, secrets, mode)
            .map_err(|cause| self.fail(cause, None))?;
        let record = match recorded {
            Recorded::RecoveryRequired => return Ok(Status::RecoveryRequired),
            Recorded::Decision(RecordedOutcome::NeedsExtensions(_)) => {
                return Ok(Status::NeedsExtensions);
            }
            Recorded::Decision(RecordedOutcome::Final(record)) => record,
        };
        let level = if record.seq.is_none() || record.diagnostic.is_some() {
            Level::Deny
        } else {
            record.decision.decision
        };
        let basis = json!({"rule_id":record.decision.rule_id,"reason":record.decision.reason,"stages":record.decision.stages});
        if let Some(approval_audit_seq) = approved {
            let wait = &self.awaiting_human[id];
            if level == Level::Deny {
                let approval_id = wait.approval_id.as_str().to_owned();
                self.awaiting_human.remove(id);
                self.reply(&parsed, Level::Deny)?;
                return Ok(Status::Resolved {
                    decision: Level::Deny,
                    approval_id,
                    approval_audit_seq,
                    recheck_seq: record.seq,
                });
            }
            if level == Level::Allow || wait.basis == basis {
                let consumed = store
                    .consume_ask_approval(
                        &wait.domain,
                        &wait.approval_id,
                        &wait.subject,
                        wait.clock().max(call.clock),
                    )
                    .map_err(|e| self.approval_failure(e))?;
                let approval_id = consumed.approval_id().to_owned();
                self.awaiting_human.remove(id);
                self.reply(&parsed, Level::Allow)?;
                return Ok(Status::Resolved {
                    decision: Level::Allow,
                    approval_id,
                    approval_audit_seq,
                    recheck_seq: record.seq,
                });
            }
            // A new Ask obligation is not covered by the prior human decision.
            // Leave that old approval unused; create a fresh request below.
            self.awaiting_human.remove(id);
        }
        let message = match parsed.answer(level) {
            Reply::AwaitApproval => {
                let timeout_ms = self
                    .scope
                    .admitted
                    .approval_timeout_ms()
                    .map_err(|cause| self.fail(cause, None))?;
                let deadline = started
                    .checked_add(Duration::from_millis(timeout_ms))
                    .ok_or_else(|| self.fail("invalid_approval_deadline", None))?;
                let session: Name = call
                    .context
                    .session
                    .parse()
                    .map_err(|_| self.fail("invalid_session", None))?;
                let input_digest: Sha256 = canonical::hash(&call.context.tool_input)
                    .map_err(|_| self.fail("invalid_input", None))?
                    .parse()
                    .map_err(|_| self.fail("invalid_input", None))?;
                let shown = self
                    .scope
                    .admitted
                    .decision_payload_storage()
                    .map_err(|cause| self.fail(cause, None))?;
                let summary = crate::approval_store::question(
                    &self.scope.tool,
                    basis["reason"].as_str().unwrap_or_default(),
                    &call.context.tool_input,
                    &shown,
                );
                let approval = store
                    .create_ask_approval(
                        &call.context.domain,
                        &CreateAsk {
                            decision_seq: record.seq.expect("recorded Ask"),
                            session: &session,
                            tool: &self.scope.tool,
                            input_digest: &input_digest,
                            snapshot_id: &call.context.snapshot_id,
                            summary: &summary,
                            clock: call.clock,
                            timeout_ms,
                        },
                        secrets,
                    )
                    .map_err(|e| self.approval_failure(e))?;
                let approval_id = approval
                    .approval_id
                    .parse()
                    .map_err(|_| self.fail("invalid_approval_id", None))?;
                self.awaiting_human.insert(
                    id.clone(),
                    Wait {
                        approval_id,
                        subject: approval.subject_digest,
                        domain: call.context.domain.clone(),
                        requested: approval.requested,
                        started,
                        deadline,
                        basis,
                    },
                );
                return Ok(Status::AwaitApproval);
            }
            Reply::Response(message) => message,
        };
        // Consume before write. Ambiguous write/flush failure closes everything;
        // no retry, restored pending record, or connection substitution exists.
        self.pending
            .complete(&parsed)
            .map_err(|_| self.fail("approval_not_pending", None))?;
        self.process
            .send(&message)
            .map_err(|e| self.fail("transport", Some(e)))?;
        Ok(Status::Sent {
            decision: level,
            seq: record.seq,
        })
    }
    fn reply(&mut self, parsed: &Parsed, level: Level) -> Result<(), Error> {
        let Reply::Response(message) = parsed.answer(level) else {
            return Err(self.fail("approval_reply_missing", None));
        };
        self.pending
            .complete(parsed)
            .map_err(|_| self.fail("approval_not_pending", None))?;
        self.process
            .send(&message)
            .map_err(|e| self.fail("transport", Some(e)))
    }
}

// Return only the format advertised by this registered current-protocol call.
fn dynamic_response(call: &crate::codex_dynamic_call::Call, result: Result<Value, &'static str>) -> Result<Value, &'static str> {
    let response = match result {
        Ok(value) => {
            let success=value.get("isError") != Some(&Value::Bool(true));
            match call.result_format {
                crate::codex_dynamic_call::ResultFormat::StructuredContent => json!({"structuredContent":value,"success":success}),
                crate::codex_dynamic_call::ResultFormat::ContentItems => json!({"contentItems":[{"type":"inputText","text":value.to_string()}],"success":success}),
            }
        },
        Err(reason) if bounded_text(reason, 256) => json!({"errorMessage":reason,"success":false}),
        Err(_) => return Err("dynamic_result_invalid"),
    };
    // Leave room for the RPC envelope under the bounded stdio frame limit.
    if serde_json::to_vec(&response).map_err(|_| "dynamic_result_invalid")?.len()
        > plugness_ir::codex_wire::MAX_LINE_BYTES - 8192 {
        return Err("dynamic_result_limit");
    }
    Ok(response)
}

#[cfg(test)]
mod dynamic_response_tests {
    use super::*;
    fn call(format: crate::codex_dynamic_call::ResultFormat) -> crate::codex_dynamic_call::Call {
        crate::codex_dynamic_call::Call {
            rpc_id: Id::Integer(1), thread_id: "thread".into(), turn_id: "turn".into(),
            call_id: "call".into(), tool: "Read".into(), namespace: None,
            arguments: json!({"path":"src/main.rs"}), result_format: format,
        }
    }
    #[test]
    fn completion_uses_registered_format_and_does_not_turn_failure_into_success() {
        use crate::codex_dynamic_call::ResultFormat;
        let content = dynamic_response(&call(ResultFormat::ContentItems), Ok(json!({"content":"hello"}))).unwrap();
        assert_eq!(content["success"], true);
        assert!(content.get("structuredContent").is_none());
        assert_eq!(serde_json::from_str::<Value>(content["contentItems"][0]["text"].as_str().unwrap()).unwrap(), json!({"content":"hello"}));
        let structured = dynamic_response(&call(ResultFormat::StructuredContent), Ok(json!({"content":"hello"}))).unwrap();
        assert_eq!(structured, json!({"structuredContent":{"content":"hello"},"success":true}));
        assert_eq!(dynamic_response(&call(ResultFormat::StructuredContent), Err("file_tool_not_permitted")).unwrap(), json!({"errorMessage":"file_tool_not_permitted","success":false}));
        for format in [ResultFormat::StructuredContent,ResultFormat::ContentItems] {
            let service_error=json!({"isError":true,"content":[{"type":"text","text":"denied"}]});
            assert_eq!(dynamic_response(&call(format),Ok(service_error)).unwrap()["success"],false);
        }
    }
    #[test]
    fn oversized_result_and_invalid_failure_are_not_sent() {
        let call = call(crate::codex_dynamic_call::ResultFormat::ContentItems);
        assert_eq!(dynamic_response(&call, Ok(json!("x".repeat(plugness_ir::codex_wire::MAX_LINE_BYTES)))), Err("dynamic_result_limit"));
        assert_eq!(dynamic_response(&call, Err("invalid\nreason")), Err("dynamic_result_invalid"));
    }
}

#[cfg(test)]
mod thread_policy_tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn windows_ack_normal_path_requires_same_bound_directory() {
        let temporary=std::env::temp_dir().canonicalize().unwrap();
        let root=temporary.join(format!("plugness-thread-ack-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
        let _cleanup=Cleanup(root.clone());
        let bound=plugness_platform::DirectoryBinding::open(&root).unwrap();
        let requested=bound.path().to_str().unwrap().to_owned();
        let normal=requested.strip_prefix(r"\\?\").unwrap().to_owned();
        assert!(same_thread_directory(&json!(normal),&requested));
        let other=root.join("other");std::fs::create_dir(&other).unwrap();
        assert!(!same_thread_directory(&json!(other.to_str().unwrap()),&requested));
        assert!(!same_thread_directory(&json!("relative"),&requested));
        assert!(!same_thread_directory(&json!(root.join("missing").to_str().unwrap()),&requested));
    }
    fn request(policy: &'static str) -> ThreadRequest {
        let catalog=plugness_ir::live_binding::Catalog::compile(&[]).unwrap();
        let baseline=ObservedP2::capture(&catalog,0,&BTreeMap::new(),
            &plugness_ir::live_control::EffectiveControls {
                stop:false,pause:false,steer:vec![],class_pending:false,
            }).unwrap();
        ThreadRequest { id:Id::Integer(1),expected:None,cwd:"/workcell".into(),model:"model".into(),
            approval_policy:policy,baseline,method:Method::NewThread }
    }
    fn response() -> Value {
        json!({"approvalPolicy":"never","approvalsReviewer":"user","cwd":"/workcell",
            "model":"model","modelProvider":"openai","sandbox":{"type":"readOnly","networkAccess":false},
            "thread":{"id":"thread","cwd":"/workcell","modelProvider":"openai","cliVersion":"current",
                "createdAt":0,"updatedAt":0,"ephemeral":false,"preview":"","source":"cli",
                "turns":[],"status":{"type":"idle"}}})
    }
    #[test]
    fn native_broker_ack_requires_exact_never_policy() {
        let request=request("never");
        assert_eq!(validate_thread_response(&response(),&request),Ok("thread".into()));
        for policy in ["untrusted","on-request","on-failure"] {
            let mut changed=response();changed["approvalPolicy"]=json!(policy);
            assert_eq!(validate_thread_response(&changed,&request),Err("thread_profile_mismatch"));
        }
        assert_eq!(validate_thread_response(&response(),&self::request("untrusted")),Err("thread_profile_mismatch"));
    }
    #[test]
    fn never_policy_preserves_sandbox_identity_and_reviewer_checks() {
        let request=request("never");
        for (pointer,value) in [("/sandbox/type",json!("dangerFullAccess")),("/sandbox/networkAccess",json!(true)),
            ("/approvalsReviewer",json!("auto_review")),("/cwd",json!("/other")),("/model",json!("other"))] {
            let mut changed=response();*changed.pointer_mut(pointer).unwrap()=value;
            assert_eq!(validate_thread_response(&changed,&request),Err("thread_profile_mismatch"),"{pointer}");
        }
    }
}
