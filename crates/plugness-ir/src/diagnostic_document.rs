//! Structural diagnostics with explicit evidence limits. Parser errors that
//! discarded their cause/count are not rewritten as a guessed catalog message.
use crate::{
    diagnostic::{self, Diagnostic},
    document::StructuralError,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub struct Pending {
    pub code: &'static str,
    /// Display-only; known secret forms are redacted.
    pub path: String,
    pub reason: &'static str,
}
#[derive(Debug, Default)]
pub struct Report {
    pub diagnostics: Vec<Diagnostic>,
    pub pending: Vec<Pending>,
}

/// Limit measurements can fill PLG-3003 exactly. PLG-3002's catalog template
/// describes a top-level member, not JSON syntax; retain syntax causes as
/// explicit pending evidence until that catalog gap is resolved.
pub fn collect_parse_failure(
    failure: &crate::document::ParseFailure,
    frontend: &str,
) -> Result<Report, String> {
    use crate::document::{JsonFailureKind, ParseReason};
    let mut report = Report::default();
    match &failure.reason {
        ParseReason::ByteLimit { actual, limit }
        | ParseReason::DepthLimit { actual, limit, .. } => {
            if failure.error.code != "PLG-3003" || *actual <= *limit {
                return Err("invalid parser limit evidence".into());
            }
            let limit_name = match &failure.reason {
                ParseReason::ByteLimit { .. } => "limits.ir_bytes",
                _ => "nesting depth",
            };
            let mut diagnostic = render(
                "PLG-3003",
                frontend,
                &[
                    ("limitName", limit_name),
                    ("value", &actual.to_string()),
                    ("limit", &limit.to_string()),
                ],
            )?;
            diagnostic.key_path = Some(failure.error.path.clone());
            report.diagnostics.push(diagnostic);
        }
        ParseReason::Json { kind, .. } => {
            if failure.error.code != "PLG-3002" {
                return Err("invalid parser syntax evidence".into());
            }
            let reason = match kind {
                JsonFailureKind::Syntax => "invalid JSON syntax; catalog has no syntax template",
                JsonFailureKind::UnexpectedEnd => {
                    "unexpected end of JSON; catalog has no syntax template"
                }
                JsonFailureKind::DuplicateMember => {
                    "duplicate JSON member; catalog has no duplicate-member template"
                }
                JsonFailureKind::InvalidData => "invalid JSON data; catalog has no syntax template",
                JsonFailureKind::InputFailure => {
                    "JSON input failure; catalog has no input-failure template"
                }
            };
            pending(&mut report, &failure.error, reason);
        }
    }
    Ok(report)
}

fn render(code: &str, frontend: &str, arguments: &[(&str, &str)]) -> Result<Diagnostic, String> {
    Diagnostic::from_catalog(code, frontend, &arguments.iter().copied().collect())
}
fn resource_path(path: &str) -> Option<(usize, &str)> {
    let tail = path.strip_prefix("resources[")?;
    let (index, path) = tail.split_once(']')?;
    if index.is_empty() || !index.bytes().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    Some((index.parse().ok()?, path.strip_prefix('.').unwrap_or(path)))
}
fn pending(report: &mut Report, error: &StructuralError, reason: &'static str) {
    report.pending.push(Pending {
        code: error.code,
        path: crate::secret_scan::redact(&error.path, &[]),
        reason,
    });
}

/// Raw `document` is rejected input evidence, never an accepted IR. With a
/// document, errors are revalidated before its values enter a diagnostic.
/// Without it, only messages whose complete catalog arguments survive in
/// StructuralError itself can be rendered. Unhandled errors stay explicit.
pub fn collect(
    errors: &[StructuralError],
    frontend: &str,
    document: Option<&Value>,
) -> Result<Report, String> {
    let verified = document.map(|value| {
        crate::document::schema_errors(value)
            .into_iter()
            .map(|error| (error.code, error.path))
            .collect::<BTreeSet<_>>()
    });
    let mut schemas: BTreeMap<usize, Vec<Diagnostic>> = BTreeMap::new();
    if let Some(document) = document {
        for error in errors {
            let Some((index, _)) = resource_path(&error.path) else {
                continue;
            };
            if schemas.contains_key(&index) {
                continue;
            }
            if let Some(resource) = document["resources"].get(index) {
                schemas.insert(
                    index,
                    diagnostic::resource_schema_diagnostics(resource, frontend)
                        .map(|report| report.diagnostics)
                        .unwrap_or_default(),
                );
            }
        }
    }
    let mut report = Report::default();
    for error in errors {
        if verified
            .as_ref()
            .is_some_and(|known| !known.contains(&(error.code, error.path.clone())))
        {
            pending(&mut report, error, "error does not match supplied document");
            continue;
        }
        if let Some((index, path)) = resource_path(&error.path) {
            if let Some(found) = schemas.get_mut(&index).and_then(|diagnostics| {
                diagnostics
                    .iter()
                    .position(|diagnostic| {
                        diagnostic.code == error.code
                            && diagnostic.key_path.as_deref() == Some(path)
                    })
                    .map(|position| diagnostics.remove(position))
            }) {
                report.diagnostics.push(found);
                continue;
            }
        }
        let result = match error.code {
            "PLG-3002" if error.path.starts_with("$.") => Some(render(
                error.code,
                frontend,
                &[("member", &error.path[2..])],
            )?),
            "PLG-3004" | "PLG-3005" => {
                Some(render(error.code, frontend, &[("keyPath", &error.path)])?)
            }
            "PLG-3101" => Some(render(error.code, frontend, &[("member", &error.path)])?),
            "PLG-3107" if error.path.starts_with("inputs[") && error.path.ends_with("].path") => {
                let index=error.path.strip_prefix("inputs[").and_then(|p|p.strip_suffix("].path")).and_then(|p|p.parse::<usize>().ok());
                index.and_then(|i|document.and_then(|d|d["inputs"][i]["path"].as_str())).map(|value|render(error.code,frontend,&[("keyPath",&error.path),("value",value),("constraint","ProjectPath or pinned pack reference"),("constraintHint","Use a relative project path without an absolute prefix or parent segment")])).transpose()?
            }
            "PLG-3001" if error.path == "irVersion" => document
                .and_then(|document| document.get("irVersion"))
                .map(|version| {
                    let value = version
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| version.to_string());
                    render(
                        error.code,
                        frontend,
                        &[("value", &value), ("range", plugness_types::IR_VERSION)],
                    )
                })
                .transpose()?,
            "PLG-3003" if error.path == "inputs" || error.path == "resources" => {
                let limit = if error.path == "inputs" {
                    plugness_types::parameters::defaults::IR_MAX_INPUTS
                } else {
                    crate::document::MAX_RESOURCES
                };
                document
                    .and_then(|document| document[&error.path].as_array())
                    .map(|items| {
                        render(
                            error.code,
                            frontend,
                            &[
                                ("limitName", &error.path),
                                ("value", &items.len().to_string()),
                                ("limit", &limit.to_string()),
                            ],
                        )
                    })
                    .transpose()?
            }
            "PLG-3113" if error.path == "resources" => document
                .and_then(|document| document["resources"].as_array())
                .map(|resources| {
                    let count = resources
                        .iter()
                        .filter(|resource| resource["kind"] == "Project")
                        .count()
                        .to_string();
                    render(error.code, frontend, &[("count", &count)])
                })
                .transpose()?,
            "PLG-3103" | "PLG-3108" | "PLG-3109" => {
                match document.zip(resource_path(&error.path)) {
                    Some((document, (index, path))) => {
                        let resource = &document["resources"][index];
                        let diagnostic = match error.code {
                            "PLG-3103" if path == "kind" => resource["kind"]
                                .as_str()
                                .map(|kind| {
                                    render(
                                        error.code,
                                        frontend,
                                        &[
                                            ("kind", kind),
                                            ("kinds", &crate::document::KINDS.join(", ")),
                                        ],
                                    )
                                })
                                .transpose()?,
                            "PLG-3108" if path == "name" => resource["name"]
                                .as_str()
                                .map(|name| render(error.code, frontend, &[("name", name)]))
                                .transpose()?,
                            "PLG-3109" if path.is_empty() => resource["kind"]
                                .as_str()
                                .zip(resource["name"].as_str())
                                .map(|(kind, name)| {
                                    render(error.code, frontend, &[("Kind", kind), ("name", name)])
                                })
                                .transpose()?,
                            _ => None,
                        };
                        diagnostic.map(|diagnostic| diagnostic.at_resource(resource, path))
                    }
                    None => None,
                }
            }
            _ => None,
        };
        if let Some(mut diagnostic) = result {
            if diagnostic.key_path.is_none() {
                diagnostic.key_path = Some(error.path.clone());
            }
            report.diagnostics.push(diagnostic);
        } else {
            pending(
                &mut report,
                error,
                "catalog arguments or renderer unavailable",
            );
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn document() -> Value {
        json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]})
    }
    #[test]
    fn rejected_input_project_path_has_catalog_diagnostic_only_with_verified_evidence() {
        let mut value=document();value["inputs"]=json!([{"path":"../outside.yaml","sha256":"a".repeat(64)}]);
        let errors=crate::document::schema_errors(&value);assert!(errors.iter().any(|e|e.code=="PLG-3107"&&e.path=="inputs[0].path"));
        let report=collect(&errors,"fake",Some(&value)).unwrap();assert!(report.pending.is_empty());assert_eq!(report.diagnostics.len(),1);assert_eq!(report.diagnostics[0].code,"PLG-3107");assert!(report.diagnostics[0].message.contains("../outside.yaml"));
        value["inputs"][0]["path"]=json!("inside.yaml");let forged=collect(&errors,"fake",Some(&value)).unwrap();assert!(forged.diagnostics.is_empty());assert_eq!(forged.pending.len(),1);
    }
    #[test]
    fn detailed_parser_measurements_render_but_syntax_stays_explicit() {
        let limit = plugness_types::parameters::defaults::IR_MAX_DEPTH;
        let deep = "[".repeat(limit + 1);
        let failure = crate::document::parse_detailed(deep.as_bytes()).unwrap_err();
        let report = collect_parse_failure(&failure, "ir").unwrap();
        assert!(report.pending.is_empty());
        assert_eq!(
            report.diagnostics[0].message,
            format!(
                "IR exceeds the limit nesting depth ({} > {limit})",
                limit + 1
            )
        );
        assert_eq!(report.diagnostics[0].key_path.as_deref(), Some("$"));
        let failure = crate::document::parse_detailed(br#"{"private":1,"private":2}"#).unwrap_err();
        let report = collect_parse_failure(&failure, "ir").unwrap();
        assert!(report.diagnostics.is_empty());
        assert_eq!(
            report.pending[0].reason,
            "duplicate JSON member; catalog has no duplicate-member template"
        );
        assert!(!format!("{report:?}").contains("private"));
    }
    #[test]
    fn parser_failures_do_not_invent_missing_members_or_limit_counts() {
        for bytes in [b"{".as_slice(), br#"{"x":1,"x":2}"#] {
            let error = crate::document::parse(bytes).unwrap_err();
            let report = collect(&[error], "ir", None).unwrap();
            assert!(report.diagnostics.is_empty());
            assert_eq!(report.pending[0].code, "PLG-3002");
        }
        let deep = format!("{}0{}", "[".repeat(33), "]".repeat(33));
        let error = crate::document::parse(deep.as_bytes()).unwrap_err();
        let report = collect(&[error], "ir", None).unwrap();
        assert!(report.diagnostics.is_empty());
        assert_eq!(report.pending[0].code, "PLG-3003");
    }
    #[test]
    fn path_only_messages_and_raw_schema_context_are_distinguished() {
        let mut source = document();
        source["irVersion"] = json!("unsupported");
        source["extra"] = Value::Null;
        source["resources"][0]["spec"]["classes"]["standard"]["max_turns"] = json!("wrong");
        source["resources"][0]["spec"]["unexpected"] = json!(true);
        let errors = crate::document::schema_errors(&source);
        let without = collect(&errors, "ir", None).unwrap();
        assert!(without.diagnostics.iter().any(
            |diagnostic| diagnostic.code == "PLG-3002" && diagnostic.message.contains("extra")
        ));
        assert!(
            without
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "PLG-3005")
        );
        assert!(
            without
                .pending
                .iter()
                .any(|pending| pending.code == "PLG-3001")
        );
        let report = collect(&errors, "ir", Some(&source)).unwrap();
        assert!(
            report
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "PLG-3001"
                    && diagnostic.message.contains("unsupported"))
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "PLG-3104"
                    && diagnostic.key_path.as_deref() == Some("spec.unexpected"))
        );
        assert!(report.diagnostics.iter().any(
            |diagnostic| diagnostic.code == "PLG-3106" && diagnostic.message.contains("string")
        ));
        assert_eq!(
            report.diagnostics.len() + report.pending.len(),
            errors.len()
        );
        let stale = collect(&errors, "ir", Some(&document())).unwrap();
        assert!(stale.diagnostics.is_empty());
        assert!(
            stale
                .pending
                .iter()
                .all(|pending| pending.reason == "error does not match supplied document")
        );
    }
    #[test]
    fn structural_identity_and_project_count_use_actual_document_values() {
        let mut source = document();
        let duplicate = source["resources"][0].clone();
        source["resources"].as_array_mut().unwrap().push(duplicate);
        source["resources"]
            .as_array_mut()
            .unwrap()
            .push(json!({"kind":"WrongKind","name":"INVALID","spec":{}}));
        let errors = crate::document::structural_errors(&source);
        let report = collect(&errors, "ir", Some(&source)).unwrap();
        for code in ["PLG-3103", "PLG-3108", "PLG-3109", "PLG-3113"] {
            assert!(
                report
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.code == code),
                "{code}"
            );
        }
        assert!(
            report
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "PLG-3113"
                    && diagnostic.message.ends_with("found 2"))
        );
    }
}
