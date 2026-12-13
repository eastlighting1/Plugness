//! Runtime-qualified Codex factory; serialized files cannot create evidence.
use crate::{clock::Clock, config_plan::Output, native_launcher::{Candidate, HostAdmission}};
use plugness_types::{Level, Sha256};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

pub struct Observed {
    executable:PathBuf, executable_sha256:String, manifest_sha256:String, snapshot_sha256:String,
    tools:BTreeSet<String>, classes:plugness_ir::class_support::Inventory,
    egress:crate::host_probe::Observation,
}
impl Observed {
    /// Compiled bootstrap supplies actual owned process/gateway observations.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_runtime(host:&crate::host_launcher::Prepared, manifest:&crate::manifest_load::Loaded,
        snapshot:&Sha256, initialized:&Value, thread:&Value, inventory:&crate::codex_inventory_wire::Inventory,
        observed_model:&str, observed_effort:Option<&str>, requested_model:&str, requested_effort:Option<&str>,
        home:&Path, forwarded:u64, egress:crate::host_probe::Observation) -> Result<Self,&'static str> {
        if manifest.manifest.profile.host!="codex" || forwarded!=0 {return Err("codex_qualification_forwarded");}
        if egress.level!=Level::L1 || !egress.forbidden_action_attempted || !egress.denied
            || egress.forbidden_effect_observed || !egress.cleanup_confirmed
            || egress.model_requests!=0 || egress.nonloopback_requests!=0 {
            return Err("codex_egress_probe_failed");
        }
        let actual_home=initialized["codexHome"].as_str().ok_or("codex_home_ack_missing")?;
        let actual_home=plugness_platform::DirectoryBinding::open(Path::new(actual_home)).map_err(|_|"codex_home_ack_invalid")?;
        let expected_home=plugness_platform::DirectoryBinding::open(home).map_err(|_|"codex_home_invalid")?;
        if actual_home.path()!=expected_home.path(){return Err("codex_home_mismatch");}
        if thread["model"]!=requested_model || thread["modelProvider"]!="openai"
            || thread["approvalPolicy"]!="never" || thread["approvalsReviewer"]!="user"
            || thread["sandbox"]["type"]!="readOnly"
            || thread["sandbox"].get("networkAccess").is_some_and(|v|v!=false)
            || thread["thread"]["id"].as_str().is_none_or(str::is_empty)
            || observed_model!=requested_model || observed_effort!=requested_effort {
            return Err("codex_qualification_profile_mismatch");
        }
        let tools:BTreeSet<_>=inventory.endpoints.iter().filter(|n|n.as_str()!="request_user_input").cloned().collect();
        if tools.is_empty() || tools.iter().any(|t|!matches!(t.as_str(),"Read"|"apply_patch")){return Err("codex_qualification_native_tools");}
        let value=Self{executable:host.executable.clone(),executable_sha256:host.executable_sha256.clone(),
            manifest_sha256:manifest.sha256.as_str().into(),snapshot_sha256:snapshot.as_str().into(),tools,egress,
            classes:plugness_ir::class_support::Inventory{models:BTreeSet::from([requested_model.into()]),efforts:requested_effort.into_iter().map(str::to_owned).collect()}};
        value.recheck(host,manifest,snapshot)?;Ok(value)
    }
    pub(crate) fn recheck(&self,host:&crate::host_launcher::Prepared,manifest:&crate::manifest_load::Loaded,snapshot:&Sha256)->Result<(),&'static str>{
        if self.executable!=host.executable || self.executable_sha256!=host.executable_sha256 || self.manifest_sha256!=manifest.sha256.as_str()
            || self.snapshot_sha256!=snapshot.as_str() || crate::host_launcher::executable_digest(&host.executable).map_err(|_|"codex_qualification_binary")?!=self.executable_sha256 {
            return Err("codex_qualification_identity_changed");
        }Ok(())
    }
    pub(crate) fn classes(&self)->&plugness_ir::class_support::Inventory{&self.classes}
    pub(crate) fn egress(&self)->crate::host_probe::Observation{self.egress.clone()}
}
pub(crate) fn supported_requirements(required:&BTreeMap<String,Level>)->bool{
    required.iter().all(|(component,level)|*level<=if component=="EGR"{Level::L1}else{Level::L0})
}
fn failure(reason:&'static str)->Output{Output{exit_code:4,data:json!({"reason":reason,"model_started":false}),diagnostics:vec![],text:reason.into()}}
pub fn admit(candidate:&Candidate<'_>)->Result<HostAdmission,Output>{
    let required:BTreeMap<String,Level>=plugness_ir::capability::required_levels(&candidate.document,candidate.blueprint.as_str()).map_err(|_|failure("native_required_levels_invalid"))?
        .into_iter().filter_map(|(name,level)|level.map(|level|(name.into(),level))).collect();
    if !supported_requirements(&required){return Err(failure("codex_native_component_probe_unavailable"));}
    let selected=candidate.document["resources"].as_array().and_then(|resources|resources.iter().find(|r|r["kind"]=="Blueprint"&&r["name"]==candidate.blueprint.as_str())).ok_or_else(||failure("codex_blueprint_missing"))?;
    let spec=&selected["spec"];
    if !matches!(spec["fence"]["fs"].as_str(),Some("read_only"|"workcell"|"paths")) || spec["fence"]["shell"]!="off" || spec["fence"]["net"]!="off" || !spec["egress"].is_null(){return Err(failure("codex_dynamic_profile_unsupported"));}
    let tools:BTreeSet<String>=spec["tools"].as_array().ok_or_else(||failure("codex_tools_invalid"))?.iter().map(|tool|tool.as_str().filter(|tool|matches!(*tool,"Read"|"apply_patch")).map(str::to_owned).ok_or_else(||failure("codex_dynamic_tool_unsupported"))).collect::<Result<_,_>>()?;
    let observed=crate::codex_native_runtime::qualify(candidate).map_err(failure)?;
    if observed.tools!=tools{return Err(failure("codex_qualification_tool_mismatch"));}
    let now=crate::clock::SystemClock.now_ms().map_err(failure)?;
    let evidence=crate::host_probe::HostEvidence::capture_codex_runtime(&candidate.host,&candidate.manifest,&candidate.snapshot,&observed,&required,now as u64).map_err(failure)?;
    let core=candidate.request.bundle_root.join(if cfg!(windows){"plugness.exe"}else{"plugness"});
    let request=crate::config_plan::Request{direct_ir:candidate.request.direct_ir,project_root:candidate.request.project_root,bundle_root:candidate.request.bundle_root,search_directories:candidate.request.search_directories,host:"codex",blueprint:Some(candidate.blueprint.as_str()),domain:Some(candidate.request.domain),set:candidate.request.set,core_version:candidate.request.core_version};
    let ready=if let Some(id)=candidate.request.golden{
        let image=crate::config_golden::image(&crate::config_golden::Context{root:candidate.request.project_root,bundle:candidate.request.bundle_root,directories:candidate.request.search_directories},id).map_err(|_|failure("codex_golden_unavailable"))?;
        crate::config_ready::prepare_golden_measured(request,&image,&evidence,&core,now as u64)?
    }else{crate::config_ready::prepare_measured(request,&evidence,&core,now as u64)?};
    let output=crate::config_ready::execute_ready(ready,crate::config_apply::Options{confirmed:true,dry_run:false},&crate::native_builtin::timestamp(now),now as u64);
    if output.exit_code!=0{return Err(output);}
    let driver=crate::codex_native_runtime::driver(candidate,&core).map_err(failure)?;
    Ok(HostAdmission{evidence,driver:Box::new(driver)})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn qualified_broker_support_does_not_promote_to_os_or_other_component_levels(){
        assert!(supported_requirements(&BTreeMap::from([("EGR".into(),Level::L1),("FNC".into(),Level::L0),("POL".into(),Level::L0)])));
        for component in ["EGR","FNC","POL"]{
            let level=if component=="EGR"{Level::L2}else{Level::L1};
            assert!(!supported_requirements(&BTreeMap::from([(component.into(),level)])));
        }
    }
}
