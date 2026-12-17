//! IF-HOST-39 executable discovery. Never launches a host or unwraps a session.
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum Error {
    UnsupportedHost,
    RelativeDirectory,
    NotDirectory(PathBuf),
    Io { path: PathBuf, source: io::Error },
    NotFound,
}
fn canonical(path: &Path) -> Result<Option<PathBuf>, Error> {
    match path.canonicalize() {
        Ok(path) => Ok(Some(path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Io {
            path: path.to_owned(),
            source,
        }),
    }
}
fn metadata(path: &Path) -> Result<fs::Metadata, Error> {
    fs::metadata(path).map_err(|source| Error::Io {
        path: path.to_owned(),
        source,
    })
}
/// Resolve the exclusion even before apply has created generated/bin. Existing
/// ancestors are canonicalized so aliases cannot bypass the shim exclusion.
/// Only ordinary missing suffix components are accepted (no unresolved '..').
fn exclusion(path: &Path) -> Result<PathBuf, Error> {
    let mut ancestor = path;
    let mut suffix = Vec::new();
    loop {
        if let Some(mut resolved) = canonical(ancestor)? {
            if !metadata(&resolved)?.is_dir() {
                return Err(Error::NotDirectory(resolved));
            }
            for part in suffix.iter().rev() {
                resolved.push(part);
            }
            return Ok(resolved);
        }
        // A dangling link is not an absent directory we may normalize away.
        match fs::symlink_metadata(ancestor) {
            Ok(_) => return Err(Error::NotDirectory(ancestor.to_owned())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(source) => return Err(Error::Io { path: ancestor.to_owned(), source }),
        }
        match ancestor.components().next_back() {
            Some(std::path::Component::Normal(part)) => suffix.push(part.to_os_string()),
            _ => return Err(Error::NotFound),
        }
        ancestor = ancestor.parent().ok_or(Error::NotFound)?;
    }
}
fn usable(metadata: &fs::Metadata) -> bool {
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}
fn candidates(directory: &Path, host: &str) -> Vec<PathBuf> {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut paths = vec![directory.join(if cfg!(windows) { format!("{host}.exe") } else { host.into() })];
    // npm's Windows command is a script shim. Resolve the known native package
    // layout without evaluating that script or consulting PATHEXT. The normal
    // canonical exclusion and subsequent binary/version checks still apply.
    #[cfg(all(windows, target_arch = "x86_64"))]
    if host == "codex" {
        for relative in [
            "node_modules/@openai/codex/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/codex/codex.exe",
            "node_modules/@openai/codex/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/bin/codex.exe",
            "node_modules/@openai/codex/vendor/x86_64-pc-windows-msvc/codex/codex.exe",
            "node_modules/@openai/codex/vendor/x86_64-pc-windows-msvc/bin/codex.exe",
        ] {
            paths.push(directory.join(relative));
        }
    }
    paths
}
/// Searches supplied absolute PATH entries in order, excluding the canonical
/// shim directory and every candidate resolved inside it (including aliases).
/// Windows checks only the exact .exe name, never PATHEXT/cmd/PowerShell wrappers.
/// Linux requires an executable regular file. Format/version checks belong to
/// the host adapter before any launch; finding a file is not authorization.
pub fn find(host: &str, directories: &[PathBuf], shim_directory: &Path) -> Result<PathBuf, Error> {
    if !["claude", "codex"].contains(&host) {
        return Err(Error::UnsupportedHost);
    }
    if !shim_directory.is_absolute() || directories.iter().any(|path| !path.is_absolute()) {
        return Err(Error::RelativeDirectory);
    }
    let shim = exclusion(shim_directory)?;
    let mut seen = BTreeSet::new();
    for directory in directories {
        let Some(directory) = canonical(directory)? else {
            continue;
        };
        if directory == shim || !seen.insert(directory.clone()) {
            continue;
        }
        if !metadata(&directory)?.is_dir() {
            return Err(Error::NotDirectory(directory));
        }
        for path in candidates(&directory, host) {
            let Some(candidate) = canonical(&path)? else { continue; };
            if candidate.starts_with(&shim) { continue; }
            if usable(&metadata(&candidate)?) { return Ok(candidate); }
        }
    }
    Err(Error::NotFound)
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
                "plugness-host-find-{}-{}",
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
    fn file(directory: &Path, host: &str) -> PathBuf {
        let path = directory.join(if cfg!(windows) {
            format!("{host}.exe")
        } else {
            host.into()
        });
        fs::write(&path, b"fixture executable, never launched").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        path
    }
    #[test]
    fn shim_first_duplicates_and_missing_entries_preserve_search_order() {
        let root = Root::new();
        let shim = root.0.join("shim");
        let first = root.0.join("first");
        let second = root.0.join("second");
        for directory in [&shim, &first, &second] {
            fs::create_dir(directory).unwrap();
            file(directory, "codex");
        }
        let found = find(
            "codex",
            &[
                shim.clone(),
                shim.join("."),
                root.0.join("missing"),
                first.clone(),
                first.join("."),
                second,
            ],
            &shim,
        )
        .unwrap();
        assert_eq!(
            found,
            first
                .join(if cfg!(windows) { "codex.exe" } else { "codex" })
                .canonicalize()
                .unwrap()
        );
        assert!(matches!(
            find("claude", &[shim.clone(), first], &shim),
            Err(Error::NotFound)
        ));
    }
    #[test]
    fn fresh_project_discovers_host_without_creating_generated_directory() {
        let root = Root::new();
        let directory = root.0.join("bin");
        fs::create_dir(&directory).unwrap();
        let host = file(&directory, "codex");
        let shim = root.0.join(".plugness/generated/bin");
        assert_eq!(find("codex", &[directory], &shim).unwrap(), host.canonicalize().unwrap());
        assert!(!root.0.join(".plugness").exists());
        fs::write(root.0.join("not-a-directory"), b"x").unwrap();
        assert!(find("codex", &[], &root.0.join("not-a-directory/bin")).is_err());
        assert!(find("codex", &[], &root.0.join("missing/../bin")).is_err());
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn npm_native_package_is_found_without_executing_wrapper() {
        let root = Root::new();
        let npm = root.0.join("npm");
        fs::create_dir(&npm).unwrap();
        fs::write(npm.join("codex.cmd"), b"must never execute").unwrap();
        let shim = root.0.join("generated/bin");
        assert!(matches!(find("codex", &[npm.clone()], &shim), Err(Error::NotFound)));
        let native = candidates(&npm, "codex")[1].clone();
        fs::create_dir_all(native.parent().unwrap()).unwrap();
        fs::write(&native, b"not executed by discovery").unwrap();
        assert_eq!(find("codex", &[npm.clone()], &shim).unwrap(), native.canonicalize().unwrap());
        let direct = file(&npm, "codex");
        assert_eq!(find("codex", &[npm], &shim).unwrap(), direct.canonicalize().unwrap());
    }
    #[test]
    fn invalid_inputs_and_unusable_candidates_never_produce_a_host() {
        let root = Root::new();
        let shim = root.0.join("shim");
        let directory = root.0.join("bin");
        fs::create_dir(&shim).unwrap();
        fs::create_dir(&directory).unwrap();
        assert!(matches!(
            find("other", &[], &shim),
            Err(Error::UnsupportedHost)
        ));
        assert!(matches!(
            find("codex", &[PathBuf::from("relative")], &shim),
            Err(Error::RelativeDirectory)
        ));
        fs::create_dir(directory.join(if cfg!(windows) { "codex.exe" } else { "codex" })).unwrap();
        assert!(matches!(
            find("codex", &[directory], &shim),
            Err(Error::NotFound)
        ));
        let bad = root.0.join("file");
        fs::write(&bad, b"x").unwrap();
        assert!(matches!(
            find("codex", &[bad], &shim),
            Err(Error::NotDirectory(_))
        ));
    }
    #[cfg(unix)]
    #[test]
    fn aliases_to_shim_and_nonexecutable_files_are_skipped() {
        let root = Root::new();
        let shim = root.0.join("shim");
        let aliases = root.0.join("aliases");
        let real = root.0.join("real");
        for directory in [&shim, &aliases, &real] {
            fs::create_dir(directory).unwrap();
        }
        let shim_file = file(&shim, "claude");
        let real_file = file(&real, "claude");
        std::os::unix::fs::symlink(&shim_file, aliases.join("claude")).unwrap();
        let alias_dir = root.0.join("shim-alias");
        std::os::unix::fs::symlink(&shim, &alias_dir).unwrap();
        assert_eq!(
            find("claude", &[alias_dir, aliases, real.clone()], &shim).unwrap(),
            real_file.canonicalize().unwrap()
        );
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(real_file, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(matches!(
            find("claude", &[real], &shim),
            Err(Error::NotFound)
        ));
    }
}
