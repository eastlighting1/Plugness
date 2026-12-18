//! Pure semantic checks over normalized IR. Acceptance requires all checks,
//! not just the individual rule families exposed here.
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq)]
pub struct Issue {
    pub code: &'static str,
    pub resource_index: usize,
    pub path: String,
}

/// Stage-6 checks that must not prevent normalization or precede ceilings.
pub fn connector_and_ip_errors(document: &Value) -> Vec<Issue> {
    let mut issues = Vec::new();
    let Some(resources) = document["resources"].as_array() else {
        return issues;
    };
    for (resource_index, resource) in resources.iter().enumerate() {
        if resource["kind"] == "Connector" {
            let mut errors = Vec::new();
            crate::schema::connector::free_argument_conditions(&resource["spec"], &mut errors);
            issues.extend(errors.into_iter().map(|error| Issue {
                code: error.code,
                resource_index,
                path: error.key_path,
            }));
        }
        if resource["kind"] == "Egress" {
            if let Some(hosts) = resource["spec"]["allow"].as_array() {
                for host in hosts
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|host| is_ip_literal(host))
                {
                    use crate::key_path::Segment::{Key, Selector};
                    issues.push(Issue {
                        code: "PLG-6018",
                        resource_index,
                        path: crate::key_path::render(&[
                            Key("spec".into()),
                            Key("allow".into()),
                            Selector(host.into()),
                        ])
                        .expect("IP literal path"),
                    });
                }
            }
        }
    }
    issues
}

pub fn delegation_tool_errors(document: &Value) -> Vec<Issue> {
    const TOOLS: [&str; 6] = [
        "plugness_control",
        "plugness_delegate",
        "plugness_collect",
        "plugness_accept",
        "plugness_request_changes",
        "plugness_cancel",
    ];
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (resource_index, blueprint) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
    {
        if blueprint["spec"]["delegate"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
        {
            continue;
        }
        if let Some(tools) = blueprint["spec"]["tools"].as_array() {
            for tool in tools
                .iter()
                .filter_map(Value::as_str)
                .filter(|tool| TOOLS.contains(tool))
            {
                errors.push(Issue {
                    code: "PLG-6028",
                    resource_index,
                    path: format!("spec.tools[{tool}]"),
                });
            }
        }
    }
    errors
}

#[test]
fn delegation_tools_require_a_nonempty_table() {
    let mut document = serde_json::json!({"resources":[{"kind":"Blueprint","spec":{"tools":["plugness_delegate","plugness_collect","Read","plugness_status"],"delegate":[]}}]});
    assert_eq!(delegation_tool_errors(&document).len(), 2);
    document["resources"][0]["spec"]["delegate"] = serde_json::json!([{"to":"worker","tools":[]}]);
    assert!(delegation_tool_errors(&document).is_empty());
}

#[test]
fn singleton_and_alarm_checks_have_exact_boundaries() {
    let document = serde_json::json!({"resources":[
        {"kind":"Operations","name":"one"},{"kind":"Operations","name":"two"},
        {"kind":"Routes","name":"one"},{"kind":"Routes","name":"two"},
        {"kind":"Watch","name":"watch","spec":{"alarms":[
            {"id":"short","window":"59999ms"},{"id":"exact","window":"60s"},{"id":"long","window":"5m"}
        ]}}
    ]});
    assert_eq!(
        singleton_errors(&document),
        vec![Issue {
            code: "PLG-6022",
            resource_index: 0,
            path: "spec".into()
        }]
    );
    assert_eq!(
        alarm_window_warnings(&document),
        vec![Issue {
            code: "PLG-6029",
            resource_index: 4,
            path: "spec.alarms[short].window".into()
        }]
    );
}

/// CHK for DR-RCH-03: the instructions open every session of a Blueprint, so a
/// date with a time, a UUID or a session ID in them is stale or breaks the prefix.
pub fn volatile_instruction_errors(document: &Value) -> Vec<Issue> {
    static VOLATILE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let volatile = VOLATILE.get_or_init(|| {
        regex::Regex::new(concat!(
            r"\b[0-9]{4}-[0-9]{2}-[0-9]{2}[Tt ][0-9]{2}:[0-9]{2}",
            r"|\b[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}\b",
            r"|\bs-[0-9a-f]{12}-[0-9a-f]{8}\b",
        ))
        .expect("fixed volatile pattern")
    });
    document["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, r)| {
            r["kind"] == "Blueprint"
                && r["spec"]["instructions"]
                    .as_str()
                    .is_some_and(|text| volatile.is_match(text))
        })
        .map(|(resource_index, _)| Issue {
            code: "PLG-6030",
            resource_index,
            path: "spec.instructions".into(),
        })
        .collect()
}

#[test]
fn volatile_values_in_instructions_are_found_and_stable_text_is_not() {
    let found = |text: &str| {
        let document = serde_json::json!({"resources":[
            {"kind":"Blueprint","name":"coder","spec":{"instructions":text}},
            {"kind":"Brief","name":"task","spec":{"values":{"goal":"Fix it at 2026-11-05T09:00:00Z"}}}
        ]});
        volatile_instruction_errors(&document)
    };
    for text in [
        "Started at 2026-11-05T09:00:00Z",
        "Started at 2026-11-05 09:00",
        "Request 3f2504e0-4f89-41d3-9a0c-0305e82c3301",
        "session s-0123456789ab-cdef0123",
    ] {
        assert_eq!(
            found(text),
            vec![Issue {
                code: "PLG-6030",
                resource_index: 0,
                path: "spec.instructions".into()
            }],
            "{text}"
        );
    }
    for text in [
        "Follow the policy of 2026-11-05.",
        "Run the job at 09:00.",
        "Use the s-curve at commit 3f9c2e1.",
    ] {
        assert!(found(text).is_empty(), "{text}");
    }
}

pub fn singleton_errors(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for kind in ["Operations", "Watch"] {
        let indices: Vec<_> = resources
            .iter()
            .enumerate()
            .filter(|(_, r)| r["kind"] == kind)
            .map(|(i, _)| i)
            .collect();
        if indices.len() > 1 {
            errors.push(Issue {
                code: "PLG-6022",
                resource_index: indices[0],
                path: "spec".into(),
            });
        }
    }
    errors
}

pub fn alarm_window_warnings(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    for (resource_index, resource) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Watch")
    {
        if let Some(alarms) = resource["spec"]["alarms"].as_array() {
            for alarm in alarms {
                if alarm["window"]
                    .as_str()
                    .and_then(|s| s.parse::<plugness_types::Duration>().ok())
                    .is_some_and(|duration| duration.as_millis() < 60_000)
                {
                    if let Some(id) = alarm["id"].as_str() {
                        use crate::key_path::Segment::{Key, Selector};
                        if let Ok(path) = crate::key_path::render(&[
                            Key("spec".into()),
                            Key("alarms".into()),
                            Selector(id.into()),
                            Key("window".into()),
                        ]) {
                            warnings.push(Issue {
                                code: "PLG-6029",
                                resource_index,
                                path,
                            });
                        }
                    }
                }
            }
        }
    }
    warnings
}

#[test]
fn delegation_and_adapter_requirements_follow_exact_declarations() {
    use serde_json::json;
    let mut document = json!({"resources":[
        {"kind":"Project","spec":{}},
        {"kind":"Blueprint","name":"caller","spec":{"delegate":[{"to":"worker","tools":["Read","Write"]},{"to":"missing","tools":["Read"]}]}},
        {"kind":"Blueprint","name":"worker","spec":{"tools":["Read"]}},
        {"kind":"Knowledge","spec":{"search":{"mode":"vector"}}},
        {"kind":"Knowledge","spec":{"search":{"mode":"keyword"}}},
        {"kind":"Shield","spec":{"input":{"classifier":{}}}}
    ]});
    let errors = delegation_errors(&document);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].path, "spec.delegate[worker].tools[Write]");
    assert_eq!(
        required_backend_errors(&document)
            .iter()
            .map(|e| e.code)
            .collect::<Vec<_>>(),
        ["PLG-6024", "PLG-6025"]
    );
    document["resources"][0]["spec"]["backends"] =
        json!({"index":{"extension":"search"},"classifier":{"extension":"classify"}});
    document["resources"][2]["spec"]["tools"] = json!(["Read", "Write"]);
    assert!(delegation_errors(&document).is_empty());
    assert!(required_backend_errors(&document).is_empty());
}

/// CHK-6023: delegation cannot grant tools absent from the target Blueprint.
pub fn delegation_errors(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (resource_index, blueprint) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
    {
        if let Some(delegates) = blueprint["spec"]["delegate"].as_array() {
            for delegate in delegates {
                let Some(to) = delegate["to"].as_str() else {
                    continue;
                };
                let Some(target) = resources
                    .iter()
                    .find(|r| r["kind"] == "Blueprint" && r["name"] == to)
                else {
                    continue;
                };
                if let Some(tools) = delegate["tools"].as_array() {
                    for tool in tools.iter().filter_map(Value::as_str) {
                        if !target["spec"]["tools"]
                            .as_array()
                            .is_some_and(|items| items.iter().any(|item| item == tool))
                        {
                            use crate::key_path::Segment::{Key, Selector};
                            if let Ok(path) = crate::key_path::render(&[
                                Key("spec".into()),
                                Key("delegate".into()),
                                Selector(to.into()),
                                Key("tools".into()),
                                Selector(tool.into()),
                            ]) {
                                errors.push(Issue {
                                    code: "PLG-6023",
                                    resource_index,
                                    path,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    errors
}

/// CHK-6024/6025: declarations requiring non-builtin backend adapters.
pub fn required_backend_errors(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let Some(project) = resources.iter().find(|r| r["kind"] == "Project") else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (resource_index, resource) in resources.iter().enumerate() {
        if resource["kind"] == "Knowledge"
            && matches!(
                resource["spec"]["search"]["mode"].as_str(),
                Some("vector" | "hybrid")
            )
            && project.pointer("/spec/backends/index/extension").is_none()
        {
            errors.push(Issue {
                code: "PLG-6024",
                resource_index,
                path: "spec.search.mode".into(),
            });
        }
        if resource["kind"] == "Shield"
            && resource.pointer("/spec/input/classifier").is_some()
            && project
                .pointer("/spec/backends/classifier/extension")
                .is_none()
        {
            errors.push(Issue {
                code: "PLG-6025",
                resource_index,
                path: "spec.input.classifier".into(),
            });
        }
    }
    errors
}

/// Extractor names supplied by the stage-6 default table or plan's host manifest.
#[derive(Debug, Default)]
pub struct Extractors {
    pub path_tools: BTreeSet<String>,
    pub url_tools: BTreeSet<String>,
}

#[test]
fn extractor_warnings_distinguish_matcher_kinds_and_connector_members() {
    use serde_json::json;
    let document = json!({"resources":[
        {"kind":"Connector","name":"private","spec":{"tools":[{"name":"run"}]}},
        {"kind":"Policy","spec":{"rules":[
            {"tool":"Read","match":{"all":[{"argv":["*"]},{"path":{"within":"workcell"}},{"not":{"url":{"host":{"equals":"example.com"}}}}]}},
            {"tool":"Bash","match":{"argv":["echo"]}},
            {"tool":"private.run","match":{"argv":["echo"]}},
            {"tool":"private.missing","match":{"argv":["echo"]}}
        ]}}
    ]});
    let mut extractors = Extractors::default();
    extractors.path_tools.insert("Read".into());
    let warnings = extractor_warnings(&document, &ToolClasses::default(), &extractors);
    assert_eq!(warnings.len(), 3);
    assert!(warnings[0].path.ends_with("all[0].argv"));
    assert!(warnings[1].path.ends_with("all[2].not.url"));
    assert!(warnings[2].path.contains("rules[3]"));
    extractors.url_tools.insert("Read".into());
    assert_eq!(
        extractor_warnings(&document, &ToolClasses::default(), &extractors).len(),
        2
    );
}

pub fn extractor_warnings(
    document: &Value,
    classes: &ToolClasses,
    extractors: &Extractors,
) -> Vec<Issue> {
    fn matchers(value: &Value, path: &str, found: &mut Vec<(&'static str, String)>) {
        for kind in ["argv", "path", "url"] {
            if value.get(kind).is_some() {
                found.push((kind, format!("{path}.{kind}")));
            }
        }
        for key in ["all", "any"] {
            if let Some(items) = value[key].as_array() {
                for (i, item) in items.iter().enumerate() {
                    matchers(item, &format!("{path}.{key}[{i}]"), found);
                }
            }
        }
        if let Some(item) = value.get("not") {
            matchers(item, &format!("{path}.not"), found);
        }
    }
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut connector_tools = BTreeSet::new();
    for connector in resources.iter().filter(|r| r["kind"] == "Connector") {
        if let (Some(name), Some(tools)) = (
            connector["name"].as_str(),
            connector["spec"]["tools"].as_array(),
        ) {
            for tool in tools {
                if let Some(tool) = tool["name"].as_str() {
                    connector_tools.insert(format!("{name}.{tool}"));
                }
            }
        }
    }
    let mut warnings = Vec::new();
    for (resource_index, resource) in resources.iter().enumerate() {
        let (rules, prefix) = match resource["kind"].as_str() {
            Some("Policy") => (&resource["spec"]["rules"], "spec.rules"),
            Some("Project") => (
                &resource["spec"]["limits"]["deny_rules"],
                "spec.limits.deny_rules",
            ),
            _ => continue,
        };
        if let Some(rules) = rules.as_array() {
            for (i, rule) in rules.iter().enumerate() {
                let Some(tool) = rule["tool"].as_str() else {
                    continue;
                };
                let mut found = Vec::new();
                matchers(&rule["match"], &format!("{prefix}[{i}].match"), &mut found);
                for (kind, path) in found {
                    let supported = match kind {
                        "argv" => classes.shell.contains(tool) || connector_tools.contains(tool),
                        "path" => extractors.path_tools.contains(tool),
                        "url" => extractors.url_tools.contains(tool),
                        _ => unreachable!(),
                    };
                    if !supported {
                        warnings.push(Issue {
                            code: "PLG-6013",
                            resource_index,
                            path,
                        });
                    }
                }
            }
        }
    }
    warnings
}

pub fn secret_errors(document: &Value) -> Vec<Issue> {
    secret_findings(document)
        .into_iter()
        .map(|finding| Issue {
            code: "PLG-6005",
            resource_index: finding.resource_index,
            path: finding.path,
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub struct SecretFinding {
    pub resource_index: usize,
    pub path: String,
    pub reason: &'static str,
}

#[test]
fn partial_report_keeps_secret_reasons_without_plaintext() {
    let secret = format!("sk-{}", "z".repeat(24));
    let document = serde_json::json!({"resources":[{"kind":"Blueprint","name":"agent","spec":{"instructions":secret}}]});
    let report = partial_report(&document, &BTreeSet::new(), &ToolClasses::default());
    assert_eq!(
        report.secret_findings,
        vec![SecretFinding {
            resource_index: 0,
            path: "spec.instructions".into(),
            reason: "api_key",
        }]
    );
    assert!(report.issues.iter().any(|issue| issue.code == "PLG-6005"));
    assert!(!format!("{report:?}").contains(&secret));
}

#[test]
fn secret_cfg_058_errors_and_public_diagnostics_are_collected_without_values() {
    use crate::{diagnostic, validation};
    use serde_json::json;
    let values = [
        "AKIATESTCFG000000000",
        "ghp_0123456789abcdefghijklmnopqrstuvwxyz",
        "sk-TESTSCENARIO000000000000",
        "xoxb-1234567890-abcdef",
        "-----BEGIN PRIVATE KEY-----\nMIIBTESTCFG\n-----END PRIVATE KEY-----",
        "eyJhbGciOiJub25lIn0.eyJzdWIiOiJ0ZXN0In0.c2lnbmF0dXJl",
        "postgres://app:TESTSECRET-cfg-1@db.internal/app",
    ];
    let options: serde_json::Map<_, _> = values
        .iter()
        .enumerate()
        .map(|(i, value)| (format!("k{}", i + 1), json!(value)))
        .collect();
    let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
        {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}},"backends":{"ledger":{"options":options}}}}
    ]});
    let result = validation::inspect(
        &serde_json::to_vec(&input).unwrap(),
        Some(&"input.json".parse().unwrap()),
        &BTreeSet::new(),
        &ToolClasses::default(),
    )
    .unwrap();
    let validation::Outcome::SemanticErrors { normalized, report } = result else {
        panic!("secret gate must reject: {result:?}");
    };
    assert_eq!(report.secret_findings.len(), 7);
    assert_eq!(
        report
            .issues
            .iter()
            .filter(|issue| issue.code == "PLG-6005")
            .count(),
        7
    );
    let diagnostics = diagnostic::detailed_semantics(&normalized.value, &report, "ir");
    assert_eq!(diagnostics.len(), 7);
    for (i, diagnostic) in diagnostics.iter().enumerate() {
        assert_eq!(diagnostic.code, "PLG-6005");
        assert_eq!(diagnostic.severity, diagnostic::Severity::Error);
        assert_eq!(
            diagnostic.key_path.as_deref(),
            Some(format!("spec.backends.ledger.options.k{}", i + 1).as_str())
        );
        assert_eq!(
            diagnostic.hint.as_deref(),
            Some("store the value in the secret store and write secret://<name>")
        );
        let output = format!("{}{}", diagnostic.to_text(), diagnostic.to_json());
        for value in values {
            assert!(!output.contains(value));
        }
        for sentinel in ["sk-TESTSCENARIO", "AKIA", "ghp_", "TESTSECRET-cfg-1"] {
            assert!(!output.contains(sentinel));
        }
    }
}

pub fn secret_findings(document: &Value) -> Vec<SecretFinding> {
    let mut errors = Vec::new();
    if let Some(resources) = document["resources"].as_array() {
        for (resource_index, resource) in resources.iter().enumerate() {
            if let Some(schema) = resource["kind"]
                .as_str()
                .and_then(crate::schema::resource_schema)
            {
                errors.extend(schema.secret_findings(&resource["spec"]).into_iter().map(
                    |(path, reason)| SecretFinding {
                        reason,
                        resource_index,
                        path,
                    },
                ));
            }
        }
    }
    errors
}

#[derive(Debug, PartialEq, Eq)]
pub struct ShadowedRule {
    pub blueprint: String,
    pub earlier: String,
    pub shadowed: String,
    pub resource_index: usize,
    pub path: String,
}

/// Assemble each session's evaluation list in RS-POLICY-29 order.
pub fn shadowed_rules(document: &Value) -> Vec<ShadowedRule> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for blueprint in resources.iter().filter(|r| r["kind"] == "Blueprint") {
        let mut rules = Vec::new();
        if let Some((index, project)) = resources
            .iter()
            .enumerate()
            .find(|(_, r)| r["kind"] == "Project")
        {
            if let Some(items) = project
                .pointer("/spec/limits/deny_rules")
                .and_then(Value::as_array)
            {
                for (i, rule) in items.iter().enumerate() {
                    rules.push((
                        index,
                        format!("spec.limits.deny_rules[{i}]"),
                        format!("limits/{}", rule["id"].as_str().unwrap_or("")),
                        rule,
                    ));
                }
            }
        }
        if let Some(policies) = blueprint["spec"]["policy"].as_array() {
            for name in policies {
                if let Some((index, policy)) = resources
                    .iter()
                    .enumerate()
                    .find(|(_, r)| r["kind"] == "Policy" && r["name"] == *name)
                {
                    if let Some(items) = policy["spec"]["rules"].as_array() {
                        for (i, rule) in items.iter().enumerate() {
                            rules.push((
                                index,
                                format!("spec.rules[{i}]"),
                                format!(
                                    "{}/{}",
                                    name.as_str().unwrap_or(""),
                                    rule["id"].as_str().unwrap_or("")
                                ),
                                rule,
                            ));
                        }
                    }
                }
            }
        }
        for (j, (index, path, name, rule)) in rules.iter().enumerate() {
            if let Some((_, _, earlier, _)) = rules[..j].iter().find(|(_, _, _, prior)| {
                prior["tool"] == rule["tool"]
                    && crate::coverage::covers(prior.get("match"), rule.get("match"))
            }) {
                result.push(ShadowedRule {
                    blueprint: blueprint["name"].as_str().unwrap_or("").into(),
                    earlier: earlier.clone(),
                    shadowed: name.clone(),
                    resource_index: *index,
                    path: path.clone(),
                });
            }
        }
    }
    result
}

#[test]
fn shadowing_respects_blueprint_order_and_protected_rules() {
    use serde_json::json;
    let mut document = json!({"resources":[
        {"kind":"Project","spec":{"limits":{"deny_rules":[{"id":"locked","tool":"Write"}]}}},
        {"kind":"Policy","name":"narrow","spec":{"rules":[{"id":"status","tool":"Bash","match":{"argv":["git","status"]}},{"id":"write","tool":"Write"}]}},
        {"kind":"Policy","name":"broad","spec":{"rules":[{"id":"git","tool":"Bash","match":{"argv":["git","**"]}}]}},
        {"kind":"Blueprint","name":"worker","spec":{"policy":["broad","narrow"]}}
    ]});
    let found = shadowed_rules(&document);
    assert_eq!(found.len(), 2);
    assert_eq!(
        (&*found[0].earlier, &*found[0].shadowed),
        ("broad/git", "narrow/status")
    );
    assert_eq!(
        (&*found[1].earlier, &*found[1].shadowed),
        ("limits/locked", "narrow/write")
    );
    document["resources"][3]["spec"]["policy"] = json!(["narrow", "broad"]);
    assert_eq!(shadowed_rules(&document).len(), 1);
}

#[test]
fn shadowing_does_not_confuse_literal_stars_or_parent_paths_with_coverage() {
    use serde_json::json;
    let mut document = json!({"resources":[
        {"kind":"Project","spec":{"limits":{"deny_rules":[{"id":"lock","tool":"Write","decide":"deny"}]}}},
        {"kind":"Policy","name":"literal","spec":{"rules":[{"id":"star","tool":"Bash","match":{"argv":[{"any":["*"]}]},"decide":"deny"}]}},
        {"kind":"Policy","name":"general","spec":{"rules":[
            {"id":"wild","tool":"Bash","match":{"argv":["*"]},"decide":"ask"},
            {"id":"echo","tool":"Bash","match":{"argv":["echo"]},"decide":"allow"},
            {"id":"write","tool":"Write","decide":"allow"},
            {"id":"src","tool":"Read","match":{"path":{"within":"./src"}},"decide":"allow"},
            {"id":"parent","tool":"Read","match":{"path":{"within":"./src/../outside"}},"decide":"deny"},
            {"id":"child","tool":"Read","match":{"path":{"within":"./src/child"}},"decide":"allow"}
        ]}},
        {"kind":"Policy","name":"unused","spec":{"rules":[{"id":"all","tool":"Bash","decide":"deny"}]}},
        {"kind":"Blueprint","name":"worker","spec":{"policy":["literal","general"]}}
    ]});
    let found = shadowed_rules(&document);
    let pairs = |found: Vec<ShadowedRule>| {
        found
            .into_iter()
            .map(|item| (item.earlier, item.shadowed))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        pairs(found),
        vec![
            ("general/wild".into(), "general/echo".into()),
            ("limits/lock".into(), "general/write".into()),
            ("general/src".into(), "general/child".into())
        ]
    );
    document["resources"][4]["spec"]["policy"] = json!(["general", "literal"]);
    let found = shadowed_rules(&document);
    assert_eq!(found.len(), 4);
    assert_eq!(found[3].earlier, "general/wild");
    assert_eq!(found[3].shadowed, "literal/star");
    assert_eq!(found[3].resource_index, 1);
    assert_eq!(found[3].path, "spec.rules[0]");
}

#[test]
fn shadowing_cfg_055_056_matrix_survives_validation_with_warning_diagnostics() {
    use crate::{diagnostic, validation};
    use serde_json::json;
    // TC-CFG-055 rules 1..7 (argv 3a/3b/3c) plus protected rules,
    // followed by every negative column of TC-CFG-056. Exercises schema,
    // normalization, stage ordering and public diagnostics, not just covers().
    let cases = [
        (None, Some(json!({"argv":["ls"]})), "Bash", "Bash", true),
        (
            Some(json!({"argv":["git","status"]})),
            Some(json!({"argv":["git","status"]})),
            "Bash",
            "Bash",
            true,
        ),
        (
            Some(json!({"argv":["git","**"]})),
            Some(json!({"argv":["git","status","-s"]})),
            "Bash",
            "Bash",
            true,
        ),
        (
            Some(json!({"argv":["git","*"]})),
            Some(json!({"argv":["git","status"]})),
            "Bash",
            "Bash",
            true,
        ),
        (
            Some(json!({"argv":["git",{"any":["status","diff"]}]})),
            Some(json!({"argv":["git","status"]})),
            "Bash",
            "Bash",
            true,
        ),
        (
            Some(json!({"any":[{"argv":["ls"]},{"argv":["pwd"]}]})),
            Some(json!({"argv":["pwd"]})),
            "Bash",
            "Bash",
            true,
        ),
        (
            Some(json!({"argv":["ls"]})),
            Some(json!({"all":[{"argv":["ls"]},{"arg":{"pointer":"/cwd","equals":"/"}}]})),
            "Bash",
            "Bash",
            true,
        ),
        (
            Some(json!({"path":{"within":"./src"}})),
            Some(json!({"path":{"within":"./src/lib"}})),
            "Write",
            "Write",
            true,
        ),
        (
            Some(json!({"not":{"argv":["rm","-r"]}})),
            Some(json!({"not":{"argv":["rm","*"]}})),
            "Bash",
            "Bash",
            true,
        ),
        (
            Some(json!({"argv":["git",{"any":["status","diff","log"]},"**"]})),
            Some(json!({"argv":["npm","test"]})),
            "Bash",
            "Bash",
            false,
        ),
        (
            Some(json!({"argv":["git","status"]})),
            Some(json!({"argv":["git","**"]})),
            "Bash",
            "Bash",
            false,
        ),
        (None, Some(json!({"argv":["ls"]})), "Bash", "Grep", false),
        (
            Some(json!({"path":{"within":"workcell"}})),
            Some(json!({"path":{"within":"./src"}})),
            "Write",
            "Write",
            false,
        ),
        (
            Some(json!({"argv":["git","*"]})),
            Some(json!({"argv":["git","status","-s"]})),
            "Bash",
            "Bash",
            false,
        ),
        (
            Some(json!({"not":{"argv":["rm","*"]}})),
            Some(json!({"not":{"argv":["rm","-r"]}})),
            "Bash",
            "Bash",
            false,
        ),
    ];
    let tools = BTreeSet::from(["Read".into(), "Grep".into(), "Bash".into(), "Write".into()]);
    for (case, (a, b, tool_a, tool_b, expected)) in cases.into_iter().enumerate() {
        let mut r1 = json!({"id":"r1","tool":tool_a,"decide":"allow"});
        let mut r2 = json!({"id":"r2","tool":tool_b,"decide":"deny"});
        if let Some(condition) = a {
            r1["match"] = condition;
        }
        if let Some(condition) = b {
            r2["match"] = condition;
        }
        for protected in [false, true] {
            // Protected variant only applies to the absent-condition column.
            if protected && case != 0 {
                continue;
            }
            let mut project = json!({"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}});
            let rules = if protected {
                let mut protected_rule = r1.clone();
                protected_rule["decide"] = json!("deny");
                project["spec"]["limits"] = json!({"deny_rules":[protected_rule]});
                json!([r2])
            } else {
                json!([r1, r2])
            };
            let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
                project,
                {"kind":"Policy","name":"p","spec":{"rules":rules}},
                {"kind":"Blueprint","name":"reviewer","spec":{"instructions":"Review carefully","tools":["Read","Grep","Bash","Write"],"fence":{"fs":"workcell","shell":"on"},"policy":["p"],"shield":[]}}
            ]});
            let outcome = validation::inspect(
                &serde_json::to_vec(&input).unwrap(),
                Some(&"input.json".parse().unwrap()),
                &tools,
                &ToolClasses::default(),
            )
            .unwrap();
            let validation::Outcome::Incomplete { normalized, report } = outcome else {
                panic!("warnings must not block case {case}: {outcome:?}");
            };
            assert_eq!(
                report
                    .warnings
                    .iter()
                    .filter(|issue| issue.code == "PLG-6003")
                    .count(),
                usize::from(expected),
                "case {case}"
            );
            assert!(!report.issues.iter().any(|issue| issue.code == "PLG-6003"));
            let diagnostics: Vec<_> =
                diagnostic::detailed_semantics(&normalized.value, &report, "ir")
                    .into_iter()
                    .filter(|diagnostic| diagnostic.code == "PLG-6003")
                    .collect();
            assert_eq!(diagnostics.len(), usize::from(expected), "case {case}");
            if expected {
                let earlier = if protected { "limits/r1" } else { "p/r1" };
                assert_eq!(diagnostics[0].severity, diagnostic::Severity::Warning);
                assert_eq!(
                    diagnostics[0].message,
                    format!("rule \"p/r2\" is shadowed by \"{earlier}\" and is never evaluated")
                );
                assert_eq!(
                    diagnostics[0].hint.as_deref(),
                    Some("move rule \"r2\" before \"r1\" or remove it")
                );
                assert_eq!(diagnostics[0].to_json()["file"], "input.json");
            }
        }
    }
}

pub fn handle_errors(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut errors = Vec::new();
    for (index, resource) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
    {
        let Some(handle) = resource["spec"]["handle"].as_str() else {
            continue;
        };
        let Some((_, domain)) = handle.split_once('@') else {
            continue;
        };
        let duplicate = !seen.insert(handle);
        let allowed = resource["spec"]["domains"]
            .as_array()
            .is_some_and(|domains| domains.iter().any(|d| d == domain));
        if duplicate || !allowed {
            errors.push(Issue {
                code: "PLG-6015",
                resource_index: index,
                path: "spec.handle".into(),
            });
        }
    }
    errors
}

pub fn budget_model_errors(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let Some(project) = resources.iter().find(|r| r["kind"] == "Project") else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (index, blueprint) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
    {
        let spec = &blueprint["spec"];
        let (Some(budget_name), Some(class)) = (spec["budget"].as_str(), spec["class"].as_str())
        else {
            continue;
        };
        let Some(model) = project["spec"]["classes"][class]["model"].as_str() else {
            continue;
        };
        let Some(budget) = resources
            .iter()
            .find(|r| r["kind"] == "Budget" && r["name"] == budget_name)
        else {
            continue;
        };
        if budget["spec"]["pricing"]["models"].get(model).is_none() {
            errors.push(Issue {
                code: "PLG-6016",
                resource_index: index,
                path: "spec.budget".into(),
            });
        }
    }
    errors
}

/// Iterative two-pass SCC traversal: one CHK-6006 issue per cyclic component.
pub fn link_cycle_errors(document: &Value) -> Vec<Issue> {
    link_cycles(document)
        .into_iter()
        .map(|cycle| Issue {
            code: "PLG-6006",
            resource_index: cycle.resource_index,
            path: "spec.links.allow".into(),
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub struct LinkCycle {
    pub resource_index: usize,
    /// A closed chain; every consecutive pair is an actual directed edge.
    pub chain: Vec<String>,
}

#[test]
fn cycle_witnesses_are_closed_real_edges_not_sorted_member_lists() {
    use serde_json::json;
    let mut document = json!({"resources":[]});
    let graph = [
        ("a", vec!["c"]),
        ("b", vec!["a"]),
        ("c", vec!["b"]),
        ("self", vec!["self"]),
    ];
    for (name, targets) in &graph {
        document["resources"].as_array_mut().unwrap().push(json!({
            "kind":"Blueprint","name":name,"spec":{"links":{"allow":targets.iter().map(|to| json!({"to":to})).collect::<Vec<_>>()}}
        }));
    }
    let cycles = link_cycles(&document);
    assert_eq!(cycles.len(), 2);
    assert_eq!(cycles[0].chain, ["a", "c", "b", "a"]);
    assert_eq!(cycles[1].chain, ["self", "self"]);
    for cycle in cycles {
        assert_eq!(cycle.chain.first(), cycle.chain.last());
        for pair in cycle.chain.windows(2) {
            assert!(
                graph
                    .iter()
                    .any(|(from, to)| *from == pair[0] && to.contains(&pair[1].as_str()))
            );
        }
    }
}

pub fn link_cycles(document: &Value) -> Vec<LinkCycle> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let nodes: Vec<_> = resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
        .collect();
    let names: std::collections::BTreeMap<_, _> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, (_, r))| Some((r["name"].as_str()?, i)))
        .collect();
    let mut edges = vec![Vec::new(); nodes.len()];
    let mut reverse = edges.clone();
    for (i, (_, r)) in nodes.iter().enumerate() {
        if let Some(links) = r["spec"]["links"]["allow"].as_array() {
            for link in links {
                if let Some(j) = link["to"]
                    .as_str()
                    .and_then(|name| names.get(name))
                    .copied()
                {
                    edges[i].push(j);
                    reverse[j].push(i);
                }
            }
        }
    }
    // Normalize adjacency once. Witness extraction then visits each edge
    // without repeatedly cloning/sorting adjacency lists; repeated links do
    // not change SCC membership or the deterministic cycle witness.
    for adjacent in edges.iter_mut().chain(reverse.iter_mut()) {
        adjacent.sort_by_key(|&i| nodes[i].1["name"].as_str().unwrap_or(""));
        adjacent.dedup();
    }
    let mut visited = vec![false; nodes.len()];
    let mut order = Vec::new();
    for start in 0..nodes.len() {
        if visited[start] {
            continue;
        }
        let mut stack = vec![(start, false)];
        while let Some((node, finished)) = stack.pop() {
            if finished {
                order.push(node);
                continue;
            }
            if visited[node] {
                continue;
            }
            visited[node] = true;
            stack.push((node, true));
            for &next in &edges[node] {
                if !visited[next] {
                    stack.push((next, false));
                }
            }
        }
    }
    visited.fill(false);
    let mut errors = Vec::new();
    for start in order.into_iter().rev() {
        if visited[start] {
            continue;
        }
        let mut members = Vec::new();
        let mut stack = vec![start];
        visited[start] = true;
        while let Some(node) = stack.pop() {
            members.push(node);
            for &next in &reverse[node] {
                if !visited[next] {
                    visited[next] = true;
                    stack.push(next);
                }
            }
        }
        if members.len() > 1 || edges[start].contains(&start) {
            let representative = members
                .iter()
                .copied()
                .min_by_key(|&i| nodes[i].1["name"].as_str().unwrap_or(""))
                .unwrap();
            let allowed: BTreeSet<_> = members.into_iter().collect();
            let next = edges[representative]
                .iter()
                .copied()
                .find(|node| allowed.contains(node))
                .expect("cyclic component has an internal successor");
            let mut parent = vec![None; nodes.len()];
            let mut queue = std::collections::VecDeque::from([next]);
            parent[next] = Some(next);
            while let Some(node) = queue.pop_front() {
                if node == representative {
                    break;
                }
                for &target in &edges[node] {
                    if allowed.contains(&target) && parent[target].is_none() {
                        parent[target] = Some(node);
                        queue.push_back(target);
                    }
                }
            }
            let mut tail = vec![representative];
            let mut cursor = representative;
            while cursor != next {
                cursor = parent[cursor].expect("strongly connected component has return path");
                tail.push(cursor);
            }
            tail.reverse();
            let chain = std::iter::once(representative)
                .chain(tail)
                .map(|i| nodes[i].1["name"].as_str().unwrap_or("").to_owned())
                .collect();
            errors.push(LinkCycle {
                resource_index: nodes[representative].0,
                chain,
            });
        }
    }
    errors.sort_by_key(|e| e.resource_index);
    errors
}

#[test]
fn link_sccs_match_reachability_oracle_for_every_three_node_graph() {
    use serde_json::json;
    // All 2^(3*3) graphs: self loops, DAGs, intersecting cycles, disconnected
    // cyclic SCCs and edges between SCCs. The oracle uses transitive closure,
    // independently of the production two-pass graph traversal.
    for mask in 0u16..512 {
        let edge = |from: usize, to: usize| mask & (1 << (from * 3 + to)) != 0;
        let mut reach = [[false; 3]; 3];
        for (from, row) in reach.iter_mut().enumerate() {
            for (to, value) in row.iter_mut().enumerate() {
                *value = edge(from, to);
            }
        }
        for via in 0..3 {
            for from in 0..3 {
                for to in 0..3 {
                    reach[from][to] |= reach[from][via] && reach[via][to];
                }
            }
        }
        let representatives: Vec<_> = (0..3)
            .filter(|&node| {
                reach[node][node]
                    && !(0..node).any(|prior| reach[node][prior] && reach[prior][node])
            })
            .collect();
        let resources: Vec<_> = (0..3)
            .map(|node| {
                let targets: Vec<_> = (0..3)
                    .filter(|&target| edge(node, target))
                    .map(|target| json!({"to":format!("n{target}")}))
                    .collect();
                json!({"kind":"Blueprint","name":format!("n{node}"),"spec":{"links":{"allow":targets}}})
            })
            .collect();
        let document = json!({"resources":resources});
        let cycles = link_cycles(&document);
        assert_eq!(
            cycles
                .iter()
                .map(|cycle| cycle.resource_index)
                .collect::<Vec<_>>(),
            representatives,
            "graph {mask:09b}"
        );
        for cycle in &cycles {
            assert!(cycle.chain.len() >= 2);
            assert_eq!(cycle.chain.first(), cycle.chain.last());
            for pair in cycle.chain.windows(2) {
                let from = pair[0][1..].parse::<usize>().unwrap();
                let to = pair[1][1..].parse::<usize>().unwrap();
                assert!(edge(from, to), "nonedge witness for graph {mask:09b}");
            }
        }
        let errors = link_cycle_errors(&document);
        assert_eq!(errors.len(), representatives.len());
        assert!(errors.iter().all(|error| error.code == "PLG-6006"));

        // Resource ordering may change diagnostic indices, never the actual
        // named cycle witnesses. Reverse link order as well.
        let mut permuted = document.clone();
        let resources = permuted["resources"].as_array_mut().unwrap();
        resources.reverse();
        for resource in resources {
            resource["spec"]["links"]["allow"]
                .as_array_mut()
                .unwrap()
                .reverse();
        }
        let named = |cycles: Vec<LinkCycle>| -> BTreeSet<Vec<String>> {
            cycles.into_iter().map(|cycle| cycle.chain).collect()
        };
        assert_eq!(named(cycles), named(link_cycles(&permuted)));
    }
}

#[test]
fn link_cycle_traversal_handles_maximum_resource_depth_without_recursion() {
    use serde_json::json;
    let count = crate::document::MAX_RESOURCES;
    let resources: Vec<_> = (0..count)
        .map(|node| json!({"kind":"Blueprint","name":format!("n{node:04}"),"spec":{"links":{"allow":[{"to":format!("n{:04}",(node+1)%count)}]}}}))
        .collect();
    let mut document = json!({"resources":resources});
    let cycles = link_cycles(&document);
    assert_eq!(cycles.len(), 1);
    assert_eq!(cycles[0].chain.len(), count + 1);
    assert_eq!(cycles[0].chain.first(), cycles[0].chain.last());
    document["resources"][count - 1]["spec"]["links"]["allow"] = json!([]);
    assert!(link_cycles(&document).is_empty());
}

pub fn requirement_level_errors(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let Some(project) = resources.iter().find(|r| r["kind"] == "Project") else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (index, blueprint) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
    {
        for key in ["egress", "fence", "policy"] {
            let (Some(project_level), Some(blueprint_level)) = (
                level(&project["spec"]["requires"][key]),
                level(&blueprint["spec"]["requires"][key]),
            ) else {
                continue;
            };
            if blueprint_level < project_level {
                errors.push(Issue {
                    code: "PLG-6008",
                    resource_index: index,
                    path: format!("spec.requires.{key}"),
                });
            }
        }
    }
    errors
}

fn level(value: &Value) -> Option<u8> {
    match value.as_str()? {
        "L0" => Some(0),
        "L1" => Some(1),
        "L2" => Some(2),
        "L3" => Some(3),
        _ => None,
    }
}

#[derive(Debug)]
pub struct PartialReport {
    pub issues: Vec<Issue>,
    pub warnings: Vec<Issue>,
    pub references: Vec<crate::references::ReferenceError>,
    pub secret_grants: Vec<crate::references::SecretGrantError>,
    pub secret_findings: Vec<SecretFinding>,
    pub link_cycles: Vec<LinkCycle>,
    pub shadowed_rules: Vec<ShadowedRule>,
    /// Checks applicable to this document that still lack required evidence.
    /// Empty is not an acceptance flag; other validation stages remain separate.
    pub pending_rule_ids: &'static [&'static str],
}

/// Run implemented rules after document normalization. This deliberately does
/// not provide an accepted/valid flag: remaining gates have not run.
pub fn partial_report(
    document: &Value,
    host_tools: &BTreeSet<String>,
    classes: &ToolClasses,
) -> PartialReport {
    let secret_findings = secret_findings(document);
    let link_cycles = link_cycles(document);
    let shadowed_rules = shadowed_rules(document);
    let default_extractor_findings = extractor_warnings(document, classes, &Extractors::default());
    let unresolved_extractors = default_extractor_findings
        .iter()
        .any(|issue| !issue.path.ends_with(".argv"));
    let mut issues = blueprint_fence_errors(document, classes);
    issues.extend(connector_and_ip_errors(document));
    issues.extend(singleton_errors(document));
    issues.extend(delegation_errors(document));
    issues.extend(delegation_tool_errors(document));
    issues.extend(volatile_instruction_errors(document));
    issues.extend(required_backend_errors(document));
    issues.extend(secret_findings.iter().map(|finding| Issue {
        code: "PLG-6005",
        resource_index: finding.resource_index,
        path: finding.path.clone(),
    }));
    issues.extend(domain_overlap_errors(document));
    issues.extend(lease_errors(document));
    issues.extend(brief_variable_errors(document));
    issues.extend(brief_value_errors(document));
    issues.extend(cache_readonly_errors(document, classes));
    issues.extend(requirement_level_errors(document));
    issues.extend(budget_model_errors(document));
    issues.extend(handle_errors(document));
    issues.extend(link_cycles.iter().map(|cycle| Issue {
        code: "PLG-6006",
        resource_index: cycle.resource_index,
        path: "spec.links.allow".into(),
    }));
    let mut references = crate::references::named_resource_errors(document);
    references.extend(crate::references::project_scope_errors(document));
    references.extend(crate::references::extension_type_errors(document));
    references.extend(crate::references::blueprint_tool_errors(
        document, host_tools,
    ));
    references.extend(crate::references::additional_wildcard_errors(document));
    PartialReport {
        issues,
        warnings: {
            let mut warnings = execution_warnings(document);
            warnings.extend(alarm_window_warnings(document));
            warnings.extend(broad_shell_warnings(document, classes));
            // argv support is determined by the declared shell/Connector sets.
            // path/url support needs actual extractor evidence, not an empty
            // table incorrectly interpreted as proof of missing extractors.
            warnings.extend(
                default_extractor_findings
                    .into_iter()
                    .filter(|issue| issue.path.ends_with(".argv")),
            );
            warnings.extend(unused_resource_warnings(document));
            warnings.extend(shadowed_rules.iter().map(|rule| Issue {
                code: "PLG-6003",
                resource_index: rule.resource_index,
                path: rule.path.clone(),
            }));
            warnings
        },
        references,
        secret_grants: crate::references::secret_grant_errors(document),
        secret_findings,
        link_cycles,
        shadowed_rules,
        pending_rule_ids: if unresolved_extractors {
            &["CHK-6013"]
        } else {
            &[]
        },
    }
}

/// Re-evaluate path/url matcher support using a supplied default/host table.
/// An explicitly empty table means no path/url extractors are available.
pub fn partial_report_with_extractors(
    document: &Value,
    host_tools: &BTreeSet<String>,
    classes: &ToolClasses,
    extractors: &Extractors,
) -> PartialReport {
    let mut report = partial_report(document, host_tools, classes);
    report.warnings.extend(
        extractor_warnings(document, classes, extractors)
            .into_iter()
            .filter(|issue| !issue.path.ends_with(".argv")),
    );
    // Both kinds now have explicit support evidence. Unsupported inputs are
    // warnings, not unexecuted checks. This is only stage-6 evidence, not host
    // probe success or permission to publish/run a configuration.
    report.pending_rule_ids = &[];
    report
}

#[test]
fn extractor_gate_only_waits_for_applicable_unknown_matchers() {
    use serde_json::json;
    let classes = ToolClasses::default();
    let tools = BTreeSet::from(["Bash".into(), "Custom".into(), "Read".into()]);
    let mut document = json!({"resources":[
        {"kind":"Project","name":"demo","spec":{}},
        {"kind":"Connector","name":"private","spec":{"tools":[{"name":"run"}]}},
        {"kind":"Policy","name":"rules","spec":{"rules":[
            {"id":"shell","tool":"Bash","match":{"argv":["echo"]}},
            {"id":"connector","tool":"private.run","match":{"not":{"argv":["echo"]}}},
            {"id":"custom","tool":"Custom","match":{"argv":["echo"]}},
            {"id":"literal","tool":"Read","match":{"arg":{"pointer":"/data","equals":{"path":"literal","url":"literal"}}}}
        ]}}
    ]});
    let report = partial_report(&document, &tools, &classes);
    assert!(report.pending_rule_ids.is_empty());
    let warnings: Vec<_> = report
        .warnings
        .iter()
        .filter(|issue| issue.code == "PLG-6013")
        .collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].path, "spec.rules[2].match.argv");

    for owner in [0, 2] {
        for matcher in [
            json!({"path":{"within":"workcell"}}),
            json!({"url":{"host":{"equals":"example.com"}}}),
        ] {
            let mut nested = document.clone();
            let rules =
                json!([{"id":"nested","tool":"Read","match":{"not":{"any":[{"all":[matcher]}]}}}]);
            if owner == 0 {
                nested["resources"][owner]["spec"]["limits"] = json!({"deny_rules":rules});
            } else {
                nested["resources"][owner]["spec"]["rules"] = rules;
            }
            let report = partial_report(&nested, &tools, &classes);
            assert_eq!(report.pending_rule_ids, &["CHK-6013"]);
            assert!(!report.warnings.iter().any(|issue| issue.code == "PLG-6013"
                && (issue.path.ends_with(".path") || issue.path.ends_with(".url"))));
            let resolved =
                partial_report_with_extractors(&nested, &tools, &classes, &Extractors::default());
            assert!(resolved.pending_rule_ids.is_empty());
            assert!(
                resolved
                    .warnings
                    .iter()
                    .any(|issue| issue.resource_index == owner
                        && issue.code == "PLG-6013"
                        && issue.path.contains(".not.any[0].all[0]."))
            );
        }
    }
    document["resources"][2]["spec"]["rules"] = json!([]);
    assert!(
        partial_report(&document, &tools, &classes)
            .pending_rule_ids
            .is_empty()
    );
}

#[test]
fn supplied_extractor_table_finishes_static_check_without_assuming_support() {
    use serde_json::json;
    let document = json!({"resources":[{"kind":"Policy","name":"read","spec":{"rules":[
        {"id":"read","tool":"Read","match":{"all":[{"path":{"within":"workcell"}},{"url":{"host":{"equals":"example.com"}}}]}}
    ]}}]});
    let classes = ToolClasses::default();
    let tools = BTreeSet::from(["Read".into()]);
    let count = |report: &PartialReport| {
        report
            .warnings
            .iter()
            .filter(|issue| issue.code == "PLG-6013")
            .count()
    };
    let unresolved = partial_report(&document, &tools, &classes);
    assert_eq!(count(&unresolved), 0);
    assert_eq!(unresolved.pending_rule_ids, &["CHK-6013"]);
    let unsupported =
        partial_report_with_extractors(&document, &tools, &classes, &Extractors::default());
    assert_eq!(count(&unsupported), 2);
    assert!(unsupported.pending_rule_ids.is_empty());
    let supported = partial_report_with_extractors(
        &document,
        &tools,
        &classes,
        &Extractors {
            path_tools: tools.clone(),
            url_tools: tools.clone(),
        },
    );
    assert_eq!(count(&supported), 0);
    assert!(supported.pending_rule_ids.is_empty());
}

pub fn broad_shell_warnings(document: &Value, classes: &ToolClasses) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    for (index, resource) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Policy")
    {
        if let Some(rules) = resource["spec"]["rules"].as_array() {
            for (i, rule) in rules.iter().enumerate() {
                if rule["decide"] == "allow"
                    && rule["tool"]
                        .as_str()
                        .is_some_and(|t| classes.shell.contains(t))
                    && rule
                        .get("match")
                        .is_none_or(|condition| broad_argv(condition, true))
                {
                    warnings.push(Issue {
                        code: "PLG-6004",
                        resource_index: index,
                        path: format!("spec.rules[{i}]"),
                    });
                }
            }
        }
    }
    warnings
}

pub fn unused_resource_warnings(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut used = BTreeSet::new();
    for resource in resources {
        let spec = &resource["spec"];
        match resource["kind"].as_str() {
            Some("Blueprint") => {
                for (field, kind) in [
                    ("check", "Check"),
                    ("budget", "Budget"),
                    ("egress", "Egress"),
                    ("knowledge", "Knowledge"),
                    ("cache", "Cache"),
                ] {
                    if let Some(name) = spec[field].as_str() {
                        used.insert((kind, name));
                    }
                }
                for (field, kind) in [("policy", "Policy"), ("shield", "Shield")] {
                    if let Some(names) = spec[field].as_array() {
                        for name in names.iter().filter_map(Value::as_str) {
                            used.insert((kind, name));
                        }
                    }
                }
                if let Some(tools) = spec["tools"].as_array() {
                    for tool in tools.iter().filter_map(Value::as_str) {
                        if let Some((name, _)) = tool.split_once('.') {
                            used.insert(("Connector", name));
                        }
                    }
                }
                if let Some(secrets) = spec["secrets"].as_object() {
                    for name in secrets.keys() {
                        used.insert(("Connector", name.as_str()));
                    }
                }
            }
            Some("Policy" | "Check") => {
                if let Some(names) = spec["extensions"].as_array() {
                    for name in names.iter().filter_map(Value::as_str) {
                        used.insert(("Extension", name));
                    }
                }
            }
            Some("Connector") => {
                if let Some(name) = spec["server"]["extension"].as_str() {
                    used.insert(("Extension", name));
                }
            }
            Some("Project") => {
                if let Some(backends) = spec["backends"].as_object() {
                    for backend in backends.values() {
                        if let Some(name) = backend["extension"].as_str() {
                            used.insert(("Extension", name));
                        }
                    }
                }
            }
            _ => (),
        }
    }
    resources
        .iter()
        .enumerate()
        .filter_map(|(index, r)| {
            let kind = r["kind"].as_str()?;
            let name = r["name"].as_str()?;
            if [
                "Policy",
                "Shield",
                "Check",
                "Budget",
                "Egress",
                "Knowledge",
                "Cache",
                "Connector",
                "Extension",
            ]
            .contains(&kind)
                && !used.contains(&(kind, name))
            {
                Some(Issue {
                    code: "PLG-6009",
                    resource_index: index,
                    path: "name".into(),
                })
            } else {
                None
            }
        })
        .collect()
}

fn broad_argv(condition: &Value, positive: bool) -> bool {
    if positive
        && condition["argv"].as_array().is_some_and(|tokens| {
            !tokens.is_empty()
                && tokens
                    .iter()
                    .all(|t| matches!(t.as_str(), Some("*" | "**")))
        })
    {
        return true;
    }
    if let Some(inner) = condition.get("not") {
        // Annex B defines positive as not inside any `not`, not Boolean
        // polarity. A second negation does not restore positive position.
        return broad_argv(inner, false);
    }
    ["all", "any"].iter().any(|key| {
        condition[*key]
            .as_array()
            .is_some_and(|children| children.iter().any(|c| broad_argv(c, positive)))
    })
}

/// RS-BLUEPRINT-39 requires both a read-only fence and no write-class tool.
pub fn cache_readonly_errors(document: &Value, classes: &ToolClasses) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    resources
        .iter()
        .enumerate()
        .filter_map(|(index, resource)| {
            let spec = &resource["spec"];
            if resource["kind"] != "Blueprint" || spec.get("cache").is_none() {
                return None;
            }
            let has_write = spec["tools"].as_array().is_some_and(|tools| {
                tools
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|tool| classes.write.contains(tool))
            });
            if spec["fence"]["fs"] != "read_only" || has_write {
                Some(Issue {
                    code: "PLG-6020",
                    resource_index: index,
                    path: "spec.cache".into(),
                })
            } else {
                None
            }
        })
        .collect()
}

/// CHK-6014 and CHK-6021 are warnings, not unconditional validation errors.
pub fn execution_warnings(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    for (index, resource) in resources.iter().enumerate() {
        let spec = &resource["spec"];
        if resource["kind"] == "Extension" && spec.get("code_sha256").is_none() {
            warnings.push(Issue {
                code: "PLG-6021",
                resource_index: index,
                path: "spec.code_sha256".into(),
            });
        }
        if resource["kind"] == "Connector" {
            if let Some(tools) = spec["tools"].as_array() {
                for tool in tools.iter().filter(|t| t["write"] == true) {
                    for key in ["idempotency", "status"] {
                        if tool.get(key).is_none() {
                            warnings.push(Issue {
                                code: "PLG-6014",
                                resource_index: index,
                                path: format!(
                                    "spec.tools[{}].{key}",
                                    tool["name"].as_str().unwrap_or("")
                                ),
                            });
                        }
                    }
                }
            }
        }
    }
    warnings
}

/// Validate instance values against an already-normalized Brief template.
pub fn brief_value_errors(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (index, instance) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Brief")
    {
        let Some(from) = instance["spec"]["from"].as_str() else {
            continue;
        };
        let Some(template) = resources.iter().find(|r| {
            r["kind"] == "Brief" && r["name"] == from && r["spec"].get("template").is_some()
        }) else {
            continue;
        };
        let template = &template["spec"];
        let Some(values) = instance["spec"]["values"].as_object() else {
            continue;
        };
        if let Some(required) = template["required"].as_array() {
            for name in required.iter().filter_map(Value::as_str) {
                if !values.contains_key(name) {
                    errors.push(Issue {
                        code: "PLG-3105",
                        resource_index: index,
                        path: format!("spec.values.{name}"),
                    });
                }
            }
        }
        for (name, value) in values {
            let declared = ["required", "optional"].iter().any(|key| {
                template[*key]
                    .as_array()
                    .is_some_and(|names| names.iter().any(|v| v == name))
            });
            if !declared {
                continue;
            } // CHK-6017 supplies the undeclared diagnostic.
            let expected = template["types"][name].as_str().unwrap_or("string");
            let valid = match expected {
                "string" => value.is_string(),
                "integer" => value.as_i64().is_some_and(|n| {
                    (-crate::canonical::MAX_SAFE_INTEGER..=crate::canonical::MAX_SAFE_INTEGER)
                        .contains(&n)
                }),
                "boolean" => value.is_boolean(),
                "list" => value.is_array(),
                _ => false,
            };
            if !valid {
                errors.push(Issue {
                    code: "PLG-3106",
                    resource_index: index,
                    path: format!("spec.values.{name}"),
                });
            } else if expected == "list" {
                for (i, item) in value.as_array().unwrap().iter().enumerate() {
                    if !item.is_string() {
                        errors.push(Issue {
                            code: "PLG-3106",
                            resource_index: index,
                            path: format!("spec.values.{name}[{i}]"),
                        });
                    }
                }
            }
        }
    }
    errors
}

/// CHK-6017 declaration checks over normalized Brief templates and instances.
pub fn brief_variable_errors(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (index, resource) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Brief")
    {
        let spec = &resource["spec"];
        let (template, used, is_instance) = if let Some(source) = spec["template"].as_str() {
            let Ok(used) = crate::schema::brief_variables(source) else {
                continue;
            };
            (spec, used, false)
        } else if let Some(from) = spec["from"].as_str() {
            let Some(template) = resources.iter().find(|r| {
                r["kind"] == "Brief" && r["name"] == from && r["spec"].get("template").is_some()
            }) else {
                continue;
            };
            let used = spec["values"]
                .as_object()
                .into_iter()
                .flat_map(|o| o.keys().cloned())
                .collect();
            (&template["spec"], used, true)
        } else {
            continue;
        };
        let declared: BTreeSet<_> = ["required", "optional"]
            .iter()
            .flat_map(|key| {
                template[*key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
            })
            .collect();
        for name in used {
            if !declared.contains(name.as_str()) {
                errors.push(Issue {
                    code: "PLG-6017",
                    resource_index: index,
                    path: if is_instance {
                        format!("spec.values.{name}")
                    } else {
                        "spec.template".into()
                    },
                });
            }
        }
    }
    errors
}

/// CHK-6019 runs after default filling, using exact integer milliseconds.
pub fn lease_errors(document: &Value) -> Vec<Issue> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Operations")
        .filter_map(|(index, resource)| {
            let dispatch = &resource["spec"]["dispatch"];
            let lease = dispatch["lease"]
                .as_str()?
                .parse::<plugness_types::Duration>()
                .ok()?
                .as_millis();
            let heartbeat = dispatch["heartbeat"]
                .as_str()?
                .parse::<plugness_types::Duration>()
                .ok()?
                .as_millis();
            if heartbeat
                .checked_mul(3)
                .is_none_or(|minimum| lease < minimum)
            {
                Some(Issue {
                    code: "PLG-6019",
                    resource_index: index,
                    path: "spec.dispatch.lease".into(),
                })
            } else {
                None
            }
        })
        .collect()
}

/// CHK-6018 includes URL-style legacy IPv4 spellings and zoned IPv6 text.
pub fn is_ip_literal(value: &str) -> bool {
    let ipv6 = if let Some(rest) = value.strip_prefix('[') {
        let Some((inside, suffix)) = rest.split_once(']') else {
            return false;
        };
        if !suffix.is_empty()
            && !suffix
                .strip_prefix(':')
                .is_some_and(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
        {
            return false;
        }
        inside
    } else {
        value
    };
    let address = ipv6.split_once('%').map_or(ipv6, |(address, _)| address);
    if address.parse::<std::net::Ipv6Addr>().is_ok() {
        return true;
    }
    if value.contains(['/', '@', ':', '?', '#', '%']) || value.chars().any(char::is_whitespace) {
        return false;
    }
    url::Host::parse(value).is_ok_and(|host| matches!(host, url::Host::Ipv4(_)))
}

/// Compare normalized project-relative domain roots on segment boundaries.
/// Filesystem aliases/symlinks require the later caller-supplied path checks.
pub fn domain_overlap_errors(document: &Value) -> Vec<Issue> {
    let mut errors = Vec::new();
    let Some(resources) = document["resources"].as_array() else {
        return errors;
    };
    for (index, resource) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Project")
    {
        let Some(domains) = resource["spec"]["domains"].as_array() else {
            continue;
        };
        for (i, left) in domains.iter().enumerate() {
            let Some(left_paths) = left["paths"].as_array() else {
                continue;
            };
            for right in domains.iter().skip(i + 1) {
                let Some(right_paths) = right["paths"].as_array() else {
                    continue;
                };
                for a in left_paths.iter().filter_map(Value::as_str) {
                    for b in right_paths.iter().filter_map(Value::as_str) {
                        if contains_path(a, b) || contains_path(b, a) {
                            let id = right["id"].as_str().unwrap_or("");
                            let path = crate::key_path::render(&[
                                crate::key_path::Segment::Key("spec".into()),
                                crate::key_path::Segment::Key("domains".into()),
                                crate::key_path::Segment::Selector(id.into()),
                                crate::key_path::Segment::Key("paths".into()),
                                crate::key_path::Segment::Selector(b.into()),
                            ])
                            .expect("validated domain paths");
                            let issue = Issue {
                                code: "PLG-6011",
                                resource_index: index,
                                path,
                            };
                            if !errors.contains(&issue) {
                                errors.push(issue);
                            }
                        }
                    }
                }
            }
        }
    }
    errors
}

fn contains_path(parent: &str, child: &str) -> bool {
    parent == "."
        || parent == child
        || child
            .strip_prefix(parent)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

#[derive(Debug)]
pub struct ToolClasses {
    pub write: BTreeSet<String>,
    pub shell: BTreeSet<String>,
}
impl Default for ToolClasses {
    fn default() -> Self {
        Self {
            write: plugness_types::parameters::defaults::WRITE_TOOLS
                .iter()
                .map(|tool| (*tool).to_owned())
                .collect(),
            shell: plugness_types::parameters::defaults::SHELL_TOOLS
                .iter()
                .map(|tool| (*tool).to_owned())
                .collect(),
        }
    }
}

/// RS-PARAM-36/37 baseline classes may be extended by a host manifest.
pub fn blueprint_fence_errors(document: &Value, classes: &ToolClasses) -> Vec<Issue> {
    let mut errors = Vec::new();
    let Some(resources) = document["resources"].as_array() else {
        return errors;
    };
    for (index, resource) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
    {
        let spec = &resource["spec"];
        if let Some(tools) = spec["tools"].as_array() {
            for tool in tools.iter().filter_map(Value::as_str) {
                let path = || {
                    crate::key_path::render(&[
                        crate::key_path::Segment::Key("spec".into()),
                        crate::key_path::Segment::Key("tools".into()),
                        crate::key_path::Segment::Selector(tool.into()),
                    ])
                    .expect("validated tool")
                };
                if spec["fence"]["fs"] == "read_only" && classes.write.contains(tool) {
                    errors.push(Issue {
                        code: "PLG-6001",
                        resource_index: index,
                        path: path(),
                    });
                }
                if spec["fence"]["shell"] == "off" && classes.shell.contains(tool) {
                    errors.push(Issue {
                        code: "PLG-6012",
                        resource_index: index,
                        path: path(),
                    });
                }
            }
        }
        if (spec["web"] == "on" || spec["fence"]["net"] == "egress") && spec.get("egress").is_none()
        {
            errors.push(Issue {
                code: "PLG-6010",
                resource_index: index,
                path: "spec.egress".into(),
            });
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unused_resources_follow_named_edges_not_reachability() {
        let input = json!({"resources":[
            {"kind":"Blueprint","name":"b","spec":{"policy":["p"],"secrets":{"db":[]}}},
            {"kind":"Policy","name":"p","spec":{}},
            {"kind":"Policy","name":"unused","spec":{"extensions":["rule"]}},
            {"kind":"Extension","name":"rule","spec":{}},
            {"kind":"Connector","name":"db","spec":{}},
            {"kind":"Routes","name":"r","spec":{}},
            {"kind":"Cache","name":"p","spec":{}}
        ]});
        let warnings = unused_resource_warnings(&input);
        assert_eq!(
            warnings
                .iter()
                .map(|w| w.resource_index)
                .collect::<Vec<_>>(),
            [2, 6]
        );
    }

    #[test]
    fn normalized_shield_sets_and_nested_negation_preserve_warning_meaning() {
        let input = json!({"irVersion":plugness_types::IR_VERSION,
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
        "resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[],"policy":["commands"],"shield":["second","first"]}},
            {"kind":"Shield","name":"first","spec":{}},
            {"kind":"Shield","name":"second","spec":{}},
            {"kind":"Shield","name":"orphan","spec":{}},
            {"kind":"Policy","name":"commands","spec":{"rules":[
                {"id":"negated","tool":"Bash","decide":"allow","match":{"not":{"any":[{"not":{"argv":["**"]}}]}}},
                {"id":"positive","tool":"Bash","decide":"allow","match":{"any":[{"not":{"not":{"argv":["**"]}}},{"argv":["**"]}]}}
            ]}}
        ]});
        let result = crate::validation::inspect(
            &serde_json::to_vec(&input).unwrap(),
            Some(&"config.json".parse().unwrap()),
            &BTreeSet::from(["Bash".into()]),
            &ToolClasses::default(),
        )
        .unwrap();
        let crate::validation::Outcome::Incomplete { normalized, report } = result else {
            panic!("only warnings expected: {result:?}");
        };
        let unused: Vec<_> = report
            .warnings
            .iter()
            .filter(|issue| issue.code == "PLG-6009")
            .map(|issue| {
                normalized.value["resources"][issue.resource_index]["name"]
                    .as_str()
                    .unwrap()
            })
            .collect();
        assert_eq!(unused, vec!["orphan"]);
        let broad: Vec<_> = report
            .warnings
            .iter()
            .filter(|issue| issue.code == "PLG-6004")
            .collect();
        assert_eq!(broad.len(), 1);
        assert_eq!(broad[0].path, "spec.rules[1]");
        let diagnostics =
            crate::diagnostic_semantic::convert(&normalized.value, report.warnings.iter(), "ir")
                .unwrap();
        assert!(diagnostics.pending.is_empty());
        assert_eq!(
            diagnostics
                .diagnostics
                .iter()
                .filter(|item| item.code == "PLG-6009")
                .count(),
            1
        );
        let broad = diagnostics
            .diagnostics
            .iter()
            .find(|item| item.code == "PLG-6004")
            .unwrap();
        assert!(broad.message.contains("positive"));
        assert!(broad.origin.is_some());
    }

    #[test]
    fn handles_are_unique_and_scoped_to_blueprint_domains() {
        let mut input = json!({"resources":[
            {"kind":"Blueprint","name":"a","spec":{"handle":"worker@main","domains":["main"]}},
            {"kind":"Blueprint","name":"b","spec":{"handle":"worker@main","domains":["main"]}},
            {"kind":"Blueprint","name":"c","spec":{"handle":"other@foreign","domains":["main"]}},
            {"kind":"Blueprint","name":"d","spec":{"domains":["main"]}}
        ]});
        let errors = handle_errors(&input);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].resource_index, 1);
        assert_eq!(errors[1].resource_index, 2);
        input["resources"][1]["spec"]["handle"] = json!("second@main");
        input["resources"][2]["spec"]["domains"] = json!(["main", "foreign"]);
        assert!(handle_errors(&input).is_empty());
    }

    #[test]
    fn budget_prices_must_cover_the_selected_class_model_exactly() {
        let mut input = json!({"resources":[
            {"kind":"Project","name":"p","spec":{"classes":{"standard":{"model":"model.v2"}}}},
            {"kind":"Budget","name":"budget","spec":{"pricing":{"models":{"model.v1":{}}}}},
            {"kind":"Blueprint","name":"worker","spec":{"class":"standard","budget":"budget"}}
        ]});
        let errors = budget_model_errors(&input);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, "PLG-6016");
        assert_eq!(errors[0].resource_index, 2);
        input["resources"][1]["spec"]["pricing"]["models"]["model.v2"] = json!({});
        assert!(budget_model_errors(&input).is_empty());
        input["resources"][2]["spec"]["budget"] = json!("missing");
        assert!(budget_model_errors(&input).is_empty()); // Reference stage owns this error.
    }

    #[test]
    fn link_cycles_report_once_per_component_including_self_loops() {
        let graph = [
            ("a", vec!["b"]),
            ("b", vec!["a", "c"]),
            ("c", vec!["c"]),
            ("d", vec!["a"]),
            ("e", vec![]),
        ];
        let resources: Vec<_> = graph.into_iter().map(|(name,links)| json!({"kind":"Blueprint","name":name,"spec":{"links":{"allow":links.into_iter().map(|to| json!({"to":to})).collect::<Vec<_>>()}}})).collect();
        let mut input = json!({"resources":resources});
        let errors = link_cycle_errors(&input);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].resource_index, 0);
        assert_eq!(errors[1].resource_index, 2);
        input["resources"][1]["spec"]["links"]["allow"] = json!([]);
        input["resources"][2]["spec"]["links"]["allow"] = json!([]);
        assert!(link_cycle_errors(&input).is_empty());
    }

    #[test]
    fn blueprint_requirement_levels_cannot_weaken_project_requirements() {
        for (requested, count) in [("L0", 1), ("L1", 1), ("L2", 0), ("L3", 0)] {
            let input = json!({"resources":[{"kind":"Project","name":"p","spec":{"requires":{"egress":"L2"}}},{"kind":"Blueprint","name":"b","spec":{"requires":{"egress":requested,"fence":"L0"}}}]});
            let errors = requirement_level_errors(&input);
            assert_eq!(errors.len(), count);
            if count > 0 {
                assert_eq!(errors[0].path, "spec.requires.egress");
            }
        }
    }

    #[test]
    fn broad_shell_warning_tracks_positive_position_and_literal_any_tokens() {
        for (condition, expected) in [
            (json!({"argv":["*","**"]}), true),
            (json!({"not":{"argv":["**"]}}), false),
            (json!({"not":{"not":{"argv":["**"]}}}), false),
            (
                json!({"not":{"any":[{"not":{"argv":["**"]}},{"argv":["*"]}]}}),
                false,
            ),
            (
                json!({"any":[{"not":{"not":{"argv":["**"]}}},{"argv":["**"]}]}),
                true,
            ),
            (
                json!({"all":[{"argv":["git","status"]},{"argv":["**"]}]}),
                true,
            ),
            (json!({"argv":[{"any":["*"]}]}), false),
        ] {
            let input = json!({"resources":[{"kind":"Policy","name":"p","spec":{"rules":[{"id":"r","tool":"Bash","decide":"allow","match":condition}]}}]});
            assert_eq!(
                !broad_shell_warnings(&input, &ToolClasses::default()).is_empty(),
                expected
            );
        }
    }

    #[test]
    fn cache_requires_both_readonly_fence_and_no_write_tools() {
        let classes = ToolClasses::default();
        for (fs, tool, expected) in [
            ("read_only", "Read", false),
            ("read_only", "Write", true),
            ("workcell", "Read", true),
            ("workcell", "Write", true),
        ] {
            let input = json!({"resources":[{"kind":"Blueprint","name":"reader","spec":{"cache":"results","fence":{"fs":fs},"tools":[tool]}}]});
            assert_eq!(
                !cache_readonly_errors(&input, &classes).is_empty(),
                expected
            );
        }
        let input = json!({"resources":[{"kind":"Blueprint","name":"worker","spec":{"fence":{"fs":"workcell"},"tools":["Write"]}}]});
        assert!(cache_readonly_errors(&input, &classes).is_empty());
    }

    #[test]
    fn missing_pins_and_write_reconciliation_are_warnings() {
        let mut input = json!({"resources":[{"kind":"Extension","name":"x","spec":{}},{"kind":"Connector","name":"db","spec":{"tools":[{"name":"read","write":false},{"name":"write","write":true}]}}]});
        let report = partial_report(&input, &BTreeSet::new(), &ToolClasses::default());
        assert!(report.issues.is_empty());
        assert_eq!(
            report
                .warnings
                .iter()
                .filter(|w| matches!(w.code, "PLG-6014" | "PLG-6021"))
                .count(),
            3
        );
        input["resources"][0]["spec"]["code_sha256"] = json!("a".repeat(64));
        input["resources"][1]["spec"]["tools"][1]["idempotency"] = json!({"key":"id"});
        input["resources"][1]["spec"]["tools"][1]["status"] = json!({"query":"SELECT 1"});
        assert!(execution_warnings(&input).is_empty());
    }

    #[test]
    fn partial_report_collects_independent_failures_without_claiming_acceptance() {
        let input = json!({"resources":[
            {"kind":"Project","name":"p","spec":{"domains":[{"id":"main","paths":["."]}],"classes":{"standard":{}}}},
            {"kind":"Blueprint","name":"worker","spec":{"class":"missing","tools":["Write"],"policy":["missing"],"fence":{"fs":"read_only","shell":"off"},"domains":["main"]}}
        ]});
        let report = partial_report(
            &input,
            &BTreeSet::from(["Write".into()]),
            &ToolClasses::default(),
        );
        assert!(report.issues.iter().any(|e| e.code == "PLG-6001"));
        assert_eq!(
            report
                .references
                .iter()
                .filter(|e| e.code == "PLG-4001")
                .count(),
            2
        );
        assert!(report.pending_rule_ids.is_empty());
    }

    #[test]
    fn brief_instance_requires_values_and_exact_declared_types() {
        let mut input = json!({"resources":[
            {"kind":"Brief","name":"tpl","spec":{"template":"{{goal}}","required":["goal","done"],"optional":["flag","attempts","note"],"types":{"done":"list","flag":"boolean","attempts":"integer"}}},
            {"kind":"Brief","name":"job","spec":{"from":"tpl","values":{"done":[true],"flag":"true","attempts":1.5,"note":5}}}
        ]});
        let errors = brief_value_errors(&input);
        assert_eq!(errors.len(), 5);
        assert!(
            errors
                .iter()
                .any(|e| e.code == "PLG-3105" && e.path == "spec.values.goal")
        );
        assert!(errors.iter().any(|e| e.path == "spec.values.done[0]"));
        input["resources"][1]["spec"]["values"] =
            json!({"goal":"Fix","done":["test"],"flag":true,"attempts":2});
        assert!(brief_value_errors(&input).is_empty());
    }

    #[test]
    fn brief_declarations_cover_block_variables_but_not_loop_binding() {
        let input = json!({"resources":[
            {"kind":"Brief","name":"tpl","spec":{"template":"{{goal}}{{#if extra}}{{#each done_criteria}}{{this}}{{/each}}{{/if}}","required":["goal","done_criteria"],"optional":[]}},
            {"kind":"Brief","name":"job","spec":{"from":"tpl","values":{"goal":"x","surprise":true}}}
        ]});
        let errors = brief_variable_errors(&input);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].path, "spec.template");
        assert_eq!(errors[1].path, "spec.values.surprise");
        assert!(errors.iter().all(|e| e.code == "PLG-6017"));
    }

    #[test]
    fn lease_ratio_checks_exact_boundary_after_default_filling() {
        for (lease, heartbeat, invalid) in [
            ("179999ms", "1m", true),
            ("180s", "1m", false),
            ("3ms", "1ms", false),
            ("2ms", "1ms", true),
        ] {
            let spec = crate::schema::normalize_spec(
                "Operations",
                "ops",
                &json!({"dispatch":{"lease":lease,"heartbeat":heartbeat}}),
                &json!({}),
            )
            .unwrap()
            .value;
            let errors = lease_errors(
                &json!({"resources":[{"kind":"Operations","name":"ops","spec":spec}]}),
            );
            assert_eq!(!errors.is_empty(), invalid, "{lease}/{heartbeat}");
        }
        let spec = crate::schema::normalize_spec("Operations", "ops", &json!({}), &json!({}))
            .unwrap()
            .value;
        assert!(
            lease_errors(&json!({"resources":[{"kind":"Operations","name":"ops","spec":spec}]}))
                .is_empty()
        );
    }

    // verifies: CHK-6018

    #[test]
    fn egress_ip_literals_get_specific_diagnostic_before_host_grammar() {
        for host in [
            "127.0.0.1",
            "2130706433",
            "017700000001",
            "0x7f000001",
            "::1",
            "[::1]",
            "fe80::1%eth0",
            "[::ffff:127.0.0.1]:443",
        ] {
            assert!(is_ip_literal(host), "{host}");
            let spec = json!({"allow":[host]});
            assert!(
                crate::schema::validate_spec("Egress", "net", &spec)
                    .unwrap()
                    .is_empty()
            );
            let errors =
                connector_and_ip_errors(&json!({"resources":[{"kind":"Egress","spec":spec}]}));
            assert!(errors.iter().any(|e| e.code == "PLG-6018"), "{host}");
            assert!(!errors.iter().any(|e| e.code == "PLG-3107"), "{host}");
        }
        for host in ["example.com", "*.example.com", "123.example.com"] {
            assert!(!is_ip_literal(host));
        }
    }

    // verifies: CHK-6011

    #[test]
    fn domain_roots_overlap_only_on_complete_path_segments() {
        let mut input = json!({"resources":[{"kind":"Project","name":"p","spec":{"domains":[{"id":"a","paths":["src"]},{"id":"b","paths":["src-old","docs"]}]}}]});
        assert!(domain_overlap_errors(&input).is_empty());
        for path in ["src", "src/nested", "."] {
            input["resources"][0]["spec"]["domains"][1]["paths"] = json!([path]);
            let errors = domain_overlap_errors(&input);
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].code, "PLG-6011");
        }
    }
    #[test]
    fn fence_conflicts_respect_manifest_extensions_and_egress_requirement() {
        let mut classes = ToolClasses::default();
        classes.write.insert("custom_write".into());
        let mut input = json!({"resources":[{"kind":"Blueprint","name":"b","spec":{"tools":["Read","Write","custom_write","Bash"],"fence":{"fs":"read_only","shell":"off","net":"egress"},"web":"on"}}]});
        let errors = blueprint_fence_errors(&input, &classes);
        assert_eq!(errors.iter().filter(|e| e.code == "PLG-6001").count(), 2);
        assert_eq!(errors.iter().filter(|e| e.code == "PLG-6012").count(), 1);
        assert_eq!(errors.iter().filter(|e| e.code == "PLG-6010").count(), 1);
        input["resources"][0]["spec"]["fence"] =
            json!({"fs":"workcell","shell":"on","net":"egress"});
        input["resources"][0]["spec"]["egress"] = json!("network");
        assert!(blueprint_fence_errors(&input, &classes).is_empty());
    }
}
