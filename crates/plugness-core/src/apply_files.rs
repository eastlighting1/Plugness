//! Backup-before-replacement phase, not a complete CLI apply authorization.
//! The caller supplies confirmed, validated proposals; applied.json is separate.
use crate::{
    apply_backup::{self, Change, Error},
    atomic_file,
};
use plugness_ir::canonical;
use plugness_types::{ProjectPath, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Unchanged,
    Written,
    Failed,
    NotWritten,
}
#[derive(Debug)]
pub struct FileState {
    pub path: ProjectPath,
    pub state: State,
}
#[derive(Debug)]
pub struct Report {
    pub backup: Option<PathBuf>,
    pub files: Vec<FileState>,
    /// A failure stops further writes. Earlier writes remain backed up.
    pub failure: Option<Error>,
}
/// Does not update applied.json or perform plan/confirmation gates. The caller
/// must retain the prior record on failure and report every returned file state.
pub fn execute(
    root: &Path,
    changes: &[Change],
    timestamp: &str,
    snapshot: &Sha256,
    host: &str,
    max_bytes: u64,
) -> Result<Report, Error> {
    execute_with(
        root,
        changes,
        timestamp,
        snapshot,
        host,
        max_bytes,
        atomic_file::replace,
    )
}
fn execute_with(
    root: &Path,
    changes: &[Change],
    timestamp: &str,
    snapshot: &Sha256,
    host: &str,
    max_bytes: u64,
    mut replace: impl FnMut(&Path, &[u8]) -> io::Result<()>,
) -> Result<Report, Error> {
    // Managed targets cannot replace internal records, locks, or their backups.
    for change in changes {
        let path = change.path.as_str().to_ascii_lowercase();
        if path == ".plugness" || path == ".plugness/state" || path.starts_with(".plugness/state/")
        {
            return Err(Error::Invalid("internal state is not a managed target"));
        }
    }
    let root = root.canonicalize().map_err(Error::Io)?;
    let prepared = apply_backup::prepare(&root, changes, max_bytes)?;
    let mut ordered: Vec<_> = changes.iter().collect();
    ordered.sort_by(|left, right| left.path.cmp(&right.path));
    let mut report = Report {
        backup: prepared.store(timestamp, snapshot, host)?,
        files: ordered
            .iter()
            .map(|change| FileState {
                path: change.path.clone(),
                state: State::NotWritten,
            })
            .collect(),
        failure: None,
    };
    for (index, change) in ordered.iter().enumerate() {
        let result = (|| {
            let current = apply_backup::observe(&root, &change.path, max_bytes)?;
            let hash = current
                .as_deref()
                .map(|bytes| canonical::sha256_hex(bytes).parse::<Sha256>().unwrap());
            if hash != change.before {
                return Err(Error::Changed);
            }
            if current.as_deref() == Some(change.after.as_slice()) {
                executable_shim(&root, &change.path)?;
                return Ok(State::Unchanged);
            }
            if let Some((parent, _)) = change.path.as_str().rsplit_once('/') {
                apply_backup::parents(&root, parent, true)?;
            }
            // Recheck again after creating parents; never silently rebaseline.
            if apply_backup::observe(&root, &change.path, max_bytes)? != current {
                return Err(Error::Changed);
            }
            replace(&root.join(change.path.as_str()), &change.after).map_err(Error::Io)?;
            crate::failpoints::hit("FP-APPLY-WRITE")
                .map_err(|f| Error::Io(io::Error::other(f.reason())))?;
            executable_shim(&root, &change.path)?;
            Ok(State::Written)
        })();
        match result {
            Ok(state) => report.files[index].state = state,
            Err(error) => {
                report.files[index].state = State::Failed;
                report.failure = Some(error);
                break;
            }
        }
    }
    Ok(report)
}

fn executable_shim(root: &Path, path: &ProjectPath) -> Result<(), Error> {
    #[cfg(target_os = "linux")]
    if [
        ".plugness/generated/bin/claude",
        ".plugness/generated/bin/codex",
    ]
    .contains(&path.as_str())
    {
        use std::os::unix::fs::PermissionsExt;
        let target = root.join(path.as_str());
        let parent =
            plugness_platform::DirectoryBinding::open(target.parent().ok_or(Error::UnsafePath)?)
                .map_err(Error::Io)?;
        let file = parent
            .open_source_file(
                target
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or(Error::UnsafePath)?,
            )
            .map_err(Error::Io)?;
        file.set_permissions(std::fs::Permissions::from_mode(0o755))
            .map_err(Error::Io)?;
        file.sync_all().map_err(Error::Io)?;
    }
    let _ = (root, path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-apply-files-{}-{}",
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
    fn hash(bytes: &[u8]) -> Sha256 {
        canonical::sha256_hex(bytes).parse().unwrap()
    }
    fn change(path: &str, before: Option<&[u8]>, after: &[u8]) -> Change {
        Change {
            path: path.parse().unwrap(),
            before: before.map(hash),
            after: after.to_vec(),
        }
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn shim_mode_uses_no_follow_bound_handle_and_rejects_links() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = Root::new();
        let parent = root.0.join(".plugness/generated/bin");
        fs::create_dir_all(&parent).unwrap();
        let outside = root.0.join("outside");
        fs::write(&outside, b"untouched").unwrap();
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o600)).unwrap();
        let shim = parent.join("claude");
        symlink(&outside, &shim).unwrap();
        let path = ".plugness/generated/bin/claude".parse().unwrap();
        assert!(executable_shim(&root.0, &path).is_err());
        assert_eq!(
            fs::metadata(&outside).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_file(&shim).unwrap();
        fs::hard_link(&outside, &shim).unwrap();
        assert!(executable_shim(&root.0, &path).is_err());
        fs::remove_file(&shim).unwrap();
        fs::write(&shim, b"#!/bin/sh\nexit 0\n").unwrap();
        executable_shim(&root.0, &path).unwrap();
        assert_eq!(
            fs::metadata(&shim).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }
    #[test]
    fn backs_up_all_targets_before_first_write_and_reports_partial_failure() {
        let root = Root::new();
        for name in ["a", "b", "c"] {
            fs::write(root.0.join(name), name).unwrap();
        }
        fs::create_dir_all(root.0.join(".plugness/state")).unwrap();
        fs::write(root.0.join(".plugness/state/applied.json"), b"old record").unwrap();
        let changes = [
            change("c", Some(b"c"), b"C"),
            change("a", Some(b"a"), b"A"),
            change("b", Some(b"b"), b"B"),
        ];
        let backup = root
            .0
            .join(".plugness/state/backups/20261130T010203Z-aaaaaaaa");
        let mut count = 0;
        let report = execute_with(
            &root.0,
            &changes,
            "20261130T010203Z",
            &"a".repeat(64).parse().unwrap(),
            "claude",
            1024,
            |path, bytes| {
                assert!(backup.join("backup.json").exists());
                for name in ["a", "b", "c"] {
                    assert_eq!(fs::read(backup.join(name)).unwrap(), name.as_bytes());
                }
                count += 1;
                if count == 2 {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "injected target failure",
                    ));
                }
                atomic_file::replace(path, bytes)
            },
        )
        .unwrap();
        assert!(report.failure.is_some());
        assert_eq!(
            report
                .files
                .iter()
                .map(|file| &file.state)
                .collect::<Vec<_>>(),
            [&State::Written, &State::Failed, &State::NotWritten]
        );
        assert_eq!(fs::read(root.0.join("a")).unwrap(), b"A");
        assert_eq!(fs::read(root.0.join("b")).unwrap(), b"b");
        assert_eq!(fs::read(root.0.join("c")).unwrap(), b"c");
        assert_eq!(
            fs::read(root.0.join(".plugness/state/applied.json")).unwrap(),
            b"old record"
        );
    }
    #[test]
    fn success_then_identical_apply_creates_no_second_backup() {
        let root = Root::new();
        let snapshot = "a".repeat(64).parse().unwrap();
        let first = execute(
            &root.0,
            &[change("nested/x", None, b"new")],
            "20261130T010203Z",
            &snapshot,
            "codex",
            1024,
        )
        .unwrap();
        assert!(first.failure.is_none());
        assert_eq!(first.files[0].state, State::Written);
        let second = execute(
            &root.0,
            &[change("nested/x", Some(b"new"), b"new")],
            "20261130T020203Z",
            &snapshot,
            "codex",
            1024,
        )
        .unwrap();
        assert!(second.failure.is_none());
        assert!(second.backup.is_none());
        assert_eq!(second.files[0].state, State::Unchanged);
        assert_eq!(
            fs::read_dir(root.0.join(".plugness/state/backups"))
                .unwrap()
                .count(),
            1
        );
    }
    #[test]
    fn intervening_change_is_not_overwritten_and_internal_state_is_rejected() {
        let root = Root::new();
        let snapshot = "a".repeat(64).parse().unwrap();
        let report = execute_with(
            &root.0,
            &[change("a", None, b"A"), change("b", None, b"B")],
            "20261130T010203Z",
            &snapshot,
            "codex",
            1024,
            |path, bytes| {
                atomic_file::replace(path, bytes)?;
                fs::write(root.0.join("b"), b"concurrent user edit")
            },
        )
        .unwrap();
        assert!(matches!(report.failure, Some(Error::Changed)));
        assert_eq!(report.files[1].state, State::Failed);
        assert_eq!(fs::read(root.0.join("b")).unwrap(), b"concurrent user edit");
        assert!(
            execute(
                &root.0,
                &[change(".plugness/state/applied.json", None, b"bad")],
                "20261130T010203Z",
                &snapshot,
                "codex",
                1024
            )
            .is_err()
        );
    }
}
