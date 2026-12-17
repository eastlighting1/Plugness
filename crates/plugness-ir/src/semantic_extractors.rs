//! Plan-time RS-POLICY-27 / CHK-6013 assessment against explicit extractor
//! evidence. Stage 6 may use SHELL_TOOLS/connector defaults; at plan time a
//! matcher must have an extractor in the resolved table for that exact tool.
//! Host manifest loading and merging core-provided connector extractors belong
//! to the caller. No default tool field names are inferred here.
use crate::semantic::{Issue, PartialReport};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ExtractorTable {
    pub argv_tools: BTreeSet<String>,
    pub path_tools: BTreeSet<String>,
    pub url_tools: BTreeSet<String>,
}

/// Static applicability for declared core Connector tools. The rendered target
/// is known from the neutral Connector contract: command argv (RS-CONNECTOR-33),
/// HTTP URL (-19/-25), file path (-25/-36). SQL has no such target matcher;
/// MCP server.run starts a server and is not argv of an upstream tool call.
/// This describes the planned core extractor contract, not runtime/probe proof.
/// Call only after resource schema validation; malformed shape still fails here
/// rather than fabricating support for a namespace or an undeclared tool.
pub fn planned_connector_extractors(document: &Value) -> Result<ExtractorTable, &'static str> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let mut table = ExtractorTable::default();
    let mut identities = BTreeSet::new();
    for connector in resources
        .iter()
        .filter(|resource| resource["kind"] == "Connector")
    {
        let name = connector["name"].as_str().ok_or("Connector name missing")?;
        name.parse::<plugness_types::Name>()
            .map_err(|_| "invalid Connector name")?;
        let spec = &connector["spec"];
        let kind = spec["type"].as_str().ok_or("Connector type missing")?;
        if !["sql", "http", "command", "file", "mcp"].contains(&kind) {
            return Err("invalid Connector type");
        }
        for tool in spec["tools"].as_array().ok_or("Connector tools missing")? {
            let local = tool["name"].as_str().ok_or("Connector tool name missing")?;
            if local.is_empty()
                || local.len() > 64
                || !local.as_bytes()[0].is_ascii_lowercase()
                || !local
                    .bytes()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == b'_')
            {
                return Err("invalid Connector tool name");
            }
            let qualified = format!("{name}.{local}");
            if !identities.insert(qualified.clone()) {
                return Err("duplicate Connector tool identity");
            }
            match kind {
                "command" => {
                    let argv = tool["argv"].as_array().ok_or("command tool argv missing")?;
                    if argv.is_empty() || argv.iter().any(|value| !value.is_string()) {
                        return Err("invalid command tool argv");
                    }
                    table.argv_tools.insert(qualified);
                }
                "http" => {
                    if spec["base_url"].as_str().is_none()
                        || tool["path"]
                            .as_str()
                            .is_none_or(|path| !path.starts_with('/'))
                    {
                        return Err("HTTP tool target missing");
                    }
                    table.url_tools.insert(qualified);
                }
                "file" => {
                    if spec["root"].as_str().is_none() || tool["path"].as_str().is_none() {
                        return Err("file tool target missing");
                    }
                    table.path_tools.insert(qualified);
                }
                "sql" | "mcp" => (),
                _ => unreachable!(),
            }
        }
    }
    Ok(table)
}

impl ExtractorTable {
    /// Explicitly preview static Connector applicability alongside host data.
    /// This is not a resolved runtime table. Production plan integration must
    /// confirm the corresponding core extractors before using this evidence.
    pub fn with_planned_connectors(mut self, document: &Value) -> Result<Self, &'static str> {
        let connectors = planned_connector_extractors(document)?;
        self.argv_tools.extend(connectors.argv_tools);
        self.path_tools.extend(connectors.path_tools);
        self.url_tools.extend(connectors.url_tools);
        Ok(self)
    }
}

/// Run only after schema validation. Traverse conditions, not arbitrary scalar
/// matcher payloads; negation does not create a missing input extractor.
pub fn warnings(document: &Value, table: &ExtractorTable) -> Vec<Issue> {
    warnings_for_host(document, table, &BTreeSet::new())
}

/// As `warnings`, except for rules on `unavailable` tools: known tools that the
/// selected host does not offer. The decision pipeline refuses every call to
/// such a tool before Policy runs, so its rules cannot silently fail to match.
/// Callers must not put unrecognized (for example misspelled) names in the set.
pub fn warnings_for_host(
    document: &Value,
    table: &ExtractorTable,
    unavailable: &BTreeSet<String>,
) -> Vec<Issue> {
    let mut warnings = Vec::new();
    let Some(resources) = document["resources"].as_array() else {
        return warnings;
    };
    for (resource_index, resource) in resources.iter().enumerate() {
        let (rules, prefix) = match resource["kind"].as_str() {
            Some("Policy") => (&resource["spec"]["rules"], "spec.rules"),
            Some("Project") => (
                &resource["spec"]["limits"]["deny_rules"],
                "spec.limits.deny_rules",
            ),
            _ => continue,
        };
        let Some(rules) = rules.as_array() else {
            continue;
        };
        for (index, rule) in rules.iter().enumerate() {
            let Some(tool) = rule["tool"].as_str() else {
                continue;
            };
            if unavailable.contains(tool) {
                continue;
            }
            let mut pending = vec![(&rule["match"], format!("{prefix}[{index}].match"))];
            while let Some((condition, path)) = pending.pop() {
                for (matcher, known) in [
                    ("argv", &table.argv_tools),
                    ("path", &table.path_tools),
                    ("url", &table.url_tools),
                ] {
                    if condition.get(matcher).is_some() && !known.contains(tool) {
                        warnings.push(Issue {
                            code: "PLG-6013",
                            resource_index,
                            path: format!("{path}.{matcher}"),
                        });
                    }
                }
                if let Some(child) = condition.get("not") {
                    pending.push((child, format!("{path}.not")));
                }
                // Reverse pushes preserve all/any child order in the result.
                for key in ["any", "all"] {
                    if let Some(children) = condition[key].as_array() {
                        for (index, child) in children.iter().enumerate().rev() {
                            pending.push((child, format!("{path}.{key}[{index}]")));
                        }
                    }
                }
            }
        }
    }
    warnings
}

/// Replace stage-6 extractor findings, rather than appending host results to
/// defaults that may disagree with this host. Unrelated findings remain intact.
/// This supplies evidence only; it does not clear other pending semantic gates.
pub fn reassess(document: &Value, report: &mut PartialReport, table: &ExtractorTable) {
    report.warnings.retain(|issue| issue.code != "PLG-6013");
    report.warnings.extend(warnings(document, table));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::{self, Extractors, ToolClasses};
    use serde_json::json;

    #[test]
    fn planned_connector_support_is_exact_per_declared_tool_and_target_type() {
        let document = json!({"resources":[
            {"kind":"Connector","name":"commands","spec":{"type":"command","cwd":"work","tools":[{"name":"status","argv":["git","status"]},{"name":"show_file","argv":["cat","{name}"]}]}},
            {"kind":"Connector","name":"web","spec":{"type":"http","base_url":"https://example.com","tools":[{"name":"get","path":"/items/{id}"}]}},
            {"kind":"Connector","name":"files","spec":{"type":"file","root":"data","tools":[{"name":"read","path":"items/{name}"}]}},
            {"kind":"Connector","name":"db","spec":{"type":"sql","target":"secret://database","tools":[{"name":"read","query":"SELECT :id","input":{"properties":{"argv":{"type":"string"},"path":{"type":"string"},"url":{"type":"string"}}}}]}},
            {"kind":"Connector","name":"upstream","spec":{"type":"mcp","server":{"run":["server"]},"tools":[{"name":"invoke"}]}}
        ]});
        let planned = planned_connector_extractors(&document).unwrap();
        assert_eq!(
            planned.argv_tools,
            BTreeSet::from(["commands.status".into(), "commands.show_file".into()])
        );
        assert_eq!(planned.path_tools, BTreeSet::from(["files.read".into()]));
        assert_eq!(planned.url_tools, BTreeSet::from(["web.get".into()]));
        for unknown in [
            "commands.missing",
            "db.read",
            "upstream.invoke",
            "files.read_extra",
        ] {
            assert!(!planned.argv_tools.contains(unknown));
            assert!(!planned.path_tools.contains(unknown));
            assert!(!planned.url_tools.contains(unknown));
        }
        let host = ExtractorTable {
            argv_tools: BTreeSet::from(["Bash".into()]),
            ..Default::default()
        };
        let preview = host.clone().with_planned_connectors(&document).unwrap();
        assert!(
            preview.argv_tools.contains("Bash") && preview.argv_tools.contains("commands.status")
        );
        assert_eq!(
            host.argv_tools.len(),
            1,
            "preview must not mutate original evidence"
        );
        let mut malformed = document.clone();
        malformed["resources"][0]["spec"]["tools"][0]["argv"] = Value::Null;
        assert!(planned_connector_extractors(&malformed).is_err());
        let mut duplicate = document.clone();
        duplicate["resources"][0]["spec"]["tools"][1]["name"] = json!("status");
        assert!(planned_connector_extractors(&duplicate).is_err());
    }

    #[test]
    fn only_listed_unavailable_tools_are_exempt() {
        let document = json!({"resources":[{"kind":"Policy","name":"p","spec":{"rules":[
            {"tool":"Bash","match":{"argv":["echo"]}},
            {"tool":"Bsah","match":{"argv":["echo"]}}
        ]}}]});
        let table = ExtractorTable::default();
        assert_eq!(warnings(&document, &table).len(), 2);
        let found = warnings_for_host(&document, &table, &BTreeSet::from(["Bash".into()]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path, "spec.rules[1].match.argv");
    }

    #[test]
    fn every_extractor_family_is_checked_for_host_shell_and_connector_tools() {
        for tool in ["Bash", "Read", "private.run"] {
            let document = json!({"resources":[
                {"kind":"Connector","name":"private","spec":{"tools":[{"name":"run"}]}},
                {"kind":"Policy","name":"policy","spec":{"rules":[{"id":"nested","tool":tool,"match":{"all":[{"argv":["echo"]},{"any":[{"path":{"within":"workcell"}},{"not":{"url":{"host":{"equals":"example.com"}}}}]}]}}]}}
            ]});
            let expected_paths = [
                "spec.rules[0].match.all[0].argv",
                "spec.rules[0].match.all[1].any[0].path",
                "spec.rules[0].match.all[1].any[1].not.url",
            ];
            for support_mask in 0..8 {
                let mut table = ExtractorTable::default();
                for (bit, known) in [
                    (0, &mut table.argv_tools),
                    (1, &mut table.path_tools),
                    (2, &mut table.url_tools),
                ] {
                    if support_mask & (1 << bit) != 0 {
                        known.insert(tool.to_owned());
                    }
                }
                let actual = warnings(&document, &table);
                let expected: Vec<_> = expected_paths
                    .iter()
                    .enumerate()
                    .filter(|(bit, _)| support_mask & (1 << bit) == 0)
                    .map(|(_, path)| *path)
                    .collect();
                assert_eq!(
                    actual
                        .iter()
                        .map(|issue| issue.path.as_str())
                        .collect::<Vec<_>>(),
                    expected,
                    "tool={tool}, mask={support_mask}"
                );
                assert!(
                    actual
                        .iter()
                        .all(|issue| issue.resource_index == 1 && issue.code == "PLG-6013")
                );
            }
        }
    }
    #[test]
    fn plan_evidence_replaces_default_assumptions_and_covers_protected_rules() {
        let document = json!({"resources":[
            {"kind":"Project","name":"demo","spec":{"limits":{"deny_rules":[{"id":"protected","tool":"Bash","match":{"not":{"argv":["rm"]}}}]}}},
            {"kind":"Policy","name":"policy","spec":{"rules":[{"id":"custom","tool":"Custom","match":{"argv":["echo"]}},{"id":"ordinary","tool":"Read","match":{"arg":{"pointer":"/path","equals":{"url":"data only"}}}}]}}
        ]});
        let stage6 = semantic::extractor_warnings(
            &document,
            &ToolClasses::default(),
            &Extractors::default(),
        );
        assert_eq!(stage6.len(), 1);
        assert_eq!(stage6[0].resource_index, 1);
        let mut report =
            semantic::partial_report(&document, &BTreeSet::new(), &ToolClasses::default());
        report.warnings = stage6;
        report.warnings.push(Issue {
            code: "PLG-6004",
            resource_index: 1,
            path: "spec.rules[0]".into(),
        });
        let table = ExtractorTable {
            argv_tools: BTreeSet::from(["Custom".into()]),
            ..Default::default()
        };
        reassess(&document, &mut report, &table);
        assert_eq!(report.warnings.len(), 2);
        assert_eq!(report.warnings[0].code, "PLG-6004");
        assert_eq!(report.warnings[1].resource_index, 0);
        assert_eq!(
            report.warnings[1].path,
            "spec.limits.deny_rules[0].match.not.argv"
        );
        reassess(&document, &mut report, &table);
        assert_eq!(
            report.warnings.len(),
            2,
            "reassessment must not duplicate diagnostics"
        );
        assert!(report.pending_rule_ids.is_empty());
    }
}
