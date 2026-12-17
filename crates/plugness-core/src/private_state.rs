//! Permission changes are restricted to the fixed core-owned state subtree.
use std::{
    io,
    path::{Path, PathBuf},
};
pub(crate) fn directory(root: &Path, relative: &str) -> io::Result<PathBuf> {
    let binding = plugness_platform::DirectoryBinding::open(root)?;
    let root = binding.path();
    let _: plugness_types::ProjectPath = relative
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "state path"))?;
    if relative != ".plugness/state" && !relative.starts_with(".plugness/state/") {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "outside state subtree",
        ));
    }
    match std::fs::create_dir(root.join(".plugness")) {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error),
    }
    let _plugness = plugness_platform::DirectoryBinding::open(&root.join(".plugness"))?;
    let mut path = root.join(".plugness/state");
    ensure(&path)?;
    for part in relative
        .strip_prefix(".plugness/state/")
        .into_iter()
        .flat_map(|s| s.split('/'))
    {
        path.push(part);
        ensure(&path)?;
    }
    Ok(path)
}
fn ensure(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => plugness_platform::restrict_owned_path(path, true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match plugness_platform::create_owned_directory(path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    plugness_platform::restrict_owned_path(path, true)
                }
                result => result,
            }
        }
        Err(e) => Err(e),
    }
}

pub(crate) fn new_file(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => plugness_platform::restrict_owned_path(path, false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match plugness_platform::create_owned_file(path) {
                Ok(file) => {
                    drop(file);
                    Ok(())
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    plugness_platform::restrict_owned_path(path, false)
                }
                Err(error) => Err(error),
            }
        }
        Err(e) => Err(e),
    }
}

/// Windows refuses to replace a file while another process has it open. Readers
/// hold state files only briefly, so that refusal is retried for a moment.
pub(crate) fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut left = if cfg!(windows) { 100 } else { 0 };
    loop {
        match std::fs::rename(from, to) {
            Err(error)
                if left > 0
                    && (error.kind() == io::ErrorKind::PermissionDenied
                        || error.raw_os_error() == Some(32)) =>
            {
                left -= 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => return result,
        }
    }
}
pub(crate) fn write(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "state file parent"))?;
    let temporary = parent.join(format!(
        ".plugness-private-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = plugness_platform::create_owned_file(&temporary)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if replace {
            replace_file(&temporary, path)
        } else {
            plugness_platform::publish_owned_file(&temporary, path)
        }
    })();
    let _ = std::fs::remove_file(&temporary);
    result
}
