//! Stage-8 artifact backend. Integrity preparation is not semantic approval.
//! Production callers must complete validation before invoking publication;
//! no incomplete config_prepare result is automatically routed here.
use crate::{active_reference, snapshot_store};
use plugness_ir::{index::SnapshotIndex, snapshot};
use plugness_types::Sha256;
use std::{collections::BTreeMap, path::Path};

pub struct Artifacts {
    digest: Sha256,
    snapshot: Vec<u8>,
    origin: Vec<u8>,
    diagnostics: Vec<serde_json::Value>,
    pub index: SnapshotIndex,
    pub blueprint_hashes: BTreeMap<String, String>,
}
#[derive(Debug)]
pub enum PrepareError {
    Digest,
    Index(snapshot::IndexError),
    Sidecar(snapshot::SidecarError),
    Integrity(snapshot::ReadError),
}
impl Artifacts {
    /// Prepare all in-memory data before any write. This validates artifact
    /// integrity, not the caller's semantic/capability acceptance decision.
    pub fn from_candidate(
        candidate: snapshot::Candidate,
        stamps: &BTreeMap<String, snapshot::FileStamp>,
    ) -> Result<Self, PrepareError> {
        let digest: Sha256 = candidate
            .id
            .strip_prefix("sha256:")
            .ok_or(PrepareError::Digest)?
            .parse()
            .map_err(|_| PrepareError::Digest)?;
        let (index, blueprint_hashes) = candidate.indexed().map_err(PrepareError::Index)?;
        let origin = snapshot::sidecar(&candidate, stamps).map_err(PrepareError::Sidecar)?;
        snapshot::restore_with_sidecar(&candidate.bytes, &origin, digest.as_str())
            .map_err(PrepareError::Integrity)?;
        Ok(Self {
            digest,
            snapshot: candidate.bytes,
            origin,
            diagnostics: Vec::new(),
            index,
            blueprint_hashes,
        })
    }
    pub fn digest(&self) -> &Sha256 {
        &self.digest
    }
    pub(crate) fn set_diagnostics(&mut self, diagnostics: Vec<serde_json::Value>) {
        self.diagnostics = diagnostics;
    }
}
#[derive(Debug)]
pub enum PublishError {
    Store(snapshot_store::StoreError),
    Reference(active_reference::Error),
}
#[derive(Debug)]
pub struct Published {
    pub digest: Sha256,
    pub artifacts: snapshot_store::StoredArtifacts,
}

/// Write snapshot, then origin sidecar, then the reference. Failure may leave
/// unreferenced complete artifacts, but never switches the reference early.
/// This storage operation must not be called by plan or incomplete inspection.
pub fn publish(project_root: &Path, artifacts: &Artifacts) -> Result<Published, PublishError> {
    publish_with(project_root, artifacts, active_reference::replace)
}
fn publish_with(
    project_root: &Path,
    artifacts: &Artifacts,
    replace: impl FnOnce(&Path, &Sha256) -> Result<(), active_reference::Error>,
) -> Result<Published, PublishError> {
    let stored = snapshot_store::store_artifacts(
        project_root,
        &artifacts.digest,
        &artifacts.snapshot,
        &artifacts.origin,
    )
    .map_err(PublishError::Store)?;
    snapshot_store::store_build_diagnostics(
        project_root,
        &artifacts.digest,
        &artifacts.diagnostics,
    )
    .map_err(PublishError::Store)?;
    replace(project_root, &artifacts.digest).map_err(PublishError::Reference)?;
    Ok(Published {
        digest: artifacts.digest.clone(),
        artifacts: stored,
    })
}
#[derive(Debug)]
pub enum ReadError {
    Reference(active_reference::Error),
    Artifacts(snapshot_store::LoadError),
}
pub struct Current {
    pub digest: Sha256,
    pub document: serde_json::Value,
}
/// Capture one reference and verify that exact generation's artifacts. Never
/// select a different generation to hide corruption or an unavailable file.
pub fn read_current(project_root: &Path) -> Result<Option<Current>, ReadError> {
    let Some(digest) = active_reference::read(project_root).map_err(ReadError::Reference)? else {
        return Ok(None);
    };
    let document =
        snapshot_store::load_artifacts(project_root, &digest).map_err(ReadError::Artifacts)?;
    Ok(Some(Current { digest, document }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    fn artifacts(model: &str) -> Artifacts {
        let value = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
            "resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":model,"max_turns":20}}}}]});
        let normalized =
            plugness_ir::document::normalize_direct_ir(&value, &"config.json".parse().unwrap())
                .unwrap();
        Artifacts::from_candidate(
            snapshot::candidate(&normalized.value).unwrap(),
            &BTreeMap::new(),
        )
        .unwrap()
    }
    #[test]
    fn each_publication_failure_preserves_previous_reference_and_reader_never_falls_back() {
        let root =
            std::env::temp_dir().join(format!("plugness-publication-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        assert!(read_current(&root).unwrap().is_none());
        let first = artifacts("first");
        let second = artifacts("second");
        publish(&root, &first).unwrap();
        let prior = fs::read(root.join(".plugness/state/active.json")).unwrap();
        let snapshot = root.join(format!(
            ".plugness/state/snapshots/{}.json",
            second.digest.as_str()
        ));
        let origin = root.join(format!(
            ".plugness/state/snapshots/{}.origin.json",
            second.digest.as_str()
        ));
        fs::create_dir(&snapshot).unwrap();
        assert!(matches!(
            publish(&root, &second),
            Err(PublishError::Store(snapshot_store::StoreError::Io {
                code: "PLG-8003",
                ..
            }))
        ));
        assert_eq!(
            fs::read(root.join(".plugness/state/active.json")).unwrap(),
            prior
        );
        fs::remove_dir(&snapshot).unwrap();
        fs::create_dir(&origin).unwrap();
        assert!(matches!(
            publish(&root, &second),
            Err(PublishError::Store(snapshot_store::StoreError::Io {
                code: "PLG-8004",
                ..
            }))
        ));
        assert_eq!(
            fs::read(root.join(".plugness/state/active.json")).unwrap(),
            prior
        );
        fs::remove_dir(&origin).unwrap();
        let failure = publish_with(&root, &second, |_, _| {
            Err(active_reference::Error::Invalid(
                "injected final-step failure",
            ))
        });
        assert!(matches!(failure, Err(PublishError::Reference(_))));
        assert_eq!(
            fs::read(root.join(".plugness/state/active.json")).unwrap(),
            prior
        );
        assert_eq!(read_current(&root).unwrap().unwrap().digest, first.digest);
        publish(&root, &second).unwrap();
        let current = read_current(&root).unwrap().unwrap();
        assert_eq!(current.digest, second.digest);
        assert_eq!(
            current.document["resources"][0]["spec"]["classes"]["standard"]["model"],
            "second"
        );
        fs::write(&snapshot, b"{}").unwrap();
        assert!(matches!(read_current(&root), Err(ReadError::Artifacts(_))));
        assert_eq!(active_reference::read(&root).unwrap(), Some(second.digest));
    }
}
