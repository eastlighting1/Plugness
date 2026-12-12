//! Explicit, ownership-checked permission byte proposals; no host policy guarantee.
use plugness_ir::{document, json_member_edit};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Recipe/ownership rule limit in UTF-8 bytes, independent of host rule syntax.
pub const MAX_RULE_BYTES: usize = 4096;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub category: String,
    pub rule: String,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Update {
    pub bytes: Vec<u8>,
    pub changed: bool,
    pub permission_ids: Vec<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidRecipe,
    InvalidOwnership,
    InvalidSettings,
    DuplicateOwnedRule,
    OwnershipConflict,
    Edit(json_member_edit::Error),
}
fn valid(category: &str, rule: &str) -> bool {
    ["allow", "ask", "deny"].contains(&category)
        && !rule.is_empty()
        && rule.len() <= MAX_RULE_BYTES
        && !rule.chars().any(char::is_control)
}
fn identity(id: &str) -> Option<(&str, &str)> {
    let mut parts = id.splitn(3, ':');
    let prefix = parts.next()?;
    let category = parts.next()?;
    let rule = parts.next()?;
    (prefix == "permission" && valid(category, rule)).then_some((category, rule))
}
fn rules<'a>(document: &'a Value, category: &str) -> Option<&'a Vec<Value>> {
    document.get("permissions")?.get(category)?.as_array()
}

/// Preserve all unowned value tokens and whitespace. Only recorded old rules
/// may be removed; existing unowned desired rules are conflicts. Empty input
/// denotes an absent file and stays empty if no rule needs adding. `changed`
/// refers to bytes only, so dropping stale missing ownership can return false.
pub fn propose(bytes: &[u8], previous_ids: &[String], desired: &[Rule]) -> Result<Update, Error> {
    let mut previous = BTreeSet::new();
    for id in previous_ids {
        if identity(id).is_none() || !previous.insert(id.as_str()) {
            return Err(Error::InvalidOwnership);
        }
    }
    let mut wanted = BTreeSet::new();
    for rule in desired {
        if !valid(&rule.category, &rule.rule)
            || !wanted.insert(format!("permission:{}:{}", rule.category, rule.rule))
        {
            return Err(Error::InvalidRecipe);
        }
    }
    if bytes.len() > document::MAX_IR_BYTES {
        return Err(Error::InvalidSettings);
    }
    let current = if bytes.is_empty() {
        json!({})
    } else {
        document::parse_unique_json(bytes).map_err(|_| Error::InvalidSettings)?
    };
    if !current.is_object()
        || current
            .get("permissions")
            .is_some_and(|value| !value.is_object())
    {
        return Err(Error::InvalidSettings);
    }
    for category in ["allow", "ask", "deny"] {
        if current
            .get("permissions")
            .and_then(|value| value.get(category))
            .is_some_and(|value| {
                value
                    .as_array()
                    .is_none_or(|array| array.iter().any(|value| !value.is_string()))
            })
        {
            return Err(Error::InvalidSettings);
        }
    }
    for id in &previous {
        let (category, rule) = identity(id).ok_or(Error::InvalidOwnership)?;
        if rules(&current, category)
            .into_iter()
            .flatten()
            .filter(|value| value.as_str() == Some(rule))
            .count()
            > 1
        {
            return Err(Error::DuplicateOwnedRule);
        }
    }
    for id in &wanted {
        let (category, rule) = identity(id).ok_or(Error::InvalidRecipe)?;
        if !previous.contains(id.as_str())
            && rules(&current, category)
                .into_iter()
                .flatten()
                .any(|value| value.as_str() == Some(rule))
        {
            return Err(Error::OwnershipConflict);
        }
    }
    let mut output = bytes.to_vec();
    for category in ["allow", "ask", "deny"] {
        let existing = rules(&current, category);
        let remove: Vec<_> = existing
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(index, value)| {
                let id = format!("permission:{category}:{}", value.as_str()?);
                (previous.contains(id.as_str()) && !wanted.contains(&id)).then_some(index)
            })
            .collect();
        let append: Vec<_> = wanted
            .iter()
            .filter_map(|id| {
                let (wanted_category, rule) = identity(id)?;
                (wanted_category == category
                    && !existing
                        .into_iter()
                        .flatten()
                        .any(|value| value.as_str() == Some(rule)))
                .then(|| Value::String(rule.into()))
            })
            .collect();
        if remove.is_empty() && append.is_empty() {
            continue;
        }
        output = if existing.is_some() {
            json_member_edit::edit_array(
                &output,
                &format!("/permissions/{category}"),
                &remove,
                &append,
            )
        } else {
            json_member_edit::upsert(&output, &["permissions"], category, &Value::Array(append))
        }
        .map_err(Error::Edit)?
        .bytes;
    }
    Ok(Update {
        changed: output != bytes,
        bytes: output,
        permission_ids: wanted.into_iter().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(category: &str, text: &str) -> Rule {
        Rule {
            category: category.into(),
            rule: text.into(),
        }
    }
    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).into()).collect()
    }
    #[test]
    fn replaces_only_owned_tokens_and_is_idempotent() {
        let input = br#"{ "user":1.20, "permissions" : { "allow" : [ "Bash(old)" , "Read(\u0061)" ], "deny":["user"], "custom": {"x":2.30} } }"#;
        let desired = [rule("allow", "Bash(new:*)")];
        let result = propose(input, &ids(&["permission:allow:Bash(old)"]), &desired).unwrap();
        assert_eq!(result.bytes, br#"{ "user":1.20, "permissions" : { "allow" : [   "Read(\u0061)" ,"Bash(new:*)"], "deny":["user"], "custom": {"x":2.30} } }"#);
        assert!(result.changed);
        let again = propose(&result.bytes, &result.permission_ids, &desired).unwrap();
        assert!(!again.changed);
        assert_eq!(again.bytes, result.bytes);
    }
    #[test]
    fn rejects_claiming_user_rules() {
        assert_eq!(
            propose(
                br#"{"permissions":{"allow":["Read(a)"]}}"#,
                &[],
                &[rule("allow", "Read(a)")]
            ),
            Err(Error::OwnershipConflict)
        );
    }
    #[test]
    fn restores_missing_rules_and_creates_parents_sorted() {
        let desired = [rule("deny", "Bash(x)"), rule("allow", "Read(a:b)")];
        let result = propose(b"", &ids(&["permission:allow:Read(a:b)"]), &desired).unwrap();
        let document: Value = serde_json::from_slice(&result.bytes).unwrap();
        assert_eq!(
            document,
            json!({"permissions":{"allow":["Read(a:b)"],"deny":["Bash(x)"]}})
        );
        assert_eq!(
            result.permission_ids,
            ids(&["permission:allow:Read(a:b)", "permission:deny:Bash(x)"])
        );
    }
    #[test]
    fn missing_obsolete_ownership_drops_without_byte_changes() {
        let result = propose(b"{ }\r\n", &ids(&["permission:ask:old"]), &[]).unwrap();
        assert_eq!(result.bytes, b"{ }\r\n");
        assert!(!result.changed);
        assert!(result.permission_ids.is_empty());
        assert_eq!(propose(b"", &[], &[]).unwrap().bytes, b"");
    }
    #[test]
    fn rejects_duplicate_owned_occurrences_even_when_removed() {
        assert_eq!(
            propose(
                br#"{"permissions":{"allow":["old","old"]}}"#,
                &ids(&["permission:allow:old"]),
                &[]
            ),
            Err(Error::DuplicateOwnedRule)
        );
    }
    #[test]
    fn rejects_invalid_recipes_ownership_and_containers() {
        for desired in [
            vec![rule("other", "a")],
            vec![rule("allow", "")],
            vec![rule("allow", "a\nb")],
            vec![rule("allow", &"x".repeat(MAX_RULE_BYTES + 1))],
            vec![rule("ask", "a"), rule("ask", "a")],
        ] {
            assert_eq!(propose(b"{}", &[], &desired), Err(Error::InvalidRecipe));
        }
        for previous in [
            ids(&["permission:other:a"]),
            ids(&["permission:allow:a", "permission:allow:a"]),
        ] {
            assert_eq!(propose(b"{}", &previous, &[]), Err(Error::InvalidOwnership));
        }
        for input in [
            b" ".as_slice(),
            b"[]",
            br#"{"permissions":null}"#,
            br#"{"permissions":{"ask":[1]}}"#,
            br#"{"permissions":{},"permissions":{}}"#,
        ] {
            assert_eq!(propose(input, &[], &[]), Err(Error::InvalidSettings));
        }
    }
}
