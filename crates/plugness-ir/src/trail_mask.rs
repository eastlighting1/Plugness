//! Pure literal masking of caller-supplied known secrets (RT-TRL-09).
//! Does not retrieve credentials, infer secrets, classify PII or choose modes.
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DEPTH: usize = 64;
pub const MAX_SECRETS: usize = 1024;

/// Deliberately not Debug: error/debug formatting must not print secret values.
pub struct Secret {
    pub name: String,
    pub value: String,
}
struct Pattern<'a> {
    value: String,
    marker: String,
    name: &'a str,
}
struct Budget(usize);
impl Budget {
    fn take(&mut self, count: usize) -> Result<(), &'static str> {
        self.0 = self.0.checked_add(count).ok_or("masking size limit")?;
        if self.0 > MAX_BYTES {
            return Err("masking size limit");
        }
        Ok(())
    }
}
fn shape(value: &Value, depth: usize, budget: &mut Budget) -> Result<(), &'static str> {
    if depth > MAX_DEPTH {
        return Err("masking depth limit");
    }
    budget.take(1)?;
    match value {
        Value::String(text) => budget.take(text.len())?,
        Value::Array(values) => {
            for value in values {
                shape(value, depth + 1, budget)?;
            }
        }
        Value::Object(values) => {
            for (key, value) in values {
                budget.take(key.len())?;
                shape(value, depth + 1, budget)?;
            }
        }
        _ => {}
    }
    Ok(())
}
fn encoded_bound(value: &Value) -> Result<(), &'static str> {
    if serde_json::to_vec(value)
        .map_err(|_| "invalid masking payload")?
        .len()
        > MAX_BYTES
    {
        return Err("masking size limit");
    }
    Ok(())
}
fn text(
    input: &str,
    patterns: &BTreeMap<u8, Vec<Pattern<'_>>>,
    budget: &mut Budget,
) -> Result<String, &'static str> {
    let mut output = String::new();
    let mut offset = 0;
    while offset < input.len() {
        let rest = &input[offset..];
        if let Some(pattern) = patterns.get(&input.as_bytes()[offset]).and_then(|values| {
            values
                .iter()
                .find(|pattern| rest.starts_with(&pattern.value))
        }) {
            budget.take(pattern.marker.len())?;
            output.push_str(&pattern.marker);
            offset += pattern.value.len();
        } else {
            let character = rest.chars().next().expect("nonempty suffix");
            budget.take(character.len_utf8())?;
            output.push(character);
            offset += character.len_utf8();
        }
    }
    Ok(output)
}
fn transform(
    value: &Value,
    patterns: &BTreeMap<u8, Vec<Pattern<'_>>>,
    budget: &mut Budget,
) -> Result<Value, &'static str> {
    budget.take(1)?;
    Ok(match value {
        Value::String(value) => Value::String(text(value, patterns, budget)?),
        Value::Array(values) => Value::Array(
            values
                .iter()
                .map(|value| transform(value, patterns, budget))
                .collect::<Result<_, _>>()?,
        ),
        Value::Object(values) => {
            let mut output = Map::new();
            for (key, value) in values {
                let key = text(key, patterns, budget)?;
                if output.contains_key(&key) {
                    return Err("masked object keys collide");
                }
                output.insert(key, transform(value, patterns, budget)?);
            }
            Value::Object(output)
        }
        value => value.clone(),
    })
}

/// Documented references such as `secret://orders_api` use underscores, which a
/// resource name may not. The name stays a plain file and variable name.
pub fn valid_secret_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}
/// Replace leftmost occurrences, longest match first at each position. Generated
/// marker text is never scanned again. Values and keys both participate; any key
/// collision fails rather than dropping data. Errors never include input text.
pub fn mask(payload: &Value, secrets: &[Secret]) -> Result<Value, &'static str> {
    if secrets.len() > MAX_SECRETS {
        return Err("secret inventory limit");
    }
    let mut names = BTreeSet::new();
    let mut values = BTreeSet::new();
    let mut patterns: BTreeMap<u8, Vec<Pattern<'_>>> = BTreeMap::new();
    let mut inventory_budget = Budget(0);
    for secret in secrets {
        if !valid_secret_name(&secret.name) || secret.value.is_empty() {
            return Err("invalid secret inventory");
        }
        if !names.insert(secret.name.as_str()) || !values.insert(secret.value.as_str()) {
            return Err("ambiguous secret inventory");
        }
        inventory_budget.take(secret.value.len())?;
        for value in secret_forms(&secret.value) {
            patterns
                .entry(value.as_bytes()[0])
                .or_default()
                .push(Pattern {
                    value,
                    marker: format!("[REDACTED:secret://{}]", secret.name),
                    name: &secret.name,
                });
        }
    }
    for values in patterns.values_mut() {
        values.sort_by(|left, right| {
            right
                .value
                .len()
                .cmp(&left.value.len())
                .then_with(|| left.name.cmp(right.name))
        });
    }
    shape(payload, 0, &mut Budget(0))?;
    encoded_bound(payload)?;
    let output = transform(payload, &patterns, &mut Budget(0))?;
    encoded_bound(&output)?;
    Ok(output)
}

/// Exact plaintext and common transport encodings, without regex interpretation.
pub fn base64_encoding(value: &str) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut base64 = String::new();
    for part in value.as_bytes().chunks(3) {
        let word = (u32::from(part[0]) << 16)
            | (u32::from(*part.get(1).unwrap_or(&0)) << 8)
            | u32::from(*part.get(2).unwrap_or(&0));
        base64.push(ALPHABET[((word >> 18) & 63) as usize] as char);
        base64.push(ALPHABET[((word >> 12) & 63) as usize] as char);
        base64.push(if part.len() > 1 {
            ALPHABET[((word >> 6) & 63) as usize] as char
        } else {
            '='
        });
        base64.push(if part.len() > 2 {
            ALPHABET[(word & 63) as usize] as char
        } else {
            '='
        });
    }
    base64
}
pub fn secret_forms(value: &str) -> Vec<String> {
    let base64 = base64_encoding(value);
    let mut encoded = String::new();
    let mut lower = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(byte as char);
            lower.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
            lower.push_str(&format!("%{byte:02x}"));
        }
    }
    let mut forms = vec![value.to_owned(), base64, encoded, lower];
    forms.sort();
    forms.dedup();
    forms
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn secret(name: &str, value: &str) -> Secret {
        Secret {
            name: name.into(),
            value: value.into(),
        }
    }
    #[test]
    fn masks_nested_values_keys_and_unicode_preserving_nonstring_types() {
        let input = json!({"token-secret":{"values":["prefix token-secret suffix","秘密",true,12,1.25,null]}});
        let output = mask(
            &input,
            &[secret("token", "token-secret"), secret("unicode", "秘密")],
        )
        .unwrap();
        assert_eq!(
            output,
            json!({"[REDACTED:secret://token]":{"values":["prefix [REDACTED:secret://token] suffix","[REDACTED:secret://unicode]",true,12,1.25,null]}})
        );
        let serialized = serde_json::to_string(&output).unwrap();
        assert!(!serialized.contains("token-secret"));
        assert!(!serialized.contains("秘密"));
        assert_eq!(
            input["token-secret"]["values"][0],
            "prefix token-secret suffix"
        );
    }
    #[test]
    fn chooses_longest_match_independent_of_inventory_order_without_reprocessing_markers() {
        let input = json!(["abcde abc", "REDACTED"]);
        let first = mask(
            &input,
            &[
                secret("short", "abc"),
                secret("long", "abcde"),
                secret("marker", "REDACTED"),
            ],
        )
        .unwrap();
        let second = mask(
            &input,
            &[
                secret("marker", "REDACTED"),
                secret("long", "abcde"),
                secret("short", "abc"),
            ],
        )
        .unwrap();
        assert_eq!(first, second);
        assert_eq!(
            first,
            json!([
                "[REDACTED:secret://long] [REDACTED:secret://short]",
                "[REDACTED:secret://marker]"
            ])
        );
    }
    #[test]
    fn rejects_colliding_keys_and_ambiguous_inventory_without_echoing_secrets() {
        assert_eq!(
            mask(
                &json!({"token":1,"[REDACTED:secret://key]":2}),
                &[secret("key", "token")]
            ),
            Err("masked object keys collide")
        );
        for inventory in [
            vec![secret("bad name", "sensitive")],
            vec![secret("a", "")],
            vec![secret("a", "sensitive"), secret("a", "different")],
            vec![secret("a", "sensitive"), secret("b", "sensitive")],
        ] {
            let error = mask(&json!({}), &inventory).unwrap_err();
            assert!(!error.contains("sensitive"));
        }
    }
    #[test]
    fn bounds_depth_input_and_expanded_output() {
        let mut deep = Value::Null;
        for _ in 0..=MAX_DEPTH {
            deep = json!([deep]);
        }
        assert_eq!(mask(&deep, &[]), Err("masking depth limit"));
        assert_eq!(
            mask(&json!("x".repeat(MAX_BYTES)), &[]),
            Err("masking size limit")
        );
        assert_eq!(
            mask(
                &json!("x".repeat(MAX_BYTES / 4)),
                &[secret("expanded", "x")]
            ),
            Err("masking size limit")
        );
        assert_eq!(
            mask(&json!({"n":false,"v":42}), &[]).unwrap(),
            json!({"n":false,"v":42})
        );
    }
}
