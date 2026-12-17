//! Preflight and backup phase of IF-HOST-48/53. Never writes managed targets.
//! The caller must obtain confirmation and complete plan gates before storing.
#[cfg(test)]
use crate::atomic_file;
use crate::source_reader;
use plugness_ir::{backup_record, canonical};
use plugness_types::{ProjectPath, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub struct Change {
    pub path: ProjectPath,
    /// Exact byte hash observed by the proposal; None means confirmed absent.
    pub before: Option<Sha256>,
    pub after: Vec<u8>,
}
struct Saved {
    path: ProjectPath,
    bytes: Option<Vec<u8>>,
}
pub struct Prepared {
    root: PathBuf,
    changed: Vec<Saved>,
    max_bytes: u64,
}
#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    Io(io::Error),
    UnsafePath,
    Read(source_reader::Error),
    Changed,
}
impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}
fn reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}
/// Walk each ancestor; never create through an existing link/junction.
/// This rejects observed redirection, not hostile concurrent ancestor swaps.
pub(crate) fn parents(root: &Path, relative: &str, create: bool) -> Result<PathBuf, Error> {
    let mut current = root.to_path_buf();
    for part in relative.split('/') {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.is_dir() && !reparse(&meta) => {}
            Ok(_) => return Err(Error::UnsafePath),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if !create {
                    return Ok(current);
                }
                fs::create_dir(&current)?;
            }
            Err(error) => return Err(error.into()),
        }
        if !current.canonicalize()?.starts_with(root) {
            return Err(Error::UnsafePath);
        }
    }
    Ok(current)
}
pub(crate) fn observe(
    root: &Path,
    path: &ProjectPath,
    max_bytes: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let text = path.as_str();
    if let Some((parent, _)) = text.rsplit_once('/') {
        parents(root, parent, false)?;
    }
    let target = root.join(text);
    match fs::symlink_metadata(&target) {
        Ok(meta) if meta.is_file() && !reparse(&meta) => {}
        Ok(_) => return Err(Error::UnsafePath),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let (read, bytes) = source_reader::read_bytes(root, path, max_bytes).map_err(Error::Read)?;
    if read.before.size != read.after.size || read.before.mtime_ms != read.after.mtime_ms {
        return Err(Error::Changed);
    }
    Ok(Some(bytes))
}
fn hash(bytes: &[u8]) -> Sha256 {
    canonical::sha256_hex(bytes).parse().unwrap()
}

/// Validate every path before observations, then compare proposal hashes with
/// fresh bounded reads. All originals are retained before any backup write.
pub fn prepare(root: &Path, changes: &[Change], max_bytes: u64) -> Result<Prepared, Error> {
    let records: Vec<_> = changes
        .iter()
        .map(|change| backup_record::File {
            path: change.path.clone(),
            sha256_before: change.before.clone(),
        })
        .collect();
    // Reuse the complete path-set validator before touching the filesystem.
    backup_record::encode(&"0".repeat(64).parse().unwrap(), "claude", &records)
        .map_err(Error::Invalid)?;
    let root = root.canonicalize()?;
    if !root.is_dir() {
        return Err(Error::UnsafePath);
    }
    let mut changed = Vec::new();
    for change in changes {
        let bytes = observe(&root, &change.path, max_bytes)?;
        if bytes.as_deref().map(hash) != change.before {
            return Err(Error::Changed);
        }
        if bytes.as_deref() != Some(change.after.as_slice()) {
            changed.push(Saved {
                path: change.path.clone(),
                bytes,
            });
        }
    }
    changed.sort_by(|left, right| left.path.as_str().cmp(right.path.as_str()));
    Ok(Prepared {
        root,
        changed,
        max_bytes,
    })
}
impl Prepared {
    pub fn changed_count(&self) -> usize {
        self.changed.len()
    }

    /// Returns None without creating directories for a byte-identical apply.
    /// Collision refuses overwrite. Errors preserve any completed backup copies;
    /// managed files remain untouched. backup.json is published last.
    pub fn store(
        self,
        timestamp: &str,
        snapshot: &Sha256,
        host: &str,
    ) -> Result<Option<PathBuf>, Error> {
        self.store_with(timestamp, snapshot, host, |path, bytes| {
            // State directories have a protected owner-only ACL on Windows.
            // Use the native exclusive publication path rather than hard links,
            // which Windows can reject under that protected directory policy.
            crate::private_state::write(path, bytes, false)
        })
    }
    fn store_with(
        self,
        timestamp: &str,
        snapshot: &Sha256,
        host: &str,
        mut publish: impl FnMut(&Path, &[u8]) -> io::Result<()>,
    ) -> Result<Option<PathBuf>, Error> {
        let directory = backup_record::directory(timestamp, snapshot).map_err(Error::Invalid)?;
        let records: Vec<_> = self
            .changed
            .iter()
            .map(|saved| backup_record::File {
                path: saved.path.clone(),
                sha256_before: saved.bytes.as_deref().map(hash),
            })
            .collect();
        let manifest = backup_record::encode(snapshot, host, &records).map_err(Error::Invalid)?;
        if self.changed.is_empty() {
            return Ok(None);
        }
        for saved in &self.changed {
            if observe(&self.root, &saved.path, self.max_bytes)? != saved.bytes {
                return Err(Error::Changed);
            }
        }
        let parent = parents(&self.root, ".plugness/state/backups", true)?;
        let mut destination = parent.join(directory);
        // Exclusive directory claim means an old backup can never be merged.
        // Its name counts seconds, and two Agents may start within one.
        let mut attempts = 0;
        while let Err(error) = fs::create_dir(&destination) {
            attempts += 1;
            if error.kind() != io::ErrorKind::AlreadyExists || attempts > 5 {
                return Err(error.into());
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
            let now = crate::ipc_runtime::unix_millis()
                .map_err(|_| Error::Invalid("backup_clock"))?;
            let name = backup_record::directory(&crate::native_builtin::timestamp(now), snapshot)
                .map_err(Error::Invalid)?;
            destination = parent.join(name);
        }
        for saved in &self.changed {
            if let Some(bytes) = &saved.bytes {
                if let Some((parent, _)) = saved.path.as_str().rsplit_once('/') {
                    parents(&destination, parent, true)?;
                }
                publish(&destination.join(saved.path.as_str()), bytes)?;
            }
        }
        publish(&destination.join("backup.json"), &manifest)?;
        Ok(Some(destination))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-backup-{}-{}",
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
    fn change(path: &str, before: Option<&[u8]>, after: &[u8]) -> Change {
        Change {
            path: path.parse().unwrap(),
            before: before.map(hash),
            after: after.to_vec(),
        }
    }
    fn snapshot() -> Sha256 {
        "a".repeat(64).parse().unwrap()
    }
    #[test]
    fn backup_failure_preserves_targets_and_never_publishes_completion_manifest() {
        let root = Root::new();
        fs::write(root.0.join("a"), b"first").unwrap();
        fs::write(root.0.join("b"), b"second").unwrap();
        let prepared = prepare(
            &root.0,
            &[
                change("a", Some(b"first"), b"new"),
                change("b", Some(b"second"), b"new"),
            ],
            1024,
        )
        .unwrap();
        let mut writes = 0;
        let result =
            prepared.store_with("20261130T010203Z", &snapshot(), "claude", |path, bytes| {
                writes += 1;
                if writes == 2 {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "injected backup failure",
                    ));
                }
                atomic_file::write_immutable(path, bytes).map(|_| ())
            });
        assert!(matches!(result, Err(Error::Io(_))));
        let backup = root
            .0
            .join(".plugness/state/backups/20261130T010203Z-aaaaaaaa");
        assert_eq!(fs::read(backup.join("a")).unwrap(), b"first");
        assert!(!backup.join("backup.json").exists());
        assert_eq!(fs::read(root.0.join("a")).unwrap(), b"first");
        assert_eq!(fs::read(root.0.join("b")).unwrap(), b"second");
        assert!(!root.0.join(".plugness/state/applied.json").exists());
    }
    #[test]
    fn two_applies_within_one_second_keep_two_backups() {
        let root = Root::new();
        fs::write(root.0.join("a"), b"first").unwrap();
        let store = || {
            prepare(&root.0, &[change("a", Some(b"first"), b"new")], 1024)
                .unwrap()
                .store("20261130T010203Z", &"a".repeat(64).parse().unwrap(), "claude")
                .unwrap()
                .unwrap()
        };
        let (one, two) = (store(), store());
        assert_ne!(one, two);
        assert_eq!(fs::read(one.join("a")).unwrap(), fs::read(two.join("a")).unwrap());
    }
    #[cfg(unix)]
    #[test]
    fn linked_backup_ancestor_is_rejected_without_outside_writes() {
        let root = Root::new();
        let outside = Root::new();
        std::os::unix::fs::symlink(&outside.0, root.0.join(".plugness")).unwrap();
        let prepared = prepare(&root.0, &[change("x", None, b"new")], 1024).unwrap();
        assert!(matches!(
            prepared.store("20261130T010203Z", &snapshot(), "codex"),
            Err(Error::UnsafePath)
        ));
        assert_eq!(fs::read_dir(&outside.0).unwrap().count(), 0);
    }
    #[test]
    fn backs_up_exact_bytes_and_records_absence_without_touching_targets() {
        let root = Root::new();
        let before = b"user\r\nbytes\x00";
        fs::write(root.0.join("CLAUDE.md"), before).unwrap();
        let prepared = prepare(
            &root.0,
            &[
                change("CLAUDE.md", Some(before), b"new"),
                change(".mcp.json", None, b"{}"),
            ],
            1024,
        )
        .unwrap();
        assert_eq!(prepared.changed_count(), 2);
        assert!(!root.0.join(".plugness").exists());
        let backup = prepared
            .store("20261130T010203Z", &snapshot(), "claude")
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(backup.join("CLAUDE.md")).unwrap(), before);
        assert!(!backup.join(".mcp.json").exists());
        let record: serde_json::Value =
            serde_json::from_slice(&fs::read(backup.join("backup.json")).unwrap()).unwrap();
        assert_eq!(record["files"][0]["existed"], false);
        assert_eq!(record["files"][0]["sha256_before"], serde_json::Value::Null);
        assert_eq!(
            record["files"][1]["sha256_before"],
            format!("sha256:{}", hash(before).as_str())
        );
        assert_eq!(fs::read(root.0.join("CLAUDE.md")).unwrap(), before);
        assert!(!root.0.join(".mcp.json").exists());
    }
    #[test]
    fn unchanged_proposal_creates_nothing_and_stale_content_fails_before_backup() {
        let root = Root::new();
        fs::write(root.0.join("x"), b"old").unwrap();
        let same = prepare(&root.0, &[change("x", Some(b"old"), b"old")], 1024).unwrap();
        assert_eq!(same.changed_count(), 0);
        assert!(
            same.store("20261130T010203Z", &snapshot(), "codex")
                .unwrap()
                .is_none()
        );
        assert!(!root.0.join(".plugness").exists());
        let pending = prepare(&root.0, &[change("x", Some(b"old"), b"new")], 1024).unwrap();
        fs::write(root.0.join("x"), b"bad").unwrap();
        assert!(matches!(
            pending.store("20261130T010203Z", &snapshot(), "codex"),
            Err(Error::Changed)
        ));
        assert!(!root.0.join(".plugness").exists());
        assert!(matches!(
            prepare(&root.0, &[change("x", Some(b"old"), b"new")], 1024),
            Err(Error::Changed)
        ));
    }
    #[test]
    fn collision_and_unsafe_parent_never_overwrite_existing_data() {
        let root = Root::new();
        let write = || {
            prepare(&root.0, &[change("x", None, b"new")], 1024)
                .unwrap()
                .store("20261130T010203Z", &snapshot(), "codex")
        };
        let path = write().unwrap().unwrap();
        let original = fs::read(path.join("backup.json")).unwrap();
        assert_ne!(write().unwrap().unwrap(), path);
        assert_eq!(fs::read(path.join("backup.json")).unwrap(), original);
        let unsafe_root = Root::new();
        fs::write(unsafe_root.0.join(".plugness"), b"canary").unwrap();
        let prepared = prepare(&unsafe_root.0, &[change("x", None, b"new")], 1024).unwrap();
        assert!(matches!(
            prepared.store("20261130T010203Z", &snapshot(), "codex"),
            Err(Error::UnsafePath)
        ));
        assert_eq!(
            fs::read(unsafe_root.0.join(".plugness")).unwrap(),
            b"canary"
        );
    }
}
