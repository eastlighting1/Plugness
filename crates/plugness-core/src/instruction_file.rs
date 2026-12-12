//! Read-only instruction-file proposal. This is one part of a host plan, not
//! a complete plan or permission to apply it. Apply must recheck observations.
use crate::source_reader;
use plugness_ir::{freshness::FileRead, instruction_block, plan};
use plugness_types::{ProjectPath, Sha256};
use sha2::{Digest, Sha256 as Hasher};
use std::{fs, io, path::Path};

pub struct Proposal {
    pub file: plan::File,
    pub before: Option<FileRead>,
    pub content: String,
    /// IF-HOST-54 hashes the managed block; plan hashes the complete file.
    pub managed_sha256: Sha256,
    pub block_lines: usize,
}

#[derive(Debug)]
pub enum Error {
    UnsupportedHost,
    Io(io::Error),
    NotRegularFile,
    Read(source_reader::Error),
    ChangedDuringRead,
    NonUtf8,
    Block(instruction_block::Error),
}

/// Observe a project's shared instruction file and compute exact proposed bytes.
/// No directories, backups, state records or files are created here. The limit
/// bounds existing input bytes, not a fabricated host instruction limit.
pub fn prepare(
    project_root: &Path,
    host: &str,
    snapshot: &Sha256,
    max_existing_bytes: u64,
) -> Result<Proposal, Error> {
    let name = match host {
        "claude" => "CLAUDE.md",
        "codex" => "AGENTS.md",
        _ => return Err(Error::UnsupportedHost),
    };
    let root = project_root.canonicalize().map_err(Error::Io)?;
    if !root.is_dir() {
        return Err(Error::NotRegularFile);
    }
    let path: ProjectPath = name.parse().expect("fixed relative filename");
    let existing = match fs::symlink_metadata(root.join(name)) {
        Ok(metadata) if metadata.file_type().is_file() => true,
        Ok(_) => return Err(Error::NotRegularFile),
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(Error::Io(error)),
    };
    let (before, content) = if existing {
        let (observation, bytes) =
            source_reader::read_bytes(&root, &path, max_existing_bytes).map_err(Error::Read)?;
        if observation.before.size != observation.after.size
            || observation.before.mtime_ms != observation.after.mtime_ms
        {
            return Err(Error::ChangedDuringRead);
        }
        (
            Some(observation),
            String::from_utf8(bytes).map_err(|_| Error::NonUtf8)?,
        )
    } else {
        (None, String::new())
    };
    let block = instruction_block::generate(snapshot);
    let update = instruction_block::replace(&content, &block).map_err(Error::Block)?;
    let hash = format!("{:x}", Hasher::digest(update.content.as_bytes()))
        .parse()
        .expect("SHA-256 hexadecimal");
    let action = if !existing {
        plan::Action::Create
    } else if update.changed {
        plan::Action::Update
    } else {
        plan::Action::Unchanged
    };
    Ok(Proposal {
        file: plan::File {
            path: name.into(),
            action,
            managed: plan::Managed::Block,
            summary: format!(
                "project-wide instruction block ({} lines)",
                update.block_lines
            ),
            sha256: hash,
        },
        before,
        content: update.content,
        managed_sha256: update.managed_sha256,
        block_lines: update.block_lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-instruction-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn proposals_preserve_user_bytes_hash_final_content_and_never_write() {
        let root = Root::new();
        let snapshot = "a".repeat(64).parse().unwrap();
        let created = prepare(&root.0, "codex", &snapshot, 16384).unwrap();
        assert!(matches!(created.file.action, plan::Action::Create));
        assert!(created.before.is_none());
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
        let user = "User guidance\r\nUnicode: 한글\r\n";
        fs::write(root.0.join("AGENTS.md"), user).unwrap();
        let proposed = prepare(&root.0, "codex", &snapshot, 16384).unwrap();
        assert!(matches!(proposed.file.action, plan::Action::Update));
        assert!(proposed.content.starts_with(user));
        assert_eq!(fs::read(root.0.join("AGENTS.md")).unwrap(), user.as_bytes());
        assert_eq!(
            proposed.file.sha256.as_str(),
            format!("{:x}", Hasher::digest(proposed.content.as_bytes()))
        );
        // Materialize only in this test to simulate an apply, then re-plan.
        fs::write(root.0.join("AGENTS.md"), &proposed.content).unwrap();
        let repeated = prepare(&root.0, "codex", &snapshot, 16384).unwrap();
        assert!(matches!(repeated.file.action, plan::Action::Unchanged));
        assert_eq!(repeated.content, proposed.content);
        assert_eq!(repeated.managed_sha256, created.managed_sha256);
        assert_ne!(repeated.file.sha256, created.file.sha256);
        assert!(!root.0.join(".plugness").exists());
    }
    #[test]
    fn invalid_existing_files_are_errors_without_replacement() {
        let root = Root::new();
        let snapshot = "b".repeat(64).parse().unwrap();
        let path = root.0.join("CLAUDE.md");
        fs::write(&path, b"<!-- plugness:begin -->\nunterminated").unwrap();
        assert!(matches!(
            prepare(&root.0, "claude", &snapshot, 4096),
            Err(Error::Block(_))
        ));
        assert_eq!(
            fs::read(&path).unwrap(),
            b"<!-- plugness:begin -->\nunterminated"
        );
        assert!(matches!(
            prepare(&root.0, "claude", &snapshot, 1),
            Err(Error::Read(source_reader::Error::TooLarge))
        ));
        fs::write(&path, [0xff]).unwrap();
        assert!(matches!(
            prepare(&root.0, "claude", &snapshot, 4096),
            Err(Error::NonUtf8)
        ));
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(matches!(
            prepare(&root.0, "claude", &snapshot, 4096),
            Err(Error::NotRegularFile)
        ));
        assert!(matches!(
            prepare(&root.0, "other", &snapshot, 4096),
            Err(Error::UnsupportedHost)
        ));
    }
}
