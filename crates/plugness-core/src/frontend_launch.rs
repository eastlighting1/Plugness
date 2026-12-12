//! IF-FEP-03/06/08 command preparation; supervision owns spawning and shutdown.
use crate::frontend_lock::{self, Entry, VerifiedExecutable};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Debug)]
pub enum Error {
    UnsupportedPlatform,
    WrongPlatform,
    Root(io::Error),
    Lock(frontend_lock::Error),
}

pub fn platform() -> Result<&'static str, Error> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("windows-x64"),
        ("linux", "x86_64") => Ok("linux-x64"),
        _ => Err(Error::UnsupportedPlatform),
    }
}

fn environment(
    values: impl IntoIterator<Item = (OsString, OsString)>,
    root: &Path,
    windows: bool,
) -> BTreeMap<OsString, OsString> {
    let allowed = [
        "PATH",
        "SystemRoot",
        "TMPDIR",
        "TEMP",
        "TMP",
        "LANG",
        "LC_ALL",
    ];
    let mut result = BTreeMap::new();
    for (key, value) in values {
        let Some(key) = key.to_str() else {
            continue;
        };
        if let Some(canonical) = allowed.iter().find(|allowed| {
            (**allowed != "SystemRoot" || windows)
                && if windows {
                    key.eq_ignore_ascii_case(allowed)
                } else {
                    key == **allowed
                }
        }) {
            result.insert(OsString::from(canonical), value);
        }
    }
    result.insert("PLUGNESS_ROOT".into(), root.as_os_str().to_owned());
    result
}

/// Verify the selected lock entry and construct a directly invoked command:
/// no shell, no inherited credentials/proxies, three piped standard streams.
/// The returned command must be started promptly by a supervising caller;
/// mutating it or replacing the executable invalidates these preparation facts.
pub fn prepare(
    entry: &Entry,
    executable: &Path,
    project_root: &Path,
) -> Result<(Command, VerifiedExecutable), Error> {
    if entry.platform() != platform()? {
        return Err(Error::WrongPlatform);
    }
    let root = fs::canonicalize(project_root).map_err(Error::Root)?;
    if !root.is_dir() {
        return Err(Error::Root(io::Error::new(
            io::ErrorKind::InvalidInput,
            "project root is not a directory",
        )));
    }
    let verified = entry.verify(executable).map_err(Error::Lock)?;
    let mut command = Command::new(verified.path());
    command
        .current_dir(&root)
        .env_clear()
        .envs(environment(std::env::vars_os(), &root, cfg!(windows)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    Ok((command, verified))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn environment_allowlist_filters_credentials_and_overrides_root() {
        let values = [
            "PATH",
            "Path",
            "SystemRoot",
            "TEMP",
            "TMP",
            "TMPDIR",
            "LANG",
            "LC_ALL",
            "PLUGNESS_ROOT",
            "SECRET_X",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "NO_PROXY",
            "HOME",
            "PYTHONPATH",
        ];
        for windows in [false, true] {
            let root = Path::new("project-root");
            let filtered = environment(
                values.map(|key| (key.into(), format!("value-{key}").into())),
                root,
                windows,
            );
            assert_eq!(
                filtered.get(&OsString::from("PLUGNESS_ROOT")).unwrap(),
                root.as_os_str()
            );
            assert!(filtered.contains_key(&OsString::from("PATH")));
            assert_eq!(
                filtered.contains_key(&OsString::from("SystemRoot")),
                windows
            );
            for key in [
                "Path",
                "SECRET_X",
                "HTTP_PROXY",
                "HTTPS_PROXY",
                "ALL_PROXY",
                "NO_PROXY",
                "HOME",
                "PYTHONPATH",
            ] {
                assert!(!filtered.contains_key(&OsString::from(key)), "leaked {key}");
            }
            assert_eq!(filtered.len(), if windows { 8 } else { 7 });
        }
    }
    #[test]
    fn wrong_platform_is_rejected_before_file_access() {
        let wrong = if platform().unwrap() == "windows-x64" {
            "linux-x64"
        } else {
            "windows-x64"
        };
        let bytes = serde_json::to_vec(&serde_json::json!({"formatVersion":1,"frontends":[{"name":"yaml","version":"0.1.0","platform":wrong,"sha256":"0".repeat(64)}]})).unwrap();
        let lock = frontend_lock::Lock::parse(&bytes).unwrap();
        assert!(matches!(
            prepare(
                lock.entry("yaml", "0.1.0", wrong).unwrap(),
                Path::new("absent"),
                Path::new("absent")
            ),
            Err(Error::WrongPlatform)
        ));
    }
}
