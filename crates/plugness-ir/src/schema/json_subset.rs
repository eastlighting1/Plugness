//! The closed JSON Schema vocabulary of RS-TYPE-20, not a remote resolver.
use super::{SchemaError, engine::escape};
use crate::canonical::MAX_SAFE_INTEGER;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn validate(value: &Value, path: &str, errors: &mut Vec<SchemaError>) {
    if !value.is_object() {
        errors.push(SchemaError::new("PLG-3106", path));
        return;
    }
    if !bounds(value, path, 1, errors) || serde_json::to_vec(value).is_ok_and(|v| v.len() > 65536) {
        errors.push(SchemaError::new("PLG-3107", path));
        return;
    }
    schema(value, path, errors);
}

fn bounds(value: &Value, path: &str, depth: usize, errors: &mut Vec<SchemaError>) -> bool {
    if (value.is_object() || value.is_array()) && depth > 16 {
        return false;
    }
    match value {
        Value::Number(n)
            if !n
                .as_i64()
                .is_some_and(|n| (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&n)) =>
        {
            errors.push(SchemaError::new("PLG-3004", path))
        }
        Value::Null => errors.push(SchemaError::new("PLG-3005", path)),
        Value::String(s) if s.contains('\0') => errors.push(SchemaError::new("PLG-8001", path)),
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                if !bounds(v, &format!("{path}[{i}]"), depth + 1, errors) {
                    return false;
                }
            }
        }
        Value::Object(o) => {
            for (k, v) in o {
                if k.contains('\0') {
                    errors.push(SchemaError::new("PLG-8001", path));
                }
                if !bounds(v, &format!("{path}.{}", escape(k)), depth + 1, errors) {
                    return false;
                }
            }
        }
        _ => (),
    }
    true
}
fn invalid(path: &str, errors: &mut Vec<SchemaError>) {
    errors.push(SchemaError::new("PLG-3107", path));
}
fn schema(value: &Value, path: &str, errors: &mut Vec<SchemaError>) {
    // Boolean subschemas are defined by draft 2020-12; the carrier root is an object.
    if value.is_boolean() {
        return;
    }
    let Some(object) = value.as_object() else {
        invalid(path, errors);
        return;
    };
    for (key, value) in object {
        let next = format!("{path}.{}", escape(key));
        match key.as_str() {
            "type" => {
                let valid = |v: &Value| {
                    v.as_str().is_some_and(|s| {
                        [
                            "null", "boolean", "object", "array", "number", "integer", "string",
                        ]
                        .contains(&s)
                    })
                };
                if !valid(value)
                    && !value.as_array().is_some_and(|v| {
                        !v.is_empty()
                            && v.iter().all(valid)
                            && v.iter()
                                .filter_map(Value::as_str)
                                .collect::<BTreeSet<_>>()
                                .len()
                                == v.len()
                    })
                {
                    invalid(&next, errors);
                }
            }
            "properties" => {
                if let Some(properties) = value.as_object() {
                    for (name, value) in properties {
                        schema(value, &format!("{next}.{}", escape(name)), errors);
                    }
                } else {
                    invalid(&next, errors);
                }
            }
            "required" => {
                if let Some(names) = value.as_array() {
                    let mut seen = BTreeSet::new();
                    for name in names {
                        if let Some(name) = name.as_str() {
                            if !seen.insert(name) {
                                let name = if name.chars().any(|c| {
                                    c.is_whitespace()
                                        || c.is_control()
                                        || matches!(c, ']' | '\\' | '"')
                                }) {
                                    serde_json::to_string(name).expect("string serializes")
                                } else {
                                    name.into()
                                };
                                errors
                                    .push(SchemaError::new("PLG-3110", format!("{next}[{name}]")));
                            }
                        } else {
                            invalid(&next, errors);
                        }
                    }
                } else {
                    invalid(&next, errors);
                }
            }
            "additionalProperties" | "items" | "not" => schema(value, &next, errors),
            "prefixItems" | "anyOf" | "oneOf" | "allOf" => {
                if let Some(values) = value.as_array().filter(|v| !v.is_empty()) {
                    for (i, value) in values.iter().enumerate() {
                        schema(value, &format!("{next}[{i}]"), errors);
                    }
                } else {
                    invalid(&next, errors);
                }
            }
            "enum" => {
                if value.as_array().is_none_or(|v| v.is_empty()) {
                    invalid(&next, errors);
                }
            }
            "const" => (),
            "minLength" | "maxLength" | "minItems" | "maxItems" => {
                if !value.is_number() || value.as_i64().is_some_and(|v| v < 0) {
                    invalid(&next, errors);
                }
            }
            "minimum" | "maximum" => {
                if !value.is_number() {
                    invalid(&next, errors);
                }
            }
            "uniqueItems" => {
                if !value.is_boolean() {
                    invalid(&next, errors);
                }
            }
            "pattern" => {
                if !value.as_str().is_some_and(crate::pattern::valid_regex) {
                    invalid(&next, errors);
                }
            }
            "title" | "description" => {
                if !value.is_string() {
                    invalid(&next, errors);
                }
            }
            _ => invalid(&next, errors),
        }
    }
}

pub(super) fn normalize(value: &mut Value) {
    if let Some(required) = value.get_mut("required").and_then(Value::as_array_mut) {
        required.sort_by(|a, b| {
            a.as_str()
                .expect("validated name")
                .encode_utf16()
                .cmp(b.as_str().expect("validated name").encode_utf16())
        });
    }
    if let Some(properties) = value.get_mut("properties").and_then(Value::as_object_mut) {
        for schema in properties.values_mut() {
            normalize(schema);
        }
    }
    for key in ["additionalProperties", "items", "not"] {
        if let Some(schema) = value.get_mut(key) {
            normalize(schema);
        }
    }
    for key in ["prefixItems", "anyOf", "oneOf", "allOf"] {
        if let Some(schemas) = value.get_mut(key).and_then(Value::as_array_mut) {
            for schema in schemas {
                normalize(schema);
            }
        }
    }
}

pub(super) fn definitions() -> Value {
    let reference = json!({"$ref":"#/$defs/jsonSchemaNode"});
    let list = json!({"type":"array","minItems":1,"items":reference});
    json!({
        "jsonSchemaNode":{"anyOf":[{"type":"boolean"},{"$ref":"#/$defs/jsonSchemaSubset"}]},
        "jsonSchemaSubset":{"type":"object","additionalProperties":false,"x-plugness-max-json-depth":16,"x-plugness-max-json-bytes":65536,"properties":{
            "type":{"oneOf":[{"enum":["null","boolean","object","array","number","integer","string"]},{"type":"array","minItems":1,"uniqueItems":true,"items":{"enum":["null","boolean","object","array","number","integer","string"]}}]},
            "properties":{"type":"object","additionalProperties":false,"patternProperties":{"^[\\s\\S]*$":reference}},
            "required":{"type":"array","uniqueItems":true,"items":{"type":"string"}},
            "additionalProperties":reference,"items":reference,"not":reference,
            "prefixItems":list,"anyOf":list,"oneOf":list,"allOf":list,
            "enum":{"type":"array","minItems":1},"const":{},
            "minLength":{"type":"integer","minimum":0},"maxLength":{"type":"integer","minimum":0},
            "minItems":{"type":"integer","minimum":0},"maxItems":{"type":"integer","minimum":0},
            "minimum":{"type":"integer"},"maximum":{"type":"integer"},"uniqueItems":{"type":"boolean"},
            "pattern":{"type":"string","x-plugness-type":"Regex"},"title":{"type":"string"},"description":{"type":"string"}
        }}
    })
}
