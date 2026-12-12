//! Filesystem observations for RS-POLICY-16. No authorization or writes.
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    Io(io::Error),
}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn native_shape(path: &Path) -> Result<(), Error> {
    let text = path.to_str().ok_or(Error::Invalid("non_utf8_path"))?;
    if text.is_empty() || text.contains('\0') {
        return Err(Error::Invalid("invalid_path"));
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if path.has_root() && !path.is_absolute() {
            return Err(Error::Invalid("root_relative_path"));
        }
        for component in path.components() {
            match component {
                Component::Prefix(prefix) => match prefix.kind() {
                    Prefix::Disk(_)
                    | Prefix::VerbatimDisk(_)
                    | Prefix::UNC(..)
                    | Prefix::VerbatimUNC(..)
                        if path.is_absolute() => {}
                    _ => return Err(Error::Invalid("unsupported_path_prefix")),
                },
                Component::Normal(name) => {
                    let name = name.to_str().ok_or(Error::Invalid("non_utf8_path"))?;
                    if name.contains(':') || name.ends_with(['.', ' ']) {
                        return Err(Error::Invalid("ambiguous_windows_name"));
                    }
                    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
                    if matches!(
                        stem.as_str(),
                        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                    ) || stem
                        .strip_prefix("COM")
                        .or_else(|| stem.strip_prefix("LPT"))
                        .is_some_and(|n| {
                            matches!(
                                n,
                                "1" | "2"
                                    | "3"
                                    | "4"
                                    | "5"
                                    | "6"
                                    | "7"
                                    | "8"
                                    | "9"
                                    | "¹"
                                    | "²"
                                    | "³"
                            )
                        })
                    {
                        return Err(Error::Invalid("windows_device_name"));
                    }
                }
                _ => (),
            }
        }
    }
    Ok(())
}

fn display_path(path: PathBuf) -> Result<String, Error> {
    let text = path.to_str().ok_or(Error::Invalid("non_utf8_path"))?;
    #[cfg(windows)]
    {
        let result = if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            format!("//{}", unc.replace('\\', "/"))
        } else {
            text.strip_prefix(r"\\?\")
                .unwrap_or(text)
                .replace('\\', "/")
        };
        Ok(result)
    }
    #[cfg(not(windows))]
    {
        Ok(text.to_owned())
    }
}

/// Resolve the supplied native path against an existing absolute tool cwd.
/// Existing components are canonicalized before processing subsequent `..`.
/// A missing final subtree is represented beneath its observed real ancestor;
/// parent traversal after missing components is refused rather than invented.
/// The result is a point-in-time observation, not a race-proof execution handle.
pub fn normalize(path: &Path, cwd: &Path) -> Result<String, Error> {
    native_shape(path)?;
    native_shape(cwd)?;
    if !cwd.is_absolute() {
        return Err(Error::Invalid("cwd_not_absolute"));
    }
    let canonical_cwd = fs::canonicalize(cwd)?;
    if !fs::metadata(&canonical_cwd)?.is_dir() {
        return Err(Error::Invalid("cwd_not_directory"));
    }
    let mut current = if path.is_absolute() {
        PathBuf::new()
    } else {
        canonical_cwd
    };
    let mut missing = false;
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => current.push(prefix.as_os_str()),
            Component::RootDir => current.push(component.as_os_str()),
            Component::CurDir => (),
            Component::ParentDir => {
                if missing {
                    return Err(Error::Invalid("parent_after_missing_path"));
                }
                if !fs::metadata(&current)?.is_dir() {
                    return Err(Error::Invalid("non_directory_parent"));
                }
                current.pop();
            }
            Component::Normal(name) => {
                if !missing && !fs::metadata(&current)?.is_dir() {
                    return Err(Error::Invalid("non_directory_parent"));
                }
                current.push(name);
                if missing {
                    continue;
                }
                match fs::symlink_metadata(&current) {
                    Ok(_) => current = fs::canonicalize(&current)?,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => missing = true,
                    Err(error) => return Err(error.into()),
                }
            }
        }
    }
    display_path(current)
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
                "plugness-policy-path-{}-{}",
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
    fn normalizes_existing_and_missing_targets_without_creating_them() {
        let root = Root::new();
        fs::create_dir(root.0.join("inside")).unwrap();
        fs::write(root.0.join("inside/file"), b"fixture").unwrap();
        let expected = display_path(fs::canonicalize(root.0.join("inside/file")).unwrap()).unwrap();
        assert_eq!(
            normalize(Path::new("inside/../inside/file"), &root.0).unwrap(),
            expected
        );
        assert_eq!(
            normalize(&root.0.join("inside/file"), &root.0).unwrap(),
            expected
        );
        let absent = normalize(Path::new("inside/new/deeper/file"), &root.0).unwrap();
        assert!(absent.ends_with("/inside/new/deeper/file"));
        assert!(!root.0.join("inside/new").exists());
        assert!(normalize(Path::new("inside/new/../file"), &root.0).is_err());
        assert!(normalize(Path::new("inside/file/child"), &root.0).is_err());
        assert!(normalize(Path::new("inside/file/.."), &root.0).is_err());
    }
    #[test]
    fn refuses_unusable_context_and_preserves_case() {
        let root = Root::new();
        assert!(normalize(Path::new(""), &root.0).is_err());
        assert!(normalize(Path::new("x"), Path::new("relative")).is_err());
        assert!(normalize(Path::new("x"), &root.0.join("missing")).is_err());
        let path = normalize(Path::new("MixedCase"), &root.0).unwrap();
        assert!(path.ends_with("/MixedCase"));
        #[cfg(windows)]
        {
            assert!(!path.starts_with("//?/"));
            for ambiguous in [
                r"C:relative",
                r"\root-relative",
                r"\\.\NUL",
                "NUL.txt",
                "file:stream",
                "trailing.",
                "trailing ",
            ] {
                assert!(
                    normalize(Path::new(ambiguous), &root.0).is_err(),
                    "{ambiguous}"
                );
            }
        }
    }
    #[cfg(windows)]
    #[test]
    #[ignore = "requires filesystem permission to create a Windows junction"]
    fn resolves_junction_before_parent_and_missing_leaf() {
        let root = Root::new();
        fs::create_dir_all(root.0.join("outside/child")).unwrap();
        let link = root.0.join("junction");
        let target = root.0.join("outside").join("child");
        // Directory junction creation needs no developer-mode symlink privilege.
        let output = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "junction creation failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected = display_path(fs::canonicalize(root.0.join("outside")).unwrap()).unwrap();
        assert_eq!(
            normalize(Path::new("junction/.."), &root.0).unwrap(),
            expected
        );
        assert!(
            normalize(Path::new("junction/new"), &root.0)
                .unwrap()
                .ends_with("/outside/child/new")
        );
        assert!(!target.join("new").exists());
    }
    #[cfg(unix)]
    #[test]
    fn resolves_link_before_parent_and_rejects_dangling_link() {
        use std::os::unix::fs::symlink;
        let root = Root::new();
        fs::create_dir_all(root.0.join("outside/child")).unwrap();
        symlink(root.0.join("outside/child"), root.0.join("link")).unwrap();
        let expected = display_path(fs::canonicalize(root.0.join("outside")).unwrap()).unwrap();
        assert_eq!(normalize(Path::new("link/.."), &root.0).unwrap(), expected);
        assert!(
            normalize(Path::new("link/new"), &root.0)
                .unwrap()
                .ends_with("/outside/child/new")
        );
        symlink(root.0.join("nonexistent"), root.0.join("dangling")).unwrap();
        assert!(normalize(Path::new("dangling/file"), &root.0).is_err());
    }
}
