//! CHK-6007 diagnostics rendered from the same evidence detector as validation.
use crate::{diagnostic::Diagnostic, schema::connector, semantic::PartialReport};
use serde_json::Value;
use std::collections::BTreeMap;

fn reason_text(reason: &str) -> Result<&'static str, &'static str> {
    match reason {
        "reserved_input_property" => Ok("reserved SQL input property"),
        "interpolation_marker" => Ok("query contains an interpolation marker"),
        "no_fixed_statement" => Ok("query has no fixed statement"),
        "parameter_as_identifier" => Ok("parameter occupies an SQL identifier position"),
        "text_after_semicolon" => Ok("query contains text after a statement terminator"),
        "reserved_url_placeholder" => Ok("reserved URL input property is used as a placeholder"),
        "parameter_as_program" => Ok("program name contains a placeholder"),
        "parameter_as_path_root" => Ok("first path segment is a placeholder"),
        _ => Err("unsupported connector finding reason"),
    }
}

/// Render only actual PLG-6007 issues. A stale report/resource/path mismatch
/// fails rather than fabricating evidence or including offending SQL/values.
pub fn connector_diagnostics(
    document: &Value,
    report: &PartialReport,
    frontend: &str,
) -> Result<Vec<Diagnostic>, String> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let mut cache = BTreeMap::new();
    let mut diagnostics = Vec::new();
    for issue in report
        .issues
        .iter()
        .filter(|issue| issue.code == "PLG-6007")
    {
        let resource = resources
            .get(issue.resource_index)
            .ok_or("connector resource missing")?;
        if resource["kind"] != "Connector" {
            return Err("connector finding has wrong resource kind".into());
        }
        let name = resource["name"].as_str().ok_or("connector name missing")?;
        let findings = cache
            .entry(issue.resource_index)
            .or_insert_with(|| connector::free_argument_findings(&resource["spec"]));
        let finding = findings
            .iter()
            .find(|finding| finding.path == issue.path)
            .ok_or("connector finding no longer matches resource")?;
        let reason = finding
            .reasons
            .iter()
            .map(|reason| reason_text(reason))
            .collect::<Result<Vec<_>, _>>()?
            .join("; ");
        if reason.is_empty() {
            return Err("connector finding reason missing".into());
        }
        let arguments = BTreeMap::from([
            ("connector", name),
            ("tool", finding.tool.as_str()),
            ("sql|url|command|path", finding.argument_kind),
            ("reason", reason.as_str()),
        ]);
        let mut diagnostic = Diagnostic::from_catalog("PLG-6007", frontend, &arguments)?
            .at_resource(resource, &issue.path);
        diagnostic.hint = Some(
            match finding.argument_kind {
                "sql" => "use a fixed statement with :name parameters",
                "url" => "fix the destination in base_url and bind only values",
                "command" => "write the program name literally in argv[0]",
                "path" => "start path with a fixed directory name",
                _ => return Err("unsupported connector argument kind".into()),
            }
            .into(),
        );
        // Resource/tool identities and origin paths can themselves carry known
        // forms. Use the normal diagnostic redaction policy after attachment.
        diagnostic.redact_values(&[]);
        diagnostics.push(diagnostic);
    }
    Ok(diagnostics)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{semantic, validation};
    use serde_json::json;
    use std::collections::BTreeSet;

    fn inspected(
        kind: &str,
        extra: Value,
        fields: Value,
        name: &str,
        source: &str,
    ) -> (Value, PartialReport) {
        let mut spec = extra;
        spec["type"] = json!(kind);
        let mut tool = fields;
        tool["name"] = json!("lookup");
        tool["description"] = json!("Lookup");
        tool["returns"] = json!(["output"]);
        tool["input"] = json!({"type":"object","properties":{"id":{"type":"string"},"endpoint":{"type":"string"},"program":{"type":"string"},"dir":{"type":"string"},"query":{"type":"string"}}});
        spec["tools"] = json!([tool]);
        let document = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Connector","name":name,"spec":spec}
        ]});
        let result = validation::inspect(
            &serde_json::to_vec(&document).unwrap(),
            Some(&source.parse().unwrap()),
            &BTreeSet::new(),
            &semantic::ToolClasses::default(),
        )
        .unwrap();
        let validation::Outcome::SemanticErrors { normalized, report } = result else {
            panic!("semantic connector finding expected: {result:?}");
        };
        (normalized.value, report)
    }

    #[test]
    fn sql_diagnostics_resolve_actual_reasons_paths_and_type_specific_hint() {
        for (query, reason) in [
            ("SELECT {{id}}", "query contains an interpolation marker"),
            (":id", "query has no fixed statement"),
            (
                "SELECT * FROM :id",
                "parameter occupies an SQL identifier position",
            ),
            (
                "SELECT 1; DROP TABLE x",
                "query contains text after a statement terminator",
            ),
        ] {
            let (document, report) = inspected(
                "sql",
                json!({"driver":"sqlite","target":"secret://db"}),
                json!({"query":query}),
                "db",
                "config.json",
            );
            let diagnostics = connector_diagnostics(&document, &report, "ir").unwrap();
            let diagnostic = diagnostics
                .iter()
                .find(|d| d.key_path.as_deref() == Some("spec.tools[lookup].query"))
                .unwrap();
            assert_eq!(
                diagnostic.message,
                format!("connector tool \"db.lookup\" accepts a free sql argument ({reason})")
            );
            assert_eq!(
                diagnostic.hint.as_deref(),
                Some("use a fixed statement with :name parameters")
            );
            assert_eq!(diagnostic.to_json()["file"], "config.json");
            assert!(
                diagnostic
                    .to_text()
                    .contains("more: plugness explain PLG-6007")
            );
            let property = diagnostics
                .iter()
                .find(|d| {
                    d.key_path.as_deref() == Some("spec.tools[lookup].input.properties.query")
                })
                .unwrap();
            assert_eq!(
                property.message,
                "connector tool \"db.lookup\" accepts a free sql argument (reserved SQL input property)"
            );
        }
    }

    #[test]
    fn other_connector_kinds_use_exact_hints_and_stale_evidence_is_refused() {
        for (kind, extra, fields, argument, hint) in [
            (
                "http",
                json!({"base_url":"https://example.com"}),
                json!({"path":"/items/{id}","headers":{"X-Target":"{endpoint}"}}),
                "url",
                "fix the destination in base_url and bind only values",
            ),
            (
                "command",
                json!({}),
                json!({"argv":["{program}"]}),
                "command",
                "write the program name literally in argv[0]",
            ),
            (
                "file",
                json!({"root":"docs"}),
                json!({"op":"read","path":"{dir}/a.txt"}),
                "path",
                "start path with a fixed directory name",
            ),
        ] {
            let (mut document, report) = inspected(kind, extra, fields, "service", "config.json");
            let diagnostics = connector_diagnostics(&document, &report, "ir").unwrap();
            assert_eq!(diagnostics.len(), 1);
            assert!(
                diagnostics[0]
                    .message
                    .contains(&format!("free {argument} argument"))
            );
            assert_eq!(diagnostics[0].hint.as_deref(), Some(hint));
            document["resources"][report
                .issues
                .iter()
                .find(|issue| issue.code == "PLG-6007")
                .unwrap()
                .resource_index]["spec"]["tools"] = json!([]);
            assert!(connector_diagnostics(&document, &report, "ir").is_err());
        }
    }

    #[test]
    fn rendered_connector_identity_and_origin_do_not_disclose_known_secrets() {
        let secret = format!("sk-{}", "x".repeat(24));
        let (document, report) = inspected(
            "sql",
            json!({"driver":"sqlite","target":"secret://db"}),
            json!({"query":"SELECT * FROM :id"}),
            &secret,
            &format!("{secret}.json"),
        );
        for diagnostic in connector_diagnostics(&document, &report, "ir").unwrap() {
            assert!(!diagnostic.message.contains(&secret));
            assert!(!diagnostic.to_json().to_string().contains(&secret));
            assert!(!diagnostic.to_text().contains(&secret));
        }
    }
}
