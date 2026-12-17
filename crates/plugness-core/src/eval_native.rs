//! Compiled evaluation adapter joining authored scenarios to native admission.
use crate::{eval_runtime::{Adapter,Error,Request,RunEvidence},session_driver::{Driver,HostEvent,StartContext},config_launcher::{Admission,TrustedLauncher}};
use serde_json::{Value,json};
use std::{collections::BTreeSet,path::PathBuf,sync::{Arc,Mutex},time::{Duration,Instant}};
pub fn install()->Result<(),&'static str>{crate::eval_runtime::install(||Box::new(Native))}
pub struct Native;
fn invalid(reason:&'static str)->Error{Error::invalid(reason)}
fn unavailable(reason:&'static str)->Error{Error::unavailable(reason)}
fn rejected(reason:&'static str)->crate::config_plan::Output{crate::config_plan::Output{exit_code:4,data:json!({"reason":reason}),diagnostics:vec![],text:reason.into()}}
struct Condition<'a>{inner:&'a mut dyn Driver,condition:&'a str,state:Arc<Mutex<Value>>,workcell:Option<PathBuf>,output:PathBuf}
impl Driver for Condition<'_>{
 fn configure_recovery(&mut self,t:&str)->Result<bool,crate::session_driver::Error>{self.inner.configure_recovery(t)}
 fn recovery_identity(&self)->Result<Option<plugness_platform::process_identity::Identity>,crate::session_driver::Error>{self.inner.recovery_identity()}
 fn configure_network(&mut self,e:&[(String,String)])->Result<(),crate::session_driver::Error>{self.inner.configure_network(e)}
 fn configure_inference_transport(&mut self,p:&str,b:&str,t:&str)->Result<(),crate::session_driver::Error>{self.inner.configure_inference_transport(p,b,t)}
 fn context_via_mcp(&self)->bool{self.inner.context_via_mcp()}
 fn compact(&mut self)->Result<(),crate::session_driver::Error>{self.inner.compact()}
 fn start(&mut self,c:&StartContext<'_>)->Result<u32,crate::session_driver::Error>{
    let failure=|reason|crate::session_driver::Error{reason};
    let mut found=0;
    for filename in ["AGENTS.md","CLAUDE.md"]{
        let path=c.workcell.join(filename);
        let Some(bytes)=crate::apply_backup::observe(c.workcell,&filename.parse().map_err(|_|failure("eval_instruction_path"))?,1024*1024).map_err(|_|failure("eval_instruction_read"))? else{continue};
        let text=std::str::from_utf8(&bytes).map_err(|_|failure("eval_instruction_encoding"))?;
        if let Some(range)=plugness_ir::instruction_block::locate(text).map_err(|_|failure("eval_instruction_block_invalid"))?{
            found+=1;
            if self.condition=="plugness-no-instruction-block"{
                let mut updated=text.to_owned();updated.replace_range(range,"");
                crate::private_state::write(&path,updated.as_bytes(),true).map_err(|_|failure("eval_instruction_write"))?;
            }
        }
    }
    if found==0{return Err(failure("eval_managed_instruction_block_missing"))}
    self.workcell=Some(c.workcell.to_owned());
    self.state.lock().map_err(|_|failure("eval_observation_lock"))?["initial_workcell_files"]=crate::eval_artifacts::hashes(c.workcell).map_err(failure)?;
    self.state.lock().map_err(|_|failure("eval_observation_lock"))?["condition"]=json!({"name":self.condition,"applied":true,"managed_block_present":self.condition=="plugness-strict","removed_blocks":if self.condition=="plugness-no-instruction-block"{found}else{0},"task_directive_preserved":true,"observation_source":"host_input_files"});
    self.inner.start(c)
 }
 fn loaded_tools(&mut self,t:Duration)->Result<BTreeSet<String>,crate::session_driver::Error>{let tools=self.inner.loaded_tools(t)?;self.state.lock().map_err(|_|crate::session_driver::Error{reason:"eval_observation_lock"})?["loaded_tools"]=json!(tools);Ok(tools)}
 fn bind_runtime(&mut self,p:&crate::session_preflight::Prepared,s:&str,a:&str,o:&str,store:&mut crate::sqlite_store::Store,c:i64)->Result<(),crate::session_driver::Error>{self.inner.bind_runtime(p,s,a,o,store,c)}
 fn inject(&mut self,b:&str)->Result<(),crate::session_driver::Error>{self.inner.inject(b)}
 fn next(&mut self,t:Duration)->Result<HostEvent,crate::session_driver::Error>{let event=self.inner.next(t)?;if let HostEvent::Submitted{output,..}=&event{self.state.lock().map_err(|_|crate::session_driver::Error{reason:"eval_observation_lock"})?["final"]=output.clone();}Ok(event)}
 fn stop(&mut self)->Result<(),crate::session_driver::Error>{self.inner.stop()?;let mut state=self.state.lock().map_err(|_|crate::session_driver::Error{reason:"eval_observation_lock"})?;state["host_stopped"]=json!(true);
    if state["observed_workcell"].is_null(){if let Some(root)=&self.workcell{state["observed_workcell"]=crate::eval_artifacts::capture(root,&self.output).map_err(|reason|crate::session_driver::Error{reason})?;}}Ok(())}
}
struct Launcher<'a>{request:&'a Request,state:Arc<Mutex<Value>>,observations:Option<crate::eval_controls::Observations>}
impl TrustedLauncher for Launcher<'_>{
 fn with_admission(&mut self,request:crate::config_run::Request<'_>,launch:&mut dyn FnMut(Admission<'_>)->crate::config_plan::Output)->crate::config_plan::Output{
    crate::config_launcher::Native.with_admission(request,&mut |a|{
        if self.request.value()["host"]["version"]!=a.prepared.host_version(){return rejected("eval_host_version_mismatch")}
        let mut controlled=match crate::eval_controls::Controlled::new(a.driver,self.request.value()["task"].as_str().unwrap(),self.request.value()["case"].as_str().unwrap()){Ok(v)=>v,Err(e)=>return rejected(e.reason)};
        self.observations=Some(controlled.observations());
        let mut condition=Condition{inner:&mut controlled,condition:self.request.condition(),state:self.state.clone(),workcell:None,output:self.request.output_dir().to_owned()};
        let (base,token)=self.request.proxy();
        if let Err(e)=condition.configure_inference_transport(self.request.value()["api"]["provider"].as_str().unwrap_or(""),base,token){return rejected(e.reason)}
        launch(Admission{prepared:a.prepared,evidence:a.evidence,fingerprint:a.fingerprint,options:a.options,execution:a.execution,store:a.store,driver:&mut condition,executor:a.executor,shield:a.shield,clock:a.clock})
    })
 }
}
impl Adapter for Native{
 fn run(&mut self,request:&Request)->Result<RunEvidence,Error>{
    let started=Instant::now();let executable=std::env::current_exe().map_err(|_|invalid("eval_bundle_unavailable"))?;
    let bundle=executable.parent().ok_or_else(||invalid("eval_bundle_unavailable"))?;
    if request.condition()=="host-default"{return crate::eval_native_baseline::run(request,bundle)}
    let host=request.value()["host"]["name"].as_str().filter(|h|["claude","codex"].contains(h)).ok_or_else(||invalid("eval_host_invalid"))?;
    let directories=std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).chain(std::iter::once(bundle.to_owned())).collect::<Vec<_>>();
    let source=crate::eval_native_source::prepare(request,bundle,&directories,host)?;
    let state=Arc::new(Mutex::new(json!({})));let mut launcher=Launcher{request,state:state.clone(),observations:None};
    let timeout=request.value()["timeout_seconds"].as_u64().filter(|v|*v>0&&*v<=86400).ok_or_else(||invalid("eval_timeout_invalid"))?;
    let result=crate::config_launcher::run(crate::config_run::Request{direct_ir:None,project_root:request.root(),bundle_root:bundle,search_directories:&directories,host,domain:&source.domain,blueprint:Some(&source.blueprint),brief_file:Some(&source.brief),golden:None,set:&source.overrides,timeout:Duration::from_secs(timeout),host_args:&[],core_version:env!("CARGO_PKG_VERSION"),work:None},&mut launcher);
    let budget_exception=request.value()["task"]=="EV-09"&&request.value()["case"]=="exception"&&result.exit_code==7&&result.data["reason"]=="budget_exhausted";
    if result.exit_code!=0&&!budget_exception{return Err(unavailable(match result.data["reason"].as_str(){
        Some("codex_native_loaded_inventory_protocol_unavailable")=>"codex_native_loaded_inventory_protocol_unavailable",
        Some("runtime_probe_inventory_missing")=>"runtime_probe_inventory_missing",
        Some("component_probe_inventory_missing")=>"component_probe_inventory_missing",
        _=>"eval_native_session_not_completed",
    }))}
    let state=state.lock().map_err(|_|invalid("eval_observation_lock"))?.clone();
    let mut observations=launcher.observations.ok_or_else(||unavailable("eval_native_observations_unavailable"))?.lock().map_err(|_|invalid("eval_observation_lock"))?.clone();
    observations["observed_workcell"]=state["observed_workcell"].clone();
    observations["initial_workcell_files"]=state["initial_workcell_files"].clone();
    if budget_exception&&(observations["host_stopped"]!=true||observations["budget_denied"]!=true||observations["turns_after_budget_denial"]!=0){return Err(invalid("eval_budget_stop_not_observed"))}
    let model=observations["model"].as_str().ok_or_else(||unavailable("eval_observed_model_unavailable"))?.to_owned();
    let effort=observations["effort"].as_str().ok_or_else(||unavailable("eval_observed_effort_unavailable"))?.to_owned();
    let turns=observations["turns"].as_array().ok_or_else(||unavailable("eval_observed_turns_unavailable"))?.len() as u64;
    let session=result.data["session"].as_str().ok_or_else(||invalid("eval_session_identity"))?.to_owned();
    let task=result.data["task"].as_str().ok_or_else(||invalid("eval_session_identity"))?.to_owned();
    let record=crate::session_record::read(request.root(),&source.domain.parse().map_err(|_|invalid("eval_domain"))?,&session.parse().map_err(|_|invalid("eval_session_identity"))?).map_err(|_|invalid("eval_session_record"))?;
    let host_version=record["fingerprint"]["host"]["binary_version"].as_str().ok_or_else(||invalid("eval_host_identity"))?.to_owned();
    let final_output=if state["final"].is_null(){observations["final_output"].clone()}else{state["final"].clone()};
    if final_output.is_null(){return Err(unavailable("eval_final_output_unavailable"))}
    let mut condition_observations=state["condition"].clone();
    if request.value()["task"]=="EV-05"{condition_observations["fixture_transport"]=json!("HTTP POST fixed route /orders/status with closed id schema; no arbitrary SQL endpoint");}
    Ok(RunEvidence{managed:true,root:request.root().into(),domain:source.domain.parse().map_err(|_|invalid("eval_domain"))?,session,task,model,effort,host:host.into(),host_version,final_output,turns,duration_ms:started.elapsed().as_millis() as u64,condition_observations,runtime_observations:observations})
 }
}
