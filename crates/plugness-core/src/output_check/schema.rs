//! Closed JSON Schema vocabulary already validated by the IR. No remote refs.
use serde_json::Value;
use std::collections::BTreeSet;
fn key(value: &Value) -> String {
    match value {
        Value::Number(n) => {
            let text = if let Some(n) = n.as_i64() {
                n.to_string()
            } else if let Some(n) = n.as_u64() {
                n.to_string()
            } else {
                let f = n.as_f64().unwrap();
                if f.fract() == 0.0 && f >= i128::MIN as f64 && f < (i128::MAX as f64) {
                    (f as i128).to_string()
                } else {
                    n.to_string()
                }
            };
            format!("n{text}")
        }
        Value::Array(a) => format!("[{}]", a.iter().map(key).collect::<Vec<_>>().join(",")),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}:{}", serde_json::to_string(k).unwrap(), key(v)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        _ => serde_json::to_string(value).unwrap(),
    }
}
pub(crate) fn bounded(value: &Value) -> bool {
    fn walk(value: &Value, depth: usize, nodes: &mut usize, bytes: &mut usize) -> bool {
        if depth > 64 || *nodes >= 100_000 || *bytes > 1024 * 1024 {
            return false;
        }
        *nodes += 1;
        *bytes += 8;
        match value {
            Value::String(s) => *bytes += s.len(),
            Value::Array(a) => {
                for v in a {
                    if !walk(v, depth + 1, nodes, bytes) {
                        return false;
                    }
                }
            }
            Value::Object(o) => {
                for (k, v) in o {
                    *bytes += k.len();
                    if !walk(v, depth + 1, nodes, bytes) {
                        return false;
                    }
                }
            }
            _ => (),
        }
        *bytes <= 1024 * 1024
    }
    walk(value, 0, &mut 0, &mut 0)
}
fn pointer(base: &str, key: &str) -> String {
    format!("{base}/{}", key.replace('~', "~0").replace('/', "~1"))
}
fn typed(value: &Value, kind: &str) -> bool {
    match kind {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "number" => value.is_number(),
        "integer" => {
            value.as_i64().is_some()
                || value.as_u64().is_some()
                || value.as_f64().is_some_and(|n| n.fract() == 0.0)
        }
        _ => false,
    }
}
pub(crate) fn validate(schema: &Value, value: &Value) -> Result<Vec<String>, &'static str> {
    let mut remaining = 1_000_000;
    let mut errors = BTreeSet::new();
    visit(schema, value, "", 0, &mut remaining, &mut errors)?;
    Ok(errors.into_iter().collect())
}
fn visit(
    s: &Value,
    v: &Value,
    p: &str,
    depth: usize,
    remaining: &mut usize,
    errors: &mut BTreeSet<String>,
) -> Result<(), &'static str> {
    if depth > 64 || *remaining == 0 || errors.len() >= 1024 {
        return Err("schema_budget");
    }
    *remaining -= 1;
    if let Some(pass) = s.as_bool() {
        if !pass {
            errors.insert(p.into());
        }
        return Ok(());
    }
    let mut bad = false;
    if let Some(t) = s.get("type") {
        bad |= match t {
            Value::String(t) => !typed(v, t),
            Value::Array(ts) => !ts.iter().any(|t| typed(v, t.as_str().unwrap_or(""))),
            _ => true,
        };
    }
    if let Some(c) = s.get("const") {
        bad |= key(c) != key(v);
    }
    if let Some(e) = s.get("enum").and_then(Value::as_array) {
        bad |= !e.iter().any(|candidate| key(candidate) == key(v));
    }
    if let Some(n) = v.as_f64() {
        bad |= s
            .get("minimum")
            .and_then(Value::as_f64)
            .is_some_and(|m| n < m);
        bad |= s
            .get("maximum")
            .and_then(Value::as_f64)
            .is_some_and(|m| n > m);
    }
    if let Some(text) = v.as_str() {
        let len = text.chars().count() as u64;
        bad |= s
            .get("minLength")
            .and_then(Value::as_u64)
            .is_some_and(|m| len < m);
        bad |= s
            .get("maxLength")
            .and_then(Value::as_u64)
            .is_some_and(|m| len > m);
        if let Some(pattern) = s.get("pattern").and_then(Value::as_str) {
            bad |= !regex::Regex::new(pattern)
                .map_err(|_| "invalid_schema")?
                .is_match(text);
        }
    }
    if let Some(obj) = v.as_object() {
        if let Some(required) = s.get("required").and_then(Value::as_array) {
            for key in required.iter().filter_map(Value::as_str) {
                if !obj.contains_key(key) {
                    errors.insert(pointer(p, key));
                }
            }
        }
        for (key, value) in obj {
            let child = s
                .get("properties")
                .and_then(|props| props.get(key))
                .or_else(|| s.get("additionalProperties"));
            if let Some(child) = child {
                visit(child, value, &pointer(p, key), depth + 1, remaining, errors)?;
            }
        }
    }
    if let Some(items) = v.as_array() {
        let len = items.len() as u64;
        bad |= s
            .get("minItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| len < m);
        bad |= s
            .get("maxItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| len > m);
        if s.get("uniqueItems").and_then(Value::as_bool) == Some(true) {
            let mut seen = BTreeSet::new();
            for value in items {
                let encoded = key(value);
                if !seen.insert(encoded) {
                    bad = true;
                }
            }
        }
        let prefix = s.get("prefixItems").and_then(Value::as_array);
        for (index, value) in items.iter().enumerate() {
            let child = prefix.and_then(|a| a.get(index)).or_else(|| s.get("items"));
            if let Some(child) = child {
                visit(
                    child,
                    value,
                    &pointer(p, &index.to_string()),
                    depth + 1,
                    remaining,
                    errors,
                )?;
            }
        }
    }
    for key in ["allOf", "anyOf", "oneOf"] {
        if let Some(branches) = s.get(key).and_then(Value::as_array) {
            let mut passes = 0;
            for branch in branches {
                let mut local = BTreeSet::new();
                visit(branch, v, p, depth + 1, remaining, &mut local)?;
                passes += usize::from(local.is_empty());
            }
            bad |= match key {
                "allOf" => passes != branches.len(),
                "anyOf" => passes == 0,
                _ => passes != 1,
            };
        }
    }
    if let Some(negated) = s.get("not") {
        let mut local = BTreeSet::new();
        visit(negated, v, p, depth + 1, remaining, &mut local)?;
        bad |= local.is_empty();
    }
    if bad {
        errors.insert(p.into());
    }
    Ok(())
}
