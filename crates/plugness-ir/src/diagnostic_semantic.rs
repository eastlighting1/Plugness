//! Catalog-backed adapters for semantic findings with reconstructible evidence.
//! Unsupported findings and missing context remain explicit pending references.
use crate::{diagnostic::Diagnostic, semantic::Issue};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default)]
pub struct Report<'a> {
    pub diagnostics: Vec<Diagnostic>,
    pub pending: Vec<&'a Issue>,
}

pub fn convert<'a>(
    document: &Value,
    issues: impl IntoIterator<Item = &'a Issue>,
    frontend: &str,
) -> Result<Report<'a>, String> {
    let mut result = Report::default();
    let mut templates = BTreeSet::new();
    for issue in issues {
        if issue.code == "PLG-6017" && issue.path == "spec.template" {
            if templates.contains(&issue.resource_index) {
                continue;
            }
            let template = document["resources"]
                .get(issue.resource_index)
                .filter(|resource| resource["kind"] == "Brief")
                .and_then(|resource| {
                    undeclared_template_names(&resource["spec"])
                        .filter(|names| !names.is_empty())
                        .map(|names| (resource, names))
                });
            if let Some((resource, names)) = template {
                let Some(brief) = resource["name"].as_str() else {
                    result.pending.push(issue);
                    continue;
                };
                for name in names {
                    result.diagnostics.push(
                        Diagnostic::from_catalog(
                            issue.code,
                            frontend,
                            &BTreeMap::from([("name", name.as_str()), ("brief", brief)]),
                        )?
                        .at_resource(resource, &issue.path),
                    );
                }
                templates.insert(issue.resource_index);
                continue;
            }
        }
        let resource = document["resources"].get(issue.resource_index);
        let Some((resource, arguments)) = resource.and_then(|resource| {
            arguments(document, resource, issue).map(|arguments| (resource, arguments))
        }) else {
            result.pending.push(issue);
            continue;
        };
        let arguments: BTreeMap<&str, &str> = arguments
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        // The catalog represents this two-way alternative using nested braces;
        // select its literal branch before interpolation.
        let diagnostic = if issue.code == "PLG-6015" {
            let mut diagnostic = Diagnostic::new(
                "PLG-6015",
                crate::diagnostic::Severity::Error,
                format!("handle \"{}\" {}", arguments["handle"], arguments["reason"]),
                frontend.into(),
            );
            diagnostic.hint = plugness_types::errors::lookup("PLG-6015")
                .and_then(|entry| entry.hint)
                .map(str::to_owned);
            diagnostic
        } else {
            Diagnostic::from_catalog(issue.code, frontend, &arguments)?
        }
        .at_resource(resource, &issue.path);
        result.diagnostics.push(diagnostic);
    }
    Ok(result)
}

fn undeclared_template_names(spec: &Value) -> Option<Vec<String>> {
    let used = crate::schema::brief_variables(spec["template"].as_str()?).ok()?;
    let declared: BTreeSet<_> = ["required", "optional"]
        .into_iter()
        .flat_map(|key| {
            spec[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
        })
        .collect();
    Some(
        used.into_iter()
            .filter(|name| !declared.contains(name.as_str()))
            .collect(),
    )
}

fn at<'a>(resource: &'a Value, path: &str) -> Option<&'a Value> {
    crate::schema::resource_schema(resource["kind"].as_str()?)?
        .value_at_path(&resource["spec"], path)
}
fn project(document: &Value) -> Option<&Value> {
    document["resources"]
        .as_array()?
        .iter()
        .find(|resource| resource["kind"] == "Project")
}

fn arguments(
    document: &Value,
    resource: &Value,
    issue: &Issue,
) -> Option<BTreeMap<&'static str, String>> {
    let kind = resource["kind"].as_str()?;
    let name = resource["name"].as_str()?;
    let spec = &resource["spec"];
    let mut args = BTreeMap::new();
    match issue.code {
        "PLG-6001" | "PLG-6012" if kind == "Blueprint" => {
            if (issue.code == "PLG-6001" && spec["fence"]["fs"] != "read_only")
                || (issue.code == "PLG-6012" && spec["fence"]["shell"] != "off")
            {
                return None;
            }
            args.insert("blueprint", name.into());
            args.insert("tool", at(resource, &issue.path)?.as_str()?.into());
        }
        "PLG-6004" if kind == "Policy" => {
            let rule = at(resource, &issue.path)?;
            if rule["decide"] != "allow" {
                return None;
            }
            args.insert("policy", name.into());
            args.insert("rule", rule["id"].as_str()?.into());
            args.insert("tool", rule["tool"].as_str()?.into());
        }
        "PLG-6008" if kind == "Blueprint" => {
            let key = issue.path.strip_prefix("spec.requires.")?;
            if !["egress", "fence", "policy"].contains(&key) {
                return None;
            }
            let blueprint = spec["requires"][key].as_str()?;
            let project = project(document)?["spec"]["requires"][key].as_str()?;
            if blueprint.parse::<plugness_types::Level>().ok()?
                >= project.parse::<plugness_types::Level>().ok()?
            {
                return None;
            }
            args.insert("blueprint", name.into());
            args.insert("k", key.into());
            args.insert("blueprintLevel", blueprint.into());
            args.insert("projectLevel", project.into());
        }
        "PLG-6009"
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
                && issue.path == "name" =>
        {
            args.insert("kind", kind.into());
            args.insert("name", name.into());
        }
        "PLG-6010" if kind == "Blueprint" && spec.get("egress").is_none() => {
            let reason = if spec["web"] == "on" {
                "web on"
            } else if spec["fence"]["net"] == "egress" {
                "fence.net egress"
            } else {
                return None;
            };
            args.insert("blueprint", name.into());
            args.insert("web on|fence.net egress", reason.into());
        }
        "PLG-6014" if kind == "Connector" => {
            let mut path = crate::key_path::parse(&issue.path).ok()?;
            let crate::key_path::Segment::Key(missing) = path.pop()? else {
                return None;
            };
            if !["idempotency", "status"].contains(&missing.as_str()) {
                return None;
            }
            let tool = at(resource, &crate::key_path::render(&path).ok()?)?;
            if tool["write"] != true || tool.get(&missing).is_some() {
                return None;
            }
            args.insert("connector", name.into());
            args.insert("tool", tool["name"].as_str()?.into());
            args.insert("idempotency|status", missing);
        }
        "PLG-6011" if kind == "Project" => {
            use crate::key_path::Segment::{Key, Selector};
            let path = crate::key_path::parse(&issue.path).ok()?;
            let [
                Key(root),
                Key(domains_key),
                Selector(right_id),
                Key(paths_key),
                Selector(right_path),
            ] = path.as_slice()
            else {
                return None;
            };
            if root != "spec" || domains_key != "domains" || paths_key != "paths" {
                return None;
            }
            let domains = spec["domains"].as_array()?;
            let right_index = domains
                .iter()
                .position(|domain| domain["id"] == *right_id)?;
            if !domains[right_index]["paths"]
                .as_array()?
                .iter()
                .any(|value| value == right_path)
            {
                return None;
            }
            let contains = |parent: &str, child: &str| {
                parent == "."
                    || parent == child
                    || child
                        .strip_prefix(parent)
                        .is_some_and(|tail| tail.starts_with('/'))
            };
            let (left, overlap) = domains[..right_index].iter().find_map(|left| {
                left["paths"]
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_str)
                    .find_map(|left_path| {
                        if contains(left_path, right_path) {
                            Some((left, right_path.as_str()))
                        } else if contains(right_path, left_path) {
                            Some((left, left_path))
                        } else {
                            None
                        }
                    })
            })?;
            args.insert("a", left["id"].as_str()?.into());
            args.insert("b", right_id.clone());
            args.insert("path", overlap.into());
        }
        "PLG-6015" if kind == "Blueprint" && issue.path == "spec.handle" => {
            let handle = spec["handle"].as_str()?;
            let (_, domain) = handle.split_once('@')?;
            let resources = document["resources"].as_array()?;
            let reason = if let Some(other) = resources
                .get(..issue.resource_index)?
                .iter()
                .find(|other| other["kind"] == "Blueprint" && other["spec"]["handle"] == handle)
            {
                format!("is used by \"{}\"", other["name"].as_str()?)
            } else if !spec["domains"]
                .as_array()?
                .iter()
                .any(|value| value == domain)
            {
                format!("names domain \"{domain}\" outside the Blueprint domains")
            } else {
                return None;
            };
            args.insert("handle", handle.into());
            args.insert("reason", reason);
        }
        "PLG-6017" if kind == "Brief" => {
            let variable = issue.path.strip_prefix("spec.values.")?;
            spec["values"].as_object()?.get(variable)?;
            let template = document["resources"].as_array()?.iter().find(|resource| {
                resource["kind"] == "Brief"
                    && resource["name"] == spec["from"]
                    && resource["spec"]["template"].is_string()
            })?;
            if ["required", "optional"].into_iter().any(|key| {
                template["spec"][key]
                    .as_array()
                    .is_some_and(|items| items.iter().any(|item| item == variable))
            }) {
                return None;
            }
            args.insert("name", variable.into());
            args.insert("brief", name.into());
        }
        "PLG-6023" if kind == "Blueprint" => {
            use crate::key_path::Segment::{Key, Selector};
            let path = crate::key_path::parse(&issue.path).ok()?;
            let [
                Key(root),
                Key(delegate),
                Selector(to),
                Key(tools),
                Selector(tool),
            ] = path.as_slice()
            else {
                return None;
            };
            if root != "spec"
                || delegate != "delegate"
                || tools != "tools"
                || at(resource, &issue.path)?.as_str()? != tool
            {
                return None;
            }
            let target = document["resources"]
                .as_array()?
                .iter()
                .find(|resource| resource["kind"] == "Blueprint" && resource["name"] == *to)?;
            if target["spec"]["tools"]
                .as_array()?
                .iter()
                .any(|value| value == tool)
            {
                return None;
            }
            args.insert("to", to.clone());
            args.insert("tool", tool.clone());
            args.insert("blueprint", name.into());
        }
        "PLG-6028" if kind == "Blueprint" => {
            if !crate::semantic::delegation_tool_errors(document).contains(issue) {
                return None;
            }
        }
        "PLG-6030" if kind == "Blueprint" => {
            if !crate::semantic::volatile_instruction_errors(document).contains(issue) {
                return None;
            }
        }
        "PLG-6029" if kind == "Watch" => {
            if !crate::semantic::alarm_window_warnings(document).contains(issue) {
                return None;
            }
        }
        "PLG-6016" if kind == "Blueprint" => {
            let budget = spec["budget"].as_str()?;
            let class = spec["class"].as_str()?;
            let model = project(document)?["spec"]["classes"][class]["model"].as_str()?;
            let target = document["resources"]
                .as_array()?
                .iter()
                .find(|r| r["kind"] == "Budget" && r["name"] == budget)?;
            if target["spec"]["pricing"]["models"].get(model).is_some() {
                return None;
            }
            args.insert("budget", budget.into());
            args.insert("class", class.into());
            args.insert("model", model.into());
        }
        "PLG-6018" if kind == "Egress" => {
            let value = at(resource, &issue.path)?.as_str()?;
            if !crate::semantic::is_ip_literal(value) {
                return None;
            }
            args.insert("value", value.into());
        }
        "PLG-6019" if kind == "Operations" => {
            let lease = spec["dispatch"]["lease"].as_str()?;
            let heartbeat = spec["dispatch"]["heartbeat"].as_str()?;
            let lease_ms = lease.parse::<plugness_types::Duration>().ok()?.as_millis();
            let heartbeat_ms = heartbeat
                .parse::<plugness_types::Duration>()
                .ok()?
                .as_millis();
            if heartbeat_ms
                .checked_mul(3)
                .is_some_and(|required| lease_ms >= required)
            {
                return None;
            }
            args.insert("lease", lease.into());
            args.insert("heartbeat", heartbeat.into());
        }
        "PLG-6020" if kind == "Blueprint" => {
            args.insert("blueprint", name.into());
            args.insert("cache", spec["cache"].as_str()?.into());
        }
        "PLG-6021" if kind == "Extension" && spec.get("code_sha256").is_none() => {
            args.insert("name", name.into());
        }
        "PLG-6022" if ["Operations", "Watch"].contains(&kind) => {
            let names: Option<Vec<_>> = document["resources"]
                .as_array()?
                .iter()
                .filter(|r| r["kind"] == kind)
                .map(|r| r["name"].as_str())
                .collect();
            let mut names = names?;
            if names.len() < 2 {
                return None;
            }
            names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            args.insert("Operations|Watch", kind.into());
            args.insert("names", names.join(", "));
        }
        "PLG-6024" if kind == "Knowledge" => {
            let mode = spec["search"]["mode"].as_str()?;
            if !["vector", "hybrid"].contains(&mode)
                || project(document)?["spec"]["backends"]["index"]
                    .get("extension")
                    .is_some()
            {
                return None;
            }
            args.insert("name", name.into());
            args.insert("mode", mode.into());
        }
        "PLG-6025" if kind == "Shield" && spec["input"].get("classifier").is_some() => {
            if project(document)?["spec"]["backends"]["classifier"]
                .get("extension")
                .is_some()
            {
                return None;
            }
            args.insert("name", name.into());
        }
        _ => return None,
    }
    Some(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn normalized_pipeline_renders_domain_handle_and_brief_findings() {
        let document = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default","paths":["src"]},{"id":"other","paths":["src/deep"]}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Blueprint","name":"first","spec":{"instructions":"Work","tools":[],"handle":"worker@default","domains":["default"],"shield":[]}},
            {"kind":"Blueprint","name":"second","spec":{"instructions":"Work","tools":[],"handle":"worker@default","domains":["default"],"shield":[]}},
            {"kind":"Brief","name":"template","spec":{"template":"{{undeclared}}{{another}}"}}
        ]});
        let outcome = crate::validation::inspect(
            &serde_json::to_vec(&document).unwrap(),
            Some(&"input.json".parse().unwrap()),
            &BTreeSet::new(),
            &crate::semantic::ToolClasses::default(),
        )
        .unwrap();
        let crate::validation::Outcome::SemanticErrors { normalized, report } = outcome else {
            panic!("semantic outcome expected: {outcome:?}");
        };
        let issues: Vec<_> = report
            .issues
            .iter()
            .filter(|issue| ["PLG-6011", "PLG-6015", "PLG-6017"].contains(&issue.code))
            .collect();
        let converted = convert(&normalized.value, issues, "ir").unwrap();
        assert!(converted.pending.is_empty());
        assert_eq!(converted.diagnostics.len(), 4);
        for diagnostic in converted.diagnostics {
            assert_eq!(diagnostic.to_json()["file"], "input.json");
        }
    }
    #[test]
    fn remaining_adapters_use_semantic_witnesses_and_do_not_repeat_template_names() {
        let document = json!({"resources":[
            {"kind":"Project","name":"p","spec":{"domains":[{"id":"a","paths":["src"]},{"id":"b","paths":["src/deep"]}]}},
            {"kind":"Blueprint","name":"first","spec":{"handle":"worker@a","domains":["a"],"tools":[]}},
            {"kind":"Blueprint","name":"second","spec":{"handle":"worker@a","domains":["a"],"tools":["Read"],"delegate":[{"to":"first","tools":["Read"]}]}},
            {"kind":"Blueprint","name":"third","spec":{"handle":"worker@b","domains":["a"],"tools":["plugness_delegate"]}},
            {"kind":"Brief","name":"template","spec":{"template":"{{first}}{{second}}","required":[],"optional":[]}},
            {"kind":"Brief","name":"instance","spec":{"from":"template","values":{"third":"v"}}},
            {"kind":"Watch","name":"watch","spec":{"alarms":[{"id":"short","window":"59s"}]}}
        ]});
        let mut issues = crate::semantic::domain_overlap_errors(&document);
        issues.extend(crate::semantic::handle_errors(&document));
        issues.extend(crate::semantic::brief_variable_errors(&document));
        issues.extend(crate::semantic::delegation_errors(&document));
        issues.extend(crate::semantic::delegation_tool_errors(&document));
        issues.extend(crate::semantic::alarm_window_warnings(&document));
        let report = convert(&document, &issues, "ir").unwrap();
        assert!(report.pending.is_empty(), "{:?}", report.pending);
        assert_eq!(report.diagnostics.len(), 9);
        let messages: Vec<_> = report
            .diagnostics
            .iter()
            .map(|item| item.message.as_str())
            .collect();
        for expected in [
            "domains \"a\" and \"b\" overlap at \"src/deep\"",
            "handle \"worker@a\" is used by \"first\"",
            "handle \"worker@b\" names domain \"b\" outside the Blueprint domains",
            "variable \"first\" is used in Brief \"template\" but not declared",
            "variable \"second\" is used in Brief \"template\" but not declared",
            "variable \"third\" is used in Brief \"instance\" but not declared",
            "delegate \"first\" in Blueprint \"second\" grants \"Read\", which \"first\" does not list",
        ] {
            assert_eq!(
                messages
                    .iter()
                    .filter(|message| **message == expected)
                    .count(),
                1,
                "{expected}"
            );
        }
        let mut valid = document.clone();
        valid["resources"][0]["spec"]["domains"][1]["paths"] = json!(["docs"]);
        valid["resources"][2]["spec"]["handle"] = json!("another@a");
        valid["resources"][3]["spec"]["domains"] = json!(["b"]);
        valid["resources"][3]["spec"]["tools"] = json!([]);
        valid["resources"][4]["spec"]["required"] = json!(["first", "second", "third"]);
        valid["resources"][1]["spec"]["tools"] = json!(["Read"]);
        valid["resources"][6]["spec"]["alarms"][0]["window"] = json!("60s");
        let report = convert(&valid, &issues, "ir").unwrap();
        assert!(report.diagnostics.is_empty());
        assert_eq!(report.pending.len(), issues.len());
    }
    #[test]
    fn adapters_preserve_actual_names_levels_and_selected_values() {
        let document = json!({"resources":[
            {"kind":"Project","name":"demo","spec":{"requires":{"egress":"L2"},"classes":{"standard":{"model":"unpriced"}}}},
            {"kind":"Blueprint","name":"worker","spec":{"tools":["Bash","Write"],"fence":{"fs":"read_only","shell":"off","net":"egress"},"requires":{"egress":"L1"},"class":"standard","cache":"cache-a","budget":"budget-a"},"origin":{"spec":{"layer":"project","source":"input.json","line":3,"column":2}}},
            {"kind":"Policy","name":"shell","spec":{"rules":[{"id":"all","tool":"Bash","decide":"allow"}]}},
            {"kind":"Egress","name":"network","spec":{"allow":["127.0.0.1"]}},
            {"kind":"Budget","name":"budget-a","spec":{"pricing":{"models":{}}}},
            {"kind":"Operations","name":"ops-a","spec":{"dispatch":{"lease":"2s","heartbeat":"1s"}}},
            {"kind":"Operations","name":"ops-b","spec":{}},
            {"kind":"Extension","name":"guard","spec":{}},
            {"kind":"Knowledge","name":"index-a","spec":{"search":{"mode":"vector"}}},
            {"kind":"Shield","name":"shield-a","spec":{"input":{"classifier":"c"}}},
            {"kind":"Connector","name":"db","spec":{"type":"sql","tools":[{"name":"insert","write":true}]}}
        ]});
        let cases = [
            (
                "PLG-6001",
                1,
                "spec.tools[Write]",
                "Blueprint \"worker\" has fence.fs read_only but lists write tool \"Write\"",
            ),
            (
                "PLG-6012",
                1,
                "spec.tools[Bash]",
                "Blueprint \"worker\" lists shell tool \"Bash\" but fence.shell is off",
            ),
            (
                "PLG-6004",
                2,
                "spec.rules[0]",
                "allow rule \"shell/all\" accepts any command of tool \"Bash\"",
            ),
            (
                "PLG-6008",
                1,
                "spec.requires.egress",
                "Blueprint \"worker\" requires egress L1, below the Project value L2",
            ),
            (
                "PLG-6009",
                2,
                "name",
                "Policy \"shell\" is defined but never referenced",
            ),
            (
                "PLG-6010",
                1,
                "spec.egress",
                "Blueprint \"worker\" has fence.net egress but no egress reference",
            ),
            (
                "PLG-6014",
                10,
                "spec.tools[insert].status",
                "write tool \"db.insert\" has no status declaration",
            ),
            (
                "PLG-6016",
                1,
                "spec.budget",
                "Budget \"budget-a\" has no price for model \"unpriced\" of class \"standard\"",
            ),
            (
                "PLG-6018",
                3,
                "spec.allow[127.0.0.1]",
                "egress allow entry \"127.0.0.1\" is an IP address",
            ),
            (
                "PLG-6019",
                5,
                "spec.dispatch.lease",
                "lease 2s is shorter than 3 x heartbeat 1s",
            ),
            (
                "PLG-6020",
                1,
                "spec.cache",
                "Blueprint \"worker\" uses cache \"cache-a\" but is not read-only",
            ),
            (
                "PLG-6021",
                7,
                "spec.code_sha256",
                "extension \"guard\" has no code_sha256; its code is not pinned",
            ),
            (
                "PLG-6022",
                5,
                "spec",
                "more than one Operations resource: ops-a, ops-b",
            ),
            (
                "PLG-6024",
                8,
                "spec.search.mode",
                "Knowledge \"index-a\" needs an index adapter for mode vector",
            ),
            (
                "PLG-6025",
                9,
                "spec.input.classifier",
                "Shield \"shield-a\" has a classifier but no classifier backend is declared",
            ),
        ];
        for (code, resource_index, path, message) in cases {
            let issue = Issue {
                code,
                resource_index,
                path: path.into(),
            };
            let converted = convert(&document, [&issue], "ir").unwrap();
            assert!(
                converted.pending.is_empty(),
                "{code}: {:?}",
                converted.pending
            );
            assert_eq!(converted.diagnostics[0].message, message);
            assert!(converted.diagnostics[0].hint.is_some());
            if resource_index == 1 {
                assert_eq!(converted.diagnostics[0].to_json()["line"], 3);
            }
        }
    }

    #[test]
    fn unsupported_codes_and_missing_evidence_remain_pending() {
        let document = json!({"resources":[{"kind":"Blueprint","name":"worker","spec":{}}]});
        let issues = [
            Issue {
                code: "PLG-6011",
                resource_index: 0,
                path: "spec.domains".into(),
            },
            Issue {
                code: "PLG-6001",
                resource_index: 0,
                path: "spec.tools[Write]".into(),
            },
            Issue {
                code: "PLG-6021",
                resource_index: 9,
                path: "spec.code_sha256".into(),
            },
        ];
        let report = convert(&document, &issues, "ir").unwrap();
        assert!(report.diagnostics.is_empty());
        assert_eq!(report.pending.len(), issues.len());
        assert!(std::ptr::eq(report.pending[0], &issues[0]));
    }

    #[test]
    fn normalized_pipeline_errors_and_warnings_keep_severity_and_provenance() {
        use crate::{diagnostic::Severity, semantic, validation};
        use std::collections::BTreeSet;
        let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}},"requires":{"egress":"L2"}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work carefully","tools":["Write","Bash"],"fence":{"fs":"read_only","shell":"off"},"web":"on","requires":{"egress":"L1"},"shield":[]}},
            {"kind":"Policy","name":"unused","spec":{"rules":[{"id":"all","tool":"Bash","decide":"allow"}]}}
        ]});
        let tools = BTreeSet::from(["Bash".into(), "Write".into()]);
        let outcome = validation::inspect(
            &serde_json::to_vec(&input).unwrap(),
            Some(&"input.json".parse().unwrap()),
            &tools,
            &semantic::ToolClasses::default(),
        )
        .unwrap();
        let validation::Outcome::SemanticErrors { normalized, report } = outcome else {
            panic!("semantic errors expected: {outcome:?}");
        };
        let converted = convert(
            &normalized.value,
            report.issues.iter().chain(&report.warnings),
            "ir",
        )
        .unwrap();
        assert!(converted.pending.is_empty(), "{:?}", converted.pending);
        let codes: BTreeSet<_> = converted.diagnostics.iter().map(|item| item.code).collect();
        assert_eq!(
            codes,
            BTreeSet::from([
                "PLG-6001", "PLG-6012", "PLG-6010", "PLG-6008", "PLG-6004", "PLG-6009"
            ])
        );
        for item in converted.diagnostics {
            let warning = ["PLG-6004", "PLG-6009"].contains(&item.code);
            assert_eq!(
                item.severity,
                if warning {
                    Severity::Warning
                } else {
                    Severity::Error
                }
            );
            // `name` findings have resource-level identity but no spec-origin.
            if item.code != "PLG-6009" {
                assert_eq!(item.to_json()["file"], "input.json");
            }
        }
    }
}
