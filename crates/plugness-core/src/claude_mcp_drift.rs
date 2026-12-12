//! Declarative .mcp.json selection, not proof of installed-host enforcement.
//! Only the named plugness server is managed; other servers remain user-owned.
use plugness_ir::{
    applied_record::{File, Kind},
    managed_drift::{Observation, State},
    managed_json::{self, Selector},
};
use plugness_types::ProjectPath;

pub const ENTRY_ID: &str = "mcp:plugness";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    UnsupportedRecord,
}

pub fn supports(host: &str, path: &ProjectPath) -> bool {
    host == "claude" && path.as_str() == ".mcp.json"
}

fn malformed() -> Observation {
    Observation {
        state: State::Modified,
        actual_sha256: None,
    }
}

/// A recognized recorded ID is necessary: absent/unknown metadata is not an
/// invitation to guess which part was managed by an older or different adapter.
pub fn inspect(bytes: &[u8], file: &File) -> Result<Observation, Error> {
    if file.kind != Kind::JsonEntries
        || file.path.as_str() != ".mcp.json"
        || file.block_lines.is_some()
    {
        return Err(Error::UnsupportedRecord);
    }
    let Some(entries) = &file.entries else {
        return Err(Error::UnsupportedRecord);
    };
    if entries.len() != 1 || entries[0].id != ENTRY_ID {
        return Err(Error::UnsupportedRecord);
    }
    if bytes.len() > plugness_ir::document::MAX_IR_BYTES {
        return Ok(malformed());
    }
    let Ok(document) = plugness_ir::document::parse_unique_json(bytes) else {
        return Ok(malformed());
    };
    if !document.is_object() {
        return Ok(malformed());
    }
    if let Some(servers) = document.get("mcpServers") {
        if !servers.is_object()
            || servers
                .get("plugness")
                .is_some_and(|entry| !entry.is_object())
        {
            return Ok(malformed());
        }
    }
    let Ok(selection) = managed_json::select(
        &document,
        &[Selector {
            id: ENTRY_ID.into(),
            pointer: "/mcpServers/plugness".into(),
        }],
    ) else {
        return Ok(malformed());
    };
    if !selection.missing.is_empty() {
        return Ok(Observation {
            state: State::Missing,
            actual_sha256: None,
        });
    }
    let unchanged = selection.aggregate_sha256 == file.managed_sha256
        && selection.hashes.get(ENTRY_ID) == Some(&entries[0].sha256);
    Ok(Observation {
        state: if unchanged {
            State::Ok
        } else {
            State::Modified
        },
        actual_sha256: Some(selection.aggregate_sha256),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::{applied_record::Entry, canonical};
    use serde_json::{Value, json};

    fn entry() -> Value {
        json!({"command":"plugness","args":["mcp"],"env":{}})
    }
    fn record() -> File {
        File {
            path: ".mcp.json".parse().unwrap(),
            kind: Kind::JsonEntries,
            managed_sha256: canonical::hash(&json!([entry()])).unwrap().parse().unwrap(),
            entries: Some(vec![Entry {
                id: ENTRY_ID.into(),
                sha256: canonical::hash(&entry()).unwrap().parse().unwrap(),
            }]),
            block_lines: None,
        }
    }
    fn observe(value: &Value, record: &File) -> Observation {
        inspect(&serde_json::to_vec(value).unwrap(), record).unwrap()
    }
    #[test]
    fn sibling_servers_and_formatting_do_not_affect_managed_hash() {
        let record = record();
        let first = json!({"mcpServers":{"plugness":entry(),"user":{"command":"user-command"}},"unrelated":true});
        assert_eq!(observe(&first, &record).state, State::Ok);
        let second = json!({"unrelated":false,"mcpServers":{"other":{"url":"https://example.test"},"plugness":entry()}});
        assert_eq!(
            inspect(&serde_json::to_vec_pretty(&second).unwrap(), &record)
                .unwrap()
                .state,
            State::Ok
        );
        assert!(supports("claude", &record.path));
        assert!(!supports("codex", &record.path));
        assert!(!supports("claude", &"nested/.mcp.json".parse().unwrap()));
    }
    #[test]
    fn missing_modified_and_malformed_entries_never_become_clean() {
        let record = record();
        for value in [json!({}), json!({"mcpServers":{}})] {
            assert_eq!(observe(&value, &record).state, State::Missing);
        }
        let mut changed = entry();
        changed["extra"] = json!(true);
        assert_eq!(
            observe(&json!({"mcpServers":{"plugness":changed}}), &record).state,
            State::Modified
        );
        for bytes in [
            b"{\"mcpServers\":{},\"mcpServers\":{}}".as_slice(),
            b"[]",
            b"{",
            b"{\"mcpServers\":null}",
            b"{\"mcpServers\":{\"plugness\":null}}",
        ] {
            let result = inspect(bytes, &record).unwrap();
            assert_eq!(result.state, State::Modified);
            assert!(result.actual_sha256.is_none());
        }
    }
    #[test]
    fn record_scope_and_per_entry_hash_are_required() {
        let mut record = record();
        let document = json!({"mcpServers":{"plugness":entry()}});
        record.entries.as_mut().unwrap()[0].sha256 = "b".repeat(64).parse().unwrap();
        assert_eq!(observe(&document, &record).state, State::Modified);
        record.entries.as_mut().unwrap()[0].id = "unknown".into();
        assert_eq!(inspect(b"{}", &record), Err(Error::UnsupportedRecord));
        record.entries = None;
        assert_eq!(inspect(b"{}", &record), Err(Error::UnsupportedRecord));
    }
}
