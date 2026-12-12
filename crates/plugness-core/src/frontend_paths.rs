//! Deterministic directory inputs for locked frontend discovery.
//!
//! Installation layout is supplied by the caller. No environment, current
//! directory or filesystem is consulted or changed by this module.
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    WorkingDirectoryNotAbsolute,
    /// Windows drive-relative paths require hidden per-drive process state.
    DriveRelative(PathBuf),
    Unresolved(PathBuf),
}

/// Bundled directories precede native PATH entries. Empty PATH entries mean
/// the explicit working directory; absent PATH adds nothing. Relative entries
/// resolve against that directory before frontend processes change cwd.
///
/// Preserve first occurrence and native path spelling without canonicalizing:
/// absent directories are legitimate search inputs, and collapsing `..` could
/// change symlink traversal. Deduplication uses PathBuf equality; no case folding
/// or filesystem alias detection is attempted. No implicit cwd entry is added.
pub fn directories(
    cwd: &Path,
    bundled: &[PathBuf],
    path: Option<&OsStr>,
) -> Result<Vec<PathBuf>, Error> {
    if !cwd.is_absolute() {
        return Err(Error::WorkingDirectoryNotAbsolute);
    }
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    let entries = bundled
        .iter()
        .cloned()
        .chain(path.into_iter().flat_map(std::env::split_paths));
    for entry in entries {
        // A path such as C:bin is not equivalent to cwd.join("bin"). Do
        // not consult the process's per-drive working directory to resolve it.
        if !entry.is_absolute() && matches!(entry.components().next(), Some(Component::Prefix(_))) {
            return Err(Error::DriveRelative(entry));
        }
        let resolved = if entry.is_absolute() {
            entry
        } else {
            cwd.join(&entry)
        };
        if !resolved.is_absolute() {
            return Err(Error::Unresolved(resolved));
        }
        if seen.insert(resolved.clone()) {
            result.push(resolved);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cwd() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\workspace")
        } else {
            PathBuf::from("/workspace")
        }
    }

    #[test]
    fn bundled_first_relative_resolution_and_duplicates_preserve_order() {
        let cwd = cwd();
        let bundle = cwd.join("bundle");
        let path = std::env::join_paths([
            PathBuf::from("bin"),
            bundle.clone(),
            PathBuf::new(),
            PathBuf::from("bin"),
            cwd.join("absent"),
        ])
        .unwrap();
        assert_eq!(
            directories(&cwd, std::slice::from_ref(&bundle), Some(&path)).unwrap(),
            vec![bundle, cwd.join("bin"), cwd.clone(), cwd.join("absent")]
        );
        assert!(directories(&cwd, &[], None).unwrap().is_empty());
        assert_eq!(
            directories(&cwd, &[], Some(OsStr::new(""))).unwrap(),
            vec![cwd.clone()]
        );
        assert_eq!(
            directories(&cwd, &[PathBuf::from("bundle")], None).unwrap(),
            vec![cwd.join("bundle")]
        );
        assert_eq!(
            directories(Path::new("relative"), &[], None),
            Err(Error::WorkingDirectoryNotAbsolute)
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_uses_semicolons_and_native_quotes_without_drive_state() {
        let cwd = cwd();
        let path = OsStr::new(r#""C:\Program Files\frontend";D:\bin;;relative"#);
        assert_eq!(
            directories(&cwd, &[], Some(path)).unwrap(),
            vec![
                PathBuf::from(r"C:\Program Files\frontend"),
                PathBuf::from(r"D:\bin"),
                cwd.clone(),
                cwd.join("relative")
            ]
        );
        assert_eq!(
            directories(&cwd, &[], Some(OsStr::new(r"C:relative"))),
            Err(Error::DriveRelative(PathBuf::from(r"C:relative")))
        );
        assert_eq!(
            directories(&cwd, &[], Some(OsStr::new(r"\rooted"))).unwrap(),
            vec![PathBuf::from(r"C:\rooted")]
        );
    }

    #[cfg(unix)]
    #[test]
    fn unix_colons_and_non_utf8_path_entries_are_preserved() {
        use std::os::unix::ffi::OsStrExt;
        let cwd = cwd();
        assert_eq!(
            directories(&cwd, &[], Some(OsStr::new("/bin::relative"))).unwrap(),
            vec![PathBuf::from("/bin"), cwd.clone(), cwd.join("relative")]
        );
        let raw = OsStr::from_bytes(b"nonutf8-\xff");
        assert_eq!(
            directories(&cwd, &[], Some(raw)).unwrap(),
            vec![cwd.join(raw)]
        );
    }
}
