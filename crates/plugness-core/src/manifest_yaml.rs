//! Bounded YAML syntax decoding for the internal host-manifest format.
//! These limits are implementation policy, not IR or frontend YAML limits.
//! The maintained YAML parser handles syntax; this event consumer enforces
//! the manifest data model without expanding aliases or reporting input text.
use serde_json::{Map, Value};
use yaml_rust2::{
    Yaml,
    parser::{Event, Parser},
    scanner::{Marker, TScalarStyle},
};

pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_DEPTH: usize = 32;
pub const MAX_NODES: usize = 10_000;
const MAX_INTEGER: i64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub reason: &'static str,
    pub line: Option<usize>,
    pub column: Option<usize>,
}
fn error(reason: &'static str, mark: Option<Marker>) -> Error {
    Error {
        reason,
        line: mark.map(|m| m.line()),
        column: mark.map(|m| m.col()),
    }
}
enum Frame {
    Sequence(Vec<Value>),
    Mapping {
        values: Map<String, Value>,
        key: Option<String>,
    },
}
fn attach(
    stack: &mut [Frame],
    root: &mut Option<Value>,
    value: Value,
    mark: Marker,
) -> Result<(), Error> {
    match stack.last_mut() {
        Some(Frame::Sequence(values)) => values.push(value),
        Some(Frame::Mapping { values, key }) => {
            if let Some(key) = key.take() {
                values.insert(key, value);
            } else {
                let Value::String(name) = value else {
                    return Err(error("mapping keys must be strings", Some(mark)));
                };
                if name == "<<" {
                    return Err(error("merge keys are not supported", Some(mark)));
                }
                if values.contains_key(&name) {
                    return Err(error("duplicate mapping key", Some(mark)));
                }
                *key = Some(name);
            }
        }
        None => {
            if root.replace(value).is_some() {
                return Err(error("multiple document roots", Some(mark)));
            }
        }
    }
    Ok(())
}
fn scalar(text: String, style: TScalarStyle, mark: Marker) -> Result<Value, Error> {
    if style != TScalarStyle::Plain {
        return Ok(Value::String(text));
    }
    if matches!(text.as_str(), "Null" | "NULL") {
        return Ok(Value::Null);
    }
    match Yaml::from_str(&text) {
        Yaml::String(value) => {
            // yaml-rust2 falls back to a string on overflowing base-prefixed
            // integers. Preserve numeric rejection rather than changing type.
            let based = text
                .strip_prefix("0x")
                .map(|v| (v, 16))
                .or_else(|| text.strip_prefix("0o").map(|v| (v, 8)));
            if based.is_some_and(|(digits, radix)| {
                !digits.is_empty() && digits.chars().all(|c| c.is_digit(radix))
            }) {
                return Err(error("integer exceeds safe range", Some(mark)));
            }
            Ok(Value::String(value))
        }
        Yaml::Integer(value) if (-MAX_INTEGER..=MAX_INTEGER).contains(&value) => {
            Ok(Value::from(value))
        }
        Yaml::Integer(_) => Err(error("integer exceeds safe range", Some(mark))),
        Yaml::Boolean(value) => Ok(Value::Bool(value)),
        Yaml::Null => Ok(Value::Null),
        Yaml::Real(_) => Err(error("floating-point values are not supported", Some(mark))),
        _ => Err(error("unsupported YAML scalar", Some(mark))),
    }
}

/// Decode exactly one UTF-8 YAML document into the manifest JSON data model.
/// Mapping keys count as nodes; depth counts nested mappings and sequences.
/// Quoted numbers remain strings. Empty/comment-only streams are rejected.
pub fn decode(bytes: &[u8]) -> Result<Value, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(error("manifest byte limit exceeded", None));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| error("manifest is not UTF-8", None))?;
    let mut parser = Parser::new_from_str(text);
    let mut stack = Vec::new();
    let mut root = None;
    let mut documents = 0;
    let mut nodes = 0;
    loop {
        let (event, mark) = parser
            .next_token()
            .map_err(|failure| error("invalid YAML syntax", Some(*failure.marker())))?;
        if matches!(
            event,
            Event::Scalar(..) | Event::SequenceStart(..) | Event::MappingStart(..)
        ) {
            nodes += 1;
            if nodes > MAX_NODES {
                return Err(error("manifest node limit exceeded", Some(mark)));
            }
        }
        let mapping_start = matches!(event, Event::MappingStart(..));
        match event {
            Event::StreamStart | Event::Nothing => (),
            Event::StreamEnd => break,
            Event::DocumentStart => {
                documents += 1;
                if documents > 1 {
                    return Err(error(
                        "multiple YAML documents are not supported",
                        Some(mark),
                    ));
                }
            }
            Event::DocumentEnd => {
                if !stack.is_empty() {
                    return Err(error("incomplete YAML document", Some(mark)));
                }
            }
            Event::Alias(_) => return Err(error("aliases are not supported", Some(mark))),
            Event::Scalar(text, style, anchor, tag) => {
                if anchor != 0 {
                    return Err(error("anchors are not supported", Some(mark)));
                }
                if tag.is_some() {
                    return Err(error("tags are not supported", Some(mark)));
                }
                attach(&mut stack, &mut root, scalar(text, style, mark)?, mark)?;
            }
            Event::SequenceStart(anchor, tag) | Event::MappingStart(anchor, tag) => {
                if anchor != 0 {
                    return Err(error("anchors are not supported", Some(mark)));
                }
                if tag.is_some() {
                    return Err(error("tags are not supported", Some(mark)));
                }
                if stack.len() >= MAX_DEPTH {
                    return Err(error("manifest depth limit exceeded", Some(mark)));
                }
                if matches!(stack.last(), Some(Frame::Mapping { key: None, .. })) {
                    return Err(error("mapping keys must be strings", Some(mark)));
                }
                stack.push(if mapping_start {
                    Frame::Mapping {
                        values: Map::new(),
                        key: None,
                    }
                } else {
                    Frame::Sequence(Vec::new())
                });
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let frame = stack
                    .pop()
                    .ok_or_else(|| error("unexpected collection end", Some(mark)))?;
                let value = match frame {
                    Frame::Sequence(values) if matches!(event, Event::SequenceEnd) => {
                        Value::Array(values)
                    }
                    Frame::Mapping { values, key: None } if matches!(event, Event::MappingEnd) => {
                        Value::Object(values)
                    }
                    _ => return Err(error("invalid collection end", Some(mark))),
                };
                attach(&mut stack, &mut root, value, mark)?;
            }
        }
    }
    if documents != 1 || !stack.is_empty() {
        return Err(error("one YAML document is required", None));
    }
    root.ok_or_else(|| error("one YAML document is required", None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn ordinary_yaml_preserves_typed_values_and_block_strings() {
        let value = decode(b"host: claude\nversion: '1.0'\ntools:\n  - Read\n  - Write\nlimits: {bytes: 8192, enabled: true, missing: null}\ntext: |\n  first\n  second\n").unwrap();
        assert_eq!(
            value,
            json!({"host":"claude","version":"1.0","tools":["Read","Write"],"limits":{"bytes":8192,"enabled":true,"missing":null},"text":"first\nsecond\n"})
        );
        assert_eq!(
            decode(b"{x: 0x2a, y: 0o52, z: NULL}").unwrap(),
            json!({"x":42,"y":42,"z":null})
        );
    }
    #[test]
    fn unsupported_features_and_errors_never_echo_input_values() {
        for bytes in [
            b"secret-key: 1\nsecret-key: 2".as_slice(),
            b"x: &secret-anchor value",
            b"x: *secret-alias",
            b"x: !secret-tag value",
            b"x: {<<: value}",
            b"1: secret-value",
            b"? [a, b]\n: secret-value",
            b"---\nx: 1\n---\ny: 2",
            b"x: .nan",
            b"x: 1.5",
            b"x: 9007199254740992",
            b"x: 0xffffffffffffffffffffffffffff",
            b"x: [secret-value",
            b"\xff",
        ] {
            let failure = decode(bytes).unwrap_err();
            assert!(!format!("{failure:?}").contains("secret-"));
        }
        assert_eq!(decode(b"x: 1\nx: 2").unwrap_err().line, Some(2));
        assert!(decode(b"# empty").is_err());
        assert_eq!(decode(b"null").unwrap(), Value::Null);
    }
    #[test]
    fn limits_reject_before_expanding_deep_or_large_documents() {
        let exact = format!("{}0{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
        assert!(decode(exact.as_bytes()).is_ok());
        let over = format!("[{exact}]");
        assert_eq!(
            decode(over.as_bytes()).unwrap_err().reason,
            "manifest depth limit exceeded"
        );
        let nodes = format!("[{}]", vec!["0"; MAX_NODES - 1].join(","));
        assert!(decode(nodes.as_bytes()).is_ok());
        let over = format!("[{},0]", vec!["0"; MAX_NODES - 1].join(","));
        assert_eq!(
            decode(over.as_bytes()).unwrap_err().reason,
            "manifest node limit exceeded"
        );
        let mut exact = vec![b' '; MAX_BYTES];
        exact[0] = b'x';
        assert_eq!(decode(&exact).unwrap(), json!("x"));
        exact.push(b' ');
        assert_eq!(
            decode(&exact).unwrap_err().reason,
            "manifest byte limit exceeded"
        );
    }
}
