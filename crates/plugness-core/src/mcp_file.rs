//! Read-only proposal for the named Claude project MCP server (IF-HOST-46/47).
//! Producing bytes is not proof of host acceptance or permission to apply them.
use crate::source_reader;
use plugness_ir::{applied_record, canonical, freshness::FileRead, json_member_edit, plan};
use serde_json::json;
use std::{fs, io, path::Path};

pub struct Proposal {
    pub file: plan::File,
    pub record: applied_record::File,
    pub content: Vec<u8>,
    pub before: Option<FileRead>,
}
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    NotRegularFile,
    EmptyExistingFile,
    Read(source_reader::Error),
    ChangedDuringRead,
    Edit(json_member_edit::Error),
}

pub fn prepare(project_root: &Path, max_existing_bytes: u64) -> Result<Proposal, Error> {
    let root = project_root.canonicalize().map_err(Error::Io)?;
    if !root.is_dir() {
        return Err(Error::NotRegularFile);
    }
    let path = ".mcp.json".parse().expect("fixed relative path");
    let existing = match fs::symlink_metadata(root.join(".mcp.json")) {
        Ok(metadata) if metadata.file_type().is_file() => true,
        Ok(_) => return Err(Error::NotRegularFile),
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(Error::Io(error)),
    };
    let (before, bytes) = if existing {
        let (read, bytes) =
            source_reader::read_bytes(&root, &path, max_existing_bytes).map_err(Error::Read)?;
        if read.before.size != read.after.size || read.before.mtime_ms != read.after.mtime_ms {
            return Err(Error::ChangedDuringRead);
        }
        // An existing empty file is malformed, not an absent file.
        if bytes.is_empty() {
            return Err(Error::EmptyExistingFile);
        }
        (Some(read), bytes)
    } else {
        (None, Vec::new())
    };
    let server = json!({"command":"plugness","args":["mcp"]});
    let updated = json_member_edit::upsert(&bytes, &["mcpServers"], "plugness", &server)
        .map_err(Error::Edit)?;
    let action = if !existing {
        plan::Action::Create
    } else if updated.changed {
        plan::Action::Update
    } else {
        plan::Action::Unchanged
    };
    let managed_sha256 = canonical::hash(&json!([server.clone()]))
        .unwrap()
        .parse()
        .unwrap();
    let record = applied_record::File {
        path,
        kind: applied_record::Kind::JsonEntries,
        managed_sha256,
        entries: Some(vec![applied_record::Entry {
            id: crate::claude_mcp_drift::ENTRY_ID.into(),
            sha256: canonical::hash(&server).unwrap().parse().unwrap(),
        }]),
        block_lines: None,
    };
    let hash = canonical::sha256_hex(&updated.bytes).parse().unwrap();
    Ok(Proposal {
        file: plan::File {
            path: ".mcp.json".into(),
            action,
            managed: plan::Managed::Entries,
            summary: "named plugness MCP server".into(),
            sha256: hash,
        },
        record,
        content: updated.bytes,
        before,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    struct Root(PathBuf);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn proposal_preserves_shared_bytes_and_matches_drift_record_without_writes() {
        let root =
            Root(std::env::temp_dir().join(format!("plugness-mcp-file-{}", std::process::id())));
        fs::create_dir(&root.0).unwrap();
        let absent = prepare(&root.0, 8192).unwrap();
        assert!(matches!(absent.file.action, plan::Action::Create));
        assert!(!root.0.join(".mcp.json").exists());
        let before=b"{\r\n  \"custom\" : true, \"mcpServers\" : { \"user\" : {\"command\":\"mine\"}, \"plugness\" : {\"command\":\"old\"} }\r\n}\r\n";
        fs::write(root.0.join(".mcp.json"), before).unwrap();
        let proposed = prepare(&root.0, 8192).unwrap();
        assert!(matches!(proposed.file.action, plan::Action::Update));
        let expected = String::from_utf8(before.to_vec()).unwrap().replace(
            "{\"command\":\"old\"}",
            "{\"args\":[\"mcp\"],\"command\":\"plugness\"}",
        );
        assert_eq!(proposed.content, expected.as_bytes());
        assert_eq!(fs::read(root.0.join(".mcp.json")).unwrap(), before);
        assert_eq!(
            crate::claude_mcp_drift::inspect(&proposed.content, &proposed.record)
                .unwrap()
                .state,
            plugness_ir::managed_drift::State::Ok
        );
        assert_eq!(
            proposed.file.sha256.as_str(),
            canonical::sha256_hex(&proposed.content)
        );
        fs::write(root.0.join(".mcp.json"), &proposed.content).unwrap();
        let repeated = prepare(&root.0, 8192).unwrap();
        assert!(matches!(repeated.file.action, plan::Action::Unchanged));
        assert_eq!(repeated.content, proposed.content);
        assert!(!root.0.join(".plugness").exists());
    }
}
