//! Pure Project ceiling checks over resolved values; never clamps configuration.
use serde_json::Value;

#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    pub code: &'static str,
    pub resource_index: usize,
    pub path: String,
    pub project_index: usize,
    pub limit_path: String,
}

pub fn budget_limits(document: &Value) -> Result<Vec<Violation>, &'static str> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let (project_index, project) = resources
        .iter()
        .enumerate()
        .find(|(_, r)| r["kind"] == "Project")
        .ok_or("Project missing")?;
    let mut errors = Vec::new();
    for field in ["session_usd", "task_usd", "domain_usd", "day_usd"] {
        let Some(limit) = project["spec"]["limits"]["budget"].get(field) else {
            continue;
        };
        let amount = |value: &Value| {
            value
                .as_str()
                .ok_or("USD amount must be a string")?
                .parse::<plugness_types::UsdAmount>()
                .map_err(|_| "invalid USD amount")
        };
        let limit = amount(limit)?;
        for (resource_index, resource) in resources.iter().enumerate() {
            let (code, path) = match resource["kind"].as_str() {
                Some("Budget") => match resource["spec"]["limits"].get(field) {
                    None => ("PLG-5102", format!("spec.limits.{field}")),
                    Some(value) if amount(value)? > limit => {
                        ("PLG-5101", format!("spec.limits.{field}"))
                    }
                    _ => continue,
                },
                Some("Blueprint") if resource["spec"].get("budget").is_none() => {
                    ("PLG-5102", "spec.budget".into())
                }
                _ => continue,
            };
            errors.push(Violation {
                code,
                resource_index,
                path,
                project_index,
                limit_path: format!("spec.limits.budget.{field}"),
            });
        }
    }
    Ok(errors)
}

/// Section 5.3 checks; schema validation/normalization must run first.
pub fn check(document: &Value) -> Result<Vec<Violation>, &'static str> {
    let mut errors = blueprint_authority(document);
    errors.extend(network_and_numeric(document));
    errors.extend(budget_limits(document)?);
    Ok(errors)
}

#[test]
fn budgets_compare_exact_micros_and_report_unset_bounds() {
    let document = serde_json::json!({"resources":[
        {"kind":"Project","spec":{"limits":{"budget":{"session_usd":"1.000001","day_usd":"999999999999999999999999"}}}},
        {"kind":"Budget","spec":{"limits":{"session_usd":"1.000002","day_usd":"999999999999999999999998.999999"}}},
        {"kind":"Budget","spec":{"limits":{"session_usd":"1.000001"}}},
        {"kind":"Blueprint","spec":{}},
        {"kind":"Blueprint","spec":{"budget":"named"}}
    ]});
    let errors = budget_limits(&document).unwrap();
    assert_eq!(errors.len(), 4);
    assert_eq!(errors.iter().filter(|e| e.code == "PLG-5101").count(), 1);
    assert_eq!(errors.iter().filter(|e| e.code == "PLG-5102").count(), 3);
    assert!(errors.iter().all(|e| e.resource_index != 4));
}

pub fn host_pattern_covered(pattern: &str, limit: &str) -> bool {
    if pattern == limit {
        return true;
    }
    let Some(suffix) = limit.strip_prefix("*.") else {
        return false;
    };
    let host = pattern.strip_prefix("*.").unwrap_or(pattern);
    (pattern.starts_with("*.") && host == suffix)
        || host
            .strip_suffix(suffix)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

pub fn network_and_numeric(document: &Value) -> Vec<Violation> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let Some((project_index, project)) = resources
        .iter()
        .enumerate()
        .find(|(_, r)| r["kind"] == "Project")
    else {
        return Vec::new();
    };
    let limits = &project["spec"]["limits"];
    let mut errors = Vec::new();
    for (resource_index, resource) in resources.iter().enumerate() {
        let spec = &resource["spec"];
        let mut push = |path: String, limit: &str| {
            errors.push(Violation {
                code: "PLG-5101",
                resource_index,
                path,
                project_index,
                limit_path: format!("spec.limits.{limit}"),
            })
        };
        let level = |value: &Value| {
            value
                .as_str()
                .and_then(|s| s.parse::<plugness_types::Level>().ok())
        };
        match resource["kind"].as_str() {
            Some("Blueprint") => {
                if matches!((spec["links"]["max_depth"].as_u64(),limits["link_depth"].as_u64()),(Some(value),Some(limit)) if value > limit)
                {
                    push("spec.links.max_depth".into(), "link_depth");
                }
                for field in ["egress", "fence", "policy"] {
                    if matches!((level(&spec["requires"][field]),level(&limits["requires"][field])),(Some(value),Some(limit)) if value < limit)
                    {
                        push(
                            format!("spec.requires.{field}"),
                            &format!("requires.{field}"),
                        );
                    }
                }
            }
            Some("Egress") => {
                if matches!((spec["max_response_bytes"].as_u64(),limits["net"]["max_response_bytes"].as_u64()),(Some(value),Some(limit)) if value > limit)
                {
                    push("spec.max_response_bytes".into(), "net.max_response_bytes");
                }
                if matches!((level(&spec["requires"]),level(&limits["requires"]["egress"])),(Some(value),Some(limit)) if value < limit)
                {
                    push("spec.requires".into(), "requires.egress");
                }
                if let (Some(allowed), Some(hosts)) =
                    (limits["net"]["allow"].as_array(), spec["allow"].as_array())
                {
                    for host in hosts.iter().filter_map(Value::as_str) {
                        if !allowed
                            .iter()
                            .filter_map(Value::as_str)
                            .any(|limit| host_pattern_covered(host, limit))
                        {
                            use crate::key_path::Segment::{Key, Selector};
                            if let Ok(path) = crate::key_path::render(&[
                                Key("spec".into()),
                                Key("allow".into()),
                                Selector(host.into()),
                            ]) {
                                push(path, "net.allow");
                            }
                        }
                    }
                }
            }
            Some("Project") => {
                if let (Some(limit), Some(classes)) =
                    (limits["max_turns"].as_u64(), spec["classes"].as_object())
                {
                    for (name, class) in classes {
                        if class["max_turns"]
                            .as_u64()
                            .is_some_and(|value| value > limit)
                        {
                            use crate::key_path::Segment::Key;
                            if let Ok(path) = crate::key_path::render(&[
                                Key("spec".into()),
                                Key("classes".into()),
                                Key(name.clone()),
                                Key("max_turns".into()),
                            ]) {
                                push(path, "max_turns");
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    errors
}

#[test]
fn network_limits_use_suffix_boundaries_and_check_unreferenced_resources() {
    for (host, limit, covered) in [
        ("a.example.com", "*.example.com", true),
        ("*.a.example.com", "*.example.com", true),
        ("example.com", "*.example.com", false),
        ("badexample.com", "*.example.com", false),
        ("*.example.com", "a.example.com", false),
    ] {
        assert_eq!(host_pattern_covered(host, limit), covered);
    }
    let document = serde_json::json!({"resources":[
        {"kind":"Project","spec":{"limits":{"max_turns":10,"link_depth":2,"requires":{"egress":"L2"},"net":{"allow":["*.example.com"],"max_response_bytes":100}},"classes":{"fast":{"max_turns":11}}}},
        {"kind":"Egress","spec":{"allow":["example.com","a.example.com"],"max_response_bytes":101,"requires":"L1"}},
        {"kind":"Blueprint","spec":{"links":{"max_depth":3},"requires":{"egress":"L1"}}}
    ]});
    assert_eq!(network_and_numeric(&document).len(), 6);
}

pub fn blueprint_authority(document: &Value) -> Vec<Violation> {
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let Some((project_index, project)) = resources
        .iter()
        .enumerate()
        .find(|(_, r)| r["kind"] == "Project")
    else {
        return Vec::new();
    };
    let limits = &project["spec"]["limits"];
    let mut errors = Vec::new();
    for (resource_index, blueprint) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
    {
        let spec = &blueprint["spec"];
        let mut push = |path: String, limit: &str| {
            errors.push(Violation {
                code: "PLG-5101",
                resource_index,
                path,
                project_index,
                limit_path: format!("spec.limits.{limit}"),
            })
        };
        if let Some(allowed) = limits["tools"].as_array() {
            let mut check = |tools: &Value, prefix: Vec<crate::key_path::Segment>| {
                if let Some(tools) = tools.as_array() {
                    for tool in tools
                        .iter()
                        .filter(|tool| !allowed.contains(tool))
                        .filter_map(Value::as_str)
                    {
                        let mut path = prefix.clone();
                        path.push(crate::key_path::Segment::Selector(tool.into()));
                        if let Ok(path) = crate::key_path::render(&path) {
                            push(path, "tools");
                        }
                    }
                }
            };
            use crate::key_path::Segment::{Key, Selector};
            check(
                &spec["tools"],
                vec![Key("spec".into()), Key("tools".into())],
            );
            if let Some(delegates) = spec["delegate"].as_array() {
                for delegate in delegates {
                    if let Some(to) = delegate["to"].as_str() {
                        check(
                            &delegate["tools"],
                            vec![
                                Key("spec".into()),
                                Key("delegate".into()),
                                Selector(to.into()),
                                Key("tools".into()),
                            ],
                        );
                    }
                }
            }
        }
        let rank = |value: &Value| match value.as_str() {
            Some("read_only") => Some(0),
            Some("workcell") => Some(1),
            Some("paths") => Some(2),
            _ => None,
        };
        if matches!((rank(&spec["fence"]["fs"]),rank(&limits["fence"]["fs"])),(Some(actual),Some(max)) if actual > max)
        {
            push("spec.fence.fs".into(), "fence.fs");
        }
        if limits["fence"]["shell"] == "off" && spec["fence"]["shell"] == "on" {
            push("spec.fence.shell".into(), "fence.shell");
        }
        if limits["net"]["web"] == "off" && spec["web"] == "on" {
            push("spec.web".into(), "net.web");
        }
    }
    errors
}

// verifies: RS-PROJECT-35

#[test]
fn authority_limits_report_all_excesses_without_mutating_inputs() {
    let document = serde_json::json!({"resources":[
        {"kind":"Project","spec":{"limits":{"tools":["Read"],"fence":{"fs":"read_only","shell":"off"},"net":{"web":"off"}}}},
        {"kind":"Blueprint","spec":{"tools":["Read","Write"],"delegate":[{"to":"worker","tools":["Bash"]}],"fence":{"fs":"workcell","shell":"on"},"web":"on"}}
    ]});
    let original = document.clone();
    let errors = blueprint_authority(&document);
    assert_eq!(errors.len(), 5);
    assert_eq!(errors[1].path, "spec.delegate[worker].tools[Bash]");
    assert_eq!(errors[1].limit_path, "spec.limits.tools");
    assert_eq!(document, original);
    let mut unbounded = document;
    unbounded["resources"][0]["spec"]["limits"] = serde_json::json!({});
    assert!(blueprint_authority(&unbounded).is_empty());
}
