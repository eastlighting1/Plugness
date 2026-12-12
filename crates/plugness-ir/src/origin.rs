//! Origin record validation. Key-path parsing and leaf coverage are separate.
use plugness_types::ProjectPath;
use serde_json::Value;

/// A leaf is covered by an exact entry or any ancestor entry (IR-18).
/// Malformed origin keys are ignored here and diagnosed by record validation.
pub fn uncovered_paths(leaves: &[String], origins: &Value) -> Vec<String> {
    let ancestors: Vec<_> = origins
        .as_object()
        .into_iter()
        .flat_map(|o| o.keys())
        .filter_map(|key| crate::key_path::parse(key).ok())
        .collect();
    leaves
        .iter()
        .filter(|leaf| {
            crate::key_path::parse(leaf).is_ok_and(|path| {
                !ancestors
                    .iter()
                    .any(|ancestor| crate::key_path::is_ancestor(ancestor, &path))
            })
        })
        .cloned()
        .collect()
}

/// Origin entries must refer to a leaf or an existing container ancestor.
pub fn nonexistent_paths(leaves: &[String], origins: &Value) -> Vec<String> {
    let leaves: Vec<_> = leaves
        .iter()
        .filter_map(|p| crate::key_path::parse(p).ok())
        .collect();
    origins
        .as_object()
        .into_iter()
        .flat_map(|o| o.keys())
        .filter(|key| {
            crate::key_path::parse(key).is_ok_and(|path| {
                !leaves
                    .iter()
                    .any(|leaf| crate::key_path::is_ancestor(&path, leaf))
            })
        })
        .cloned()
        .collect()
}

/// Returns invalid member names; callers attach the resource and origin path.
pub fn invalid_members(value: &Value, frontend: &str) -> Vec<String> {
    let Some(record) = value.as_object() else {
        return vec![String::new()];
    };
    let mut invalid = Vec::new();
    for key in record.keys() {
        let allowed = match frontend {
            "yaml" => ["layer", "source", "keyPath", "line", "column"].contains(&key.as_str()),
            "onto" => [
                "layer",
                "source",
                "subject",
                "keyPath",
                "line",
                "derivation",
            ]
            .contains(&key.as_str()),
            _ => [
                "layer",
                "source",
                "keyPath",
                "line",
                "column",
                "subject",
                "derivation",
            ]
            .contains(&key.as_str()),
        };
        if !allowed {
            invalid.push(key.clone());
        }
    }
    let layer = value["layer"].as_str().unwrap_or("");
    if !["default", "pack", "project", "blueprint", "run", "inferred"].contains(&layer) {
        invalid.push("layer".into());
    }
    let source = value["source"].as_str().unwrap_or("");
    let source_valid = match layer {
        "default" => source == "plugness:default",
        "run" => source == "run:--set" || source.parse::<ProjectPath>().is_ok(),
        "pack" => source
            .strip_prefix("plugness:pack/")
            .and_then(|s| s.split_once('@'))
            .is_some_and(|(name, version)| {
                name.parse::<plugness_types::Name>().is_ok()
                    && !version.is_empty()
                    && version.bytes().all(|c| c.is_ascii_digit())
            }),
        "inferred" if source.starts_with("plugness:pack/") => source
            .strip_prefix("plugness:pack/")
            .and_then(|s| s.split_once('@'))
            .is_some_and(|(name, version)| {
                name.parse::<plugness_types::Name>().is_ok()
                    && !version.is_empty()
                    && version.bytes().all(|c| c.is_ascii_digit())
            }),
        _ => source.parse::<ProjectPath>().is_ok(),
    };
    if !source_valid {
        invalid.push("source".into());
    }
    for key in ["line", "column"] {
        if let Some(v) = record.get(key) {
            if !v
                .as_u64()
                .is_some_and(|n| n > 0 && n <= crate::canonical::MAX_SAFE_INTEGER as u64)
            {
                invalid.push(key.into());
            }
        }
    }
    if frontend == "yaml" {
        if matches!(layer, "project" | "blueprint" | "run") && source != "run:--set" {
            for key in ["line", "column"] {
                if !record.contains_key(key) {
                    invalid.push(key.into());
                }
            }
        }
        if layer == "pack" && !record.contains_key("keyPath") {
            invalid.push("keyPath".into());
        }
    }
    if let Some(key) = record.get("keyPath") {
        if key.as_str().is_none_or(|s| {
            if frontend == "onto" {
                s.is_empty()
                    || !s.split('/').all(|part| {
                        part.split_once(':').is_some_and(|(prefix, local)| {
                            !prefix.is_empty()
                                && !local.is_empty()
                                && part.chars().all(|c| {
                                    c.is_alphanumeric() || matches!(c, ':' | '_' | '-' | '.')
                                })
                        })
                    })
            } else {
                crate::key_path::parse(s).is_err()
            }
        }) {
            invalid.push("keyPath".into());
        }
    }
    if frontend == "onto" && layer != "default" && !record.contains_key("subject") {
        invalid.push("subject".into());
    }
    if let Some(subject) = record.get("subject") {
        if !subject.as_str().is_some_and(absolute_iri) {
            invalid.push("subject".into());
        }
    }
    if layer == "inferred" && !record.contains_key("derivation") {
        invalid.push("derivation".into());
    }
    if let Some(derivation) = record.get("derivation") {
        let valid = derivation.as_object().is_some_and(|d| {
            d.len() == 2
                && d.get("rule").is_some_and(Value::is_string)
                && d.get("premises")
                    .and_then(Value::as_array)
                    .is_some_and(|p| {
                        p.iter().all(Value::is_string)
                            && p.windows(2).all(|w| {
                                w[0].as_str()
                                    .unwrap()
                                    .encode_utf16()
                                    .cmp(w[1].as_str().unwrap().encode_utf16())
                                    .is_le()
                            })
                    })
        });
        if !valid {
            invalid.push("derivation".into());
        }
    }
    invalid.sort();
    invalid.dedup();
    invalid
}

fn absolute_iri(value: &str) -> bool {
    value.split_once(':').is_some_and(|(scheme, tail)| {
        !tail.is_empty()
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
    }) && !value.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn source_key_paths_follow_grammar_without_requiring_spec_root() {
        for path in [
            "rules[0].apply.tools.references",
            r"models.model\.v1",
            "spec",
        ] {
            assert!(
                invalid_members(
                    &json!({"layer":"project","source":"config.json","keyPath":path}),
                    "ir"
                )
                .is_empty()
            );
        }
        for path in ["rules..apply", "rules[0", "rules.", r"rules.a\q"] {
            assert!(
                invalid_members(
                    &json!({"layer":"project","source":"config.json","keyPath":path}),
                    "ir"
                )
                .contains(&"keyPath".into())
            );
        }
    }
    #[test]
    fn frontend_provenance_requirements_are_distinct() {
        let file = json!({"layer":"project","source":"config.yaml"});
        assert!(invalid_members(&file, "ir").is_empty());
        assert_eq!(invalid_members(&file, "yaml"), ["column", "line"]);
        assert_eq!(invalid_members(&file, "onto"), ["subject"]);
        assert!(
            invalid_members(
                &json!({"layer":"default","source":"plugness:default"}),
                "onto"
            )
            .is_empty()
        );
        assert!(invalid_members(&json!({"layer":"inferred","source":"config.ttl","subject":"urn:test:node","derivation":{"rule":"r","premises":["a","b"]}}),"onto").is_empty());
        assert!(
            invalid_members(
                &json!({"layer":"project","source":"../secret","line":0,"column":1}),
                "yaml"
            )
            .contains(&"source".into())
        );
    }
}
