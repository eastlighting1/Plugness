//! Ordered, read-only preparation after configuration inspection. Candidate
//! bytes/indexes are previews, never permission to publish or activate them.
use crate::{config_diagnostics, config_host, config_inspection::Outcome, extension_code};
use plugness_ir::{index::SnapshotIndex, pinning::PinStatus, snapshot, validation};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub enum Mode<'a> {
    /// Host-independent build inspection skips stage 7 explicitly.
    Build,
    Plan {
        host: config_host::Request<'a>,
        /// Actual configured extraction functions, not a guessed default list.
        /// None means unresolved; Some(empty) explicitly supports no matcher.
        extractors: Option<&'a plugness_ir::input_extractors::Table>,
        /// None is an unknown host vocabulary, not support for every Class.
        class_support: Option<&'a plugness_ir::class_support::Inventory>,
    },
}
pub struct Request<'a> {
    pub mode: Mode<'a>,
    pub frontend: &'a str,
    pub host_tools: &'a BTreeSet<String>,
    pub project_root: &'a Path,
    pub extension_limits: extension_code::Limits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    ConfigurationRejected,
    HostRejected,
    ExtensionRejected,
    /// Implemented stages passed, but unresolved acceptance gates remain.
    PreparedIncomplete,
}
#[derive(Debug)]
pub struct Prepared {
    pub candidate: snapshot::Candidate,
    pub index: SnapshotIndex,
    pub blueprint_hashes: BTreeMap<String, String>,
}
#[derive(Debug)]
pub struct Report {
    /// Independent frontend reproduction succeeded; not runtime acceptance.
    pub reproduced: Option<bool>,
    pub state: State,
    pub configuration: config_diagnostics::Report,
    pub host: Option<config_host::Report>,
    /// Keep diagnostics scoped to each selected Blueprint, including failures.
    pub host_diagnostics: Option<crate::config_host_diagnostics::Report>,
    /// Presentation evidence is separate from raw assessments and acceptance.
    pub host_components: BTreeMap<String, plugness_ir::plan_components::Report>,
    pub class_support: Option<plugness_ir::class_support::Report>,
    pub class_diagnostics: Vec<plugness_ir::diagnostic::Diagnostic>,
    pub extensions: Option<extension_code::Report>,
    pub prepared: Option<Prepared>,
}
#[derive(Debug)]
pub enum Error {
    Diagnostics(String),
    Evidence(&'static str),
    Candidate(snapshot::CandidateError),
    Index(snapshot::IndexError),
}

/// IR-53: finish each implemented stage and stop before the next stage on
/// error. Plan never writes files, including temporary snapshot artifacts.
/// Pending rules remain in `configuration`; even an empty list is not a full
/// acceptance certificate (manifest loading, publication and other gates are
/// outside this preparer). No method here calls snapshot_store.
pub fn prepare(
    outcome: &Outcome,
    request: Request<'_>,
    classify_text: impl Fn(&str, &[u8]) -> bool,
) -> Result<Report, Error> {
    prepare_with_extra(outcome, request, &[], classify_text)
}

/// Preserve diagnostics from the second independently reproduced frontend run.
pub fn prepare_with_extra(
    outcome: &Outcome,
    request: Request<'_>,
    extra: &[serde_json::Value],
    classify_text: impl Fn(&str, &[u8]) -> bool,
) -> Result<Report, Error> {
    let configuration = config_diagnostics::collect_with_extra(
        outcome,
        request.frontend,
        request.host_tools,
        extra,
    )
    .map_err(Error::Diagnostics)?;
    let mut result = Report {
        reproduced: None,
        state: State::ConfigurationRejected,
        configuration,
        host: None,
        host_diagnostics: None,
        host_components: BTreeMap::new(),
        class_support: None,
        class_diagnostics: Vec::new(),
        extensions: None,
        prepared: None,
    };
    let Outcome::Inspected { validation, .. } = outcome else {
        return Ok(result);
    };
    let validation::Outcome::Incomplete { normalized, .. } = validation.as_ref() else {
        return Ok(result);
    };
    if result
        .configuration
        .frontend_diagnostics
        .iter()
        .any(|item| item["severity"] == "error")
    {
        return Ok(result);
    }
    if let Mode::Plan {
        host,
        extractors,
        class_support,
    } = request.mode
    {
        if let Some(extractors) = extractors {
            let inventory = extractors.inventory();
            let unavailable = host.profile.map_or_else(BTreeSet::new, |profile| {
                // Core vocabulary only; an unknown name may be a typo and still warns.
                use plugness_types::parameters::defaults::{SHELL_TOOLS, WRITE_TOOLS};
                SHELL_TOOLS
                    .iter()
                    .chain(WRITE_TOOLS)
                    .copied()
                    .filter(|tool| !profile.tools.contains(*tool))
                    .map(str::to_owned)
                    .collect()
            });
            let warnings = plugness_ir::semantic_extractors::warnings_for_host(
                &normalized.value,
                &inventory,
                &unavailable,
            );
            let diagnostics = plugness_ir::diagnostic::extractor_issue_diagnostics(
                &normalized.value,
                &warnings,
                request.frontend,
            )
            .map_err(Error::Diagnostics)?;
            result
                .configuration
                .diagnostics
                .retain(|item| item.code != "PLG-6013");
            result.configuration.diagnostics.extend(diagnostics);
            // Every rule was reassessed against actual configured extraction
            // functions. Missing support is now a warning, not an unrun check.
            // This resolves only the static CHK-6013 gate, not host probes or
            // the remaining runtime/activation requirements.
            result
                .configuration
                .pending_rule_ids
                .retain(|id| *id != "CHK-6013");
        }
        let assessment = config_host::assess(&normalized.value, &host).map_err(Error::Evidence)?;
        result.host_diagnostics = Some(
            crate::config_host_diagnostics::collect(
                &assessment,
                &normalized.value,
                host.profile
                    .ok_or(Error::Evidence("host profile missing"))?,
                host.measured_version,
                request.frontend,
            )
            .map_err(Error::Diagnostics)?,
        );
        for entry in &assessment.assessments {
            result.host_components.insert(
                entry.blueprint.clone(),
                plugness_ir::plan_components::project(&entry.assessment)
                    .map_err(Error::Diagnostics)?,
            );
        }
        let classes =
            plugness_ir::class_support::assess(&normalized.value, class_support, host.selection)
                .map_err(Error::Evidence)?;
        result.class_diagnostics =
            plugness_ir::class_support::diagnostics(&normalized.value, &classes, request.frontend)
                .map_err(Error::Diagnostics)?;
        let rejected = assessment.counts().errors > 0 || !classes.errors.is_empty();
        result.class_support = Some(classes);
        result.host = Some(assessment);
        if rejected {
            result.state = State::HostRejected;
            return Ok(result);
        }
    }
    let extensions = extension_code::inspect(
        request.project_root,
        &normalized.value,
        request.extension_limits,
        classify_text,
    )
    .map_err(Error::Evidence)?;
    let rejected = !extensions.failures.is_empty()
        || extensions.pins.iter().any(|pin| {
            matches!(
                pin.status,
                PinStatus::Unobserved | PinStatus::Mismatch { .. }
            )
        });
    if rejected {
        result.configuration.diagnostics.extend(unusable_extensions(
            &normalized.value,
            &extensions,
            request.frontend,
        ));
    }
    result.extensions = Some(extensions);
    if rejected {
        result.state = State::ExtensionRejected;
        return Ok(result);
    }
    let candidate = snapshot::candidate(&normalized.value).map_err(Error::Candidate)?;
    let (index, blueprint_hashes) = candidate.indexed().map_err(Error::Index)?;
    result.prepared = Some(Prepared {
        candidate,
        index,
        blueprint_hashes,
    });
    result.state = State::PreparedIncomplete;
    Ok(result)
}

/// Code that is absent, unreadable or not what its pin says is never loaded.
/// The same key as the missing-pin warning, as an error.
fn unusable_extensions(
    document: &serde_json::Value,
    report: &extension_code::Report,
    frontend: &str,
) -> Vec<plugness_ir::diagnostic::Diagnostic> {
    use plugness_ir::diagnostic::{Diagnostic, Severity};
    let resource = |name: &str| {
        document["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["kind"] == "Extension" && r["name"] == name)
    };
    report
        .pins
        .iter()
        .filter_map(|pin| {
            let (message, hint) = match &pin.status {
                PinStatus::Mismatch { expected, actual } => (
                    format!("extension \"{}\" has code sha256:{}, but code_sha256 pins sha256:{}", pin.name, actual.as_str(), expected.as_str()),
                    "review the code change, then pin the new hash".to_owned(),
                ),
                PinStatus::Unobserved => {
                    let reason = match report.failures.get(&pin.name) {
                        Some(extension_code::Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => "does not exist",
                        Some(extension_code::Error::TooLarge) => "has too many or too large files",
                        Some(extension_code::Error::UnsupportedFile) => "contains a link or a special file",
                        _ => "cannot be read completely",
                    };
                    (
                        format!("extension \"{0}\" has no usable code: plugness_ext/{0} {reason}", pin.name),
                        format!("keep the code of this extension in the directory plugness_ext/{}", pin.name),
                    )
                }
                _ => return None,
            };
            let mut diagnostic =
                Diagnostic::new("PLG-6021", Severity::Error, message, frontend.to_owned());
            diagnostic.hint = Some(hint);
            Some(match resource(&pin.name) {
                Some(resource) => diagnostic.at_resource(resource, "spec.code_sha256"),
                None => diagnostic,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_inspection::Context;
    use plugness_ir::semantic;
    use serde_json::json;

    #[test]
    fn plan_reassesses_matchers_against_configured_extraction_functions() {
        use plugness_ir::{
            capability::HostProfile,
            input_extractors::{Binding, Matcher, Table},
        };
        use plugness_types::Level;
        let tools = BTreeSet::from(["Bash".into()]);
        let classes = semantic::ToolClasses::default();
        let context = Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        };
        let document = json!({"irVersion":plugness_types::IR_VERSION,
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
        "resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],
            "classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[],"shield":[],"policy":["commands"]}},
            {"kind":"Policy","name":"commands","spec":{"rules":[{"id":"deny","tool":"Bash","match":{"argv":["echo"]},"decide":"deny"}]}}
        ]});
        let outcome = context
            .direct_ir(
                &serde_json::to_vec(&document).unwrap(),
                &"config.json".parse().unwrap(),
            )
            .unwrap();
        let host_profile = |tools| HostProfile {
            host: "claude".into(),
            version_range: plugness_ir::version::Range::new(None, None).unwrap(),
            achievable: ["EGR", "FNC", "POL"]
                .into_iter()
                .map(|key| (key.into(), Level::L1))
                .collect(),
            hook_timeout: Some("5s".parse().unwrap()),
            tools,
            instruction_limit: 100,
        };
        let profile = host_profile(tools.clone());
        let blocks = BTreeMap::from([("worker".into(), "Work".into())]);
        let levels = BTreeMap::new();
        let root =
            std::env::temp_dir().join(format!("plugness-extractor-plan-{}", std::process::id()));
        let run_with = |profile: &HostProfile, table| {
            prepare(
                &outcome,
                Request {
                    mode: Mode::Plan {
                        host: config_host::Request {
                            selection: None,
                            profile: Some(profile),
                            measured_version: None,
                            measured_levels: &levels,
                            instruction_blocks: &blocks,
                            mechanisms: None,
                        },
                        extractors: table,
                        class_support: None,
                    },
                    frontend: "ir",
                    host_tools: &tools,
                    project_root: &root,
                    extension_limits: extension_code::Limits {
                        max_entries: 1,
                        max_bytes: 1,
                    },
                },
                |_, _| true,
            )
            .unwrap()
        };
        let run = |table| run_with(&profile, table);
        let empty = Table::new([]).unwrap();
        let configured = Table::new([Binding {
            tool: "Bash".into(),
            matcher: Matcher::Argv,
            pointer: "/invocation/arguments".into(),
        }])
        .unwrap();
        let count = |report: &Report| {
            report
                .configuration
                .diagnostics
                .iter()
                .filter(|item| item.code == "PLG-6013")
                .count()
        };
        assert_eq!(count(&run(None)), 0); // stage6 default SHELL_TOOLS
        assert_eq!(count(&run(Some(&empty))), 1); // explicit plan inventory
        assert!(
            !run(None)
                .configuration
                .pending_rule_ids
                .contains(&"CHK-6013")
        );
        assert!(
            !run(Some(&empty))
                .configuration
                .pending_rule_ids
                .contains(&"CHK-6013")
        );
        let report = run(Some(&configured));
        assert_eq!(count(&report), 0);
        assert_eq!(report.state, State::PreparedIncomplete);
        assert!(!report.configuration.pending_rule_ids.contains(&"CHK-6013"));
        assert_eq!(count(&run(None)), 0); // original evidence was not mutated
        // A host without this shell refuses the call itself; nothing to warn about.
        let without_bash = host_profile(BTreeSet::from(["Read".into()]));
        assert_eq!(count(&run_with(&without_bash, Some(&empty))), 0);
        assert!(!root.exists());
    }

    #[test]
    fn plan_host_failure_stops_before_extension_observation() {
        use plugness_ir::capability::HostProfile;
        use plugness_types::Level;
        let tools = BTreeSet::new();
        let classes = semantic::ToolClasses::default();
        let context = Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        };
        let document = json!({"irVersion":plugness_types::IR_VERSION,
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
        "resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],
            "classes":{"standard":{"model":"m","max_turns":20}},"requires":{"egress":"L2"}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work carefully","tools":[],"shield":[]}},
            {"kind":"Extension","name":"rule","spec":{"type":"rule","run":["python","main.py"],"timeout":"1s","protocol":1}}
        ]});
        let outcome = context
            .direct_ir(
                &serde_json::to_vec(&document).unwrap(),
                &"config.json".parse().unwrap(),
            )
            .unwrap();
        let profile = HostProfile {
            host: "codex".into(),
            version_range: plugness_ir::version::Range::new(None, None).unwrap(),
            achievable: ["EGR", "FNC", "POL"]
                .into_iter()
                .map(|key| (key.into(), Level::L1))
                .collect(),
            hook_timeout: Some("2s".parse().unwrap()),
            tools: BTreeSet::new(),
            instruction_limit: 100,
        };
        let levels = BTreeMap::new();
        let blocks = BTreeMap::from([("worker".into(), "Work carefully".into())]);
        let root =
            std::env::temp_dir().join(format!("plugness-prepare-host-{}", std::process::id()));
        assert!(!root.exists());
        let request = Request {
            mode: Mode::Plan {
                host: config_host::Request {
                    selection: None,
                    profile: Some(&profile),
                    measured_version: None,
                    measured_levels: &levels,
                    instruction_blocks: &blocks,
                    mechanisms: None,
                },
                extractors: None,
                class_support: None,
            },
            frontend: "ir",
            host_tools: &tools,
            project_root: &root,
            extension_limits: extension_code::Limits {
                max_entries: 10,
                max_bytes: 1024,
            },
        };
        let result = prepare(&outcome, request, |_, _| {
            panic!("host rejection must prevent code reads")
        })
        .unwrap();
        assert_eq!(result.state, State::HostRejected);
        assert!(
            result
                .host_diagnostics
                .as_ref()
                .unwrap()
                .scopes
                .iter()
                .flat_map(|scope| &scope.diagnostics)
                .any(|item| item.code == "PLG-7001")
        );
        assert!(
            result.host_components["worker"]
                .components
                .iter()
                .any(|item| item.status == plugness_ir::plan::Status::BelowRequired)
        );
        assert!(result.host.unwrap().counts().errors > 0);
        assert!(result.extensions.is_none());
        assert!(result.prepared.is_none());
        let result = prepare(
            &outcome,
            Request {
                mode: Mode::Build,
                frontend: "ir",
                host_tools: &tools,
                project_root: &root,
                extension_limits: extension_code::Limits {
                    max_entries: 10,
                    max_bytes: 1024,
                },
            },
            |_, _| true,
        )
        .unwrap();
        assert_eq!(result.state, State::ExtensionRejected);
        assert_eq!(result.extensions.unwrap().failures.len(), 1);
        assert!(result.configuration.diagnostics.iter().any(|d| {
            d.code == "PLG-6021" && d.severity == plugness_ir::diagnostic::Severity::Error
        }));
        assert!(result.prepared.is_none());
        assert!(!root.exists());
        let mut missing = document.clone();
        missing["resources"][1]["spec"]["shield"] = json!(["absent"]);
        let missing = context
            .direct_ir(
                &serde_json::to_vec(&missing).unwrap(),
                &"config.json".parse().unwrap(),
            )
            .unwrap();
        let rejected = prepare(
            &missing,
            Request {
                mode: Mode::Build,
                frontend: "ir",
                host_tools: &tools,
                project_root: &root,
                extension_limits: extension_code::Limits {
                    max_entries: 10,
                    max_bytes: 1024,
                },
            },
            |_, _| panic!("missing Shield must stop before code reads"),
        )
        .unwrap();
        assert_eq!(rejected.state, State::ConfigurationRejected);
        assert!(rejected.extensions.is_none());
        assert!(
            rejected
                .configuration
                .diagnostics
                .iter()
                .any(|item| item.code == "PLG-4001")
        );
    }

    #[test]
    fn preparation_stops_before_io_on_configuration_errors_and_never_publishes() {
        let tools = BTreeSet::new();
        let classes = semantic::ToolClasses::default();
        let context = Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        };
        let source = "config.json".parse().unwrap();
        let root = std::env::temp_dir().join(format!("plugness-prepare-{}", std::process::id()));
        assert!(!root.exists());
        let request = || Request {
            mode: Mode::Build,
            frontend: "ir",
            host_tools: &tools,
            project_root: &root,
            extension_limits: extension_code::Limits {
                max_entries: 10,
                max_bytes: 1024,
            },
        };
        let malformed = context.direct_ir(b"{", &source).unwrap();
        let result = prepare(&malformed, request(), |_, _| {
            panic!("must not inspect code")
        })
        .unwrap();
        assert_eq!(result.state, State::ConfigurationRejected);
        assert!(result.extensions.is_none());
        assert!(result.prepared.is_none());
        let document = json!({"irVersion":plugness_types::IR_VERSION,
            "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
            "resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],
                "classes":{"standard":{"model":"m","max_turns":20}}}}]});
        let inspected = context
            .direct_ir(&serde_json::to_vec(&document).unwrap(), &source)
            .unwrap();
        let result = prepare(&inspected, request(), |_, _| panic!("no extensions")).unwrap();
        assert_eq!(result.state, State::PreparedIncomplete);
        assert!(result.host.is_none());
        assert!(result.configuration.pending_rule_ids.is_empty());
        let prepared = result.prepared.unwrap();
        assert!(prepared.candidate.id.starts_with("sha256:"));
        assert!(prepared.index.resource("Project", "demo").is_some());
        assert!(!root.exists());
        let loaded = crate::config_load::Inspection {
            selected: None,
            outcome: inspected,
            reproduction: Some(crate::config_load::ReproductionEvidence {
                resources_hash: "a".repeat(64),
                second_diagnostics: vec![json!({"code":"PLG-3104","severity":"warning",
                    "message":"second-run warning","file":null,"line":null,"column":null,
                    "frontend":"ir","more":"plugness explain PLG-3104"})],
            }),
        };
        let result = loaded
            .prepare(request(), |_, _| panic!("no extensions"))
            .unwrap();
        assert_eq!(result.configuration.frontend_diagnostics.len(), 1);
        assert_eq!(
            result.configuration.frontend_diagnostics[0]["message"],
            "second-run warning"
        );
        assert_eq!(result.state, State::PreparedIncomplete);
        assert!(!root.exists());
    }
}
