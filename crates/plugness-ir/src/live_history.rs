//! Pure validation of the PROPOSED Annex E 13.3.2 history layout.
use crate::{canonical, document::parse_unique_json, live_document::Scope};
use plugness_types::Sha256;
use serde_json::{Map, Value};

pub const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_LINE_BYTES: usize = 1024 * 1024;
pub const MAX_ENTRIES: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// One-based line; zero denotes a whole-input bound failure.
    pub line: usize,
    pub cause: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Set,
    Unset,
    RemoveScope,
    Recovered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub before: Value,
    pub after: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub rev: u64,
    pub time: i64,
    pub scope: Scope,
    pub actor: String,
    pub op: Operation,
    pub keys: std::collections::BTreeMap<String, Change>,
    pub approval_id: Option<String>,
    pub file_sha256: Sha256,
}

impl Entry {
    /// Verify caller-supplied resulting values, not a replay of masked changes.
    pub fn verify_values(&self, values: &Value) -> Result<(), &'static str> {
        if !values.is_object() {
            return Err("values_not_object");
        }
        let digest = canonical::hash(values).map_err(|_| "invalid_values")?;
        if digest != self.file_sha256.as_str() {
            return Err("digest_mismatch");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    entries: Vec<Entry>,
}

impl History {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_HISTORY_BYTES {
            return Err(Error {
                line: 0,
                cause: "history_too_large",
            });
        }
        let mut entries = Vec::new();
        if bytes.is_empty() {
            return Ok(Self { entries });
        }
        // Complete records must terminate in LF; a partial append is corruption.
        if bytes.last() != Some(&b'\n') {
            return Err(Error {
                line: bytes.iter().filter(|&&b| b == b'\n').count() + 1,
                cause: "unterminated_line",
            });
        }
        for (index, line) in bytes[..bytes.len() - 1].split(|&b| b == b'\n').enumerate() {
            let fail = |cause| Error {
                line: index + 1,
                cause,
            };
            if index >= MAX_ENTRIES {
                return Err(fail("too_many_entries"));
            }
            if line.len() > MAX_LINE_BYTES {
                return Err(fail("line_too_large"));
            }
            let value = parse_unique_json(line).map_err(|_| fail("invalid_json"))?;
            if canonical::to_vec(&value).map_err(|_| fail("invalid_canonical_value"))? != line {
                return Err(fail("noncanonical_line"));
            }
            let entry = parse_entry(&value).map_err(fail)?;
            if entry.rev != index as u64 + 1 {
                return Err(fail("revision_sequence"));
            }
            entries.push(entry);
        }
        Ok(Self { entries })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn revision(&self) -> u64 {
        self.entries.last().map_or(0, |entry| entry.rev)
    }

    /// Includes remove_scope tombstones so absence is distinguishable from deletion.
    pub fn latest(&self, scope: &Scope) -> Option<&Entry> {
        self.entries
            .iter()
            .rev()
            .find(|entry| &entry.scope == scope)
    }
}

fn object<'a>(value: &'a Value, fields: &[&str]) -> Result<&'a Map<String, Value>, &'static str> {
    let object = value.as_object().ok_or("invalid_shape")?;
    if object.len() != fields.len() || fields.iter().any(|field| !object.contains_key(*field)) {
        return Err("invalid_shape");
    }
    Ok(object)
}

fn parse_entry(value: &Value) -> Result<Entry, &'static str> {
    let row = object(
        value,
        &[
            "rev",
            "time",
            "scope",
            "actor",
            "op",
            "keys",
            "approval_id",
            "file_sha256",
        ],
    )?;
    let rev = row["rev"]
        .as_u64()
        .filter(|&v| v > 0 && v <= canonical::MAX_SAFE_INTEGER as u64)
        .ok_or("invalid_revision")?;
    let time = row["time"].as_i64().ok_or("invalid_time")?;
    let scope = Scope::parse(&row["scope"])?;
    let actor = row["actor"].as_str().ok_or("invalid_actor")?.to_owned();
    let op = match row["op"].as_str() {
        Some("set") => Operation::Set,
        Some("unset") => Operation::Unset,
        Some("remove_scope") => Operation::RemoveScope,
        Some("recovered") => Operation::Recovered,
        _ => return Err("invalid_operation"),
    };
    let keys = row["keys"]
        .as_object()
        .ok_or("invalid_keys")?
        .iter()
        .map(|(key, value)| {
            if !crate::live_document::valid_key(key) {
                return Err("invalid_key");
            }
            let change = object(value, &["before", "after"])?;
            Ok((
                key.clone(),
                Change {
                    before: change["before"].clone(),
                    after: change["after"].clone(),
                },
            ))
        })
        .collect::<Result<_, &'static str>>()?;
    let approval_id = match &row["approval_id"] {
        Value::Null => None,
        Value::String(value) => Some(value.clone()),
        _ => return Err("invalid_approval_id"),
    };
    let file_sha256 = row["file_sha256"]
        .as_str()
        .ok_or("invalid_digest")?
        .parse()
        .map_err(|_| "invalid_digest")?;
    Ok(Entry {
        rev,
        time,
        scope,
        actor,
        op,
        keys,
        approval_id,
        file_sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(rev: u64, session: Value) -> Value {
        json!({"rev":rev,"time":1783000000000_i64,
            "scope":{"domain":"main","session":session},"actor":"operator",
            "op":"set","keys":{"control.pause":{"before":null,"after":true}},
            "approval_id":null,"file_sha256":canonical::hash(&json!({"control.pause":true})).unwrap()})
    }
    fn lines(rows: &[Value]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for row in rows {
            bytes.extend(canonical::to_vec(row).unwrap());
            bytes.push(b'\n');
        }
        bytes
    }

    #[test]
    fn interleaved_scopes_and_tombstones() {
        let mut removed = row(3, Value::Null);
        removed["op"] = json!("remove_scope");
        removed["keys"] = json!({});
        let history = History::parse(&lines(&[
            row(1, Value::Null),
            row(2, json!("session-a")),
            removed,
        ]))
        .unwrap();
        assert_eq!(history.revision(), 3);
        let scope = Scope::parse(&json!({"domain":"main","session":null})).unwrap();
        assert_eq!(history.latest(&scope).unwrap().op, Operation::RemoveScope);
        let session = Scope::parse(&json!({"domain":"main","session":"session-a"})).unwrap();
        assert_eq!(history.latest(&session).unwrap().rev, 2);
        assert_eq!(History::parse(b"").unwrap().revision(), 0);
    }

    #[test]
    fn gaps_duplicates_and_partial_lines_fail() {
        for revisions in [[1, 3], [1, 1], [2, 3]] {
            assert_eq!(
                History::parse(&lines(&revisions.map(|r| row(r, Value::Null))))
                    .unwrap_err()
                    .cause,
                "revision_sequence"
            );
        }
        let mut bytes = lines(&[row(1, Value::Null)]);
        bytes.pop();
        assert_eq!(
            History::parse(&bytes).unwrap_err().cause,
            "unterminated_line"
        );
        assert!(History::parse(b"\n").is_err());
    }

    #[test]
    fn strict_shapes_types_and_canonical_bytes() {
        for (key, bad) in [
            ("rev", json!("1")),
            ("time", json!(null)),
            ("actor", json!(false)),
            ("op", json!("delete")),
            ("approval_id", json!(1)),
            ("file_sha256", json!("A".repeat(64))),
            ("keys", json!({"egress.allow":{"before":null,"after":[]}})),
            ("keys", json!({"control.pause":{"after":true}})),
            ("scope", json!({"domain":"main","session":"../escape"})),
        ] {
            let mut value = row(1, Value::Null);
            value[key] = bad;
            assert!(History::parse(&lines(&[value])).is_err(), "accepted {key}");
        }
        let mut extra = row(1, Value::Null);
        extra["extra"] = json!(true);
        assert!(History::parse(&lines(&[extra])).is_err());
        let bytes = lines(&[row(1, Value::Null)]);
        let mut spaced = vec![b' '];
        spaced.extend(&bytes);
        assert_eq!(
            History::parse(&spaced).unwrap_err().cause,
            "noncanonical_line"
        );
        assert!(History::parse(b"{\"rev\":1,\"rev\":1}\n").is_err());
        let crlf = String::from_utf8(bytes).unwrap().replace('\n', "\r\n");
        assert!(History::parse(crlf.as_bytes()).is_err());
    }

    #[test]
    fn verifies_result_digest_and_bounds_before_parse() {
        let history = History::parse(&lines(&[row(1, Value::Null)])).unwrap();
        let entry = &history.entries()[0];
        assert!(entry.verify_values(&json!({"control.pause":true})).is_ok());
        assert_eq!(
            entry.verify_values(&json!({"control.pause":false})),
            Err("digest_mismatch")
        );
        assert!(entry.verify_values(&json!([])).is_err());
        assert_eq!(
            History::parse(&vec![b' '; MAX_HISTORY_BYTES + 1])
                .unwrap_err()
                .cause,
            "history_too_large"
        );
        let mut line = vec![b' '; MAX_LINE_BYTES + 1];
        line.push(b'\n');
        assert_eq!(History::parse(&line).unwrap_err().cause, "line_too_large");
    }
}
