use super::*;
use serde_json::json;

use plugness_types::parameters::defaults::BRIEF_REQUIRED as REQUIRED;
const TEMPLATE_FIELDS: [&str; 5] = ["required", "optional", "types", "template", "references"];

pub(super) fn schema() -> Schema {
    object(vec![
        field("required", set(scalar(Scalar::VarName), 64)),
        field("optional", set(scalar(Scalar::VarName), usize::MAX)),
        field(
            "types",
            map(
                Scalar::VarName,
                enumeration(&["string", "integer", "boolean", "list"]),
            ),
        ),
        field("template", scalar(Scalar::BriefTemplate)),
        field(
            "references",
            array(scalar(Scalar::FileUri), 0, usize::MAX, Unique::None, false),
        ),
        field("from", scalar(Scalar::Name)),
        field(
            "values",
            map(Scalar::VarName, Schema::new(Shape::BriefValue)),
        ),
    ])
}

pub(super) fn conditions(spec: &Value, errors: &mut Vec<SchemaError>) {
    let Some(obj) = spec.as_object() else {
        return;
    };
    let template = TEMPLATE_FIELDS.iter().any(|k| obj.contains_key(*k));
    let instance = obj.contains_key("from") || obj.contains_key("values");
    if template == instance {
        errors.push(SchemaError::new("PLG-3114", "spec"));
        return;
    }
    for field in if instance {
        &["from", "values"][..]
    } else {
        &["template"][..]
    } {
        if !obj.contains_key(*field) {
            errors.push(SchemaError::new("PLG-3105", format!("spec.{field}")));
        }
    }
    if !template {
        return;
    }
    let required: Vec<&str> = spec
        .get("required")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_else(|| REQUIRED.to_vec());
    if REQUIRED.iter().any(|name| !required.contains(name)) {
        errors.push(SchemaError::new("PLG-3115", "spec.required"));
    }
    if let Some(optional) = spec.get("optional").and_then(Value::as_array) {
        for name in optional.iter().filter_map(Value::as_str) {
            if required.contains(&name) {
                errors.push(SchemaError::new(
                    "PLG-3115",
                    format!("spec.optional[{name}]"),
                ));
            }
        }
    }
}

pub(super) fn defaults(result: &mut NormalizedSpec) {
    if result.value.get("template").is_none() {
        return;
    }
    let obj = result.value.as_object_mut().expect("validated object");
    for (key, value) in [
        ("required", json!(REQUIRED)),
        ("optional", json!([])),
        ("references", json!([])),
        ("types", json!({})),
    ] {
        if !obj.contains_key(key) {
            obj.insert(key.into(), value);
            result.default_paths.push(format!("spec.{key}"));
        }
    }
    let types = obj.get_mut("types").unwrap().as_object_mut().unwrap();
    for &name in REQUIRED {
        if !types.contains_key(name) {
            types.insert(
                name.into(),
                json!(if name == "done_criteria" {
                    "list"
                } else {
                    "string"
                }),
            );
            result.default_paths.push(format!("spec.types.{name}"));
        }
    }
}

pub(super) fn export_conditions(value: &mut Value) {
    value["oneOf"] = json!([
        {"required":["template"], "not":{"anyOf":[{"required":["from"]},{"required":["values"]}]}},
        {"required":["from","values"], "not":{"anyOf":TEMPLATE_FIELDS.map(|name| json!({"required":[name]}))}}
    ]);
    value["properties"]["required"]["x-plugness-required-members"] = json!(REQUIRED);
    value["properties"]["required"]["allOf"] = json!(
        REQUIRED
            .iter()
            .map(|name| json!({"contains":{"const":name}}))
            .collect::<Vec<_>>()
    );
    value["oneOf"][0]["properties"] = json!({
        "required":{"default":REQUIRED},
        "optional":{"default":[]},
        "references":{"default":[]},
        "types":{"default":{"base_commit":"string","done_criteria":"list","goal":"string","task_id":"string"},"x-plugness-default-merge":"deep"}
    });
    value["properties"]["optional"]["x-plugness-disjoint-with"] = json!("required");
}
