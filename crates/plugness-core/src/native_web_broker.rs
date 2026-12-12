//! Two-phase native WebFetch bridge. Preparing/observing a route never opens an
//! upstream connection. A matching committed decision is required for execution.
use std::{collections::{BTreeMap,BTreeSet},path::{Path,PathBuf},sync::{Arc,Mutex},time::{Duration,Instant}};
use serde_json::{Value,json};
use plugness_types::{DomainId,Name,Sha256};
use plugness_ir::tool_fence::Network;
struct Invocation{tool:String,input_digest:String,url:String,cwd:PathBuf,host:plugness_platform::process_identity::Identity,after_seq:u64,epoch:u64,deadline:Instant}
struct State{pending:BTreeMap<String,Invocation>,used:BTreeSet<u64>,used_ids:BTreeSet<String>}
pub struct Broker{_owner_lock:plugness_platform::PrivateLock,root:PathBuf,domain:DomainId,session:Name,snapshot:Sha256,task:String,endpoint:crate::egress_runtime::BrokerEndpoint,state:Mutex<State>}
pub struct Pending{broker:Arc<Broker>,id:String}
impl Drop for Pending{fn drop(&mut self){if let Ok(mut state)=self.broker.state.lock(){state.pending.remove(&self.id);}}}
impl Broker{
 pub fn new(prepared:&crate::session_preflight::Prepared,session:&Name,proxy:&crate::egress_runtime::Proxy)->Result<Arc<Self>,&'static str>{
  let root=prepared.root().canonicalize().map_err(|_|"web_broker_root")?;let endpoint=proxy.broker_endpoint()?;
  if endpoint.scope!=(root.clone(),prepared.domain().as_str().into(),session.as_str().into(),prepared.snapshot().as_str().into()){return Err("web_broker_proxy_identity")}
  let record=crate::session_record::read(&root,prepared.domain(),session).map_err(|_|"web_broker_session")?;
  if record["snapshot_id"]!=prepared.snapshot().as_str()||record["task_id"]!=prepared.task_id(){return Err("web_broker_session")}
  let directory=plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(&root.join(format!(".plugness/state/sessions/{}",session.as_str())))).map_err(|_|"web_broker_session")?;
  let owner_lock=directory.lock_file("web-broker.lock").map_err(|_|"web_broker_owner_exists")?;
  let mut store=crate::sqlite_store::Store::open(&root,prepared.domain(),Default::default()).map_err(|_|"web_broker_store")?;
  store.verify_trail(prepared.domain(),1_000_000,None).map_err(|_|"web_broker_trail_invalid")?;
  let mut used=BTreeSet::new();let mut used_ids=BTreeSet::new();let mut from_seq=1;
  loop{let page=store.query_trail(prepared.domain(),&crate::trail_store::Query{from_seq,limit:1000,kind:Some("control".into()),session:Some(session.as_str().into()),..Default::default()}).map_err(|_|"web_broker_trail")?;
   for row in &page.records{if !row["payload"].is_object(){return Err("web_broker_history_redacted")}if row["payload"]["operation"]=="web_broker_intent"{used.insert(row["payload"]["decision_seq"].as_u64().ok_or("web_broker_intent_invalid")?);used_ids.insert(row["payload"]["invocation"].as_str().ok_or("web_broker_intent_invalid")?.to_owned());}}
   if page.complete{break}if used_ids.len()>10000{return Err("web_broker_history_limit")}from_seq=page.records.last().and_then(|r|r["seq"].as_u64()).and_then(|n|n.checked_add(1)).ok_or("web_broker_history_stalled")?;
  }
  Ok(Arc::new(Self{_owner_lock:owner_lock,root,domain:prepared.domain().clone(),session:session.clone(),snapshot:prepared.snapshot().clone(),task:prepared.task_id().into(),endpoint,state:Mutex::new(State{pending:BTreeMap::new(),used,used_ids})}))
 }
 pub fn prepare(self:&Arc<Self>,id:&str,tool:&str,input:&Value,cwd:&Path,containment:&plugness_platform::Containment)->Result<Pending,&'static str>{
  if tool!="WebFetch"||id.is_empty()||id.len()>256||!input.is_object(){return Err("web_broker_invocation")}
  let url=input["url"].as_str().filter(|u|u.len()<=8192&&!u.chars().any(char::is_control)).ok_or("web_broker_url")?;
  let parsed=url::Url::parse(url).map_err(|_|"web_broker_url")?;
  if !matches!(parsed.scheme(),"http"|"https")||!parsed.username().is_empty()||parsed.password().is_some()||parsed.fragment().is_some(){return Err("web_broker_url")}
  let cwd=cwd.canonicalize().map_err(|_|"web_broker_cwd")?;
  if !containment.network_denied()||!plugness_platform::path_within(&cwd,containment.read_root()).map_err(|_|"web_broker_cwd")?{return Err("web_broker_direct_network_available")}
  let mut store=crate::sqlite_store::Store::open(&self.root,&self.domain,Default::default()).map_err(|_|"web_broker_store")?;
  let task=store.session_task(&self.domain,&self.task).map_err(|_|"web_broker_task")?;if task.state!="running"{return Err("web_broker_task_not_running")}
  let after_seq:u64=store.connection.query_row("SELECT COALESCE(MAX(seq),0) FROM trail WHERE domain=?1",rusqlite::params![self.domain.as_str()],|r|r.get(0)).map_err(|_|"web_broker_trail")?;
  let invocation=Invocation{tool:tool.into(),input_digest:plugness_ir::canonical::hash(input).map_err(|_|"web_broker_input")?,url:url.into(),cwd,host:containment.identity().clone(),after_seq,epoch:task.epoch,deadline:Instant::now()+Duration::from_secs(30)};
  let mut state=self.state.lock().map_err(|_|"web_broker_lock")?;if state.used_ids.len()>=10000||state.used_ids.contains(id)||state.pending.len()>=32||state.pending.contains_key(id){return Err("web_broker_pending_conflict")}state.pending.insert(id.into(),invocation);Ok(Pending{broker:self.clone(),id:id.into()})
 }
 pub fn observe(&self,tool:&str,input:&Value,cwd:&Path,containment:&plugness_platform::Containment)->Result<Network,&'static str>{
  let cwd=cwd.canonicalize().map_err(|_|"web_broker_cwd")?;let digest=plugness_ir::canonical::hash(input).map_err(|_|"web_broker_input")?;
  if !containment.network_denied(){return Err("web_broker_direct_network_available")}
  let state=self.state.lock().map_err(|_|"web_broker_lock")?;let matches=state.pending.values().filter(|p|p.tool==tool&&p.input_digest==digest&&p.cwd==cwd&&&p.host==containment.identity()&&Instant::now()<p.deadline).collect::<Vec<_>>();
  if matches.len()!=1{return Err("web_broker_exact_pending_missing")}
  Ok(if self.endpoint.allows(&matches[0].url)?{Network::ProxyAllowed}else{Network::ProxyDenied})
 }
}
impl Pending{
 /// Consume one pending invocation. A durable intent is committed before the
 /// only HTTP effect; transport failure never silently retries the request.
 pub fn commit(self,decision_seq:u64)->Result<Value,&'static str>{
  let broker=&self.broker;let mut store=crate::sqlite_store::Store::open(&broker.root,&broker.domain,Default::default()).map_err(|_|"web_broker_store")?;
  store.verify_trail(&broker.domain,1_000_000,None).map_err(|_|"web_broker_trail_invalid")?;
  let mut state=broker.state.lock().map_err(|_|"web_broker_lock")?;let p=state.pending.remove(&self.id).ok_or("web_broker_pending_missing")?;
  if Instant::now()>=p.deadline||decision_seq<=p.after_seq||state.used.contains(&decision_seq){return Err("web_broker_receipt_stale")}
  let task=store.session_task(&broker.domain,&broker.task).map_err(|_|"web_broker_task")?;if task.state!="running"||task.epoch!=p.epoch{return Err("web_broker_task_changed")}
  let rows=store.query_trail(&broker.domain,&crate::trail_store::Query{from_seq:decision_seq,limit:1,kind:Some("decision".into()),session:Some(broker.session.as_str().into()),task:Some(broker.task.clone()),..Default::default()}).map_err(|_|"web_broker_receipt")?;
  let row=rows.records.first().ok_or("web_broker_receipt")?;let payload=&row["payload"];
  if row["seq"]!=decision_seq||payload["decision"]!="allow"||payload["phase"]!="pre_tool"||payload["tool"]!=p.tool||payload["input_digest"]!=p.input_digest||payload["snapshot_id"]!=format!("sha256:{}",broker.snapshot.as_str()){return Err("web_broker_receipt_mismatch")}
  if !broker.endpoint.allows(&p.url)?{return Err("web_broker_policy_changed")}
  if plugness_platform::process_identity::capture(p.host.pid).map_err(|_|"web_broker_host")?.is_none_or(|now|now.pid!=p.host.pid||now.birth!=p.host.birth){return Err("web_broker_host_changed")}
  use crate::clock::Clock;let now=crate::clock::ProcessClock::from_environment()?.now_ms()?;
  let seq=store.append_masked_event(&broker.domain,&plugness_ir::trail_record::Event{kind:"control".into(),time:now,session:Some(broker.session.as_str().into()),task:Some(broker.task.clone()),attempt:None,actor:"plugness".into(),live_revision:row["live_revision"].as_u64().ok_or("web_broker_receipt")?,payload:json!({"operation":"web_broker_intent","invocation":self.id,"decision_seq":decision_seq,"input_digest":p.input_digest})}).map_err(|_|"web_broker_audit")?;
  state.used.insert(decision_seq);state.used_ids.insert(self.id.clone());drop(state);
  let proxy=broker.endpoint.transport()?;
  let result=crate::connector_http::fetch(&p.cwd,&p.url,&proxy,Duration::from_secs(10));
  let now=crate::clock::ProcessClock::from_environment()?.now_ms()?;
  store.append_masked_event(&broker.domain,&plugness_ir::trail_record::Event{kind:"host_event".into(),time:now,session:Some(broker.session.as_str().into()),task:Some(broker.task.clone()),attempt:None,actor:"plugness".into(),live_revision:row["live_revision"].as_u64().unwrap_or(0),payload:json!({"event":"web_broker_completed","invocation":self.id,"decision_seq":decision_seq,"intent_seq":seq["seq"],"transport_succeeded":result.is_ok()})}).map_err(|_|"web_broker_outcome_audit")?;
  result
 }
}
