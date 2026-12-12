//! Resource schema definitions shared by validation, normalization and export.
//! Schema validation alone does not authorize execution; semantic checks follow.
mod blueprint;
mod brief;
mod brief_template;
pub(crate) mod connector;
mod connector_template;
mod engine;
mod export;
mod json_subset;
mod live;
mod policy;
mod project;
mod resources;
mod scalar;
mod secrets;

pub use engine::{NormalizedSpec, SchemaError};
pub use live::{LiveField, LiveFieldError};
pub use scalar::Scalar;

/// Variables referenced by valid Brief syntax; `this` is a loop binding.
pub fn brief_variables(template: &str) -> Result<std::collections::BTreeSet<String>, &'static str> {
    brief_template::parse(template)
        .map(|tokens| {
            tokens
                .into_iter()
                .filter_map(|token| match token {
                    brief_template::Token::Variable(name)
                    | brief_template::Token::If(name)
                    | brief_template::Token::Each(name)
                        if name != "this" =>
                    {
                        Some(name.to_owned())
                    }
                    _ => None,
                })
                .collect()
        })
        .map_err(|_| "invalid Brief template")
}
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct Schema {
    shape: Shape,
    default: Option<Value>,
    live: Live,
}

#[derive(Debug, Clone)]
enum Shape {
    Connector,
    JsonObject,
    BriefValue,
    JsonSchema,
    Boolean,
    Primitive,
    Condition,
    Scalar(Scalar),
    String {
        min: usize,
        max: usize,
        bytes: bool,
    },
    Integer {
        min: i64,
        max: i64,
    },
    Enum(Vec<&'static str>),
    Object(Vec<Field>),
    Map {
        key: Scalar,
        value: Box<Schema>,
        min: usize,
        max: usize,
    },
    Array {
        item: Box<Schema>,
        min: usize,
        max: usize,
        unique: Unique,
        sorted: bool,
    },
}

#[derive(Debug, Clone, Copy)]
enum Unique {
    None,
    Value,
    Key(&'static str),
}

#[derive(Debug, Clone)]
struct Field {
    name: &'static str,
    required: bool,
    schema: Schema,
}

#[derive(Debug, Clone, Copy)]
struct Live {
    grade: &'static str,
    apply: &'static str,
    merge: Option<&'static str>,
}

impl Schema {
    /// Explain only constraints that this descriptor demonstrably violates.
    pub fn violated_bound_at_path(&self, value: &Value, path: &str) -> Option<String> {
        let segments = crate::key_path::parse(path).ok()?;
        if segments.first() != Some(&crate::key_path::Segment::Key("spec".into())) {
            return None;
        }
        let schema = engine::schema_at_path(self, value, &segments[1..])?;
        let actual = self.value_at_path(value, path)?;
        match schema.shape {
            Shape::Integer { min, max } => {
                let n = actual.as_i64()?;
                (!(min..=max).contains(&n)).then(|| format!("integer range {min}..={max}"))
            }
            Shape::String { min, max, bytes } => {
                let text = actual.as_str()?;
                if text.contains('\0') {
                    return Some("strings must not contain NUL".into());
                }
                let count = if bytes {
                    text.len()
                } else {
                    text.chars().count()
                };
                let unit = if bytes { "UTF-8 bytes" } else { "characters" };
                (!(min..=max).contains(&count)).then(|| format!("length {min}..={max} {unit}"))
            }
            Shape::Array { min, max, .. } => {
                let count = actual.as_array()?.len();
                (!(min..=max).contains(&count)).then(|| format!("array length {min}..={max}"))
            }
            Shape::Map { min, max, .. } => {
                let count = actual.as_object()?.len();
                (!(min..=max).contains(&count)).then(|| format!("map size {min}..={max}"))
            }
            _ => None,
        }
    }
    pub fn allowed_values_at_path(&self, value: &Value, path: &str) -> Option<Vec<&'static str>> {
        let segments = crate::key_path::parse(path).ok()?;
        if segments.first() != Some(&crate::key_path::Segment::Key("spec".into())) {
            return None;
        }
        match engine::schema_at_path(self, value, &segments[1..])?.shape {
            Shape::Enum(values) => Some(values),
            _ => None,
        }
    }
    pub fn expected_type_at_path(&self, value: &Value, path: &str) -> Option<&'static str> {
        let segments = crate::key_path::parse(path).ok()?;
        if segments.first() != Some(&crate::key_path::Segment::Key("spec".into())) {
            return None;
        }
        let schema = engine::schema_at_path(self, value, &segments[1..])?;
        Some(match schema.shape {
            Shape::Boolean => "boolean",
            Shape::Integer { .. } => "integer",
            Shape::Scalar(_) | Shape::String { .. } | Shape::Enum(_) => "string",
            Shape::Array { .. } => "array",
            Shape::Connector
            | Shape::JsonObject
            | Shape::Condition
            | Shape::Object(_)
            | Shape::Map { .. } => "object",
            Shape::JsonSchema => "object or boolean",
            Shape::Primitive => "string, integer or boolean",
            Shape::BriefValue => "string, integer, boolean or array of strings",
        })
    }
    /// Nearest declared sibling within two edits; ties use lexical order.
    pub fn suggest_key(&self, value: &Value, path: &str) -> Option<String> {
        let mut segments = crate::key_path::parse(path).ok()?;
        let crate::key_path::Segment::Key(key) = segments.pop()? else {
            return None;
        };
        if segments.first() != Some(&crate::key_path::Segment::Key("spec".into())) {
            return None;
        }
        let parent = engine::schema_at_path(self, value, &segments[1..])?;
        let Shape::Object(fields) = parent.shape else {
            return None;
        };
        fn distance(a: &str, b: &str) -> usize {
            let b: Vec<_> = b.chars().collect();
            let mut row: Vec<_> = (0..=b.len()).collect();
            for (i, a) in a.chars().enumerate() {
                let mut previous = row[0];
                row[0] = i + 1;
                for (j, b) in b.iter().enumerate() {
                    let old = row[j + 1];
                    row[j + 1] = (previous + usize::from(a != *b))
                        .min(row[j] + 1)
                        .min(old + 1);
                    previous = old;
                }
            }
            row[b.len()]
        }
        fields
            .iter()
            .map(|field| (distance(&key, field.name), field.name))
            .filter(|(distance, _)| *distance <= 2)
            .min()
            .map(|(_, name)| name.into())
    }
    /// Resolve spec paths using declared list/set semantics; absent values return None.
    pub fn value_at_path<'a>(&self, value: &'a Value, path: &str) -> Option<&'a Value> {
        let segments = crate::key_path::parse(path).ok()?;
        if segments.first() != Some(&crate::key_path::Segment::Key("spec".into())) {
            return None;
        }
        engine::value_at_path(Some(self), value, &segments[1..])
    }
    /// Inspect validated specs, preserving typed exemptions and source paths.
    pub fn secret_findings(&self, value: &Value) -> Vec<(String, &'static str)> {
        secrets::scan(self, value)
    }
    /// Rewrites scalar-set selectors according to their declared scalar type.
    pub fn normalize_origin_path(
        &self,
        value: &Value,
        path: &str,
    ) -> Result<String, crate::key_path::InvalidPath> {
        engine::normalize_origin_path(self, value, path)
    }
    /// Leaf paths for structurally valid values, using schema-defined set keys.
    pub fn leaf_paths(&self, value: &Value) -> Result<Vec<String>, Vec<SchemaError>> {
        let errors = self.validate(value);
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(engine::leaf_paths(self, value))
    }
    fn new(shape: Shape) -> Self {
        Self {
            shape,
            default: None,
            live: Live {
                grade: "immutable",
                apply: "P4",
                merge: None,
            },
        }
    }
    fn default(mut self, value: Value) -> Self {
        self.default = Some(value);
        self
    }
    fn live(
        mut self,
        grade: &'static str,
        apply: &'static str,
        merge: Option<&'static str>,
    ) -> Self {
        let valid = match grade {
            "immutable" => apply == "P4" && merge.is_none(),
            "free" => matches!(apply, "P1" | "P2" | "P3") && merge.is_none(),
            "approval" => {
                apply == "P2"
                    && merge.is_none_or(|m| {
                        plugness_types::parameters::defaults::LIVE_MERGE_VALUES.contains(&m)
                    })
            }
            "tighten" => {
                matches!(apply, "P1" | "P2" | "P3")
                    && merge.is_some_and(|m| {
                        plugness_types::parameters::defaults::LIVE_MERGE_VALUES.contains(&m)
                    })
            }
            _ => false,
        };
        assert!(
            valid,
            "invalid Live schema annotation combination (RS-LIVE-04)"
        );
        self.live = Live {
            grade,
            apply,
            merge,
        };
        self
    }
    pub fn validate(&self, value: &Value) -> Vec<SchemaError> {
        engine::validate(self, value)
    }
    pub fn normalize(&self, value: &Value) -> Result<NormalizedSpec, Vec<SchemaError>> {
        engine::normalize(self, value)
    }
    pub fn json_schema(&self) -> Value {
        export::export(self)
    }
}

#[test]
fn live_annotations_enforce_merge_vocabulary_and_grade_constraints() {
    for merge in ["intersect", "min", "max", "stricter", "union"] {
        for (grade, apply) in [
            ("approval", "P2"),
            ("tighten", "P1"),
            ("tighten", "P2"),
            ("tighten", "P3"),
        ] {
            let schema = integer(0, 10).live(grade, apply, Some(merge)).json_schema();
            assert_eq!(schema["x-plugness-merge"], merge);
        }
    }
    for (grade, apply, merge) in [
        ("tighten", "P1", None),
        ("tighten", "P4", Some("min")),
        ("approval", "P1", Some("min")),
        ("approval", "P2", Some("replace")),
        ("tighten", "P2", Some("deep")),
        ("free", "P2", Some("union")),
        ("immutable", "P4", Some("min")),
    ] {
        assert!(std::panic::catch_unwind(|| integer(0, 10).live(grade, apply, merge)).is_err());
    }
}

#[test]
fn bounds_explain_actual_violations_and_respect_utf8_units() {
    let schema = object(vec![
        field("count", integer(1, 4)),
        field("text", string(1, 3)),
    ]);
    let value = serde_json::json!({"count":5,"text":"abcd"});
    assert_eq!(
        schema
            .violated_bound_at_path(&value, "spec.count")
            .as_deref(),
        Some("integer range 1..=4")
    );
    assert!(
        schema
            .violated_bound_at_path(&value, "spec.text")
            .unwrap()
            .contains("length")
    );
    let valid = serde_json::json!({"count":4,"text":"ok"});
    assert!(
        schema
            .violated_bound_at_path(&valid, "spec.count")
            .is_none()
    );
    assert!(schema.violated_bound_at_path(&valid, "spec.text").is_none());
    let byte_schema = Schema::new(Shape::String {
        min: 1,
        max: 3,
        bytes: true,
    });
    let character_schema = Schema::new(Shape::String {
        min: 1,
        max: 3,
        bytes: false,
    });
    let text = serde_json::json!("한글");
    assert!(
        byte_schema
            .violated_bound_at_path(&text, "spec")
            .unwrap()
            .contains("UTF-8 bytes")
    );
    assert!(
        character_schema
            .violated_bound_at_path(&text, "spec")
            .is_none()
    );
}

fn field(name: &'static str, schema: Schema) -> Field {
    Field {
        name,
        schema,
        required: false,
    }
}
fn required(name: &'static str, schema: Schema) -> Field {
    Field {
        name,
        schema,
        required: true,
    }
}
fn scalar(kind: Scalar) -> Schema {
    Schema::new(Shape::Scalar(kind))
}
fn object(fields: Vec<Field>) -> Schema {
    Schema::new(Shape::Object(fields))
}
fn string(min: usize, max: usize) -> Schema {
    Schema::new(Shape::String {
        min,
        max,
        bytes: false,
    })
}
fn bytes(min: usize, max: usize) -> Schema {
    Schema::new(Shape::String {
        min,
        max,
        bytes: true,
    })
}
fn integer(min: i64, max: i64) -> Schema {
    Schema::new(Shape::Integer { min, max })
}
fn enumeration(values: &[&'static str]) -> Schema {
    Schema::new(Shape::Enum(values.to_vec()))
}
fn array(item: Schema, min: usize, max: usize, unique: Unique, sorted: bool) -> Schema {
    Schema::new(Shape::Array {
        item: Box::new(item),
        min,
        max,
        unique,
        sorted,
    })
}
fn set(item: Schema, max: usize) -> Schema {
    array(item, 0, max, Unique::Value, true)
}
fn map(key: Scalar, value: Schema) -> Schema {
    Schema::new(Shape::Map {
        key,
        value: Box::new(value),
        min: 0,
        max: usize::MAX,
    })
}

/// None means this kind's spec implementation has not been completed. Callers
/// must not treat it as an unconstrained or successfully validated resource.
pub fn resource_schema(kind: &str) -> Option<Schema> {
    match kind {
        "Connector" => Some(Schema::new(Shape::Connector)),
        "Brief" => Some(brief::schema()),
        "Blueprint" => Some(blueprint::schema()),
        "Policy" => Some(policy::schema()),
        "Project" => Some(project::schema()),
        "Shield" => Some(resources::shield()),
        "Operations" => Some(resources::operations()),
        "Watch" => Some(resources::watch()),
        "Extension" => Some(resources::extension()),
        "Check" => Some(resources::check()),
        "Routes" => Some(resources::routes()),
        "Egress" => Some(resources::egress()),
        "Budget" => Some(resources::budget()),
        "Knowledge" => Some(resources::knowledge()),
        "Cache" => Some(resources::cache()),
        _ => None,
    }
}

/// Field descriptors only. Connector cross-field and template checks are not
/// yet integrated; this must not be used as an authorization validator.
pub fn connector_branch_schema(kind: &str) -> Option<Schema> {
    connector::branch(kind)
}

/// Supplemental Connector field relationships; not complete resource validation.
pub fn connector_field_conditions(spec: &Value) -> Vec<SchemaError> {
    connector::conditions(spec)
}

/// Export supported resource specs. Custom x-plugness constraints supplement
/// JSON Schema for UTF-8 byte limits, portable paths and keyed uniqueness.
pub fn schema_document(kind: &str) -> Result<Value, UnsupportedKind> {
    match kind {
        "Blueprint" => Ok(export::blueprint_document()),
        _ => {
            let mut value = resource_schema(kind)
                .ok_or_else(|| UnsupportedKind(kind.into()))?
                .json_schema();
            value["$schema"] = serde_json::json!("https://json-schema.org/draft/2020-12/schema");
            value["$id"] = serde_json::json!(format!(
                "https://plugness.dev/schema/ir/v1alpha1/{kind}.schema.json"
            ));
            value["title"] = serde_json::json!(format!("{kind} spec"));
            if kind == "Budget" {
                value["properties"]["limits"]["minProperties"] = serde_json::json!(1);
            }
            if matches!(kind, "Policy" | "Project") {
                value["$defs"] = policy::definitions();
            }
            if matches!(kind, "Check" | "Connector") {
                value["$defs"] = json_subset::definitions();
            }
            if kind == "Project" {
                project::export_conditions(&mut value);
            }
            resources::export_conditions(kind, &mut value);
            if kind == "Brief" {
                brief::export_conditions(&mut value);
            }
            Ok(value)
        }
    }
    .map(|mut value| {
        export::annotate_properties(&mut value);
        value
    })
}

pub fn validate_spec(
    kind: &str,
    name: &str,
    spec: &Value,
) -> Result<Vec<SchemaError>, UnsupportedKind> {
    let schema = resource_schema(kind).ok_or_else(|| UnsupportedKind(kind.into()))?;
    let mut errors = schema.validate(spec);
    if kind == "Blueprint" {
        blueprint::conditions(name, spec, &mut errors);
    }
    resources::conditions(kind, spec, &mut errors);
    if kind == "Brief" {
        brief::conditions(spec, &mut errors);
    }
    if kind == "Project" {
        project::conditions(spec, &mut errors);
    }
    Ok(errors)
}

/// Context-dependent Blueprint defaults are supplied by the already-normalized
/// Project. This function is not a whole-document schema or semantic validator.
pub fn normalize_blueprint(
    name: &str,
    spec: &Value,
    project: &Value,
) -> Result<NormalizedSpec, Vec<SchemaError>> {
    let errors = validate_spec("Blueprint", name, spec).expect("Blueprint schema exists");
    if !errors.is_empty() {
        return Err(errors);
    }
    blueprint::normalize(name, spec, project)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedKind(pub String);

#[derive(Debug, Clone)]
pub enum NormalizeError {
    Unsupported(UnsupportedKind),
    Invalid(Vec<SchemaError>),
}

pub fn normalize_spec(
    kind: &str,
    name: &str,
    spec: &Value,
    project: &Value,
) -> Result<NormalizedSpec, NormalizeError> {
    if kind == "Blueprint" {
        return normalize_blueprint(name, spec, project).map_err(NormalizeError::Invalid);
    }
    let mut errors = validate_spec(kind, name, spec).map_err(NormalizeError::Unsupported)?;
    if name.parse::<plugness_types::Name>().is_err() {
        errors.push(SchemaError::new("PLG-3108", "name"));
    }
    if !errors.is_empty() {
        return Err(NormalizeError::Invalid(errors));
    }
    let mut normalized = resource_schema(kind)
        .expect("supported schema")
        .normalize(spec)
        .map_err(NormalizeError::Invalid)?;
    resources::dependent_defaults(kind, name, &mut normalized);
    if kind == "Brief" {
        brief::defaults(&mut normalized);
    }
    let errors = validate_spec(kind, name, &normalized.value).expect("supported schema");
    if !errors.is_empty() {
        return Err(NormalizeError::Invalid(errors));
    }
    Ok(normalized)
}
