//! Real app-server startup with a mandatory observed-inventory gate. Static
//! schema exports cannot supply inventory, authorize a turn, or certify sandbox
//! behavior. The existing approval Owner/Session bridge owns later execution.
use crate::{
    codex_process::{Limits, Process},
    host_launcher::Prepared,
    session_driver::{Driver, Error, HostEvent, StartContext},
};
use plugness_ir::codex_connection::Connection;
use serde_json::Value;
use std::{collections::BTreeSet, path::PathBuf, process::Command, time::Duration};
#[path = "codex_managed_runtime.rs"]
mod managed;
fn fail(reason: &'static str) -> Error {
    Error { reason }
}
/// Compiled trusted adapter only: no file path, environment variable or host
/// self-reported JSON list is implicitly accepted as loaded-tool evidence.
pub trait InventoryObserver {
    /// Close session-owned transport and persist only non-secret diagnostics.
    fn finish(&mut self) -> Result<(), Error> { Ok(()) }
    fn configure_workcell(&mut self, _path: &std::path::Path) {}
    fn configure_session(&mut self, _session: &str) -> Result<(), Error> { Ok(()) }
    /// Before the process starts: where this session's conversation is kept.
    fn prepare_session(&mut self, _session: &str, _resume: bool) -> Result<(), Error> { Ok(()) }
    /// After a turn: a later start can continue from here.
    fn keep_conversation(&mut self) -> Result<(), Error> { Ok(()) }
    /// The model and effort that the next turn asks for.
    fn configure_turn(&mut self, _model: &str, _effort: Option<&str>) -> Result<(), Error> { Ok(()) }
    fn activate(&mut self, _expected: &BTreeSet<String>) -> Result<(), Error> { Ok(()) }
    fn observe(
        &mut self,
        process: &mut Process,
        connection: &mut Connection,
        initialized: &Value,
        timeout: Duration,
    ) -> Result<BTreeSet<String>, Error>;
}
pub struct CodexDriver {
    prepared: Prepared,
    managed_directory: PathBuf,
    process: Option<Process>,
    connection: Connection,
    initialized: Option<Value>,
    observer: Option<Box<dyn InventoryObserver>>,
    observed: bool,
    inventory: BTreeSet<String>,
    runtime_manifest: Option<(crate::manifest_document::Manifest, String)>,
    runtime: Option<managed::Runtime>,
    workcell: Option<PathBuf>,
    resume: Option<String>,
    network_environment: Vec<(String, String)>,
    /// With a native gateway, Codex itself only ever talks to that gateway. The
    /// session's egress proxy then serves the tools that Core runs.
    gateway_environment: Vec<(String, String)>,
    recovery_token:Option<String>,
    inference: Option<(String, zeroize::Zeroizing<String>)>,
    project: Option<(PathBuf, plugness_types::DomainId)>,
    native_gateway: Option<String>,
    startup_session: Option<String>,
    /// The engine, and the gateway that the container reaches.
    container: Option<(crate::claude_container::Engine, std::net::SocketAddr)>,
    isolated: Option<crate::claude_container::Session>,
}
impl CodexDriver {
    pub fn new(prepared: Prepared, managed_directory: PathBuf) -> Result<Self, Error> {
        if !managed_directory.is_absolute()
            || !managed_directory.is_dir()
            || !managed_directory.join("config.toml").is_file()
        {
            return Err(fail("managed_codex_configuration_missing"));
        }
        if crate::host_launcher::executable_digest(&prepared.executable)
            .map_err(|_| fail("host_executable_unreadable"))?
            != prepared.executable_sha256
        {
            return Err(fail("host_executable_changed"));
        }
        Ok(Self {
            prepared,
            managed_directory,
            process: None,
            connection: Connection::new(),
            initialized: None,
            observer: None,
            observed: false,
            inventory: BTreeSet::new(),
            runtime_manifest: None,
            runtime: None,
            workcell: None,
            resume: None,
            network_environment: Vec::new(),
            gateway_environment: Vec::new(),
            recovery_token:None,
            inference:None,
            project:None,
            native_gateway:None,
            startup_session:None,
            container:None,
            isolated:None,
        })
    }
    /// Identity comes from the launcher, not inherited shell variables or the
    /// Workcell path. MCP uses it to load the private authenticated session.
    pub fn with_project_identity(
        mut self,
        root: PathBuf,
        domain: plugness_types::DomainId,
    ) -> Result<Self, Error> {
        if self.process.is_some() || self.runtime.is_some() {
            return Err(fail("host_already_started"));
        }
        let root = plugness_platform::DirectoryBinding::open(&root)
            .map_err(|_| fail("codex_project_invalid"))?
            .path()
            .to_path_buf();
        self.project = Some((root, domain));
        Ok(self)
    }
    pub fn with_inventory_observer(mut self, observer: Box<dyn InventoryObserver>) -> Self {
        self.observer = Some(observer);
        self
    }
    /// Codex itself then runs in a container without a network.
    pub(crate) fn with_container(mut self, container: Option<(crate::claude_container::Engine, std::net::SocketAddr)>) -> Self {
        self.container = container;
        self
    }
    /// Keep the built-in OpenAI provider and account authentication while
    /// routing Responses through a session-owned loopback gateway. This does
    /// not supply inventory or authorize model execution by itself.
    pub fn with_native_gateway(mut self, base: &str) -> Result<Self, Error> {
        let url = url::Url::parse(base).map_err(|_| fail("codex_gateway_invalid"))?;
        if self.process.is_some() || self.inference.is_some() || url.scheme() != "http"
            || !url.username().is_empty() || url.password().is_some()
            || url.query().is_some() || url.fragment().is_some()
            || url.path() != "/v1" || url.port().is_none_or(|port| port == 0)
            || url.host_str().and_then(|host| host.trim_matches(['[',']']).parse::<std::net::IpAddr>().ok())
                .is_none_or(|ip| !ip.is_loopback()) {
            return Err(fail("codex_gateway_invalid"));
        }
        let origin = url.origin().ascii_serialization();
        self.gateway_environment = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"].map(|key| (key.to_owned(), origin.clone()))
            .into_iter().chain([("NO_PROXY".to_owned(), "127.0.0.1,localhost,::1".to_owned())]).collect();
        self.native_gateway = Some(url.to_string());
        Ok(self)
    }
    pub fn with_runtime_manifest(
        mut self,
        manifest: crate::manifest_document::Manifest,
        approval_tool: String,
    ) -> Self {
        self.runtime_manifest = Some((manifest, approval_tool));
        self
    }
    pub fn direct_child_reaped(&self) -> bool {
        self.runtime.as_ref().map_or_else(
            || self.process.as_ref().is_none_or(Process::reaped),
            |r| r.reaped(),
        )
    }
}
impl Driver for CodexDriver {
    fn configure_inference_transport(&mut self,provider:&str,base_url:&str,token:&str)->Result<(),Error>{
        if self.native_gateway.is_some() { return Err(fail("inference_transport_conflict")); }
        let url=url::Url::parse(base_url).map_err(|_|fail("inference_transport_invalid"))?;
        if self.process.is_some()||provider!="openai"||url.scheme()!="http"||!url.username().is_empty()||url.password().is_some()||url.host_str().and_then(|s|s.trim_matches(['[',']']).parse::<std::net::IpAddr>().ok()).is_none_or(|ip|!ip.is_loopback())||token.len()<16||token.len()>4096||token.chars().any(char::is_control){return Err(fail("inference_transport_invalid"));}
        self.inference=Some((base_url.trim_end_matches('/').into(),zeroize::Zeroizing::new(token.into())));Ok(())
    }
    fn configure_recovery(&mut self,token:&str)->Result<bool,Error>{if self.process.is_some()||token.len()!=64||!token.bytes().all(|b|b.is_ascii_hexdigit()){return Err(fail("invalid_recovery_token"))}self.recovery_token=Some(token.into());Ok(true)}
    fn recovery_identity(
        &self,
    ) -> Result<Option<plugness_platform::process_identity::Identity>, Error> {
        self.process
            .as_ref()
            .ok_or_else(|| fail("host_not_started"))?
            .recovery_identity()
            .map_err(|_| fail("host_identity_unavailable"))
    }
    fn configure_network(&mut self, environment: &[(String, String)]) -> Result<(), Error> {
        if self.process.is_some() || self.runtime.is_some() {
            return Err(fail("host_already_started"));
        }
        self.network_environment = environment.to_vec();
        Ok(())
    }
    fn start(&mut self, context: &StartContext<'_>) -> Result<u32, Error> {
        if self.process.is_some() {
            return Err(fail("host_already_started"));
        }
        if self.runtime_manifest.is_some() && self.project.is_none() {
            return Err(fail("codex_project_identity_required"));
        }
        if !context.workcell.is_absolute() || !context.workcell.is_dir() {
            return Err(fail("workcell_missing"));
        }
        if crate::host_launcher::executable_digest(&self.prepared.executable)
            .map_err(|_| fail("host_executable_unreadable"))?
            != self.prepared.executable_sha256
        {
            return Err(fail("host_executable_changed"));
        }
        self.workcell = Some(context.workcell.to_owned());
        if let Some(observer)=&mut self.observer {
            observer.configure_workcell(context.workcell);
            observer.prepare_session(context.session_id, context.resume_session.is_some())?;
        }
        self.resume = context.resume_session.map(str::to_owned);
        let contained = self.container.is_some();
        let mut command = Command::new(&self.prepared.executable);
        command
            .args(&self.prepared.arguments)
            .arg("app-server")
            .current_dir(context.workcell)
            .env_clear();
        for key in ["SystemRoot", "WINDIR", "PATH", "TEMP", "TMP"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        if let Some(base) = &self.native_gateway {
            let inside = format!("{}/v1", crate::claude_container::API);
            let base = if contained { &inside } else { base };
            command.arg("-c").arg("model_provider=\"openai\"")
                .arg("-c").arg(format!("openai_base_url={}", serde_json::to_string(base).map_err(|_| fail("codex_gateway_invalid"))?))
                .arg("-c").arg("features.enable_request_compression=false");
            // This profile was observed with the built-in OpenAI provider.
            // Flags alone are not evidence: the outgoing inventory gate must
            // still reject unexpected native tools after a Codex update.
            for feature in ["shell_tool", "unified_exec", "goals", "multi_agent",
                "multi_agent_v2", "view_image", "image_generation", "apps", "plugins",
                "remote_plugin", "tool_suggest", "default_mode_request_user_input",
                "sleep_tool", "code_mode", "code_mode_only"] {
                command.arg("-c").arg(format!("features.{feature}=false"));
            }
        }
        if let Some((base,token))=&self.inference {
            command.arg("-c").arg("model_provider=\"eval-prepaid\"")
                .arg("-c").arg(format!("model_providers.eval-prepaid={{name=\"Evaluation prepaid proxy\",base_url={},env_key=\"PLUGNESS_EVAL_PROXY_TOKEN\",wire_api=\"responses\"}}",serde_json::to_string(&format!("{base}/v1")).map_err(|_|fail("inference_transport_invalid"))?));
            command.env("PLUGNESS_EVAL_PROXY_TOKEN",token.as_str());
            command.env("HOME",&self.managed_directory).env("USERPROFILE",&self.managed_directory);
        }
        let network = if self.native_gateway.is_some() { &self.gateway_environment } else { &self.network_environment };
        command.envs(network.iter().map(|(k, v)| (k, v)));
        // Set last: auxiliary proxy environment must never restore access to
        // the user's ordinary Codex configuration or replace the managed home.
        command.env("CODEX_HOME", &self.managed_directory)
            .env("HOME", &self.managed_directory)
            .env("USERPROFILE", &self.managed_directory);
        if let Some((root, domain)) = &self.project {
            let session: plugness_types::Name = context.session_id.parse()
                .map_err(|_| fail("codex_session_identity_invalid"))?;
            plugness_platform::DirectoryBinding::open(root)
                .map_err(|_| fail("codex_project_invalid"))?;
            // Set after ancillary transport environment so it cannot replace
            // the launcher-owned identity. No token is copied to host env:
            // the MCP process opens the session's private token itself.
            command.env("PLUGNESS_ROOT", root)
                .env("PLUGNESS_DOMAIN", domain.as_str())
                .env("PLUGNESS_SESSION", session.as_str());
        }
        if let Some(token)=&self.recovery_token{command.env("PLUGNESS_PROCESS_GROUP_TOKEN",token);}
        let arguments = command.get_args().map(|a| a.to_owned()).collect::<Vec<_>>();
        let environment = command
            .get_envs()
            .filter_map(|(k, v)| v.map(|v| (k.to_owned(), v.to_owned())))
            .collect::<Vec<_>>();
        let mut process = if let Some((engine, gateway)) = &self.container {
            let (root, _) = self.project.as_ref().ok_or_else(|| fail("codex_project_identity_required"))?;
            let record = crate::claude_container::record_path(root, context.session_id);
            let (session, process) = crate::codex_native_runtime::contained(
                engine, *gateway, context.workcell, &self.managed_directory, &arguments,
                Some(record), self.recovery_token.as_deref(),
            ).map_err(fail)?;
            self.isolated = Some(session);
            process
        } else {
            Process::spawn_contained(
                &self.prepared.executable,
                &arguments,
                context.workcell,
                &environment,
                Limits::default(),
            )
            .map_err(|_| fail("host_start_failed"))?
        };
        let initialized = crate::codex_handshake::initialize_with_experimental(
            &mut process,
            &mut self.connection,
            "plugness",
            env!("CARGO_PKG_VERSION"),
            Duration::from_secs(5),
            self.native_gateway.is_some(),
        )
        .map_err(|_| fail("host_handshake_failed"))?;
        let pid = process.child_id();
        self.initialized = Some(initialized.server);
        self.process = Some(process);
        self.startup_session = Some(context.session_id.to_owned());
        // Do not thread/start, resume, or turn/start before loaded-tool evidence.
        Ok(pid)
    }
    fn loaded_tools(&mut self, timeout: Duration) -> Result<BTreeSet<String>, Error> {
        let observer = self
            .observer
            .as_mut()
            .ok_or_else(|| fail("codex_loaded_tool_observer_unavailable"))?;
        // The lifecycle records the active attempt after start() returns.
        // Inventory authentication must retain that persisted attempt check.
        observer.configure_session(self.startup_session.as_deref().ok_or_else(||fail("host_not_started"))?)?;
        let tools = observer.observe(
            self.process
                .as_mut()
                .ok_or_else(|| fail("host_not_started"))?,
            &mut self.connection,
            self.initialized
                .as_ref()
                .ok_or_else(|| fail("host_not_initialized"))?,
            timeout,
        )?;
        if tools
            .iter()
            .any(|t| t.is_empty() || t.chars().any(char::is_control))
        {
            return Err(fail("host_tool_inventory_invalid"));
        }
        self.inventory = tools.clone();
        self.observed = true;
        Ok(tools)
    }
    fn bind_runtime(
        &mut self,
        prepared: &crate::session_preflight::Prepared,
        session: &str,
        attempt: &str,
        lease_owner: &str,
        store: &mut crate::sqlite_store::Store,
        clock: i64,
    ) -> Result<(), Error> {
        if !self.observed {
            return Err(fail("host_inventory_not_observed"));
        }
        if let Some((root, domain)) = &self.project {
            let prepared_root = plugness_platform::DirectoryBinding::open(prepared.root())
                .map_err(|_| fail("codex_project_invalid"))?;
            if prepared_root.path() != root || prepared.domain() != domain {
                return Err(fail("codex_project_identity_mismatch"));
            }
        }
        let (manifest, tool) = self
            .runtime_manifest
            .take()
            .ok_or_else(|| fail("codex_runtime_manifest_missing"))?;
        let process = self
            .process
            .take()
            .ok_or_else(|| fail("host_not_started"))?;
        let connection = std::mem::replace(&mut self.connection, Connection::new());
        self.runtime = Some(managed::Runtime::bind(
            prepared,
            session,
            attempt,
            lease_owner,
            store,
            clock,
            manifest,
            tool,
            &self.inventory,
            self.workcell
                .as_deref()
                .ok_or_else(|| fail("workcell_missing"))?,
            self.resume.as_deref(),
            process,
            connection,
            self.native_gateway.is_some(),
            &self.network_environment,
            self.container.as_ref().map(|_| crate::claude_container::WORK),
        )?);
        if let Some(observer)=&mut self.observer { observer.activate(&self.inventory)?; }
        Ok(())
    }
    fn inject(&mut self, input: &str) -> Result<(), Error> {
        if !self.observed {
            return Err(fail("host_inventory_not_observed"));
        }
        let runtime = self.runtime.as_mut().ok_or_else(|| fail("codex_runtime_not_bound"))?;
        if let Some(observer) = &mut self.observer {
            if let Some((model, effort)) = runtime.next_model()? {
                observer.configure_turn(&model, effort.as_deref())?;
            }
        }
        runtime.inject(input)
    }
    fn compact(&mut self) -> Result<(), Error> {
        self.runtime.as_mut().ok_or_else(||fail("codex_runtime_not_bound"))?.compact()
    }
    fn next(&mut self, timeout: Duration) -> Result<HostEvent, Error> {
        let event = self.runtime
            .as_mut()
            .ok_or_else(|| fail("codex_runtime_not_bound"))?
            .next(timeout)?;
        if matches!(event, HostEvent::Submitted { .. } | HostEvent::Exited) {
            if let Some(observer) = &mut self.observer {
                observer.keep_conversation()?;
            }
        }
        Ok(event)
    }
    fn stop(&mut self) -> Result<(), Error> {
        let runtime_result = self.runtime.as_mut().map_or(Ok(()), |runtime| runtime.close());
        self.connection.close();
        let process_result = self.process.as_mut().map_or(Ok(()), |process|
            process.close().map_err(|_| fail("host_close_failed")));
        let container_result = self.isolated.take().map_or(Ok(()), |mut session| session.stop().map_err(fail));
        let process_result = process_result.and(container_result);
        let evidence_result = self.observer.as_mut().map_or(Ok(()), |observer| observer.finish());
        runtime_result.and(process_result).and(evidence_result)
    }
}
impl Drop for CodexDriver {
    fn drop(&mut self) { let _ = crate::session_driver::Driver::stop(self); }
}
