//! Aggregate available diagnostics without hiding unimplemented renderers or
//! turning a clean partial inspection into acceptance.
use crate::config_inspection::Outcome;
use plugness_ir::{
    diagnostic::{self, Diagnostic},
    semantic, validation,
};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug)]
pub struct Pending {
    pub code: &'static str,
    pub resource_index: Option<usize>,
    /// Display-only path, redacted; never use it for document lookup.
    pub path: String,
    pub reason: &'static str,
}
#[derive(Debug, Default)]
pub struct Report {
    pub frontend_diagnostics: Vec<Value>,
    pub diagnostics: Vec<Diagnostic>,
    pub pending: Vec<Pending>,
    pub pending_rule_ids: Vec<&'static str>,
    /// Source failure details remain in the original inspection outcome.
    pub source_changes: usize,
    pub source_read_failures: usize,
}

fn structural(
    report: &mut Report,
    errors: &[plugness_ir::document::StructuralError],
    frontend: &str,
    document: Option<&Value>,
) -> Result<(), String> {
    let converted = plugness_ir::diagnostic_document::collect(errors, frontend, document)?;
    report.diagnostics.extend(converted.diagnostics);
    report
        .pending
        .extend(converted.pending.into_iter().map(|error| Pending {
            code: error.code,
            resource_index: None,
            path: error.path,
            reason: error.reason,
        }));
    Ok(())
}

pub fn collect(
    outcome: &Outcome,
    frontend: &str,
    host_tools: &BTreeSet<String>,
) -> Result<Report, String> {
    collect_with_extra(outcome, frontend, host_tools, &[])
}

/// Include already protocol-validated diagnostics from a reproduction run.
pub fn collect_with_extra(
    outcome: &Outcome,
    frontend: &str,
    host_tools: &BTreeSet<String>,
    extra: &[Value],
) -> Result<Report, String> {
    let mut output = Report {
        frontend_diagnostics: extra.to_vec(),
        ..Report::default()
    };
    match outcome {
        Outcome::FrontendRejected(result) => {
            output
                .frontend_diagnostics
                .extend(result.diagnostics.clone());
            structural(
                &mut output,
                &result.schema_errors,
                frontend,
                result.rejected_document.as_ref(),
            )?;
        }
        Outcome::SourceRejected {
            diagnostics,
            sources,
        } => {
            output.frontend_diagnostics.extend(diagnostics.clone());
            output.source_changes = sources.changes.len();
            output.source_read_failures = sources.failures.len();
        }
        Outcome::Inspected {
            diagnostics,
            validation,
            rejected_document,
            ..
        } => {
            output.frontend_diagnostics.extend(diagnostics.clone());
            match validation.as_ref() {
                validation::Outcome::ParseError(error) => {
                    let converted =
                        plugness_ir::diagnostic_document::collect_parse_failure(error, frontend)?;
                    output.diagnostics.extend(converted.diagnostics);
                    output
                        .pending
                        .extend(converted.pending.into_iter().map(|item| Pending {
                            code: item.code,
                            resource_index: None,
                            path: item.path,
                            reason: item.reason,
                        }));
                }
                validation::Outcome::SchemaErrors(errors) => {
                    structural(&mut output, errors, frontend, rejected_document.as_ref())?
                }
                validation::Outcome::LimitErrors { normalized, errors } => {
                    if &plugness_ir::limits::check(&normalized.value)? != errors {
                        return Err("limit diagnostic evidence mismatch".into());
                    }
                    output.diagnostics =
                        diagnostic::limit_diagnostics(&normalized.value, frontend)?;
                }
                validation::Outcome::SemanticErrors { normalized, report }
                | validation::Outcome::Incomplete { normalized, report } => {
                    semantics(&mut output, &normalized.value, report, frontend, host_tools)?;
                }
            }
        }
    }
    Ok(output)
}

fn semantics(
    output: &mut Report,
    document: &Value,
    report: &semantic::PartialReport,
    frontend: &str,
    host_tools: &BTreeSet<String>,
) -> Result<(), String> {
    let refs = diagnostic::reference_diagnostics(document, report, frontend, host_tools)?;
    output.diagnostics.extend(refs.diagnostics);
    output
        .pending
        .extend(refs.pending.iter().map(|error| Pending {
            code: error.code,
            resource_index: Some(error.resource_index),
            path: error.path.clone(),
            reason: "reference diagnostic renderer unavailable",
        }));
    output
        .diagnostics
        .extend(diagnostic::detailed_semantics(document, report, frontend));
    output.diagnostics.extend(diagnostic::extractor_diagnostics(
        document, report, frontend,
    )?);
    output
        .diagnostics
        .extend(plugness_ir::diagnostic_connector::connector_diagnostics(
            document, report, frontend,
        )?);
    let additional = plugness_ir::diagnostic_semantic::convert(
        document,
        report
            .issues
            .iter()
            .chain(&report.warnings)
            .filter(|issue| {
                !["PLG-6003", "PLG-6005", "PLG-6006", "PLG-6007", "PLG-6013"].contains(&issue.code)
            }),
        frontend,
    )?;
    output.diagnostics.extend(additional.diagnostics);
    output
        .pending
        .extend(additional.pending.into_iter().map(|issue| Pending {
            code: issue.code,
            resource_index: Some(issue.resource_index),
            path: issue.path.clone(),
            reason: "semantic diagnostic evidence unavailable",
        }));
    output
        .pending_rule_ids
        .extend_from_slice(report.pending_rule_ids);
    // Contextual high-entropy values are not recognizable from prose alone.
    // Resolve exact findings in the validated source, then redact every output.
    let mut flagged = Vec::new();
    for finding in &report.secret_findings {
        let resource = document["resources"]
            .get(finding.resource_index)
            .ok_or("secret finding resource missing")?;
        let schema = plugness_ir::schema::resource_schema(
            resource["kind"].as_str().ok_or("resource kind missing")?,
        )
        .ok_or("resource schema missing")?;
        if let Some(value) = schema
            .value_at_path(&resource["spec"], &finding.path)
            .and_then(Value::as_str)
        {
            flagged.push(value.to_owned());
        } else {
            return Err("secret finding value missing".into());
        }
    }
    let flagged: Vec<_> = flagged.iter().map(String::as_str).collect();
    for diagnostic in &mut output.diagnostics {
        diagnostic.redact_values(&flagged);
    }
    for pending in &mut output.pending {
        pending.path = plugness_ir::secret_scan::redact(&pending.path, &flagged);
    }
    for item in &mut output.frontend_diagnostics {
        let producer = item["frontend"].as_str().unwrap_or(frontend);
        let mut safe = crate::frontend_result::diagnostics_redacted(
            &Value::Array(vec![item.clone()]),
            producer,
            &flagged,
        )
        .map_err(str::to_owned)?;
        *item = safe.remove(0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn inspect(input: &Value) -> Outcome {
        let tools = BTreeSet::new();
        let classes = semantic::ToolClasses::default();
        crate::config_inspection::Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        }
        .direct_ir(
            &serde_json::to_vec(input).unwrap(),
            &"config.json".parse().unwrap(),
        )
        .unwrap()
    }
    fn input() -> Value {
        json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]})
    }
    #[test]
    fn parse_evidence_survives_direct_inspection_and_aggregation() {
        let tools = BTreeSet::new();
        let classes = semantic::ToolClasses::default();
        let context = crate::config_inspection::Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        };
        let source = "config.json".parse().unwrap();
        let bytes = vec![b' '; plugness_ir::document::MAX_IR_BYTES + 1];
        let outcome = context.direct_ir(&bytes, &source).unwrap();
        let report = collect(&outcome, "ir", &tools).unwrap();
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].code, "PLG-3003");
        assert!(
            report.diagnostics[0]
                .message
                .contains(&bytes.len().to_string())
        );
        assert!(report.pending.is_empty());

        let outcome = context.direct_ir(b"{", &source).unwrap();
        let Outcome::Inspected { validation, .. } = &outcome else {
            panic!("inspection expected");
        };
        let validation::Outcome::ParseError(error) = validation.as_ref() else {
            panic!("detailed parse failure expected");
        };
        assert!(matches!(
            error.reason,
            plugness_ir::document::ParseReason::Json { line: 1, .. }
        ));
        let report = collect(&outcome, "ir", &tools).unwrap();
        assert!(report.diagnostics.is_empty());
        assert_eq!(report.pending.len(), 1);
        assert_eq!(report.pending[0].code, "PLG-3002");
        assert!(!report.pending[0].reason.is_empty());
    }
    #[test]
    fn aggregation_keeps_unrendered_failures_and_partial_gates_explicit() {
        let mut input = input();
        input["resources"][0]["spec"]["unknown"] = json!(true);
        let report = collect(&inspect(&input), "ir", &BTreeSet::new()).unwrap();
        assert!(
            report
                .diagnostics
                .iter()
                .any(|error| error.code == "PLG-3104")
        );
        input["resources"][0]["spec"]
            .as_object_mut()
            .unwrap()
            .remove("unknown");
        input["resources"][0]["spec"]["limits"] = json!({"net":{"max_response_bytes":100}});
        input["resources"].as_array_mut().unwrap().push(
            json!({"kind":"Egress","name":"outside","spec":{"allow":[],"max_response_bytes":101}}),
        );
        let report = collect(&inspect(&input), "ir", &BTreeSet::new()).unwrap();
        assert!(
            report
                .diagnostics
                .iter()
                .any(|error| error.code == "PLG-5101")
        );
        input["resources"][0]["spec"]
            .as_object_mut()
            .unwrap()
            .remove("limits");
        let report = collect(&inspect(&input), "ir", &BTreeSet::new()).unwrap();
        assert!(report.pending_rule_ids.is_empty());
    }
    #[test]
    fn semantic_and_frontend_diagnostics_are_aggregated_without_secret_values() {
        let secret = format!("sk-{}", "x".repeat(24));
        let mut input = input();
        input["resources"].as_array_mut().unwrap().push(
            json!({"kind":"Blueprint","name":"worker","spec":{"instructions":secret,"tools":[]}}),
        );
        input["resources"].as_array_mut().unwrap().push(json!({"kind":"Policy","name":"policy","spec":{"rules":[{"id":"read","tool":"Read","match":{"path":{"within":format!("./{secret}")}},"decide":"deny"}]}}));
        let mut outcome = inspect(&input);
        let Outcome::Inspected { diagnostics, .. } = &mut outcome else {
            panic!("inspection expected");
        };
        diagnostics.push(json!({"code":"PLG-3104","severity":"warning","message":secret,"file":null,"line":null,"column":null,"frontend":"ir","more":"plugness explain PLG-3104"}));
        let report = collect(&outcome, "ir", &BTreeSet::new()).unwrap();
        assert!(
            report
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "PLG-6005")
        );
        assert_eq!(report.frontend_diagnostics.len(), 1);
        assert!(!report.frontend_diagnostics[0].to_string().contains(&secret));
        for diagnostic in report.diagnostics {
            assert!(!diagnostic.to_json().to_string().contains(&secret));
        }
    }

    #[test]
    fn connector_semantic_failure_has_actionable_diagnostic_in_aggregate() {
        let mut input = input();
        input["resources"].as_array_mut().unwrap().push(json!({"kind":"Connector","name":"db","spec":{"type":"sql","driver":"sqlite","target":"secret://db","tools":[{"name":"read","description":"Read","returns":["output"],"query":":id","input":{"type":"object","properties":{"id":{"type":"string"}}}}]}}));
        let report = collect(&inspect(&input), "ir", &BTreeSet::new()).unwrap();
        assert!(!report.pending.iter().any(|item| item.code == "PLG-6007"));
        let diagnostic = report
            .diagnostics
            .iter()
            .find(|item| item.code == "PLG-6007")
            .expect("connector diagnostic");
        assert!(diagnostic.message.contains("no fixed statement"));
        assert_eq!(
            diagnostic.hint.as_deref(),
            Some("use a fixed statement with :name parameters")
        );
    }
}
