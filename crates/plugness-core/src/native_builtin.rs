//! Compiled vendor constructors. Unsupported observations remain unavailable;
//! manifest tool declarations never become an observed inventory.
use crate::{clock::Clock,native_launcher::{Candidate,HostAdmission},config_plan::Output};
use serde_json::json;
fn failure(reason:&'static str)->Output{Output{exit_code:4,data:json!({"reason":reason,"model_started":false}),diagnostics:vec![],text:crate::claude_container::advice(reason,"claude").unwrap_or_else(||reason.into())}}
/// A level that only a container gives was required, and there is none.
pub(crate) fn below(mut output:Output,required:&std::collections::BTreeMap<String,plugness_types::Level>)->Output{
    let missing=[("EGR","egress"),("FNC","fence")].into_iter().filter_map(|(component,label)|required.get(component).filter(|level|**level>plugness_types::Level::L1).map(|level|format!("{label} L1 < {level:?}"))).collect::<Vec<_>>();
    if !missing.is_empty(){
        output.text=format!("PLG-9008 enforcement_below_required: {}. The session was not started. {}",missing.join(", "),output.text);
        output.data["code"]=json!("PLG-9008");output.data["message"]=json!(output.text);
    }
    output
}
/// The measurement that a run makes first, without a driver and without the
/// account: `apply` needs no credentials.
pub(crate) fn evidence(candidate:&Candidate<'_>)->Result<crate::host_probe::HostEvidence,Output>{
    if candidate.request.host=="codex" {
        return crate::codex_native_factory::measure(candidate).map(|(evidence,_)|evidence);
    }
    measure(candidate,false).map(|measured|measured.evidence)
}
struct Measured{evidence:crate::host_probe::HostEvidence,profile:crate::claude_launch::Profile,container:Option<crate::claude_container::Engine>,credentials:Vec<(std::ffi::OsString,std::ffi::OsString)>}
pub fn admit(candidate:&Candidate<'_>)->Result<HostAdmission,Output>{
    if candidate.request.host=="codex" {
        return crate::codex_native_factory::admit(candidate);
    }
    let Measured{evidence,profile,container,credentials}=measure(candidate,true)?;
    let now=crate::clock::SystemClock.now_ms().map_err(failure)?;
    let core=candidate.request.bundle_root.join(if cfg!(windows){"plugness.exe"}else{"plugness"});
    let request=crate::config_plan::Request{direct_ir:candidate.request.direct_ir,project_root:candidate.request.project_root,bundle_root:candidate.request.bundle_root,search_directories:candidate.request.search_directories,host:candidate.request.host,blueprint:Some(candidate.blueprint.as_str()),domain:Some(candidate.request.domain),set:candidate.request.set,core_version:candidate.request.core_version};
    let starting=crate::apply_lock::starting(candidate.request.project_root).map_err(failure)?;
    let ready=if let Some(id)=candidate.request.golden{
        let image=crate::config_golden::image(&crate::config_golden::Context{root:candidate.request.project_root,bundle:candidate.request.bundle_root,directories:candidate.request.search_directories},id).map_err(|e|Output{exit_code:e.exit_code,data:json!({"reason":e.reason,"details":e.details}),diagnostics:e.diagnostics,text:e.reason.into()})?;
        crate::config_ready::prepare_golden_measured(request,&image,&evidence,&core,now as u64)?
    }else{crate::config_ready::prepare_measured(request,&evidence,&core,now as u64)?};
    let output=crate::config_ready::execute_ready(ready,crate::config_apply::Options{confirmed:true,dry_run:false},&timestamp(now),now as u64);
    drop(starting);
    if output.exit_code!=0{return Err(output)}
    // Claude keeps its conversation logs here. State is never copied into a
    // workcell, so a later task cannot read them or report them as changes.
    let managed=crate::private_state::directory(candidate.request.project_root,".plugness/state/claude").map_err(|_|failure("native_managed_directory"))?;
    let host=crate::host_launcher::Prepared{executable:candidate.host.executable.clone(),executable_sha256:candidate.host.executable_sha256.clone(),version:candidate.host.version.clone(),arguments:candidate.host.arguments.clone()};
    let driver=crate::claude_driver::ClaudeDriver::new(host,managed).map_err(|e|failure(e.reason))?.with_launch(profile,core,credentials).with_container(container)
        .with_runtime_manifest(candidate.manifest.manifest.replay_source().clone()).map_err(|e|failure(e.reason))?
        .with_project_identity(candidate.request.project_root.to_owned(),candidate.request.domain.parse().map_err(|_|failure("native_domain_invalid"))?).map_err(|e|failure(e.reason))?
        .with_shared(crate::knowledge_index::resource(&candidate.document,"Blueprint",candidate.blueprint.as_str()).and_then(|spec|crate::shared_area::Area::of(candidate.request.project_root,&candidate.request.domain.parse().map_err(|_|"native_domain_invalid")?,candidate.blueprint.as_str(),spec)).map_err(failure)?);
    Ok(HostAdmission{evidence,driver:Box::new(driver)})
}
fn measure(candidate:&Candidate<'_>,account:bool)->Result<Measured,Output>{
    let now=crate::clock::SystemClock.now_ms().map_err(failure)?;
    let required=plugness_ir::capability::required_levels(&candidate.document,candidate.blueprint.as_str()).map_err(|_|failure("native_required_levels_invalid"))?;
    let required:std::collections::BTreeMap<String,plugness_types::Level>=required.into_iter().filter_map(|(name,level)|level.map(|level|(name.to_owned(),level))).collect();
    if !crate::claude_inventory::supported_requirements(&required,true){return Err(failure("claude_native_component_probe_unavailable"));}
    let profile=crate::claude_launch::Profile::select(&candidate.document,candidate.blueprint.as_str()).map_err(failure)?;
    let container=crate::claude_container::select(&profile,&required).map_err(|reason|below(failure(reason),&required))?;
    // Checked before any process starts: the stored Claude login is not used.
    let credentials=if account{crate::claude_launch::credentials().map_err(|reason|{
        let mut output=failure(reason);
        if reason=="claude_credentials_missing"{output.text="Set ANTHROPIC_API_KEY, ANTHROPIC_AUTH_TOKEN or CLAUDE_CODE_OAUTH_TOKEN (from `claude setup-token`). Plugness does not read the stored Claude login.".into();}
        output
    })?}else{vec![]};
    let observed=crate::claude_inventory::observe(&candidate.host,&candidate.manifest,&candidate.snapshot,&profile,container.as_ref(),std::time::Duration::from_secs(60)).map_err(|reason|{
        let mut output=failure(reason);
        if reason=="claude_qualification_model_mismatch"{output.text="Claude did not use the model declared by the Blueprint's class. Set spec.classes in plugness.yaml to haiku, sonnet, opus or a full Claude model ID, such as claude-sonnet-5-5.".into();}
        output
    })?;
    let evidence=crate::host_probe::HostEvidence::capture_claude_runtime(&candidate.host,&candidate.manifest,&candidate.snapshot,&observed,&required,now as u64).map_err(failure)?;
    Ok(Measured{evidence,profile:observed.profile().clone(),container,credentials})
}
// UTC civil date from Unix milliseconds, avoiding locale/shell formatting.
pub(crate) fn timestamp(ms:i64)->String{
    let seconds=ms.div_euclid(1000);let z=seconds.div_euclid(86400)+719468;
    let era=z.div_euclid(146097);let doe=z-era*146097;
    let yoe=(doe-doe/1460+doe/36524-doe/146096)/365;let mut year=yoe+era*400;
    let doy=doe-(365*yoe+yoe/4-yoe/100);let mp=(5*doy+2)/153;
    let day=doy-(153*mp+2)/5+1;let month=mp+if mp<10{3}else{-9};if month<=2{year+=1}
    let time=seconds.rem_euclid(86400);format!("{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",time/3600,time/60%60,time%60)
}
