//! Pure reserved control decoding; no issuer authentication or host actions.
use crate::canonical::MAX_SAFE_INTEGER;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Annex E PD-E07; no corresponding generated defaults constant exists yet.
pub const STEER_MAX_BYTES: usize = 2048;
pub const MAX_DIRECTIVES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    UnknownControl,
    WrongType,
    InvalidDirective,
    DuplicateDirective,
    BoundExceeded,
    StopReset,
    UnsupportedClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    pub id: String,
    pub text: String,
    pub rev: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Controls {
    stop: Option<bool>,
    pause: Option<bool>,
    steer: Option<Vec<Directive>>,
    class: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveControls {
    pub stop: bool,
    pub pause: bool,
    /// Raw operator data; rendering must escape it before prompt insertion.
    pub steer: Vec<Directive>,
    /// Class objects are not interpreted or authorized by this module.
    pub class_pending: bool,
}

impl Controls {
    /// Uninterpreted class data; this is never an effective authorized class.
    pub fn pending_class(&self) -> Option<&Value> {
        self.class.as_ref()
    }

    /// Accepts the values map; resource keys are left to Live Schema validation.
    pub fn decode(values: &BTreeMap<String, Value>) -> Result<Self, Error> {
        let mut controls = Self::default();
        for (key, value) in values {
            match key.as_str() {
                "control.stop" => controls.stop = Some(value.as_bool().ok_or(Error::WrongType)?),
                "control.pause" => controls.pause = Some(value.as_bool().ok_or(Error::WrongType)?),
                "control.steer" => controls.steer = Some(directives(value)?),
                "control.class" => {
                    if !value.is_object() {
                        return Err(Error::WrongType);
                    }
                    validate_class(value)?;
                    controls.class = Some(value.clone());
                }
                _ if key.starts_with("control.") => return Err(Error::UnknownControl),
                _ => {}
            }
        }
        Ok(controls)
    }
}

/// Scope association must already have been checked by the caller.
pub fn effective(
    start: &Controls,
    domain: Option<&Controls>,
    session: Option<&Controls>,
) -> EffectiveControls {
    // RT-DEC-03 explicitly says session OR Domain, overriding generic selection.
    let stop = start.stop.unwrap_or(false)
        || domain.and_then(|c| c.stop).unwrap_or(false)
        || session.and_then(|c| c.stop).unwrap_or(false);
    let pause = start.pause.unwrap_or(false)
        || session
            .and_then(|c| c.pause)
            .or_else(|| domain.and_then(|c| c.pause))
            .unwrap_or(false);
    let steer = session
        .and_then(|c| c.steer.as_ref())
        .or_else(|| domain.and_then(|c| c.steer.as_ref()))
        .or(start.steer.as_ref())
        .cloned()
        .unwrap_or_default();
    let class_pending = start.class.is_some()
        || domain.is_some_and(|c| c.class.is_some())
        || session.is_some_and(|c| c.class.is_some());
    EffectiveControls {
        stop,
        pause,
        steer,
        class_pending,
    }
}

/// Value validation only. Success does not authorize a write or implement resume.
pub fn validate_write(key: &str, value: &Value) -> Result<(), Error> {
    if !matches!(
        key,
        "control.stop" | "control.pause" | "control.steer" | "control.class"
    ) {
        return Err(Error::UnknownControl);
    }
    if key == "control.class" {
        return if value.is_object() {
            Err(Error::UnsupportedClass)
        } else {
            Err(Error::WrongType)
        };
    }
    // Borrow and validate directly to avoid copying unbounded untrusted values.
    match key {
        "control.stop" => match value.as_bool() {
            Some(true) => Ok(()),
            Some(false) => Err(Error::StopReset),
            None => Err(Error::WrongType),
        },
        "control.pause" => value.as_bool().map(|_| ()).ok_or(Error::WrongType),
        "control.steer" => directives(value).map(|_| ()),
        _ => unreachable!("reserved key checked above"),
    }
}

fn validate_class(value: &Value) -> Result<(), Error> {
    fn visit(
        value: &Value,
        depth: usize,
        nodes: &mut usize,
        bytes: &mut usize,
    ) -> Result<(), Error> {
        *nodes += 1;
        if depth > 32 || *nodes > 4096 {
            return Err(Error::BoundExceeded);
        }
        match value {
            Value::String(text) => {
                *bytes = bytes.checked_add(text.len()).ok_or(Error::BoundExceeded)?
            }
            Value::Array(values) => {
                for child in values {
                    visit(child, depth + 1, nodes, bytes)?;
                }
            }
            Value::Object(values) => {
                for (key, child) in values {
                    *bytes = bytes.checked_add(key.len()).ok_or(Error::BoundExceeded)?;
                    if *bytes > 65_536 {
                        return Err(Error::BoundExceeded);
                    }
                    visit(child, depth + 1, nodes, bytes)?;
                }
            }
            _ => {}
        }
        if *bytes > 65_536 {
            return Err(Error::BoundExceeded);
        }
        Ok(())
    }
    visit(value, 0, &mut 0, &mut 0)?;
    if crate::canonical::to_vec(value)
        .map_err(|_| Error::WrongType)?
        .len()
        > 65_536
    {
        return Err(Error::BoundExceeded);
    }
    Ok(())
}

fn directives(value: &Value) -> Result<Vec<Directive>, Error> {
    let array = value.as_array().ok_or(Error::WrongType)?;
    if array.len() > MAX_DIRECTIVES {
        return Err(Error::BoundExceeded);
    }
    let mut seen = BTreeSet::new();
    let mut parsed = Vec::with_capacity(array.len());
    for entry in array {
        let object = entry.as_object().ok_or(Error::InvalidDirective)?;
        if object.len() != 3
            || !["id", "text", "rev"]
                .iter()
                .all(|key| object.contains_key(*key))
        {
            return Err(Error::InvalidDirective);
        }
        let id = object["id"].as_str().ok_or(Error::InvalidDirective)?;
        let suffix = id.strip_prefix("steer-").ok_or(Error::InvalidDirective)?;
        if suffix.is_empty()
            || suffix.len() > 16
            || suffix.starts_with('0')
            || !suffix.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(Error::InvalidDirective);
        }
        let number = suffix.parse::<u64>().map_err(|_| Error::InvalidDirective)?;
        if number > MAX_SAFE_INTEGER as u64 {
            return Err(Error::InvalidDirective);
        }
        if !seen.insert(number) {
            return Err(Error::DuplicateDirective);
        }
        let text = object["text"].as_str().ok_or(Error::InvalidDirective)?;
        if text.len() > STEER_MAX_BYTES {
            return Err(Error::BoundExceeded);
        }
        let rev = object["rev"]
            .as_u64()
            .filter(|v| *v > 0 && *v <= MAX_SAFE_INTEGER as u64)
            .ok_or(Error::InvalidDirective)?;
        parsed.push((
            number,
            Directive {
                id: id.into(),
                text: text.into(),
                rev,
            },
        ));
    }
    parsed.sort_by_key(|(number, _)| *number);
    Ok(parsed.into_iter().map(|(_, directive)| directive).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn controls(value: Value) -> Controls {
        Controls::decode(&serde_json::from_value(value).unwrap()).unwrap()
    }
    #[test]
    fn stop_is_domain_or_session_and_cannot_reset() {
        let start = Controls::default();
        let domain = controls(json!({"control.stop":true}));
        let session = controls(json!({"control.stop":false}));
        assert!(effective(&start, Some(&domain), Some(&session)).stop);
        assert!(effective(&domain, None, None).stop);
        assert_eq!(
            validate_write("control.stop", &json!(false)),
            Err(Error::StopReset)
        );
        assert!(validate_write("control.stop", &json!(true)).is_ok());
    }
    #[test]
    fn pause_and_steer_use_explicit_selection() {
        let domain = controls(
            json!({"control.pause":true,"control.steer":[{"id":"steer-1","text":"hello","rev":1}]}),
        );
        let session = controls(json!({"control.pause":false,"control.steer":[]}));
        let result = effective(&Controls::default(), Some(&domain), Some(&session));
        assert!(!result.pause);
        assert!(result.steer.is_empty());
        assert!(effective(&domain, None, Some(&session)).pause);
    }
    #[test]
    fn directives_are_unique_numeric_order_and_utf8_bounded() {
        let controls = controls(
            json!({"control.steer":[{"id":"steer-10","text":"ten","rev":4},{"id":"steer-2","text":"two","rev":2}]}),
        );
        assert_eq!(effective(&controls, None, None).steer[0].id, "steer-2");
        let row = json!({"id":"steer-1","text":"x","rev":1});
        assert_eq!(
            directives(&json!([row, row])),
            Err(Error::DuplicateDirective)
        );
        for bad in [
            json!({"id":"steer-01","text":"x","rev":1}),
            json!({"id":"steer-1","text":"x","rev":0}),
            json!({"id":"steer-1","text":"가".repeat(683),"rev":1}),
        ] {
            assert!(directives(&json!([bad])).is_err());
        }
        assert!(
            directives(&json!([{"id":"steer-1","text":"x".repeat(STEER_MAX_BYTES),"rev":1}]))
                .is_ok()
        );
        assert_eq!(
            directives(&json!(vec![row; MAX_DIRECTIVES + 1])),
            Err(Error::BoundExceeded)
        );
    }
    #[test]
    fn malformed_controls_and_class_do_not_grant_authority() {
        assert_eq!(
            Controls::decode(&BTreeMap::from([("control.pause".into(), Value::Null)])),
            Err(Error::WrongType)
        );
        assert_eq!(
            validate_write("control.class", &json!({"approved":true})),
            Err(Error::UnsupportedClass)
        );
        let class = controls(json!({"control.class":{"approved":true}}));
        assert!(effective(&class, None, None).class_pending);
        assert_eq!(class.pending_class(), Some(&json!({"approved":true})));
        assert_eq!(
            validate_write("control.unknown", &json!(true)),
            Err(Error::UnknownControl)
        );
    }
}
