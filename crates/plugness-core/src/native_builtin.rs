//! Compiled vendor constructors. Unsupported observations remain unavailable;
//! manifest tool declarations never become an observed inventory.
use crate::{clock::Clock,native_launcher::{Candidate,HostAdmission},config_plan::Output};
use serde_json::json;
fn failure(reason:&'static str)->Output{Output{exit_code:4,data:json!({"reason":reason,"model_started":false}),diagnostics:vec![],text:reason.into()}}
pub fn admit(candidate:&Candidate<'_>)->Result<HostAdmission,Output>{
    if candidate.request.host=="codex" {
        return crate::codex_native_factory::admit(candidate);
    }
    let now=crate::clock::SystemClock.now_ms().map_err(failure)?;
    let required=plugness_ir::capability::required_levels(&candidate.document,candidate.blueprint.as_str()).map_err(|_|failure("native_required_levels_invalid"))?;
    let required=required.into_iter().filter_map(|(name,level)|level.map(|level|(name.to_owned(),level))).collect();
    let observed=crate::claude_inventory::observe(&candidate.host,&candidate.manifest,&candidate.snapshot,&candidate.request.project_root.join(".plugness/state/sandbox-journal"),std::time::Duration::from_secs(30)).map_err(failure)?;
    let evidence=crate::host_probe::HostEvidence::capture_claude_runtime(&candidate.host,&candidate.manifest,&candidate.snapshot,&observed,&required,now as u64).map_err(failure)?;
    // L0 requires no positive claim. Positive levels above require fresh
    // component probes; capture_required refuses them rather than assuming hooks.
    let core=candidate.request.bundle_root.join(if cfg!(windows){"plugness.exe"}else{"plugness"});
    let request=crate::config_plan::Request{direct_ir:candidate.request.direct_ir,project_root:candidate.request.project_root,bundle_root:candidate.request.bundle_root,search_directories:candidate.request.search_directories,host:candidate.request.host,blueprint:Some(candidate.blueprint.as_str()),domain:Some(candidate.request.domain),set:candidate.request.set,core_version:candidate.request.core_version};
    let ready=if let Some(id)=candidate.request.golden{
        let image=crate::config_golden::image(&crate::config_golden::Context{root:candidate.request.project_root,bundle:candidate.request.bundle_root,directories:candidate.request.search_directories},id).map_err(|e|Output{exit_code:e.exit_code,data:json!({"reason":e.reason,"details":e.details}),diagnostics:e.diagnostics,text:e.reason.into()})?;
        crate::config_ready::prepare_golden_measured(request,&image,&evidence,&core,now as u64)?
    }else{crate::config_ready::prepare_measured(request,&evidence,&core,now as u64)?};
    let output=crate::config_ready::execute_ready(ready,crate::config_apply::Options{confirmed:true,dry_run:false},&timestamp(now),now as u64);
    if output.exit_code!=0{return Err(output)}
    let managed=candidate.request.project_root.join(".plugness/generated/claude");
    std::fs::create_dir_all(&managed).map_err(|_|failure("native_managed_directory"))?;
    plugness_platform::restrict_owned_path(&managed,true).map_err(|_|failure("native_managed_directory"))?;
    let host=crate::host_launcher::Prepared{executable:candidate.host.executable.clone(),executable_sha256:candidate.host.executable_sha256.clone(),version:candidate.host.version.clone(),arguments:candidate.host.arguments.clone()};
    let driver=crate::claude_driver::ClaudeDriver::new(host,managed).map_err(|e|failure(e.reason))?
        .with_runtime_manifest(candidate.manifest.manifest.replay_source().clone()).map_err(|e|failure(e.reason))?
        .with_project_identity(candidate.request.project_root.to_owned(),candidate.request.domain.parse().map_err(|_|failure("native_domain_invalid"))?).map_err(|e|failure(e.reason))?;
    Ok(HostAdmission{evidence,driver:Box::new(driver)})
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
