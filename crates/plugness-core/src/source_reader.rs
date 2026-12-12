//! Reader-only source hashing. Hook freshness must use source_stats instead.
use plugness_ir::{
    freshness::{self, FileRead, ReaderChange},
    snapshot::FileStamp,
};
use plugness_types::ProjectPath;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::Path,
};

#[derive(Debug)]
pub struct InputReport {
    pub observations: BTreeMap<String, FileRead>,
    pub failures: BTreeMap<String, Error>,
    /// Includes unobserved entries for failures, so missing evidence never
    /// silently counts as an unchanged source.
    pub changes: Vec<ReaderChange>,
}

/// Re-read every successfully checked local input after downstream validation.
/// Refuse incomplete prior evidence. Two matching passes detect intervening
/// changes but do not establish an atomic filesystem snapshot or prevent ABA.
pub fn recheck(
    project_root: &Path,
    previous: &InputReport,
    max_file_bytes: u64,
) -> Result<InputReport, &'static str> {
    if !previous.failures.is_empty() || !previous.changes.is_empty() {
        return Err("cannot recheck failed source evidence");
    }
    let inputs = serde_json::Value::Array(previous.observations.iter().map(|(path, read)| {
        serde_json::json!({"path":path,"sha256":read.sha256.as_str(),"size":read.after.size,"mtimeMs":read.after.mtime_ms})
    }).collect());
    check_inputs(project_root, &inputs, max_file_bytes)
}

/// Compare frontend input hashes with fresh bounded reads. Unlike sidecar
/// checks, compile inputs have no trusted size/mtime baseline; observations
/// retain those stamps for later publication. Packs are not local files.
pub fn check_compiled_inputs(
    project_root: &Path,
    inputs: &serde_json::Value,
    max_file_bytes: u64,
) -> Result<InputReport, &'static str> {
    let mut expected = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for input in inputs.as_array().ok_or("inputs must be an array")? {
        let path = input["path"].as_str().ok_or("input path missing")?;
        if !seen.insert(path) {
            return Err("duplicate input path");
        }
        let hash: plugness_types::Sha256 = input["sha256"]
            .as_str()
            .ok_or("input hash missing")?
            .parse()
            .map_err(|_| "invalid input hash")?;
        if path.starts_with("plugness:pack/") {
            continue;
        }
        let typed: ProjectPath = path.parse().map_err(|_| "invalid input path")?;
        expected.insert(path.to_owned(), (typed, hash));
    }
    let mut report = InputReport {
        observations: BTreeMap::new(),
        failures: BTreeMap::new(),
        changes: Vec::new(),
    };
    for (path, (typed, hash)) in expected {
        match read(project_root, &typed, max_file_bytes) {
            Ok(value) => {
                let changed_during_read = value.before.size != value.after.size
                    || value.before.mtime_ms != value.after.mtime_ms;
                let hash_changed = value.sha256 != hash;
                if changed_during_read || hash_changed {
                    report.changes.push(ReaderChange {
                        path: path.clone(),
                        unobserved: false,
                        changed_during_read,
                        size_changed: false,
                        mtime_changed: false,
                        hash_changed,
                    });
                }
                report.observations.insert(path, value);
            }
            Err(error) => {
                report.changes.push(ReaderChange {
                    path: path.clone(),
                    unobserved: true,
                    changed_during_read: false,
                    size_changed: false,
                    mtime_changed: false,
                    hash_changed: false,
                });
                report.failures.insert(path, error);
            }
        }
    }
    Ok(report)
}

/// Validate every input before reading any file. Read failures remain explicit
/// while independent sources are still inspected. Packs require no file reads.
/// This is one observation pass, not a consistent frontend recompilation.
pub fn check_inputs(
    project_root: &Path,
    inputs: &serde_json::Value,
    max_file_bytes: u64,
) -> Result<InputReport, &'static str> {
    freshness::check_reader(inputs, &BTreeMap::new())?;
    let mut observations = BTreeMap::new();
    let mut failures = BTreeMap::new();
    for input in inputs.as_array().expect("validated input list") {
        let path = input["path"].as_str().expect("validated input path");
        if path.starts_with("plugness:pack/") {
            continue;
        }
        let typed = path.parse().map_err(|_| "invalid input path")?;
        match read(project_root, &typed, max_file_bytes) {
            Ok(value) => {
                observations.insert(path.to_owned(), value);
            }
            Err(error) => {
                failures.insert(path.to_owned(), error);
            }
        }
    }
    let changes = freshness::check_reader(inputs, &observations)?;
    Ok(InputReport {
        observations,
        failures,
        changes,
    })
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    OutsideRoot,
    NotFile,
    TooLarge,
    ChangedPath,
    Timestamp,
}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
fn stamp(metadata: &fs::Metadata) -> Result<FileStamp, Error> {
    if !metadata.is_file() {
        return Err(Error::NotFile);
    }
    Ok(FileStamp {
        size: metadata.len(),
        mtime_ms: crate::source_stats::epoch_millis(metadata.modified()?)
            .ok_or(Error::Timestamp)?,
    })
}

/// Hash raw file bytes with bounded memory and an explicit caller-owned size
/// limit. Both handle and path metadata are checked after reading. This supplies
/// evidence for check_reader; it does not authorize latest or sandbox races.
pub fn read(project_root: &Path, path: &ProjectPath, max_bytes: u64) -> Result<FileRead, Error> {
    read_impl(project_root, path, max_bytes, false).map(|(observation, _)| observation)
}

/// Retain bounded source bytes and their observations from the same file read.
/// Used for direct IR, whose fingerprint must describe the exact parsed bytes.
pub fn read_bytes(
    project_root: &Path,
    path: &ProjectPath,
    max_bytes: u64,
) -> Result<(FileRead, Vec<u8>), Error> {
    read_impl(project_root, path, max_bytes, true)
}

fn read_impl(
    project_root: &Path,
    path: &ProjectPath,
    max_bytes: u64,
    retain: bool,
) -> Result<(FileRead, Vec<u8>), Error> {
    let root = fs::canonicalize(project_root)?;
    let source = root.join(path.as_str());
    let resolved = fs::canonicalize(&source)?;
    if !resolved.starts_with(&root) {
        return Err(Error::OutsideRoot);
    }
    let mut file = fs::File::open(&resolved)?;
    crate::reader_metrics::source();
    let before = stamp(&file.metadata()?)?;
    if before.size > max_bytes {
        return Err(Error::TooLarge);
    }
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0u8; 8192];
    let mut retained = Vec::new();
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count as u64).ok_or(Error::TooLarge)?;
        if total > max_bytes {
            return Err(Error::TooLarge);
        }
        hasher.update(&buffer[..count]);
        if retain {
            retained.extend_from_slice(&buffer[..count]);
        }
    }
    let after = stamp(&file.metadata()?)?;
    if fs::canonicalize(&source)? != resolved {
        return Err(Error::ChangedPath);
    }
    let path_after = stamp(&fs::metadata(&source)?)?;
    if after.size != path_after.size || after.mtime_ms != path_after.mtime_ms || total != after.size
    {
        return Err(Error::ChangedPath);
    }
    let hash = format!("{:x}", hasher.finalize())
        .parse()
        .expect("SHA-256 lowercase hex");
    Ok((
        FileRead {
            before,
            after,
            sha256: hash,
        },
        retained,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::freshness;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn recheck_covers_all_inputs_and_refuses_failed_evidence() {
        let root = std::env::temp_dir().join(format!("plugness-recheck-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        for name in ["a", "b"] {
            fs::write(root.join(name), b"abc").unwrap();
        }
        let hash = format!("{:x}", Sha256::digest(b"abc"));
        let inputs = json!([{"path":"a","sha256":hash},{"path":"b","sha256":hash}]);
        let initial = check_compiled_inputs(&root, &inputs, 3).unwrap();
        assert!(initial.changes.is_empty());
        let unchanged = recheck(&root, &initial, 3).unwrap();
        assert_eq!(unchanged.observations.len(), 2);
        assert!(unchanged.changes.is_empty());
        let modified = fs::metadata(root.join("a")).unwrap().modified().unwrap();
        fs::write(root.join("a"), b"xyz").unwrap();
        fs::File::options()
            .write(true)
            .open(root.join("a"))
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
        fs::remove_file(root.join("b")).unwrap();
        let changed = recheck(&root, &initial, 3).unwrap();
        assert_eq!(changed.changes.len(), 2);
        assert!(changed.changes[0].hash_changed);
        assert!(!changed.changes[0].size_changed && !changed.changes[0].mtime_changed);
        assert!(changed.changes[1].unobserved);
        assert!(recheck(&root, &changed, 3).is_err());
    }

    #[test]
    fn raw_hash_detects_same_stat_edits_and_enforces_byte_limit() {
        let root =
            std::env::temp_dir().join(format!("plugness-reader-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let source = root.join("source.json");
        fs::write(&source, b"abc").unwrap();
        let path = "source.json".parse().unwrap();
        assert!(matches!(read(&root, &path, 2), Err(Error::TooLarge)));
        let first = read(&root, &path, 3).unwrap();
        assert_eq!(
            first.sha256.as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let modified = fs::metadata(&source).unwrap().modified().unwrap();
        let inputs = json!([{"path":"source.json","size":first.after.size,"mtimeMs":first.after.mtime_ms,"sha256":first.sha256.as_str()}]);
        assert!(
            freshness::check_reader(&inputs, &BTreeMap::from([("source.json".into(), first)]))
                .unwrap()
                .is_empty()
        );
        fs::write(&source, b"xyz").unwrap();
        fs::File::options()
            .write(true)
            .open(&source)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
        let second = read(&root, &path, 3).unwrap();
        let changes =
            freshness::check_reader(&inputs, &BTreeMap::from([("source.json".into(), second)]))
                .unwrap();
        assert_eq!(changes.len(), 1);
        assert!(changes[0].hash_changed);
        assert!(!changes[0].size_changed && !changes[0].mtime_changed);
        let mut batch = inputs.clone();
        batch
            .as_array_mut()
            .unwrap()
            .push(json!({"path":"missing.json","size":0,"mtimeMs":0,"sha256":"0".repeat(64)}));
        batch
            .as_array_mut()
            .unwrap()
            .push(json!({"path":"plugness:pack/starter@1"}));
        let report = check_inputs(&root, &batch, 3).unwrap();
        assert_eq!(report.observations.len(), 1);
        assert_eq!(report.failures.len(), 1);
        assert!(matches!(report.failures["missing.json"], Error::Io(_)));
        assert_eq!(report.changes.len(), 2);
        assert!(report.changes[0].hash_changed);
        assert!(report.changes[1].unobserved);
        let capped = check_inputs(&root, &batch, 2).unwrap();
        assert_eq!(capped.failures.len(), 2);
        assert!(capped.changes.iter().all(|change| change.unobserved));
        batch[0]["sha256"] = json!("invalid");
        assert_eq!(
            check_inputs(&root.join("nonexistent"), &batch, 3).unwrap_err(),
            "invalid input hash"
        );
        fs::write(&source, []).unwrap();
        assert!(read(&root, &path, 0).is_ok());
    }
}
