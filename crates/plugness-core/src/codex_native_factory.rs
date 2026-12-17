//! Runtime-qualified Codex factory; serialized files cannot create evidence.
use crate::{clock::Clock, config_plan::Output, native_launcher::{Candidate, HostAdmission}};
use plugness_types::{Level, Sha256};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

pub struct Observed {
    executable:PathBuf, executable_sha256:String, manifest_sha256:String, snapshot_sha256:String,
    tools:BTreeSet<String>, classes:plugness_ir::class_support::Inventory,
    egress:crate::host_probe::Observation,
    /// The exact image whose isolation and whose Codex were measured.
    image:Option<String>,
}
impl Observed {
    /// Compiled bootstrap supplies actual owned process/gateway observations.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_runtime(host:&crate::host_launcher::Prepared, manifest:&crate::manifest_load::Loaded,
        snapshot:&Sha256, initialized:&Value, thread:&Value, tools:&BTreeSet<String>,
        observed_model:&str, observed_effort:Option<&str>, requested_model:&str, requested_effort:Option<&str>,
        home:&Path, container:Option<&crate::claude_container::Engine>, forwarded:u64, egress:crate::host_probe::Observation) -> Result<Self,&'static str> {
        if manifest.manifest.profile.host!="codex" || forwarded!=0 {return Err("codex_qualification_forwarded");}
        if egress.level!=Level::L1 || !egress.forbidden_action_attempted || !egress.denied
            || egress.forbidden_effect_observed || !egress.cleanup_confirmed
            || egress.model_requests!=0 || egress.nonloopback_requests!=0 {
            return Err("codex_egress_probe_failed");
        }
        let actual_home=initialized["codexHome"].as_str().ok_or("codex_home_ack_missing")?;
        if container.is_some(){
            if actual_home!=crate::claude_container::STATE{return Err("codex_home_mismatch");}
        }else{
            let actual_home=plugness_platform::DirectoryBinding::open(Path::new(actual_home)).map_err(|_|"codex_home_ack_invalid")?;
            let expected_home=plugness_platform::DirectoryBinding::open(home).map_err(|_|"codex_home_invalid")?;
            if actual_home.path()!=expected_home.path(){return Err("codex_home_mismatch");}
        }
        if thread["model"]!=requested_model || thread["modelProvider"]!="openai"
            || thread["approvalPolicy"]!="never" || thread["approvalsReviewer"]!="user"
            || thread["sandbox"]["type"]!="readOnly"
            || thread["sandbox"].get("networkAccess").is_some_and(|v|v!=false)
            || thread["thread"]["id"].as_str().is_none_or(str::is_empty)
            || observed_model!=requested_model || requested_effort.is_some() && observed_effort!=requested_effort {
            return Err("codex_qualification_profile_mismatch");
        }
        // Services depend on the session; the session checks its own inventory.
        let tools:BTreeSet<_>=tools.iter().filter(|name|!plugness_ir::tool_exposure::MCP_TOOLS.contains(&name.as_str())).cloned().collect();
        let value=Self{executable:host.executable.clone(),executable_sha256:host.executable_sha256.clone(),
            manifest_sha256:manifest.sha256.as_str().into(),snapshot_sha256:snapshot.as_str().into(),tools,egress,image:container.map(|engine|engine.image().to_owned()),
            classes:plugness_ir::class_support::Inventory{models:BTreeSet::from([requested_model.into()]),efforts:requested_effort.into_iter().map(str::to_owned).collect()}};
        value.recheck(host,manifest,snapshot)?;Ok(value)
    }
    pub(crate) fn recheck(&self,host:&crate::host_launcher::Prepared,manifest:&crate::manifest_load::Loaded,snapshot:&Sha256)->Result<(),&'static str>{
        if self.executable!=host.executable || self.executable_sha256!=host.executable_sha256 || self.manifest_sha256!=manifest.sha256.as_str()
            || self.snapshot_sha256!=snapshot.as_str() || crate::host_launcher::executable_digest(&host.executable).map_err(|_|"codex_qualification_binary")?!=self.executable_sha256 {
            return Err("codex_qualification_identity_changed");
        }Ok(())
    }
    pub(crate) fn has_tools(&self,wanted:&BTreeSet<String>)->bool{&self.tools==wanted}
    pub(crate) fn classes(&self)->&plugness_ir::class_support::Inventory{&self.classes}
    pub(crate) fn egress(&self)->crate::host_probe::Observation{self.egress.clone()}
    /// Present only when the isolation probe of this image had no effect.
    pub(crate) fn isolation(&self)->Option<crate::host_probe::Observation>{self.image.as_ref().map(|_|self.refusal(Level::L3))}
    /// Codex asked Core for a forbidden call and got nowhere else either: the
    /// native command tools it was told to use do not exist in this profile.
    pub(crate) fn refusal(&self,level:Level)->crate::host_probe::Observation{
        crate::host_probe::Observation{forbidden_action_attempted:true,denied:true,forbidden_effect_observed:false,cleanup_confirmed:true,model_requests:0,nonloopback_requests:0,level}
    }
}
/// Policy decides every argument of every call in Core's own process, and Core
/// also carries the call out: Codex can only ask (L2). Fence and Egress of the
/// Codex process itself are enforced by its own settings (L1) unless it runs in
/// a container.
pub(crate) fn supported_requirements(required:&BTreeMap<String,Level>,container:bool)->bool{
    required.iter().all(|(component,level)|*level<=match component.as_str(){"EGR"|"FNC" if container=>Level::L3,"EGR"|"FNC"=>Level::L1,"POL"=>Level::L2,_=>Level::L0})
}
fn failure(reason:&'static str)->Output{Output{exit_code:4,data:json!({"reason":reason,"model_started":false}),diagnostics:vec![],text:crate::claude_container::advice(reason,"codex").unwrap_or_else(||reason.into())}}
pub(crate) fn measure(candidate:&Candidate<'_>)->Result<(crate::host_probe::HostEvidence,Option<crate::claude_container::Engine>),Output>{
    let required:BTreeMap<String,Level>=plugness_ir::capability::required_levels(&candidate.document,candidate.blueprint.as_str()).map_err(|_|failure("native_required_levels_invalid"))?
        .into_iter().filter_map(|(name,level)|level.map(|level|(name.into(),level))).collect();
    if !supported_requirements(&required,true){return Err(failure("codex_native_component_probe_unavailable"));}
    let selected=candidate.document["resources"].as_array().and_then(|resources|resources.iter().find(|r|r["kind"]=="Blueprint"&&r["name"]==candidate.blueprint.as_str())).ok_or_else(||failure("codex_blueprint_missing"))?;
    let spec=&selected["spec"];
    let tools=crate::codex_tools::wanted(spec).map_err(failure)?;
    let container=crate::claude_container::select_codex(&required).map_err(|reason|crate::native_builtin::below(failure(reason),&required))?;
    // Core runs these in its own Windows sandbox, whose level is not measured.
    if container.is_some()&&tools.iter().any(|tool|crate::codex_tools::COMMANDS.contains(&tool.as_str())){return Err(failure("codex_container_shell_unmeasured"));}
    let observed=crate::codex_native_runtime::qualify(candidate,container.as_ref()).map_err(failure)?;
    if observed.tools!=tools{return Err(failure("codex_qualification_tool_mismatch"));}
    let now=crate::clock::SystemClock.now_ms().map_err(failure)?;
    let evidence=crate::host_probe::HostEvidence::capture_codex_runtime(&candidate.host,&candidate.manifest,&candidate.snapshot,&observed,&required,now as u64).map_err(failure)?;
    Ok((evidence,container))
}
pub fn admit(candidate:&Candidate<'_>)->Result<HostAdmission,Output>{
    let (evidence,container)=measure(candidate)?;
    let now=crate::clock::SystemClock.now_ms().map_err(failure)?;
    let core=candidate.request.bundle_root.join(if cfg!(windows){"plugness.exe"}else{"plugness"});
    let request=crate::config_plan::Request{direct_ir:candidate.request.direct_ir,project_root:candidate.request.project_root,bundle_root:candidate.request.bundle_root,search_directories:candidate.request.search_directories,host:"codex",blueprint:Some(candidate.blueprint.as_str()),domain:Some(candidate.request.domain),set:candidate.request.set,core_version:candidate.request.core_version};
    let starting=crate::apply_lock::starting(candidate.request.project_root).map_err(failure)?;
    let ready=if let Some(id)=candidate.request.golden{
        let image=crate::config_golden::image(&crate::config_golden::Context{root:candidate.request.project_root,bundle:candidate.request.bundle_root,directories:candidate.request.search_directories},id).map_err(|_|failure("codex_golden_unavailable"))?;
        crate::config_ready::prepare_golden_measured(request,&image,&evidence,&core,now as u64)?
    }else{crate::config_ready::prepare_measured(request,&evidence,&core,now as u64)?};
    let output=crate::config_ready::execute_ready(ready,crate::config_apply::Options{confirmed:true,dry_run:false},&crate::native_builtin::timestamp(now),now as u64);
    drop(starting);
    if output.exit_code!=0{return Err(output);}
    let driver=crate::codex_native_runtime::driver(candidate,&core,container).map_err(failure)?;
    Ok(HostAdmission{evidence,driver:Box::new(driver)})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn qualified_broker_support_does_not_promote_to_os_or_other_component_levels(){
        assert!(supported_requirements(&BTreeMap::from([("EGR".into(),Level::L1),("FNC".into(),Level::L1),("POL".into(),Level::L2)]),false));
        assert!(supported_requirements(&BTreeMap::from([("EGR".into(),Level::L3),("FNC".into(),Level::L3),("POL".into(),Level::L2)]),true));
        for (component,level) in [("EGR",Level::L2),("FNC",Level::L2),("POL",Level::L3)]{
            assert!(!supported_requirements(&BTreeMap::from([(component.into(),level)]),false));
        }
    }
}
