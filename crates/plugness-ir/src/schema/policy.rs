use super::*;
use plugness_types::parameters::defaults;
use serde_json::json;

pub(super) fn rule() -> Schema {
    object(vec![
        required("id", scalar(Scalar::RuleId)),
        required("tool", scalar(Scalar::Tool)),
        field("match", Schema::new(Shape::Condition)),
        required("decide", enumeration(&["allow", "ask", "deny"])),
        field("reason", string(1, 512)),
    ])
}
pub(super) fn schema() -> Schema {
    object(vec![
        required(
            "rules",
            array(
                rule(),
                0,
                defaults::POLICY_MAX_RULES,
                Unique::Key("id"),
                false,
            )
            .live("tighten", "P1", Some("stricter")),
        ),
        field(
            "extensions",
            set(scalar(Scalar::Name), usize::MAX).default(json!([])),
        ),
    ])
}

pub(super) fn validate(value: &Value, path: &str, errors: &mut Vec<SchemaError>) {
    visit(value, path, 1, &mut 0, errors);
}
fn invalid(path: &str, errors: &mut Vec<SchemaError>) {
    errors.push(SchemaError::new("PLG-3107", path));
}
fn visit(
    value: &Value,
    path: &str,
    depth: usize,
    nodes: &mut usize,
    errors: &mut Vec<SchemaError>,
) {
    *nodes += 1;
    if depth > defaults::CONDITION_MAX_DEPTH || *nodes > defaults::CONDITION_MAX_NODES {
        invalid(path, errors);
        return;
    }
    let Some(object) = value.as_object().filter(|v| v.len() == 1) else {
        invalid(path, errors);
        return;
    };
    let (key, value) = object.iter().next().expect("one key");
    let next = format!("{path}.{key}");
    match key.as_str() {
        "all" | "any" => {
            let Some(values) = value.as_array().filter(|v| (1..=64).contains(&v.len())) else {
                invalid(&next, errors);
                return;
            };
            for (index, value) in values.iter().enumerate() {
                visit(value, &format!("{next}[{index}]"), depth + 1, nodes, errors);
                if *nodes > defaults::CONDITION_MAX_NODES {
                    break;
                }
            }
        }
        "not" => visit(value, &next, depth + 1, nodes, errors),
        "argv" => {
            let Some(values) = value
                .as_array()
                .filter(|v| (1..=defaults::ARGV_MAX_TOKENS).contains(&v.len()))
            else {
                invalid(&next, errors);
                return;
            };
            for (index, token) in values.iter().enumerate() {
                let valid = if let Some(token) = token.as_str() {
                    !token.contains('\0') && (token != "**" || index == values.len() - 1)
                } else {
                    token
                        .as_object()
                        .filter(|v| v.len() == 1)
                        .and_then(|v| v.get("any"))
                        .and_then(Value::as_array)
                        .is_some_and(|v| {
                            (1..=64).contains(&v.len())
                                && v.iter()
                                    .all(|v| v.as_str().is_some_and(|s| !s.contains('\0')))
                        })
                };
                if !valid {
                    invalid(&format!("{next}[{index}]"), errors);
                }
            }
        }
        "path" => {
            let Some(object) = value.as_object().filter(|v| v.len() == 1) else {
                invalid(&next, errors);
                return;
            };
            if let Some(within) = object.get("within") {
                // This is the RS-POLICY-14 condition vocabulary, not the
                // ProjectPath scalar. Preserve './', trailing separators and
                // dot/parent segments under IR-29. Filesystem-aware resolution
                // belongs to RS-POLICY-16 at runtime, not IR normalization.
                if !within.as_str().is_some_and(|s| {
                    matches!(s, "workcell" | "shared") || (s.starts_with("./") && !s.contains('\0'))
                }) {
                    invalid(&format!("{next}.within"), errors);
                }
            } else if let Some(glob) = object.get("glob") {
                let Some(values) = glob.as_array() else {
                    errors.push(SchemaError::new("PLG-3106", format!("{next}.glob")));
                    return;
                };
                if !(1..=64).contains(&values.len())
                    || !values
                        .iter()
                        .all(|v| v.as_str().is_some_and(|s| Scalar::Glob.valid(s)))
                {
                    invalid(&format!("{next}.glob"), errors);
                }
            } else {
                invalid(&next, errors);
            }
        }
        "url" => {
            let Some(object) = value.as_object().filter(|v| !v.is_empty()) else {
                invalid(&next, errors);
                return;
            };
            for (key, value) in object {
                if !["scheme", "host", "port", "path"].contains(&key.as_str()) {
                    invalid(&format!("{next}.{key}"), errors);
                } else {
                    matcher(
                        value,
                        &format!("{next}.{key}"),
                        false,
                        key == "host",
                        errors,
                    );
                }
            }
        }
        "arg" => matcher(value, &next, true, false, errors),
        _ => invalid(&next, errors),
    }
}
fn pointer(value: &str) -> bool {
    if !value.is_empty() && !value.starts_with('/') {
        return false;
    }
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\0' || (c == '~' && !matches!(chars.next(), Some('0' | '1'))) {
            return false;
        }
    }
    true
}
pub(super) fn scalar_operand(value: &Value) -> bool {
    match value {
        Value::String(v) => !v.contains('\0'),
        Value::Bool(_) => true,
        Value::Number(n) => n.as_i64().is_some_and(|n| {
            (-crate::canonical::MAX_SAFE_INTEGER..=crate::canonical::MAX_SAFE_INTEGER).contains(&n)
        }),
        _ => false,
    }
}
fn matcher(value: &Value, path: &str, arg: bool, host: bool, errors: &mut Vec<SchemaError>) {
    let Some(object) = value
        .as_object()
        .filter(|v| v.len() == if arg { 2 } else { 1 })
    else {
        invalid(path, errors);
        return;
    };
    if arg
        && !object
            .get("pointer")
            .and_then(Value::as_str)
            .is_some_and(pointer)
    {
        invalid(&format!("{path}.pointer"), errors);
    }
    for (key, value) in object {
        if arg && key == "pointer" {
            continue;
        }
        let valid = match key.as_str() {
            "equals" => scalar_operand(value),
            "in" => value
                .as_array()
                .is_some_and(|v| (1..=256).contains(&v.len()) && v.iter().all(scalar_operand)),
            "glob" => value.as_str().is_some_and(|s| {
                if host {
                    Scalar::HostPattern.valid(s)
                } else {
                    Scalar::Glob.valid(s)
                }
            }),
            "matches" => value.as_str().is_some_and(crate::pattern::valid_regex),
            _ => false,
        };
        if !valid {
            invalid(&format!("{path}.{key}"), errors);
        }
    }
}

pub(super) fn definitions() -> Value {
    let scalar = json!({"type":["string","integer","boolean"]});
    let matcher = |arg: bool| {
        let mut variants = Vec::new();
        for (key, value) in [
            ("equals", scalar.clone()),
            (
                "in",
                json!({"type":"array","minItems":1,"maxItems":256,"items":scalar}),
            ),
            ("glob", super::export::export(&super::scalar(Scalar::Glob))),
            (
                "matches",
                json!({"type":"string","minLength":1,"maxLength":defaults::REGEX_MAX_CHARS,"x-plugness-type":"Regex"}),
            ),
        ] {
            let mut properties = serde_json::Map::new();
            properties.insert(key.into(), value);
            let mut required = vec![key];
            if arg {
                properties.insert(
                    "pointer".into(),
                    json!({"type":"string","pattern":"^(|/([^~]|~[01])*)$"}),
                );
                required.push("pointer");
            }
            variants.push(json!({"type":"object","additionalProperties":false,"properties":properties,"required":required}));
        }
        json!({"oneOf":variants})
    };
    let mut host_matcher = matcher(false);
    host_matcher["oneOf"][2]["properties"]["glob"] =
        super::export::export(&super::scalar(Scalar::HostPattern));
    let condition = json!({"$ref":"#/$defs/condition"});
    let mut variants = Vec::new();
    for (key, value) in [
        (
            "all",
            json!({"type":"array","minItems":1,"maxItems":64,"items":condition}),
        ),
        (
            "any",
            json!({"type":"array","minItems":1,"maxItems":64,"items":condition}),
        ),
        ("not", condition.clone()),
        (
            "argv",
            json!({"type":"array","minItems":1,"maxItems":defaults::ARGV_MAX_TOKENS,"items":{"oneOf":[{"type":"string"},{"type":"object","additionalProperties":false,"required":["any"],"properties":{"any":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"string"}}}}]},"x-plugness-rest-token":"last-only"}),
        ),
        (
            "path",
            json!({"oneOf":[{"type":"object","additionalProperties":false,"required":["within"],"properties":{"within":{"type":"string","pattern":"^(workcell|shared|\\./.*)$"}}},{"type":"object","additionalProperties":false,"required":["glob"],"properties":{"glob":{"type":"array","minItems":1,"maxItems":64,"items":super::export::export(&super::scalar(Scalar::Glob))}}}]}),
        ),
        (
            "url",
            json!({"type":"object","additionalProperties":false,"minProperties":1,"properties":{"scheme":matcher(false),"host":host_matcher,"port":matcher(false),"path":matcher(false)}}),
        ),
        ("arg", matcher(true)),
    ] {
        let mut properties = serde_json::Map::new();
        properties.insert(key.into(), value);
        variants.push(json!({"type":"object","additionalProperties":false,"required":[key],"properties":properties}));
    }
    json!({"condition":{"oneOf":variants,"x-plugness-max-condition-depth":defaults::CONDITION_MAX_DEPTH,"x-plugness-max-condition-nodes":defaults::CONDITION_MAX_NODES}})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_within_conditions_keep_their_text_and_receive_no_defaults() {
        let condition = json!({"all":[
            {"path":{"within":"./src/../outside"}},
            {"any":[{"path":{"within":"./src/"}},{"not":{"path":{"within":"./link/../target"}}}]},
            {"path":{"within":"./"}},
            {"path":{"within":"workcell"}},
            {"path":{"within":"shared"}}
        ]});
        let spec =
            json!({"rules":[{"id":"paths","tool":"Read","match":condition,"decide":"deny"}]});
        let normalized = schema().normalize(&spec).unwrap();
        assert_eq!(normalized.value["rules"][0]["match"], condition);
        assert_eq!(normalized.default_paths, ["spec.extensions"]);
        assert_eq!(
            schema().normalize(&normalized.value).unwrap().value,
            normalized.value
        );
        for bad in ["src", "/src", "../src", "./src\0bad"] {
            let spec = json!({"rules":[{"id":"paths","tool":"Read","match":{"path":{"within":bad}},"decide":"deny"}]});
            let errors = schema().validate(&spec);
            assert!(
                errors.iter().any(|error| error.code == "PLG-3107"
                    && error.key_path == "spec.rules[0].match.path.within"),
                "{bad:?}: {errors:?}"
            );
        }
    }

    #[test]
    fn document_normalization_preserves_condition_origins_and_safe_coverage() {
        let key = "spec.rules[0].match.all[0].path.within";
        let condition = json!({"all":[{"path":{"within":"./src/../outside"}},{"not":{"path":{"within":"./src/"}}}]});
        let origin = json!({"layer":"project","source":"policies/source.yaml","line":7,"column":9});
        let mut policy_origin = json!({"spec":{"layer":"project","source":"policies/source.yaml"}});
        policy_origin[key] = origin.clone();
        let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Policy","name":"paths","spec":{"rules":[{"id":"paths","tool":"Read","match":condition,"decide":"deny"}]},"origin":policy_origin}
        ]});
        let normalized =
            crate::document::normalize_direct_ir(&input, &"config.json".parse().unwrap()).unwrap();
        let policy = normalized.value["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|resource| resource["kind"] == "Policy")
            .unwrap();
        assert_eq!(policy["spec"]["rules"][0]["match"], condition);
        assert_eq!(policy["origin"][key], origin);
        assert_eq!(
            policy["origin"]["spec.extensions"],
            json!({"layer":"default","source":"plugness:default"})
        );
        assert!(!crate::coverage::covers(
            Some(&json!({"path":{"within":"./src"}})),
            Some(&policy["spec"]["rules"][0]["match"]["all"][0])
        ));
        assert_eq!(
            crate::document::normalize(&normalized.value).unwrap().value,
            normalized.value
        );
    }
}
