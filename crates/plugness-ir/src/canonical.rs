//! RFC 8785 integer subset fixed by Annex B IR-23–26 and ADR-042(e).
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt;

pub const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalError(pub &'static str);
impl fmt::Display for CanonicalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PLG-8001: {}", self.0)
    }
}
impl std::error::Error for CanonicalError {}

/// Canonicalize a JSON value, without normalizing application-level fields or sets.
/// Arrays preserve order. Resource validation and normalization must precede hashing.
pub fn to_vec(value: &Value) -> Result<Vec<u8>, CanonicalError> {
    let mut out = Vec::new();
    write_value(value, &mut out, 0)?;
    Ok(out)
}

fn write_value(value: &Value, out: &mut Vec<u8>, depth: usize) -> Result<(), CanonicalError> {
    if depth > plugness_types::parameters::defaults::IR_MAX_DEPTH {
        return Err(CanonicalError("nesting exceeds 32"));
    }
    match value {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(value) => out.extend_from_slice(if *value { b"true" } else { b"false" }),
        Value::Number(number) => {
            let number = number
                .as_i64()
                .filter(|value| (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(value))
                .ok_or(CanonicalError(
                    "number must be a safe integer without a fraction or exponent",
                ))?;
            out.extend_from_slice(number.to_string().as_bytes());
        }
        Value::String(value) => write_string(value, out)?,
        Value::Array(values) => {
            out.push(b'[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_value(value, out, depth + 1)?;
            }
            out.push(b']');
        }
        Value::Object(values) => {
            let mut entries: Vec<_> = values.iter().collect();
            // Rust's default string ordering is UTF-8, which differs for supplementary characters.
            entries.sort_unstable_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
            out.push(b'{');
            for (index, (key, value)) in entries.into_iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_string(key, out)?;
                out.push(b':');
                write_value(value, out, depth + 1)?;
            }
            out.push(b'}');
        }
    }
    Ok(())
}

fn write_string(value: &str, out: &mut Vec<u8>) -> Result<(), CanonicalError> {
    // Rust strings cannot contain unpaired surrogates. JSON decoding rejects them.
    if value.contains('\0') {
        return Err(CanonicalError("U+0000 is forbidden"));
    }
    out.push(b'"');
    for ch in value.chars() {
        match ch {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\u{8}' => out.extend_from_slice(b"\\b"),
            '\u{9}' => out.extend_from_slice(b"\\t"),
            '\u{a}' => out.extend_from_slice(b"\\n"),
            '\u{c}' => out.extend_from_slice(b"\\f"),
            '\u{d}' => out.extend_from_slice(b"\\r"),
            '\u{1}'..='\u{1f}' => {
                const HEX: &[u8] = b"0123456789abcdef";
                out.extend_from_slice(b"\\u00");
                out.push(HEX[(ch as usize) >> 4]);
                out.push(HEX[(ch as usize) & 15]);
            }
            _ => out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    out.push(b'"');
    Ok(())
}

/// Hash raw bytes, including binary frontend/extension artifacts supplied by callers.
pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Hash canonical JSON. This is a primitive, not the snapshot validation pipeline.
pub fn hash(value: &Value) -> Result<String, CanonicalError> {
    Ok(sha256_hex(&to_vec(value)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn utf16_sorting_and_exact_strings() {
        let value = json!({"\u{e000}": 1, "\u{1f600}": 2, "a": "e\u{301}/\u{2028}"});
        assert_eq!(
            String::from_utf8(to_vec(&value).unwrap()).unwrap(),
            "{\"a\":\"e\u{301}/\u{2028}\",\"😀\":2,\"\u{e000}\":1}"
        );
    }
    #[test]
    fn control_characters_have_jcs_escapes() {
        assert_eq!(
            to_vec(&json!("\u{1}\u{f}\u{8}\t\n\u{c}\r\"\\/")).unwrap(),
            br#""\u0001\u000f\b\t\n\f\r\"\\/""#
        );
        assert!(to_vec(&json!({"bad\0key": 1})).is_err());
        assert!(to_vec(&json!("bad\0value")).is_err());
        assert!(serde_json::from_str::<Value>(r#""\ud800""#).is_err());
    }
    #[test]
    fn numeric_boundaries_and_lexical_forms() {
        for text in ["0", "-9007199254740991", "9007199254740991"] {
            assert_eq!(
                to_vec(&serde_json::from_str::<Value>(text).unwrap()).unwrap(),
                text.as_bytes()
            );
        }
        for text in [
            "1.0",
            "1e0",
            "-0.0",
            "9007199254740992",
            "-9007199254740992",
            "18446744073709551615",
        ] {
            assert!(
                to_vec(&serde_json::from_str::<Value>(text).unwrap()).is_err(),
                "accepted {text}"
            );
        }
    }
    #[test]
    fn arrays_preserve_order_and_canonicalization_is_idempotent() {
        let value = json!({"z": [3, 1, 2], "a": {"z": true, "a": false}});
        let bytes = to_vec(&value).unwrap();
        assert_eq!(bytes, br#"{"a":{"a":false,"z":true},"z":[3,1,2]}"#);
        assert_eq!(
            bytes,
            to_vec(&serde_json::from_slice(&bytes).unwrap()).unwrap()
        );
        assert_ne!(hash(&json!([1, 2])).unwrap(), hash(&json!([2, 1])).unwrap());
    }
    #[test]
    fn standard_sha256_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
