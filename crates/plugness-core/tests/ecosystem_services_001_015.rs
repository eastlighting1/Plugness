//! Additional native effects for the authored Ecosystem cases. These tests do
//! not claim real vendor-host acceptance or substitute for the case audit.
use plugness_core::{egress_runtime::{Context,Policy,Proxy},sqlite_store::Store};
use plugness_types::DomainId;
use serde_json::{json,Value};
use std::{fs,io::{Read,Write},net::{TcpListener,TcpStream},path::PathBuf,sync::{Arc,Mutex,Barrier,atomic::{AtomicBool,AtomicUsize,Ordering}},thread,time::Duration};
struct Root(PathBuf);
fn shield(spec:Value)->plugness_ir::input_shield::Shield {let spec=plugness_ir::schema::normalize_spec("Shield","guard",&spec,&Value::Null).unwrap().value;plugness_ir::input_shield::Shield::compile("guard",&spec).unwrap()}
#[test]
fn eco013_every_input_source_preserves_boundary_and_blocks_each_violation(){
 use plugness_ir::input_shield::{Source,ClassifierResult};use std::collections::BTreeMap;
 let root=Root::new();let mut db=Store::open(&root.0,&domain(),Default::default()).unwrap();let mut events=0;
 for source in [Source::User,Source::Tool("read"),Source::Connector{connector:"docs",tool:"read"},Source::Retrieval("docs"),Source::Agent("worker@default")] {
  for (spec,bytes,mime,blocked) in [
   (json!({}),b"ordinary input".as_slice(),"text/plain",false),
   (json!({"input":{"patterns":[{"id":"attack","regex":"INJECT","action":"block"}]}}),b"INJECT".as_slice(),"text/plain",true),
   (json!({}),b"ordinary input".as_slice(),"application/octet-stream",true),
   (json!({"input":{"max_bytes":4}}),b"oversized".as_slice(),"text/plain",true),
   (json!({"input":{"classifier":{"flag_threshold":500,"block_threshold":900}}}),b"ordinary input".as_slice(),"text/plain",true),
  ] {
   let guards=[shield(spec)];let result=plugness_core::shield_runtime::inspect_input(&guards,bytes,source,"ref",mime,&BTreeMap::from([("guard".into(),ClassifierResult::Error)]),|payload|{db.append_masked_event(&domain(),&plugness_ir::trail_record::Event{kind:"shield".into(),time:10,session:None,task:None,attempt:None,actor:"plugness".into(),live_revision:0,payload}).map_err(|_|"audit")?;events+=1;Ok(())}).unwrap();
   assert_eq!(result.blocked,blocked);if blocked {assert!(!result.delivery.contains(std::str::from_utf8(bytes).unwrap()));}else{assert!(result.delivery.contains("ordinary input"));assert_ne!(result.delivery,"ordinary input");}
  }
 }
 assert_eq!(events,25);assert_eq!(db.query_trail(&domain(),&Default::default()).unwrap().records.len(),25);assert_eq!(db.verify_trail(&domain(),100,None).unwrap(),25);
}
#[test]
fn eco014_existing_output_is_rechecked_for_secrets_pii_and_tightened_paths(){
 use plugness_core::{session_delivery::File,shield_runtime::inspect_output};
 let normalize=|paths:Value|plugness_ir::schema::normalize_spec("Shield","guard",&json!({"output":{"allowed_paths":paths}}),&Value::Null).unwrap().value;
 let wide=normalize(json!(["src/**"]));let narrow=normalize(json!(["docs/**"]));
 let files=[File{name:"workcell.diff".into(),bytes:b"diff --git a/src/a b/src/a\n--- a/src/a\n+++ b/src/a\n@@ -1 +1 @@\n-old\n+new\n".to_vec()}];
 assert!(inspect_output(&[wide.clone()],&json!({"text":"safe"}),&files,&[]).unwrap().is_empty());
 assert!(inspect_output(&[narrow],&json!({"text":"safe"}),&files,&[]).unwrap().iter().any(|f|f.rule=="path_not_allowed"));
 let secrets=[plugness_ir::trail_mask::Secret{name:"synthetic".into(),value:"synthetic-secret-value".into()}];
 assert!(inspect_output(&[wide.clone()],&json!({"text":"synthetic-secret-value"}),&[],&secrets).unwrap().iter().any(|f|f.rule=="secret"));
 assert!(inspect_output(&[wide],&json!({"text":"person@example.com"}),&[],&[]).unwrap().iter().any(|f|f.rule=="pii/v1/email"));
}
impl Root {fn new()->Self {static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);let p=std::env::temp_dir().join(format!("ecosystem-001-015-{}-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));fs::create_dir_all(&p).unwrap();Self(p)}}
impl Drop for Root {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
fn domain()->DomainId{"default".parse().unwrap()}
#[test]
fn eco008_authenticated_live_fields_and_byte_cap_reach_actual_connector_next_call(){
 let outer=Root::new();let root=outer.0.join("project");fs::create_dir_all(root.join("docs")).unwrap();fs::write(root.join("docs/readme.txt"),"ordinary fixture body").unwrap();
 let raw=json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["docs__read"],"domains":["default"],"policy":["base"],"shield":["guard"]}},{"kind":"Policy","name":"base","spec":{"rules":[{"id":"read","tool":"docs__read","decide":"allow"}]}},{"kind":"Connector","name":"docs","spec":{"type":"file","root":"docs","tools":[{"name":"read","description":"read","input":{"type":"object","properties":{}},"returns":["content","path","size"],"op":"read","path":"readme.txt","max_bytes":1024}]}}]});
 let mut raw=raw;raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Shield","name":"guard","spec":{"input":{"patterns":[]}}}));
 let ir=plugness_ir::document::normalize_direct_ir(&raw,&"fixture.json".parse().unwrap()).unwrap().value;let artifacts=plugness_core::snapshot_publication::Artifacts::from_candidate(plugness_ir::snapshot::candidate(&ir).unwrap(),&Default::default()).unwrap();plugness_core::snapshot_publication::publish(&root,&artifacts).unwrap();plugness_core::active_reference::replace(&root,artifacts.digest()).unwrap();let d=domain();let mut store=Store::open(&root,&d,Default::default()).unwrap();store.create_session_task(&d,"task",&"main".parse().unwrap(),0).unwrap();
 let gateway=plugness_core::connector_gateway::Gateway::load(&root,ir["resources"].as_array().unwrap().iter().find(|r|r["kind"]=="Connector").unwrap()).unwrap();let record=json!({"session_id":"session","task_id":"task","attempt_id":"attempt","snapshot_id":artifacts.digest().as_str(),"blueprint":"main","host":"codex","workcell":{"path":root},"fingerprint":{"connector_code_hashes":{"docs":gateway.hash()}}});
 let first=plugness_core::connector_service::call(&root,&mut store,&d,&record,plugness_ir::tool_exposure::Role::Main,"docs__read",&json!({}),1).unwrap();assert!(first["result"]["content"].as_str().unwrap().contains("ordinary fixture body"));
 let home_path=outer.0.join("home");let home=plugness_core::operator_home::Home::create(&home_path,&root,&[]).unwrap();let authority=plugness_core::operator_auth::Authority::publish(home).unwrap();let client=plugness_core::operator_home::Home::open(&home_path,&root,&[]).unwrap();let token=client.read_token().unwrap();let connection=plugness_core::operator_auth::Connection::new();let authenticated=token.with_value(|v|authority.authenticate(&connection,v)).unwrap();let operator=authority.operator(&connection,&authenticated);
 plugness_core::live_runtime::Service{root:&root,store:&mut store,domain:&d,clock:2,secrets:&[]}.dispatch(&operator,"live.set",&json!({"scope":"domain","key_path":"Shield/guard:spec.input.patterns","value":[{"id":"ordinary-block","regex":"ordinary fixture body","action":"block","applies_to":["tool_result"]}]})).unwrap();
 let blocked=plugness_core::connector_service::call(&root,&mut store,&d,&record,plugness_ir::tool_exposure::Role::Main,"docs__read",&json!({}),3).unwrap();assert_eq!(blocked["result"]["blocked"],true);assert!(!blocked["result"]["content"].as_str().unwrap().contains("ordinary fixture body"));
 plugness_core::live_runtime::Service{root:&root,store:&mut store,domain:&d,clock:4,secrets:&[]}.dispatch(&operator,"live.set",&json!({"scope":"domain","key_path":"Connector/docs:spec.tools[read].returns","value":["path"]})).unwrap();
 let next=plugness_core::connector_service::call(&root,&mut store,&d,&record,plugness_ir::tool_exposure::Role::Main,"docs__read",&json!({}),5).unwrap();let delivered=next["result"]["content"].as_str().unwrap();assert!(delivered.contains("readme.txt"));assert!(!delivered.contains("ordinary fixture body"));assert!(!delivered.contains("size"));
 plugness_core::live_runtime::Service{root:&root,store:&mut store,domain:&d,clock:6,secrets:&[]}.dispatch(&operator,"live.set",&json!({"scope":"domain","key_path":"Connector/docs:spec.tools[read].max_bytes","value":1})).unwrap();
 assert_eq!(plugness_core::connector_service::call(&root,&mut store,&d,&record,plugness_ir::tool_exposure::Role::Main,"docs__read",&json!({}),7).unwrap_err(),"result_too_large");
 let rows=store.query_trail(&d,&Default::default()).unwrap().records;assert!(rows.iter().any(|r|r["type"]=="decision"&&r["live_revision"]==3));assert!(store.verify_trail(&d,1000,None).unwrap()>0);
}
#[test]
fn eco005_contract_inputs_are_persisted_and_denied_targets_or_scope_create_no_child(){
 let root=Root::new();let mut store=Store::open(&root.0,&domain(),Default::default()).unwrap();running(&mut store);
 let allow=json!({"delegate":[{"to":"child","tools":["Read"]}]});let deny=json!({"delegate":[]});let targets=json!({"child":{"tools":["Read"],"handle":"child@default","domains":["default"]}});let scope=json!({"paths":["src"],"tools":["Read"],"web":false});
 let task=json!({"goal":"review versioned source","inputs":[{"artifact":"default/source/report","version":3}],"done_criteria":["report checked"],"scope":scope,"base_commit":"HEAD"});let request=json!({"blueprint":"child","task":task,"budget":{"task_usd":1}});
 let d=domain();let mut svc=plugness_core::multiagent::Service{store:&mut store,domain:&d,caller_task:"task",caller_blueprint:"worker",caller_session:"old",epoch:1,effective_blueprint:&allow,target_blueprints:&targets,remaining_budget:1_000_000,scope:&scope,live_revision:0,clock:3,cache:None};
 let result=svc.call("delegate",&request).unwrap();let child=result["task_id"].as_str().unwrap();
 let read=rusqlite::Connection::open_with_flags(root.0.join(plugness_core::sqlite_store::PATH),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
 let (parent,body):(String,String)=read.query_row("SELECT t.parent_task_id,c.body FROM tasks t JOIN task_contracts c ON c.domain=t.domain AND c.task_id=t.task_id WHERE t.task_id=?1",[child],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();assert_eq!(parent,"task");assert_eq!(serde_json::from_str::<Value>(&body).unwrap(),task);
 let count=||read.query_row("SELECT COUNT(*) FROM tasks",[],|r|r.get::<_,u64>(0)).unwrap();assert_eq!(count(),2);
 let mut forbidden=request.clone();forbidden["blueprint"]=json!("unlisted");assert!(svc.call("delegate",&forbidden).is_err());assert_eq!(count(),2);
 let mut outside=request.clone();outside["task"]["scope"]["paths"]=json!(["private"]);assert!(svc.call("delegate",&outside).is_err());assert_eq!(count(),2);
 svc.effective_blueprint=&deny;svc.live_revision=1;assert!(svc.call("delegate",&request).is_err());assert_eq!(count(),2);
 let rows=svc.store.query_trail(&d,&Default::default()).unwrap().records;assert_eq!(rows.iter().filter(|r|r["type"]=="delegation"&&r["task"]==child).count(),2);assert!(svc.store.verify_trail(&d,1000,None).unwrap()>0);
}
fn running(store:&mut Store){let d=domain();store.create_session_task(&d,"task",&"worker".parse().unwrap(),0).unwrap();store.claim_session_task(&d,&plugness_core::session_store::Claim{task_id:"task",owner:"worker",lease_id:"lease",clock:1,lease_ms:600000,max_concurrent:3,budget_open:true}).unwrap();let fingerprint="a".repeat(64).parse().unwrap();let attempt=plugness_core::session_store::StartAttempt{task_id:"task",owner:"worker",attempt_id:"attempt",session_id:"old",host:"codex",fingerprint:&fingerprint,clock:2,host_pid:None};store.start_session_attempt(&d,&attempt).unwrap();store.session_running(&d,&attempt,true).unwrap();}
#[test]
fn eco004_invalid_handle_and_competing_cas_have_one_winner(){
 let r=Root::new();let mut store=Store::open(&r.0,&domain(),Default::default()).unwrap();running(&mut store);
 for name in ["", "bad name@default", "worker@other", "../escape@default"] {assert!(store.handle_bind(&domain(),name,"old","task",0,None,3).is_err(),"{name}");}
 assert_eq!(store.handle_bind(&domain(),"worker@default","old","task",0,None,3).unwrap(),1);
 let barrier=Arc::new(Barrier::new(2));let outcomes=thread::scope(|scope|{let handles=(0..2).map(|n|{let root=&r.0;let barrier=barrier.clone();scope.spawn(move||{let mut db=Store::open(root,&domain(),Default::default()).unwrap();barrier.wait();let replacement=format!("new-{n}");(replacement.clone(),db.handle_bind(&domain(),"worker@default",&replacement,"task",1,Some("old"),4).is_ok())})}).collect::<Vec<_>>();handles.into_iter().map(|h|h.join().unwrap()).collect::<Vec<_>>()});
 assert_eq!(outcomes.iter().filter(|(_,ok)|*ok).count(),1);let winner=&outcomes.iter().find(|(_,ok)|*ok).unwrap().0;
 let resolved=store.handle_resolve(&domain(),"worker@default").unwrap();assert_eq!(resolved["session_id"],*winner);assert_eq!(resolved["version"],2);assert!(store.verify_trail(&domain(),100,None).unwrap()>0);
}
struct PolicyContext {root:PathBuf,live:Mutex<Policy>}
impl Context for PolicyContext {
 fn live(&self)->Result<Policy,&'static str>{Ok(self.live.lock().unwrap().clone())}
 fn audit(&self,payload:Value)->Result<(),&'static str>{let mut s=Store::open(&self.root,&domain(),Default::default()).map_err(|_|"store")?;s.append_masked_event(&domain(),&plugness_ir::trail_record::Event{kind:"egress".into(),time:10,session:Some("session".into()),task:None,attempt:None,actor:"plugness".into(),live_revision:payload["live_revision"].as_u64().unwrap_or(0),payload}).map_err(|_|"audit")?;Ok(())}
}
fn base64(bytes:&[u8])->String {const A:&[u8]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";let mut s=String::new();for b in bytes.chunks(3){let n=(u32::from(b[0])<<16)|(u32::from(*b.get(1).unwrap_or(&0))<<8)|u32::from(*b.get(2).unwrap_or(&0));s.push(A[(n>>18)as usize]as char);s.push(A[((n>>12)&63)as usize]as char);s.push(if b.len()>1{A[((n>>6)&63)as usize]as char}else{'='});s.push(if b.len()>2{A[(n&63)as usize]as char}else{'='});}s}
fn request(proxy:&Proxy,url:&str)->String {let env=proxy.environment();let parsed=url::Url::parse(&env[0].1).unwrap();let auth=base64(format!("{}:{}",parsed.username(),parsed.password().unwrap()).as_bytes());let mut socket=TcpStream::connect(proxy.address()).unwrap();socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();write!(socket,"GET {url} HTTP/1.1\r\nProxy-Authorization: Basic {auth}\r\n\r\n").unwrap();let mut bytes=Vec::new();socket.read_to_end(&mut bytes).unwrap();String::from_utf8(bytes).unwrap()}
#[test]
fn eco007_proxy_caps_body_and_live_revocation_prevents_upstream_effect(){
 let root=Root::new();let listener=TcpListener::bind("127.0.0.1:0").unwrap();listener.set_nonblocking(true).unwrap();let port=listener.local_addr().unwrap().port();let stop=Arc::new(AtomicBool::new(false));let hits=Arc::new(AtomicUsize::new(0));let done=stop.clone();let count=hits.clone();
 let worker=thread::spawn(move||{while !done.load(Ordering::Acquire){match listener.accept(){Ok((mut s,_))=>{
 // Accepted sockets can inherit nonblocking mode on Windows. Only accept should poll.
 s.set_nonblocking(false).unwrap();
 s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();let mut input=Vec::new();while !input.ends_with(b"\r\n\r\n"){let mut b=[0;1];if s.read(&mut b).unwrap()==0{break}input.push(b[0]);}assert!(!String::from_utf8_lossy(&input).to_lowercase().contains("proxy-authorization"));count.fetch_add(1,Ordering::AcqRel);let body="UNTRUSTED_BODY".repeat(8);write!(s,"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();},Err(e)if e.kind()==std::io::ErrorKind::WouldBlock=>thread::sleep(Duration::from_millis(2)),Err(e)=>panic!("{e}")}}});
 let policy=Policy::from_spec(true,&json!({"allow":["127.0.0.1"],"allow_ip":["127.0.0.1"],"ports":[port],"max_response_bytes":256}),0).unwrap();let context=Arc::new(PolicyContext{root:root.0.clone(),live:Mutex::new(policy.clone())});let proxy=Proxy::start(policy,context.clone()).unwrap();let url=format!("http://127.0.0.1:{port}/");
 let success=request(&proxy,&url);assert!(success.starts_with("HTTP/1.1 200"));assert_eq!(success.split_once("\r\n\r\n").unwrap().1,"UNTRUSTED_BODY".repeat(8));assert_eq!(hits.load(Ordering::Acquire),1);
 {let mut p=context.live.lock().unwrap();p.max_bytes=32;p.revision=1;}
 let capped=request(&proxy,&url);assert!(capped.contains("size_limit"));assert!(!capped.contains("UNTRUSTED_BODY"));assert_eq!(hits.load(Ordering::Acquire),2);
 {let mut p=context.live.lock().unwrap();p.allow_ip.clear();p.revision=2;}
 let denied=request(&proxy,&url);assert!(denied.starts_with("HTTP/1.1 403"),"{denied}");assert_eq!(hits.load(Ordering::Acquire),2);
 let host_denied=request(&proxy,"http://unallowlisted.invalid/");assert!(host_denied.starts_with("HTTP/1.1 403"));assert_eq!(hits.load(Ordering::Acquire),2);
 let mut store=Store::open(&root.0,&domain(),Default::default()).unwrap();let rows=store.query_trail(&domain(),&Default::default()).unwrap().records;assert!(rows.iter().any(|r|r["payload"]["reason"]=="size_limit"));assert!(rows.iter().any(|r|r["live_revision"]==2));assert!(store.verify_trail(&domain(),100,None).unwrap()>0);
 drop(proxy);stop.store(true,Ordering::Release);worker.join().unwrap();
}
#[test]
fn eco_structural_live_changes_are_rejected_without_revision_or_snapshot_change(){
 let outer=Root::new();let root=outer.0.join("project");fs::create_dir(&root).unwrap();let home_path=outer.0.join("home");
 let mut raw=json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"backends":{"artifact":{"options":{}}},"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"handle":"worker@default","shared":{"path":"shared"},"secrets":{},"shield":[],"fence":{"fs":"read_only","net":"off"}}}]});
 raw["resources"].as_array_mut().unwrap().extend([json!({"kind":"Check","name":"guard","spec":{"schema":{"type":"object"},"commands":[{"id":"verify","run":["fixture"]}]}}),json!({"kind":"Connector","name":"docs","spec":{"type":"file","root":"docs","tools":[{"name":"read","description":"read","input":{"type":"object","properties":{}},"op":"read","path":"readme.txt","returns":["content"]}]}}),json!({"kind":"Brief","name":"task","spec":{"from":"job","values":{"task_id":"task-1","goal":"Test","done_criteria":["Pass"],"base_commit":"HEAD"}}}),json!({"kind":"Knowledge","name":"docs","spec":{"sources":[{"id":"docs","paths":["docs/**"]}]}}),json!({"kind":"Brief","name":"job","spec":{"template":"{{goal}} {{base_commit}}","types":{"done_criteria":"list"}}})]);
 let normalized=plugness_ir::document::normalize_direct_ir(&raw,&"fixture.json".parse().unwrap()).unwrap();let artifacts=plugness_core::snapshot_publication::Artifacts::from_candidate(plugness_ir::snapshot::candidate(&normalized.value).unwrap(),&Default::default()).unwrap();plugness_core::snapshot_publication::publish(&root,&artifacts).unwrap();plugness_core::active_reference::replace(&root,artifacts.digest()).unwrap();let before=fs::read(root.join(".plugness/state/active.json")).unwrap();
 let home=plugness_core::operator_home::Home::create(&home_path,&root,&[]).unwrap();let authority=plugness_core::operator_auth::Authority::publish(home).unwrap();let client=plugness_core::operator_home::Home::open(&home_path,&root,&[]).unwrap();let token=client.read_token().unwrap();let connection=plugness_core::operator_auth::Connection::new();let authenticated=token.with_value(|s|authority.authenticate(&connection,s)).unwrap();let operator=authority.operator(&connection,&authenticated);let mut store=Store::open(&root,&domain(),Default::default()).unwrap();
 let d=domain();let mut service=plugness_core::live_runtime::Service{root:&root,store:&mut store,domain:&d,clock:10,secrets:&[]};
 for (key,value) in [("Check/guard:spec.schema",json!({"type":"object","required":["new"]})),("Check/guard:spec.commands",json!([])),("Connector/docs:spec.tools[read].input",json!({"type":"object","properties":{"path":{"type":"string"}}})),("Brief/task:spec.values",json!({"task_id":"task-1","goal":"Test","done_criteria":["Pass"],"base_commit":"other"})),("Blueprint/worker:spec.handle",json!("changed@default")),("Blueprint/worker:spec.secrets",json!({"service":["secret://key"]})),("Blueprint/worker:spec.shared",json!({"path":"other"})),("Project/demo:spec.workcell.root",json!("other")),("Project/demo:spec.backends.artifact",json!({"options":{}})),("Knowledge/docs:spec.search.mode",json!("hybrid")),("Brief/job:spec.template",json!("changed {{goal}} {{base_commit}}")),("Project/demo:spec.domains",json!([{"id":"other"}])),("Blueprint/worker:spec.domains",json!(["other"])),("Blueprint/worker:spec.tools",json!(["Write"])),("Blueprint/worker:spec.instructions",json!("changed")),("Blueprint/worker:spec.fence",json!({"fs":"workcell","net":"egress"}))] {
  let result=service.dispatch(&operator,"live.set",&json!({"scope":"domain","key_path":key,"value":value}));assert_eq!(result.unwrap_err().0,if key=="Brief/task:spec.values"{"schema_invalid"}else{"immutable_field"},"{key}");assert_eq!(fs::read(root.join(".plugness/state/active.json")).unwrap(),before);
 }
 assert_eq!(service.dispatch(&operator,"live.history",&json!({})).unwrap()["entries"],json!([]));
}








