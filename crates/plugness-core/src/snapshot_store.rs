//! Snapshot artifact storage. This does not publish an active reference and
//! cannot certify semantic/capability validation. The stage-8 coordinator must
//! complete those gates before invoking storage and separately activating it.
use crate::atomic_file::ImmutableWrite;
use plugness_ir::snapshot;
use plugness_types::Sha256;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum StoreError {
    Integrity(snapshot::ReadError),
    Io {
        code: &'static str,
        path: PathBuf,
        source: io::Error,
    },
}

#[derive(Debug)]
pub struct StoredArtifacts {
    pub snapshot: PathBuf,
    pub origin: PathBuf,
    pub snapshot_write: ImmutableWrite,
}

#[derive(Debug)]
pub enum LoadError {
    Io { path: PathBuf, source: io::Error },
    TooLarge { path: PathBuf },
    Integrity(snapshot::ReadError),
}

fn read_bounded(path: &Path) -> Result<Vec<u8>, LoadError> {
    use std::io::Read;
    let io_error = |source| LoadError::Io {
        path: path.to_owned(),
        source,
    };
    let file = fs::File::open(path).map_err(io_error)?;
    crate::reader_metrics::artifact();
    let metadata = file.metadata().map_err(io_error)?;
    if !metadata.is_file() {
        return Err(io_error(io::Error::new(
            io::ErrorKind::InvalidInput,
            "snapshot artifact is not a regular file",
        )));
    }
    let max = plugness_types::parameters::defaults::IR_MAX_BYTES;
    if metadata.len() > max as u64 {
        return Err(LoadError::TooLarge {
            path: path.to_owned(),
        });
    }
    // The metadata check alone cannot bound a file growing during this read.
    let mut bytes = Vec::new();
    file.take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() > max {
        return Err(LoadError::TooLarge {
            path: path.to_owned(),
        });
    }
    Ok(bytes)
}

/// Read a particular snapshot, never silently fall back to another generation.
/// Both artifacts must pass canonical/hash/schema/provenance validation. This
/// does not check current source freshness or re-run capability/semantic gates.
pub fn load_artifacts(
    project_root: &Path,
    digest: &Sha256,
) -> Result<serde_json::Value, LoadError> {
    let directory = project_root.join(".plugness/state/snapshots");
    let snapshot = read_bounded(&directory.join(format!("{}.json", digest.as_str())))?;
    let origin = read_bounded(&directory.join(format!("{}.origin.json", digest.as_str())))?;
    snapshot::restore_with_sidecar(&snapshot, &origin, digest.as_str())
        .map_err(LoadError::Integrity)
}

/// Where each value of a snapshot came from: `Kind/name` to key path to source.
pub(crate) fn load_origins(project_root: &Path, digest: &Sha256) -> Result<serde_json::Value, &'static str> {
    let directory = project_root.join(".plugness/state/snapshots");
    let read = |name: String| read_bounded(&directory.join(name)).map_err(|_| "snapshot_invalid");
    let snapshot = read(format!("{}.json", digest.as_str()))?;
    let origin = read(format!("{}.origin.json", digest.as_str()))?;
    snapshot::restore_with_sidecar(&snapshot, &origin, digest.as_str()).map_err(|_| "snapshot_invalid")?;
    let mut sidecar = plugness_ir::document::parse_unique_json(&origin).map_err(|_| "snapshot_invalid")?;
    Ok(sidecar["origins"].take())
}

/// Security-event admission checks the pinned generation and every source stat.
/// This path never launches a frontend or replaces the active snapshot.
pub fn check_hook_sources(project_root:&Path,digest:&Sha256)->Result<(),&'static str>{
    let directory=project_root.join(".plugness/state/snapshots");
    let snapshot=read_bounded(&directory.join(format!("{}.json",digest.as_str()))).map_err(|_|"snapshot_invalid")?;
    let origin=read_bounded(&directory.join(format!("{}.origin.json",digest.as_str()))).map_err(|_|"snapshot_invalid")?;
    snapshot::restore_with_sidecar(&snapshot,&origin,digest.as_str()).map_err(|_|"snapshot_invalid")?;
    let sidecar=plugness_ir::document::parse_unique_json(&origin).map_err(|_|"snapshot_invalid")?;
    let stale=crate::source_stats::check(project_root,&sidecar["inputs"]).map_err(|_|"snapshot_stale")?;
    if stale.is_empty(){Ok(())}else{Err("snapshot_stale")}
}

fn private_immutable(root: &Path, path: &Path, bytes: &[u8]) -> io::Result<ImmutableWrite> {
    match crate::private_state::write(path, bytes, false) {
        Ok(()) => Ok(ImmutableWrite::Created),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let root = root.canonicalize()?;
            let relative = format!(
                ".plugness/state/snapshots/{}",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "snapshot path"))?
            );
            let relative = relative
                .parse()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "snapshot path"))?;
            match crate::apply_backup::observe(&root, &relative, bytes.len() as u64 + 1) {
                Ok(Some(existing)) if existing == bytes => Ok(ImmutableWrite::KeptIdentical),
                _ => Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "snapshot content differs",
                )),
            }
        }
        Err(error) => Err(error),
    }
}
/// Build diagnostics are provenance, not semantic snapshot identity. Keep them
/// beside the origin sidecar and bind the envelope to the exact snapshot ID.
pub fn store_build_diagnostics(
    root: &Path,
    digest: &Sha256,
    diagnostics: &[serde_json::Value],
) -> Result<(), StoreError> {
    let path = root.join(format!(
        ".plugness/state/snapshots/{}.diagnostics.json",
        digest.as_str()
    ));
    let data = serde_json::json!({"schema":1,"snapshot_id":format!("sha256:{}",digest.as_str()),"diagnostics":diagnostics});
    let bytes = plugness_ir::canonical::to_vec(&data).map_err(|_| StoreError::Io {
        code: "PLG-8004",
        path: path.clone(),
        source: io::Error::new(io::ErrorKind::InvalidData, "invalid build diagnostics"),
    })?;
    crate::private_state::write(&path, &bytes, true).map_err(|source| StoreError::Io {
        code: "PLG-8004",
        path,
        source,
    })
}
/// Older snapshots may predate diagnostics sidecars. A present but corrupt or
/// differently bound sidecar is never interpreted as an empty diagnostic list.
pub fn load_build_diagnostics(
    root: &Path,
    digest: &Sha256,
) -> Result<Vec<serde_json::Value>, LoadError> {
    let path = root.join(format!(
        ".plugness/state/snapshots/{}.diagnostics.json",
        digest.as_str()
    ));
    let bytes = match read_bounded(&path) {
        Ok(bytes) => bytes,
        Err(LoadError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
            return Ok(Vec::new());
        }
        Err(error) => return Err(error),
    };
    let invalid = || LoadError::Io {
        path: path.clone(),
        source: io::Error::new(io::ErrorKind::InvalidData, "invalid build diagnostics"),
    };
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if value["schema"] != 1
        || value["snapshot_id"] != format!("sha256:{}", digest.as_str())
        || plugness_ir::canonical::to_vec(&value).map_err(|_| invalid())? != bytes
    {
        return Err(invalid());
    }
    let items = value["diagnostics"].as_array().ok_or_else(invalid)?;
    if items.iter().any(|item| {
        !item.is_object()
            || !item["code"].is_string()
            || !matches!(
                item["severity"].as_str(),
                Some("warning" | "info" | "error")
            )
    }) {
        return Err(invalid());
    }
    Ok(items.clone())
}
/// Persist the immutable snapshot then replace its provenance sidecar. Input
/// integrity is checked before any filesystem mutation. A sidecar write failure
/// may leave an unreferenced snapshot; it never switches an active reference.
/// The caller provides an authorized project root (including symlink policy).
pub fn store_artifacts(
    project_root: &Path,
    digest: &Sha256,
    snapshot_bytes: &[u8],
    origin_bytes: &[u8],
) -> Result<StoredArtifacts, StoreError> {
    snapshot::restore_with_sidecar(snapshot_bytes, origin_bytes, digest.as_str())
        .map_err(StoreError::Integrity)?;
    let directory = crate::private_state::directory(project_root, ".plugness/state/snapshots")
        .map_err(|source| StoreError::Io {
            code: "PLG-8003",
            path: project_root.join(".plugness/state/snapshots"),
            source,
        })?;
    let snapshot = directory.join(format!("{}.json", digest.as_str()));
    let origin = directory.join(format!("{}.origin.json", digest.as_str()));
    crate::failpoints::hit("FP-IR-WRITE").map_err(|f| StoreError::Io {
        code: "PLG-8003",
        path: snapshot.clone(),
        source: io::Error::other(f.reason()),
    })?;
    let snapshot_write =
        private_immutable(project_root, &snapshot, snapshot_bytes).map_err(|source| {
            StoreError::Io {
                code: "PLG-8003",
                path: snapshot.clone(),
                source,
            }
        })?;
    crate::failpoints::hit("FP-IR-WRITE").map_err(|f| StoreError::Io {
        code: "PLG-8004",
        path: origin.clone(),
        source: io::Error::other(f.reason()),
    })?;
    crate::private_state::write(&origin, origin_bytes, true).map_err(|source| StoreError::Io {
        code: "PLG-8004",
        path: origin.clone(),
        source,
    })?;
    Ok(StoredArtifacts {
        snapshot,
        origin,
        snapshot_write,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-store-test-{}-{}",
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
    fn artifacts() -> (snapshot::Candidate, Sha256, Vec<u8>) {
        let input = json!({"irVersion":"plugness.dev/ir/v1alpha1","frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]});
        let normalized =
            plugness_ir::document::normalize_direct_ir(&input, &"config.json".parse().unwrap())
                .unwrap();
        let candidate = snapshot::candidate(&normalized.value).unwrap();
        let origin = snapshot::sidecar(&candidate, &Default::default()).unwrap();
        let digest = candidate
            .id
            .strip_prefix("sha256:")
            .unwrap()
            .parse()
            .unwrap();
        (candidate, digest, origin)
    }
    // verifies: DR-RDR-21
    #[test]
    fn archived_build_warnings_round_trip_and_corrupt_envelopes_fail() {
        let root = Root::new();
        let (candidate, digest, origin) = artifacts();
        store_artifacts(&root.0, &digest, &candidate.bytes, &origin).unwrap();
        let warnings = vec![
            json!({"code":"PLG-6003","severity":"warning","file":"policy.yaml","line":2,"column":1,"message":"review warning","hint":"review","frontend":"yaml"}),
        ];
        store_build_diagnostics(&root.0, &digest, &warnings).unwrap();
        let before = crate::reader_metrics::snapshot();
        assert_eq!(load_build_diagnostics(&root.0, &digest).unwrap(), warnings);
        assert_eq!(
            crate::reader_metrics::snapshot().artifact - before.artifact,
            1
        );
        fs::write(
            root.0.join(format!(
                ".plugness/state/snapshots/{}.diagnostics.json",
                digest.as_str()
            )),
            b"{}",
        )
        .unwrap();
        assert!(load_build_diagnostics(&root.0, &digest).is_err());
        assert!(!root.0.join(".plugness/state/active.json").exists());
    }
    #[test]
    fn stored_artifact_reads_restore_origins_and_reject_missing_corrupt_or_oversized_data() {
        let root = Root::new();
        let (candidate, digest, origin) = artifacts();
        assert!(matches!(
            load_artifacts(&root.0, &digest),
            Err(LoadError::Io { .. })
        ));
        let stored = store_artifacts(&root.0, &digest, &candidate.bytes, &origin).unwrap();
        let restored = load_artifacts(&root.0, &digest).unwrap();
        assert_eq!(
            restored["resources"],
            candidate.normalized.value["resources"]
        );
        fs::write(&stored.origin, b"{}").unwrap();
        assert!(matches!(
            load_artifacts(&root.0, &digest),
            Err(LoadError::Integrity(_))
        ));
        fs::remove_file(&stored.origin).unwrap();
        assert!(matches!(
            load_artifacts(&root.0, &digest),
            Err(LoadError::Io { .. })
        ));
        store_artifacts(&root.0, &digest, &candidate.bytes, &origin).unwrap();
        for path in [&stored.snapshot, &stored.origin] {
            let file = fs::OpenOptions::new().write(true).open(path).unwrap();
            file.set_len(plugness_types::parameters::defaults::IR_MAX_BYTES as u64 + 1)
                .unwrap();
            drop(file);
            assert!(matches!(
                load_artifacts(&root.0, &digest),
                Err(LoadError::TooLarge { .. })
            ));
            fs::write(
                path,
                if path == &stored.snapshot {
                    &candidate.bytes
                } else {
                    &origin
                },
            )
            .unwrap();
        }
        let mut changed: serde_json::Value = serde_json::from_slice(&candidate.bytes).unwrap();
        changed["resources"][0]["spec"]["classes"]["standard"]["model"] = json!("changed");
        fs::write(
            &stored.snapshot,
            plugness_ir::canonical::to_vec(&changed).unwrap(),
        )
        .unwrap();
        assert!(matches!(
            load_artifacts(&root.0, &digest),
            Err(LoadError::Integrity(snapshot::ReadError::HashMismatch))
        ));
    }

    #[test]
    fn storage_keeps_snapshot_and_replaces_valid_provenance() {
        let root = Root::new();
        let (candidate, digest, origin) = artifacts();
        let first = store_artifacts(&root.0, &digest, &candidate.bytes, &origin).unwrap();
        assert_eq!(first.snapshot_write, ImmutableWrite::Created);
        let mut modified: serde_json::Value = serde_json::from_slice(&origin).unwrap();
        modified["frontend"]["version"] = json!("0.2.0");
        let modified = plugness_ir::canonical::to_vec(&modified).unwrap();
        let second = store_artifacts(&root.0, &digest, &candidate.bytes, &modified).unwrap();
        assert_eq!(second.snapshot_write, ImmutableWrite::KeptIdentical);
        assert_eq!(fs::read(&second.snapshot).unwrap(), candidate.bytes);
        assert_eq!(fs::read(&second.origin).unwrap(), modified);
        assert_eq!(
            fs::read_dir(second.snapshot.parent().unwrap())
                .unwrap()
                .count(),
            2
        );
        assert!(!root.0.join(".plugness/state/applied.json").exists());
    }
    #[test]
    fn invalid_input_and_conflicting_snapshot_do_not_replace_existing_files() {
        let root = Root::new();
        let (candidate, digest, origin) = artifacts();
        assert!(matches!(
            store_artifacts(&root.0, &digest, &candidate.bytes, b"{}"),
            Err(StoreError::Integrity(_))
        ));
        assert!(!root.0.join(".plugness").exists());
        let stored = store_artifacts(&root.0, &digest, &candidate.bytes, &origin).unwrap();
        fs::write(&stored.snapshot, b"corrupt existing file").unwrap();
        assert!(matches!(
            store_artifacts(&root.0, &digest, &candidate.bytes, &origin),
            Err(StoreError::Io {
                code: "PLG-8003",
                ..
            })
        ));
        assert_eq!(
            fs::read(&stored.snapshot).unwrap(),
            b"corrupt existing file"
        );
        assert_eq!(fs::read(&stored.origin).unwrap(), origin);
    }
}
