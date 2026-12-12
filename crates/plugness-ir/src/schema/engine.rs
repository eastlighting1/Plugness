use super::{Schema, Shape, Unique};
use crate::canonical;
use serde_json::Value;
use std::{cmp::Ordering, collections::BTreeSet};

pub(super) fn normalize_origin_path(
    schema: &Schema,
    value: &Value,
    path: &str,
) -> Result<String, crate::key_path::InvalidPath> {
    use crate::key_path::{InvalidPath, Segment, parse, render};
    let mut segments = parse(path)?;
    if segments.first() != Some(&Segment::Key("spec".into())) {
        return Err(InvalidPath);
    }
    let branch;
    let mut current = schema;
    if matches!(schema.shape, Shape::Connector) {
        branch = super::connector::branch(value["type"].as_str().ok_or(InvalidPath)?)
            .ok_or(InvalidPath)?;
        current = &branch;
    }
    for segment in segments.iter_mut().skip(1) {
        match (&current.shape, segment) {
            (Shape::Object(fields), Segment::Key(key)) => {
                current = &fields
                    .iter()
                    .find(|f| f.name == key)
                    .ok_or(InvalidPath)?
                    .schema;
            }
            (Shape::Map { value, .. }, Segment::Key(_)) => current = value,
            (
                Shape::Array {
                    item,
                    sorted,
                    unique,
                    ..
                },
                Segment::Selector(selector),
            ) => {
                if *sorted && matches!(unique, Unique::Value) {
                    if let Shape::Scalar(kind) = item.shape {
                        if !kind.valid(selector) {
                            return Err(InvalidPath);
                        }
                        *selector = kind.normalize(selector);
                    }
                }
                current = item;
            }
            // Dynamic schemas and free JSON do not normalize scalar values.
            (Shape::JsonSchema | Shape::Condition | Shape::JsonObject | Shape::BriefValue, _) => {
                break;
            }
            _ => return Err(InvalidPath),
        }
    }
    render(&segments)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaError {
    pub code: &'static str,
    pub key_path: String,
}
impl SchemaError {
    pub(super) fn new(code: &'static str, path: impl Into<String>) -> Self {
        Self {
            code,
            key_path: path.into(),
        }
    }
}
#[derive(Debug, Clone)]
pub struct NormalizedSpec {
    pub value: Value,
    /// Key paths that require `{layer: default, source: plugness:default}` origins.
    pub default_paths: Vec<String>,
}
pub(super) fn escape(key: &str) -> String {
    let mut result = String::new();
    for c in key.chars() {
        if matches!(c, '.' | '[' | ']' | '\\') {
            result.push('\\');
        }
        result.push(c);
    }
    result
}
fn child(path: &str, key: &str) -> String {
    format!("{path}.{}", escape(key))
}
pub(super) fn index(path: &str, i: usize, value: &Value, unique: Unique, sorted: bool) -> String {
    if !sorted {
        return format!("{path}[{i}]");
    }
    let key = match unique {
        Unique::Key(key) => &value[key],
        _ => value,
    };
    let raw = key
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| key.to_string());
    let raw = if raw
        .chars()
        .any(|c| matches!(c, ']' | '\\' | '"') || c.is_whitespace() || c.is_control())
    {
        serde_json::to_string(&raw).expect("string serializes")
    } else {
        raw
    };
    format!("{path}[{raw}]")
}
pub(super) fn validate(schema: &Schema, value: &Value) -> Vec<SchemaError> {
    let mut errors = Vec::new();
    walk(schema, value, "spec", &mut errors);
    errors
}

pub(super) fn leaf_paths(schema: &Schema, value: &Value) -> Vec<String> {
    let mut paths = Vec::new();
    leaves(Some(schema), value, "spec", &mut paths);
    paths
}

pub(super) fn schema_at_path(
    schema: &Schema,
    value: &Value,
    segments: &[crate::key_path::Segment],
) -> Option<Schema> {
    use crate::key_path::Segment;
    if matches!(schema.shape, Shape::Connector) {
        let branch = super::connector::branch(value["type"].as_str()?)?;
        return schema_at_path(&branch, value, segments);
    }
    let Some((segment, rest)) = segments.split_first() else {
        return Some(schema.clone());
    };
    let nested = match (&schema.shape, segment) {
        (Shape::Object(fields), Segment::Key(key)) => {
            &fields.iter().find(|f| f.name == key)?.schema
        }
        (Shape::Map { value, .. }, Segment::Key(_)) => value,
        (Shape::Array { item, .. }, Segment::Selector(_)) => item,
        _ => return None,
    };
    let child = value_at_path(Some(schema), value, &segments[..1])?;
    schema_at_path(nested, child, rest)
}

#[test]
fn suggestions_are_scoped_to_the_enclosing_object() {
    let schema = super::resource_schema("Blueprint").unwrap();
    let value = serde_json::json!({"fence":{"shel":"off"}});
    assert_eq!(
        schema.suggest_key(&value, "spec.fence.shel"),
        Some("shell".into())
    );
    assert!(
        schema
            .suggest_key(&value, "spec.fence.instructions")
            .is_none()
    );
    let connector = super::resource_schema("Connector").unwrap();
    let value = serde_json::json!({"type":"command","tools":[{"name":"run","arg":"echo"}]});
    assert_eq!(
        connector.suggest_key(&value, "spec.tools[run].arg"),
        Some("argv".into())
    );
    assert!(
        connector
            .suggest_key(&value, "spec.tools[run].query")
            .is_none()
    );
}

pub(super) fn value_at_path<'a>(
    schema: Option<&Schema>,
    value: &'a Value,
    segments: &[crate::key_path::Segment],
) -> Option<&'a Value> {
    use crate::key_path::Segment;
    let Some((segment, rest)) = segments.split_first() else {
        return Some(value);
    };
    if matches!(schema.map(|s| &s.shape), Some(Shape::Connector)) {
        let branch = super::connector::branch(value["type"].as_str()?)?;
        return value_at_path(Some(&branch), value, segments);
    }
    if matches!(schema.map(|s| &s.shape), Some(Shape::JsonSchema)) {
        let Segment::Key(key) = segment else {
            return None;
        };
        let child = value.as_object()?.get(key)?;
        let node = || Schema::new(Shape::JsonSchema);
        let nested = match key.as_str() {
            "required" => Some(super::array(
                super::string(0, usize::MAX),
                0,
                usize::MAX,
                Unique::Value,
                true,
            )),
            "properties" => Some(Schema::new(Shape::Map {
                key: super::Scalar::FreeKey,
                value: Box::new(node()),
                min: 0,
                max: usize::MAX,
            })),
            "items" | "additionalProperties" | "not" => Some(node()),
            "prefixItems" | "anyOf" | "oneOf" | "allOf" => {
                Some(super::array(node(), 0, usize::MAX, Unique::None, false))
            }
            _ => None,
        };
        return value_at_path(nested.as_ref(), child, rest);
    }
    match segment {
        Segment::Key(key) => {
            let nested = match schema.map(|s| &s.shape) {
                Some(Shape::Object(fields)) => {
                    fields.iter().find(|f| f.name == key).map(|f| &f.schema)
                }
                Some(Shape::Map { value, .. }) => Some(value.as_ref()),
                _ => None,
            };
            value_at_path(nested, value.as_object()?.get(key)?, rest)
        }
        Segment::Selector(selector) => {
            let items = value.as_array()?;
            let (nested, unique, sorted) = match schema.map(|s| &s.shape) {
                Some(Shape::Array {
                    item,
                    unique,
                    sorted,
                    ..
                }) => (Some(item.as_ref()), *unique, *sorted),
                _ => (None, Unique::None, false),
            };
            let item = if sorted {
                items.iter().find(|item| {
                    let key = match unique {
                        Unique::Key(key) => &item[key],
                        _ => item,
                    };
                    key.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| key.to_string())
                        == *selector
                })?
            } else {
                let index = selector.parse::<usize>().ok()?;
                if index.to_string() != *selector {
                    return None;
                }
                items.get(index)?
            };
            value_at_path(nested, item, rest)
        }
    }
}

#[test]
fn schema_lookup_keeps_data_payloads_separate_from_schema_nodes() {
    let schema = Schema::new(Shape::JsonSchema);
    let value = serde_json::json!({
        "required":["2","a.b"],
        "properties":{"nested":{"required":["child"]}},
        "anyOf":[{"required":["branch"]}],
        "const":{"required":["literal"]},
        "enum":[{"required":["enum-literal"]}]
    });
    for (path, expected) in [
        ("spec.required[2]", "2"),
        ("spec.required[a.b]", "a.b"),
        ("spec.properties.nested.required[child]", "child"),
        ("spec.anyOf[0].required[branch]", "branch"),
        ("spec.const.required[0]", "literal"),
        ("spec.enum[0].required[0]", "enum-literal"),
    ] {
        assert_eq!(
            schema.value_at_path(&value, path).and_then(Value::as_str),
            Some(expected),
            "{path}"
        );
    }
    assert!(schema.value_at_path(&value, "spec.required[0]").is_none());
    assert!(
        schema
            .value_at_path(&value, "spec.const.required[literal]")
            .is_none()
    );
}

#[test]
fn path_lookup_distinguishes_numeric_set_keys_and_list_positions() {
    let schema = super::object(vec![
        super::field(
            "set",
            super::array(super::string(0, 20), 0, 10, Unique::Value, true),
        ),
        super::field(
            "list",
            super::array(super::string(0, 20), 0, 10, Unique::None, false),
        ),
    ]);
    let value = serde_json::json!({"set":["7","a.b"],"list":["seven","second"]});
    assert_eq!(
        schema.value_at_path(&value, "spec.set[7]"),
        Some(&serde_json::json!("7"))
    );
    assert_eq!(
        schema.value_at_path(&value, "spec.set[a.b]"),
        Some(&serde_json::json!("a.b"))
    );
    assert_eq!(
        schema.value_at_path(&value, "spec.list[1]"),
        Some(&serde_json::json!("second"))
    );
    assert!(schema.value_at_path(&value, "spec.set[0]").is_none());
    assert!(schema.value_at_path(&value, "spec.list[01]").is_none());
    assert!(schema.value_at_path(&value, "other.list[0]").is_none());
}

fn leaves(schema: Option<&Schema>, value: &Value, path: &str, paths: &mut Vec<String>) {
    if let Some(Schema {
        shape: Shape::JsonSchema,
        ..
    }) = schema
    {
        schema_leaves(value, path, paths);
        return;
    }
    if let Some(Schema {
        shape: Shape::Connector,
        ..
    }) = schema
    {
        let branch = super::connector::branch(value["type"].as_str().unwrap()).unwrap();
        leaves(Some(&branch), value, path, paths);
        return;
    }
    match value {
        Value::Object(object) if !object.is_empty() => {
            for (key, value) in object {
                let nested = match schema.map(|s| &s.shape) {
                    Some(Shape::Object(fields)) => {
                        fields.iter().find(|f| f.name == key).map(|f| &f.schema)
                    }
                    Some(Shape::Map { value, .. }) => Some(value.as_ref()),
                    _ => None,
                };
                leaves(nested, value, &child(path, key), paths);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            let (nested, unique, sorted) = match schema.map(|s| &s.shape) {
                Some(Shape::Array {
                    item,
                    unique,
                    sorted,
                    ..
                }) => (Some(item.as_ref()), *unique, *sorted),
                _ => (None, Unique::None, false),
            };
            for (i, value) in items.iter().enumerate() {
                leaves(nested, value, &index(path, i, value, unique, sorted), paths);
            }
        }
        _ => paths.push(path.to_owned()),
    }
}

fn schema_leaves(value: &Value, path: &str, paths: &mut Vec<String>) {
    let Some(object) = value.as_object().filter(|o| !o.is_empty()) else {
        paths.push(path.to_owned());
        return;
    };
    for (key, value) in object {
        let next = child(path, key);
        match key.as_str() {
            "required" => {
                let items = value.as_array().expect("validated required set");
                if items.is_empty() {
                    paths.push(next);
                } else {
                    for (i, item) in items.iter().enumerate() {
                        paths.push(index(&next, i, item, Unique::Value, true));
                    }
                }
            }
            "properties" => {
                let properties = value.as_object().expect("validated properties");
                if properties.is_empty() {
                    paths.push(next);
                } else {
                    for (name, value) in properties {
                        schema_leaves(value, &child(&next, name), paths);
                    }
                }
            }
            "items" | "additionalProperties" | "not" => schema_leaves(value, &next, paths),
            "prefixItems" | "anyOf" | "oneOf" | "allOf" => {
                for (i, item) in value
                    .as_array()
                    .expect("validated schema array")
                    .iter()
                    .enumerate()
                {
                    schema_leaves(item, &format!("{next}[{i}]"), paths);
                }
            }
            _ => leaves(None, value, &next, paths),
        }
    }
}
fn walk(schema: &Schema, value: &Value, path: &str, errors: &mut Vec<SchemaError>) {
    let wrong = || SchemaError::new("PLG-3106", path);
    let range = || SchemaError::new("PLG-3107", path);
    match &schema.shape {
        Shape::Connector => errors.extend(super::connector::validate(value)),
        Shape::JsonObject => {
            if !value.is_object() {
                errors.push(wrong());
            } else if crate::canonical::to_vec(value).is_err() {
                errors.push(range());
            }
        }
        Shape::BriefValue => {
            if let Some(items) = value.as_array() {
                for (i, item) in items.iter().enumerate() {
                    if item.as_str().is_none_or(|s| s.contains('\0')) {
                        errors.push(SchemaError::new("PLG-3106", format!("{path}[{i}]")));
                    }
                }
            } else if !super::policy::scalar_operand(value) {
                errors.push(wrong());
            }
        }
        Shape::JsonSchema => super::json_subset::validate(value, path, errors),
        Shape::Boolean => {
            if !value.is_boolean() {
                errors.push(wrong());
            }
        }
        Shape::Primitive => {
            if !super::policy::scalar_operand(value) {
                errors.push(wrong());
            }
        }
        Shape::Condition => super::policy::validate(value, path, errors),
        Shape::Scalar(kind) => match value.as_str() {
            Some(s) if kind.valid(s) => (),
            Some(_) => errors.push(range()),
            None => errors.push(wrong()),
        },
        Shape::String { min, max, bytes } => match value.as_str() {
            Some(s) => {
                let len = if *bytes { s.len() } else { s.chars().count() };
                if len < *min || len > *max || s.contains('\0') {
                    errors.push(range());
                }
            }
            None => errors.push(wrong()),
        },
        Shape::Integer { min, max } => match value.as_i64() {
            Some(n) if (*min..=*max).contains(&n) => (),
            Some(_) => errors.push(range()),
            None => errors.push(wrong()),
        },
        Shape::Enum(values) => match value.as_str() {
            Some(s) if values.contains(&s) => (),
            Some(_) => errors.push(SchemaError::new("PLG-3111", path)),
            None => errors.push(wrong()),
        },
        Shape::Object(fields) => {
            if let Some(object) = value.as_object() {
                for key in object.keys() {
                    if !fields.iter().any(|field| field.name == key) {
                        errors.push(SchemaError::new("PLG-3104", child(path, key)));
                    }
                }
                for field in fields {
                    if let Some(value) = object.get(field.name) {
                        walk(&field.schema, value, &child(path, field.name), errors);
                    } else if field.required && field.schema.default.is_none() {
                        errors.push(SchemaError::new("PLG-3105", child(path, field.name)));
                    }
                }
            } else {
                errors.push(wrong());
            }
        }
        Shape::Map {
            key,
            value: item,
            min,
            max,
        } => {
            if let Some(object) = value.as_object() {
                if object.len() < *min || object.len() > *max {
                    errors.push(range());
                }
                for (name, value) in object {
                    if !key.valid(name) {
                        errors.push(SchemaError::new("PLG-3107", child(path, name)));
                    }
                    walk(item, value, &child(path, name), errors);
                }
            } else {
                errors.push(wrong());
            }
        }
        Shape::Array {
            item,
            min,
            max,
            unique,
            sorted,
        } => {
            if let Some(values) = value.as_array() {
                if values.len() < *min || values.len() > *max {
                    errors.push(range());
                }
                let mut seen = BTreeSet::new();
                for (i, value) in values.iter().enumerate() {
                    let path = index(path, i, value, *unique, *sorted);
                    walk(item, value, &path, errors);
                    let key = match unique {
                        Unique::None => None,
                        Unique::Value => Some(value),
                        Unique::Key(key) => value.get(key),
                    };
                    if let Some(key) = key {
                        if let Ok(bytes) = canonical::to_vec(key) {
                            if !seen.insert(bytes) {
                                let error_path = if !sorted {
                                    match unique {
                                        Unique::Key(key) => child(&path, key),
                                        _ => path,
                                    }
                                } else {
                                    path
                                };
                                errors.push(SchemaError::new(
                                    if *sorted { "PLG-3110" } else { "PLG-3107" },
                                    error_path,
                                ));
                            }
                        }
                    }
                }
            } else {
                errors.push(wrong());
            }
        }
    }
}
pub(super) fn normalize(
    schema: &Schema,
    value: &Value,
) -> Result<NormalizedSpec, Vec<SchemaError>> {
    if matches!(schema.shape, Shape::Connector) {
        return super::connector::normalize(value);
    }
    let errors = validate(schema, value);
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut result = NormalizedSpec {
        value: value.clone(),
        default_paths: Vec::new(),
    };
    defaults(schema, &mut result.value, "spec", &mut result.default_paths);
    normalize_values(schema, &mut result.value);
    let errors = validate(schema, &result.value); // Detect duplicates after duration/path normalization.
    if errors.is_empty() {
        Ok(result)
    } else {
        Err(errors)
    }
}
fn defaults(schema: &Schema, value: &mut Value, path: &str, added: &mut Vec<String>) {
    match &schema.shape {
        Shape::Object(fields) => {
            for field in fields {
                let object = value.as_object_mut().expect("validated object");
                if !object.contains_key(field.name) {
                    if let Some(default) = &field.schema.default {
                        object.insert(field.name.into(), default.clone());
                        added.push(child(path, field.name));
                    }
                }
                if let Some(value) = object.get_mut(field.name) {
                    defaults(&field.schema, value, &child(path, field.name), added);
                }
            }
        }
        Shape::Map { value: item, .. } => {
            for (key, value) in value.as_object_mut().expect("validated map") {
                defaults(item, value, &child(path, key), added);
            }
        }
        Shape::Array {
            item,
            unique,
            sorted,
            ..
        } => {
            for (i, value) in value
                .as_array_mut()
                .expect("validated array")
                .iter_mut()
                .enumerate()
            {
                let path = index(path, i, value, *unique, *sorted);
                defaults(item, value, &path, added);
            }
        }
        _ => (),
    }
}
fn compare(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::String(a), Value::String(b)) => a.encode_utf16().cmp(b.encode_utf16()),
        (Value::Number(a), Value::Number(b)) => a.as_i64().cmp(&b.as_i64()),
        _ => canonical::to_vec(a)
            .expect("validated value")
            .cmp(&canonical::to_vec(b).expect("validated value")),
    }
}
fn normalize_values(schema: &Schema, value: &mut Value) {
    match &schema.shape {
        Shape::JsonSchema => super::json_subset::normalize(value),
        Shape::Scalar(kind) => {
            *value = Value::String(kind.normalize(value.as_str().expect("validated string")))
        }
        Shape::Object(fields) => {
            for field in fields {
                if let Some(value) = value.get_mut(field.name) {
                    normalize_values(&field.schema, value);
                }
            }
        }
        Shape::Map { value: item, .. } => {
            for value in value.as_object_mut().expect("validated map").values_mut() {
                normalize_values(item, value);
            }
        }
        Shape::Array {
            item,
            unique,
            sorted,
            ..
        } => {
            let values = value.as_array_mut().expect("validated array");
            for value in values.iter_mut() {
                normalize_values(item, value);
            }
            if *sorted {
                values.sort_by(|a, b| match unique {
                    Unique::Key(key) => compare(&a[key], &b[key]),
                    _ => compare(a, b),
                });
            }
        }
        _ => (),
    }
}
