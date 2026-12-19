//! Core-owned dynamic service adapter. Uses the same session token, role,
//! schemas and authenticated service boundary as MCP stdio; never operator auth.
use serde_json::{json, Value};
use std::{io::Read, path::Path, sync::Arc};
use plugness_ir::tool_exposure::Session;
use plugness_types::DomainId;

pub fn definitions(blueprint: &Value, exposure: Session) -> Result<Value, &'static str> {
    let server = crate::mcp_server::Server::new(blueprint, exposure)?;
    Ok(dynamic_definitions(&server))
}
fn dynamic_definitions(server: &crate::mcp_server::Server) -> Value {
    Value::Array(server.tools().as_array().expect("compiled catalog").iter().map(|tool|
        json!({"type":"function","name":tool["name"],"description":tool["description"].as_str()
            .filter(|text|!text.trim().is_empty()).unwrap_or_else(||description(tool["name"].as_str().expect("compiled name"))),
            "inputSchema":tool["inputSchema"]})).collect())
}
fn description(name:&str)->&'static str {
    match name {
        "plugness_accept"=>"Accept a completed delegated task through the authenticated Plugness coordinator.",
        "plugness_cancel"=>"Cancel a delegated task within the authenticated coordinator's task tree.",
        "plugness_control"=>"Stop, pause, resume, steer or change the Class of a running Sub-agent of this session.",
        "plugness_collect"=>"Collect results from delegated tasks within the authenticated session's task tree.",
        "plugness_delegate"=>"Delegate a task to an allowed Blueprint under the current session's policy and budget. To give it the content of an earlier result, put the artifact key from plugness_collect in task.inputs.",
        "plugness_hub_send"=>"Send a scoped coordination message through the authenticated Plugness Hub.",
        "plugness_knowledge_search"=>"Search the knowledge index pinned to the authenticated Plugness session.",
        "plugness_link"=>"Ask one Agent of links.allow and wait for its answer.",
        "plugness_note_append"=>"Append a note to the session's authorized shared notes under Plugness policy.",
        "plugness_read"=>"Query the Plugness Reader within the authenticated session's configured domain.",
        "plugness_report_done"=>"Report completion of the current authenticated subordinate task. Then end the turn with the final result: Plugness checks and delivers it.",
        "plugness_request_changes"=>"Request changes to a delegated task within the authenticated coordinator's task tree. To give it the content of a new result, put the artifact key from plugness_collect in changes.inputs.",
        "plugness_status"=>"Read task status within the authenticated Plugness session's task tree.",
        _=>unreachable!("compiled service catalog must have a description"),
    }
}
struct Bound {
    server: crate::mcp_server::Server,
    registry: Arc<crate::agent_auth::Registry>,
    token: zeroize::Zeroizing<Vec<u8>>,
    store: crate::sqlite_store::Store,
    connectors: Vec<Value>,
}
fn bound(root: &Path, domain: &DomainId, session: &str) -> Result<Bound, &'static str> {
    let name: plugness_types::Name = session.parse().map_err(|_|"codex_service_unauthorized")?;
    let record = crate::session_record::read(root,domain,&name).map_err(|_|"codex_service_unauthorized")?;
    let private = plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(
        &root.join(format!(".plugness/state/sessions/{session}")))).map_err(|_|"codex_service_unauthorized")?;
    let mut token=zeroize::Zeroizing::new(Vec::new());
    private.open_file("agent.token").map_err(|_|"codex_service_unauthorized")?
        .take(65).read_to_end(&mut token).map_err(|_|"codex_service_unauthorized")?;
    if token.len()!=64 {return Err("codex_service_unauthorized");}
    drop(private);
    let registry=Arc::new(crate::agent_auth::Registry::for_project(root,domain));
    registry.authenticate_inventory(session,std::str::from_utf8(&token).map_err(|_|"codex_service_unauthorized")?)
        .map_err(|_|"codex_service_unauthorized")?;
    let digest=record["snapshot_id"].as_str().ok_or("codex_service_snapshot")?.parse().map_err(|_|"codex_service_snapshot")?;
    let ir=crate::session_snapshot::load_record(root,&record,&digest).map_err(|_|"codex_service_snapshot")?;
    let blueprint=ir["resources"].as_array().and_then(|r|r.iter().find(|r|
        r["kind"]=="Blueprint" && r["name"]==record["blueprint"]))
        .map(|r|&r["spec"]).ok_or("codex_service_blueprint")?;
    let store=crate::sqlite_store::Store::open(root,domain,Default::default()).map_err(|_|"codex_service_store")?;
    let parent:Option<String>=store.connection.query_row(
        "SELECT parent_task_id FROM tasks WHERE domain=?1 AND task_id=?2",
        rusqlite::params![domain.as_str(),record["task_id"].as_str()],|r|r.get(0)).map_err(|_|"codex_service_unauthorized")?;
    let server=crate::mcp_server::Server::for_document(&ir,blueprint,Session{
        role:if parent.is_some(){plugness_ir::tool_exposure::Role::Sub}else{plugness_ir::tool_exposure::Role::Main},task_bound:true})?
        .with_tools_only()?;
    let connectors=crate::connector_service::tools(root,&ir,blueprint)?;
    Ok(Bound{server,registry,token,store,connectors})
}
/// The Plugness services only; a Connector is offered by its own definition.
pub fn inventory(root:&Path,domain:&DomainId,session:&str)->Result<Value,&'static str> {
    Ok(dynamic_definitions(&bound(root,domain,session)?.server))
}
pub fn execute(root:&Path,domain:&DomainId,session:&str,tool:&str,args:&Value,clock:i64)->Result<Value,&'static str> {
    let mut bound=bound(root,domain,session)?;
    bound.server.attach_connectors(std::mem::take(&mut bound.connectors))?;
    let authority=crate::operator_auth::Authority::generate().map_err(|_|"codex_service_authority")?;
    let mut gate=crate::ipc_hello::Gate::new(&authority,"codex-dynamic-service".into()).with_agents(bound.registry);
    let mut hello=json!({"protocol":1,"role":"agent","session":session,
        "token":std::str::from_utf8(&bound.token).map_err(|_|"codex_service_unauthorized")?,
        "client":{"name":"plugness-codex","version":env!("CARGO_PKG_VERSION"),"language":"rust"}});
    let auth=gate.receive("ipc.hello",Some(&hello),false);
    if let Value::String(token)=&mut hello["token"] {use zeroize::Zeroize;token.zeroize();}
    auth.map_err(|_|"codex_service_unauthorized")?;
    bound.server.request("initialize",&json!({"protocolVersion":"2025-06-18","capabilities":{},
        "clientInfo":{"name":"plugness-codex","version":"1"}}),|_,_|unreachable!()).map_err(|_|"codex_service_initialize")?;
    bound.server.request("notifications/initialized",&json!({}),|_,_|unreachable!()).map_err(|_|"codex_service_initialize")?;
    let mut service=crate::service_api::Service{root,domain,store:&mut bound.store,clock,secrets:&[]};
    bound.server.request("tools/call",&json!({"name":tool,"arguments":args}),|method,params|{
        let mut params=params.clone();
        if matches!(method,"task.delegate"|"task.collect"|"task.accept"|"task.request_changes"|"task.cancel"|"task.control") {
            params["epoch"]=json!(gate.agent_identity().map_err(|_|crate::service_api::protocol(-32012,"ipc_unauthorized"))?.epoch);
        }
        service.call(&gate,method,&params)
    }).map_err(|_|"codex_service_call")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persisted_session_enforces_inventory_running_schema_role_and_revocation() {
        persisted_session(true);
    }
    #[test]
    fn authenticated_running_session_still_requires_explicit_service_policy() {
        persisted_session(false);
    }
    fn persisted_session(allow_status:bool) {
        use std::fs;
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root=std::env::temp_dir().join(format!("plugness-service-auth-{}-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
            NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
        let _cleanup=Cleanup(root.clone());
        let root=root.canonicalize().unwrap();
        let domain:DomainId="default".parse().unwrap();
        let session="ses-service".parse().unwrap();
        let mut value=json!({"irVersion":plugness_types::IR_VERSION,
            "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
            "resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],
                "classes":{"standard":{"model":"m","max_turns":20}}}},
                {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[],"shield":[]}}]});
        if allow_status {
            value["resources"][1]["spec"]["policy"]=json!(["status-only"]);
            value["resources"].as_array_mut().unwrap().push(json!({"kind":"Policy","name":"status-only",
                "spec":{"rules":[{"id":"allow-status","tool":"plugness_status","decide":"allow"}]}}));
        }
        let normalized=plugness_ir::document::normalize_direct_ir(&value,&"fixture.json".parse().unwrap()).unwrap();
        let artifacts=crate::snapshot_publication::Artifacts::from_candidate(
            plugness_ir::snapshot::candidate(&normalized.value).unwrap(),&Default::default()).unwrap();
        crate::snapshot_publication::publish(&root,&artifacts).unwrap();
        let digest=artifacts.digest();
        let projection=json!({"snapshot_id":format!("sha256:{}",digest.as_str()),"live_revision_at_start":0,
            "host":{"name":"codex"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"}});
        let hash=plugness_ir::canonical::hash(&projection).unwrap();
        let record=json!({"session_id":"ses-service","domain":"default","blueprint":"worker",
            "snapshot_id":digest.as_str(),"task_id":"task-1","attempt_id":"att-1","host":"codex",
            "workcell":{"mode":"copy","path":root,"base_commit":"none"},"fingerprint":projection,
            "fingerprint_sha256":hash,"brief_sha256":"b".repeat(64),"launched_by":"plugness",
            "live_revision_at_start":0,"copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
        crate::session_record::create(&root,&domain,&session,&record).unwrap();
        let mut store=crate::sqlite_store::Store::open(&root,&domain,Default::default()).unwrap();
        store.create_session_task(&domain,"task-1",&"worker".parse().unwrap(),1000).unwrap();
        store.claim_session_task(&domain,&crate::session_store::Claim{task_id:"task-1",owner:"owner",
            lease_id:"lease",clock:1000,lease_ms:30000,max_concurrent:1,budget_open:true}).unwrap();
        crate::agent_auth::issue_session(&root,&mut store,&domain,"ses-service","worker","task-1").unwrap();
        let fingerprint=hash.parse().unwrap();
        let attempt=crate::session_store::StartAttempt{task_id:"task-1",owner:"owner",attempt_id:"att-1",
            session_id:"ses-service",host:"codex",fingerprint:&fingerprint,clock:1000,host_pid:Some(1)};
        store.start_session_attempt(&domain,&attempt).unwrap();
        let definitions=inventory(&root,&domain,"ses-service").unwrap();
        assert!(definitions.as_array().unwrap().iter().any(|t|t["name"]=="plugness_status"));
        assert!(!definitions.as_array().unwrap().iter().any(|t|t["name"]=="plugness_report_done"));
        assert!(execute(&root,&domain,"ses-service","plugness_status",&json!({}),1001).is_err(),"claimed inventory cannot authorize service calls");
        store.session_running(&domain,&attempt,true).unwrap();
        let status=execute(&root,&domain,"ses-service","plugness_status",&json!({}),1002).unwrap();
        if allow_status {
            assert_eq!(status["isError"],false,"{status}");
        } else {
            assert_eq!(status["isError"],true,"{status}");
            assert_eq!(status["structuredContent"]["data"]["reason"],"policy_denied","{status}");
        }
        for (tool,args) in [("plugness_status",json!({"session":"forged"})),
            ("plugness_report_done",json!({})),("config.apply",json!({}))] {
            let rejected=execute(&root,&domain,"ses-service",tool,&args,1003).unwrap();
            assert_eq!(rejected["isError"],true,"{rejected}");
        }
        crate::agent_auth::Registry::for_project(&root,&domain).revoke("ses-service").unwrap();
        assert!(inventory(&root,&domain,"ses-service").is_err());
        assert!(execute(&root,&domain,"ses-service","plugness_status",&json!({}),1004).is_err());
    }
    #[test]
    fn dynamic_catalog_preserves_role_and_exact_service_schemas() {
        for role in [plugness_ir::tool_exposure::Role::Main,plugness_ir::tool_exposure::Role::Sub] {
            let spec=json!({"tools":[],"instructions":"worker","shield":[]});
            let exposure=Session{role,task_bound:true};
            let dynamic=definitions(&spec,exposure).unwrap();
            let mcp=crate::mcp_server::Server::new(&spec,exposure).unwrap().tools();
            assert_eq!(dynamic.as_array().unwrap().len(),mcp.as_array().unwrap().len());
            for (actual,expected) in dynamic.as_array().unwrap().iter().zip(mcp.as_array().unwrap()) {
                assert_eq!(actual["name"],expected["name"]);
                assert_eq!(actual["inputSchema"],expected["inputSchema"]);
                assert!(actual["description"].as_str().is_some_and(|s|!s.trim().is_empty()));
                assert!(actual["name"].as_str().unwrap().starts_with("plugness_"));
            }
        }
    }
    #[test]
    fn invented_session_cannot_supply_inventory_or_execute_services() {
        let root=std::env::temp_dir();let domain="default".parse().unwrap();
        assert!(inventory(&root,&domain,"../escape").is_err());
        assert!(execute(&root,&domain,"../escape","plugness_status",&json!({}),0).is_err());
    }
}
