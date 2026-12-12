//! Sealed auxiliary file observations, not a new source of trust or acceptance.
use crate::source_reader;
use plugness_ir::freshness::FileRead;
use plugness_types::{ProjectPath, Sha256};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct Spec {
    pub root: PathBuf,
    pub path: ProjectPath,
    /// Hash established by the loader/locked frontend selection, not this reader.
    pub expected: Sha256,
    pub max_bytes: u64,
}
struct Observed {
    spec: Spec,
    read: FileRead,
}
pub struct Seal {
    files: Vec<Observed>,
}
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Read(source_reader::Error),
    Invalid(&'static str),
    UnsafePath,
    HashMismatch,
    Changed,
}
fn reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
fn inspect_path(root: &Path, path: &ProjectPath) -> Result<(), Error> {
    if root.canonicalize().map_err(Error::Io)? != root || !root.is_dir() {
        return Err(Error::Changed);
    }
    let mut current = root.to_path_buf();
    let parts: Vec<_> = path.as_str().split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        current.push(part);
        let metadata = fs::symlink_metadata(&current).map_err(Error::Io)?;
        if reparse(&metadata)
            || if index + 1 == parts.len() {
                !metadata.is_file()
            } else {
                !metadata.is_dir()
            }
        {
            return Err(Error::UnsafePath);
        }
    }
    Ok(())
}
fn observe(spec: &Spec) -> Result<FileRead, Error> {
    inspect_path(&spec.root, &spec.path)?;
    let (read, _) =
        source_reader::read_bytes(&spec.root, &spec.path, spec.max_bytes).map_err(Error::Read)?;
    inspect_path(&spec.root, &spec.path)?;
    if read.before.size != read.after.size || read.before.mtime_ms != read.after.mtime_ms {
        return Err(Error::Changed);
    }
    if read.sha256 != spec.expected {
        return Err(Error::HashMismatch);
    }
    Ok(read)
}
/// Read only supplied dependencies. An empty list is explicitly empty evidence,
/// not proof that manifests, frontend locks/binaries or packs were all observed.
pub fn capture(specs: &[Spec]) -> Result<Seal, Error> {
    let mut seen = BTreeSet::new();
    let mut normalized = Vec::new();
    for spec in specs {
        let root = spec.root.canonicalize().map_err(Error::Io)?;
        if !root.is_dir() || spec.path.as_str() == "." {
            return Err(Error::UnsafePath);
        }
        let identity = (
            root.to_str()
                .ok_or(Error::Invalid("non-Unicode dependency root"))?
                .to_uppercase(),
            spec.path.as_str().to_uppercase(),
        );
        if !seen.insert(identity) {
            return Err(Error::Invalid("duplicate dependency identity"));
        }
        normalized.push(Spec {
            root,
            ..spec.clone()
        });
    }
    let mut files = Vec::with_capacity(normalized.len());
    for spec in normalized {
        let read = observe(&spec)?;
        files.push(Observed { spec, read });
    }
    Ok(Seal { files })
}
impl Seal {
    pub fn recheck(&self) -> Result<(), Error> {
        for file in &self.files {
            let read = observe(&file.spec)?;
            if read.before.size != file.read.after.size
                || read.before.mtime_ms != file.read.after.mtime_ms
                || read.after.size != file.read.after.size
                || read.after.mtime_ms != file.read.after.mtime_ms
            {
                return Err(Error::Changed);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::FileTimes,
        sync::atomic::{AtomicU64, Ordering},
        time::Duration,
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-dependency-evidence-{}-{}",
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
    fn spec(root: &Root, path: &str, bytes: &[u8]) -> Spec {
        Spec {
            root: root.0.clone(),
            path: path.parse().unwrap(),
            expected: plugness_ir::canonical::sha256_hex(bytes).parse().unwrap(),
            max_bytes: 1024,
        }
    }
    #[test]
    fn exact_hash_detects_same_size_and_restored_mtime_edit() {
        let root = Root::new();
        let path = root.0.join("frontend");
        fs::write(&path, b"before").unwrap();
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        let seal = capture(&[spec(&root, "frontend", b"before")]).unwrap();
        seal.recheck().unwrap();
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
        fs::write(&path, b"edited").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(FileTimes::new().set_modified(modified))
            .unwrap();
        assert!(matches!(seal.recheck(), Err(Error::HashMismatch)));
    }
    #[test]
    fn metadata_changes_and_missing_dependencies_do_not_rebaseline() {
        let root = Root::new();
        let path = root.0.join("manifest");
        fs::write(&path, b"same").unwrap();
        let seal = capture(&[spec(&root, "manifest", b"same")]).unwrap();
        let modified = fs::metadata(&path).unwrap().modified().unwrap() + Duration::from_secs(2);
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(FileTimes::new().set_modified(modified))
            .unwrap();
        assert!(matches!(seal.recheck(), Err(Error::Changed)));
        fs::remove_file(&path).unwrap();
        assert!(seal.recheck().is_err());
    }
    #[test]
    fn rejects_wrong_hash_limits_aliases_and_unsafe_paths() {
        let root = Root::new();
        fs::write(root.0.join("file"), b"data").unwrap();
        assert!(matches!(
            capture(&[spec(&root, "file", b"wrong")]),
            Err(Error::HashMismatch)
        ));
        let mut small = spec(&root, "file", b"data");
        small.max_bytes = 1;
        assert!(matches!(capture(&[small]), Err(Error::Read(_))));
        assert!(matches!(
            capture(&[spec(&root, "file", b"data"), spec(&root, "FILE", b"data")]),
            Err(Error::Invalid(_))
        ));
        assert!("../outside".parse::<ProjectPath>().is_err());
        assert!(capture(&[spec(&root, "file/child", b"data")]).is_err());
        capture(&[]).unwrap().recheck().unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn internal_and_external_links_are_rejected() {
        let root = Root::new();
        let outside = Root::new();
        fs::write(outside.0.join("file"), b"data").unwrap();
        std::os::unix::fs::symlink(&outside.0, root.0.join("linked")).unwrap();
        assert!(matches!(
            capture(&[spec(&root, "linked/file", b"data")]),
            Err(Error::UnsafePath)
        ));
        fs::write(root.0.join("file"), b"data").unwrap();
        std::os::unix::fs::symlink(root.0.join("file"), root.0.join("alias")).unwrap();
        assert!(matches!(
            capture(&[spec(&root, "alias", b"data")]),
            Err(Error::UnsafePath)
        ));
    }
}
