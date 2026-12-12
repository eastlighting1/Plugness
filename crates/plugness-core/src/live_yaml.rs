//! Bounded restricted YAML decoding for Live files, without envelope validation.
use serde_json::Value;

pub use crate::manifest_yaml::{MAX_BYTES, MAX_DEPTH, MAX_NODES};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub reason: &'static str,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

/// Decode one UTF-8 restricted YAML document. All failures are `live_corrupt`;
/// diagnostics preserve parser coordinates but never include input text.
/// Successful decoding does not establish a valid Live envelope or schema.
pub fn decode(bytes: &[u8]) -> Result<Value, Error> {
    crate::manifest_yaml::decode(bytes).map_err(|error| Error {
        reason: "live_corrupt",
        line: error.line,
        column: error.column,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn live_values_keep_types_without_claiming_envelope_validation() {
        let input = b"values:\n  control.pause: false\n  Budget/default:spec.limits.session_usd: '5.25'\n  Egress/default:spec.allow: [docs.example.com]\nscope: {domain: research, session: null}\nrevision: 42\nupdated: 1783000000000\n";
        assert_eq!(
            decode(input).unwrap(),
            json!({
                "values": {
                    "control.pause": false,
                    "Budget/default:spec.limits.session_usd": "5.25",
                    "Egress/default:spec.allow": ["docs.example.com"]
                },
                "scope": {"domain": "research", "session": null},
                "revision": 42,
                "updated": 1783000000000_i64
            })
        );
        // Envelope checks belong to the next layer, even for a scalar root.
        assert_eq!(decode(b"null").unwrap(), Value::Null);
        assert_eq!(decode(b"unknown: true").unwrap(), json!({"unknown": true}));
    }

    #[test]
    fn restricted_syntax_failures_have_one_static_reason() {
        for input in [
            b"x: &private-anchor secret".as_slice(),
            b"x: *private-alias",
            b"x: !private-tag secret",
            b"x: !!str secret",
            b"x: {<<: secret}",
            b"x: {'<<': secret}",
            b"private-key: 1\nprivate-key: 2",
            b"x: {private-key: 1, private-key: 2}",
            b"---\nx: 1\n---\nx: 2",
            b"x: [secret",
            b"1: secret",
            b"? [secret]\n: value",
            b"x: 1.25",
            b"x: 9007199254740992",
            b"\xff",
            b"",
            b"# empty document stream",
        ] {
            let error = decode(input).unwrap_err();
            assert_eq!(error.reason, "live_corrupt");
            assert!(!format!("{error:?}").contains("private"));
            assert!(!format!("{error:?}").contains("secret"));
        }
        let input = b"x: 1\nx: 2";
        let source = crate::manifest_yaml::decode(input).unwrap_err();
        let error = decode(input).unwrap_err();
        assert_eq!((error.line, error.column), (source.line, source.column));
        assert_eq!(error.line, Some(2));
        assert_eq!(decode(b"\xff").unwrap_err().line, None);
    }

    #[test]
    fn byte_depth_and_node_limits_map_to_live_corrupt() {
        let mut bytes = vec![b' '; MAX_BYTES];
        bytes[0] = b'x';
        assert_eq!(decode(&bytes).unwrap(), json!("x"));
        bytes.push(b' ');
        assert_eq!(decode(&bytes).unwrap_err().reason, "live_corrupt");

        let nested = format!("{}0{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
        assert!(decode(nested.as_bytes()).is_ok());
        assert_eq!(
            decode(format!("[{nested}]").as_bytes()).unwrap_err().reason,
            "live_corrupt"
        );

        let nodes = vec!["0"; MAX_NODES - 1].join(",");
        assert!(decode(format!("[{nodes}]").as_bytes()).is_ok());
        assert_eq!(
            decode(format!("[{nodes},0]").as_bytes())
                .unwrap_err()
                .reason,
            "live_corrupt"
        );
    }
}
