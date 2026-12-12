//! Ordered validation of implemented stages (IR-14/53), without acceptance.
//! Capability, filesystem checks, complete semantics and pinning remain gates.
use crate::{document, limits, semantic};
use plugness_types::ProjectPath;
use std::collections::BTreeSet;

#[derive(Debug)]
pub enum Outcome {
    /// Parsing failed before a document existed; retain measured limits/cause.
    ParseError(document::ParseFailure),
    SchemaErrors(Vec<document::StructuralError>),
    LimitErrors {
        normalized: document::NormalizedDocument,
        errors: Vec<limits::Violation>,
    },
    SemanticErrors {
        normalized: document::NormalizedDocument,
        report: semantic::PartialReport,
    },
    /// Implemented checks passed; this is never an authorization to pin/run.
    Incomplete {
        normalized: document::NormalizedDocument,
        report: semantic::PartialReport,
    },
}

/// Parse and normalize before checking ceilings and then semantic rules.
/// `direct_source` is required for the direct IR frontend; other frontends
/// carry their own provenance. Diagnostic indices refer to `normalized`.
pub fn inspect(
    bytes: &[u8],
    direct_source: Option<&ProjectPath>,
    host_tools: &BTreeSet<String>,
    classes: &semantic::ToolClasses,
) -> Result<Outcome, &'static str> {
    inspect_with_extractors(bytes, direct_source, host_tools, classes, None)
}

/// Supply known extractor support; None leaves path/url checks pending, while
/// Some(empty) explicitly declares that no path/url extractors are available.
pub fn inspect_with_extractors(
    bytes: &[u8],
    direct_source: Option<&ProjectPath>,
    host_tools: &BTreeSet<String>,
    classes: &semantic::ToolClasses,
    extractors: Option<&semantic::Extractors>,
) -> Result<Outcome, &'static str> {
    let input = match document::parse_detailed(bytes) {
        Ok(input) => input,
        Err(error) => return Ok(Outcome::ParseError(error)),
    };
    let normalized = if input["frontend"]["name"] == "ir" {
        document::normalize_direct_ir(&input, direct_source.ok_or("direct IR source required")?)
    } else {
        document::normalize(&input)
    };
    let normalized = match normalized {
        Ok(normalized) => normalized,
        Err(errors) => return Ok(Outcome::SchemaErrors(errors)),
    };
    let errors = limits::check(&normalized.value)?;
    if !errors.is_empty() {
        return Ok(Outcome::LimitErrors { normalized, errors });
    }
    let report = match extractors {
        Some(extractors) => semantic::partial_report_with_extractors(
            &normalized.value,
            host_tools,
            classes,
            extractors,
        ),
        None => semantic::partial_report(&normalized.value, host_tools, classes),
    };
    if !report.issues.is_empty()
        || !report.references.is_empty()
        || !report.secret_grants.is_empty()
    {
        return Ok(Outcome::SemanticErrors { normalized, report });
    }
    Ok(Outcome::Incomplete { normalized, report })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn input() -> Value {
        json!({"irVersion":"plugness.dev/ir/v1alpha1",
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},
        "inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{
            "domains":[{"id":"default"}],"default_domain":"missing",
            "classes":{"standard":{"model":"m","max_turns":20}},
            "limits":{"max_turns":10,"net":{"max_response_bytes":100}}}},
                {"kind":"Egress","name":"outside","spec":{"allow":[],"max_response_bytes":101}}
        ]})
    }

    fn run(input: &Value) -> Outcome {
        inspect(
            &serde_json::to_vec(input).unwrap(),
            Some(&"config.json".parse().unwrap()),
            &BTreeSet::new(),
            &semantic::ToolClasses::default(),
        )
        .unwrap()
    }

    #[test]
    fn parser_failure_retains_evidence_before_normalization() {
        let outcome = inspect(
            b"{\n  \"irVersion\":",
            None,
            &BTreeSet::new(),
            &semantic::ToolClasses::default(),
        )
        .unwrap();
        let Outcome::ParseError(failure) = outcome else {
            panic!("parser evidence expected before source/normalization checks");
        };
        assert_eq!(failure.error.code, "PLG-3002");
        assert!(matches!(
            failure.reason,
            document::ParseReason::Json {
                kind: document::JsonFailureKind::UnexpectedEnd,
                line: 2,
                ..
            }
        ));
    }

    #[test]
    fn errors_stop_at_first_stage_and_collect_all_limit_violations() {
        let mut input = input();
        input["resources"][0]["spec"]["unexpected"] = json!(true);
        assert!(
            matches!(run(&input), Outcome::SchemaErrors(errors) if errors.iter().any(|e| e.code == "PLG-3104"))
        );
        input["resources"][0]["spec"]
            .as_object_mut()
            .unwrap()
            .remove("unexpected");
        let result = run(&input);
        let Outcome::LimitErrors { normalized, errors } = result else {
            panic!("limits must precede semantic references: {result:?}")
        };
        assert_eq!(errors.len(), 2);
        assert!(errors.iter().all(|e| e.code == "PLG-5101"));
        assert_eq!(
            normalized.value["resources"][errors[0].project_index]["kind"],
            "Project"
        );
        input["resources"][0]["spec"]
            .as_object_mut()
            .unwrap()
            .remove("limits");
        let Outcome::SemanticErrors { report, .. } = run(&input) else {
            panic!("semantic failure expected")
        };
        assert!(report.references.iter().any(|e| e.code == "PLG-4004"));
    }

    #[test]
    fn semantic_connector_and_ip_failures_wait_for_limit_stage() {
        let mut input = input();
        input["resources"][0]["spec"]["default_domain"] = json!("default");
        input["resources"][1]["spec"]["allow"] = json!(["[::1]", "127.0.0.1"]);
        input["resources"].as_array_mut().unwrap().push(json!({
            "kind":"Connector","name":"db","spec":{"type":"sql","driver":"sqlite","target":"secret://db",
                "tools":[{"name":"read","description":"Read rows","returns":["output"],"query":"SELECT 1","input":{"type":"object","properties":{"query":{"type":"string"}}}}]}
        }));
        let result = run(&input);
        assert!(matches!(result, Outcome::LimitErrors { .. }), "{result:?}");
        input["resources"][0]["spec"]
            .as_object_mut()
            .unwrap()
            .remove("limits");
        let result = run(&input);
        let Outcome::SemanticErrors { report, .. } = result else {
            panic!("{result:?}")
        };
        assert_eq!(
            report
                .issues
                .iter()
                .filter(|e| e.code == "PLG-6018")
                .count(),
            2
        );
        assert!(report.issues.iter().any(|e| e.code == "PLG-6007"));
    }

    #[test]
    fn extractor_evidence_changes_warnings_without_duplicating_argv() {
        let mut input = input();
        input["resources"][0]["spec"]
            .as_object_mut()
            .unwrap()
            .remove("limits");
        input["resources"][0]["spec"]["default_domain"] = json!("default");
        input["resources"].as_array_mut().unwrap().push(json!({"kind":"Policy","name":"read-policy","spec":{"rules":[
            {"id":"read","tool":"Read","decide":"deny","match":{"all":[{"argv":["x"]},{"path":{"within":"workcell"}},{"url":{"host":{"equals":"example.com"}}}]}}
        ]}}));
        let source = "config.json".parse().unwrap();
        let tools = BTreeSet::from(["Read".into()]);
        let classes = semantic::ToolClasses::default();
        let bytes = serde_json::to_vec(&input).unwrap();
        let count = |extractors: Option<&semantic::Extractors>| {
            let outcome =
                inspect_with_extractors(&bytes, Some(&source), &tools, &classes, extractors)
                    .unwrap();
            let Outcome::Incomplete { report, .. } = outcome else {
                panic!("{outcome:?}")
            };
            report
                .warnings
                .iter()
                .filter(|issue| issue.code == "PLG-6013")
                .count()
        };
        assert_eq!(count(None), 1);
        let mut extractors = semantic::Extractors::default();
        assert_eq!(count(Some(&extractors)), 3);
        extractors.path_tools.insert("Read".into());
        assert_eq!(count(Some(&extractors)), 2);
        extractors.url_tools.insert("Read".into());
        assert_eq!(count(Some(&extractors)), 1);
    }

    #[test]
    fn warnings_do_not_become_errors_or_authorization() {
        let mut input = input();
        input["resources"][0]["spec"]
            .as_object_mut()
            .unwrap()
            .remove("limits");
        input["resources"][0]["spec"]["default_domain"] = json!("default");
        let result = run(&input);
        let Outcome::Incomplete { report, .. } = result else {
            panic!("clean partial checks must remain incomplete: {result:?}")
        };
        assert!(report.issues.is_empty());
        assert!(!report.warnings.is_empty());
        assert!(report.pending_rule_ids.is_empty());
    }
}
