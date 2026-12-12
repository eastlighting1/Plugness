//! Read-only hook-file proposal from explicit manifest bindings.
//! Permission recipes are explicit; absent recipes retain recorded ownership.
use crate::{claude_hook_edit, claude_settings_drift, drift_inspection, source_reader};
use plugness_ir::{applied_record, canonical, freshness::FileRead, plan};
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
    InvalidAppliedRecord,
    UnsupportedOwnership,
    Edit(claude_hook_edit::Error),
    PermissionEdit(crate::claude_permission_edit::Error),
    InvalidProjection,
    MissingRecordedPermission,
}

pub fn prepare(
    root: &Path,
    hooks: &[claude_hook_edit::Hook],
    max_bytes: u64,
) -> Result<Proposal, Error> {
    prepare_with_permissions(root, hooks, None, max_bytes)
}

pub fn prepare_with_permissions(
    root: &Path,
    hooks: &[claude_hook_edit::Hook],
    desired_permissions: Option<&[crate::claude_permission_edit::Rule]>,
    max_bytes: u64,
) -> Result<Proposal, Error> {
    let root = root.canonicalize().map_err(Error::Io)?;
    if !root.is_dir() {
        return Err(Error::NotRegularFile);
    }
    let path = ".claude/settings.json".parse().unwrap();
    let existing = match fs::symlink_metadata(root.join(".claude/settings.json")) {
        Ok(metadata) if metadata.file_type().is_file() => true,
        Ok(_) => return Err(Error::NotRegularFile),
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(Error::Io(error)),
    };
    let (before, bytes) = if existing {
        let (read, bytes) =
            source_reader::read_bytes(&root, &path, max_bytes).map_err(Error::Read)?;
        if read.before.size != read.after.size || read.before.mtime_ms != read.after.mtime_ms {
            return Err(Error::ChangedDuringRead);
        }
        if bytes.is_empty() {
            return Err(Error::EmptyExistingFile);
        }
        (Some(read), bytes)
    } else {
        (None, Vec::new())
    };
    let mut permissions = Vec::new();
    let applied = drift_inspection::load(&root).map_err(|_| Error::InvalidAppliedRecord)?;
    if let Some(file) = applied
        .as_ref()
        .and_then(|applied| applied.hosts.get("claude"))
        .and_then(|host| host.files.iter().find(|file| file.path == path))
    {
        if file.kind != applied_record::Kind::JsonEntries {
            return Err(Error::UnsupportedOwnership);
        }
        let entries = file.entries.as_ref().ok_or(Error::UnsupportedOwnership)?;
        for entry in entries {
            if entry.id.starts_with("permission:") {
                permissions.push(entry.id.clone());
            } else if !entry.id.starts_with("hook:") {
                return Err(Error::UnsupportedOwnership);
            }
        }
    }
    let mut update = claude_hook_edit::propose(&bytes, hooks).map_err(Error::Edit)?;
    if let Some(desired) = desired_permissions {
        let edited = crate::claude_permission_edit::propose(&update.bytes, &permissions, desired)
            .map_err(Error::PermissionEdit)?;
        update.bytes = edited.bytes;
        permissions = edited.permission_ids;
    }
    update.changed = update.bytes != bytes;
    let value = plugness_ir::document::parse_unique_json(&update.bytes)
        .map_err(|_| Error::InvalidProjection)?;
    let captured = claude_settings_drift::capture(&value, &permissions)
        .map_err(|_| Error::InvalidProjection)?;
    if !captured.missing_permissions.is_empty() {
        return Err(Error::MissingRecordedPermission);
    }
    let action = if !existing {
        plan::Action::Create
    } else if update.changed {
        plan::Action::Update
    } else {
        plan::Action::Unchanged
    };
    Ok(Proposal {
        file: plan::File {
            path: ".claude/settings.json".into(),
            action,
            managed: plan::Managed::Entries,
            summary: format!(
                "{} declared Plugness hook events, {} managed permissions",
                hooks.len(),
                permissions.len()
            ),
            sha256: canonical::sha256_hex(&update.bytes).parse().unwrap(),
        },
        record: applied_record::File {
            path,
            kind: applied_record::Kind::JsonEntries,
            managed_sha256: captured.managed_sha256,
            entries: Some(captured.entries),
            block_lines: None,
        },
        content: update.bytes,
        before,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;
    struct Root(PathBuf);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn readonly_hook_proposal_retains_recorded_permissions_and_is_idempotent() {
        let root = Root(
            std::env::temp_dir().join(format!("plugness-settings-proposal-{}", std::process::id())),
        );
        fs::create_dir(&root.0).unwrap();
        let hooks = vec![claude_hook_edit::Hook {
            event: "PreToolUse".into(),
            matcher: Some("*".into()),
            timeout_seconds: 2,
        }];
        let fresh = prepare(&root.0, &hooks, 16384).unwrap();
        assert!(matches!(fresh.file.action, plan::Action::Create));
        assert!(!root.0.join(".claude").exists());
        fs::create_dir(root.0.join(".claude")).unwrap();
        let before=b"{\r\n \"permissions\": {\"deny\":[\"Bash(rm *)\",\"UserTool\"]}, \"user\":true\r\n}\r\n";
        fs::write(root.0.join(".claude/settings.json"), before).unwrap();
        let captured = claude_settings_drift::capture(
            &serde_json::from_slice(before).unwrap(),
            &["permission:deny:Bash(rm *)".into()],
        )
        .unwrap();
        let record = json!({"schema":1,"snapshot_id":format!("sha256:{}","a".repeat(64)),"hosts":{"claude":{"manifest_version":"fixture","files":[{"path":".claude/settings.json","kind":"json_entries","managed_sha256":format!("sha256:{}",captured.managed_sha256.as_str()),"entries":captured.entries.iter().map(|e|json!({"id":e.id,"sha256":format!("sha256:{}",e.sha256.as_str())})).collect::<Vec<_>>()}]}}});
        fs::create_dir_all(root.0.join(".plugness/state")).unwrap();
        fs::write(
            root.0.join(".plugness/state/applied.json"),
            serde_json::to_vec(&record).unwrap(),
        )
        .unwrap();
        let proposed = prepare(&root.0, &hooks, 16384).unwrap();
        assert_eq!(
            fs::read(root.0.join(".claude/settings.json")).unwrap(),
            before
        );
        assert!(
            proposed
                .record
                .entries
                .as_ref()
                .unwrap()
                .iter()
                .any(|e| e.id == "permission:deny:Bash(rm *)")
        );
        assert_eq!(
            claude_settings_drift::inspect(&proposed.content, &proposed.record)
                .unwrap()
                .state,
            plugness_ir::managed_drift::State::Ok
        );
        fs::write(root.0.join(".claude/settings.json"), &proposed.content).unwrap();
        let again = prepare(&root.0, &hooks, 16384).unwrap();
        assert!(!matches!(again.file.action, plan::Action::Update));
        assert_eq!(again.content, proposed.content);
        let missing = String::from_utf8(proposed.content)
            .unwrap()
            .replace("Bash(rm *)", "Changed");
        fs::write(root.0.join(".claude/settings.json"), missing).unwrap();
        assert!(matches!(
            prepare(&root.0, &hooks, 16384),
            Err(Error::MissingRecordedPermission)
        ));
        let desired = [crate::claude_permission_edit::Rule {
            category: "deny".into(),
            rule: "Bash(rm *)".into(),
        }];
        let repaired = prepare_with_permissions(&root.0, &hooks, Some(&desired), 16384).unwrap();
        assert_eq!(
            claude_settings_drift::inspect(&repaired.content, &repaired.record)
                .unwrap()
                .state,
            plugness_ir::managed_drift::State::Ok
        );
        let parsed: serde_json::Value = serde_json::from_slice(&repaired.content).unwrap();
        assert_eq!(
            parsed["permissions"]["deny"],
            json!(["Changed", "UserTool", "Bash(rm *)"])
        );
        assert!(
            !fs::read(root.0.join(".claude/settings.json"))
                .unwrap()
                .windows(9)
                .any(|s| s == b"Bash(rm *)")
        );
        let collision = [crate::claude_permission_edit::Rule {
            category: "deny".into(),
            rule: "UserTool".into(),
        }];
        assert!(matches!(
            prepare_with_permissions(&root.0, &hooks, Some(&collision), 16384),
            Err(Error::PermissionEdit(
                crate::claude_permission_edit::Error::OwnershipConflict
            ))
        ));
    }
}
