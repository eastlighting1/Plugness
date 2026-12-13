//! Shared compiled-native admission assembly; request data never supplies probe evidence.
use crate::{backend::Adapter,clock::Clock,config_plan::Output,config_run::Request};
use serde_json::{Value,json};
use std::{collections::BTreeMap,sync::{OnceLock,Mutex},time::Duration};
use plugness_types::{Name,Sha256};
pub struct Candidate<'a>{pub request:Request<'a>,pub document:Value,pub snapshot:Sha256,pub manifest:crate::manifest_load::Loaded,pub host:crate::host_launcher::Prepared,pub blueprint:Name,pub brief:Name}
pub struct HostAdmission{pub evidence:crate::host_probe::HostEvidence,pub driver:Box<dyn crate::session_driver::Driver>}
pub type Factory=for<'a> fn(&Candidate<'a>)->Result<HostAdmission,Output>;
static FACTORIES:OnceLock<Mutex<BTreeMap<String,Factory>>>=OnceLock::new();
pub fn register(host:&str,factory:Factory)->Result<(),&'static str>{
 if !matches!(host,"codex"|"claude"){return Err("native_host_unknown")}
 let mut table=FACTORIES.get_or_init(Default::default).lock().map_err(|_|"native_registry_poisoned")?;
 if table.contains_key(host){return Err("native_host_already_registered")}table.insert(host.into(),factory);Ok(())
}
fn failure(code:u8,reason:&'static str)->Output{Output{exit_code:code,data:json!({"reason":reason,"model_started":false}),diagnostics:vec![],text:reason.into()}}
fn classify(_: &str,b:&[u8])->bool{std::str::from_utf8(b).is_ok()&&!b.contains(&0)}
pub fn with_admission(request:Request<'_>,launch:&mut dyn FnMut(crate::config_launcher::Admission<'_>)->Output)->Output{
    if request.timeout.is_zero()
        || request.timeout > Duration::from_secs(86400)
        || !matches!(request.host, "claude" | "codex")
        || request.domain.parse::<plugness_types::DomainId>().is_err()
        || request
            .blueprint
            .is_some_and(|b| b.parse::<plugness_types::Name>().is_err())
        || request
            .set
            .iter()
            .any(|s| crate::frontend_compile_params::SetArgument::parse(s).is_err())
    {
        return failure(2, "invalid_run_arguments");
    }
    let manifest = match crate::manifest_load::load(request.bundle_root, request.host) {
        Ok(m) => m,
        Err(_) => return failure(4, "host_manifest_unavailable"),
    };
    let mut checked_source=None;
    let mut golden_image=None;
    let mut snapshot=None;
    let document: Value = if let Some(id) = request.golden {
        if !request.set.is_empty() {
            return failure(2, "golden_set_overrides_not_supported");
        }
        match crate::config_golden::image(
            &crate::config_golden::Context {
                root: request.project_root,
                bundle: request.bundle_root,
                directories: request.search_directories,
            },
            id,
        ) {
            Ok(image) => { snapshot=image.value["snapshotId"].as_str().and_then(|s|s.strip_prefix("sha256:")).and_then(|s|s.parse().ok());let doc=image.value["ir"].clone();golden_image=Some(image);doc },
            Err(e) => {
                return Output {
                    exit_code: e.exit_code,
                    data: json!({"reason":e.reason,"details":e.details}),
                    diagnostics: e.diagnostics,
                    text: e.reason.into(),
                };
            }
        }
    } else {
        match crate::config_publish::check(
            crate::config_load::Request {
                project_root: request.project_root,
                source: crate::config_load::Source::Frontend {
                    explicit: None,
                    lock_path: &request.bundle_root.join("frontends.lock"),
                    search_directories: request.search_directories,
                    reproduce: false,
                },
                core_version: request.core_version,
                compile_options: json!({"selector":{"domain":request.domain,"blueprint":request.blueprint},"args":{"set":request.set}}),
                limits: Default::default(),
                max_source_bytes: plugness_ir::document::MAX_IR_BYTES as u64,
            }.with_ir(request.direct_ir),
            &manifest.manifest.profile.tools,
            &Default::default(),
            Some(&manifest.manifest.extractors),
            crate::extension_code::Limits {
                max_entries: 10000,
                max_bytes: 64 * 1024 * 1024,
            },
            classify,
        ) {
            Ok(crate::config_publish::Check::Ready(checked)) => {snapshot=Some(checked.digest().clone());let doc=checked.document().clone();checked_source=Some(checked);doc},
            Ok(
                crate::config_publish::Check::Rejected(report)
                | crate::config_publish::Check::Pending(report),
            ) => {
                return Output {
                    exit_code: 3,
                    data: json!({"reason":"configuration_not_accepted","pending_rules":report.configuration.pending_rule_ids}),
                    diagnostics: report
                        .configuration
                        .frontend_diagnostics
                        .into_iter()
                        .chain(report.configuration.diagnostics.iter().map(|d| d.to_json()))
                        .collect(),
                    text: "Run configuration was not accepted.".into(),
                };
            }
            Err(e) => {
                let e = crate::cli_failure::from_error(&e, "frontend");
                return Output {
                    exit_code: e.exit_code,
                    data: json!({"reason":e.reason,"details":e.details}),
                    diagnostics: e.diagnostics,
                    text: e.reason.into(),
                };
            }
        }
    };
    let Some(resources) = document["resources"].as_array() else {
        return failure(3, "run_resources_missing");
    };
    let blueprints = resources
        .iter()
        .filter(|r| r["kind"] == "Blueprint" && request.blueprint.is_none_or(|b| r["name"] == b))
        .collect::<Vec<_>>();
    if blueprints.len() != 1 {
        return failure(2, "run_blueprint_missing_or_ambiguous");
    }
    let brief_name = if request.brief_file.is_some() {
        "runtime"
    } else {
        let briefs = resources
            .iter()
            .filter(|r| r["kind"] == "Brief" && r["spec"].get("from").is_some())
            .collect::<Vec<_>>();
        if briefs.len() != 1 {
            return failure(2, "run_brief_missing_or_ambiguous");
        }
        briefs[0]["name"].as_str().unwrap_or("")
    };
    let brief_path = request.brief_file.map(|p| {
        if p.is_absolute() {
            p.to_owned()
        } else {
            request.project_root.join(p)
        }
    });
    if let Err(e) = crate::brief_runtime::resolve(&document, brief_name, brief_path.as_deref()) {
        let mut out = failure(3, "run_brief_invalid");
        out.data["code"] = json!(e.code);
        out.data["path"] = json!(e.key_path);
        return out;
    }
    let prepared = match crate::host_launcher::prepare(
        &manifest.manifest,
        request.host_args,
        request.search_directories,
        &request.project_root.join(".plugness/generated/bin"),
        request.project_root,
    ) {
        Ok(p) => p,
        Err(e) => return failure(e.exit_code, e.reason),
    };

    let blueprint:Name=match blueprints[0]["name"].as_str().and_then(|s|s.parse().ok()){Some(n)=>n,None=>return failure(3,"run_blueprint_invalid")};
    let brief:Name=match brief_name.parse(){Ok(n)=>n,Err(_)=>return failure(3,"run_brief_invalid")};
    let Some(snapshot)=snapshot else{return failure(3,"run_snapshot_invalid")};
    let candidate=Candidate{request,document,snapshot,manifest,host:prepared,blueprint,brief};
    let factory=FACTORIES.get_or_init(Default::default).lock().ok().and_then(|m|m.get(request.host).copied());
    let factory=factory.unwrap_or(crate::native_builtin::admit);
    let mut admitted=match factory(&candidate){Ok(a)=>a,Err(e)=>return e};
    let clock=crate::clock::SystemClock;
    let now=match clock.now_ms(){Ok(n)=>n,Err(e)=>return failure(4,e)};
    if let Err(e)=admitted.evidence.recheck(now as u64){return failure(4,e)}
    if admitted.evidence.host!=request.host || admitted.evidence.version!=candidate.host.version || admitted.evidence.executable_sha256!=candidate.host.executable_sha256 || admitted.evidence.manifest_sha256!=candidate.manifest.sha256.as_str() || admitted.evidence.snapshot_sha256!=candidate.snapshot.as_str(){return failure(4,"native_host_evidence_mismatch")}
    if let Some(checked)=checked_source{if checked.publish(classify).is_err(){return failure(3,"run_publish_changed")}}
    let domain=match request.domain.parse(){Ok(d)=>d,Err(_)=>return failure(2,"run_domain_invalid")};
    let profile=candidate.manifest.manifest.profile.to_host_profile();
    let preflight=crate::session_preflight::Request{root:request.project_root,snapshot:&candidate.snapshot,domain:&domain,blueprint:&candidate.blueprint,brief:&candidate.brief,brief_file:brief_path.as_deref(),profile:&profile,manifest_digest:&candidate.manifest.sha256,configuration_digest:&candidate.snapshot,host_version:&candidate.host.version,measurement:crate::session_preflight::Measurement{host:request.host,binary_version:&candidate.host.version,manifest_digest:&candidate.manifest.sha256,configuration_digest:&candidate.snapshot,measured_at:admitted.evidence.captured_at as i64,levels:&admitted.evidence.levels,mechanisms:&admitted.evidence.mechanisms},now};
    let mut prepared=match if let Some(image)=golden_image.as_ref(){crate::session_preflight::prepare_golden(preflight,image)}else{crate::session_preflight::prepare(preflight)}{Ok(p)=>p,Err(e)=>return failure(3,e.reason)};
    let base=prepared.brief().values["base_commit"].as_str().unwrap_or("none").to_owned();
    assemble(request,&candidate,&mut admitted,prepared,base,launch)
}

fn assemble(request:Request<'_>,candidate:&Candidate<'_>,admitted:&mut HostAdmission,mut prepared:crate::session_preflight::Prepared,mut base:String,launch:&mut dyn FnMut(crate::config_launcher::Admission<'_>)->Output)->Output{
    let git_needed=base!="none" || request.project_root.join(".git").exists();
    let git=if git_needed{
        let found=request.search_directories.iter().filter_map(|d|d.canonicalize().ok()).filter(|d|!d.starts_with(request.project_root)).map(|d|d.join(if cfg!(windows){"git.exe"}else{"git"})).find(|p|p.is_file());
        match found.and_then(|p|crate::git_process::Runner::new(&p).ok()){Some(g)=>Some(g),None=>return failure(4,"native_git_unavailable")}
    }else{None};
    let hook_path=request.project_root.join(".plugness/state/git-hooks");
    let hooks=if git_needed{match if hook_path.exists(){plugness_platform::PrivateDirectory::open(&hook_path)}else{plugness_platform::PrivateDirectory::create(&hook_path)}{Ok(h)=>Some(h),Err(_)=>return failure(4,"native_git_hooks_unavailable")}}else{None};
    if base=="HEAD"{
        let args=["-c".into(),"core.hooksPath=".into(),"rev-parse".into(),"--verify".into(),"HEAD^{commit}".into()];
        let out=match git.as_ref().unwrap().run(request.project_root,&args,Duration::from_secs(5),4096){Ok(o) if o.success=>o,_=>return failure(4,"native_git_head_unavailable")};
        base=match String::from_utf8(out.stdout){Ok(s)=>s.trim().to_owned(),Err(_)=>return failure(3,"native_git_commit_invalid")};
        if let Err(e)=prepared.resolve_base_commit(&base){return failure(3,e.reason)}
    }
    let mut live=match crate::backend_live::Files::open(request.project_root){Ok(l)=>l,Err(_)=>return failure(4,"native_live_unavailable")};
    let view=match live.call(prepared.domain(),"read",&json!({"scope":"domain","id":prepared.domain().as_str()}),std::time::Instant::now()+Duration::from_secs(2)){Ok(v)=>v,Err(_)=>return failure(4,"native_live_unavailable")};
    let revision=match view["revision"].as_i64(){Some(r)=>r,None=>return failure(4,"native_live_revision_invalid")};
    let tools=match crate::session_lifecycle::expected_tools(&prepared){Ok(t)=>t,Err(e)=>return failure(3,e.reason)};
    let extensions=match crate::extension_code::inspect(request.project_root,&candidate.document,crate::extension_code::Limits{max_entries:10000,max_bytes:64*1024*1024},classify){Ok(r) if r.failures.is_empty()=>r,_=>return failure(3,"native_extension_code_unavailable")};
    let hashes:Result<BTreeMap<String,Sha256>,_>=extensions.hashes.into_iter().map(|(n,h)|h.sha256.parse().map(|h|(n,h))).collect();
    let hashes=match hashes{Ok(h)=>h,Err(_)=>return failure(3,"native_extension_hash_invalid")};
    let mut store=match crate::sqlite_store::Store::open(request.project_root,prepared.domain(),Default::default()){Ok(s)=>s,Err(_)=>return failure(4,"native_ledger_unavailable")};
    let clock=crate::clock::SystemClock;
    let now=match clock.now_ms(){Ok(n)=>n,Err(e)=>return failure(4,e)};
    let mut random=[0u8;16];if getrandom::fill(&mut random).is_err(){return failure(4,"native_random_unavailable")}
    let nonce=random.iter().map(|b|format!("{b:02x}")).collect::<String>();
    let attempt=format!("attempt-{nonce}");let owner=format!("owner-{nonce}");let lease=format!("lease-{nonce}");
    let path=match ".plugness/state/w".parse(){Ok(p)=>p,Err(_)=>return failure(4,"native_workcell_root_invalid")};
    let goal=prepared.brief().values.get("goal").and_then(Value::as_str).unwrap_or("Execute the admitted Brief").to_owned();
    let generated=now.to_string();let handoff=crate::session_volume::Handoff{attempt_id:&attempt,contract_version:1,generated:&generated,goal:&goal,completed:&[],verification:&[],failed:&[],uncertain:None,next:None,idempotency_keys:&[]};
    let (workcell,finish,mode)=match (git.as_ref(),hooks.as_ref(),base.as_str()){
      (Some(git),Some(hooks),"none")=>(crate::session_lifecycle::Workcell::CopyWithGit{git,hooks},crate::session_finish::Mode::CopyGit{git,hooks},"copy"),
      (Some(git),Some(hooks),_)=>(crate::session_lifecycle::Workcell::Git{base_commit:&base,git,hooks},crate::session_finish::Mode::Git{base:&base,head:"HEAD",git,hooks},"worktree"),
      _=>(crate::session_lifecycle::Workcell::Copy,crate::session_finish::Mode::Copy,"copy")
    };
    let mut executor=crate::check_executor::Installed::new(request.bundle_root);let mut shield=crate::session_delivery::NoSelectedShield;
    launch(crate::config_launcher::Admission{prepared,evidence:&admitted.evidence,fingerprint:plugness_ir::fingerprint::Input{plugness_version:Some(request.core_version),driver_version:Some(request.core_version),extension_code_hashes:Some(&hashes),live_revision_at_start:Some(revision),workcell:Some(plugness_ir::fingerprint::Workcell{mode,base_commit:&base}),launched_by:Some(plugness_ir::fingerprint::LaunchedBy::Plugness),..Default::default()},options:crate::session_lifecycle::Options{owner:&owner,attempt:&attempt,lease:&lease,lease_ms:if request.host=="codex" {120000} else {30000},max_concurrent:1,budget_open:true,workcell_root:&path,workcell,expected_tools:&tools,tool_check_timeout:Duration::from_secs(if request.host=="codex" {60} else {10})},execution:crate::config_run::Execution{poll:crate::session_loop::Limits{poll:Duration::from_millis(100),deadline:request.timeout,max_attempts:3,retry_delay_ms:100},finish,workcell_root:&path,handoff:&handoff,artifacts:&[]},store:&mut store,driver:admitted.driver.as_mut(),executor:&mut executor,shield:&mut shield,clock:&clock})
}
