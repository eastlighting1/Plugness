//! Actual Claude stream-json process adapter. No model turn precedes admission.
use crate::{
    host_launcher::Prepared,
    session_driver::{Driver, Error, HostEvent, StartContext},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io::{BufRead, Read, Write},
    path::PathBuf,
    sync::mpsc,
    thread::JoinHandle,
    time::{Duration, Instant},
};
fn fail(reason: &'static str) -> Error {
    Error { reason }
}
#[path = "claude_managed_runtime.rs"]
mod managed;
#[derive(Clone, Debug)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_creation_input_tokens: u64,
    pub cache_read_input_tokens: u64,
}
/// Launch facts of the qualified profile, supplied by the compiled factory.
struct Launch {
    profile: crate::claude_launch::Profile,
    core: PathBuf,
    credentials: Vec<(std::ffi::OsString, std::ffi::OsString)>,
}
/// The engine of the qualified image, and this session's container.
/// Claude's own tools whose results come from files and programs. Everything
/// that Core serves was inspected before Claude received it.
const RESULTS: &str = "Read|Grep|Bash";
const RESULT_HOOK: &str = "plugness-result";
struct Container {
    engine: crate::claude_container::Engine,
    session: Option<std::sync::Arc<std::sync::Mutex<crate::claude_container::Session>>>,
    view: Option<crate::claude_container::View>,
    proxy: Option<String>,
}
struct Runtime {
    root: PathBuf,
    domain: plugness_types::DomainId,
    session: plugness_types::Name,
    managed: managed::Runtime,
}
pub struct ClaudeDriver {
    host: Prepared,
    managed: PathBuf,
    project: Option<(PathBuf, plugness_types::DomainId)>,
    manifest: Option<Value>,
    process: Option<std::sync::Arc<std::sync::Mutex<plugness_platform::ContainedChild>>>,
    sandbox: Option<Box<dyn crate::output_check_command::Sandbox>>,
    container: Option<Container>,
    guard: Option<crate::hook_invocation::Lease>,
    inbound: Option<mpsc::Receiver<Result<Value, &'static str>>>,
    outbound: Option<mpsc::SyncSender<(Vec<u8>, mpsc::Sender<bool>)>>,
    workers: Vec<JoinHandle<()>>,
    inventory: Option<BTreeSet<String>>,
    host_session: Option<String>,
    model: Option<String>,
    /// Class value and the exact ID that Claude uses for it.
    alias: Option<(String, String)>,
    effort: Option<String>,
    launch: Option<Launch>,
    refused: Option<&'static str>,
    usage: Option<Usage>,
    runtime: Option<Runtime>,
    network: Vec<(String, String)>,
    credentials: Option<crate::claude_credentials::Relay>,
    inference: Option<(String, String)>,
    recovery: Option<String>,
    area: Option<crate::shared_area::Area>,
    /// The shared area and the Workcell of the running session.
    shared: Option<(crate::shared_area::Area, PathBuf)>,
    sequence: u64,
    turn_open: bool,
    asked: Vec<Asked>,
    resumed: bool,
}
impl ClaudeDriver {
    pub fn new(host: Prepared, managed: PathBuf) -> Result<Self, Error> {
        if !managed.is_absolute() || !managed.is_dir() {
            return Err(fail("managed_claude_configuration_missing"));
        }
        if crate::host_launcher::executable_digest(&host.executable)
            .map_err(|_| fail("host_executable_unreadable"))?
            != host.executable_sha256
        {
            return Err(fail("host_executable_changed"));
        }
        Ok(Self {
            host,
            managed,
            project: None,
            manifest: None,
            process: None,
            sandbox: None,
            container: None,
            guard: None,
            inbound: None,
            outbound: None,
            workers: vec![],
            inventory: None,
            host_session: None,
            model: None,
            alias: None,
            effort: None,
            launch: None,
            refused: None,
            usage: None,
            runtime: None,
            network: vec![],
            credentials: None,
            inference: None,
            recovery: None,
            area: None,
            shared: None,
            sequence: 0,
            turn_open: false,
            asked: vec![],
            resumed: false,
        })
    }
    pub fn with_sandbox(mut self, sandbox: Box<dyn crate::output_check_command::Sandbox>) -> Self {
        self.sandbox = Some(sandbox);
        self
    }
    pub(crate) fn with_launch(
        mut self,
        profile: crate::claude_launch::Profile,
        core: PathBuf,
        credentials: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    ) -> Self {
        self.alias = Some((profile.model.clone(), profile.exact.clone()));
        self.launch = Some(Launch {
            profile,
            core,
            credentials,
        });
        self
    }
    pub(crate) fn with_container(
        mut self,
        engine: Option<crate::claude_container::Engine>,
    ) -> Self {
        self.container = engine.map(|engine| Container {
            engine,
            session: None,
            view: None,
            proxy: None,
        });
        self
    }
    /// The input in the names of this machine. Claude in a container knows the
    /// Workcell under another one; Policy, Fence and the records do not.
    fn declared_input(&self, tool: &str, input: &Value) -> Result<Value, &'static str> {
        let input = match self.view() {
            Some(view) => view.outside(tool, input)?,
            None => input.clone(),
        };
        match &self.shared {
            Some((area, workcell)) => crate::claude_container::rewrite(tool, &input, |path| {
                Ok(area.real(path, workcell).unwrap_or_else(|| path.to_owned()))
            }),
            None => Ok(input),
        }
    }
    fn view(&self) -> Option<&crate::claude_container::View> {
        self.container.as_ref()?.view.as_ref()
    }
    /// What Claude runs. A name in the shared area is replaced by the place
    /// where this host finds the file; every other input is Claude's own.
    fn performed_input(&self, tool: &str, input: &Value) -> Result<Value, &'static str> {
        let Some((area, _)) = &self.shared else {
            return Ok(input.clone());
        };
        let real = self.declared_input(tool, input)?;
        let root = area.root().to_string_lossy().replace('\\', "/");
        let moved = crate::claude_container::path_fields(tool).iter().any(|key| {
            real[*key].as_str().is_some_and(|path| path.replace('\\', "/").starts_with(&root))
        });
        if !moved {
            return Ok(input.clone());
        }
        match self.view() {
            Some(view) => view.inside(tool, &real),
            None => Ok(real),
        }
    }
    pub fn with_runtime_manifest(mut self, value: Value) -> Result<Self, Error> {
        let manifest = crate::manifest_document::Manifest::from_value(&value)
            .map_err(|_| fail("claude_manifest_invalid"))?;
        if manifest.profile.host != "claude" {
            return Err(fail("claude_manifest_invalid"));
        }
        self.manifest = Some(value);
        Ok(self)
    }
    pub(crate) fn with_shared(mut self, area: Option<crate::shared_area::Area>) -> Self {
        self.area = area;
        self
    }
    pub fn with_project_identity(
        mut self,
        root: PathBuf,
        domain: plugness_types::DomainId,
    ) -> Result<Self, Error> {
        let root = plugness_platform::DirectoryBinding::open(&root)
            .map_err(|_| fail("claude_project_invalid"))?
            .path()
            .to_path_buf();
        self.project = Some((root, domain));
        Ok(self)
    }
    pub fn observed_model(&self) -> Option<&str> {
        self.model.as_deref()
    }
    pub fn last_usage(&self) -> Option<&Usage> {
        self.usage.as_ref()
    }
    pub fn observed_effort(&self) -> Option<&str> {
        self.effort.as_deref()
    }
    pub fn host_session_id(&self) -> Option<&str> {
        self.host_session.as_deref()
    }
    fn observe(&self, method: &str, payload: &Value) {
        if let Some(runtime) = &self.runtime {
            if let Ok(time) = crate::ipc_runtime::unix_millis() {
                crate::eval_controls::native_event(
                    &runtime.root,
                    runtime.domain.as_str(),
                    runtime.session.as_str(),
                    method,
                    payload,
                    time,
                );
            }
        }
    }
    fn observe_stream(&self, value: &Value) {
        if value["type"] == "stream_event" && value["event"]["type"] == "message_start" {
            if let Some(id) = value["event"]["message"]["id"].as_str() {
                self.observe("turn/started", &json!({"turn":{"id":id}}));
            }
        }
        if value["type"] == "system" && value["subtype"] == "compact_boundary" {
            self.observe("thread/compacted", value);
        }
        // Claude tool_result content does not guarantee a typed process exit code.
        // Do not turn text, is_error, or permission approval into execution evidence.
    }
    fn send(&mut self, value: Value) -> Result<(), Error> {
        let mut bytes = serde_json::to_vec(&value).map_err(|_| fail("claude_request_invalid"))?;
        if bytes.len() > 1024 * 1024 {
            return Err(fail("claude_request_limit"));
        }
        bytes.push(b'\n');
        let (sender, receiver) = mpsc::channel();
        self.outbound
            .as_ref()
            .ok_or(fail("claude_not_started"))?
            .try_send((bytes, sender))
            .map_err(|_| fail("claude_write_backpressure"))?;
        if receiver.recv_timeout(Duration::from_secs(2)) != Ok(true) {
            return Err(fail("claude_write_failed"));
        }
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Option<Value>, Error> {
        match self
            .inbound
            .as_ref()
            .ok_or(fail("claude_not_started"))?
            .recv_timeout(timeout)
        {
            Ok(Ok(v)) => Ok(Some(v)),
            Ok(Err(e)) => Err(fail(e)),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(fail("claude_stream_closed")),
        }
    }
    /// The current model in the terms of the configuration: the Class value
    /// when the host runs the ID that this value stands for.
    fn declared_model(&self) -> Option<&str> {
        let model = self.model.as_deref()?;
        Some(match &self.alias {
            Some((declared, exact)) if exact == model => declared,
            _ => model,
        })
    }
    fn set_model(&mut self, model: &str, timeout: Duration) -> Result<(), Error> {
        self.sequence += 1;
        let request_id = format!("plugness-model-{}", self.sequence);
        self.send(json!({"type":"control_request","request_id":request_id,"request":{"subtype":"set_model","model":model}}))?;
        self.setter_ack(&request_id, timeout)?;
        self.model = Some(model.into());
        Ok(())
    }
    /// Claude acknowledges any flag setting, so the value it reports afterwards
    /// is the evidence. A Class without effort returns the choice to the host.
    fn set_effort(&mut self, effort: Option<&str>, timeout: Duration) -> Result<(), Error> {
        self.sequence += 1;
        let request_id = format!("plugness-effort-{}", self.sequence);
        self.send(json!({"type":"control_request","request_id":request_id,"request":{"subtype":"apply_flag_settings","settings":{"effortLevel":effort}}}))?;
        self.setter_ack(&request_id, timeout)?;
        let observed = self.read_settings(Instant::now() + timeout)?["effort"]
            .as_str()
            .map(str::to_owned);
        if effort.is_some() && observed.as_deref() != effort {
            return Err(fail("claude_effort_mismatch"));
        }
        self.effort = observed;
        Ok(())
    }
    fn setter_ack(&mut self, request_id: &str, timeout: Duration) -> Result<(), Error> {
        let (late, wrong, refused) = if request_id.starts_with("plugness-model-") {
            ("claude_model_ack_timeout", "claude_model_ack_mismatch", "claude_model_rejected")
        } else {
            ("claude_effort_ack_timeout", "claude_effort_ack_mismatch", "claude_effort_rejected")
        };
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or(fail(late))?;
            let value = self.receive(remaining)?.ok_or(fail(late))?;
            // The real host emits a replayed local-command-stdout before its setter ACK.
            // This is neither an ACK nor a model turn; no other user/event is accepted.
            if value["type"] == "user"
                && value["isReplay"] == true
                && value["session_id"].as_str() == self.host_session.as_deref()
                && value["message"]["content"].as_str().is_some_and(|s| {
                    s.starts_with("<local-command-stdout>")
                        && s.ends_with("</local-command-stdout>")
                })
            {
                continue;
            }
            if value["type"] != "control_response" || value["response"]["request_id"] != request_id
            {
                return Err(fail(wrong));
            }
            if value["response"]["subtype"] != "success" {
                return Err(fail(refused));
            }
            return Ok(());
        }
    }
    fn inject_checked(&mut self, block: &str) -> Result<(), Error> {
        if self.runtime.is_none() || self.inventory.is_none() || self.turn_open {
            return Err(fail("claude_not_admitted_or_turn_open"));
        }
        let pending = self.runtime.as_mut().unwrap().managed.prepare(block)?;
        if self.declared_model() != Some(pending.model.as_str()) {
            self.set_model(&pending.model, Duration::from_secs(5))?;
            if self.launch.is_some() {
                // The next init reports the exact ID, not the Class value.
                let exact = self
                    .read_settings(Instant::now() + Duration::from_secs(5))?["model"]
                    .as_str()
                    .filter(|exact| crate::claude_launch::serves(&pending.model, exact))
                    .ok_or(fail("claude_model_mismatch"))?
                    .to_owned();
                self.alias = Some((pending.model.clone(), exact.clone()));
                self.model = Some(exact);
            }
        }
        if let Some(effort) = &pending.effort {
            self.set_effort(effort.as_deref(), Duration::from_secs(5))?;
        }
        let input = self.runtime.as_mut().unwrap().managed.commit(pending)?;
        self.send(json!({"type":"user","message":{"role":"user","content":input},"parent_tool_use_id":null,"session_id":self.host_session.as_deref().ok_or(fail("claude_session_missing"))?}))?;
        self.turn_open = true;
        Ok(())
    }
    fn port_name<'a>(&'a self, name: &'a str) -> &'a str {
        let served = self.launch.as_ref().map(|launch| &launch.profile.served);
        crate::claude_launch::declared(served, name)
    }
    fn accept_init(&mut self, value: &Value) -> Result<(), Error> {
        if value["type"] != "system" || value["subtype"] != "init" {
            return Err(fail("claude_init_required"));
        }
        if value["claude_code_version"] != self.host.version {
            return Err(fail("claude_version_changed"));
        }
        let session = value["session_id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
            .ok_or(fail("claude_session_missing"))?;
        let model = value["model"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256)
            .ok_or(fail("claude_model_missing"))?;
        let mut tools = BTreeSet::new();
        for tool in value["tools"]
            .as_array()
            .filter(|v| v.len() <= 4096)
            .ok_or(fail("claude_inventory_missing"))?
        {
            let name = tool
                .as_str()
                .filter(|v| !v.is_empty() && v.len() <= 256)
                .ok_or(fail("claude_inventory_invalid"))?;
            if !tools.insert(self.port_name(name).to_owned()) {
                return Err(fail("claude_inventory_duplicate"));
            }
        }
        // The real host repeats init for every user message of one session.
        if self.inventory.as_ref().is_some_and(|known| *known != tools)
            || self.host_session.as_ref().is_some_and(|known| known != session)
            || self.inventory.is_some() && self.model.as_deref() != Some(model)
        {
            return Err(fail("claude_init_changed"));
        }
        self.inventory = Some(tools);
        self.host_session = Some(session.into());
        self.model = Some(model.into());
        Ok(())
    }
    /// The real host reports init only with a user message. `/cost` is answered
    /// inside Claude: it must finish without a model turn or any token usage.
    fn prime(&mut self, deadline: Instant) -> Result<Value, Error> {
        self.send(json!({"type":"user","message":{"role":"user","content":"/cost"},"parent_tool_use_id":null,"session_id":""}))?;
        let mut init = None;
        loop {
            let value = self.before(deadline)?;
            match value["type"].as_str() {
                Some("system") if value["subtype"] == "init" => init = Some(value),
                Some("result") => {
                    let unused = |key: &str| value["usage"][key].as_u64().is_none_or(|n| n == 0);
                    if value["is_error"] == true
                        || value["num_turns"] != 0
                        || !unused("input_tokens")
                        || !unused("output_tokens")
                    {
                        return Err(fail("claude_pre_admission_model_turn"));
                    }
                    return init.ok_or(fail("claude_init_required"));
                }
                Some("system" | "assistant" | "user" | "rate_limit_event") => {}
                _ => return Err(fail("claude_pre_admission_event")),
            }
        }
    }
    fn before(&mut self, deadline: Instant) -> Result<Value, Error> {
        let left = deadline
            .checked_duration_since(Instant::now())
            .ok_or(fail("claude_inventory_timeout"))?;
        self.receive(left)?.ok_or(fail("claude_inventory_timeout"))
    }
    fn read_effort(&mut self, deadline: Instant) -> Result<(), Error> {
        let applied = self.read_settings(deadline)?;
        if applied["model"].as_str() != self.model.as_deref() {
            return Err(fail("claude_model_mismatch"));
        }
        self.effort = applied["effort"].as_str().map(str::to_owned);
        Ok(())
    }
    fn read_settings(&mut self, deadline: Instant) -> Result<Value, Error> {
        self.sequence += 1;
        let id = format!("plugness-settings-{}", self.sequence);
        self.send(json!({"type":"control_request","request_id":id,"request":{"subtype":"get_settings"}}))?;
        loop {
            let value = self.before(deadline)?;
            if value["type"] != "control_response" {
                if value["type"] == "system" && value["subtype"] != "init" {
                    continue;
                }
                return Err(fail("claude_pre_admission_event"));
            }
            let response = &value["response"];
            if response["request_id"] != id || response["subtype"] != "success" {
                return Err(fail("claude_settings_unobserved"));
            }
            return Ok(response["response"]["applied"].clone());
        }
    }
    /// Replaces what Claude's own tool returned before the model reads it. A
    /// result that cannot be inspected is withheld.
    fn inspect_result(&self, input: &Value) -> Result<Value, &'static str> {
        let runtime = self.runtime.as_ref().ok_or("session_unbound")?;
        let tool = input["tool_name"].as_str().ok_or("tool_name_missing")?;
        let declared = self.declared_input(tool, &input["tool_input"])?;
        let reference = declared["file_path"].as_str().or(declared["path"].as_str()).map_or_else(
            || "tool-result".to_owned(),
            |path| crate::claude_file_tool::relative(path, &runtime.root),
        );
        let reference: String = reference.chars().take(512).collect();
        let mut output = input["tool_response"].clone();
        let clock = crate::ipc_runtime::unix_millis().map_err(|_| "clock_unavailable")?;
        for pointer in ["/file/content", "/content", "/stdout", "/stderr"] {
            let Some(text) = output.pointer(pointer).and_then(Value::as_str).filter(|t| !t.trim().is_empty()) else {
                continue;
            };
            let safe = crate::claude_hook_binding::inspect_result(
                &runtime.root, &runtime.domain, &runtime.session, plugness_ir::input_shield::Source::Tool(tool), &reference, text, clock,
            )?;
            *output.pointer_mut(pointer).ok_or("tool_result_invalid")? = json!(safe);
            if pointer == "/file/content" {
                // The delimiter takes one line before the file's first one.
                if let Some(first) = output["file"]["startLine"].as_u64().filter(|n| *n > 0) {
                    output["file"]["startLine"] = json!(first - 1);
                }
            }
        }
        // A notebook has its text in cells, which have no single delimiter.
        if let Some(cells) = output.pointer("/file/cells").filter(|cells| cells.is_array()) {
            let text = cells.to_string();
            let safe = crate::claude_hook_binding::inspect_result(
                &runtime.root, &runtime.domain, &runtime.session, plugness_ir::input_shield::Source::Tool(tool), &reference, &text, clock,
            )?;
            if safe.contains(" shield=\"block\" ") {
                return Err("input_shield_block");
            }
        }
        Ok(output)
    }
    fn result_hook(&mut self, value: &Value) -> Result<(), Error> {
        let id = value["request_id"].as_str().filter(|s| s.len() <= 256).ok_or(fail("claude_control_id"))?.to_owned();
        let request = &value["request"];
        if request["callback_id"] != RESULT_HOOK {
            return Err(fail("claude_event_unsupported"));
        }
        let answer = match self.inspect_result(&request["input"]) {
            Ok(output) => json!({"hookSpecificOutput":{"hookEventName":"PostToolUse","updatedToolOutput":output}}),
            Err(reason) => {
                let notice = format!("[Plugness withheld this result: {reason}]");
                let mut output = request["input"]["tool_response"].clone();
                for pointer in ["/file/content", "/content", "/stdout", "/stderr"] {
                    if let Some(text) = output.pointer_mut(pointer).filter(|t| t.is_string()) {
                        *text = json!(notice);
                    }
                }
                if let Some(cells) = output.pointer_mut("/file/cells") {
                    *cells = json!([]);
                }
                json!({"decision":"block","reason":notice,"hookSpecificOutput":{"hookEventName":"PostToolUse","updatedToolOutput":output}})
            }
        };
        self.send(json!({"type":"control_response","response":{"subtype":"success","request_id":id,"response":answer}}))
    }
    fn permission(&mut self, value: &Value) -> Result<(), Error> {
        if value["request"]["subtype"] == "hook_callback" {
            return self.result_hook(value);
        }
        let request_id = value["request_id"]
            .as_str()
            .filter(|s| s.len() <= 256)
            .ok_or(fail("claude_control_id"))?
            .to_owned();
        let request = &value["request"];
        let mut answer = json!({"behavior":"deny","message":"PLG-9001 unsupported or unadmitted permission request"});
        let name = request["tool_name"].as_str().unwrap_or_default();
        let port_name = self.port_name(name);
        // Core's MCP server runs these calls itself. Its gate checks Port, Policy,
        // Fence, Live and approval right before the effect and records the result.
        // A second decision here would only duplicate that record.
        if request["subtype"] == "can_use_tool"
            && self.runtime.is_some()
            && self.launch.as_ref().is_some_and(|l| l.profile.served.contains_key(name))
            && self.inventory.as_ref().is_some_and(|known| known.contains(port_name))
        {
            answer = json!({"behavior":"allow","updatedInput":request["input"]});
        } else if self.declared_input(port_name, &request["input"]).is_err() {
            answer = json!({"behavior":"deny","message":"PLG-9001 this file name cannot be checked: it has no equal name outside the container"});
        } else if request["subtype"] == "can_use_tool" && self.runtime.is_some() {
            let call = Call {
                request_id,
                tool: port_name.to_owned(),
                input: request["input"].clone(),
            };
            let (reply, receipt) = self.decide(&call)?;
            let asks = receipt
                .filter(|r| r.decision == plugness_ir::decision::Level::Ask)
                .filter(|_| reply.value["hookSpecificOutput"]["permissionDecision"] == "ask");
            let Some(receipt) = asks else {
                return self.answer(&call, &reply);
            };
            let declared = self.declared_input(&call.tool, &call.input).map_err(fail)?;
            let runtime = self.runtime.as_mut().ok_or(fail("claude_runtime_not_bound"))?;
            return match runtime.managed.ask(receipt.seq, &call.tool, &declared, &receipt.reason) {
                // The event pump goes on while a person decides.
                Ok(question) => {
                    self.asked.push(Asked {
                        call,
                        question,
                        basis: (receipt.rule_id, receipt.reason),
                    });
                    Ok(())
                }
                Err(reason) => self.refuse(&call, reason),
            };
        }
        self.respond(&request_id, answer)
    }
    fn respond(&mut self, request_id: &str, answer: Value) -> Result<(), Error> {
        self.send(json!({"type":"control_response","response":{"subtype":"success","request_id":request_id,"response":answer}}))
    }
    fn refuse(&mut self, call: &Call, reason: &'static str) -> Result<(), Error> {
        let reply = crate::claude_hook_runtime::deny(reason);
        self.answer(call, &reply)
    }
    /// One recorded decision about one call of this session.
    fn decide(
        &self,
        call: &Call,
    ) -> Result<
        (
            crate::claude_hook_runtime::Reply,
            Option<crate::claude_hook_runtime::Receipt>,
        ),
        Error,
    > {
        let (Some(runtime), Some(manifest), Some(host_session)) =
            (&self.runtime, &self.manifest, &self.host_session)
        else {
            return Ok((crate::claude_hook_runtime::deny("session_attach_required"), None));
        };
        let parsed = crate::manifest_document::Manifest::from_value(manifest)
            .map_err(|_| fail("claude_manifest_invalid"))?;
        let fields = parsed
            .payload_fields
            .get("PreToolUse")
            .ok_or(fail("claude_payload_mapping_missing"))?;
        let mut payload = json!({});
        for (field, value) in [
            ("session_id", json!(host_session)),
            ("tool_name", json!(call.tool)),
            (
                "tool_input",
                self.declared_input(&call.tool, &call.input).map_err(fail)?,
            ),
        ] {
            let pointer = fields
                .get(field)
                .ok_or(fail("claude_payload_mapping_missing"))?;
            crate::claude_stream_fields::insert(&mut payload, pointer, value).map_err(fail)?;
        }
        Ok(crate::claude_hook_binding::handle_recorded(
            &runtime.root,
            &runtime.domain,
            &runtime.session,
            "PreToolUse",
            &serde_json::to_vec(&payload).map_err(|_| fail("claude_payload_invalid"))?,
            crate::ipc_runtime::unix_millis().map_err(|_| fail("claude_clock"))?,
        ))
    }
    /// Tells Claude the final decision about one call.
    fn answer(
        &mut self,
        call: &Call,
        reply: &crate::claude_hook_runtime::Reply,
    ) -> Result<(), Error> {
        let decided = &reply.value["hookSpecificOutput"];
        let answer = if reply.exit_code == 0 && decided["permissionDecision"] == "allow" {
            json!({"behavior":"allow","updatedInput":self.performed_input(&call.tool, &call.input).map_err(fail)?})
        } else {
            let reason = decided["permissionDecisionReason"]
                .as_str()
                .unwrap_or("PLG-9001 approval is not committed");
            let unparsed = call.tool == "Bash"
                && reason.ends_with("no_rule")
                && call.input["command"]
                    .as_str()
                    .is_some_and(|c| plugness_ir::shell_command::parse_list(c).is_err());
            json!({"behavior":"deny","message":if unparsed {
                format!("{reason}. Policy cannot parse this command, so no rule can allow it. Use simple commands without > < $ ` * ? ( ) {{ }}, or put the steps in a script file and run the file")
            } else {
                reason.to_owned()
            }})
        };
        self.respond(&call.request_id, answer)
    }
    /// Follows the answers of people. Policy and Live may have changed while a
    /// person decided, so an approved call is decided again. The approval covers
    /// only the rule that was shown to that person.
    fn settle_asked(&mut self) -> Result<(), Error> {
        let mut index = 0;
        while index < self.asked.len() {
            let Some(runtime) = &mut self.runtime else {
                return Ok(());
            };
            let answered = runtime.managed.answered(&self.asked[index].question);
            if answered == Ok(false) {
                index += 1;
                continue;
            }
            let asked = self.asked.remove(index);
            if let Err(reason) = answered {
                self.refuse(&asked.call, reason)?;
                continue;
            }
            let (reply, receipt) = self.decide(&asked.call)?;
            let Some(receipt) = receipt.filter(|r| r.decision == plugness_ir::decision::Level::Ask)
            else {
                self.answer(&asked.call, &reply)?;
                continue;
            };
            let used = if (receipt.rule_id, receipt.reason) != asked.basis {
                Err("approval_superseded")
            } else {
                match &mut self.runtime {
                    Some(runtime) => runtime.managed.consume(&asked.question),
                    None => Err("approval_unavailable"),
                }
            };
            match used {
                Ok(()) => {
                    let allowed = crate::claude_hook_runtime::decision_reply("allow", "approved by a person");
                    self.answer(&asked.call, &allowed)?;
                }
                Err(reason) => self.refuse(&asked.call, reason)?,
            }
        }
        Ok(())
    }
}
/// One built-in tool call that Claude holds until it gets an answer.
struct Call {
    request_id: String,
    /// The name in the Port.
    tool: String,
    input: Value,
}
struct Asked {
    call: Call,
    question: crate::service_agent_gate::Asked,
    /// Rule and reason that the person saw.
    basis: (Option<String>, String),
}
/// The identity of one session outside its container.
struct Place<'a> {
    project: &'a std::path::Path,
    domain: &'a str,
    session: &'a str,
    workcell: &'a std::path::Path,
    managed: &'a std::path::Path,
    shared: Option<&'a crate::shared_area::Area>,
}
impl Container {
    fn spawn(
        &mut self,
        launch: &Launch,
        credentials: &[(std::ffi::OsString, std::ffi::OsString)],
        place: &Place<'_>,
        arguments: &[std::ffi::OsString],
        recovery: Option<&str>,
    ) -> Result<plugness_platform::ContainedChild, &'static str> {
        use crate::{
            claude_api_relay::Upstream,
            claude_container::{self, Mounts, Session, View},
            claude_container_stream::{Api, Routes, Service},
        };
        let upstream = Upstream::new(credentials)?;
        let mut environment = claude_container::environment();
        environment.extend_from_slice(upstream.environment());
        // One directory per session: a container sees no other conversation.
        let state = crate::private_state::directory(
            place.project,
            &format!(".plugness/state/claude/containers/{}", place.session),
        )
        .map_err(|_| "container_state")?;
        let proxy = self
            .proxy
            .as_deref()
            .map(claude_container::proxy)
            .transpose()?;
        let mut service = crate::claude_launch::environment(place.managed);
        service.extend([
            ("PLUGNESS_ROOT".into(), place.project.as_os_str().to_owned()),
            ("PLUGNESS_DOMAIN".into(), place.domain.into()),
            ("PLUGNESS_SESSION".into(), place.session.into()),
            (crate::claude_file_tool::VIEW.into(), claude_container::WORK.into()),
        ]);
        let routes = Routes {
            api: Some(Api::Upstream(upstream)),
            web: proxy.as_ref().map(|(address, _)| *address),
            mcp: Some(Service {
                program: launch.core.clone(),
                arguments: vec!["mcp".into(), "--tools-only".into()],
                cwd: place.workcell.to_owned(),
                environment: service,
            }),
        };
        let mounts = Mounts {
            work: place.workcell,
            writable: &launch.profile.writable,
            state: &state,
            shared: place.shared,
        };
        let record = claude_container::record_path(place.project, place.session);
        let session = Session::start(&self.engine, &mounts, routes, Some(record))?;
        let child = session.program(
            "claude",
            arguments,
            &environment,
            proxy.as_ref().map(|(_, inside)| inside.as_str()),
            recovery,
        )?;
        self.view = Some(View::new(place.workcell).with_shared(place.shared));
        self.session = Some(std::sync::Arc::new(std::sync::Mutex::new(session)));
        Ok(child)
    }
}
impl Driver for ClaudeDriver {
    fn configure_inference_transport(
        &mut self,
        provider: &str,
        base_url: &str,
        token: &str,
    ) -> Result<(), Error> {
        if self.process.is_some()
            || provider != "anthropic"
            || token.is_empty()
            || token.chars().any(char::is_control)
        {
            return Err(fail("inference_transport_invalid"));
        }
        let url = url::Url::parse(base_url).map_err(|_| fail("inference_transport_invalid"))?;
        if url.scheme() != "http"
            || !matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "::1"))
            || url.port().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(fail("inference_transport_not_loopback"));
        }
        self.inference = Some((base_url.into(), token.into()));
        Ok(())
    }
    fn configure_recovery(&mut self, token: &str) -> Result<bool, Error> {
        if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(fail("claude_recovery_token"));
        }
        self.recovery = Some(token.into());
        Ok(true)
    }
    fn recovery_identity(
        &self,
    ) -> Result<Option<plugness_platform::process_identity::Identity>, Error> {
        self.process
            .as_ref()
            .map(|p| {
                p.lock()
                    .map_err(|_| fail("claude_process_lock"))?
                    .recovery_identity()
                    .map_err(|_| fail("claude_process_identity"))
            })
            .transpose()
            .map(Option::flatten)
    }
    fn configure_network(&mut self, env: &[(String, String)]) -> Result<(), Error> {
        if self.process.is_some() {
            return Err(fail("claude_already_started"));
        }
        for (key, _) in env {
            if !matches!(
                key.as_str(),
                "HTTP_PROXY"
                    | "HTTPS_PROXY"
                    | "ALL_PROXY"
                    | "NO_PROXY"
                    | "http_proxy"
                    | "https_proxy"
                    | "all_proxy"
                    | "no_proxy"
                    | "SSL_CERT_FILE"
                    | "NODE_EXTRA_CA_CERTS"
            ) {
                return Err(fail("claude_proxy_environment_invalid"));
            }
        }
        // On this machine an Egress of a managed launch serves only Core's own
        // Connector requests. Claude gets no proxy address or credential. In the
        // container the proxy is the only way out, so a web profile receives it.
        if let Some(container) = &mut self.container {
            let web = self.launch.as_ref().is_some_and(|l| l.profile.web);
            container.proxy = env
                .iter()
                .find(|(key, _)| web && key == "HTTPS_PROXY")
                .map(|(_, value)| value.clone());
        } else if self.launch.is_none() {
            self.network = env.to_vec();
        }
        Ok(())
    }
    fn start(&mut self, context: &StartContext<'_>) -> Result<u32, Error> {
        if self.process.is_some() || self.manifest.is_none() {
            return Err(fail("claude_start_state"));
        }
        if crate::host_launcher::executable_digest(&self.host.executable)
            .map_err(|_| fail("host_executable_unreadable"))?
            != self.host.executable_sha256
        {
            return Err(fail("host_executable_changed"));
        }
        let (project, domain) = self
            .project
            .as_ref()
            .ok_or(fail("claude_project_identity_required"))?;
        self.resumed = context.resume_session.is_some();
        let mut args = self.host.arguments.clone();
        args.extend(
            crate::claude_inventory::STREAM
                .into_iter()
                .map(Into::<std::ffi::OsString>::into),
        );
        if let Some(launch) = &self.launch {
            let mcp = if self.container.is_some() {
                crate::claude_container::mcp()
            } else {
                crate::claude_launch::mcp(
                    &launch.core,
                    project,
                    domain.as_str(),
                    context.session_id,
                )
            };
            args.extend(launch.profile.arguments(Some(&mcp)).map_err(fail)?);
            if !launch.profile.secrets.is_empty() {
                self.credentials = Some(
                    crate::claude_credentials::Relay::start(
                        project,
                        domain,
                        context.session_id,
                        &launch.profile.secrets,
                        launch.profile.source.clone(),
                    )
                    .map_err(fail)?,
                );
            }
        }
        if let Some(session) = context.resume_session {
            // Claude names its conversation itself. That name was stored when
            // the session began and is never looked up in the host.
            let known = crate::claude_launch::conversation(project, session).map_err(fail)?;
            args.extend(["--resume".into(), known.as_str().into()]);
            self.host_session = Some(known);
        }
        let mut env = crate::claude_launch::environment(&self.managed);
        if let Some((base, token)) = &self.inference {
            env.push(("ANTHROPIC_BASE_URL".into(), base.into()));
            env.push(("ANTHROPIC_API_KEY".into(), token.into()));
        } else if let Some(launch) = &self.launch {
            env.extend(launch.credentials.iter().cloned());
        }
        env.push(("PLUGNESS_SESSION".into(), context.session_id.into()));
        env.push(("PLUGNESS_ROOT".into(), project.as_os_str().to_owned()));
        env.push(("PLUGNESS_DOMAIN".into(), domain.as_str().into()));
        for (key, value) in &self.network {
            env.push((key.into(), value.into()));
        }
        if let Some(token) = &self.recovery {
            env.push(("PLUGNESS_PROCESS_GROUP_TOKEN".into(), token.into()));
        }
        if let Some(area) = &self.area {
            area.create().map_err(fail)?;
            self.shared = Some((area.clone(), context.workcell.to_owned()));
        }
        let mut child = if let (Some(container), Some(launch)) =
            (self.container.as_mut(), self.launch.as_ref())
        {
            // `env` is for this machine. Of it the container receives nothing:
            // the credentials and the session identity stay with the routes.
            let credentials = match &self.inference {
                Some((base, token)) => vec![
                    ("ANTHROPIC_BASE_URL".into(), base.into()),
                    ("ANTHROPIC_API_KEY".into(), token.into()),
                ],
                None => launch.credentials.clone(),
            };
            let place = Place {
                project,
                domain: domain.as_str(),
                session: context.session_id,
                workcell: context.workcell,
                managed: &self.managed,
                shared: self.shared.as_ref().map(|(area, _)| area),
            };
            Ok(container
                .spawn(launch, &credentials, &place, &args, self.recovery.as_deref())
                .map_err(fail)?)
        } else if let Some(sandbox) = self.sandbox.as_mut() {
            sandbox.spawn(&self.host.executable, &args, context.workcell, &env)
        } else {
            plugness_platform::ContainedChild::spawn_with_args(
                &self.host.executable,
                &args,
                context.workcell,
                &env,
            )
        }
        .map_err(|_| fail("claude_spawn"))?;
        let pid = child.id();
        let mut input = child.stdin.take().ok_or(fail("claude_stdin"))?;
        let output = child.stdout.take().ok_or(fail("claude_stdout"))?;
        let mut stderr = child.stderr.take().ok_or(fail("claude_stderr"))?;
        let (send, receive) = mpsc::sync_channel(64);
        self.inbound = Some(receive);
        self.workers.push(std::thread::spawn(move || {
            let mut reader = std::io::BufReader::new(output);
            loop {
                let mut line = Vec::new();
                match (&mut reader)
                    .take(8 * 1024 * 1024 + 1)
                    .read_until(b'\n', &mut line)
                {
                    Ok(0) => break,
                    Ok(_) if line.len() <= 8 * 1024 * 1024 => {
                        let value =
                            serde_json::from_slice(&line).map_err(|_| "claude_json_invalid");
                        if send.send(value).is_err() {
                            break;
                        }
                    }
                    _ => {
                        let _ = send.send(Err("claude_output_limit"));
                        break;
                    }
                }
            }
        }));
        let (send, receive) = mpsc::sync_channel::<(Vec<u8>, mpsc::Sender<bool>)>(4);
        self.outbound = Some(send);
        self.workers.push(std::thread::spawn(move || {
            while let Ok((bytes, ack)) = receive.recv() {
                let written = input.write_all(&bytes).and_then(|_| input.flush()).is_ok();
                let _ = ack.send(written);
                if !written {
                    break;
                }
            }
        }));
        self.workers.push(std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(n) = stderr.read(&mut buffer) {
                if n == 0 {
                    break;
                }
            }
        }));
        self.process = Some(std::sync::Arc::new(std::sync::Mutex::new(child)));
        self.sequence += 1;
        let mut initialize = json!({"subtype":"initialize"});
        if self.launch.is_some() {
            initialize["hooks"] = json!({"PostToolUse":[{"matcher":RESULTS,"hookCallbackIds":[RESULT_HOOK]}]});
        }
        if let Some(launch) = &self.launch {
            let mut instructions = launch.profile.instructions.clone();
            if let Some((area, _)) = &self.shared {
                instructions.push_str(&area.instructions());
            }
            initialize["appendSystemPrompt"] = json!(instructions);
        }
        self.send(json!({"type":"control_request","request_id":format!("plugness-initialize-{}",self.sequence),"request":initialize}))?;
        Ok(pid)
    }
    fn loaded_tools(&mut self, timeout: Duration) -> Result<BTreeSet<String>, Error> {
        let deadline = Instant::now() + timeout;
        loop {
            let value = self.before(deadline)?;
            if value["type"] == "system" && value["subtype"] == "init" {
                self.accept_init(&value)?;
                return Ok(self.inventory.clone().unwrap());
            }
            if value["type"] == "control_request" {
                self.permission(&value)?;
            } else if value["type"] == "control_response" {
                if value["response"]["subtype"] != "success" {
                    return Err(fail("claude_initialize_rejected"));
                }
                // MCP services connect in the background; ask again until the
                // required one has reported its tools.
                let init = loop {
                    let init = self.prime(deadline)?;
                    let service = init["mcp_servers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|s| s["name"] == "plugness")
                        .and_then(|s| s["status"].as_str());
                    match service {
                        Some("pending") => std::thread::sleep(Duration::from_millis(100)),
                        Some("connected") => break init,
                        None if self.launch.is_none() => break init,
                        _ => return Err(fail("claude_services_unavailable")),
                    }
                };
                self.accept_init(&init)?;
                self.read_effort(deadline)?;
                return Ok(self.inventory.clone().unwrap());
            } else if value["type"] != "system" {
                return Err(fail("claude_pre_admission_event"));
            }
        }
    }
    fn bind_runtime(
        &mut self,
        prepared: &crate::session_preflight::Prepared,
        session: &str,
        attempt: &str,
        owner: &str,
        store: &mut crate::sqlite_store::Store,
        clock: i64,
    ) -> Result<(), Error> {
        let received = Instant::now();
        if self
            .project
            .as_ref()
            .is_none_or(|(root, domain)| root != prepared.root() || domain != prepared.domain())
        {
            return Err(fail("claude_project_identity_mismatch"));
        }
        let loaded = self
            .inventory
            .as_ref()
            .ok_or(fail("claude_inventory_required"))?
            .iter()
            .cloned()
            .collect::<Vec<_>>();
        let id = session
            .parse()
            .map_err(|_| fail("claude_session_invalid"))?;
        let record = crate::session_record::read(prepared.root(), prepared.domain(), &id)
            .map_err(|_| fail("claude_session_record"))?;
        crate::claude_launch::remember_conversation(
            prepared.root(),
            session,
            self.host_session.as_deref().ok_or(fail("claude_session_missing"))?,
        )
        .map_err(fail)?;
        let workcell = record["workcell"]["path"]
            .as_str()
            .ok_or(fail("claude_workcell_missing"))?;
        let revision = record["live_revision_at_start"]
            .as_u64()
            .ok_or(fail("claude_revision_missing"))?;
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
        crate::claude_hook_binding::register_prepared(
            prepared,
            session,
            std::path::Path::new(workcell),
            revision,
            store,
            self.manifest
                .clone()
                .ok_or(fail("claude_manifest_missing"))?,
            &loaded,
            role,
            clock,
            &[],
        )
        .map_err(fail)?;
        let path = prepared.root().join(format!(
            ".plugness/state/sessions/{session}/hook-binding.json"
        ));
        let mut binding: Value =
            serde_json::from_slice(&std::fs::read(&path).map_err(|_| fail("claude_binding_read"))?)
                .map_err(|_| fail("claude_binding_invalid"))?;
        binding["host_session_id"] = json!(
            self.host_session
                .as_ref()
                .ok_or(fail("claude_host_session_missing"))?
        );
        crate::private_state::write(
            &path,
            &serde_json::to_vec(&binding).map_err(|_| fail("claude_binding_invalid"))?,
            true,
        )
        .map_err(|_| fail("claude_binding_write"))?;
        if let Some(container) = &self.container {
            let guard = crate::claude_container::ContainerGuard {
                child: self
                    .process
                    .as_ref()
                    .ok_or(fail("claude_not_started"))?
                    .clone(),
                session: container
                    .session
                    .as_ref()
                    .ok_or(fail("claude_not_started"))?
                    .clone(),
                workcell: workcell.into(),
                web: if container.proxy.is_some() {
                    crate::session_network::Reach::open(prepared, session, role).map_err(fail)?
                } else {
                    None
                },
            };
            self.guard = Some(
                crate::hook_invocation::register_observed(
                    prepared,
                    &id,
                    std::sync::Arc::new(guard),
                )
                .map_err(fail)?,
            );
        } else if self.sandbox.is_none() && self.launch.is_some() {
            let guard = crate::claude_file_guard::FileGuard {
                child: self
                    .process
                    .as_ref()
                    .ok_or(fail("claude_not_started"))?
                    .clone(),
                workcell: workcell.into(),
            };
            self.guard = Some(
                crate::hook_invocation::register_observed(
                    prepared,
                    &id,
                    std::sync::Arc::new(guard),
                )
                .map_err(fail)?,
            );
        }
        if self.sandbox.is_some() {
            self.guard = Some(
                crate::hook_invocation_native::NativeGuard::register(
                    prepared,
                    &id,
                    std::path::Path::new(workcell),
                    self.process
                        .as_ref()
                        .ok_or(fail("claude_not_started"))?
                        .clone(),
                )
                .map_err(fail)?,
            );
        }
        let manifest = crate::manifest_document::Manifest::from_value(
            self.manifest
                .as_ref()
                .ok_or(fail("claude_manifest_missing"))?,
        )
        .map_err(|_| fail("claude_manifest_invalid"))?;
        let managed = managed::Runtime::bind(
            prepared,
            session,
            attempt,
            owner,
            store,
            clock.saturating_add(received.elapsed().as_millis() as i64),
            manifest,
            &loaded,
            std::path::Path::new(workcell),
            self.declared_model().ok_or(fail("claude_model_missing"))?,
            self.effort.as_deref(),
            self.launch
                .as_ref()
                .is_some_and(|launch| launch.profile.effort_unsupported),
            self.resumed,
        )?;
        self.runtime = Some(Runtime {
            root: prepared.root().into(),
            domain: prepared.domain().clone(),
            session: id,
            managed,
        });
        self.observe(
            "thread/initialized",
            &json!({"model":self.model,"reasoningEffort":self.effort}),
        );
        Ok(())
    }
    fn inject(&mut self, block: &str) -> Result<(), Error> {
        let position =
            |driver: &Self| driver.runtime.as_ref().and_then(|r| r.managed.position());
        let before = position(self);
        let result = self.inject_checked(block);
        // A live change arrived before the input left. The caller reads the new
        // state and tries again with the same host.
        if result.is_err() && !self.turn_open {
            if let (Some(before), Some(after)) = (before, position(self)) {
                if before.0 != after.0 && before.1 == after.1 && !after.2 {
                    return Err(fail("live_changed"));
                }
            }
        }
        if result.is_err() {
            let _ = self.stop();
        }
        result
    }
    fn next(&mut self, timeout: Duration) -> Result<HostEvent, Error> {
        self.settle_asked()?;
        let Some(value) = self.receive(timeout)? else {
            return Ok(HostEvent::Idle);
        };
        self.observe_stream(&value);
        if value["type"] == "assistant" {
            self.refused = match value["error"].as_str() {
                None => self.refused,
                Some("authentication_failed") => Some("claude_authentication_failed"),
                Some("billing_error") => Some("claude_billing_error"),
                Some("rate_limit") => Some("claude_rate_limited"),
                Some(_) => Some("claude_api_error"),
            };
            for content in value["message"]["content"].as_array().into_iter().flatten() {
                if content["type"] == "tool_use" {
                    let name = content["name"]
                        .as_str()
                        .ok_or(fail("claude_tool_name_missing"))?;
                    let name = self.port_name(name).to_owned();
                    // A name without an equal outside is refused at the callback.
                    let input = self
                        .declared_input(&name, &content["input"])
                        .unwrap_or_else(|_| content["input"].clone());
                    if let Some(runtime) = &mut self.runtime {
                        runtime.managed.observe_call(&name, &input)?;
                    }
                }
            }
        }
        match value["type"].as_str() {
            Some("control_request") => {
                self.permission(&value)?;
                Ok(HostEvent::Idle)
            }
            Some("system") if value["subtype"] == "compact_boundary" => Ok(HostEvent::Compacted),
            Some("system") if value["subtype"] == "init" => {
                self.accept_init(&value)?;
                Ok(HostEvent::Idle)
            }
            // Progress and status reports. They carry no tool call, permission
            // or turn outcome, so nothing depends on them.
            Some(
                "system"
                | "rate_limit_event"
                | "tool_progress"
                | "tool_use_summary"
                | "keep_alive",
            ) => Ok(HostEvent::Idle),
            // Claude no longer waits for this call. An answer would be ignored,
            // and the question to the person runs out on its own.
            Some("control_cancel_request") => {
                self.asked.retain(|a| value["request_id"] != a.call.request_id.as_str());
                Ok(HostEvent::Idle)
            }
            Some("result") => {
                self.turn_open = false;
                if value["is_error"] == true || value["subtype"] != "success" {
                    return Err(fail(self.refused.take().unwrap_or("claude_turn_failed")));
                }
                let usage = &value["usage"];
                let number = |key: &str| usage[key].as_u64().ok_or(fail("claude_usage_invalid"));
                self.usage = Some(Usage {
                    input_tokens: number("input_tokens")?,
                    output_tokens: number("output_tokens")?,
                    cache_creation_input_tokens: usage["cache_creation_input_tokens"]
                        .as_u64()
                        .unwrap_or(0),
                    cache_read_input_tokens: usage["cache_read_input_tokens"].as_u64().unwrap_or(0),
                });
                if let (Some(runtime), Some(usage)) = (&mut self.runtime, &self.usage) {
                    runtime.managed.complete(usage)?;
                }
                let text = value["result"]
                    .as_str()
                    .ok_or(fail("claude_result_missing"))?;
                let output = serde_json::from_str(text).unwrap_or_else(|_| json!({"text":text}));
                Ok(HostEvent::Submitted {
                    output,
                    summary: text.chars().take(2048).collect(),
                })
            }
            Some("assistant" | "user" | "stream_event" | "control_response") => Ok(HostEvent::Idle),
            _ => Err(fail("claude_event_unsupported")),
        }
    }
    fn stop(&mut self) -> Result<(), Error> {
        let usage_result = self
            .runtime
            .as_mut()
            .map(|r| r.managed.finish_usage())
            .transpose();
        self.guard.take();
        self.outbound.take();
        self.inbound.take();
        let mut failed = false;
        if let Some(shared) = self.process.take() {
            let mut child = shared.lock().unwrap_or_else(|poison| poison.into_inner());
            let _ = child.kill();
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    _ => {
                        failed = true;
                        break;
                    }
                }
            }
            drop(child);
        }
        // The docker client above is only Claude's connection. Claude itself
        // ends with its container.
        if let Some(session) = self.container.as_mut().and_then(|c| c.session.take()) {
            let mut session = session.lock().unwrap_or_else(|poison| poison.into_inner());
            failed |= session.stop().is_err();
        }
        for worker in self.workers.drain(..) {
            if worker.join().is_err() {
                failed = true;
            }
        }
        self.runtime = None;
        usage_result?;
        if failed {
            Err(fail("claude_cleanup_failed"))
        } else {
            Ok(())
        }
    }
}
impl Drop for ClaudeDriver {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
#[cfg(test)]
#[path = "claude_driver_p2_tests.rs"]
mod p2_tests;
