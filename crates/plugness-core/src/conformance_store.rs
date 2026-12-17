//! Bounded isolated SQLite fixtures exercising production dispatch/transition APIs.
//! No row in the caller's real project is read or mutated by these observations.
use crate::{service_api::{protocol,strict,text},sqlite_store::Store};
use plugness_ir::ipc_wire::RpcError;
use serde_json::{Value,json};
use rusqlite::params;
fn internal(_:impl std::fmt::Debug)->RpcError{protocol(-32603,"conformance_store_failed")}
fn state(s:&str)->bool{["queued","claimed","running","waiting","checking","reconcile","cancelling","done","failed","cancelled"].contains(&s)}
pub fn call(op:&str,p:&Value)->Option<Result<Value,RpcError>>{
    match op{"cmp.claim-order"=>Some(claim_order(p)),"task.transition"=>Some(transition(p)),"live.set" if p.get("steps").is_some()=>Some(crate::conformance_live::call(p)),_=>None}
}
fn claim_order(p:&Value)->Result<Value,RpcError>{
    strict(p,&["tasks","clock","max_concurrent","budget_open","policies"],&["tasks"])?;
    let rows=p["tasks"].as_array().filter(|v|v.len()<=100).ok_or_else(||protocol(-32602,"invalid_params"))?;
    let domain="conformance".parse().unwrap();let mut store=Store::conformance_memory(&domain).map_err(internal)?;
    for row in rows{
        strict(row,&["task_id","blueprint","state","created","not_before","reason"],&["task_id","blueprint","created"])?;
        let id=text(row,"task_id")?;let blueprint=text(row,"blueprint")?;let from=row["state"].as_str().unwrap_or("queued");
        if !crate::session_store::id(id)||!crate::session_store::id(blueprint)||!state(from){return Err(protocol(-32602,"invalid_params"));}
        let created=row["created"].as_i64().filter(|n|crate::session_store::time(*n)).ok_or_else(||protocol(-32602,"invalid_params"))?;
        store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin,not_before,reason) VALUES(?1,?2,?3,?4,?5,?5,'plugness',?6,?7)",params![domain.as_str(),id,blueprint,from,created,row["not_before"].as_i64().unwrap_or(0),row["reason"].as_str()]).map_err(|_|protocol(-32602,"invalid_params"))?;
    }
    let operations=json!({"dispatch":{"max_concurrent":p.get("max_concurrent").cloned().unwrap_or(json!(100)),"lease":"10s","policies":p.get("policies").cloned().unwrap_or(json!([{"id":"default","blueprint":"worker","min_queue":1}]))}});
    let mut selected=Vec::new();for i in 0..=rows.len(){
        let lease=format!("lease-{i}");
        let next=store.dispatch_next(&domain,&crate::multiagent::runtime::Dispatch{parent:None,owner:"fixture",lease_id:&lease,clock:p["clock"].as_i64().unwrap_or(1000),operations:&operations,budget_open:p["budget_open"].as_bool().unwrap_or(true)}).map_err(internal)?;
        match next{Some(task)=>selected.push(task.id),None=>break};
    }
    Ok(json!({"order":selected}))
}
fn transition(p:&Value)->Result<Value,RpcError>{
    strict(p,&["from","to","guard"],&["from","to"])?;
    let from=text(p,"from")?;let to=text(p,"to")?;
    if !state(from)||!state(to){return Err(protocol(-32602,"invalid_params"));}
    if p.get("guard").is_some(){return guarded_transition(p);}
    let domain="conformance".parse().unwrap();let store=Store::conformance_memory(&domain).map_err(internal)?;
    store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,'task','worker',?2,0,0,'plugness')",params![domain.as_str(),from]).map_err(internal)?;
    let mut ledger=crate::backend_ledger::Ledger{store};
    let request=json!({"domain":"conformance","task_id":"task","from":from,"to":to,"reason":null,"actor":"plugness","expected_epoch":0,"now":10});
    let before=crate::backend::dispatch(&mut ledger,"LedgerStore.task.get",&json!({"domain":"conformance","task_id":"task"})).map_err(internal)?;
    let result=crate::backend::dispatch(&mut ledger,"LedgerStore.task.transition",&request);
    let after=crate::backend::dispatch(&mut ledger,"LedgerStore.task.get",&json!({"domain":"conformance","task_id":"task"})).map_err(internal)?;
    let events=ledger.store.query_trail(&domain,&crate::trail_store::Query{limit:100,..Default::default()}).map_err(internal)?.records;
    let trigger=events.iter().find(|e|e["type"]=="state_transition").map(|e|e["payload"]["trigger"].clone()).unwrap_or(Value::Null);
    Ok(json!({"accepted":result.is_ok(),"state":after["state"],"transition_id":trigger,"row_unchanged":before==after,"trail_events":events.len(),"reason":result.err().map(|e|e.reason)}))
}
fn guarded_transition(p:&Value)->Result<Value,RpcError>{
    use crate::ledger_transition::{Actor,Event,TransitionRequest};
    use crate::session_store::{StartAttempt,Error};
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let guard=text(p,"guard")?;
    let pair=match guard{"lease-valid"|"lease-expired"=>("claimed","running"),"check-pass-accept"|"check-pass-no-accept"=>("checking","done"),"check-fail-retries"|"check-fail-exhausted"=>("checking","failed"),_=>return Err(protocol(-32602,"invalid_params"))};
    if p["from"]!=pair.0||p["to"]!=pair.1{return Err(protocol(-32602,"invalid_params"));}
    let domain="conformance".parse().unwrap();
    let scratch=if guard.starts_with("check-pass"){
        static NEXT:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
        let path=std::env::temp_dir().join(format!("plugness-conformance-{}-{}",std::process::id(),NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir(&path).map_err(internal)?;Some(Scratch(path))
    }else{None};
    let mut store=match &scratch{Some(s)=>Store::open(&s.0,&domain,Default::default()),None=>Store::conformance_memory(&domain)}.map_err(internal)?;
    store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin,lease_owner,lease_expires) VALUES(?1,'task','worker',?2,0,0,'plugness',?3,?4)",params![domain.as_str(),pair.0,if pair.0=="claimed"{Some("fixture")}else{None},if pair.0=="claimed"{Some(if guard=="lease-expired"{10}else{20})}else{None}]).map_err(internal)?;
    let fingerprint="a".repeat(64).parse().unwrap();
    let start=StartAttempt{task_id:"task",owner:"fixture",attempt_id:"attempt",session_id:"session",host:"codex",fingerprint:&fingerprint,clock:10,host_pid:None};
    let mut check_ref=0;let mut artifact_version=String::new();
    if pair.0=="checking"{
        store.connection.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,check_failures) VALUES(?1,'attempt','task',1,'session','codex',?2,0,?3)",params![domain.as_str(),format!("sha256:{}",fingerprint.as_str()),u64::from(guard=="check-fail-exhausted")]).map_err(internal)?;
        if let Some(s)=&scratch{
            let local=crate::artifact_store::Local::open(&s.0).map_err(internal)?;
            let permit=crate::artifact_store::DeliveryPermit::after_checks(true,true).map_err(internal)?;
            let artifact=local.put(&mut store,&domain,crate::artifact_store::Put{task_id:"task",attempt_id:"attempt",name:"report.txt",bytes:b"checked report",new_version:false,clock:1,live_revision:0},&permit).map_err(internal)?;
            store.connection.execute("UPDATE attempts SET artifact_keys=?2 WHERE domain=?1 AND attempt_id='attempt'",params![domain.as_str(),json!([artifact.key]).to_string()]).map_err(internal)?;
            artifact_version=artifact.checksum.trim_start_matches("sha256:").to_owned();
            check_ref=store.record_ledger_check(&domain,"task","attempt",&artifact_version,"pass",2).map_err(internal)?;
        }
    }
    let mut ledger=crate::backend_ledger::Ledger{store};
    let before=crate::backend::dispatch(&mut ledger,"LedgerStore.task.get",&json!({"domain":"conformance","task_id":"task"})).map_err(internal)?;
    let before_trail=ledger.store.query_trail(&domain,&crate::trail_store::Query{limit:100,..Default::default()}).map_err(internal)?.records;
    let result=if pair.0=="claimed"{
        ledger.store.start_session_attempt(&domain,&start).and_then(|()|ledger.store.session_running(&domain,&start,true))
    }else{
        let event=if guard.starts_with("check-pass"){Event::Accept{attempt:"attempt".into(),artifact_version,check_result_ref:check_ref,rationale:"conformance fixture".into(),auto_accept:guard=="check-pass-accept"}}else{Event::CheckFailed{attempt:"attempt".into(),retry_limit:1,persistent_error:false}};
        ledger.store.ledger_transition(&domain,&TransitionRequest{task_id:"task",clock:10,actor:Actor::Core,event}).map(|_|())
    };
    let accepted=result.is_ok();let reason=match result{Ok(())=>None,Err(Error::Rejected(reason))=>Some(reason),Err(other)=>return Err(internal(other))};
    let after=crate::backend::dispatch(&mut ledger,"LedgerStore.task.get",&json!({"domain":"conformance","task_id":"task"})).map_err(internal)?;
    let after_trail=ledger.store.query_trail(&domain,&crate::trail_store::Query{limit:100,..Default::default()}).map_err(internal)?.records;
    let trigger=after_trail.iter().find(|e|e["type"]=="state_transition").map(|e|e["payload"]["trigger"].clone()).unwrap_or(Value::Null);
    Ok(json!({"accepted":accepted,"state":after["state"],"transition_id":trigger,"row_unchanged":before==after,"trail_unchanged":before_trail==after_trail,"reason":reason}))
}
