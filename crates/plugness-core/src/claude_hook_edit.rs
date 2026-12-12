//! Explicit hook recipes become read-only byte proposals, not host guarantees.
//! User handlers and permission settings are never owned by this operation.
use crate::claude_settings_drift;
use plugness_ir::{document, json_member_edit};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hook {
    pub event: String,
    pub matcher: Option<String>,
    pub timeout_seconds: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Update {
    pub bytes: Vec<u8>,
    pub changed: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidRecipe,
    InvalidSettings,
    Edit(json_member_edit::Error),
}

fn pointer_token(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}
fn owned(handler: &Value) -> bool {
    handler["command"]
        .as_str()
        .is_some_and(|command| command.starts_with("plugness hook"))
}
fn desired(hooks: &[Hook]) -> Result<BTreeMap<String, Value>, Error> {
    let mut groups = BTreeMap::new();
    for hook in hooks {
        if hook.event.is_empty()
            || !hook.event.as_bytes()[0].is_ascii_alphabetic()
            || !hook.event.bytes().all(|byte| byte.is_ascii_alphanumeric())
            || hook.timeout_seconds == 0
            || hook.timeout_seconds > plugness_ir::canonical::MAX_SAFE_INTEGER as u64
            || hook
                .matcher
                .as_ref()
                .is_some_and(|value| value.contains('\0'))
        {
            return Err(Error::InvalidRecipe);
        }
        let mut group = json!({"hooks":[{"type":"command","command":format!("plugness hook claude {}",hook.event),"timeout":hook.timeout_seconds}]});
        if let Some(matcher) = &hook.matcher {
            group["matcher"] = json!(matcher);
        }
        if groups.insert(hook.event.clone(), group).is_some() {
            return Err(Error::InvalidRecipe);
        }
    }
    Ok(groups)
}

/// The caller supplies supported event/matcher/timeout declarations. Safe event
/// spelling prevents command injection; it does not prove the host supports an
/// event. No lifecycle event or permission fallback is guessed here.
///
/// Every existing command starting with `plugness hook` is owned, even if its
/// event is absent from the replacement recipe. Mixed groups retain user
/// handlers and group metadata. Owned-only groups can be removed as a managed
/// unit. Array editing removes only owned values and necessary comma tokens;
/// all retained user bytes, including whitespace, remain unchanged.
pub fn propose(bytes: &[u8], hooks: &[Hook]) -> Result<Update, Error> {
    if bytes.len() > document::MAX_IR_BYTES {
        return Err(Error::InvalidSettings);
    }
    let groups = desired(hooks)?;
    let current = if bytes.is_empty() {
        json!({})
    } else {
        document::parse_unique_json(bytes).map_err(|_| Error::InvalidSettings)?
    };
    let current_capture =
        claude_settings_drift::capture(&current, &[]).map_err(|_| Error::InvalidSettings)?;
    let desired_document = json!({"hooks": groups.iter().map(|(event, group)| (event.clone(),json!([group]))).collect::<Map<_,_>>()});
    let desired_capture =
        claude_settings_drift::capture(&desired_document, &[]).map_err(|_| Error::InvalidRecipe)?;
    if current_capture.values == desired_capture.values {
        return Ok(Update {
            bytes: bytes.to_vec(),
            changed: false,
        });
    }
    let mut output = bytes.to_vec();
    if let Some(events) = current.get("hooks").and_then(Value::as_object) {
        for (event, event_groups) in events {
            let event_pointer = format!("/hooks/{}", pointer_token(event));
            let mut remove_groups = Vec::new();
            for (index, group) in event_groups
                .as_array()
                .ok_or(Error::InvalidSettings)?
                .iter()
                .enumerate()
            {
                let handlers = group["hooks"].as_array().ok_or(Error::InvalidSettings)?;
                let remove: Vec<_> = handlers
                    .iter()
                    .enumerate()
                    .filter_map(|(index, handler)| owned(handler).then_some(index))
                    .collect();
                if remove.is_empty() {
                    continue;
                }
                if remove.len() == handlers.len() {
                    remove_groups.push(index);
                } else {
                    output = json_member_edit::edit_array(
                        &output,
                        &format!("{event_pointer}/{index}/hooks"),
                        &remove,
                        &[],
                    )
                    .map_err(Error::Edit)?
                    .bytes;
                }
            }
            if !remove_groups.is_empty() {
                output = json_member_edit::edit_array(&output, &event_pointer, &remove_groups, &[])
                    .map_err(Error::Edit)?
                    .bytes;
            }
        }
    }
    for (event, group) in groups {
        // Old event arrays are deliberately retained, including empty arrays.
        if current
            .get("hooks")
            .and_then(|events| events.get(&event))
            .is_some()
        {
            output = json_member_edit::edit_array(
                &output,
                &format!("/hooks/{}", pointer_token(&event)),
                &[],
                &[group],
            )
            .map_err(Error::Edit)?
            .bytes;
        } else {
            output = json_member_edit::upsert(&output, &["hooks"], &event, &json!([group]))
                .map_err(Error::Edit)?
                .bytes;
        }
    }
    // Confirm that no ownership or indexing mismatch produced a partial recipe.
    let updated = document::parse_unique_json(&output).map_err(|_| Error::InvalidSettings)?;
    let actual =
        claude_settings_drift::capture(&updated, &[]).map_err(|_| Error::InvalidSettings)?;
    if actual.values != desired_capture.values {
        return Err(Error::InvalidSettings);
    }
    Ok(Update {
        changed: output != bytes,
        bytes: output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn recipe() -> Vec<Hook> {
        vec![
            Hook {
                event: "PreToolUse".into(),
                matcher: Some("Bash".into()),
                timeout_seconds: 2,
            },
            Hook {
                event: "Stop".into(),
                matcher: None,
                timeout_seconds: 3,
            },
        ]
    }
    #[test]
    fn mixed_user_handlers_and_permissions_keep_their_original_bytes() {
        let bytes = b"{\r\n \"user\" : 1.25, \"permissions\" : { \"allow\" : [\"UserTool\"] },\r\n \"hooks\" : { \"PreToolUse\" : [ { \"matcher\" : \"Bash\", \"hooks\" : [ {\"type\":\"command\", \"command\":\"user-hook\"} , {\"type\":\"command\",\"command\":\"plugness hook old\"} ] } ], \"OldEvent\":[{\"hooks\":[{\"command\":\"plugness hook old-event\"}]}] }\r\n}\r\n";
        let update = propose(bytes, &recipe()).unwrap();
        assert!(update.changed);
        let text = String::from_utf8(update.bytes.clone()).unwrap();
        assert!(text.contains("\"user\" : 1.25, \"permissions\" : { \"allow\" : [\"UserTool\"] }"));
        assert!(text.contains("{\"type\":\"command\", \"command\":\"user-hook\"}"));
        assert!(text.starts_with("{\r\n "));
        assert!(text.ends_with("\r\n}\r\n"));
        let document: Value = serde_json::from_slice(&update.bytes).unwrap();
        assert_eq!(document["hooks"]["OldEvent"], json!([]));
        assert_eq!(
            document["hooks"]["PreToolUse"][0]["hooks"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(document["hooks"]["PreToolUse"][0]["matcher"], "Bash");
        assert_eq!(
            document["hooks"]["PreToolUse"][1]["hooks"][0]["command"],
            "plugness hook claude PreToolUse"
        );
        assert_eq!(
            propose(&update.bytes, &recipe()).unwrap(),
            Update {
                bytes: update.bytes,
                changed: false
            }
        );
    }
    #[test]
    fn creates_explicit_recipe_and_keeps_semantic_noop_formatting() {
        let generated = propose(&[], &recipe()).unwrap();
        let document: Value = serde_json::from_slice(&generated.bytes).unwrap();
        let capture = claude_settings_drift::capture(&document, &[]).unwrap();
        assert_eq!(
            capture
                .entries
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["hook:PreToolUse", "hook:Stop"]
        );
        let pretty = serde_json::to_string_pretty(&document)
            .unwrap()
            .replace('\n', "\r\n");
        assert_eq!(
            propose(pretty.as_bytes(), &recipe()).unwrap(),
            Update {
                bytes: pretty.into_bytes(),
                changed: false
            }
        );
        let removed = propose(&generated.bytes, &[]).unwrap();
        assert!(
            claude_settings_drift::capture(&serde_json::from_slice(&removed.bytes).unwrap(), &[])
                .unwrap()
                .entries
                .is_empty()
        );
        assert!(!propose(&removed.bytes, &[]).unwrap().changed);
        assert!(!propose(&[], &[]).unwrap().changed);
    }
    #[test]
    fn invalid_recipes_and_malformed_existing_settings_are_rejected() {
        let mut duplicate = recipe();
        duplicate.push(duplicate[0].clone());
        assert_eq!(propose(b"{}", &duplicate), Err(Error::InvalidRecipe));
        for event in ["", "Stop;evil", "$(evil)", "Event Name", "2Event", "évent"] {
            let hook = Hook {
                event: event.into(),
                matcher: None,
                timeout_seconds: 2,
            };
            assert_eq!(propose(b"{}", &[hook]), Err(Error::InvalidRecipe));
        }
        for timeout in [0, plugness_ir::canonical::MAX_SAFE_INTEGER as u64 + 1] {
            let hook = Hook {
                event: "Stop".into(),
                matcher: None,
                timeout_seconds: timeout,
            };
            assert_eq!(propose(b"{}", &[hook]), Err(Error::InvalidRecipe));
        }
        for bytes in [
            b"{\"hooks\":{},\"hooks\":{}}".as_slice(),
            b"{\"hooks\":[]}",
            b"{\"hooks\":{\"Stop\":[{}]}}",
            b" ",
        ] {
            assert_eq!(propose(bytes, &recipe()), Err(Error::InvalidSettings));
        }
    }
}
