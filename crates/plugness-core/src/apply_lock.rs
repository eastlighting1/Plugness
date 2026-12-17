//! Cooperative cross-process apply lock; released by OS when handle/process dies.
//! Internal path/policy: immediate Busy, no timeout or stale-file deletion.
use crate::apply_backup;
use std::{
    fs::{self, OpenOptions},
    io,
    path::Path,
};
pub const PATH: &str = ".plugness/state/apply.lock";
#[derive(Debug)]
pub enum Error {
    Busy,
    Io(io::Error),
    UnsafePath,
    Parents(apply_backup::Error),
}
pub struct Guard {
    _file: crate::file_lock::Guard,
}

fn ordinary(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.is_file() && metadata.file_attributes() & 0x400 == 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_file() && !metadata.file_type().is_symlink()
    }
}
/// Acquiring may create only state directories and a persistent lock file.
/// Never delete/replace that file: doing so splits the identity being locked.
/// No PID/time heuristic is needed; only the OS handle's lock owns exclusivity.
pub fn acquire(root: &Path) -> Result<Guard, Error> {
    open(root, PATH)
}
/// Agents of one project start at the same time. Each takes its turn.
pub fn wait(root: &Path, path: &str, limit: std::time::Duration) -> Result<Guard, Error> {
    let deadline = std::time::Instant::now() + limit;
    loop {
        match open(root, path) {
            Err(Error::Busy) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
            result => return result,
        }
    }
}
/// Held from reading the applied configuration until it is written for an
/// Agent that starts, so that two starts never apply over each other.
pub fn starting(root: &Path) -> Result<Guard, &'static str> {
    wait(
        root,
        ".plugness/state/start.lock",
        std::time::Duration::from_secs(120),
    )
    .map_err(|_| "apply_lock_unavailable")
}
fn open(root: &Path, name: &str) -> Result<Guard, Error> {
    let root = root.canonicalize().map_err(Error::Io)?;
    if !root.is_dir() {
        return Err(Error::UnsafePath);
    }
    apply_backup::parents(&root, ".plugness/state", true).map_err(Error::Parents)?;
    let path = root.join(name);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if ordinary(&metadata) => {}
        Ok(_) => return Err(Error::UnsafePath),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(Error::Io(error)),
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(Error::Io)?;
    if !ordinary(&fs::symlink_metadata(&path).map_err(Error::Io)?)
        || !file.metadata().map_err(Error::Io)?.is_file()
        || !path.canonicalize().map_err(Error::Io)?.starts_with(&root)
    {
        return Err(Error::UnsafePath);
    }
    let file = crate::file_lock::Guard::acquire(file).map_err(|error| {
        if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() {
            Error::Busy
        } else {
            Error::Io(error)
        }
    })?;
    Ok(Guard { _file: file })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_handles_release_without_removing_identity() {
        let root =
            std::env::temp_dir().join(format!("plugness-apply-lock-unit-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let first = acquire(&root).unwrap();
        assert!(matches!(acquire(&root), Err(Error::Busy)));
        drop(first);
        assert!(root.join(PATH).exists());
        drop(acquire(&root).unwrap());
        assert!(root.join(PATH).exists());
    }
}
