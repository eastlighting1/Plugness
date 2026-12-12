//! Pure named-resource reference checks. Call after schema validation.
//! Domains, tool names, extension subtypes and secret grants are separate checks.
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq)]
pub struct ReferenceError {
    pub code: &'static str,
    pub resource_index: usize,
    pub path: String,
    pub expected_kind: String,
    pub name: String,
}

#[test]
fn default_domain_resolves_against_declared_domain_ids() {
    let mut document = serde_json::json!({"resources":[{"kind":"Project","spec":{"default_domain":"missing","domains":[{"id":"main"}]}}]});
    let errors = project_scope_errors(&document);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].path, "spec.default_domain");
    document["resources"][0]["spec"]["default_domain"] = serde_json::json!("main");
    assert!(project_scope_errors(&document).is_empty());
}

/// CHK-6002 carriers beyond Blueprint.tools (checked by blueprint_tool_errors).
pub fn additional_wildcard_errors(document: &Value) -> Vec<ReferenceError> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (index, resource) in resources.iter().enumerate() {
        let mut check = |value: &Value, path: String| {
            if let Some(name) = value.as_str() {
                if name.contains(['*', '?', '[', ']', '{', '}']) {
                    errors.push(ReferenceError {
                        code: "PLG-6002",
                        resource_index: index,
                        path,
                        expected_kind: "Tool".into(),
                        name: name.into(),
                    });
                }
            }
        };
        let spec = &resource["spec"];
        match resource["kind"].as_str() {
            Some("Blueprint") => {
                if let Some(delegates) = spec["delegate"].as_array() {
                    for delegate in delegates {
                        if let (Some(to), Some(tools)) =
                            (delegate["to"].as_str(), delegate["tools"].as_array())
                        {
                            for tool in tools {
                                if let Some(name) = tool.as_str() {
                                    let path = crate::key_path::render(&[
                                        crate::key_path::Segment::Key("spec".into()),
                                        crate::key_path::Segment::Key("delegate".into()),
                                        crate::key_path::Segment::Selector(to.into()),
                                        crate::key_path::Segment::Key("tools".into()),
                                        crate::key_path::Segment::Selector(name.into()),
                                    ])
                                    .expect("validated names");
                                    check(tool, path);
                                }
                            }
                        }
                    }
                }
            }
            Some("Project") => {
                if let Some(tools) = spec["limits"]["tools"].as_array() {
                    for tool in tools {
                        if let Some(name) = tool.as_str() {
                            let path = crate::key_path::render(&[
                                crate::key_path::Segment::Key("spec".into()),
                                crate::key_path::Segment::Key("limits".into()),
                                crate::key_path::Segment::Key("tools".into()),
                                crate::key_path::Segment::Selector(name.into()),
                            ])
                            .expect("validated tool");
                            check(tool, path);
                        }
                    }
                }
            }
            Some("Policy") => {
                if let Some(rules) = spec["rules"].as_array() {
                    for (i, rule) in rules.iter().enumerate() {
                        check(&rule["tool"], format!("spec.rules[{i}].tool"));
                    }
                }
            }
            _ => (),
        }
    }
    errors
}

/// Host builtin names come from the caller's capability manifest.
pub fn blueprint_tool_errors(
    document: &Value,
    host_tools: &BTreeSet<String>,
) -> Vec<ReferenceError> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut available = host_tools.clone();
    for connector in resources.iter().filter(|r| r["kind"] == "Connector") {
        if let (Some(name), Some(tools)) = (
            connector["name"].as_str(),
            connector["spec"]["tools"].as_array(),
        ) {
            for tool in tools {
                if let Some(tool) = tool["name"].as_str() {
                    available.insert(format!("{name}.{tool}"));
                }
            }
        }
    }
    let mut errors = Vec::new();
    for (index, blueprint) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
    {
        if let Some(tools) = blueprint["spec"]["tools"].as_array() {
            for tool in tools.iter().filter_map(Value::as_str) {
                let wildcard = tool.contains(['*', '?', '[', ']', '{', '}']);
                if wildcard || !available.contains(tool) {
                    let path = crate::key_path::render(&[
                        crate::key_path::Segment::Key("spec".into()),
                        crate::key_path::Segment::Key("tools".into()),
                        crate::key_path::Segment::Selector(tool.into()),
                    ])
                    .expect("validated ToolName");
                    errors.push(ReferenceError {
                        code: if wildcard { "PLG-6002" } else { "PLG-4001" },
                        resource_index: index,
                        path,
                        expected_kind: "Tool".into(),
                        name: tool.into(),
                    });
                }
            }
        }
    }
    errors
}

#[derive(Debug, PartialEq, Eq)]
pub struct SecretGrantError {
    pub code: &'static str,
    pub blueprint: String,
    pub connector: String,
    pub secret_ref: String,
}

pub fn secret_grant_errors(document: &Value) -> Vec<SecretGrantError> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for blueprint in resources.iter().filter(|r| r["kind"] == "Blueprint") {
        let used: BTreeSet<_> = blueprint["spec"]["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|tool| tool.split_once('.').map(|(connector, _)| connector))
            .collect();
        for connector in resources.iter().filter(|r| r["kind"] == "Connector") {
            let Some(name) = connector["name"].as_str() else {
                continue;
            };
            if !used.contains(name) {
                continue;
            }
            let spec = &connector["spec"];
            let mut needed = BTreeSet::new();
            for value in [&spec["target"], &spec["auth"]["secret"]] {
                if let Some(secret) = value.as_str() {
                    needed.insert(secret);
                }
            }
            for env in [&spec["env"], &spec["server"]["env"]] {
                if let Some(env) = env.as_object() {
                    needed.extend(env.values().filter_map(Value::as_str));
                }
            }
            let grants = blueprint["spec"]["secrets"][name].as_array();
            for secret in needed {
                if !grants.is_some_and(|g| g.iter().any(|v| v == secret)) {
                    errors.push(SecretGrantError {
                        code: "PLG-4005",
                        blueprint: blueprint["name"].as_str().unwrap_or("").into(),
                        connector: name.into(),
                        secret_ref: secret.into(),
                    });
                }
            }
        }
    }
    errors
}

/// Check interface types of resolved Extension references. Missing resources
/// are reported by named_resource_errors rather than duplicated here.
pub fn extension_type_errors(document: &Value) -> Vec<ReferenceError> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (index, resource) in resources.iter().enumerate() {
        let spec = &resource["spec"];
        let mut check = |name: &Value, expected: &str, path: String| {
            let Some(name) = name.as_str() else {
                return;
            };
            if let Some(target) = resources
                .iter()
                .find(|r| r["kind"] == "Extension" && r["name"] == name)
            {
                if target["spec"]["type"] != expected {
                    errors.push(ReferenceError {
                        code: "PLG-4003",
                        resource_index: index,
                        path,
                        expected_kind: format!("Extension/{expected}"),
                        name: name.into(),
                    });
                }
            }
        };
        match resource["kind"].as_str() {
            Some(kind @ ("Policy" | "Check")) => {
                let expected = if kind == "Policy" { "rule" } else { "check" };
                if let Some(names) = spec["extensions"].as_array() {
                    for name in names {
                        check(
                            name,
                            expected,
                            format!("spec.extensions[{}]", name.as_str().unwrap_or("")),
                        );
                    }
                }
            }
            Some("Connector") => check(
                &spec["server"]["extension"],
                "connector",
                "spec.server.extension".into(),
            ),
            Some("Project") => {
                if let Some(backends) = spec["backends"].as_object() {
                    for (key, backend) in backends {
                        let expected = match key.as_str() {
                            "scanner" => "scanner",
                            "classifier" => "classifier",
                            _ => "backend",
                        };
                        check(
                            &backend["extension"],
                            expected,
                            format!("spec.backends.{key}.extension"),
                        );
                    }
                }
            }
            _ => (),
        }
    }
    errors
}

/// Resolve Project-scoped names after normalization has filled contextual defaults.
pub fn project_scope_errors(document: &Value) -> Vec<ReferenceError> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let Some(project) = resources.iter().find(|r| r["kind"] == "Project") else {
        return Vec::new();
    };
    let domains: BTreeSet<_> = project["spec"]["domains"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["id"].as_str())
        .collect();
    let classes = &project["spec"]["classes"];
    let mut errors = Vec::new();
    for (index, resource) in resources.iter().enumerate() {
        let spec = &resource["spec"];
        let mut check_class = |value: &Value, path: &str| {
            if let Some(name) = value.as_str() {
                if classes.get(name).is_none() {
                    errors.push(ReferenceError {
                        code: "PLG-4001",
                        resource_index: index,
                        path: path.into(),
                        expected_kind: "Class".into(),
                        name: name.into(),
                    });
                }
            }
        };
        match resource["kind"].as_str() {
            Some("Blueprint") => {
                check_class(&spec["class"], "spec.class");
                if let Some(values) = spec["domains"].as_array() {
                    for name in values.iter().filter_map(Value::as_str) {
                        if !domains.contains(name) {
                            errors.push(ReferenceError {
                                code: "PLG-4004",
                                resource_index: index,
                                path: format!("spec.domains[{name}]"),
                                expected_kind: "Domain".into(),
                                name: name.into(),
                            });
                        }
                    }
                }
            }
            Some("Routes") => check_class(
                &spec["intent"]["classify"]["class"],
                "spec.intent.classify.class",
            ),
            Some("Watch") => {
                for alarm in spec["alarms"].as_array().into_iter().flatten() {
                    if let Some(name) = alarm["domain"].as_str() {
                        if !domains.contains(name) {
                            errors.push(ReferenceError {
                                code: "PLG-4004",
                                resource_index: index,
                                path: format!(
                                    "spec.alarms[{}].domain",
                                    alarm["id"].as_str().unwrap_or("")
                                ),
                                expected_kind: "Domain".into(),
                                name: name.into(),
                            });
                        }
                    }
                }
            }
            Some("Project") => {
                if let Some(name) = spec["default_domain"].as_str() {
                    if !domains.contains(name) {
                        errors.push(ReferenceError {
                            code: "PLG-4004",
                            resource_index: index,
                            path: "spec.default_domain".into(),
                            expected_kind: "Domain".into(),
                            name: name.into(),
                        });
                    }
                }
            }
            _ => (),
        }
    }
    errors
}

pub fn named_resource_errors(document: &Value) -> Vec<ReferenceError> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let identities: BTreeSet<_> = resources
        .iter()
        .filter_map(|r| Some((r["kind"].as_str()?, r["name"].as_str()?)))
        .collect();
    let mut errors = Vec::new();
    for (index, resource) in resources.iter().enumerate() {
        let spec = &resource["spec"];
        let mut check = |kind: &str, value: &Value, path: String| {
            let Some(name) = value.as_str() else {
                return;
            };
            if !identities.contains(&(kind, name)) {
                let code = if identities.iter().any(|(_, n)| *n == name) {
                    "PLG-4003"
                } else {
                    "PLG-4001"
                };
                errors.push(ReferenceError {
                    code,
                    resource_index: index,
                    path,
                    expected_kind: kind.into(),
                    name: name.into(),
                });
            }
        };
        match resource["kind"].as_str() {
            Some("Blueprint") => {
                for (field, kind) in [
                    ("check", "Check"),
                    ("budget", "Budget"),
                    ("egress", "Egress"),
                    ("knowledge", "Knowledge"),
                    ("cache", "Cache"),
                ] {
                    check(kind, &spec[field], format!("spec.{field}"));
                }
                if let Some(shields) = spec["shield"].as_array() {
                    for name in shields {
                        let Some(text) = name.as_str() else {
                            continue;
                        };
                        let path = crate::key_path::render(&[
                            crate::key_path::Segment::Key("spec".into()),
                            crate::key_path::Segment::Key("shield".into()),
                            crate::key_path::Segment::Selector(text.into()),
                        ])
                        .expect("validated Shield name");
                        check("Shield", name, path);
                    }
                }
                if let Some(secrets) = spec["secrets"].as_object() {
                    for name in secrets.keys() {
                        check(
                            "Connector",
                            &Value::String(name.clone()),
                            format!("spec.secrets.{name}"),
                        );
                    }
                }
                if let Some(policy) = spec["policy"].as_array() {
                    for (i, name) in policy.iter().enumerate() {
                        check("Policy", name, format!("spec.policy[{i}]"));
                    }
                }
                if let Some(links) = spec["links"]["allow"].as_array() {
                    for link in links {
                        check(
                            "Blueprint",
                            &link["to"],
                            format!("spec.links.allow[{}].to", link["to"].as_str().unwrap_or("")),
                        );
                    }
                }
                if let Some(delegates) = spec["delegate"].as_array() {
                    for delegate in delegates {
                        check(
                            "Blueprint",
                            &delegate["to"],
                            format!(
                                "spec.delegate[{}].to",
                                delegate["to"].as_str().unwrap_or("")
                            ),
                        );
                    }
                }
            }
            Some("Policy" | "Check") => {
                if let Some(extensions) = spec["extensions"].as_array() {
                    for name in extensions {
                        check(
                            "Extension",
                            name,
                            format!("spec.extensions[{}]", name.as_str().unwrap_or("")),
                        );
                    }
                }
            }
            Some("Connector") => check(
                "Extension",
                &spec["server"]["extension"],
                "spec.server.extension".into(),
            ),
            Some("Watch") => {
                for alarm in spec["alarms"].as_array().into_iter().flatten() {
                    check(
                        "Blueprint",
                        &alarm["blueprint"],
                        format!(
                            "spec.alarms[{}].blueprint",
                            alarm["id"].as_str().unwrap_or("")
                        ),
                    );
                }
            }
            Some("Operations") => {
                for policy in spec["dispatch"]["policies"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    check(
                        "Blueprint",
                        &policy["blueprint"],
                        format!(
                            "spec.dispatch.policies[{}].blueprint",
                            policy["id"].as_str().unwrap_or("")
                        ),
                    );
                }
            }
            Some("Brief") => {
                check("Brief", &spec["from"], "spec.from".into());
                if let Some(name) = spec["from"].as_str() {
                    if resources.iter().any(|r| {
                        r["kind"] == "Brief" && r["name"] == name && r["spec"].get("from").is_some()
                    }) {
                        errors.push(ReferenceError {
                            code: "PLG-4003",
                            resource_index: index,
                            path: "spec.from".into(),
                            expected_kind: "Brief template".into(),
                            name: name.into(),
                        });
                    }
                }
            }
            Some("Routes") => {
                if let Some(types) = spec["intent"]["task_types"].as_object() {
                    for (task, name) in types {
                        check("Blueprint", name, format!("spec.intent.task_types.{task}"));
                    }
                }
                if let Some(keywords) = spec["intent"]["keywords"].as_array() {
                    for (i, rule) in keywords.iter().enumerate() {
                        check(
                            "Blueprint",
                            &rule["blueprint"],
                            format!("spec.intent.keywords[{i}].blueprint"),
                        );
                    }
                }
                if let Some(choices) = spec["intent"]["classify"]["choices"].as_array() {
                    for name in choices {
                        check(
                            "Blueprint",
                            name,
                            format!(
                                "spec.intent.classify.choices[{}]",
                                name.as_str().unwrap_or("")
                            ),
                        );
                    }
                }
            }
            Some("Project") => {
                if let Some(backends) = spec["backends"].as_object() {
                    for (name, backend) in backends {
                        check(
                            "Extension",
                            &backend["extension"],
                            format!("spec.backends.{name}.extension"),
                        );
                    }
                }
            }
            _ => (),
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn watch_and_dispatch_filters_resolve_after_normalization_with_selector_origins() {
        let mut input = json!({"irVersion":plugness_types::IR_VERSION,
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
        "resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[],"shield":[]}},
            {"kind":"Policy","name":"wrong","spec":{"rules":[]}},
            {"kind":"Watch","name":"watch","spec":{"alarms":[
                {"id":"missing","metric":"tokens_input","op":"gt","threshold":1,"domain":"absent-domain","blueprint":"absent"},
                {"id":"wrong","metric":"tokens_input","op":"gt","threshold":1,"blueprint":"wrong"},
                {"id":"valid","metric":"tokens_input","op":"gt","threshold":1,"domain":"default","blueprint":"worker"},
                {"id":"all","metric":"tokens_input","op":"gt","threshold":1}
            ]},"origin":{"spec":{"layer":"project","source":"config.json"},
                "spec.alarms[missing].domain":{"layer":"project","source":"config.json","line":17}}},
            {"kind":"Operations","name":"ops","spec":{"dispatch":{"policies":[
                {"id":"missing","blueprint":"absent"},{"id":"wrong","blueprint":"wrong"},{"id":"valid","blueprint":"worker"}
            ]}}}
        ]});
        let source = "config.json".parse().unwrap();
        let run = |value: &Value| {
            crate::validation::inspect(
                &serde_json::to_vec(value).unwrap(),
                Some(&source),
                &BTreeSet::new(),
                &crate::semantic::ToolClasses::default(),
            )
            .unwrap()
        };
        let result = run(&input);
        let crate::validation::Outcome::SemanticErrors { normalized, report } = result else {
            panic!("invalid filters must fail semantic validation: {result:?}");
        };
        assert_eq!(report.references.len(), 5);
        let findings: BTreeSet<_> = report
            .references
            .iter()
            .map(|error| (error.code, error.path.as_str()))
            .collect();
        assert_eq!(
            findings,
            BTreeSet::from([
                ("PLG-4004", "spec.alarms[missing].domain"),
                ("PLG-4001", "spec.alarms[missing].blueprint"),
                ("PLG-4003", "spec.alarms[wrong].blueprint"),
                ("PLG-4001", "spec.dispatch.policies[missing].blueprint"),
                ("PLG-4003", "spec.dispatch.policies[wrong].blueprint"),
            ])
        );
        let diagnostics = crate::diagnostic::reference_diagnostics(
            &normalized.value,
            &report,
            "ir",
            &BTreeSet::new(),
        )
        .unwrap();
        assert!(diagnostics.pending.is_empty());
        assert_eq!(diagnostics.diagnostics.len(), 5);
        let domain = diagnostics
            .diagnostics
            .iter()
            .find(|d| d.code == "PLG-4004")
            .unwrap()
            .to_json();
        assert_eq!(domain["origin"]["line"], 17);
        assert_eq!(domain["keyPath"], "spec.alarms[missing].domain");
        for alarm in input["resources"][3]["spec"]["alarms"]
            .as_array_mut()
            .unwrap()
        {
            if alarm.get("blueprint").is_some() {
                alarm["blueprint"] = json!("worker");
            }
            if alarm.get("domain").is_some() {
                alarm["domain"] = json!("default");
            }
        }
        for policy in input["resources"][4]["spec"]["dispatch"]["policies"]
            .as_array_mut()
            .unwrap()
        {
            policy["blueprint"] = json!("worker");
        }
        let result = run(&input);
        let crate::validation::Outcome::Incomplete { report, .. } = result else {
            panic!("valid and absent optional filters should pass: {result:?}");
        };
        assert!(report.references.is_empty());
    }

    #[test]
    fn every_shield_set_member_resolves_and_preserves_selector_provenance() {
        let mut input = json!({"resources":[
            {"kind":"Blueprint","name":"worker","spec":{"shield":["missing","wrong","present"]},
                "origin":{"spec.shield[missing]":{"layer":"project","source":"config.json","line":7}}},
            {"kind":"Policy","name":"wrong","spec":{}},
            {"kind":"Shield","name":"present","spec":{}}
        ]});
        let errors = named_resource_errors(&input);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].code, "PLG-4001");
        assert_eq!(errors[0].path, "spec.shield[missing]");
        assert_eq!(errors[1].code, "PLG-4003");
        assert_eq!(errors[1].path, "spec.shield[wrong]");
        assert!(errors.iter().all(|error| error.expected_kind == "Shield"));
        let missing =
            crate::diagnostic::missing_reference_error(&input, &errors[0], "ir", &BTreeSet::new())
                .unwrap();
        assert_eq!(missing.to_json()["origin"]["line"], 7);
        assert_eq!(missing.to_json()["keyPath"], "spec.shield[missing]");
        let wrong =
            crate::diagnostic::wrong_kind_reference_error(&input, &errors[1], "ir").unwrap();
        assert!(wrong.message.contains("is a Policy, expected Shield"));
        input["resources"].as_array_mut().unwrap().extend([
            json!({"kind":"Shield","name":"missing","spec":{}}),
            json!({"kind":"Shield","name":"wrong","spec":{}}),
        ]);
        assert!(named_resource_errors(&input).is_empty());
        input["resources"][0]["spec"]["shield"] = json!([]);
        assert!(named_resource_errors(&input).is_empty());
    }

    #[test]
    fn default_shield_is_resolved_after_normalization_before_candidate_preparation() {
        let mut input = json!({"irVersion":plugness_types::IR_VERSION,
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
        "resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work carefully","tools":[]}}
        ]});
        let source = "config.json".parse().unwrap();
        let run = |input: &Value| {
            crate::validation::inspect(
                &serde_json::to_vec(input).unwrap(),
                Some(&source),
                &BTreeSet::new(),
                &crate::semantic::ToolClasses::default(),
            )
            .unwrap()
        };
        let crate::validation::Outcome::SemanticErrors { normalized, report } = run(&input) else {
            panic!("missing default Shield must stop semantic validation");
        };
        assert_eq!(report.references.len(), 1);
        let error = &report.references[0];
        assert_eq!(error.code, "PLG-4001");
        assert_eq!(error.expected_kind, "Shield");
        assert_eq!(error.name, "shield-basic");
        assert_eq!(error.path, "spec.shield[shield-basic]");
        assert_eq!(
            normalized.value["resources"][error.resource_index]["spec"]["shield"],
            json!(["shield-basic"])
        );
        input["resources"]
            .as_array_mut()
            .unwrap()
            .push(json!({"kind":"Shield","name":"shield-basic","spec":{}}));
        let crate::validation::Outcome::Incomplete { normalized, report } = run(&input) else {
            panic!("defined default Shield must resolve");
        };
        assert!(report.references.is_empty());
        crate::snapshot::candidate(&normalized.value)
            .unwrap()
            .indexed()
            .unwrap();
    }

    #[test]
    fn link_target_resolution_is_independent_of_cycle_detection() {
        let mut input = json!({"resources":[{"kind":"Blueprint","name":"a","spec":{"links":{"allow":[{"to":"missing"},{"to":"wrong"}]}}},{"kind":"Policy","name":"wrong","spec":{}}]});
        let errors = named_resource_errors(&input);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].code, "PLG-4001");
        assert_eq!(errors[0].path, "spec.links.allow[missing].to");
        assert_eq!(errors[1].code, "PLG-4003");
        input["resources"].as_array_mut().unwrap().extend([
            json!({"kind":"Blueprint","name":"missing","spec":{}}),
            json!({"kind":"Blueprint","name":"wrong","spec":{}}),
        ]);
        assert!(named_resource_errors(&input).is_empty());
    }

    // verifies: CHK-6002

    #[test]
    fn wildcard_checks_cover_delegation_limits_and_ordered_policy_rules() {
        let input = json!({"resources":[
            {"kind":"Blueprint","name":"a","spec":{"delegate":[{"to":"b","tools":["Read","Re*"]}]}},
            {"kind":"Project","name":"p","spec":{"limits":{"tools":["db.{tool}"]}}},
            {"kind":"Policy","name":"policy","spec":{"rules":[{"tool":"Read"},{"tool":"Write?"}]}}
        ]});
        let errors = additional_wildcard_errors(&input);
        assert_eq!(errors.len(), 3);
        assert_eq!(errors[0].path, "spec.delegate[b].tools[Re*]");
        assert_eq!(errors[1].path, "spec.limits.tools[db.{tool}]");
        assert_eq!(errors[2].path, "spec.rules[1].tool");
        assert!(errors.iter().all(|e| e.code == "PLG-6002"));
    }

    #[test]
    fn tools_resolve_exact_connector_members_or_supplied_host_names() {
        let input = json!({"resources":[{"kind":"Connector","name":"db","spec":{"tools":[{"name":"lookup"}]}},{"kind":"Blueprint","name":"worker","spec":{"tools":["Read","db.lookup","db.nope","missing.lookup","Re*"]}}]});
        let errors = blueprint_tool_errors(&input, &BTreeSet::from(["Read".into()]));
        assert_eq!(errors.len(), 3);
        assert_eq!(errors[0].path, "spec.tools[db.nope]");
        assert_eq!(errors[1].code, "PLG-4001");
        assert_eq!(errors[2].code, "PLG-6002");
    }

    #[test]
    fn secret_grants_are_per_blueprint_and_deduplicate_connector_requirements() {
        let mut input = json!({"resources":[
            {"kind":"Connector","name":"db","spec":{"target":"secret://db","env":{"TOKEN":"secret://db"}}},
            {"kind":"Connector","name":"unused","spec":{"target":"secret://unused"}},
            {"kind":"Blueprint","name":"a","spec":{"tools":["db.read","db.write"],"secrets":{"db":["secret://other"]}}},
            {"kind":"Blueprint","name":"b","spec":{"tools":["db.read"],"secrets":{"db":["secret://db"]}}}
        ]});
        let errors = secret_grant_errors(&input);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].blueprint, "a");
        assert_eq!(errors[0].secret_ref, "secret://db");
        input["resources"][2]["spec"]["secrets"]["db"] = json!(["secret://db"]);
        assert!(secret_grant_errors(&input).is_empty());
    }

    #[test]
    fn extension_reference_interface_must_match_its_consumer() {
        let mut input = json!({"resources":[
            {"kind":"Extension","name":"plugin","spec":{"type":"rule"}},
            {"kind":"Policy","name":"p","spec":{"extensions":["plugin"]}},
            {"kind":"Check","name":"c","spec":{"extensions":["plugin"]}},
            {"kind":"Connector","name":"mcp","spec":{"server":{"extension":"plugin"}}},
            {"kind":"Project","name":"project","spec":{"backends":{"scanner":{"extension":"plugin"},"ledger":{"extension":"plugin"}}}}
        ]});
        let errors = extension_type_errors(&input);
        assert_eq!(errors.len(), 4);
        assert!(errors.iter().all(|e| e.code == "PLG-4003"));
        assert!(
            errors
                .iter()
                .any(|e| e.expected_kind == "Extension/scanner")
        );
        assert!(
            errors
                .iter()
                .any(|e| e.expected_kind == "Extension/backend")
        );
        input["resources"][0]["spec"]["type"] = json!("check");
        let errors = extension_type_errors(&input);
        assert!(errors.iter().any(|e| e.resource_index == 1));
        assert!(!errors.iter().any(|e| e.resource_index == 2));
    }

    #[test]
    fn project_scoped_names_do_not_resolve_against_resource_names() {
        let mut input = json!({"resources":[
            {"kind":"Project","name":"p","spec":{"domains":[{"id":"main"}],"classes":{"standard":{}}}},
            {"kind":"Blueprint","name":"unknown","spec":{"class":"unknown","domains":["main","other"]}},
            {"kind":"Routes","name":"r","spec":{"intent":{"classify":{"class":"standard"}}}}
        ]});
        let errors = project_scope_errors(&input);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].code, "PLG-4001");
        assert_eq!(errors[0].expected_kind, "Class");
        assert_eq!(errors[1].code, "PLG-4004");
        assert_eq!(errors[1].path, "spec.domains[other]");
        input["resources"][1]["spec"] = json!({"class":"standard","domains":["main"]});
        assert!(project_scope_errors(&input).is_empty());
    }

    #[test]
    fn routes_resolve_blueprints_and_brief_instances_cannot_be_templates() {
        let input = json!({"resources":[
            {"kind":"Routes","name":"routing","spec":{"intent":{"task_types":{"review":"worker"},"keywords":[{"blueprint":"missing"}],"classify":{"choices":["worker"]}}}},
            {"kind":"Blueprint","name":"worker","spec":{}},
            {"kind":"Brief","name":"template","spec":{"template":"hello"}},
            {"kind":"Brief","name":"job","spec":{"from":"template","values":{}}},
            {"kind":"Brief","name":"bad","spec":{"from":"job","values":{}}}
        ]});
        let errors = named_resource_errors(&input);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].path, "spec.intent.keywords[0].blueprint");
        assert_eq!(errors[0].code, "PLG-4001");
        assert_eq!(errors[1].resource_index, 4);
        assert_eq!(errors[1].code, "PLG-4003");
    }
    #[test]
    fn references_distinguish_missing_and_wrong_kind_and_preserve_identity() {
        let input = json!({"resources":[
            {"kind":"Blueprint","name":"worker","spec":{"policy":["missing","shared"],"check":"checks"}},
            {"kind":"Cache","name":"shared","spec":{}},
            {"kind":"Check","name":"checks","spec":{"extensions":["extension"]}},
            {"kind":"Extension","name":"extension","spec":{}}
        ]});
        let errors = named_resource_errors(&input);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].code, "PLG-4001");
        assert_eq!(errors[0].path, "spec.policy[0]");
        assert_eq!(errors[1].code, "PLG-4003");
        let mut valid = input;
        valid["resources"].as_array_mut().unwrap().extend([
            json!({"kind":"Policy","name":"shared","spec":{}}),
            json!({"kind":"Policy","name":"missing","spec":{}}),
        ]);
        assert!(named_resource_errors(&valid).is_empty());
    }
}
