//! Read-only plan operation. Partial evidence is explicitly an inspection,
//! never a successful formal plan while host file recipes/probes are absent.
pub use crate::config_ready::{Ready, prepare_measured};
use crate::{config_load, config_prepare, manifest_load, manifest_plan};
use plugness_ir::diagnostic::Diagnostic;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub project_root: &'a Path,
    pub direct_ir: Option<&'a plugness_types::ProjectPath>,
    pub bundle_root: &'a Path,
    pub search_directories: &'a [PathBuf],
    pub host: &'a str,
    pub blueprint: Option<&'a str>,
    pub domain: Option<&'a str>,
    pub set: &'a [String],
    pub core_version: &'a str,
}
pub struct Output {
    pub exit_code: u8,
    pub data: Value,
    pub diagnostics: Vec<Value>,
    pub text: String,
}
fn failure(exit_code: u8, reason: &'static str) -> Output {
    Output {
        exit_code,
        data: json!({"reason":reason}),
        diagnostics: vec![],
        text: reason.into(),
    }
}
fn mapped(error: crate::config_publish::Error) -> Output {
    let error = crate::cli_failure::from_error(&error, "frontend");
    Output {
        exit_code: error.exit_code,
        data: json!({"reason":error.reason,"details":error.details}),
        diagnostics: error.diagnostics,
        text: error.reason.into(),
    }
}
pub(crate) fn manifest_error(error: manifest_load::Error, host: &str) -> Output {
    if matches!(&error, manifest_load::Error::Source(crate::source_reader::Error::Io(error)) if error.kind()==io::ErrorKind::NotFound)
    {
        let diagnostic =
            Diagnostic::from_catalog("PLG-7005", "core", &BTreeMap::from([("host", host)]))
                .expect("fixed catalog arguments");
        let mut result = failure(4, "host_manifest_missing");
        result.diagnostics.push(diagnostic.to_json());
        result
    } else {
        failure(4, "host_manifest_invalid")
    }
}

pub fn inspect(request: Request<'_>) -> Output {
    if request.direct_ir.is_some() && !request.set.is_empty() {
        return failure(2, "direct_ir_conflict");
    }
    if !["claude", "codex"].contains(&request.host)
        || request
            .blueprint
            .is_some_and(|name| name.parse::<plugness_types::Name>().is_err())
        || request
            .domain
            .is_some_and(|name| name.parse::<plugness_types::DomainId>().is_err())
        || request
            .set
            .iter()
            .any(|value| crate::frontend_compile_params::SetArgument::parse(value).is_err())
    {
        return failure(2, "invalid_plan_arguments");
    }
    let loaded = match manifest_load::load(request.bundle_root, request.host) {
        Ok(value) => value,
        Err(error) => return manifest_error(error, request.host),
    };
    let extension_limits = crate::extension_code::Limits {
        max_entries: 10000,
        max_bytes: 64 * 1024 * 1024,
    };
    let report = match manifest_plan::inspect_generated(
        &loaded,
        &plugness_ir::semantic::ToolClasses::default(),
        config_load::Request {
            project_root: request.project_root,
            source: config_load::Source::Frontend {
                explicit: None,
                lock_path: &request.bundle_root.join("frontends.lock"),
                search_directories: request.search_directories,
                reproduce: false,
            },
            core_version: request.core_version,
            compile_options: json!({"selector":{"domain":request.domain,"blueprint":request.blueprint},"args":{"set":request.set}}),
            limits: crate::frontend_process::Limits::default(),
            max_source_bytes: plugness_ir::document::MAX_IR_BYTES as u64,
        }.with_ir(request.direct_ir),
        manifest_plan::GeneratedRequest {
            selection: request.blueprint,
            measured_version: None,
            measured_levels: &BTreeMap::new(),
            mechanisms: None,
            extension_limits,
        },
        |_, bytes| std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0),
    ) {
        Ok(value) => value,
        Err(manifest_plan::Error::Inspection(error)) => {
            return mapped(crate::config_publish::Error::Inspection(error));
        }
        Err(manifest_plan::Error::Preparation(error)) => {
            return mapped(crate::config_publish::Error::Preparation(error));
        }
        Err(manifest_plan::Error::Evidence(_)) => return failure(1, "plan_evidence_unavailable"),
    };
    // Compilation may take time. Do not return proposals based on a manifest
    // that has changed since the exact bytes used by this inspection.
    if crate::apply_dependencies::capture(&[crate::apply_dependencies::Spec {
        root: request.bundle_root.to_owned(),
        path: loaded.source.clone(),
        expected: loaded.sha256.clone(),
        max_bytes: crate::manifest_yaml::MAX_BYTES as u64,
    }])
    .is_err()
    {
        return failure(4, "host_manifest_changed_during_plan");
    }
    project(
        &report,
        request.project_root,
        request.host,
        loaded.manifest.profile.hook_bindings.as_deref(),
        loaded.manifest.profile.permission_bindings.as_deref(),
        loaded.manifest.profile.codex_settings.as_ref(),
        &request.bundle_root.join(if cfg!(windows) { "plugness.exe" } else { "plugness" }),
    )
}

fn project(
    report: &manifest_plan::Report,
    root: &Path,
    host: &str,
    hooks: Option<&[crate::claude_hook_edit::Hook]>,
    permissions: Option<&[crate::claude_permission_edit::Rule]>,
    codex_settings: Option<&crate::codex_config_file::Recipe>,
    core_executable: &Path,
) -> Output {
    let preparation = &report.preparation;
    let config = &preparation.configuration;
    let mut diagnostics = config.frontend_diagnostics.clone();
    diagnostics.extend(config.diagnostics.iter().map(Diagnostic::to_json));
    let mut scoped = Vec::new();
    if let Some(host_diagnostics) = &preparation.host_diagnostics {
        for scope in &host_diagnostics.scopes {
            let entries: Vec<_> = scope.diagnostics.iter().map(Diagnostic::to_json).collect();
            diagnostics.extend(entries.iter().cloned());
            scoped.push(json!({"blueprint":scope.blueprint,"diagnostics":entries,"pending_codes":scope.pending_codes}));
        }
    }
    diagnostics.extend(
        preparation
            .class_diagnostics
            .iter()
            .map(Diagnostic::to_json),
    );
    let mut pending = Vec::new();
    if report.manifest.measured_version.is_none() {
        pending.push(json!({"reason":"trusted_host_probe_evidence_unavailable"}));
    }
    let mut component_rows = Vec::new();
    if let Some(host) = &preparation.host {
        let assessments: Vec<_> = host
            .assessments
            .iter()
            .map(|entry| (entry.blueprint.as_str(), &entry.assessment))
            .collect();
        match plugness_ir::plan_aggregate::aggregate(&assessments) {
            Ok(aggregate) => {
                for item in aggregate.pending {
                    pending.push(json!({"blueprint":item.blueprint,"component":item.component,"reason":item.reason}));
                }
                let level = |level: plugness_types::Level| match level {
                    plugness_types::Level::L0 => "L0",
                    plugness_types::Level::L1 => "L1",
                    plugness_types::Level::L2 => "L2",
                    plugness_types::Level::L3 => "L3",
                };
                component_rows.extend(aggregate.components.into_iter().map(|row| json!({
                    "component":row.component,"required":row.required.map(level),"achievable":level(row.achievable),
                    "measured":row.measured.map(level),"mechanism":row.mechanism,"note":row.note,
                    "status":match row.status {plugness_ir::plan::Status::Ok=>"ok",plugness_ir::plan::Status::BelowRequired=>"below_required",plugness_ir::plan::Status::NoMechanism=>"no_mechanism"}
                })));
            }
            Err(_) => pending.push(json!({"reason":"component_aggregation_evidence_invalid"})),
        }
    }
    if let Some(classes) = &preparation.class_support {
        for item in &classes.pending {
            pending.push(json!({"class":item.class,"path":item.path,"reason":item.reason}));
        }
    }
    let tools: Vec<_> = report.tool_inventory.iter().map(|(blueprint,inventory)| {
        json!({"blueprint":blueprint,"grants":inventory.grants.iter().map(|grant| json!({"tool":grant.tool,"condition":match grant.condition {
            plugness_ir::tool_exposure::Condition::Always => "always",
            plugness_ir::tool_exposure::Condition::Main => "main",
            plugness_ir::tool_exposure::Condition::TaskBoundSub => "task_bound_sub",
        }})).collect::<Vec<_>>()})
    }).collect();
    let mut inspection = json!({
        "manifest":{"host":report.manifest.host,"version":report.manifest.manifest_version,"sha256":report.manifest.sha256.as_str()},
        "source_changes":config.source_changes,"source_read_failures":config.source_read_failures,
        "pending_rules":config.pending_rule_ids,
        "pending_diagnostics":config.pending.iter().map(|item|json!({"code":item.code,"path":item.path,"reason":item.reason})).collect::<Vec<_>>(),
        "host_diagnostics":scoped,"components":component_rows,"tool_inventory":tools,"partial_files":[],
    });
    if let Some(extensions) = &preparation.extensions {
        inspection["extension_pins"] = json!(extensions.pins.iter().map(|pin| {
            use plugness_ir::pinning::PinStatus;
            match &pin.status {
                PinStatus::Unobserved => json!({"name":pin.name,"status":"unobserved"}),
                PinStatus::Unpinned{actual} => json!({"name":pin.name,"status":"unpinned","actual":actual.as_str()}),
                PinStatus::Matched{actual} => json!({"name":pin.name,"status":"matched","actual":actual.as_str()}),
                PinStatus::Mismatch{expected,actual} => json!({"name":pin.name,"status":"mismatch","expected":expected.as_str(),"actual":actual.as_str()}),
            }
        }).collect::<Vec<_>>());
        inspection["extension_read_failures"] =
            json!(extensions.failures.keys().collect::<Vec<_>>());
    }
    let (mut exit_code, mut reason) = match preparation.state {
        config_prepare::State::ConfigurationRejected => (3, "configuration_rejected"),
        config_prepare::State::HostRejected => (4, "host_capability_rejected"),
        config_prepare::State::ExtensionRejected => (3, "extension_pinning_rejected"),
        config_prepare::State::PreparedIncomplete => (1, "plan_evidence_incomplete"),
    };
    if let Some(prepared) = &preparation.prepared {
        inspection["snapshot_id"] = json!(prepared.candidate.id);
        let digest = prepared
            .candidate
            .id
            .strip_prefix("sha256:")
            .and_then(|value| value.parse().ok());
        if let Some(digest) = digest {
            match crate::instruction_file::prepare(
                root,
                host,
                &digest,
                plugness_ir::document::MAX_IR_BYTES as u64,
            ) {
                Ok(proposal) => {
                    inspection["partial_files"] = json!([{"path":proposal.file.path,"action":match proposal.file.action {
                        plugness_ir::plan::Action::Create => "create",
                        plugness_ir::plan::Action::Update => "update",
                        plugness_ir::plan::Action::Unchanged => "unchanged",
                    },"managed":"block","summary":proposal.file.summary,"sha256":format!("sha256:{}",proposal.file.sha256.as_str())}]);
                }
                Err(_) => pending.push(json!({"reason":"instruction_file_proposal_unavailable"})),
            }
        }
        if host == "claude" {
            match crate::mcp_file::prepare(root, plugness_ir::document::MAX_IR_BYTES as u64) {
                Ok(proposal) => inspection["partial_files"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({
                        "path":proposal.file.path,"action":match proposal.file.action {
                            plugness_ir::plan::Action::Create => "create",
                            plugness_ir::plan::Action::Update => "update",
                            plugness_ir::plan::Action::Unchanged => "unchanged",
                        },"managed":"entries","summary":proposal.file.summary,
                        "sha256":format!("sha256:{}",proposal.file.sha256.as_str())
                    })),
                Err(_) => pending.push(json!({"reason":"mcp_file_proposal_unavailable"})),
            }
            if let (Some([]), Some([])) = (hooks, permissions) {
                // Closed empty recipes leave the project's settings untouched.
            } else if let Some(hooks) = hooks {
                match crate::claude_settings_file::prepare_with_permissions(
                    root,
                    hooks,
                    permissions,
                    plugness_ir::document::MAX_IR_BYTES as u64,
                ) {
                    Ok(proposal) => {
                        inspection["partial_files"]
                            .as_array_mut()
                            .unwrap()
                            .push(json!({
                                "path":proposal.file.path,"action":match proposal.file.action {
                                    plugness_ir::plan::Action::Create => "create",
                                    plugness_ir::plan::Action::Update => "update",
                                    plugness_ir::plan::Action::Unchanged => "unchanged",
                                },"managed":"entries","summary":proposal.file.summary,
                                "sha256":format!("sha256:{}",proposal.file.sha256.as_str())
                            }))
                    }
                    Err(_) => pending.push(json!({"reason":"hook_file_proposal_unavailable"})),
                }
            } else {
                pending.push(json!({"reason":"hook_bindings_unavailable"}));
            }
            if permissions.is_none() {
                pending.push(json!({"reason":"permission_bindings_unavailable"}));
            }
        }
        if host == "codex" {
            for reason in [
                "codex_approval_enforcement_unverified",
                "codex_filesystem_enforcement_unverified",
                "codex_configuration_isolation_unverified",
                "codex_launcher_configuration_selection_unavailable",
            ] {
                pending.push(json!({"reason":reason}));
            }
            let mut compatible = false;
            if let Some(options) = &report.codex_options {
                inspection["codex_options"] = json!({"shared":options.shared,"blueprints":options.blueprints.iter().map(|row|json!({
                    "blueprint":row.blueprint,"fence":row.fence,"egress":row.egress,"tools":row.tools,"sandbox_mode":row.sandbox_mode,"pending":row.pending
                })).collect::<Vec<_>>()});
                for row in &options.blueprints {
                    for reason in &row.pending {
                        pending.push(json!({"blueprint":row.blueprint,"reason":reason}));
                    }
                }
                if !options.shared {
                    pending.push(json!({"reason":"codex_shared_configuration_conflict"}));
                    exit_code = 4;
                    reason = "codex_configuration_rejected";
                } else if let Some(recipe) = codex_settings {
                    match options.blueprints.first().and_then(|row| row.sandbox_mode) {
                        Some(mode) if mode == recipe.sandbox_mode => compatible = true,
                        Some(_) => {
                            pending.push(
                                json!({"reason":"codex_sandbox_recipe_conflicts_with_blueprint"}),
                            );
                            exit_code = 4;
                            reason = "codex_configuration_rejected";
                        }
                        None => pending
                            .push(json!({"reason":"codex_blueprint_sandbox_mapping_unavailable"})),
                    }
                }
            } else {
                pending.push(json!({"reason":"codex_blueprint_options_unavailable"}));
            }
            if let Some(recipe) = codex_settings.filter(|_| compatible) {
                match crate::codex_config_file::prepare_with_executable(
                    root,
                    recipe,
                    core_executable,
                    plugness_ir::document::MAX_IR_BYTES as u64,
                ) {
                    Ok(proposal) => {
                        inspection["partial_files"]
                            .as_array_mut()
                            .unwrap()
                            .push(json!({
                                "path":proposal.file.path,"action":match proposal.file.action {
                                    plugness_ir::plan::Action::Create => "create",
                                    plugness_ir::plan::Action::Update => "update",
                                    plugness_ir::plan::Action::Unchanged => "unchanged",
                                },"managed":"file","summary":proposal.file.summary,
                                "sha256":format!("sha256:{}",proposal.file.sha256.as_str())
                            }))
                    }
                    Err(_) => pending.push(json!({"reason":"codex_config_proposal_unavailable"})),
                }
            } else if codex_settings.is_none() {
                pending.push(json!({"reason":"codex_settings_unavailable"}));
            }
        }
        inspection["partial_files"]
            .as_array_mut()
            .unwrap()
            .sort_by(|left, right| left["path"].as_str().cmp(&right["path"].as_str()));
    }
    inspection["pending"] = json!(pending);
    Output {
        exit_code,
        data: json!({"reason":reason,"inspection":inspection}),
        diagnostics,
        text: format!(
            "Plan inspection: {reason}. Complete host file generation and enforcement evidence are required."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_manifest_has_capability_code_and_safe_contract() {
        let output = manifest_error(
            manifest_load::Error::Source(crate::source_reader::Error::Io(io::Error::new(
                io::ErrorKind::NotFound,
                "private host path",
            ))),
            "claude",
        );
        assert_eq!(output.exit_code, 4);
        assert_eq!(output.diagnostics[0]["code"], "PLG-7005");
        assert!(
            output.diagnostics[0]["message"]
                .as_str()
                .unwrap()
                .contains("claude")
        );
        assert!(!output.data.to_string().contains("private"));
        assert!(
            crate::cli_output::render(
                true,
                output.exit_code,
                output.data,
                output.diagnostics,
                &output.text
            )
            .is_ok()
        );
    }
    #[test]
    fn malformed_or_unreadable_manifest_is_not_reported_as_absent() {
        let output = manifest_error(
            manifest_load::Error::Source(crate::source_reader::Error::Io(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "private path",
            ))),
            "codex",
        );
        assert_eq!(output.exit_code, 4);
        assert!(output.diagnostics.is_empty());
        assert_eq!(output.data["reason"], "host_manifest_invalid");
        assert!(!output.text.contains("private"));
    }
}
