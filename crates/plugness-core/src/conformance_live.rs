//! Isolated Live fixture adapter. Requests use the production authenticated service.
use crate::{service_api::{protocol,strict,text},sqlite_store::Store};
use plugness_ir::ipc_wire::RpcError;
use serde_json::{Value,json};
use std::{path::PathBuf,collections::BTreeMap};
fn internal(_:impl std::fmt::Debug)->RpcError{protocol(-32603,"conformance_live_failed")}
struct Scratch(PathBuf);
impl Drop for Scratch{fn drop(&mut self){let _=remove_fixture(&self.0,0);}}
fn remove_fixture(path:&std::path::Path,depth:usize)->Result<(),()> {
    if depth>64{return Err(());}
    let binding=plugness_platform::DirectoryBinding::open(path).map_err(|_|())?;
    for entry in std::fs::read_dir(binding.path()).map_err(|_|())? {
        let child=entry.map_err(|_|())?.path();
        let meta=std::fs::symlink_metadata(&child).map_err(|_|())?;
        if meta.file_type().is_symlink(){return Err(());}
        if meta.is_dir(){remove_fixture(&child,depth+1)?;}else{crate::session_cleanup::remove_owned_file(&child).map_err(|_|())?;}
    }
    drop(binding);std::fs::remove_dir(path).map_err(|_|())
}
pub fn call(p:&Value)->Result<Value,RpcError>{
    strict(p,&["ir","steps"],&["ir","steps"])?;
    let steps=p["steps"].as_array().filter(|s|s.len()<=100).ok_or_else(||protocol(-32602,"invalid_params"))?;
    let raw=plugness_ir::document::normalize_direct_ir(&p["ir"],&"fixture.json".parse().unwrap()).map_err(internal)?;
    let candidate=plugness_ir::snapshot::candidate(&raw.value).map_err(internal)?;
    let artifacts=crate::snapshot_publication::Artifacts::from_candidate(candidate,&BTreeMap::new()).map_err(internal)?;
    let domain="default".parse().unwrap();
    let suffix=format!("{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(internal)?.as_nanos());
    let scratch=Scratch(std::env::temp_dir().join(format!("plugness-conformance-live-{suffix}")));
    std::fs::create_dir(&scratch.0).map_err(internal)?;
    crate::snapshot_publication::publish(&scratch.0,&artifacts).map_err(internal)?;
    crate::active_reference::replace(&scratch.0,artifacts.digest()).map_err(internal)?;
    let mut store=Store::open(&scratch.0,&domain,Default::default()).map_err(internal)?;
    store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task','main','running',0,0,'plugness')",[]).map_err(internal)?;
    let projection=json!({"snapshot_id":format!("sha256:{}",artifacts.digest().as_str()),"live_revision_at_start":0,"host":{"name":"codex"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"}});
    let record=json!({"session_id":"session","domain":"default","blueprint":"main","snapshot_id":artifacts.digest().as_str(),"task_id":"task","attempt_id":"attempt","host":"codex","workcell":{"mode":"copy","path":scratch.0,"base_commit":"none"},"fingerprint":projection,"fingerprint_sha256":plugness_ir::canonical::hash(&projection).map_err(internal)?,"brief_sha256":"b".repeat(64),"launched_by":"plugness","live_revision_at_start":0,"copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
    crate::session_record::create(&scratch.0,&domain,&"session".parse().unwrap(),&record).map_err(internal)?;
    let authority=crate::operator_auth::Authority::generate().map_err(internal)?;
    let connection=crate::operator_auth::Connection::new();
    let session=authority.local_authenticate(&connection);
    let operator=authority.operator(&connection,&session);
    let mut outputs:Vec<Value>=Vec::new();let mut last_approval:Option<String>=None;
    for (index,step) in steps.iter().enumerate(){
        strict(step,&["method","params"],&["method","params"])?;
        let method=text(step,"method")?;
        if method=="fixture.approve_last" {
            strict(&step["params"],&[],&[])?;
            let id=last_approval.as_ref().ok_or_else(||protocol(-32602,"approval_missing"))?.parse().map_err(internal)?;
            store.decide_approval(&domain,&id,&operator,crate::approval_lifecycle::OperatorDecision::Approve,1000+index as i64).map_err(internal)?;
            outputs.push(json!({"result":{"approved":true}}));continue;
        }
        if method=="fixture.corrupt_live" {
            strict(&step["params"],&["history"],&[])?;
            let _files=crate::backend_live::Files::open(&scratch.0).map_err(internal)?;
            let relative=if step["params"]["history"]==true{".plugness/live/history.jsonl"}else{".plugness/live/domain/default.yaml"};
            crate::private_state::write(&scratch.0.join(relative),b"corrupt\n",true).map_err(internal)?;
            outputs.push(json!({"result":{"corrupted":true}}));continue;
        }
        if !["live.set","live.get","live.history"].contains(&method){return Err(protocol(-32602,"invalid_params"));}
        let mut parameters=step["params"].clone();
        if parameters["approval_id"]=="$last"{parameters["approval_id"]=json!(last_approval.as_ref().ok_or_else(||protocol(-32602,"approval_missing"))?);}
        let mut service=crate::live_runtime::Service{root:&scratch.0,store:&mut store,domain:&domain,clock:1000+index as i64,secrets:&[]};
        outputs.push(match service.dispatch(&operator,method,&parameters){Ok(v)=>{if let Some(id)=v["request_id"].as_str(){last_approval=Some(id.into());}json!({"result":v})},Err(e)=>json!({"error":e.0})});
    }
    Ok(json!({"steps":outputs}))
}
