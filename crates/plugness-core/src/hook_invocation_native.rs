//! Revalidated native containment for the actual admitted session host process.
use std::{path::{Path,PathBuf},sync::{Arc,Mutex}};
use serde_json::Value;
use plugness_types::Name;
use crate::{hook_invocation::{Guard,Lease},fence_host_inputs::Runtime,session_preflight::Prepared};
pub struct NativeGuard{child:Arc<Mutex<plugness_platform::ContainedChild>>,workcell:PathBuf,writable:Vec<PathBuf>,identity:plugness_platform::process_identity::Identity,broker:Option<Arc<crate::native_web_broker::Broker>>}
impl NativeGuard{
 pub fn register(prepared:&Prepared,session:&Name,workcell:&Path,child:Arc<Mutex<plugness_platform::ContainedChild>>)->Result<Lease,&'static str>{
  Self::register_inner(prepared,session,workcell,child,None)
 }
 pub fn register_with_broker(prepared:&Prepared,session:&Name,workcell:&Path,child:Arc<Mutex<plugness_platform::ContainedChild>>,broker:Arc<crate::native_web_broker::Broker>)->Result<Lease,&'static str>{Self::register_inner(prepared,session,workcell,child,Some(broker))}
 fn register_inner(prepared:&Prepared,session:&Name,workcell:&Path,child:Arc<Mutex<plugness_platform::ContainedChild>>,broker:Option<Arc<crate::native_web_broker::Broker>>)->Result<Lease,&'static str>{
  prepared.recheck().map_err(|_|"invocation_snapshot_changed")?;
  let workcell=workcell.canonicalize().map_err(|_|"invocation_workcell")?;
  let observation=child.lock().map_err(|_|"invocation_child_lock")?.live_containment().map_err(|_|"invocation_containment_invalid")?.ok_or("invocation_native_containment_unavailable")?;
  let host_identity=child.lock().map_err(|_|"invocation_child_lock")?.recovery_identity().map_err(|_|"invocation_process_owner")?.ok_or("invocation_process_owner")?;
  let record=crate::session_record::read(prepared.root(),prepared.domain(),session).map_err(|_|"invocation_session")?;
  if record["snapshot_id"]!=format!("sha256:{}",prepared.snapshot().as_str())&&record["snapshot_id"]!=prepared.snapshot().as_str(){return Err("invocation_snapshot_mismatch")};
  if record["blueprint"]!=prepared.blueprint().as_str()||record["task_id"]!=prepared.task_id()||record["workcell"]["path"].as_str().and_then(|p|Path::new(p).canonicalize().ok()).as_ref()!=Some(&workcell){return Err("invocation_session_binding")};
  let attempt=record["attempt_id"].as_str().ok_or("invocation_attempt")?;
  if !crate::session_store::id(attempt){return Err("invocation_attempt")};
  let ownership:Value=serde_json::from_slice(&std::fs::read(prepared.root().join(format!(".plugness/state/process-owners/{}/{attempt}.json",prepared.domain().as_str()))).map_err(|_|"invocation_process_owner")?).map_err(|_|"invocation_process_owner")?;
  if ownership["session"]!=session.as_str()||ownership["pid"]!=host_identity.pid||ownership["birth"]!=host_identity.birth||ownership["terminated"]!=false{return Err("invocation_process_owner_mismatch")};
  let store=crate::sqlite_store::Store::open_readonly(prepared.root(),prepared.domain(),Default::default()).map_err(|_|"invocation_store")?;
  let host_pid:i64=store.connection.query_row("SELECT host_pid FROM attempts WHERE domain=?1 AND session_id=?2 AND ended IS NULL",rusqlite::params![prepared.domain().as_str(),session.as_str()],|r|r.get(0)).map_err(|_|"invocation_attempt")?;
  if host_pid!=i64::from(host_identity.pid){return Err("invocation_not_session_host")};
  let resource=prepared.ir()["resources"].as_array().and_then(|r|r.iter().find(|r|r["kind"]=="Blueprint"&&r["name"]==prepared.blueprint().as_str())).ok_or("invocation_blueprint")?;
  let fence=&resource["spec"]["fence"];let mode=fence["fs"].as_str().unwrap_or(plugness_types::parameters::defaults::BLUEPRINT_FENCE_FS);
  let writable=match mode{"read_only"=>vec![],"workcell"=>vec![workcell.clone()],"paths"=>fence["paths"].as_array().ok_or("invocation_fence")?.iter().map(|p|{let p=workcell.join(p.as_str().ok_or("invocation_fence")?);let canonical=p.canonicalize().map_err(|_|"invocation_fence_path")?;if !plugness_platform::path_within(&canonical,&workcell).map_err(|_|"invocation_fence_path")?{return Err("invocation_fence_path")};Ok(canonical)}).collect::<Result<Vec<_>,&'static str>>()?,_=>return Err("invocation_fence")};
  let guard=Arc::new(Self{child,workcell,writable,identity:observation.identity().clone(),broker});
  // Observe before publishing the endpoint; no descriptor exists for an invalid
  // native container. Every later request repeats all native checks.
  guard.observe("startup",&serde_json::json!({}),&guard.workcell)?;
  crate::hook_invocation::register_observed(prepared,session,guard)
 }
}
impl Guard for NativeGuard{
 fn observe(&self,tool:&str,input:&Value,cwd:&Path)->Result<Runtime,&'static str>{
  if !plugness_platform::path_within(cwd,&self.workcell).map_err(|_|"invocation_cwd")?{return Err("invocation_cwd")};
  let observed=self.child.lock().map_err(|_|"invocation_child_lock")?.live_containment().map_err(|_|"invocation_containment_invalid")?.ok_or("invocation_native_containment_unavailable")?;
  if observed.identity()!=&self.identity||observed.read_root()!=self.workcell{return Err("invocation_containment_binding")};
  let filesystem=observed.writable_roots().iter().all(|native|self.writable.iter().any(|allowed|plugness_platform::path_within(native,allowed).unwrap_or(false)));
  let network=observed.network_denied();
  let route=if tool=="WebFetch"{if let Some(broker)=&self.broker{broker.observe(tool,input,cwd,&observed)?}else{plugness_ir::tool_fence::Network::Unknown}}else if network{plugness_ir::tool_fence::Network::None}else{plugness_ir::tool_fence::Network::Unknown};
  // Web is allowed only by an exact pending core-broker route, never by
  // converting zero network capabilities into a proxy claim.
  Ok(Runtime{network:route,exec_filesystem_enforced:filesystem,exec_network_enforced:network})
 }
}