//! Live file envelope validation only. YAML, Live Schema, authorization and
//! history/recovery checks are separate obligations, not certified here.
use crate::{canonical, document, key_path};
use plugness_types::{DomainId, Name, Sha256};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub domain: DomainId,
    pub session: Option<String>,
}
impl Scope {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self
            .session
            .as_ref()
            .is_some_and(|value| value.parse::<Name>().is_err())
        {
            return Err("invalid_live_session");
        }
        Ok(())
    }
    pub fn parse(value: &Value) -> Result<Self, &'static str> {
        let object = closed(value, &["domain", "session"])?;
        let domain = object["domain"]
            .as_str()
            .ok_or("invalid_live_domain")?
            .parse()
            .map_err(|_| "invalid_live_domain")?;
        let session = match &object["session"] {
            Value::Null => None,
            Value::String(value) => Some(value.clone()),
            _ => return Err("invalid_live_session"),
        };
        let scope = Self { domain, session };
        scope.validate()?;
        Ok(scope)
    }
    pub fn to_value(&self) -> Value {
        json!({"domain":self.domain.as_str(),"session":self.session})
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub scope: Scope,
    pub revision: u64,
    pub updated: i64,
    pub sha256: Sha256,
    pub values: BTreeMap<String, Value>,
    pub approvals: BTreeMap<String, String>,
}
fn closed<'a>(value: &'a Value, keys: &[&str]) -> Result<&'a Map<String, Value>, &'static str> {
    let object = value.as_object().ok_or("invalid_live_envelope")?;
    if object.len() != keys.len() || keys.iter().any(|key| !object.contains_key(*key)) {
        return Err("invalid_live_envelope");
    }
    Ok(object)
}
/// Syntax only: existence, mutability and values still require the Live Schema.
pub fn valid_key(key: &str) -> bool {
    if matches!(
        key,
        "control.stop" | "control.pause" | "control.steer" | "control.class"
    ) {
        return true;
    }
    if key.chars().any(char::is_control) {
        return false;
    }
    let Some((resource, path)) = key.split_once(':') else {
        return false;
    };
    let Some((kind, name)) = resource.split_once('/') else {
        return false;
    };
    if !document::KINDS.contains(&kind) || name.parse::<Name>().is_err() {
        return false;
    }
    key_path::parse(path).is_ok_and(
        |segments| matches!(segments.first(),Some(key_path::Segment::Key(root)) if root=="spec"),
    )
}
fn bounded(value: &Value) -> Result<(), &'static str> {
    let mut pending = vec![(value, 0usize)];
    let mut nodes = 0usize;
    let mut bytes = 0usize;
    while let Some((value, depth)) = pending.pop() {
        nodes += 1;
        if nodes > 100_000 || depth > 32 {
            return Err("live_document_limit");
        }
        match value {
            Value::String(text) => bytes = bytes.saturating_add(text.len()),
            Value::Object(map) => {
                for (key, value) in map {
                    bytes = bytes.saturating_add(key.len());
                    pending.push((value, depth + 1));
                }
            }
            Value::Array(values) => pending.extend(values.iter().map(|value| (value, depth + 1))),
            _ => (),
        }
        if bytes > 8 * 1024 * 1024 {
            return Err("live_document_limit");
        }
    }
    Ok(())
}
impl Document {
    /// Checks the expected path-derived scope and canonical values digest.
    /// Ahead-of-history revision repair must be handled before a caller labels
    /// a store corrupt; this envelope parser intentionally has no history input.
    pub fn parse(value: &Value, expected: &Scope) -> Result<Self, &'static str> {
        expected.validate()?;
        bounded(value)?;
        let object = closed(
            value,
            &[
                "plugness_live",
                "scope",
                "revision",
                "sha256",
                "updated",
                "values",
                "approvals",
            ],
        )?;
        if object["plugness_live"].as_u64() != Some(1) {
            return Err("unsupported_live_version");
        }
        let scope = Scope::parse(&object["scope"])?;
        if &scope != expected {
            return Err("live_scope_mismatch");
        }
        let revision = object["revision"]
            .as_u64()
            .filter(|revision| (1..=canonical::MAX_SAFE_INTEGER as u64).contains(revision))
            .ok_or("invalid_live_revision")?;
        let updated = object["updated"]
            .as_i64()
            .filter(|clock| {
                (-canonical::MAX_SAFE_INTEGER..=canonical::MAX_SAFE_INTEGER).contains(clock)
            })
            .ok_or("invalid_live_updated")?;
        let sha256 = object["sha256"]
            .as_str()
            .ok_or("invalid_live_digest")?
            .parse::<Sha256>()
            .map_err(|_| "invalid_live_digest")?;
        let values = object["values"].as_object().ok_or("invalid_live_values")?;
        if values.keys().any(|key| !valid_key(key)) {
            return Err("invalid_live_key");
        }
        let digest = canonical::hash(&object["values"]).map_err(|_| "invalid_live_values")?;
        if digest != sha256.as_str() {
            return Err("live_digest_mismatch");
        }
        let approvals = object["approvals"]
            .as_object()
            .ok_or("invalid_live_approvals")?;
        let mut validated_approvals = BTreeMap::new();
        for (key, id) in approvals {
            if !values.contains_key(key) {
                return Err("orphan_live_approval");
            }
            let id = id
                .as_str()
                .filter(|id| !id.is_empty() && !id.chars().any(char::is_control))
                .ok_or("invalid_live_approval_id")?;
            validated_approvals.insert(key.clone(), id.to_owned());
        }
        Ok(Self {
            scope,
            revision,
            updated,
            sha256,
            values: values
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            approvals: validated_approvals,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scope() -> Scope {
        Scope {
            domain: "default".parse().unwrap(),
            session: None,
        }
    }
    fn value(values: Value) -> Value {
        json!({"plugness_live":1,"scope":{"domain":"default","session":null},"revision":1,"sha256":canonical::hash(&values).unwrap(),"updated":42,"values":values,"approvals":{}})
    }
    #[test]
    fn matches_scope_digest_and_sorted_value_content_without_schema_claim() {
        let mut source =
            value(json!({"control.pause":false,"Budget/main:spec.limits.session_usd":"5"}));
        source["approvals"] = json!({"Budget/main:spec.limits.session_usd":"apr-1"});
        let parsed = Document::parse(&source, &scope()).unwrap();
        assert_eq!(parsed.revision, 1);
        assert_eq!(parsed.updated, 42);
        assert_eq!(parsed.approvals.len(), 1);
        assert_eq!(parsed.scope.to_value(), source["scope"]);
        // Syntactically valid, but immutable/nonexistent/value-invalid keys are
        // still the responsibility of the subsequent Live Schema validation.
        assert!(
            Document::parse(
                &value(json!({"Blueprint/main:spec.instructions":false})),
                &scope()
            )
            .is_ok()
        );
        source["values"]["control.pause"] = json!(true);
        assert_eq!(
            Document::parse(&source, &scope()).unwrap_err(),
            "live_digest_mismatch"
        );
    }
    #[test]
    fn closed_headers_and_safe_integer_boundaries_are_enforced() {
        let original = value(json!({}));
        for key in [
            "plugness_live",
            "scope",
            "revision",
            "sha256",
            "updated",
            "values",
            "approvals",
        ] {
            let mut damaged = original.clone();
            damaged.as_object_mut().unwrap().remove(key);
            assert!(Document::parse(&damaged, &scope()).is_err());
        }
        for (key, bad) in [
            ("extra", json!(1)),
            ("plugness_live", json!(2)),
            ("revision", json!(0)),
            ("revision", json!(1.0)),
            ("revision", json!(u64::MAX)),
            ("updated", json!(i64::MIN)),
            ("sha256", json!(format!("sha256:{}", "0".repeat(64)))),
            ("values", json!([])),
            ("approvals", Value::Null),
        ] {
            let mut damaged = original.clone();
            damaged[key] = bad;
            assert!(Document::parse(&damaged, &scope()).is_err());
        }
        let mut boundary = original;
        boundary["revision"] = json!(canonical::MAX_SAFE_INTEGER);
        boundary["updated"] = json!(-canonical::MAX_SAFE_INTEGER);
        assert!(Document::parse(&boundary, &scope()).is_ok());
    }
    #[test]
    fn key_scope_and_approval_errors_never_echo_private_values() {
        for valid in [
            "control.stop",
            "control.pause",
            "control.steer",
            "control.class",
            "Policy/main:spec.rules[allow].decide",
            "Egress/web:spec.allow",
        ] {
            assert!(valid_key(valid));
        }
        for invalid in [
            "control.other",
            "Egress/web.spec.allow",
            "Egress/web:other.allow",
            "Unknown/web:spec.allow",
            "Egress/../web:spec.allow",
            "spec.allow",
            "Egress/web:spec[",
            "control.pause\n",
        ] {
            assert!(!valid_key(invalid));
        }
        let mut source = value(json!({"control.pause":true}));
        source["scope"]["session"] = json!("session1");
        assert_eq!(
            Document::parse(&source, &scope()).unwrap_err(),
            "live_scope_mismatch"
        );
        let mut session = scope();
        session.session = Some("session1".into());
        assert!(Document::parse(&source, &session).is_ok());
        source["scope"]["session"] = json!("../private");
        assert_eq!(
            Document::parse(&source, &session).unwrap_err(),
            "invalid_live_session"
        );
        source = value(json!({"control.pause":true}));
        source["approvals"] = json!({"control.stop":"private"});
        assert_eq!(
            Document::parse(&source, &scope()).unwrap_err(),
            "orphan_live_approval"
        );
        source["approvals"] = json!({"control.pause":"private\n"});
        assert_eq!(
            Document::parse(&source, &scope()).unwrap_err(),
            "invalid_live_approval_id"
        );
    }
}
