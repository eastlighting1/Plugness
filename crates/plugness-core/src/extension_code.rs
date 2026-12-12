//! Effectful IF-EXT-10 code inventory. Never executes extension code.
use plugness_ir::pinning::{self, CodeFile, CodeHash};
use plugness_types::Name;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_entries: usize,
    pub max_bytes: u64,
}
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    OutsideRoot,
    UnsupportedFile,
    Changed,
    TooLarge,
    InvalidPath,
    Hash(&'static str),
}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
struct OwnedFile {
    path: String,
    bytes: Vec<u8>,
    text: bool,
}

#[derive(Debug)]
pub struct Report {
    pub pins: Vec<pinning::ExtensionPin>,
    pub hashes: std::collections::BTreeMap<String, CodeHash>,
    pub failures: std::collections::BTreeMap<String, Error>,
}

/// Collect independent extension observations; a failed tree stays Unobserved
/// in the pin report and retains its I/O/hash failure alongside other results.
pub fn inspect(
    project_root: &Path,
    document: &serde_json::Value,
    limits: Limits,
    classify: impl Fn(&str, &[u8]) -> bool,
) -> Result<Report, &'static str> {
    use std::collections::BTreeMap;
    let declared = pinning::extension_pins(document, &BTreeMap::new())?;
    let mut names = BTreeMap::new();
    for pin in declared {
        let typed: Name = pin.name.parse().map_err(|_| "invalid Extension name")?;
        if names.insert(pin.name, typed).is_some() {
            return Err("duplicate Extension name");
        }
    }
    let mut hashes = BTreeMap::new();
    let mut failures = BTreeMap::new();
    for (name, typed) in names {
        match hash_tree(project_root, &typed, limits, &classify) {
            Ok(hash) => {
                hashes.insert(name, hash);
            }
            Err(error) => {
                failures.insert(name, error);
            }
        }
    }
    let observed = hashes
        .iter()
        .map(|(name, hash)| (name.clone(), hash.sha256.clone()))
        .collect();
    let pins = pinning::extension_pins(document, &observed)?;
    Ok(Report {
        pins,
        hashes,
        failures,
    })
}

/// Text classification is explicit caller policy, as in the pure hash API.
/// Symbolic links and special files fail rather than silently dropping code.
/// Limits bound directory entries and aggregate bytes retained in memory.
/// Metadata checks detect observed changes, not adversarial filesystem races.
pub fn hash_tree(
    project_root: &Path,
    name: &Name,
    limits: Limits,
    classify: impl Fn(&str, &[u8]) -> bool,
) -> Result<CodeHash, Error> {
    let project = fs::canonicalize(project_root)?;
    let directory = project.join("plugness_ext").join(name.as_str());
    let root = fs::canonicalize(&directory)?;
    if !root.starts_with(&project) {
        return Err(Error::OutsideRoot);
    }
    if !fs::metadata(&root)?.is_dir() {
        return Err(Error::UnsupportedFile);
    }
    let mut pending = vec![root.clone()];
    let mut files = Vec::new();
    let mut entries = 0usize;
    let mut total = 0u64;
    let mut directories: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
    let mut stamps = Vec::new();
    while let Some(directory) = pending.pop() {
        directories.push((directory.clone(), fs::metadata(&directory)?.modified()?));
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            entries = entries.checked_add(1).ok_or(Error::TooLarge)?;
            if entries > limits.max_entries {
                return Err(Error::TooLarge);
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.file_type().is_symlink() {
                return Err(Error::UnsupportedFile);
            }
            let resolved = fs::canonicalize(&path)?;
            if !resolved.starts_with(&root) {
                return Err(Error::OutsideRoot);
            }
            if metadata.is_dir() {
                pending.push(path);
                continue;
            }
            if !metadata.is_file() {
                return Err(Error::UnsupportedFile);
            }
            let relative = path
                .strip_prefix(&root)
                .map_err(|_| Error::InvalidPath)?
                .to_str()
                .ok_or(Error::InvalidPath)?
                .replace('\\', "/");
            let mut file = fs::File::open(&path)?;
            let before = file.metadata()?;
            let available = limits.max_bytes.checked_sub(total).ok_or(Error::TooLarge)?;
            if before.len() > available {
                return Err(Error::TooLarge);
            }
            let mut bytes = Vec::new();
            (&mut file)
                .take(available.saturating_add(1))
                .read_to_end(&mut bytes)?;
            total = total
                .checked_add(bytes.len() as u64)
                .ok_or(Error::TooLarge)?;
            if total > limits.max_bytes {
                return Err(Error::TooLarge);
            }
            let after = file.metadata()?;
            let current = fs::metadata(&path)?;
            if !before.is_file()
                || bytes.len() as u64 != before.len()
                || before.len() != after.len()
                || before.modified()? != after.modified()?
                || current.len() != after.len()
                || current.modified()? != after.modified()?
                || fs::canonicalize(&path)? != resolved
            {
                return Err(Error::Changed);
            }
            stamps.push((path, resolved, after.len(), after.modified()?));
            let text = classify(&relative, &bytes);
            files.push(OwnedFile {
                path: relative,
                bytes,
                text,
            });
        }
    }
    for (path, modified) in directories {
        if fs::metadata(path)?.modified()? != modified {
            return Err(Error::Changed);
        }
    }
    for (path, resolved, size, modified) in stamps {
        let current = fs::symlink_metadata(&path)?;
        if !current.is_file()
            || current.len() != size
            || current.modified()? != modified
            || fs::canonicalize(&path)? != resolved
        {
            return Err(Error::Changed);
        }
    }
    pinning::code_hash(
        &files
            .iter()
            .map(|file| CodeFile {
                path: &file.path,
                bytes: &file.bytes,
                text: file.text,
            })
            .collect::<Vec<_>>(),
    )
    .map_err(Error::Hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tree_hash_normalizes_text_preserves_binary_and_bounds_reads() {
        let root = std::env::temp_dir().join(format!("plugness-code-tree-{}", std::process::id()));
        let directory = root.join("plugness_ext/test/src");
        fs::create_dir_all(&directory).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        fs::write(directory.join("main.py"), b"a\r\nb\r").unwrap();
        fs::write(directory.join("data.bin"), b"\0\r\n").unwrap();
        let name = "test".parse().unwrap();
        let limits = Limits {
            max_entries: 3,
            max_bytes: 8,
        };
        let classify = |path: &str, _: &[u8]| path.ends_with(".py");
        let first = hash_tree(&root, &name, limits, classify).unwrap();
        assert_eq!(first.files.len(), 2);
        fs::write(directory.join("main.py"), b"a\nb\n").unwrap();
        assert_eq!(first, hash_tree(&root, &name, limits, classify).unwrap());
        fs::write(directory.join("data.bin"), b"\0\n").unwrap();
        assert_ne!(
            first.sha256,
            hash_tree(&root, &name, limits, classify).unwrap().sha256
        );
        assert!(matches!(
            hash_tree(
                &root,
                &name,
                Limits {
                    max_bytes: 1,
                    ..limits
                },
                classify
            ),
            Err(Error::TooLarge)
        ));
        assert!(matches!(
            hash_tree(
                &root,
                &name,
                Limits {
                    max_entries: 2,
                    ..limits
                },
                classify
            ),
            Err(Error::TooLarge)
        ));
        assert!(hash_tree(&root, &"missing".parse().unwrap(), limits, classify).is_err());
        let document = serde_json::json!({"resources":[
            {"kind":"Extension","name":"test","spec":{"code_sha256":first.sha256}},
            {"kind":"Extension","name":"missing","spec":{}}
        ]});
        let report = inspect(&root, &document, limits, classify).unwrap();
        assert!(matches!(
            report.pins[0].status,
            pinning::PinStatus::Mismatch { .. }
        ));
        assert_eq!(report.pins[1].status, pinning::PinStatus::Unobserved);
        assert_eq!(report.failures.len(), 1);
        assert_eq!(report.hashes.len(), 1);
        // Deterministically edit a file after its initial read, while the tree
        // inventory is still being assembled. The final pass must reject it.
        assert!(matches!(
            hash_tree(&root, &name, limits, |path, bytes| {
                if path == "src/main.py" {
                    fs::write(directory.join("main.py"), b"changed during inventory").unwrap();
                }
                classify(path, bytes)
            }),
            Err(Error::Changed)
        ));
    }
}
