//! Verify proposed managed bytes before recording them. No I/O or authorization.
use crate::{claude_mcp_drift, claude_settings_drift};
use plugness_ir::{
    applied_record::{self, File, Host, Kind, Record},
    instruction_block,
    managed_drift::{self, State},
};
use plugness_types::Sha256;
use std::collections::BTreeMap;

/// Validate mutable typed metadata, then require the exact managed projection
/// to match. User bytes outside shared managed units are intentionally ignored;
/// the commit coordinator separately binds complete target byte hashes.
pub fn verify(
    host: &str,
    snapshot: &Sha256,
    record: &File,
    bytes: &[u8],
) -> Result<(), &'static str> {
    if !["claude", "codex"].contains(&host) {
        return Err("unsupported applied host");
    }
    let wrapper = Record {
        snapshot_id: snapshot.clone(),
        hosts: BTreeMap::from([(
            host.into(),
            Host {
                manifest_version: "verification".into(),
                files: vec![record.clone()],
            },
        )]),
    };
    applied_record::encode(&wrapper).map_err(|_| "invalid applied file metadata")?;
    let observation = match record.kind {
        Kind::Whole => managed_drift::whole(Some(bytes), &record.managed_sha256),
        Kind::Block => {
            let observed = managed_drift::block(Some(bytes), &record.managed_sha256, snapshot);
            if let Some(expected) = record.block_lines.filter(|_| observed.state == State::Ok) {
                let text = std::str::from_utf8(bytes)
                    .map_err(|_| "invalid instruction block UTF-8")?
                    .replace("\r\n", "\n")
                    .replace('\r', "\n");
                let range = instruction_block::locate(&text)
                    .map_err(|_| "invalid instruction block markers")?
                    .ok_or("instruction block missing")?;
                if text[range].lines().count() as u64 != expected {
                    return Err("instruction block line count mismatch");
                }
            }
            observed
        }
        Kind::JsonEntries if claude_mcp_drift::supports(host, &record.path) => {
            claude_mcp_drift::inspect(bytes, record)
                .map_err(|_| "unsupported MCP managed record")?
        }
        Kind::JsonEntries if claude_settings_drift::supports(host, &record.path) => {
            claude_settings_drift::inspect(bytes, record)
                .map_err(|_| "unsupported settings managed record")?
        }
        Kind::JsonEntries => return Err("unsupported managed JSON adapter"),
    };
    if observation.state != State::Ok {
        return Err("proposed bytes do not match managed record");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::canonical;
    use serde_json::json;
    fn snapshot() -> Sha256 {
        "a".repeat(64).parse().unwrap()
    }
    fn file(path: &str, kind: Kind, hash: Sha256) -> File {
        File {
            path: path.parse().unwrap(),
            kind,
            managed_sha256: hash,
            entries: None,
            block_lines: None,
        }
    }
    #[test]
    fn whole_hashes_normalized_bytes_and_rejects_bad_metadata_or_host() {
        let mut record = file(
            "generated.bin",
            Kind::Whole,
            managed_drift::normalized_hash(b"x\n\xff"),
        );
        verify("codex", &snapshot(), &record, b"x\r\n\xff").unwrap();
        assert!(verify("codex", &snapshot(), &record, b"changed").is_err());
        assert!(verify("other", &snapshot(), &record, b"x\n\xff").is_err());
        record.entries = Some(vec![]);
        assert!(verify("codex", &snapshot(), &record, b"x\n\xff").is_err());
        record.entries = None;
        record.block_lines = Some(1);
        assert!(verify("codex", &snapshot(), &record, b"x\n\xff").is_err());
    }
    #[test]
    fn instruction_blocks_require_snapshot_and_actual_optional_line_count() {
        let block = instruction_block::generate(&snapshot());
        let mut record = file("AGENTS.md", Kind::Block, block.sha256().clone());
        record.block_lines = Some(block.lines() as u64);
        let bytes = format!(
            "user text\r\n{}tail\r\n",
            block.text().replace('\n', "\r\n")
        );
        verify("codex", &snapshot(), &record, bytes.as_bytes()).unwrap();
        assert!(
            verify(
                "codex",
                &"b".repeat(64).parse().unwrap(),
                &record,
                bytes.as_bytes()
            )
            .is_err()
        );
        record.block_lines = Some(block.lines() as u64 + 1);
        assert!(verify("codex", &snapshot(), &record, bytes.as_bytes()).is_err());
        record.block_lines = None;
        verify("codex", &snapshot(), &record, bytes.as_bytes()).unwrap();
        assert!(verify("codex", &snapshot(), &record, b"no markers").is_err());
    }
    #[test]
    fn known_mcp_projection_requires_entry_metadata_and_both_hashes() {
        let server = json!({"command":"plugness","args":["mcp"]});
        let mut record = file(
            ".mcp.json",
            Kind::JsonEntries,
            canonical::hash(&json!([server.clone()]))
                .unwrap()
                .parse()
                .unwrap(),
        );
        let bytes = serde_json::to_vec(
            &json!({"user":true,"mcpServers":{"plugness":server,"other":{"command":"user"}}}),
        )
        .unwrap();
        assert!(verify("claude", &snapshot(), &record, &bytes).is_err());
        record.entries = Some(vec![applied_record::Entry {
            id: claude_mcp_drift::ENTRY_ID.into(),
            sha256: canonical::hash(&server).unwrap().parse().unwrap(),
        }]);
        verify("claude", &snapshot(), &record, &bytes).unwrap();
        assert!(verify("codex", &snapshot(), &record, &bytes).is_err());
        record.entries.as_mut().unwrap()[0].sha256 = snapshot();
        assert!(verify("claude", &snapshot(), &record, &bytes).is_err());
        record.path = "unknown.json".parse().unwrap();
        assert!(verify("claude", &snapshot(), &record, &bytes).is_err());
    }
    #[test]
    fn settings_projection_checks_owned_permissions_and_rejects_missing_values() {
        let document = json!({"permissions":{"deny":["Bash(rm *)","user"]}});
        let captured =
            claude_settings_drift::capture(&document, &["permission:deny:Bash(rm *)".into()])
                .unwrap();
        let mut record = file(
            ".claude/settings.json",
            Kind::JsonEntries,
            captured.managed_sha256,
        );
        record.entries = Some(captured.entries);
        verify(
            "claude",
            &snapshot(),
            &record,
            &serde_json::to_vec(&document).unwrap(),
        )
        .unwrap();
        assert!(
            verify(
                "claude",
                &snapshot(),
                &record,
                br#"{"permissions":{"deny":["user"]}}"#
            )
            .is_err()
        );
        assert!(
            verify(
                "claude",
                &snapshot(),
                &record,
                br#"{"permissions":{},"permissions":{}}"#
            )
            .is_err()
        );
    }
}
