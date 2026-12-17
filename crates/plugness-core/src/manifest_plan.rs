//! Bind a loaded manifest to source inspection and read-only plan preparation.
//! Declarations and measurements remain separate; this does not publish files.
use crate::{
    config_host, config_inspection::Context, config_load, config_prepare, extension_code,
    manifest_evidence, manifest_load::Loaded,
};
use plugness_ir::{capability::MechanismEvidence, semantic};
use plugness_types::{Level, ProjectPath, Sha256};
use std::collections::BTreeMap;

pub struct Request<'a> {
    pub selection: Option<&'a str>,
    pub measured_version: Option<&'a str>,
    pub measured_levels: &'a BTreeMap<String, Level>,
    pub instruction_blocks: &'a BTreeMap<String, String>,
    pub mechanisms: Option<&'a BTreeMap<String, Vec<MechanismEvidence>>>,
    pub extension_limits: extension_code::Limits,
}
/// Production preparation derives project-wide guidance from the inspected
/// snapshot identity rather than accepting arbitrary Blueprint-specific text.
pub struct GeneratedRequest<'a> {
    pub selection: Option<&'a str>,
    pub measured_version: Option<&'a str>,
    pub measured_levels: &'a BTreeMap<String, Level>,
    pub mechanisms: Option<&'a BTreeMap<String, Vec<MechanismEvidence>>>,
    pub extension_limits: extension_code::Limits,
}
#[derive(Debug)]
pub struct ManifestIdentity {
    pub host: String,
    pub manifest_version: String,
    pub supported_version_range: String,
    pub source: ProjectPath,
    pub sha256: Sha256,
    pub measured_version: Option<String>,
}
#[derive(Debug)]
pub struct Report {
    pub manifest: ManifestIdentity,
    pub inspection: config_load::Inspection,
    pub preparation: config_prepare::Report,
    pub instruction_block: Option<plugness_ir::instruction_block::Block>,
    /// Conditional grants, not a fabricated runtime session or authorization.
    pub tool_inventory: BTreeMap<String, plugness_ir::tool_exposure::Inventory>,
    pub codex_options: Option<plugness_ir::codex_options::Report>,
}
#[derive(Debug)]
pub enum Error {
    Evidence(&'static str),
    Inspection(config_load::Error),
    Preparation(config_prepare::Error),
}

/// Inspect against this manifest's exact tool inventory, then reassess all
/// matcher families with its actual configured bindings. Neither declarations
/// nor a successful returned report certify that real-host G0 gates passed.
pub fn inspect(
    loaded: &Loaded,
    classes: &semantic::ToolClasses,
    source: config_load::Request<'_>,
    request: Request<'_>,
    classify_text: impl Fn(&str, &[u8]) -> bool,
) -> Result<Report, Error> {
    inspect_inner(loaded, classes, source, request, false, classify_text)
}

pub fn inspect_generated(
    loaded: &Loaded,
    classes: &semantic::ToolClasses,
    source: config_load::Request<'_>,
    request: GeneratedRequest<'_>,
    classify_text: impl Fn(&str, &[u8]) -> bool,
) -> Result<Report, Error> {
    inspect_inner(
        loaded,
        classes,
        source,
        Request {
            selection: request.selection,
            measured_version: request.measured_version,
            measured_levels: request.measured_levels,
            instruction_blocks: &BTreeMap::new(),
            mechanisms: request.mechanisms,
            extension_limits: request.extension_limits,
        },
        true,
        classify_text,
    )
}

fn inspect_inner(
    loaded: &Loaded,
    classes: &semantic::ToolClasses,
    source: config_load::Request<'_>,
    request: Request<'_>,
    generate_instructions: bool,
    classify_text: impl Fn(&str, &[u8]) -> bool,
) -> Result<Report, Error> {
    let fields = &loaded.manifest.profile;
    manifest_evidence::validate(fields, request.measured_levels, request.mechanisms)
        .map_err(Error::Evidence)?;
    let inventory = loaded.manifest.extractors.inventory();
    let extractors = semantic::Extractors {
        path_tools: inventory.path_tools,
        url_tools: inventory.url_tools,
    };
    let mut all_classes = semantic::ToolClasses::default();
    all_classes.write.extend(classes.write.iter().cloned());
    all_classes.shell.extend(classes.shell.iter().cloned());
    // Stage 4 resolves authoring names against the installed tool vocabulary.
    // Stage 7 separately compares the selected host's exact inventory. Using
    // that narrower inventory here hid CHK-7007 behind PLG-4001 for a known
    // tool offered by the other bundled host (for example PowerShell).
    let mut authoring_tools = fields.tools.clone();
    if let config_load::Source::Frontend { lock_path, .. } = &source.source {
        if let Some(bundle) = lock_path.parent() {
            for host in ["claude", "codex"] {
                if host == fields.host || !bundle.join(format!("hosts/{host}.yaml")).exists() {
                    continue;
                }
                let other = crate::manifest_load::load(bundle, host)
                    .map_err(|_| Error::Evidence("authoring_host_manifest_invalid"))?;
                authoring_tools.extend(other.manifest.profile.tools);
            }
        }
    }
    let context = Context {
        host_tools: &authoring_tools,
        classes: &all_classes,
        extractors: Some(&extractors),
    };
    let root = source.project_root;
    let inspection = config_load::inspect(&context, source).map_err(Error::Inspection)?;
    let mut instruction_block = None;
    let mut generated_blocks = BTreeMap::new();
    let mut tool_inventory = BTreeMap::new();
    let mut codex_options = None;
    let normalized = match &inspection.outcome {
        crate::config_inspection::Outcome::Inspected { validation, .. } => {
            match validation.as_ref() {
                plugness_ir::validation::Outcome::Incomplete { normalized, .. } => Some(normalized),
                _ => None,
            }
        }
        _ => None,
    };
    if let Some(normalized) = normalized {
        if fields.host == "codex" {
            codex_options = Some(
                plugness_ir::codex_options::assess(&normalized.value, request.selection)
                    .map_err(Error::Evidence)?,
            );
        }
        if generate_instructions {
            // Identity preview is pure, not stage-8 publication or acceptance.
            let candidate = plugness_ir::snapshot::candidate(&normalized.value)
                .map_err(|error| Error::Preparation(config_prepare::Error::Candidate(error)))?;
            let digest = candidate
                .id
                .strip_prefix("sha256:")
                .unwrap()
                .parse()
                .map_err(|_| Error::Evidence("invalid candidate identity"))?;
            instruction_block = Some(plugness_ir::instruction_block::generate(&digest));
        }
        for resource in normalized.value["resources"].as_array().unwrap() {
            if resource["kind"] != "Blueprint" {
                continue;
            }
            let name = resource["name"].as_str().unwrap();
            if request.selection.is_some_and(|selected| selected != name) {
                continue;
            }
            let inventory =
                plugness_ir::tool_exposure::BlueprintExposure::from_spec(&resource["spec"])
                    .map_err(Error::Evidence)?
                    .with_document(&normalized.value)
                    .plan_inventory();
            tool_inventory.insert(name.to_owned(), inventory);
            if let Some(block) = &instruction_block {
                generated_blocks.insert(name.to_owned(), block.text().to_owned());
            }
        }
    }
    let profile = fields.to_host_profile();
    let preparation = inspection
        .prepare(
            config_prepare::Request {
                mode: config_prepare::Mode::Plan {
                    host: config_host::Request {
                        selection: request.selection,
                        profile: Some(&profile),
                        measured_version: request.measured_version,
                        measured_levels: request.measured_levels,
                        instruction_blocks: if generate_instructions {
                            &generated_blocks
                        } else {
                            request.instruction_blocks
                        },
                        mechanisms: request.mechanisms,
                    },
                    extractors: Some(&loaded.manifest.extractors),
                    class_support: loaded.manifest.profile.class_support.as_ref(),
                },
                frontend: "ir", // Inspection binds the actual selected producer.
                host_tools: &fields.tools,
                project_root: root,
                extension_limits: request.extension_limits,
            },
            classify_text,
        )
        .map_err(Error::Preparation)?;
    Ok(Report {
        manifest: ManifestIdentity {
            host: fields.host.clone(),
            manifest_version: fields.manifest_version.clone(),
            supported_version_range: fields.version_range.to_string(),
            source: loaded.source.clone(),
            sha256: loaded.sha256.clone(),
            measured_version: request.measured_version.map(str::to_owned),
        },
        inspection,
        preparation,
        instruction_block,
        tool_inventory,
        codex_options,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn file_manifest_drives_inspection_extractors_and_retains_unknown_measurements() {
        let root =
            std::env::temp_dir().join(format!("plugness-manifest-plan-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        fs::create_dir(root.join("hosts")).unwrap();
        fs::write(root.join("hosts/claude.yaml"), b"formatVersion: 1\nprofile:\n  host: claude\n  manifest_version: synthetic-v1\n  version_range: {min: null, max: null}\n  achievable: {EGR: L1, FNC: L1, POL: L1}\n  hook_timeout: 5s\n  tools: [Read]\n  instruction_limit: 8192\ninput_extractors:\n  - {tool: Read, matcher: path, pointer: /fixture/path}\npayload_fields: {}\ncontrolled_options: []\n").unwrap();
        let loaded = crate::manifest_load::load(&root, "claude").unwrap();
        let source: ProjectPath = "config.json".parse().unwrap();
        let document = json!({"irVersion":plugness_types::IR_VERSION,
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
        "resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],
            "classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":["Read"],"shield":[],"policy":["reads"]}},
            {"kind":"Policy","name":"reads","spec":{"rules":[{"id":"deny","tool":"Read","match":{"path":{"within":"workcell"}},"decide":"deny"}]}}
        ]});
        fs::write(
            root.join("config.json"),
            serde_json::to_vec(&document).unwrap(),
        )
        .unwrap();
        let levels = BTreeMap::new();
        let run = |loaded: &Loaded| {
            inspect_generated(
                loaded,
                &semantic::ToolClasses::default(),
                config_load::Request {
                    project_root: &root,
                    source: config_load::Source::DirectIr(&source),
                    core_version: "0.1.0",
                    compile_options: json!({}),
                    limits: crate::frontend_process::Limits::default(),
                    max_source_bytes: 1024 * 1024,
                },
                GeneratedRequest {
                    selection: Some("worker"),
                    measured_version: None,
                    measured_levels: &levels,
                    mechanisms: None,
                    extension_limits: extension_code::Limits {
                        max_entries: 10,
                        max_bytes: 1024,
                    },
                },
                |_, _| true,
            )
            .unwrap()
        };
        let report = run(&loaded);
        assert_eq!(report.manifest.manifest_version, "synthetic-v1");
        assert_eq!(report.manifest.sha256, loaded.sha256);
        let block = report.instruction_block.as_ref().unwrap();
        let candidate = &report.preparation.prepared.as_ref().unwrap().candidate;
        assert!(
            block
                .text()
                .contains(&format!("plugness-snapshot: {}\n", candidate.id))
        );
        let digest = candidate
            .id
            .strip_prefix("sha256:")
            .unwrap()
            .parse()
            .unwrap();
        let proposal = crate::instruction_file::prepare(&root, "claude", &digest, 8192).unwrap();
        assert_eq!(proposal.content, block.text());
        assert!(matches!(
            proposal.file.action,
            plugness_ir::plan::Action::Create
        ));
        assert!(!root.join("CLAUDE.md").exists());
        let grants = &report.tool_inventory["worker"].grants;
        assert_eq!(grants.len(), 4);
        assert!(
            grants
                .iter()
                .any(|grant| grant.tool == "plugness_report_done"
                    && grant.condition == plugness_ir::tool_exposure::Condition::TaskBoundSub)
        );
        assert!(grants.iter().any(|grant| grant.tool == "plugness_read"));
        assert!(report.manifest.measured_version.is_none());
        assert_eq!(
            report.preparation.state,
            config_prepare::State::PreparedIncomplete
        );
        assert!(
            !report
                .preparation
                .configuration
                .diagnostics
                .iter()
                .any(|item| item.code == "PLG-6013")
        );
        let host = &report.preparation.host.as_ref().unwrap().assessments[0].assessment;
        assert!(host.controls.is_none());
        let components = &report.preparation.host_components["worker"];
        assert!(!components.pending.is_empty());
        assert!(components.components.is_empty());
        assert_eq!(
            report.preparation.host_diagnostics.as_ref().unwrap().scopes[0].blueprint,
            "worker"
        );
        assert!(matches!(
            host.version,
            plugness_ir::capability::HostVersionCheck::Unknown
        ));
        assert!(
            !report
                .preparation
                .class_support
                .as_ref()
                .unwrap()
                .pending
                .is_empty()
        );
        assert!(report.preparation.class_diagnostics.is_empty());
        let manifest_path = root.join("hosts/claude.yaml");
        let manifest = fs::read_to_string(&manifest_path).unwrap();
        let supported = manifest.replace(
            "  tools: [Read]",
            "  tools: [Read]\n  class_support: {models: [m], efforts: [high]}",
        );
        fs::write(&manifest_path, &supported).unwrap();
        let loaded_supported = crate::manifest_load::load(&root, "claude").unwrap();
        let report = run(&loaded_supported);
        let classes = report.preparation.class_support.as_ref().unwrap();
        assert!(classes.errors.is_empty());
        assert!(classes.pending.is_empty()); // absent effort is the host default
        assert_eq!(
            report.preparation.state,
            config_prepare::State::PreparedIncomplete
        );
        let mut unsupported = document.clone();
        unsupported["resources"][0]["spec"]["classes"]["standard"]["effort"] = json!("ultra");
        fs::write(
            root.join("config.json"),
            serde_json::to_vec(&unsupported).unwrap(),
        )
        .unwrap();
        let report = run(&loaded_supported);
        assert_eq!(
            report.preparation.state,
            config_prepare::State::HostRejected
        );
        assert!(report.preparation.extensions.is_none());
        assert!(report.preparation.prepared.is_none());
        assert_eq!(report.preparation.class_diagnostics.len(), 1);
        let diagnostic = report.preparation.class_diagnostics[0].to_json();
        assert_eq!(diagnostic["code"], "PLG-7011");
        assert!(diagnostic.to_string().contains("ultra"));
        assert!(diagnostic.to_string().contains("standard"));
        fs::write(
            &manifest_path,
            supported.replace("models: [m]", "models: []"),
        )
        .unwrap();
        let loaded_empty = crate::manifest_load::load(&root, "claude").unwrap();
        fs::write(
            root.join("config.json"),
            serde_json::to_vec(&document).unwrap(),
        )
        .unwrap();
        let report = run(&loaded_empty);
        assert_eq!(
            report.preparation.state,
            config_prepare::State::HostRejected
        );
        assert!(!report.preparation.class_diagnostics.is_empty());
        let mut invalid = document;
        invalid["resources"][1]["spec"]["tools"] = json!(["UndeclaredTool"]);
        fs::write(
            root.join("config.json"),
            serde_json::to_vec(&invalid).unwrap(),
        )
        .unwrap();
        let report = run(&loaded_supported);
        assert_eq!(
            report.preparation.state,
            config_prepare::State::ConfigurationRejected
        );
        assert!(report.preparation.host.is_none());
        assert!(report.preparation.host_diagnostics.is_none());
        assert!(report.preparation.host_components.is_empty());
        assert!(report.preparation.class_support.is_none());
        assert!(report.preparation.class_diagnostics.is_empty());
        assert!(report.instruction_block.is_none());
        assert!(report.tool_inventory.is_empty());
        assert!(!root.join(".plugness").exists());
    }
}
