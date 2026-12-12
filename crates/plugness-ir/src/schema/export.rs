use super::{Scalar, Schema, Shape, Unique};
use serde_json::{Value, json};

/// Conditions and schema branches have their own annotations (RS-LIVE-03);
/// annotations on a parent never grant mutation rights to its children.
pub(super) fn annotate_properties(value: &mut Value) {
    for keyword in ["properties", "patternProperties"] {
        if let Some(properties) = value.get_mut(keyword).and_then(Value::as_object_mut) {
            for property in properties.values_mut() {
                if property.get("x-plugness-mutability").is_none() {
                    property["x-plugness-mutability"] = json!("immutable");
                    property["x-plugness-apply"] = json!("P4");
                }
                annotate_properties(property);
            }
        }
    }
    if let Some(definitions) = value.get_mut("$defs").and_then(Value::as_object_mut) {
        for definition in definitions.values_mut() {
            annotate_properties(definition);
        }
    }
    for keyword in ["items", "not", "if", "then", "else", "propertyNames"] {
        if let Some(child) = value.get_mut(keyword) {
            annotate_properties(child);
        }
    }
    for keyword in ["allOf", "anyOf", "oneOf", "prefixItems"] {
        if let Some(branches) = value.get_mut(keyword).and_then(Value::as_array_mut) {
            for branch in branches {
                annotate_properties(branch);
            }
        }
    }
}

pub(super) fn export(schema: &Schema) -> Value {
    let mut result = match &schema.shape {
        Shape::Connector => super::connector::export(),
        Shape::JsonObject => json!({"type":"object"}),
        Shape::BriefValue => {
            json!({"anyOf":[{"type":["string","integer","boolean"],"minimum":-crate::canonical::MAX_SAFE_INTEGER,"maximum":crate::canonical::MAX_SAFE_INTEGER},{"type":"array","items":{"type":"string"}}]})
        }
        Shape::JsonSchema => json!({"$ref":"#/$defs/jsonSchemaSubset"}),
        Shape::Boolean => json!({"type":"boolean"}),
        Shape::Primitive => {
            json!({"type":["string","integer","boolean"],"minimum":-crate::canonical::MAX_SAFE_INTEGER,"maximum":crate::canonical::MAX_SAFE_INTEGER})
        }
        Shape::Condition => json!({"$ref":"#/$defs/condition"}),
        Shape::Scalar(kind) => scalar(*kind),
        Shape::String { min, max, bytes } => {
            if *bytes {
                json!({"type":"string", "minLength": min, "maxLength": max, "x-plugness-max-utf8-bytes":max})
            } else {
                let mut value = json!({"type":"string", "minLength":min});
                if *max != usize::MAX {
                    value["maxLength"] = json!(max);
                }
                value
            }
        }
        Shape::Integer { min, max } => json!({"type":"integer", "minimum":min, "maximum":max}),
        Shape::Enum(values) => json!({"type":"string", "enum":values}),
        Shape::Object(fields) => {
            let mut properties = serde_json::Map::new();
            let mut required = Vec::new();
            for field in fields {
                properties.insert(field.name.into(), export(&field.schema));
                if field.required && field.schema.default.is_none() {
                    required.push(field.name);
                }
            }
            let mut object =
                json!({"type":"object", "additionalProperties":false, "properties":properties});
            if !required.is_empty() {
                object["required"] = json!(required);
            }
            object
        }
        Shape::Map {
            key,
            value,
            min,
            max,
        } => {
            let mut object = json!({"type":"object", "additionalProperties":false, "patternProperties":{"^[\\s\\S]*$":export(value)}, "propertyNames":scalar(*key), "minProperties":min});
            if *max != usize::MAX {
                object["maxProperties"] = json!(max);
            }
            object
        }
        Shape::Array {
            item,
            min,
            max,
            unique,
            sorted,
        } => {
            let mut array = json!({"type":"array", "items":export(item), "minItems":min});
            if *max != usize::MAX {
                array["maxItems"] = json!(max);
            }
            match unique {
                Unique::None => (),
                Unique::Value => array["uniqueItems"] = json!(true),
                Unique::Key(key) => {
                    array["uniqueItems"] = json!(true);
                    array["x-plugness-unique-key"] = json!(key);
                }
            }
            if *sorted {
                array["x-plugness-collection"] = json!("set");
            }
            array
        }
    };
    result["x-plugness-mutability"] = json!(schema.live.grade);
    result["x-plugness-apply"] = json!(schema.live.apply);
    if let Some(merge) = schema.live.merge {
        result["x-plugness-merge"] = json!(merge);
    }
    if let Some(default) = &schema.default {
        result["default"] = default.clone();
    }
    result
}
fn scalar(kind: Scalar) -> Value {
    use plugness_types::parameters::defaults;
    let name_tail = defaults::NAME_MAX_CHARS - 1;
    let name_pattern = format!("^[a-z0-9][a-z0-9-]{{0,{name_tail}}}$");
    let handle_pattern =
        format!("^[a-z0-9][a-z0-9-]{{0,{name_tail}}}@[a-z0-9][a-z0-9-]{{0,{name_tail}}}$");
    let handle_glob_pattern = format!(
        "^([a-z0-9][a-z0-9-]{{0,{name_tail}}}|\\*)@([a-z0-9][a-z0-9-]{{0,{name_tail}}}|\\*)$"
    );
    let hash_pattern = format!("^[0-9a-f]{{{}}}$", defaults::HASH_HEX_CHARS);
    let mut value = json!({"type":"string", "x-plugness-type":kind.name()});
    let pattern = match kind {
        Scalar::ConnectorTemplate | Scalar::ConnectorWholeValue => "^[^\\u0000]*$",
        Scalar::ReturnField => "^[A-Za-z_][A-Za-z0-9_.]{0,127}$",
        Scalar::EnvName => "^[A-Z_][A-Z0-9_]{0,63}$",
        Scalar::HeaderName => "^[A-Za-z][A-Za-z0-9-]{0,63}$",
        Scalar::VarName => "^[a-z][a-z0-9_]{0,63}$",
        Scalar::FileUri => "^file://.+$",
        Scalar::BriefTemplate => {
            value["minLength"] = json!(1);
            value["x-plugness-maxBytes"] =
                json!(plugness_types::parameters::defaults::BRIEF_TEMPLATE_MAX_BYTES);
            "^[^\\u0000]+$"
        }
        Scalar::HandlePattern => &handle_glob_pattern,
        Scalar::Regex => {
            value["minLength"] = json!(1);
            value["maxLength"] = json!(plugness_types::parameters::defaults::REGEX_MAX_CHARS);
            "^[^\\u0000]+$"
        }
        Scalar::MimeType => "^[a-z]+/[a-z0-9.+-]+$",
        Scalar::Semver => "^[0-9]+\\.[0-9]+\\.[0-9]+([-+][0-9A-Za-z.-]+)?$",
        Scalar::Url => "^[hH][tT][tT][pP][sS]?://[^@/?#]+([/?#].*)?$",
        Scalar::FreeKey => "^[^\\u0000]*$",
        Scalar::RuleId => "^[a-z0-9][a-z0-9_-]{0,63}$",
        Scalar::Glob => {
            value["minLength"] = json!(1);
            value["maxLength"] = json!(512);
            "^[^\\[\\]{}\\\\\\u0000]+$"
        }
        Scalar::HostPattern => {
            value["maxLength"] = json!(255);
            "^[a-z0-9.*:-]+$"
        }
        Scalar::IpOrCidr => "^[0-9a-f.:]+(/[0-9]+)?$",
        Scalar::Name | Scalar::Domain => &name_pattern,
        Scalar::Handle => &handle_pattern,
        Scalar::TaskType => "^[a-z][a-z0-9_-]{0,63}$",
        Scalar::Secret => "^secret://[a-z0-9][a-z0-9_-]{0,63}$",
        Scalar::Duration => "^[1-9][0-9]*(ms|s|m|h|d)$",
        Scalar::Money => "^(0|[1-9][0-9]*)(\\.[0-9]{1,6})?$",
        Scalar::Level => "^L[0-3]$",
        Scalar::Hash => &hash_pattern,
        Scalar::Tool => "^[^\\s\\u0000-\\u001f\\u007f-\\u009f]{1,128}$",
        Scalar::Path | Scalar::Segment => {
            value["minLength"] = json!(1);
            value["maxLength"] = json!(defaults::PROJECT_PATH_MAX_CHARS);
            "^[^\\\\\\u0000-\\u001f\\u007f-\\u009f]+$"
        }
    };
    value["pattern"] = json!(pattern);
    value
}

pub(crate) fn blueprint_document() -> Value {
    let mut result = super::blueprint::schema().json_schema();
    result["$schema"] = json!("https://json-schema.org/draft/2020-12/schema");
    result["$id"] = json!("https://plugness.dev/schema/ir/v1alpha1/Blueprint.schema.json");
    result["title"] = json!("Blueprint spec");
    result["properties"]["fence"]["allOf"] = json!([{
        "if":{"properties":{"fs":{"const":"paths"}}, "required":["fs"]},
        "then":{"required":["paths"]},
        "else":{"not":{"required":["paths"]}}
    }]);
    result
}
