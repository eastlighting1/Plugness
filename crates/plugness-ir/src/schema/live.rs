//! Descriptor-based checks for a single Live override; not Live authorization.
use super::{Schema, SchemaError, Shape, engine};
use crate::key_path::{self, Segment};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveField {
    pub grade: &'static str,
    pub apply: &'static str,
    pub merge: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveFieldError {
    InvalidPath,
    UnknownPath,
    MissingStart,
    Immutable,
    /// The proposal could not be reconstructed using the actual descriptor.
    AncestorConstraint,
    ConflictingPaths {
        first: String,
        second: String,
    },
    InvalidValue(Vec<SchemaError>),
}

impl Schema {
    /// Construct and descriptor-validate a combined proposal without authorizing
    /// it. Every path resolves against the same start, never an earlier override.
    pub fn apply_live_values(
        &self,
        start: &Value,
        values: &BTreeMap<String, Value>,
    ) -> Result<Value, LiveFieldError> {
        let mut resolved: Vec<(&str, Vec<Location>, &Value)> = Vec::new();
        for (path, proposed) in values {
            self.live_field_at_path(start, path)?;
            let (schema, _) = self.live_descriptor(start, path)?;
            let mut errors = engine::validate(&schema, proposed);
            for error in &mut errors {
                if let Some(suffix) = error.key_path.strip_prefix("spec") {
                    error.key_path = format!("{path}{suffix}");
                }
            }
            if !errors.is_empty() {
                return Err(LiveFieldError::InvalidValue(errors));
            }
            let segments = key_path::parse(path).map_err(|_| LiveFieldError::InvalidPath)?;
            let route =
                locate(self, start, &segments[1..]).ok_or(LiveFieldError::AncestorConstraint)?;
            for (other_path, other_route, _) in &resolved {
                if route.starts_with(other_route) || other_route.starts_with(&route) {
                    return Err(LiveFieldError::ConflictingPaths {
                        first: (*other_path).to_owned(),
                        second: path.clone(),
                    });
                }
            }
            resolved.push((path, route, proposed));
        }
        let mut candidate = start.clone();
        for (_, route, proposed) in resolved {
            let mut target = &mut candidate;
            for location in route {
                target = match location {
                    Location::Key(key) => target.get_mut(&key),
                    Location::Index(index) => target.get_mut(index),
                }
                .ok_or(LiveFieldError::AncestorConstraint)?;
            }
            *target = proposed.clone();
        }
        let errors = engine::validate(self, &candidate);
        if !errors.is_empty() {
            return Err(LiveFieldError::InvalidValue(errors));
        }
        Ok(candidate)
    }

    /// Read explicit annotations only. The caller supplies a validated start spec.
    pub fn live_field_at_path(
        &self,
        start: &Value,
        path: &str,
    ) -> Result<LiveField, LiveFieldError> {
        let (schema, _) = self.live_descriptor(start, path)?;
        if schema.live.grade == "immutable" {
            return Err(LiveFieldError::Immutable);
        }
        Ok(LiveField {
            grade: schema.live.grade,
            apply: schema.live.apply,
            merge: schema.live.merge,
        })
    }

    /// Validate an override against its actual field descriptor, without defaults.
    /// This does not evaluate tighten ordering, approvals, or effective merging.
    pub fn validate_live_value(
        &self,
        start: &Value,
        path: &str,
        proposed: &Value,
    ) -> Result<LiveField, LiveFieldError> {
        let field = self.live_field_at_path(start, path)?;
        let (schema, _) = self.live_descriptor(start, path)?;
        let mut errors = engine::validate(&schema, proposed);
        for error in &mut errors {
            if let Some(suffix) = error.key_path.strip_prefix("spec") {
                error.key_path = format!("{path}{suffix}");
            }
        }
        if !errors.is_empty() {
            return Err(LiveFieldError::InvalidValue(errors));
        }
        let segments = key_path::parse(path).map_err(|_| LiveFieldError::InvalidPath)?;
        let mut candidate = start.clone();
        replace(self, &mut candidate, &segments[1..], proposed)
            .ok_or(LiveFieldError::AncestorConstraint)?;
        let errors = engine::validate(self, &candidate);
        if !errors.is_empty() {
            return Err(LiveFieldError::InvalidValue(errors));
        }
        Ok(field)
    }

    fn live_descriptor(&self, start: &Value, path: &str) -> Result<(Schema, bool), LiveFieldError> {
        let segments = key_path::parse(path).map_err(|_| LiveFieldError::InvalidPath)?;
        if segments.first() != Some(&Segment::Key("spec".into())) {
            return Err(LiveFieldError::InvalidPath);
        }
        let collection_child = classify(self, Some(start), &segments[1..], false)?;
        let schema = engine::schema_at_path(self, start, &segments[1..])
            .ok_or(LiveFieldError::MissingStart)?;
        Ok((schema, collection_child))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Location {
    Key(String),
    Index(usize),
}

// A concrete route is typed: a map key "0" is not array index 0, and a
// numeric identity selector is never assumed to be a positional selector.
fn locate(schema: &Schema, value: &Value, segments: &[Segment]) -> Option<Vec<Location>> {
    if matches!(schema.shape, Shape::Connector) {
        let branch = super::connector::branch(value.get("type")?.as_str()?)?;
        return locate(&branch, value, segments);
    }
    let Some(segment) = segments.first() else {
        return Some(Vec::new());
    };
    let selected = engine::value_at_path(Some(schema), value, &segments[..1])?;
    let (child, location) = match (&schema.shape, segment) {
        (Shape::Object(fields), Segment::Key(key)) => (
            &fields.iter().find(|f| f.name == key)?.schema,
            Location::Key(key.clone()),
        ),
        (Shape::Map { value: child, .. }, Segment::Key(key)) => {
            (child.as_ref(), Location::Key(key.clone()))
        }
        (Shape::Array { item, .. }, Segment::Selector(_)) => {
            let index = value
                .as_array()?
                .iter()
                .position(|v| std::ptr::eq(v, selected))?;
            (item.as_ref(), Location::Index(index))
        }
        _ => return None,
    };
    let mut route = vec![location];
    route.extend(locate(child, selected, &segments[1..])?);
    Some(route)
}

// Select with the same engine used for reads, then replace in a private copy.
// Revalidating the entire copy retains ancestor uniqueness and object rules.
fn replace(
    schema: &Schema,
    value: &mut Value,
    segments: &[Segment],
    proposed: &Value,
) -> Option<()> {
    if matches!(schema.shape, Shape::Connector) {
        let branch = super::connector::branch(value.get("type")?.as_str()?)?;
        return replace(&branch, value, segments, proposed);
    }
    let Some(segment) = segments.first() else {
        *value = proposed.clone();
        return Some(());
    };
    match (&schema.shape, segment) {
        (Shape::Object(fields), Segment::Key(key)) => {
            let child = &fields.iter().find(|f| f.name == key)?.schema;
            replace(child, value.get_mut(key)?, &segments[1..], proposed)
        }
        (Shape::Map { value: child, .. }, Segment::Key(key)) => {
            replace(child, value.get_mut(key)?, &segments[1..], proposed)
        }
        (Shape::Array { item, .. }, Segment::Selector(_)) => {
            let selected = engine::value_at_path(Some(schema), value, &segments[..1])?;
            let index = value
                .as_array()?
                .iter()
                .position(|v| std::ptr::eq(v, selected))?;
            replace(
                item,
                value.as_array_mut()?.get_mut(index)?,
                &segments[1..],
                proposed,
            )
        }
        _ => None,
    }
}

// Walk descriptors even after a missing value, distinguishing undeclared paths
// from declared optional fields without a start value. Connector dispatch needs
// an actual discriminator; no branch is guessed in its absence.
fn classify(
    schema: &Schema,
    value: Option<&Value>,
    segments: &[Segment],
    collection_child: bool,
) -> Result<bool, LiveFieldError> {
    if matches!(schema.shape, Shape::Connector) {
        let kind = value
            .and_then(|v| v.get("type"))
            .and_then(Value::as_str)
            .ok_or(LiveFieldError::MissingStart)?;
        let branch = super::connector::branch(kind).ok_or(LiveFieldError::UnknownPath)?;
        return classify(&branch, value, segments, collection_child);
    }
    let Some(segment) = segments.first() else {
        return value
            .map(|_| collection_child)
            .ok_or(LiveFieldError::MissingStart);
    };
    let (child, collection_child) = match (&schema.shape, segment) {
        (Shape::Object(fields), Segment::Key(key)) => (
            &fields
                .iter()
                .find(|f| f.name == key)
                .ok_or(LiveFieldError::UnknownPath)?
                .schema,
            collection_child,
        ),
        (Shape::Map { key, value, .. }, Segment::Key(name)) if key.valid(name) => {
            (value.as_ref(), true)
        }
        (Shape::Array { item, .. }, Segment::Selector(_)) => (item.as_ref(), true),
        _ => return Err(LiveFieldError::UnknownPath),
    };
    let child_value = value.and_then(|v| engine::value_at_path(Some(schema), v, &segments[..1]));
    classify(child, child_value, &segments[1..], collection_child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn identity_collection() -> Schema {
        use super::super::{Unique, array, field, integer, object, string};
        object(vec![field(
            "items",
            array(
                object(vec![
                    field("id", string(1, 30).live("free", "P1", None)),
                    field("n", integer(0, 99).live("free", "P1", None)),
                ]),
                0,
                10,
                Unique::Key("id"),
                true,
            )
            .live("free", "P1", None),
        )])
    }

    #[test]
    fn combined_values_preserve_uniqueness_and_start_identity() {
        let schema = identity_collection();
        let start = json!({"items":[{"id":"1","n":10},{"id":"0","n":20}]});
        let collision = BTreeMap::from([
            ("spec.items[0].id".into(), json!("same")),
            ("spec.items[1].id".into(), json!("same")),
        ]);
        assert!(matches!(
            schema.apply_live_values(&start, &collision),
            Err(LiveFieldError::InvalidValue(_))
        ));
        let swap = BTreeMap::from([
            ("spec.items[0].id".into(), json!("1")),
            ("spec.items[1].id".into(), json!("0")),
            ("spec.items[0].n".into(), json!(99)),
        ]);
        let result = schema.apply_live_values(&start, &swap).unwrap();
        assert_eq!(
            result,
            json!({"items":[{"id":"0","n":10},{"id":"1","n":99}]})
        );
        assert_eq!(start["items"][1]["n"], json!(20));
    }

    #[test]
    fn combined_values_reject_overlaps_and_selector_aliases() {
        let schema = identity_collection();
        let start = json!({"items":[{"id":"a b","n":1}]});
        let overlap = BTreeMap::from([
            ("spec.items".into(), start["items"].clone()),
            ("spec.items[\"a b\"].n".into(), json!(2)),
        ]);
        assert!(matches!(
            schema.apply_live_values(&start, &overlap),
            Err(LiveFieldError::ConflictingPaths { .. })
        ));
        let alias = BTreeMap::from([
            (r#"spec.items["a b"].n"#.into(), json!(2)),
            (r#"spec.items["a\u0020b"].n"#.into(), json!(3)),
        ]);
        assert!(matches!(
            schema.apply_live_values(&start, &alias),
            Err(LiveFieldError::ConflictingPaths { .. })
        ));
        assert_eq!(
            schema.apply_live_values(&start, &BTreeMap::new()).unwrap(),
            start
        );
    }

    #[test]
    fn real_descriptors_and_value_bounds() {
        let schema = super::super::resource_schema("Egress").unwrap();
        let start = json!({"allow":["example.com"],"max_response_bytes":1024,"requires":"L1"});
        let field = schema
            .validate_live_value(&start, "spec.max_response_bytes", &json!(1))
            .unwrap();
        assert_eq!(
            field,
            LiveField {
                grade: "tighten",
                apply: "P1",
                merge: Some("min")
            }
        );
        assert!(matches!(
            schema.validate_live_value(&start, "spec.max_response_bytes", &json!(0)),
            Err(LiveFieldError::InvalidValue(_))
        ));
        assert!(matches!(
            schema.validate_live_value(
                &start,
                "spec.allow",
                &json!(["example.com", "example.com"])
            ),
            Err(LiveFieldError::InvalidValue(_))
        ));
        assert_eq!(
            schema.live_field_at_path(&start, "spec.requires"),
            Err(LiveFieldError::Immutable)
        );
    }

    #[test]
    fn blueprint_delegate_uses_identity_selector() {
        let schema = super::super::resource_schema("Blueprint").unwrap();
        let start = json!({"instructions":"Work","tools":[],"delegate":[{"to":"child","tools":["Read","Write"]}]});
        assert_eq!(
            schema
                .validate_live_value(&start, "spec.delegate[child].tools", &json!(["Read"]))
                .unwrap()
                .merge,
            Some("intersect")
        );
        assert_eq!(
            schema.live_field_at_path(&start, "spec.delegate[child].to"),
            Err(LiveFieldError::Immutable)
        );
        assert_eq!(
            schema.live_field_at_path(&start, "spec.delegate[absent].tools"),
            Err(LiveFieldError::MissingStart)
        );
    }

    #[test]
    fn absent_unknown_and_invalid_are_distinct() {
        let schema = super::super::resource_schema("Budget").unwrap();
        let start = json!({"limits":{}});
        assert_eq!(
            schema.live_field_at_path(&start, "spec.limits.task_usd"),
            Err(LiveFieldError::MissingStart)
        );
        assert_eq!(
            schema.live_field_at_path(&start, "spec.limits.nonexistent"),
            Err(LiveFieldError::UnknownPath)
        );
        assert_eq!(
            schema.live_field_at_path(&json!({}), "spec.limits.nonexistent"),
            Err(LiveFieldError::UnknownPath)
        );
        assert_eq!(
            schema.live_field_at_path(&start, "limits.task_usd"),
            Err(LiveFieldError::InvalidPath)
        );
    }

    #[test]
    fn annotations_do_not_inherit_and_collections_cannot_be_bypassed() {
        use super::super::{Unique, array, field, integer, object};
        let schema = object(vec![
            field(
                "items",
                array(
                    object(vec![field("n", integer(1, 9).live("free", "P1", None))]),
                    1,
                    3,
                    Unique::Key("n"),
                    false,
                )
                .live("tighten", "P1", Some("intersect")),
            ),
            field(
                "parent",
                object(vec![field("n", integer(1, 9))]).live("free", "P1", None),
            ),
        ]);
        let start = json!({"items":[{"n":1},{"n":2}],"parent":{"n":1}});
        assert!(
            schema
                .validate_live_value(&start, "spec.items[0].n", &json!(3))
                .is_ok()
        );
        assert!(matches!(
            schema.validate_live_value(&start, "spec.items[0].n", &json!(2)),
            Err(LiveFieldError::InvalidValue(_))
        ));
        assert_eq!(start["items"][0]["n"], json!(1));
        assert_eq!(
            schema.live_field_at_path(&start, "spec.parent.n"),
            Err(LiveFieldError::Immutable)
        );
        let budget = super::super::resource_schema("Budget").unwrap();
        assert_eq!(
            budget
                .live_field_at_path(
                    &json!({"limits":{"task_usd":"1.00"}}),
                    "spec.limits.task_usd"
                )
                .unwrap()
                .grade,
            "approval"
        );
    }
}
