//! Same-directory temporary files: complete bytes are flushed before publication.
//! Callers own path authorization and parent directory creation. These helpers
//! provide file visibility atomicity, not a multi-file transaction or a promise
//! of directory-entry durability across power loss on every filesystem.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct Staged {
    path: PathBuf,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn stage(target: &Path, bytes: &[u8]) -> io::Result<Staged> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "target needs an explicit parent",
            )
        })?;
    if target.file_name().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "target needs a file name",
        ));
    }
    for _ in 0..128 {
        let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".plugness-tmp-{}-{sequence}", std::process::id()));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let staged = Staged { path };
        // Drop the handle before cleanup on every path, including Windows errors.
        let result = file
            .write_all(bytes)
            .and_then(|()| file.flush())
            .and_then(|()| file.sync_all());
        drop(file);
        result?;
        return Ok(staged);
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "temporary file collision limit",
    ))
}

/// Replace one file atomically. A failed rename leaves the old target intact;
/// never delete the target first or fall back to copying bytes over it.
pub fn replace(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let staged = stage(target, bytes)?;
    crate::private_state::replace_file(&staged.path, target)
}

/// Publish complete bytes exclusively; even an identical existing file conflicts.
pub(crate) fn create_new(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let staged = stage(target, bytes)?;
    plugness_platform::publish_file_no_replace(&staged.path, target)
}

#[derive(Debug, PartialEq, Eq)]
pub enum ImmutableWrite {
    Created,
    KeptIdentical,
}

/// Publish once without overwriting an existing snapshot. A native no-replace
/// rename installs already-flushed bytes atomically on the same filesystem,
/// including filesystems that prohibit hard links. Different existing bytes survive.
pub fn write_immutable(target: &Path, bytes: &[u8]) -> io::Result<ImmutableWrite> {
    let staged = stage(target, bytes)?;
    match plugness_platform::publish_file_no_replace(&staged.path, target) {
        Ok(()) => Ok(ImmutableWrite::Created),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let mut existing = File::open(target)?;
            if existing.metadata()?.len() != bytes.len() as u64 {
                return Err(error);
            }
            use std::io::Read;
            let mut buffer = [0u8; 8192];
            let mut offset = 0;
            loop {
                let count = existing.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                if bytes.get(offset..offset + count) != Some(&buffer[..count]) {
                    return Err(error);
                }
                offset += count;
            }
            if offset == bytes.len() {
                Ok(ImmutableWrite::KeptIdentical)
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-atomic-test-{}-{}",
                std::process::id(),
                NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn immutable_publication_preserves_existing_bytes_and_cleans_staging() {
        let dir = Directory::new();
        let target = dir.0.join("snapshot.json");
        assert_eq!(
            write_immutable(&target, b"first").unwrap(),
            ImmutableWrite::Created
        );
        assert_eq!(
            write_immutable(&target, b"first").unwrap(),
            ImmutableWrite::KeptIdentical
        );
        assert!(write_immutable(&target, b"other").is_err());
        assert!(write_immutable(&target, b"longer").is_err());
        assert_eq!(fs::read(&target).unwrap(), b"first");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn concurrent_immutable_writers_publish_exactly_one_complete_candidate() {
        let dir = Directory::new();
        let target = dir.0.join("snapshot.json");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        let writers: Vec<_> = (0..8u8)
            .map(|id| {
                let target = target.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let bytes = vec![id; 65536];
                    barrier.wait();
                    (id, write_immutable(&target, &bytes))
                })
            })
            .collect();
        let results: Vec<_> = writers
            .into_iter()
            .map(|writer| writer.join().unwrap())
            .collect();
        let winners: Vec<_> = results
            .iter()
            .filter(|(_, result)| result.is_ok())
            .collect();
        assert_eq!(winners.len(), 1);
        assert_eq!(winners[0].1.as_ref().unwrap(), &ImmutableWrite::Created);
        assert_eq!(fs::read(&target).unwrap(), vec![winners[0].0; 65536]);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn replace_publishes_complete_file_and_failure_keeps_target() {
        let dir = Directory::new();
        let target = dir.0.join("origin.json");
        replace(&target, b"old").unwrap();
        replace(&target, b"new content").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new content");
        let folder = dir.0.join("directory");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("keep"), b"retained").unwrap();
        assert!(replace(&folder, b"cannot replace directory").is_err());
        assert_eq!(fs::read(folder.join("keep")).unwrap(), b"retained");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
    }
}
