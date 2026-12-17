//! Single-use complete plan with process-local host evidence and fresh file
//! observations. Serialized plan output is never an apply authorization.
use crate::{
    apply_transaction, config_load,
    config_plan::{Output, Request},
    config_prepare,
    host_probe::HostEvidence,
};
use plugness_ir::{applied_record, canonical, freshness::FileRead};
use plugness_types::Sha256;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
pub(crate) const MAX: u64 = 512 * 1024 * 1024;
const SOURCE_MAX: u64 = plugness_ir::document::MAX_IR_BYTES as u64;
pub struct Ready {
    root: PathBuf,
    golden: Option<crate::golden_image::Image>,
    document: Value,
    artifacts: Option<crate::snapshot_publication::Artifacts>,
    transaction: apply_transaction::Prepared,
    evidence: crate::apply_evidence::Seal,
    dependencies: crate::apply_dependencies::Seal,
    host_executable: PathBuf,
    host_sha256: String,
    expires_at: u64,
    captured_at: u64,
    output: Output,
}
pub(crate) fn failure(reason: &str) -> Output {
    Output {
        exit_code: 4,
        data: json!({"reason":reason}),
        diagnostics: vec![],
        text: reason.into(),
    }
}
fn limits() -> crate::extension_code::Limits {
    crate::extension_code::Limits {
        max_entries: 10000,
        max_bytes: 64 * 1024 * 1024,
    }
}
fn classify(_: &str, bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0)
}
fn target(
    record: applied_record::File,
    before: Option<FileRead>,
    after: Vec<u8>,
) -> apply_transaction::Target {
    apply_transaction::Target {
        change: crate::apply_backup::Change {
            path: record.path.clone(),
            before: before.map(|v| v.sha256),
            after,
        },
        record,
    }
}
pub fn prepare_measured(
    request: Request<'_>,
    evidence: &HostEvidence,
    core_executable: &Path,
    now_ms: u64,
) -> Result<Ready, Output> {
    if request.direct_ir.is_some() && !request.set.is_empty() {
        return Err(failure("direct_ir_conflict"));
    }
    evidence.recheck(now_ms).map_err(failure)?;
    let root = request
        .project_root
        .canonicalize()
        .map_err(|_| failure("project_unavailable"))?;
    let loaded = crate::manifest_load::load(request.bundle_root, request.host)
        .map_err(|_| failure("host_manifest_unavailable"))?;
    let lock_path: plugness_types::ProjectPath = "frontends.lock".parse().expect("fixed path");
    let lock_read = if request.direct_ir.is_none() {
        Some(crate::source_reader::read_bytes(request.bundle_root, &lock_path, SOURCE_MAX)
            .map_err(|_| failure("frontend_lock_unavailable"))?.0)
    } else {
        None
    };
    if evidence.host != request.host || evidence.manifest_sha256 != loaded.sha256.as_str() {
        return Err(failure("host_evidence_identity_mismatch"));
    }
    let mut report=crate::manifest_plan::inspect_generated(&loaded,&plugness_ir::semantic::ToolClasses::default(),config_load::Request{
        project_root:&root,source:config_load::Source::Frontend{explicit:None,lock_path:&request.bundle_root.join("frontends.lock"),search_directories:request.search_directories,reproduce:false},
        core_version:request.core_version,compile_options:json!({"selector":{"domain":request.domain,"blueprint":request.blueprint},"args":{"set":request.set}}),
        limits:crate::frontend_process::Limits::default(),max_source_bytes:SOURCE_MAX,
    }.with_ir(request.direct_ir),crate::manifest_plan::GeneratedRequest{selection:request.blueprint,measured_version:Some(&evidence.version),measured_levels:&evidence.levels,mechanisms:Some(&evidence.mechanisms),extension_limits:limits()},classify).map_err(|_|failure("measured_plan_inspection_failed"))?;
    if let Some(classes)=evidence.observed_classes.as_ref(){
        let document=&report.preparation.prepared.as_ref().ok_or_else(||failure("prepared_candidate_missing"))?.candidate.normalized.value;
        let assessed=plugness_ir::class_support::assess(document,Some(classes),request.blueprint).map_err(failure)?;
        if !assessed.errors.is_empty()||!assessed.pending.is_empty(){return Err(failure("observed_class_mismatch"));}
        report.preparation.class_support=Some(assessed);
        report.preparation.class_diagnostics.clear();
        if let Some(options)=report.codex_options.as_mut(){qualify_codex_options(options)?;}
    }
    let preparation = &mut report.preparation;
    if preparation.state != config_prepare::State::PreparedIncomplete
        || !preparation.configuration.pending.is_empty()
        || !preparation.configuration.pending_rule_ids.is_empty()
        || preparation
            .class_support
            .as_ref()
            .is_some_and(|c| !c.pending.is_empty())
    {
        return Err(failure("plan_acceptance_incomplete"));
    }
    let assessments = preparation
        .host
        .as_ref()
        .ok_or_else(|| failure("host_assessment_missing"))?
        .assessments
        .iter()
        .map(|a| (a.blueprint.as_str(), &a.assessment))
        .collect::<Vec<_>>();
    let aggregate = plugness_ir::plan_aggregate::aggregate(&assessments)
        .map_err(|_| failure("host_assessment_invalid"))?;
    if !plugness_ir::plan_aggregate::session_admissible(&assessments)
        .map_err(|_|failure("host_assessment_invalid"))? {
        let mut output=failure("host_capability_rejected");
        output.data["pending"]=json!(aggregate.pending.iter().map(|p|json!({"blueprint":p.blueprint,"component":p.component,"reason":p.reason})).collect::<Vec<_>>());
        output.data["components"]=json!(aggregate.components.iter().map(|c|json!({"component":c.component,"required":c.required.map(|v|format!("{v:?}")),"measured":c.measured.map(|v|format!("{v:?}")),"status":format!("{:?}",c.status)})).collect::<Vec<_>>());
        return Err(output);
    }
    let prepared = preparation
        .prepared
        .take()
        .ok_or_else(|| failure("prepared_candidate_missing"))?;
    let digest: Sha256 = prepared
        .candidate
        .id
        .strip_prefix("sha256:")
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| failure("candidate_digest_invalid"))?;
    if evidence.snapshot_sha256 != digest.as_str() {
        return Err(failure("probe_configuration_mismatch"));
    }
    let document = prepared.candidate.normalized.value.clone();
    let sources = match &report.inspection.outcome {
        crate::config_inspection::Outcome::Inspected {
            sources: Some(s), ..
        } => s,
        _ => return Err(failure("source_observations_missing")),
    };
    let stamps = sources
        .observations
        .iter()
        .map(|(name, read)| (name.clone(), read.after))
        .collect::<BTreeMap<_, _>>();
    let artifacts =
        crate::snapshot_publication::Artifacts::from_candidate(prepared.candidate, &stamps)
            .map_err(|_| failure("snapshot_artifacts_invalid"))?;
    let (targets,mut files,core,core_hash)=prepare_targets(&request,&root,&loaded,&digest,report.codex_options.as_ref(),core_executable)?;
    let mut dependency_specs = vec![
        crate::apply_dependencies::Spec {
            root: request.bundle_root.to_owned(),
            path: loaded.source.clone(),
            expected: loaded.sha256.clone(),
            max_bytes: crate::manifest_yaml::MAX_BYTES as u64,
        },
        crate::apply_dependencies::Spec {
            root: core
                .parent()
                .ok_or_else(|| failure("core_parent_missing"))?
                .to_owned(),
            path: core
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| failure("core_name_invalid"))?,
            expected: core_hash
                .parse()
                .map_err(|_| failure("core_digest_invalid"))?,
            max_bytes: MAX,
        },
    ];
    // Direct JSON is not one of its own declared inputs. Pin the file
    // observed during validation as a dependency of this sealed plan.
    if let Some(path) = request.direct_ir {
        let read = sources.observations.get(path.as_str())
            .ok_or_else(|| failure("direct_ir_observation_missing"))?;
        dependency_specs.push(crate::apply_dependencies::Spec {
            root: root.clone(),
            path: path.clone(),
            expected: read.sha256.clone(),
            max_bytes: SOURCE_MAX,
        });
    }
    if let Some(lock_read) = lock_read {
        if lock_read.sha256.as_str() == crate::frontend_lock::split_digest() {
            if let Some(frontend) = &report.inspection.selected {
                let path = format!("{}.lock", frontend.name).parse().map_err(|_| failure("frontend_lock_unavailable"))?;
                let read = crate::source_reader::read_bytes(request.bundle_root, &path, SOURCE_MAX)
                    .map_err(|_| failure("frontend_lock_unavailable"))?.0;
                dependency_specs.push(crate::apply_dependencies::Spec {
                    root: request.bundle_root.to_owned(),
                    path,
                    expected: read.sha256,
                    max_bytes: SOURCE_MAX,
                });
            }
        }
        dependency_specs.push(crate::apply_dependencies::Spec {
            root: request.bundle_root.to_owned(),
            path: lock_path,
            expected: lock_read.sha256,
            max_bytes: SOURCE_MAX,
        });
    }
    if let Some(frontend) = &report.inspection.selected {
        let executable = frontend
            .executable
            .canonicalize()
            .map_err(|_| failure("frontend_executable_unavailable"))?;
        dependency_specs.push(crate::apply_dependencies::Spec {
            root: executable
                .parent()
                .ok_or_else(|| failure("frontend_parent_missing"))?
                .to_owned(),
            path: executable
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| failure("frontend_name_invalid"))?,
            expected: document["frontend"]["binarySha256"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| failure("frontend_hash_invalid"))?,
            max_bytes: MAX,
        });
    }
    let dependencies = crate::apply_dependencies::capture(&dependency_specs)
        .map_err(|_| failure("plan_dependencies_changed"))?;
    let source_evidence =
        crate::apply_evidence::capture(&root, &document, &digest, SOURCE_MAX, limits(), classify)
            .map_err(|error| {
                failure(match error {
                    crate::apply_evidence::Error::ExtensionsChanged => "plan_extensions_changed",
                    _ => "plan_sources_changed",
                })
            })?;
    let transaction = apply_transaction::prepare(
        &root,
        request.host,
        &digest,
        &loaded.manifest.profile.manifest_version,
        targets,
        MAX,
    )
    .map_err(|_| failure("apply_preparation_failed"))?;
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    let output = Output {
        exit_code: 0,
        data: json!({"reason":"ready","plan":{"snapshot_id":format!("sha256:{}",digest.as_str()),"host":request.host,"files":files,"probe_expires_at":evidence.expires_at}}),
        diagnostics: vec![],
        text: format!("Ready to apply {} managed files.", files.len()),
    };
    Ok(Ready {
        golden:None,
        root,
        document,
        artifacts:Some(artifacts),
        transaction,
        evidence: source_evidence,
        dependencies,
        host_executable: evidence.executable.clone(),
        host_sha256: evidence.executable_sha256.clone(),
        expires_at: evidence.expires_at,
        captured_at: evidence.captured_at,
        output,
    })
}
impl Ready {
    pub fn output(&self) -> &Output {
        &self.output
    }
}
pub fn execute_ready(
    ready: Ready,
    options: crate::config_apply::Options,
    timestamp: &str,
    now_ms: u64,
) -> Output {
    let Ready {
        golden,
        root,
        document,
        artifacts,
        transaction,
        evidence,
        dependencies,
        host_executable,
        host_sha256,
        expires_at,
        captured_at,
        mut output,
    } = ready;
    if options.dry_run || !options.confirmed {
        output.data["apply"] =
            json!({"confirmed":options.confirmed,"dry_run":options.dry_run,"written":false});
        if !options.dry_run {
            output.exit_code = 2;
            output.data["reason"] = json!("confirmation_required");
        }
        return output;
    }
    if now_ms < captured_at
        || now_ms >= expires_at
        || crate::host_launcher::executable_digest(&host_executable)
            .ok()
            .as_deref()
            != Some(&host_sha256)
    {
        return failure("host_evidence_expired_or_changed");
    }
    if crate::private_state::directory(&root, ".plugness/state").is_err() {
        return failure("private_state_unavailable");
    }
    let publication_lock = match crate::apply_lock::wait(&root, crate::apply_lock::PATH, std::time::Duration::from_secs(10)) {
        Ok(g) => g,
        Err(_) => return failure("apply_lock_unavailable"),
    };
    if evidence.recheck(classify).is_err() || dependencies.recheck().is_err() {
        return failure("plan_changed_before_apply");
    }
    let digest=if let Some(artifacts)=artifacts.as_ref(){artifacts.digest().clone()}else{
        match golden.as_ref().and_then(|image|image.value["snapshotId"].as_str()).and_then(|s|s.strip_prefix("sha256:")).and_then(|s|s.parse().ok()){Some(d)=>d,None=>return failure("golden_snapshot_invalid")}
    };
    if let Some(artifacts)=artifacts.as_ref(){
        if let Err(error)=crate::snapshot_publication::publish(&root,artifacts){
            let mut output=failure("snapshot_publication_failed");
            output.data["detail"]=json!(format!("{error:?}"));
            return output
        }
        if crate::active_reference::read(&root).ok().flatten().as_ref()!=Some(&digest){return failure("active_snapshot_changed_after_publication")}
    }else if let Some(image)=golden.as_ref(){
        // Golden execution has its own content-addressed pin. Never replace a
        // shared source-backed sidecar or its filesystem freshness stamps.
        if crate::golden_image::publish(&root,image).is_err(){return failure("golden_pin_publication_failed")}
    }
    let rebound=match if let Some(image)=golden.as_ref(){crate::apply_evidence::capture_golden(&root,image,&digest,limits(),classify)}else{crate::apply_evidence::capture(&root,&document,&digest,SOURCE_MAX,limits(),classify)}{Ok(e)=>e,Err(_)=>return failure("sources_changed_after_publication")};
    if artifacts.is_some() && crate::active_reference::read(&root).ok().flatten().as_ref()!=Some(&digest){return failure("active_snapshot_changed_after_publication")}
    let bound = match transaction.with_evidence(rebound) {
        Ok(b) => b.with_dependencies(dependencies),
        Err(_) => return failure("apply_binding_failed"),
    };
    // The transaction reacquires the same cooperative lock and rechecks the
    // captured active/source/dependency baseline before its first target write.
    drop(publication_lock);
    match bound.execute(timestamp, classify) {
        Ok(report) => {
            let success = report.targets.failure.is_none()
                && report.record_failure.is_none()
                && report.record_state != apply_transaction::RecordState::NotWritten;
            output.exit_code = if success { 0 } else { 1 };
            output.data["apply"] = json!({"written":success,"snapshot_published":artifacts.is_some(),"golden_published":golden.is_some(),"backup":report.targets.backup,"record":format!("{:?}",report.record_state),"files":report.targets.files.iter().map(|f|json!({"path":f.path.as_str(),"state":format!("{:?}",f.state)})).collect::<Vec<_>>()});
            output.data["reason"] = json!(if success {
                "applied"
            } else {
                "apply_partial_failure"
            });
            output.text = if success {
                "Managed host configuration applied."
            } else {
                "Apply stopped; inspect per-file states and backup."
            }
            .into();
            output
        }
        Err(cause) => {
            let mut o = failure("apply_execution_failed");
            o.data["cause"] = json!(format!("{cause:?}").chars().take(400).collect::<String>());
            o.exit_code = 1;
            o.data["snapshot_published"] = json!(artifacts.is_some());
            o.data["golden_published"]=json!(golden.is_some());
            o
        }
    }
}

// A measured dynamic broker keeps Codex read-only and performs writes in Core.
// This is not the legacy native-shell Fence translation. Never call for a
// declaration-only report or erase unknown future acceptance conditions.
pub(crate) fn qualify_codex_options(report:&mut plugness_ir::codex_options::Report)->Result<(),Output>{
    if !report.shared{return Err(failure("codex_shared_profile_required"));}
    for options in &mut report.blueprints{
        if crate::codex_tools::wanted(&json!({"tools":options.tools})).is_err()
            || !matches!(options.fence["fs"].as_str(),Some("read_only"|"workcell"|"paths")){
            return Err(failure("codex_dynamic_profile_unsupported"));
        }
        options.pending.retain(|reason|!matches!(*reason,"codex_blueprint_tool_mapping_unavailable"|"codex_shell_enforcement_unverified"|"codex_filesystem_enforcement_unverified"|"codex_workcell_root_binding_unavailable"|"codex_fence_paths_mapping_unavailable"|"codex_network_off_enforcement_unverified"|"codex_egress_mapping_unavailable"));
        options.sandbox_mode=Some("read-only");
    }
    Ok(())
}
#[cfg(test)]
mod codex_broker_tests {
    use super::*;
    fn report(fs:&str, shell:&str, tool:&str)->plugness_ir::codex_options::Report {
        plugness_ir::codex_options::Report {shared:true,blueprints:vec![plugness_ir::codex_options::Options {
            blueprint:"main".into(),fence:json!({"fs":fs,"shell":shell,"net":"off","paths":["src"]}),
            tools:vec![tool.into()],egress:None,sandbox_mode:Some("workspace-write"),
            pending:vec!["codex_workcell_root_binding_unavailable","codex_shell_enforcement_unverified","future_unknown_requirement"],
        }]}
    }
    #[test]
    fn broker_projection_keeps_host_readonly_and_does_not_erase_future_conditions(){
        let mut report=report("paths","off","apply_patch");
        assert!(qualify_codex_options(&mut report).is_ok());
        assert_eq!(report.blueprints[0].sandbox_mode,Some("read-only"));
        assert_eq!(report.blueprints[0].fence["paths"],json!(["src"]));
        assert_eq!(report.blueprints[0].pending,vec!["future_unknown_requirement"]);
    }
    #[test]
    fn broker_projection_does_not_approve_native_shell_or_other_tools(){
        for (shell,tool) in [("on","Bash"),("off","exec_command")]{
            assert!(qualify_codex_options(&mut report("workcell",shell,tool)).is_err());
        }
        let mut report=report("workcell","off","Read");report.shared=false;
        assert!(qualify_codex_options(&mut report).is_err());
    }
}
pub(crate) fn prepare_targets(request:&Request<'_>,root:&Path,loaded:&crate::manifest_load::Loaded,digest:&Sha256,codex_options:Option<&plugness_ir::codex_options::Report>,core_executable:&Path)->Result<(Vec<apply_transaction::Target>,Vec<Value>,PathBuf,String),Output>{
    let core = core_executable
        .canonicalize()
        .map_err(|_| failure("core_executable_unavailable"))?;
    let mut targets = Vec::new();
    let mut files = Vec::new();
    let instruction = crate::instruction_file::prepare(&root, request.host, &digest, SOURCE_MAX)
        .map_err(|_| failure("instruction_proposal_failed"))?;
    files.push(json!({"path":instruction.file.path,"sha256":instruction.file.sha256.as_str(),"managed":"block"}));
    targets.push(target(
        applied_record::File {
            path: instruction
                .file
                .path
                .parse()
                .map_err(|_| failure("instruction_path_invalid"))?,
            kind: applied_record::Kind::Block,
            managed_sha256: instruction.managed_sha256,
            entries: None,
            block_lines: Some(instruction.block_lines as u64),
        },
        instruction.before,
        instruction.content.into_bytes(),
    ));
    if request.host == "claude" {
        let hooks = loaded
            .manifest
            .profile
            .hook_bindings
            .as_deref()
            .ok_or_else(|| failure("hook_bindings_unavailable"))?;
        let permissions = loaded
            .manifest
            .profile
            .permission_bindings
            .as_deref()
            .ok_or_else(|| failure("permission_bindings_unavailable"))?;
        // Closed empty recipes own nothing in the project's Claude settings.
        if !hooks.is_empty() || !permissions.is_empty() {
            let p = crate::claude_settings_file::prepare_with_permissions(
                &root,
                hooks,
                Some(permissions),
                SOURCE_MAX,
            )
            .map_err(|_| failure("settings_proposal_failed"))?;
            files.push(json!({"path":p.file.path,"sha256":p.file.sha256.as_str(),"managed":"entries"}));
            targets.push(target(p.record, p.before, p.content));
        }
        let p = crate::mcp_file::prepare(&root, SOURCE_MAX)
            .map_err(|_| failure("mcp_proposal_failed"))?;
        files.push(json!({"path":p.file.path,"sha256":p.file.sha256.as_str(),"managed":"entries"}));
        targets.push(target(p.record, p.before, p.content));
    } else if request.host == "codex" {
        let options = codex_options
            .ok_or_else(|| failure("codex_options_unavailable"))?;
        let recipe = loaded
            .manifest
            .profile
            .codex_settings
            .as_ref()
            .ok_or_else(|| failure("codex_recipe_unavailable"))?;
        if !options.shared
            || options.blueprints.iter().any(|o| {
                !o.pending.is_empty() || o.sandbox_mode != Some(recipe.sandbox_mode.as_str())
            })
        {
            return Err(failure("codex_configuration_rejected"));
        }
        let p = crate::codex_config_file::prepare_with_executable(&root, recipe, &core, SOURCE_MAX)
            .map_err(|_| failure("codex_proposal_failed"))?;
        files.push(json!({"path":p.file.path,"sha256":p.file.sha256.as_str(),"managed":"file"}));
        targets.push(target(p.record, p.before, p.content));
    } else {
        return Err(failure("invalid_host"));
    }
    let core_hash = crate::host_launcher::executable_digest(&core)
        .map_err(|_| failure("core_executable_unreadable"))?;
    let shim_path: plugness_types::ProjectPath = format!(
        ".plugness/generated/bin/{}{}",
        request.host,
        if cfg!(windows) { ".exe" } else { "" }
    )
    .parse()
    .map_err(|_| failure("shim_path_invalid"))?;
    let bytes = if cfg!(windows) {
        std::fs::read(&core).map_err(|_| failure("core_executable_unreadable"))?
    } else {
        crate::host_launcher::posix_shim(&core, request.host)
            .map_err(|_| failure("shim_generation_failed"))?
    };
    let hash: Sha256 = canonical::sha256_hex(&bytes)
        .parse()
        .map_err(|_| failure("shim_digest_invalid"))?;
    let before = crate::apply_backup::observe(&root, &shim_path, MAX)
        .map_err(|_| failure("shim_observation_failed"))?
        .map(|b| canonical::sha256_hex(&b).parse().expect("sha256"));
    files.push(json!({"path":shim_path.as_str(),"sha256":hash.as_str(),"managed":"file"}));
    let managed_hash = plugness_ir::managed_drift::normalized_hash(&bytes);
    targets.push(apply_transaction::Target {
        change: crate::apply_backup::Change {
            path: shim_path.clone(),
            before,
            after: bytes,
        },
        record: applied_record::File {
            path: shim_path,
            kind: applied_record::Kind::Whole,
            managed_sha256: managed_hash,
            entries: None,
            block_lines: None,
        },
    });
    if cfg!(windows) {
        let path: plugness_types::ProjectPath =
            format!(".plugness/generated/bin/{}.launcher.json", request.host)
                .parse()
                .map_err(|_| failure("shim_descriptor_path_invalid"))?;
        let bytes = crate::host_launcher::native_descriptor(&core, &core_hash)
            .map_err(|_| failure("shim_descriptor_invalid"))?;
        let before = crate::apply_backup::observe(&root, &path, SOURCE_MAX)
            .map_err(|_| failure("shim_descriptor_observation_failed"))?
            .map(|b| canonical::sha256_hex(&b).parse().expect("sha256"));
        let hash = plugness_ir::managed_drift::normalized_hash(&bytes);
        files.push(
            json!({"path":path.as_str(),"sha256":canonical::sha256_hex(&bytes),"managed":"file"}),
        );
        targets.push(apply_transaction::Target {
            change: crate::apply_backup::Change {
                path: path.clone(),
                before,
                after: bytes,
            },
            record: applied_record::File {
                path,
                kind: applied_record::Kind::Whole,
                managed_sha256: hash,
                entries: None,
                block_lines: None,
            },
        });
    }
    for (file,target) in files.iter_mut().zip(&targets){
        let after=canonical::sha256_hex(&target.change.after);
        file["action"]=json!(match &target.change.before{None=>"create",Some(before) if before.as_str()==after=>"unchanged",Some(_)=>"update"});
    }
    Ok((targets,files,core,core_hash))
}

/// Materialize a verified Golden image without frontend discovery, authoring
/// input reads, or frontend-lock dependencies. Runtime extension pins and the
/// installed host/core identities are still checked before transaction writes.
pub fn prepare_golden_measured(request:Request<'_>,image:&crate::golden_image::Image,evidence:&HostEvidence,core_executable:&Path,now_ms:u64)->Result<Ready,Output>{
    if request.direct_ir.is_some() { return Err(failure("direct_ir_conflict")); }
    if !request.set.is_empty(){return Err(failure("golden_set_overrides_not_supported"))}
    evidence.recheck(now_ms).map_err(failure)?;
    let image=crate::golden_image::read(&image.bytes).map_err(|_|failure("golden_integrity_failed"))?;
    let document=image.value["ir"].clone();
    let candidate=plugness_ir::snapshot::candidate(&document).map_err(|_|failure("golden_candidate_invalid"))?;
    let digest:Sha256=candidate.id.strip_prefix("sha256:").and_then(|s|s.parse().ok()).ok_or_else(||failure("golden_candidate_invalid"))?;
    let root=request.project_root.canonicalize().map_err(|_|failure("project_unavailable"))?;
    let loaded=crate::manifest_load::load(request.bundle_root,request.host).map_err(|_|failure("host_manifest_unavailable"))?;
    if image.value["hostManifestVersion"]!=loaded.manifest.profile.manifest_version || image.value["snapshotId"]!=candidate.id || evidence.snapshot_sha256!=digest.as_str() || evidence.host!=request.host || evidence.manifest_sha256!=loaded.sha256.as_str(){return Err(failure("golden_host_evidence_mismatch"))}
    let block=plugness_ir::instruction_block::generate(&digest);
    let blocks=document["resources"].as_array().ok_or_else(||failure("golden_resources_invalid"))?.iter().filter(|r|r["kind"]=="Blueprint").map(|r|r["name"].as_str().map(|name|(name.to_owned(),block.text().to_owned())).ok_or_else(||failure("golden_blueprint_invalid"))).collect::<Result<BTreeMap<_,_>,_>>()?;
    let profile=loaded.manifest.profile.to_host_profile();
    let assessed=crate::config_host::assess(&document,&crate::config_host::Request{selection:request.blueprint,profile:Some(&profile),measured_version:Some(&evidence.version),measured_levels:&evidence.levels,instruction_blocks:&blocks,mechanisms:Some(&evidence.mechanisms)}).map_err(failure)?;
    let refs=assessed.assessments.iter().map(|a|(a.blueprint.as_str(),&a.assessment)).collect::<Vec<_>>();
    if !plugness_ir::plan_aggregate::session_admissible(&refs).map_err(|reason| failure(&reason))?{return Err(failure("host_capability_rejected"))}
    let mut codex_options=if request.host=="codex"{Some(plugness_ir::codex_options::assess(&document,request.blueprint).map_err(failure)?)}else{None};
    if let Some(classes)=evidence.observed_classes.as_ref(){
        let assessed=plugness_ir::class_support::assess(&document,Some(classes),request.blueprint).map_err(failure)?;
        if !assessed.errors.is_empty()||!assessed.pending.is_empty(){return Err(failure("observed_class_mismatch"));}
        if let Some(options)=codex_options.as_mut(){qualify_codex_options(options)?;}
    }
    let (targets,mut files,core,core_hash)=prepare_targets(&request,&root,&loaded,&digest,codex_options.as_ref(),core_executable)?;
    let specs=[crate::apply_dependencies::Spec{root:request.bundle_root.to_owned(),path:loaded.source.clone(),expected:loaded.sha256.clone(),max_bytes:crate::manifest_yaml::MAX_BYTES as u64},crate::apply_dependencies::Spec{root:core.parent().ok_or_else(||failure("core_parent_missing"))?.to_owned(),path:core.file_name().and_then(|s|s.to_str()).and_then(|s|s.parse().ok()).ok_or_else(||failure("core_name_invalid"))?,expected:core_hash.parse().map_err(|_|failure("core_digest_invalid"))?,max_bytes:MAX}];
    let dependencies=crate::apply_dependencies::capture(&specs).map_err(|_|failure("plan_dependencies_changed"))?;
    let source_evidence=crate::apply_evidence::capture_golden(&root,&image,&digest,limits(),classify).map_err(|_|failure("golden_runtime_code_changed"))?;
    let transaction=apply_transaction::prepare(&root,request.host,&digest,&loaded.manifest.profile.manifest_version,targets,MAX).map_err(|_|failure("apply_preparation_failed"))?;
    files.sort_by(|a,b|a["path"].as_str().cmp(&b["path"].as_str()));
    let output=Output{exit_code:0,data:json!({"reason":"ready","golden_id":image.id,"source_free":true,"plan":{"snapshot_id":format!("sha256:{}",digest.as_str()),"host":request.host,"files":files,"probe_expires_at":evidence.expires_at}}),diagnostics:vec![],text:"Golden managed configuration ready.".into()};
    Ok(Ready{root,golden:Some(image),document,artifacts:None,transaction,evidence:source_evidence,dependencies,host_executable:evidence.executable.clone(),host_sha256:evidence.executable_sha256.clone(),expires_at:evidence.expires_at,captured_at:evidence.captured_at,output})
}
