//! Native evaluation bridge. Request declarations are not execution evidence.
//! Only compiled adapters run models; completed exports are rebuilt from Store.
use serde_json::{Value,json};
use std::{path::{Path,PathBuf},sync::OnceLock,time::Instant};
#[derive(Debug)]pub struct Error{pub reason:&'static str,pub unavailable:bool}
impl Error{pub fn invalid(reason:&'static str)->Self{Self{reason,unavailable:false}}pub fn unavailable(reason:&'static str)->Self{Self{reason,unavailable:true}}pub fn value(&self)->Value{json!({"status":"unavailable","reason":self.reason,"observations":{"verified":false},"implementation_available":!self.unavailable})}}
pub struct Request{value:Value,root:PathBuf,output:PathBuf,token:zeroize::Zeroizing<String>}
impl Request{
    pub fn parse(mut value:Value)->Result<Self,Error>{
        if value["schema"]!=1{return Err(Error::invalid("eval_schema"))}
        for key in ["task","case","condition","model","effort","prompt","workcell","scenario_root","output_dir"]{if value[key].as_str().is_none_or(|v|v.is_empty()||v.len()>1024*1024||v.contains('\0')){return Err(Error::invalid("eval_request_invalid"))}}
        if !["host-default","plugness-strict","plugness-no-instruction-block"].contains(&value["condition"].as_str().unwrap()){return Err(Error::invalid("eval_condition_unknown"))}
        if value["max_cost_micro_usd"].as_u64().is_none_or(|v|v==0){return Err(Error::invalid("eval_budget_invalid"))}
        let base=url::Url::parse(value["api"]["base_url"].as_str().ok_or(Error::invalid("eval_proxy_invalid"))?).map_err(|_|Error::invalid("eval_proxy_invalid"))?;
        if base.scheme()!="http"||!base.username().is_empty()||base.password().is_some()||base.fragment().is_some()||base.host_str().and_then(|s|s.trim_matches(['[',']']).parse::<std::net::IpAddr>().ok()).is_none_or(|ip|!ip.is_loopback()){return Err(Error::invalid("eval_proxy_must_be_loopback"))}
        let token=value["api"]["token"].as_str().filter(|s|s.len()>=16&&s.len()<=4096&&!s.chars().any(char::is_control)).ok_or(Error::invalid("eval_proxy_token_invalid"))?.to_owned();
        value["api"].as_object_mut().ok_or(Error::invalid("eval_proxy_invalid"))?.remove("token");
        let root=PathBuf::from(value["workcell"].as_str().unwrap());let scenario=PathBuf::from(value["scenario_root"].as_str().unwrap());let output=PathBuf::from(value["output_dir"].as_str().unwrap());
        if !root.is_absolute()||!scenario.is_absolute()||!output.is_absolute(){return Err(Error::invalid("eval_paths_absolute"))}
        let root=plugness_platform::DirectoryBinding::open(&root).map_err(|_|Error::invalid("eval_workcell_unavailable"))?.path().to_owned();
        plugness_platform::DirectoryBinding::open(&scenario).map_err(|_|Error::invalid("eval_scenario_unavailable"))?;
        Ok(Self{value,root,output,token:zeroize::Zeroizing::new(token)})
    }
    pub fn value(&self)->&Value{&self.value}
    pub fn root(&self)->&Path{&self.root}
    pub fn output_dir(&self)->&Path{&self.output}
    pub fn condition(&self)->&str{self.value["condition"].as_str().unwrap()}
    pub fn model(&self)->&str{self.value["model"].as_str().unwrap()}
    pub fn effort(&self)->&str{self.value["effort"].as_str().unwrap()}
    /// Secret proxy capability: never serialized into output, config, or Trail.
    pub fn proxy(&self)->(&str,&str){(self.value["api"]["base_url"].as_str().unwrap(),&self.token)}
}
/// These values must come from actual host responses and the completed managed
/// runtime. Export independently checks their session/fingerprint/Trail binding.
pub struct RunEvidence{
    pub managed:bool,pub runtime_observations:Value,
    pub root:PathBuf,pub domain:plugness_types::DomainId,pub session:String,pub task:String,
    pub model:String,pub effort:String,pub host:String,pub host_version:String,
    pub final_output:Value,pub turns:u64,pub duration_ms:u64,pub condition_observations:Value,
}
pub trait Adapter{fn run(&mut self,request:&Request)->Result<RunEvidence,Error>;}
static ADAPTER:OnceLock<fn()->Box<dyn Adapter>>=OnceLock::new();
/// Called by compiled native integration only, never discovered from request
/// JSON, PATH, a project module, a shared library, or an environment variable.
pub fn install(factory:fn()->Box<dyn Adapter>)->Result<(),&'static str>{ADAPTER.set(factory).map_err(|_|"eval_adapter_already_registered")}
pub fn run(request:&Request)->Result<Value,Error>{
    let factory=ADAPTER.get().ok_or(Error::unavailable("qualified_native_eval_adapter_unavailable"))?;
    let started=Instant::now();let observed=factory().run(request)?;
    if observed.root.canonicalize().ok()!=request.root().canonicalize().ok()||observed.model!=request.model()||observed.effort!=request.effort()||observed.turns==0||observed.duration_ms>started.elapsed().as_millis() as u64+1000{return Err(Error::invalid("eval_observed_identity_mismatch"))}
    export(request,observed)
}
fn export(request:&Request,observed:RunEvidence)->Result<Value,Error>{
    if observed.condition_observations["name"]!=request.condition()||observed.condition_observations["applied"]!=true{return Err(Error::invalid("eval_condition_not_observed"))}
    if !observed.managed{return export_baseline(request,observed)}
    if request.condition()=="host-default"{return Err(Error::invalid("eval_baseline_must_be_unmanaged"))}
    let record=crate::session_record::read(&observed.root,&observed.domain,&observed.session.parse().map_err(|_|Error::invalid("eval_session_invalid"))?).map_err(|_|Error::invalid("eval_session_unavailable"))?;
    if record["task_id"]!=observed.task||record["host"]!=observed.host||record["fingerprint"]["host"]["binary_version"]!=observed.host_version{return Err(Error::invalid("eval_session_identity_mismatch"))}
    let mut store=crate::sqlite_store::Store::open(&observed.root,&observed.domain,Default::default()).map_err(|_|Error::invalid("eval_store_unavailable"))?;
    let verified=store.verify_trail(&observed.domain,1_000_000,None).map_err(|_|Error::invalid("eval_trail_invalid"))?;
    let mut seq=1;let mut trail=Vec::new();loop{let page=store.query_trail(&observed.domain,&crate::trail_store::Query{from_seq:seq,limit:1000,..Default::default()}).map_err(|_|Error::invalid("eval_trail_unavailable"))?;
        if let Some(last)=page.records.last(){seq=last["seq"].as_u64().ok_or(Error::invalid("eval_trail_seq"))?+1;}else if !page.complete{return Err(Error::invalid("eval_trail_stalled"))}
        for row in page.records{if row["session"]==observed.session||row["task"]==observed.task{let mut flat=row["payload"].as_object().cloned().unwrap_or_default();for key in ["seq","type","time","session","task","attempt","live_revision"]{flat.insert(key.into(),row[key].clone());}trail.push(Value::Object(flat));}}
        if page.complete{break}if trail.len()>1_000_000{return Err(Error::invalid("eval_trail_limit"))}
    }
    let ledger=store.ledger_status(&observed.domain,&observed.task).map_err(|_|Error::invalid("eval_ledger_unavailable"))?;
    let budget_stopped=ledger["state"]=="waiting" && ledger["reason"]=="budget_exhausted" && observed.runtime_observations["host_stopped"]==true && observed.runtime_observations["turns_after_budget_denial"]==0;
    if !budget_stopped && !["done","failed","cancelled","reconcile"].contains(&ledger["state"].as_str().unwrap_or("")){return Err(Error::invalid("eval_run_not_terminal"))}
    if observed.condition_observations["name"]!=request.condition()||observed.condition_observations["applied"]!=true{return Err(Error::invalid("eval_condition_not_observed"))}
    let commit=option_env!("PLUGNESS_GIT_COMMIT").filter(|v|v.len()==40&&v.bytes().all(|b|b.is_ascii_hexdigit())).ok_or(Error::invalid("eval_build_commit_unrecorded"))?;
    let result=json!({"metadata":{"model":observed.model,"effort":observed.effort,"host":{"name":observed.host,"version":observed.host_version},"plugness_commit":commit,"fingerprint":record["fingerprint_sha256"],"condition":{"name":request.condition(),"snapshot_id":record["snapshot_id"]},"turns":observed.turns,"duration_ms":observed.duration_ms},"final":observed.final_output,"trail":trail,"ledger":ledger,"observations":{"verified":true,"trail_records_verified":verified,"session":observed.session,"condition":observed.condition_observations,"runtime":observed.runtime_observations}});
    persist(request,result)
}
fn persist(request:&Request,result:Value)->Result<Value,Error>{
    let bytes=serde_json::to_vec(&result).map_err(|_|Error::invalid("eval_export_serialization"))?;
    if bytes.windows(request.token.len()).any(|part|part==request.token.as_bytes()){return Err(Error::invalid("eval_proxy_token_leaked"))}
    let output=if request.output.exists(){plugness_platform::PrivateDirectory::open(&request.output)}else{plugness_platform::PrivateDirectory::create(&request.output)}.map_err(|_|Error::invalid("eval_output_directory"))?;
    output.replace_file("native-result.json",&bytes).map_err(|_|Error::invalid("eval_output_write"))?;Ok(result)
}

fn export_baseline(request:&Request,observed:RunEvidence)->Result<Value,Error>{
    if request.condition()!="host-default" || observed.host.is_empty() || observed.host_version.is_empty()
        || observed.runtime_observations["host_stopped"]!=true
        || observed.condition_observations["native_events"].as_array().is_none_or(|v|v.is_empty())
    {return Err(Error::invalid("eval_unmanaged_observation_incomplete"))}
    let commit=option_env!("PLUGNESS_GIT_COMMIT").filter(|v|v.len()==40&&v.bytes().all(|b|b.is_ascii_hexdigit())).ok_or(Error::invalid("eval_build_commit_unrecorded"))?;
    persist(request,json!({"metadata":{"model":observed.model,"effort":observed.effort,"host":{"name":observed.host,"version":observed.host_version},"plugness_commit":commit,"fingerprint":null,"condition":{"name":"host-default","snapshot_id":null},"turns":observed.turns,"duration_ms":observed.duration_ms},"final":observed.final_output,"trail":[],"ledger":null,"observations":{"verified":true,"managed":false,"evidence_kind":"native_host_protocol","condition":observed.condition_observations,"runtime":observed.runtime_observations}}))
}
