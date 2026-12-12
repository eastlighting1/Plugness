//! Native Codex bootstrap uses an authenticated, non-forwarding transport.
//! The later session independently observes its full configured MCP inventory.
use crate::{codex_driver::{CodexDriver,InventoryObserver}, codex_native_gateway::Gateway,
    codex_native_home::{Credentials,ManagedHome,Config}, codex_process::{Process,Poll,Limits},
    native_launcher::Candidate, session_driver::Error};
use plugness_ir::{codex_connection::{Connection,Event},codex_wire::Message};
use serde_json::{Value,json};
use std::{collections::BTreeSet,path::{Path,PathBuf},time::{Duration,Instant}};

fn fail(reason: &'static str) -> Error { Error { reason } }
pub fn selected(candidate: &Candidate<'_>) -> Result<(String,Option<String>,Value), &'static str> {
    let resources = candidate.document["resources"].as_array().ok_or("codex_resources")?;
    let blueprint = &resources.iter().find(|r| r["kind"]=="Blueprint" && r["name"]==candidate.blueprint.as_str()).ok_or("codex_blueprint")?["spec"];
    let project = &resources.iter().find(|r| r["kind"]=="Project").ok_or("codex_project")?["spec"];
    let class = blueprint["class"].as_str().unwrap_or("standard");
    let model = project["classes"][class]["model"].as_str().ok_or("codex_class_model")?.to_owned();
    let effort = project["classes"][class]["effort"].as_str().map(str::to_owned);
    let wanted: BTreeSet<_> = blueprint["tools"].as_array().ok_or("codex_blueprint_tools")?.iter()
        .map(|t| t.as_str().ok_or("codex_blueprint_tools")).collect::<Result<_,_>>()?;
    if wanted.is_empty() || wanted.iter().any(|t| !matches!(*t,"Read"|"apply_patch")) { return Err("codex_native_tool_unsupported"); }
    let definitions = Value::Array(crate::codex_file_tools::definitions().as_array().unwrap().iter()
        .filter(|d| wanted.contains(d["name"].as_str().unwrap())).cloned().collect());
    Ok((model,effort,definitions))
}
fn parent(root: &Path) -> Result<PathBuf,&'static str> {
    let mut binding = plugness_platform::DirectoryBinding::open(root).map_err(|_|"codex_project_path")?;
    for name in [".plugness","state","codex-runtime"] {
        let path = binding.path().join(name);
        match std::fs::create_dir(&path) { Ok(())=>(), Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>(), Err(_)=>return Err("codex_runtime_directory") }
        binding = binding.open_source_directory(name).map_err(|_|"codex_runtime_directory")?;
    }
    Ok(binding.path().to_owned())
}
pub(crate) fn temporary_parent(project:&Path)->Result<PathBuf,&'static str> {
    let project=plugness_platform::DirectoryBinding::open(project).map_err(|_|"codex_project_path")?;
    let temporary_path=std::env::temp_dir().canonicalize().map_err(|_|"codex_temporary_parent")?;
    let temporary=plugness_platform::DirectoryBinding::open(&temporary_path).map_err(|_|"codex_temporary_parent")?;
    if temporary.path().starts_with(project.path()) {return Err("codex_temporary_parent_in_project");}
    // ManagedHome creates a random owner-private child. Never retain a binding
    // beneath project state: it prevents atomic active.json replacement on Windows.
    Ok(temporary.path().to_owned())
}
fn account_sources() -> Result<(PathBuf,PathBuf), &'static str> {
    let base = std::env::var_os("CODEX_HOME").map(PathBuf::from).filter(|p|p.is_absolute())
        .or_else(||std::env::var_os("USERPROFILE").or_else(||std::env::var_os("HOME")).map(|p|PathBuf::from(p).join(".codex")))
        .ok_or("codex_account_home_missing")?;
    let catalog = ["models_cache.codex_work_desktop.json","models_cache.json"].into_iter()
        .map(|name|base.join(name)).find(|p|p.is_file()).ok_or("codex_model_catalog_missing")?;
    Ok((base.join("auth.json"),catalog))
}
struct NativeObserver {
    gateway: Gateway,
    home: ManagedHome,
    model: String,
    effort: Option<String>,
    definitions: Value,
    workcell: PathBuf,
    managed: bool,
    project: PathBuf,
    domain: plugness_types::DomainId,
    service_configured: bool,
    observed: Option<crate::codex_inventory_wire::Inventory>,
    egress_probe: Option<crate::host_probe::Observation>,
    evidence_path: PathBuf,
    evidence_context: Value,
    evidence_finished: bool,
    gateway_activated: bool,
}
impl NativeObserver {
    fn create(candidate: &Candidate<'_>, core: Option<&Path>) -> Result<Self,&'static str> {
        let (model,effort,definitions) = selected(candidate)?;
        let evidence_parent = parent(candidate.request.project_root)?;
        let temporary_parent = temporary_parent(candidate.request.project_root)?;
        let (auth,catalog) = account_sources()?;
        let credentials = Credentials::load(&auth)?;
        let gateway = Gateway::start(&temporary_parent,credentials.authorization(),Duration::from_secs(120))?;
        let egress_probe=Some(gateway.probe_forbidden_egress(credentials.authorization())?);
        let home = ManagedHome::create(&temporary_parent,&credentials,&catalog,Config {
            model:&model,gateway_base:&gateway.base_url(),core_executable:None })?;
        let evidence_path=evidence_parent.join(format!("gateway-{}.json",home.path().file_name()
            .and_then(|v|v.to_str()).ok_or("codex_evidence_path")?));
        let evidence_context=json!({"phase":if core.is_some(){"managed-session"}else{"qualification"},
            "snapshot":candidate.snapshot.as_str(),"host_version":candidate.host.version,
            "host_sha256":candidate.host.executable_sha256,"model":model});
        Ok(Self {gateway,home,model,effort,definitions,workcell:candidate.request.project_root.to_owned(),managed:core.is_some(),
            project:candidate.request.project_root.to_owned(),domain:candidate.request.domain.parse().map_err(|_|"codex_domain")?,service_configured:false,observed:None,egress_probe,
            evidence_path,evidence_context,evidence_finished:false,gateway_activated:false})
    }
    fn observe_request(&mut self,process:&mut Process,connection:&mut Connection,timeout:Duration)
        -> Result<(Value,crate::codex_inventory_wire::Inventory), &'static str> {
        if self.managed && !self.service_configured {return Err("codex_services_not_configured");}
        let deadline=Instant::now()+timeout;
        let thread=rpc(process,connection,"thread/start",json!({"cwd":self.workcell,"model":self.model,
            "modelProvider":"openai","approvalPolicy":"never","approvalsReviewer":"user","sandbox":"read-only",
            "dynamicTools":self.definitions}),deadline)?;
        let id=thread["thread"]["id"].as_str().ok_or("codex_bootstrap_thread")?;
        let mut params=json!({"threadId":id,"input":[{"type":"text","text":"Plugness startup inventory capture only. Do not execute tools. This request is intercepted locally and never sent to a model."}]});
        if let Some(effort)=&self.effort {params["effort"]=json!(effort);}
        let start=connection.request("turn/start",Some(params)).map_err(|_|"codex_bootstrap_protocol")?;
        let Message::Request{id:start_id,..}=&start else{unreachable!()}; let start_id=start_id.clone();
        process.send(&start).map_err(|_|"codex_bootstrap_transport")?;
        let mut acknowledged=false;
        let mut terminal=false;
        while Instant::now()<deadline {
            match process.poll(Duration::from_millis(50)).map_err(|_|"codex_bootstrap_transport")? {
                Poll::Idle=>(),Poll::Closed=>return Err("codex_bootstrap_exited"),
                Poll::Message(message)=>match connection.receive(*message).map_err(|_|"codex_bootstrap_protocol")? {
                    Event::Notification{method,params,..} if method=="turn/completed" => {
                        if params.as_ref().and_then(|p|p["threadId"].as_str())==Some(id) {terminal=true;}
                    }
                    Event::Response{id,result,..} if id==start_id=> {result.map_err(|_|"codex_bootstrap_rpc_error")?;acknowledged=true;}
                    Event::ServerRequest{..}=>return Err("codex_bootstrap_tool_request"),
                    _=>(),
                }
            }
            if terminal && acknowledged {break;}
        }
        if !terminal || !acknowledged {return Err("codex_bootstrap_timeout");}
        let inventory=self.gateway.observed()?.ok_or("codex_bootstrap_inventory_missing")?;
        if self.gateway.stats()?.model_requests_forwarded!=0 {return Err("codex_bootstrap_forwarded");}
        rpc(process,connection,"thread/archive",json!({"threadId":id}),deadline)?;
        Ok((thread,inventory))
    }
}
impl InventoryObserver for NativeObserver {
    fn configure_session(&mut self,session:&str)->Result<(),Error> {
        if !self.managed || self.service_configured || self.observed.is_some() {return Err(fail("codex_service_configuration_state"));}
        let services=crate::codex_service_tools::inventory(&self.project,&self.domain,session).map_err(fail)?;
        let services=services.as_array().ok_or_else(||fail("codex_service_definitions"))?;
        self.definitions.as_array_mut().ok_or_else(||fail("codex_service_definitions"))?.extend(services.iter().cloned());
        self.service_configured=true;
        Ok(())
    }
    fn finish(&mut self)->Result<(),Error> {
        if self.evidence_finished {return Ok(());}
        self.gateway.close().map_err(fail)?;
        let mut evidence=self.evidence_context.clone();
        evidence["gateway"]=self.gateway.stats().map_err(fail)?.evidence();
        evidence["inventory_observed"]=json!(self.observed.is_some());
        evidence["observed_tools"]=json!(self.gateway.observed().map_err(fail)?.map(|inventory|inventory.endpoints));
        evidence["gateway_activated"]=json!(self.gateway_activated);
        let bytes=serde_json::to_vec_pretty(&evidence).map_err(|_|fail("codex_evidence_encode"))?;
        // Unique immutable sibling under the still-bound runtime parent. No
        // replacement/rename while Windows ancestry handles remain held.
        let mut file=std::fs::OpenOptions::new().write(true).create_new(true)
            .open(&self.evidence_path).map_err(|_|fail("codex_evidence_publish"))?;
        let published=std::io::Write::write_all(&mut file,&bytes).and_then(|_|file.sync_all());
        drop(file);
        if published.is_err() {
            let _=std::fs::remove_file(&self.evidence_path);
            return Err(fail("codex_evidence_publish"));
        }
        self.evidence_finished=true;
        Ok(())
    }
    fn configure_workcell(&mut self,path:&Path) {self.workcell=path.to_owned();}
    fn observe(&mut self,process:&mut Process,connection:&mut Connection,_:&Value,timeout:Duration)->Result<BTreeSet<String>,Error> {
        let (_,inventory)=self.observe_request(process,connection,timeout).map_err(fail)?;
        let tools=governed(&inventory).map_err(fail)?;
        self.observed=Some(inventory);
        Ok(tools)
    }
    fn activate(&mut self,expected:&BTreeSet<String>)->Result<(),Error> {
        let inventory=self.observed.as_ref().ok_or_else(||fail("codex_native_not_observed"))?;
        if &governed(inventory).map_err(fail)?!=expected {return Err(fail("codex_native_inventory_mismatch"));}
        self.gateway.activate(inventory).map_err(fail)?;
        self.gateway_activated=true;
        Ok(())
    }
}
/// Codex-owned user-input is a protocol control, never file or service authority.
/// It stays in the hashed transport inventory; unsupported control requests are
/// rejected by Owner. Core services use compiled flat dynamic definitions;
/// native MCP resource helpers and aliased endpoints remain forbidden.
fn governed(inventory:&crate::codex_inventory_wire::Inventory)->Result<BTreeSet<String>, &'static str> {
    let mut tools=BTreeSet::new();
    for name in &inventory.endpoints {
        if name=="request_user_input" {continue;}
        if !matches!(name.as_str(),"Read"|"apply_patch") && !plugness_ir::tool_exposure::MCP_TOOLS.contains(&name.as_str()) {
            return Err("codex_native_unexpected_tool");
        }
        let tool=name.as_str();
        if !tools.insert(tool.to_owned()) {return Err("codex_native_ambiguous_tool");}
    }
    if tools.is_empty(){return Err("codex_native_empty_tools");} Ok(tools)
}
fn rpc(process:&mut Process,connection:&mut Connection,method:&str,params:Value,deadline:Instant)->Result<Value,&'static str> {
    let message=connection.request(method,Some(params)).map_err(|_|"codex_bootstrap_protocol")?;
    let Message::Request{id,..}=&message else{unreachable!()};let expected=id.clone();
    process.send(&message).map_err(|_|"codex_bootstrap_transport")?;
    while Instant::now()<deadline {
        match process.poll(Duration::from_millis(50)).map_err(|_|"codex_bootstrap_transport")? {
            Poll::Idle=>(),Poll::Closed=>return Err("codex_bootstrap_exited"),
            Poll::Message(message)=>match connection.receive(*message).map_err(|_|"codex_bootstrap_protocol")? {
                Event::Response{id,result,..} if id==expected=>return result.map_err(|_|"codex_bootstrap_rpc_error"),
                Event::ServerRequest{..}=>return Err("codex_bootstrap_tool_request"),_=>(),
            }
        }
    } Err("codex_bootstrap_timeout")
}
// Only fixed classifications escape: never raw stderr, paths or protocol bodies.
fn initialize_failure(error:&crate::codex_handshake::Error, stderr:&[u8])->&'static str {
    let message=String::from_utf8_lossy(stderr).to_ascii_lowercase();
    if message.contains("approval_policy") && message.contains("no longer supported") {return "codex_initialize_approval_policy_unsupported";}
    if message.contains("access is denied") || message.contains("permission denied") {return "codex_initialize_permission_denied";}
    if message.contains("model_catalog") || message.contains("model catalog") {return "codex_initialize_model_catalog";}
    if message.contains("error loading config") || message.contains("error parsing") || message.contains("toml") {return "codex_initialize_config";}
    if let Some(transport)=&error.transport {
        return match &transport.cause {
            crate::codex_process::Failure::Timeout=>"codex_initialize_timeout",
            crate::codex_process::Failure::Closed=>"codex_initialize_closed",
            crate::codex_process::Failure::Io(_)=>"codex_initialize_stdio",
            _=>"codex_initialize_transport",
        };
    }
    if error.protocol.is_some() {return "codex_initialize_protocol";}
    match error.cause {
        "handshake_timeout"=>"codex_initialize_timeout",
        "handshake_eof"=>"codex_initialize_eof",
        "request_before_initialized"=>"codex_initialize_early_request",
        _=>"codex_bootstrap_initialize",
    }
}
pub fn qualify(candidate:&Candidate<'_>)->Result<crate::codex_native_factory::Observed,&'static str> {
    let mut observer=NativeObserver::create(candidate,None)?;
    let mut environment=Vec::new();
    for key in ["SystemRoot","WINDIR","PATH","TEMP","TMP"] {if let Some(v)=std::env::var_os(key){environment.push((key.into(),v));}}
    for key in ["CODEX_HOME","HOME","USERPROFILE"] {environment.push((key.into(),observer.home.path().as_os_str().to_owned()));}
    for key in ["HTTP_PROXY","HTTPS_PROXY","ALL_PROXY"] {environment.push((key.into(),observer.gateway.base_url().into()));}
    environment.push(("NO_PROXY".into(),"127.0.0.1,localhost,::1".into()));
    let mut arguments=candidate.host.arguments.clone();arguments.push("app-server".into());
    let mut process=Process::spawn_contained(&candidate.host.executable,&arguments,&observer.workcell,&environment,Limits::default()).map_err(|_|"codex_bootstrap_spawn")?;
    let mut connection=Connection::new();
    let result=(|| {
        let initialized=crate::codex_handshake::initialize_with_experimental(&mut process,&mut connection,"plugness",env!("CARGO_PKG_VERSION"),Duration::from_secs(10),true).map_err(|error|initialize_failure(&error,&process.stderr_bytes()))?;
        let (thread,inventory)=observer.observe_request(&mut process,&mut connection,Duration::from_secs(45))?;
        let request=observer.gateway.observed_request()?.ok_or("codex_bootstrap_inventory_missing")?;
        crate::codex_native_factory::Observed::from_runtime(&candidate.host,&candidate.manifest,&candidate.snapshot,
            &initialized.server,&thread,&inventory,request["model"].as_str().ok_or("codex_bootstrap_model")?,request["reasoning"]["effort"].as_str(),
            &observer.model,observer.effort.as_deref(),observer.home.path(),observer.gateway.stats()?.model_requests_forwarded,
            observer.egress_probe.take().ok_or("codex_egress_probe_missing")?)
    })();
    let mut publication=None;
    if let (Ok(stats),Some(parent))=(observer.gateway.stats(),observer.evidence_path.parent()) {
        let evidence=json!({"ok":result.is_ok(),"reason":result.as_ref().err(),"host_version":candidate.host.version,
            "host_sha256":candidate.host.executable_sha256,"model":observer.model,
            "model_requests_forwarded":stats.model_requests_forwarded,"metadata_requests_forwarded":stats.metadata_requests_forwarded,
            "last_upstream_status":stats.last_upstream_status,"last_gateway_failure":stats.last_failure,
            "observed_tools":observer.gateway.observed().ok().flatten().map(|v|v.endpoints)});
        let bytes=serde_json::to_vec_pretty(&evidence).map_err(|_|"codex_evidence_encode")?;
        publication=Some((parent.join("last-qualification.json"),bytes));
    }
    process.close().map_err(|_|"codex_bootstrap_cleanup")?;
    drop(process);
    // Child is reaped before private home cleanup; ancestry handles are released
    // before same-directory evidence publication on Windows.
    drop(observer);
    let (path,bytes)=publication.ok_or("codex_evidence_unavailable")?;
    if crate::atomic_file::replace(&path,&bytes).is_err() && result.is_ok() {
        return Err("codex_evidence_write");
    }
    result
}

pub(crate) fn workcell_file_inventory(root:&Path)->Result<Vec<String>, &'static str> {
    let root=plugness_platform::DirectoryBinding::open(root).map_err(|_|"codex_workcell_inventory")?;
    let mut pending=vec![(root,String::new())];let mut files=Vec::new();let mut visited=0;
    while let Some((directory,prefix))=pending.pop() {
        for item in std::fs::read_dir(directory.path()).map_err(|_|"codex_workcell_inventory")? {
            let item=item.map_err(|_|"codex_workcell_inventory")?;visited+=1;
            if visited>4096 {return Err("codex_workcell_inventory_limit");}
            let name=item.file_name().into_string().map_err(|_|"codex_workcell_inventory")?;
            if name.eq_ignore_ascii_case(".git")||name.eq_ignore_ascii_case(".plugness"){continue;}
            let kind=item.file_type().map_err(|_|"codex_workcell_inventory")?;
            let path=if prefix.is_empty(){name.clone()}else{format!("{prefix}/{name}")};
            if kind.is_dir(){pending.push((directory.open_source_directory(&name).map_err(|_|"codex_workcell_inventory")?,path));}
            else if kind.is_file(){files.push(path);}
        }
    }
    files.sort();Ok(files)
}
pub fn driver(candidate:&Candidate<'_>,core:&Path)->Result<CodexDriver,&'static str> {
    let observer=NativeObserver::create(candidate,Some(core))?;
    let environment=vec![("HTTP_PROXY".into(),observer.gateway.base_url()),("HTTPS_PROXY".into(),observer.gateway.base_url()),
        ("ALL_PROXY".into(),observer.gateway.base_url()),("NO_PROXY".into(),"127.0.0.1,localhost,::1".into())];
    let host=crate::host_launcher::Prepared{executable:candidate.host.executable.clone(),executable_sha256:candidate.host.executable_sha256.clone(),version:candidate.host.version.clone(),arguments:candidate.host.arguments.clone()};
    let mut driver=CodexDriver::new(host,observer.home.path().to_owned()).map_err(|e|e.reason)?
        .with_native_gateway(&observer.gateway.responses_url()).map_err(|e|e.reason)?
        .with_project_identity(candidate.request.project_root.to_owned(),candidate.request.domain.parse().map_err(|_|"codex_domain")?).map_err(|e|e.reason)?
        .with_runtime_manifest(crate::manifest_document::Manifest::from_value(candidate.manifest.manifest.replay_source()).map_err(|_|"codex_manifest_invalid")?,"Read".into())
        .with_inventory_observer(Box::new(observer));
    crate::session_driver::Driver::configure_network(&mut driver,&environment).map_err(|e|e.reason)?;
    Ok(driver)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initialization_diagnostics_never_return_process_text() {
        let error=crate::codex_handshake::Error {cause:"handshake_eof",transport:None,protocol:None,cleanup:None};
        assert_eq!(initialize_failure(&error,b"Permission denied: synthetic-secret/path"),"codex_initialize_permission_denied");
        assert_eq!(initialize_failure(&error,b"Error loading config synthetic-secret"),"codex_initialize_config");
        assert_eq!(initialize_failure(&error,b"Error: approval_policy = untrusted is no longer supported; remove this setting"),"codex_initialize_approval_policy_unsupported");
        assert_eq!(initialize_failure(&error,b"unrecognized synthetic-secret"),"codex_initialize_eof");
    }
    fn inventory(names: &[&str]) -> crate::codex_inventory_wire::Inventory {
        crate::codex_inventory_wire::parse(&json!({"tools": names.iter().map(|name|
            json!({"type":"function","name":name,"description":"Synthetic definition",
                "parameters":{"type":"object","properties":{}}}))
            .collect::<Vec<_>>()})).unwrap()
    }
    #[test]
    fn protocol_control_stays_in_transport_hash_but_not_governed_authority() {
        let raw = inventory(&["Read", "request_user_input"]);
        let without_control = inventory(&["Read"]);
        assert_eq!(governed(&raw).unwrap(), BTreeSet::from(["Read".into()]));
        assert_eq!(governed(&raw).unwrap(), governed(&without_control).unwrap());
        assert_ne!(raw.schema_sha256, without_control.schema_sha256);
        assert!(raw.tool_hashes.contains_key("request_user_input"));
        assert_eq!(governed(&inventory(&["request_user_input"])), Err("codex_native_empty_tools"));
    }
    #[test]
    fn only_compiled_flat_service_names_are_governed() {
        let mut names = vec!["Read".to_owned(), "apply_patch".to_owned()];
        names.extend(plugness_ir::tool_exposure::MCP_TOOLS.iter().map(|tool| tool.to_string()));
        let raw = inventory(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let mut expected = BTreeSet::from(["Read".into(), "apply_patch".into()]);
        expected.extend(plugness_ir::tool_exposure::MCP_TOOLS.iter().map(|tool| tool.to_string()));
        assert_eq!(governed(&raw).unwrap(), expected);
        assert!(raw.endpoints.contains("plugness_status"));
        assert!(!raw.endpoints.contains("mcp__plugness__plugness_status"));
    }
    #[test]
    fn native_executors_foreign_names_and_colliding_aliases_are_rejected() {
        for unexpected in ["exec_command", "write_stdin", "shell_command", "create_goal",
            "list_mcp_resources", "list_mcp_resource_templates", "read_mcp_resource",
            "mcp__other__plugness_status", "mcp__plugness__unknown",
            "mcp__plugness__Read", "mcp__plugness__apply_patch", "mcp__plugness__request_user_input"] {
            assert!(governed(&inventory(&["Read", unexpected])).is_err(), "{unexpected}");
        }
        assert!(governed(&inventory(&["mcp__plugness__plugness_status", "plugness_status"])).is_err());
        let namespace = crate::codex_inventory_wire::parse(&json!({"tools":[{"type":"namespace","name":"functions","tools":[
            {"type":"function","name":"exec","parameters":{"type":"object"}}
        ]}]})).unwrap();
        assert_eq!(governed(&namespace), Err("codex_native_unexpected_tool"));
    }
}
