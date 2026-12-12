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
    guard: Option<crate::hook_invocation::Lease>,
    inbound: Option<mpsc::Receiver<Result<Value, &'static str>>>,
    outbound: Option<mpsc::SyncSender<(Vec<u8>, mpsc::Sender<bool>)>>,
    workers: Vec<JoinHandle<()>>,
    inventory: Option<BTreeSet<String>>,
    host_session: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
    runtime: Option<Runtime>,
    network: Vec<(String, String)>,
    inference: Option<(String, String)>,
    recovery: Option<String>,
    sequence: u64,
    turn_open: bool,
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
            guard: None,
            inbound: None,
            outbound: None,
            workers: vec![],
            inventory: None,
            host_session: None,
            model: None,
            usage: None,
            runtime: None,
            network: vec![],
            inference: None,
            recovery: None,
            sequence: 0,
            turn_open: false,
            resumed: false,
        })
    }
    pub fn with_sandbox(mut self, sandbox: Box<dyn crate::output_check_command::Sandbox>) -> Self {
        self.sandbox = Some(sandbox);
        self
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
        None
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
    fn set_model(&mut self, model: &str, timeout: Duration) -> Result<(), Error> {
        self.sequence += 1;
        let request_id = format!("plugness-model-{}", self.sequence);
        self.send(json!({"type":"control_request","request_id":request_id,"request":{"subtype":"set_model","model":model}}))?;
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or(fail("claude_model_ack_timeout"))?;
            let value = self
                .receive(remaining)?
                .ok_or(fail("claude_model_ack_timeout"))?;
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
                return Err(fail("claude_model_ack_mismatch"));
            }
            if value["response"]["subtype"] != "success" {
                return Err(fail("claude_model_rejected"));
            }
            self.model = Some(model.into());
            return Ok(());
        }
    }
    fn inject_checked(&mut self, block: &str) -> Result<(), Error> {
        if self.runtime.is_none() || self.inventory.is_none() || self.turn_open {
            return Err(fail("claude_not_admitted_or_turn_open"));
        }
        let pending = self.runtime.as_mut().unwrap().managed.prepare(block)?;
        if self.model.as_deref() != Some(pending.model.as_str()) {
            self.set_model(&pending.model, Duration::from_secs(5))?;
        }
        let input = self.runtime.as_mut().unwrap().managed.commit(pending)?;
        self.send(json!({"type":"user","message":{"role":"user","content":input},"parent_tool_use_id":null,"session_id":self.host_session.as_deref().ok_or(fail("claude_session_missing"))?}))?;
        self.turn_open = true;
        Ok(())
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
            if !tools.insert(name.to_owned()) {
                return Err(fail("claude_inventory_duplicate"));
            }
        }
        self.inventory = Some(tools);
        self.host_session = Some(session.into());
        self.model = Some(model.into());
        Ok(())
    }
    fn permission(&mut self, value: &Value) -> Result<(), Error> {
        let request_id = value["request_id"]
            .as_str()
            .filter(|s| s.len() <= 256)
            .ok_or(fail("claude_control_id"))?
            .to_owned();
        let request = &value["request"];
        let mut answer = json!({"behavior":"deny","message":"PLG-9001 unsupported or unadmitted permission request"});
        if request["subtype"] == "can_use_tool" {
            if let (Some(runtime), Some(manifest), Some(host_session)) =
                (&self.runtime, &self.manifest, &self.host_session)
            {
                let parsed = crate::manifest_document::Manifest::from_value(manifest)
                    .map_err(|_| fail("claude_manifest_invalid"))?;
                let fields = parsed
                    .payload_fields
                    .get("PreToolUse")
                    .ok_or(fail("claude_payload_mapping_missing"))?;
                let mut payload = json!({});
                for (field, value) in [
                    ("session_id", json!(host_session)),
                    ("tool_name", request["tool_name"].clone()),
                    ("tool_input", request["input"].clone()),
                ] {
                    let pointer = fields
                        .get(field)
                        .ok_or(fail("claude_payload_mapping_missing"))?;
                    crate::claude_stream_fields::insert(&mut payload, pointer, value)
                        .map_err(fail)?;
                }
                let clock = crate::ipc_runtime::unix_millis().map_err(|_| fail("claude_clock"))?;
                let reply = crate::claude_hook_binding::handle(
                    &runtime.root,
                    &runtime.domain,
                    &runtime.session,
                    "PreToolUse",
                    &serde_json::to_vec(&payload).map_err(|_| fail("claude_payload_invalid"))?,
                    clock,
                );
                if reply.exit_code == 0
                    && reply.value["hookSpecificOutput"]["permissionDecision"] == "allow"
                {
                    answer = json!({"behavior":"allow","updatedInput":request["input"]});
                } else {
                    answer = json!({"behavior":"deny","message":reply.value["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap_or("PLG-9001 approval is not committed")});
                }
            }
        }
        self.send(json!({"type":"control_response","response":{"subtype":"success","request_id":request_id,"response":answer}}))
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
        self.network = env.to_vec();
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
            [
                "--print",
                "--verbose",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
            ]
            .into_iter()
            .map(Into::into),
        );
        if let Some(session) = context.resume_session {
            args.extend(["--resume".into(), session.into()]);
        }
        let mut env = Vec::new();
        for key in ["SystemRoot", "WINDIR", "PATH", "TEMP", "TMP"] {
            if let Some(value) = std::env::var_os(key) {
                env.push((key.into(), value));
            }
        }
        if let Some((base, token)) = &self.inference {
            env.push(("ANTHROPIC_BASE_URL".into(), base.into()));
            env.push(("ANTHROPIC_API_KEY".into(), token.into()));
        }
        env.push(("HOME".into(), self.managed.as_os_str().to_owned()));
        env.push(("USERPROFILE".into(), self.managed.as_os_str().to_owned()));
        env.push((
            "CLAUDE_CONFIG_DIR".into(),
            self.managed.as_os_str().to_owned(),
        ));
        env.push(("PLUGNESS_SESSION".into(), context.session_id.into()));
        env.push(("PLUGNESS_ROOT".into(), project.as_os_str().to_owned()));
        env.push(("PLUGNESS_DOMAIN".into(), domain.as_str().into()));
        for (key, value) in &self.network {
            env.push((key.into(), value.into()));
        }
        if let Some(token) = &self.recovery {
            env.push(("PLUGNESS_PROCESS_GROUP_TOKEN".into(), token.into()));
        }
        let mut child = if let Some(sandbox) = self.sandbox.as_mut() {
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
        self.send(json!({"type":"control_request","request_id":format!("plugness-initialize-{}",self.sequence),"request":{"subtype":"initialize"}}))?;
        Ok(pid)
    }
    fn loaded_tools(&mut self, timeout: Duration) -> Result<BTreeSet<String>, Error> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline
                .checked_duration_since(Instant::now())
                .ok_or(fail("claude_inventory_timeout"))?;
            let value = self
                .receive(left)?
                .ok_or(fail("claude_inventory_timeout"))?;
            if value["type"] == "system" && value["subtype"] == "init" {
                self.accept_init(&value)?;
                return Ok(self.inventory.clone().unwrap());
            }
            if value["type"] == "control_request" {
                self.permission(&value)?;
            } else if value["type"] != "control_response" {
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
            clock,
            manifest,
            &loaded,
            std::path::Path::new(workcell),
            self.model.as_deref().ok_or(fail("claude_model_missing"))?,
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
            &json!({"model":self.model,"reasoningEffort":null}),
        );
        Ok(())
    }
    fn inject(&mut self, block: &str) -> Result<(), Error> {
        let result = self.inject_checked(block);
        if result.is_err() {
            let _ = self.stop();
        }
        result
    }
    fn next(&mut self, timeout: Duration) -> Result<HostEvent, Error> {
        let Some(value) = self.receive(timeout)? else {
            return Ok(HostEvent::Idle);
        };
        self.observe_stream(&value);
        if value["type"] == "assistant" {
            if let Some(runtime) = &mut self.runtime {
                for content in value["message"]["content"].as_array().into_iter().flatten() {
                    if content["type"] == "tool_use" {
                        runtime.managed.observe_call(
                            content["name"]
                                .as_str()
                                .ok_or(fail("claude_tool_name_missing"))?,
                            &content["input"],
                        )?;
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
            Some("result") => {
                self.turn_open = false;
                if value["is_error"] == true || value["subtype"] != "success" {
                    return Err(fail("claude_turn_failed"));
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
