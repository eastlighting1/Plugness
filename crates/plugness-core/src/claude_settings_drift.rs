//! Declared Claude settings projection, not proof of host execution or isolation.
use plugness_ir::{
    applied_record::{Entry, File, Kind},
    canonical,
    managed_drift::{Observation, State},
};
use plugness_types::{ProjectPath, Sha256};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    UnsupportedRecord,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureError {
    UnsupportedPermissionId,
    MalformedDocument,
}
pub struct Capture {
    pub entries: Vec<Entry>,
    pub managed_sha256: Sha256,
    pub values: BTreeMap<String, Value>,
    pub missing_permissions: Vec<String>,
}
pub fn supports(host: &str, path: &ProjectPath) -> bool {
    host == "claude" && path.as_str() == ".claude/settings.json"
}
fn permission(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix("permission:")?;
    let (category, rule) = rest.split_once(':')?;
    (["allow", "ask", "deny"].contains(&category) && !rule.is_empty() && !rule.contains('\0'))
        .then_some((category, rule))
}
fn hook_id(id: &str) -> bool {
    id.strip_prefix("hook:")
        .is_some_and(|event| !event.is_empty() && !event.contains('\0'))
}
fn hash(value: &Value) -> Result<Sha256, CaptureError> {
    canonical::hash(value)
        .map_err(|_| CaptureError::MalformedDocument)?
        .parse()
        .map_err(|_| CaptureError::MalformedDocument)
}

/// Capture every command-prefix-owned hook, plus only explicitly owned permission
/// identities. No array position is a persistent identity. Missing permissions
/// are reported separately and must never be silently treated as a complete capture.
pub fn capture(document: &Value, permission_ids: &[String]) -> Result<Capture, CaptureError> {
    let malformed = CaptureError::MalformedDocument;
    if !document.is_object() {
        return Err(malformed);
    }
    let mut values = BTreeMap::new();
    if let Some(hooks) = document.get("hooks") {
        for (event, groups) in hooks.as_object().ok_or(malformed)? {
            if event.is_empty() || event.contains('\0') {
                return Err(malformed);
            }
            let mut owned_groups = Vec::new();
            for group in groups.as_array().ok_or(malformed)? {
                let object = group.as_object().ok_or(malformed)?;
                let handlers = object
                    .get("hooks")
                    .and_then(Value::as_array)
                    .ok_or(malformed)?;
                let mut owned = Vec::new();
                for handler in handlers {
                    let handler_object = handler.as_object().ok_or(malformed)?;
                    if let Some(command) = handler_object.get("command") {
                        let command = command.as_str().ok_or(malformed)?;
                        if command.starts_with("plugness hook") {
                            owned.push(handler.clone());
                        }
                    }
                }
                if !owned.is_empty() {
                    let mut projected = object.clone();
                    projected.insert("hooks".into(), Value::Array(owned));
                    owned_groups.push(Value::Object(projected));
                }
            }
            if !owned_groups.is_empty() {
                values.insert(
                    format!("hook:{event}"),
                    json!({"event":event,"groups":owned_groups}),
                );
            }
        }
    }
    let permissions = match document.get("permissions") {
        Some(value) => Some(value.as_object().ok_or(malformed)?),
        None => None,
    };
    // Validate the known container types, without claiming ownership of other rules.
    for category in ["allow", "ask", "deny"] {
        if permissions
            .and_then(|object| object.get(category))
            .is_some_and(|rules| {
                rules
                    .as_array()
                    .is_none_or(|rules| rules.iter().any(|rule| !rule.is_string()))
            })
        {
            return Err(malformed);
        }
    }
    let mut missing_permissions = Vec::new();
    let mut seen = BTreeSet::new();
    for id in permission_ids {
        if !seen.insert(id) {
            return Err(CaptureError::UnsupportedPermissionId);
        }
        let (category, rule) = permission(id).ok_or(CaptureError::UnsupportedPermissionId)?;
        let count = permissions
            .and_then(|object| object.get(category))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|value| value.as_str() == Some(rule))
            .count();
        match count {
            0 => missing_permissions.push(id.clone()),
            1 => {
                values.insert(id.clone(), json!({"category":category,"rule":rule}));
            }
            _ => return Err(malformed),
        }
    }
    missing_permissions.sort();
    let entries = values
        .iter()
        .map(|(id, value)| {
            Ok(Entry {
                id: id.clone(),
                sha256: hash(value)?,
            })
        })
        .collect::<Result<Vec<_>, CaptureError>>()?;
    let aggregate = Value::Array(values.values().cloned().collect());
    Ok(Capture {
        entries,
        managed_sha256: hash(&aggregate)?,
        values,
        missing_permissions,
    })
}
fn modified() -> Observation {
    Observation {
        state: State::Modified,
        actual_sha256: None,
    }
}

pub fn inspect(bytes: &[u8], file: &File) -> Result<Observation, Error> {
    if file.kind != Kind::JsonEntries
        || file.path.as_str() != ".claude/settings.json"
        || file.block_lines.is_some()
    {
        return Err(Error::UnsupportedRecord);
    }
    let entries = file
        .entries
        .as_ref()
        .filter(|entries| !entries.is_empty())
        .ok_or(Error::UnsupportedRecord)?;
    let mut ids = BTreeSet::new();
    let mut permissions = Vec::new();
    for entry in entries {
        if !ids.insert(entry.id.as_str()) {
            return Err(Error::UnsupportedRecord);
        }
        if permission(&entry.id).is_some() {
            permissions.push(entry.id.clone());
        } else if !hook_id(&entry.id) {
            return Err(Error::UnsupportedRecord);
        }
    }
    if bytes.len() > plugness_ir::document::MAX_IR_BYTES {
        return Ok(modified());
    }
    let Ok(document) = plugness_ir::document::parse_unique_json(bytes) else {
        return Ok(modified());
    };
    let Ok(actual) = capture(&document, &permissions) else {
        return Ok(modified());
    };
    let extra = actual.values.keys().any(|id| !ids.contains(id.as_str()));
    let missing = ids.iter().any(|id| !actual.values.contains_key(*id));
    let entry_changed = entries.iter().any(|entry| {
        actual
            .entries
            .iter()
            .find(|actual| actual.id == entry.id)
            .is_some_and(|actual| actual.sha256 != entry.sha256)
    });
    let state = if extra || entry_changed {
        State::Modified
    } else if missing {
        State::Missing
    } else if actual.managed_sha256 != file.managed_sha256 {
        State::Modified
    } else {
        State::Ok
    };
    Ok(Observation {
        state,
        actual_sha256: (!actual.values.is_empty()).then_some(actual.managed_sha256),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn document() -> Value {
        json!({"hooks":{"PreToolUse":[{"matcher":"Bash","timeout":10,"hooks":[
            {"type":"command","command":"user checker"},
            {"type":"command","command":"plugness hook claude PreToolUse","timeout":2}]}]},
            "permissions":{"allow":["Read","Bash(echo:*)"],"deny":["Write"]},"theme":"user"})
    }
    fn record(document: &Value) -> File {
        let capture = capture(document, &["permission:allow:Bash(echo:*)".into()]).unwrap();
        assert!(capture.missing_permissions.is_empty());
        File {
            path: ".claude/settings.json".parse().unwrap(),
            kind: Kind::JsonEntries,
            managed_sha256: capture.managed_sha256,
            entries: Some(capture.entries),
            block_lines: None,
        }
    }
    fn observe(value: &Value, file: &File) -> State {
        inspect(&serde_json::to_vec(value).unwrap(), file)
            .unwrap()
            .state
    }
    #[test]
    fn user_handlers_and_rules_are_excluded_but_matcher_and_owned_fields_are_bound() {
        let original = document();
        let record = record(&original);
        let mut changed = original.clone();
        changed["hooks"]["PreToolUse"][0]["hooks"][0]["command"] = json!("different user checker");
        changed["permissions"]["allow"][0] = json!("OtherUserRule");
        changed["theme"] = json!("new");
        assert_eq!(observe(&changed, &record), State::Ok);
        changed["hooks"]["PreToolUse"][0]["matcher"] = json!("Edit");
        assert_eq!(observe(&changed, &record), State::Modified);
        changed = original.clone();
        changed["hooks"]["PreToolUse"][0]["hooks"][1]["newField"] = json!(true);
        assert_eq!(observe(&changed, &record), State::Modified);
        assert_eq!(observe(&original, &record), State::Ok);
    }
    #[test]
    fn extra_owned_events_and_removed_handlers_never_pass() {
        let original = document();
        let record = record(&original);
        let mut changed = original.clone();
        changed["hooks"]["Stop"] =
            json!([{"hooks":[{"command":"plugness hook claude Stop","type":"command"}]}]);
        assert_eq!(observe(&changed, &record), State::Modified);
        changed = original.clone();
        changed["hooks"]["PreToolUse"][0]["hooks"]
            .as_array_mut()
            .unwrap()
            .remove(1);
        assert_eq!(observe(&changed, &record), State::Missing);
        let mut two = original.clone();
        two["hooks"]["PreToolUse"][0]["hooks"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type":"command","command":"plugness hook claude Extra"}));
        let two_record = record_for(&two);
        assert_eq!(observe(&original, &two_record), State::Modified);
        changed = original.clone();
        let group = changed["hooks"]
            .as_object_mut()
            .unwrap()
            .remove("PreToolUse")
            .unwrap();
        changed["hooks"]["PostToolUse"] = group;
        assert_eq!(observe(&changed, &record), State::Modified);
    }
    fn record_for(value: &Value) -> File {
        record(value)
    }
    #[test]
    fn permission_identity_keeps_category_exact_rule_and_multiplicity() {
        let original = document();
        let record = record(&original);
        let mut changed = original.clone();
        changed["permissions"]["allow"][1] = json!("Bash(other:*)");
        assert_eq!(observe(&changed, &record), State::Missing);
        changed["permissions"]["deny"]
            .as_array_mut()
            .unwrap()
            .push(json!("Bash(echo:*)"));
        assert_eq!(observe(&changed, &record), State::Missing);
        changed = original.clone();
        changed["permissions"]["allow"]
            .as_array_mut()
            .unwrap()
            .push(json!("Bash(echo:*)"));
        assert_eq!(observe(&changed, &record), State::Modified);
        let mut unknown = record.clone();
        unknown.entries.as_mut().unwrap()[0].id = "unknown".into();
        assert_eq!(inspect(b"{}", &unknown), Err(Error::UnsupportedRecord));
        assert_eq!(
            inspect(b"{\"hooks\":{},\"hooks\":{}}", &record)
                .unwrap()
                .state,
            State::Modified
        );
        assert_eq!(observe(&json!({"hooks":[]}), &record), State::Modified);
        assert_eq!(observe(&json!({}), &record), State::Missing);
        assert!(supports("claude", &record.path));
        assert!(!supports("codex", &record.path));
    }
}
