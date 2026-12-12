//! Pure snapshot projection. Candidates are not approved runtime snapshots:
//! semantic, capability, limit and origin gates must pass before publication.
use crate::{canonical, document};
use serde_json::{Value, json};

#[derive(Debug)]
pub enum CandidateError {
    Schema(Vec<document::StructuralError>),
    Canonical(canonical::CanonicalError),
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    InvalidStructure,
    UnsupportedVersion,
    Noncanonical,
    HashMismatch,
}

/// Verify canonical stored bytes and the filename digest (without sha256:).
/// Semantic acceptance was a prerequisite of writing; this checks integrity.
pub fn verify_bytes(bytes: &[u8], expected_hex: &str) -> Result<Value, ReadError> {
    if expected_hex.parse::<plugness_types::Sha256>().is_err() {
        return Err(ReadError::HashMismatch);
    }
    let value = document::parse(bytes).map_err(|_| ReadError::InvalidStructure)?;
    let object = value.as_object().ok_or(ReadError::InvalidStructure)?;
    if object.len() != 2 || !object.contains_key("irVersion") || !object.contains_key("resources") {
        return Err(ReadError::InvalidStructure);
    }
    if value["irVersion"] != plugness_types::IR_VERSION {
        return Err(ReadError::UnsupportedVersion);
    }
    let resources = value["resources"]
        .as_array()
        .ok_or(ReadError::InvalidStructure)?;
    if resources.is_empty() || resources.len() > document::MAX_RESOURCES {
        return Err(ReadError::InvalidStructure);
    }
    let mut previous: Option<(&str, &str)> = None;
    let mut projects = 0;
    for resource in resources {
        let resource = resource.as_object().ok_or(ReadError::InvalidStructure)?;
        if resource.len() != 3 {
            return Err(ReadError::InvalidStructure);
        }
        let kind = resource
            .get("kind")
            .and_then(Value::as_str)
            .ok_or(ReadError::InvalidStructure)?;
        let name = resource
            .get("name")
            .and_then(Value::as_str)
            .ok_or(ReadError::InvalidStructure)?;
        if !document::KINDS.contains(&kind)
            || name.parse::<plugness_types::Name>().is_err()
            || !resource.get("spec").is_some_and(Value::is_object)
        {
            return Err(ReadError::InvalidStructure);
        }
        if previous.is_some_and(|p| p >= (kind, name)) {
            return Err(ReadError::Noncanonical);
        }
        previous = Some((kind, name));
        projects += usize::from(kind == "Project");
    }
    if projects != 1 {
        return Err(ReadError::InvalidStructure);
    }
    let canonical_bytes = canonical::to_vec(&value).map_err(|_| ReadError::InvalidStructure)?;
    if canonical_bytes != bytes {
        return Err(ReadError::Noncanonical);
    }
    let id = canonical::hash(&value["resources"]).map_err(|_| ReadError::InvalidStructure)?;
    if id != expected_hex {
        return Err(ReadError::HashMismatch);
    }
    Ok(value)
}

#[derive(Debug)]
pub struct Candidate {
    pub id: String,
    pub bytes: Vec<u8>,
    pub normalized: document::NormalizedDocument,
}

#[derive(Debug)]
pub enum IndexError {
    Integrity(ReadError),
    Dependency(&'static str),
}

impl Candidate {
    /// Prepare lookup indexes and role hashes from the exact projected bytes.
    /// This is still a candidate, not proof of validation or publication.
    pub fn indexed(
        &self,
    ) -> Result<
        (
            crate::index::SnapshotIndex,
            std::collections::BTreeMap<String, String>,
        ),
        IndexError,
    > {
        let digest = self
            .id
            .strip_prefix(plugness_types::parameters::defaults::HASH_PREFIX)
            .ok_or(IndexError::Integrity(ReadError::HashMismatch))?;
        let index = crate::index::SnapshotIndex::from_bytes(&self.bytes, digest)
            .map_err(IndexError::Integrity)?;
        let value: Value = serde_json::from_slice(&self.bytes)
            .map_err(|_| IndexError::Integrity(ReadError::InvalidStructure))?;
        let mut hashes = std::collections::BTreeMap::new();
        for resource in value["resources"]
            .as_array()
            .ok_or(IndexError::Integrity(ReadError::InvalidStructure))?
        {
            if resource["kind"] == "Blueprint" {
                let name = resource["name"]
                    .as_str()
                    .ok_or(IndexError::Integrity(ReadError::InvalidStructure))?;
                hashes.insert(
                    name.into(),
                    index.blueprint_hash(name).map_err(IndexError::Dependency)?,
                );
            }
        }
        Ok((index, hashes))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FileStamp {
    pub size: u64,
    pub mtime_ms: i64,
}

#[derive(Debug)]
pub enum SidecarError {
    MissingStamp(String),
    InvalidStamp(String),
    MissingOrigin(String),
    Canonical(canonical::CanonicalError),
}

/// Reattach provenance only after verifying both stored artifacts. The result
/// is an IR document for readers, not an authorization to activate a snapshot.
pub fn restore_with_sidecar(
    snapshot_bytes: &[u8],
    sidecar_bytes: &[u8],
    digest: &str,
) -> Result<Value, ReadError> {
    let mut snapshot = verify_bytes(snapshot_bytes, digest)?;
    let sidecar = document::parse(sidecar_bytes).map_err(|_| ReadError::InvalidStructure)?;
    let object = sidecar.as_object().ok_or(ReadError::InvalidStructure)?;
    if object.len() != 5
        || !["snapshotId", "irVersion", "frontend", "inputs", "origins"]
            .iter()
            .all(|key| object.contains_key(*key))
    {
        return Err(ReadError::InvalidStructure);
    }
    if sidecar["snapshotId"]
        != format!(
            "{}{digest}",
            plugness_types::parameters::defaults::HASH_PREFIX
        )
    {
        return Err(ReadError::HashMismatch);
    }
    if sidecar["irVersion"] != plugness_types::IR_VERSION {
        return Err(ReadError::UnsupportedVersion);
    }
    if canonical::to_vec(&sidecar).map_err(|_| ReadError::InvalidStructure)? != sidecar_bytes {
        return Err(ReadError::Noncanonical);
    }
    let mut inputs = sidecar["inputs"].clone();
    for input in inputs.as_array_mut().ok_or(ReadError::InvalidStructure)? {
        let is_pack = input["path"]
            .as_str()
            .ok_or(ReadError::InvalidStructure)?
            .starts_with("plugness:pack/");
        let input = input.as_object_mut().ok_or(ReadError::InvalidStructure)?;
        if !is_pack {
            let size = input
                .remove("size")
                .and_then(|v| v.as_u64())
                .ok_or(ReadError::InvalidStructure)?;
            let mtime = input
                .remove("mtimeMs")
                .and_then(|v| v.as_i64())
                .ok_or(ReadError::InvalidStructure)?;
            if size > canonical::MAX_SAFE_INTEGER as u64
                || !(-canonical::MAX_SAFE_INTEGER..=canonical::MAX_SAFE_INTEGER).contains(&mtime)
            {
                return Err(ReadError::InvalidStructure);
            }
        }
    }
    let origins = sidecar["origins"]
        .as_object()
        .ok_or(ReadError::InvalidStructure)?;
    let resources = snapshot["resources"]
        .as_array_mut()
        .ok_or(ReadError::InvalidStructure)?;
    if origins.len() != resources.len() {
        return Err(ReadError::InvalidStructure);
    }
    for resource in resources {
        let kind = resource["kind"]
            .as_str()
            .ok_or(ReadError::InvalidStructure)?;
        let identity = format!(
            "{kind}/{}",
            resource["name"]
                .as_str()
                .ok_or(ReadError::InvalidStructure)?
        );
        let origin = origins.get(&identity).ok_or(ReadError::InvalidStructure)?;
        let leaves = crate::schema::resource_schema(kind)
            .ok_or(ReadError::InvalidStructure)?
            .leaf_paths(&resource["spec"])
            .map_err(|_| ReadError::InvalidStructure)?;
        if !crate::origin::uncovered_paths(&leaves, origin).is_empty() {
            return Err(ReadError::InvalidStructure);
        }
        resource["origin"] = origin.clone();
    }
    snapshot["frontend"] = sidecar["frontend"].clone();
    snapshot["inputs"] = inputs;
    if !document::schema_errors(&snapshot).is_empty() {
        return Err(ReadError::InvalidStructure);
    }
    Ok(snapshot)
}

/// Build IR-21 bytes. Stamps are observed by the caller; pack inputs need none.
/// This does not publish the candidate or satisfy semantic acceptance gates.
pub fn sidecar(
    candidate: &Candidate,
    stamps: &std::collections::BTreeMap<String, FileStamp>,
) -> Result<Vec<u8>, SidecarError> {
    let document = &candidate.normalized.value;
    let mut inputs = document["inputs"].clone();
    for input in inputs.as_array_mut().expect("normalized inputs") {
        let path = input["path"].as_str().unwrap();
        if path.starts_with("plugness:pack/") {
            continue;
        }
        let stamp = stamps
            .get(path)
            .ok_or_else(|| SidecarError::MissingStamp(path.into()))?;
        if stamp.size > canonical::MAX_SAFE_INTEGER as u64
            || !(-canonical::MAX_SAFE_INTEGER..=canonical::MAX_SAFE_INTEGER)
                .contains(&stamp.mtime_ms)
        {
            return Err(SidecarError::InvalidStamp(path.into()));
        }
        input["size"] = json!(stamp.size);
        input["mtimeMs"] = json!(stamp.mtime_ms);
    }
    let mut origins = serde_json::Map::new();
    for resource in document["resources"].as_array().unwrap() {
        if resource["kind"] == "Brief" && resource["spec"].get("from").is_some() {
            continue;
        }
        let kind = resource["kind"].as_str().unwrap();
        let name = resource["name"].as_str().unwrap();
        let identity = format!("{kind}/{name}");
        let leaves = crate::schema::resource_schema(kind)
            .unwrap()
            .leaf_paths(&resource["spec"])
            .map_err(|_| SidecarError::MissingOrigin(identity.clone()))?;
        if !crate::origin::uncovered_paths(&leaves, &resource["origin"]).is_empty() {
            return Err(SidecarError::MissingOrigin(identity));
        }
        origins.insert(identity, resource["origin"].clone());
    }
    canonical::to_vec(&json!({"snapshotId":candidate.id,"irVersion":document["irVersion"],"frontend":document["frontend"],"inputs":inputs,"origins":origins})).map_err(SidecarError::Canonical)
}

/// Normalize and project only kind/name/spec. No filesystem writes or activation.
pub fn candidate(value: &Value) -> Result<Candidate, CandidateError> {
    let normalized = document::normalize(value).map_err(CandidateError::Schema)?;
    let resources: Vec<Value> = normalized.value["resources"]
        .as_array()
        .unwrap()
        .iter()
        // Runtime Brief instances are not configuration snapshot resources.
        .filter(|r| !(r["kind"] == "Brief" && r["spec"].get("from").is_some()))
        .map(|r| json!({"kind":r["kind"],"name":r["name"],"spec":r["spec"]}))
        .collect();
    let resources = Value::Array(resources);
    let id = format!(
        "{}{}",
        plugness_types::parameters::defaults::HASH_PREFIX,
        canonical::hash(&resources).map_err(CandidateError::Canonical)?
    );
    let bytes = canonical::to_vec(
        &json!({"irVersion":normalized.value["irVersion"],"resources":resources}),
    )
    .map_err(CandidateError::Canonical)?;
    Ok(Candidate {
        id,
        bytes,
        normalized,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> Value {
        json!({"irVersion":"plugness.dev/ir/v1alpha1","frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Cache","name":"cache","spec":{"task_types":["review"],"ttl":"60s"}}]})
    }

    #[test]
    fn candidate_role_hashes_use_projected_bytes_and_normalized_shield_lists() {
        let mut value = input();
        value["resources"].as_array_mut().unwrap().extend([
            json!({"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[],"shield":["shield-basic"]}}),
            json!({"kind":"Shield","name":"shield-basic","spec":{}})
        ]);
        let first = candidate(&value).unwrap();
        let (index, hashes) = first.indexed().unwrap();
        assert_eq!(hashes["worker"], index.blueprint_hash("worker").unwrap());
        value["resources"][2]["origin"] =
            json!({"spec":{"layer":"project","source":"renamed.json"}});
        let second = candidate(&value).unwrap();
        assert_eq!(second.indexed().unwrap().1, hashes);
        value["resources"][3]["spec"] = json!({"input":{"max_bytes":1000}});
        assert_ne!(candidate(&value).unwrap().indexed().unwrap().1, hashes);
        let mut corrupt = first;
        corrupt.id = format!("sha256:{}", "0".repeat(64));
        assert!(matches!(
            corrupt.indexed(),
            Err(IndexError::Integrity(ReadError::HashMismatch))
        ));
    }

    #[test]
    fn stored_snapshot_reader_rejects_corruption_and_noncanonical_bytes() {
        let snapshot = candidate(&input()).unwrap();
        let hex = snapshot.id.strip_prefix("sha256:").unwrap();
        assert!(verify_bytes(&snapshot.bytes, hex).is_ok());
        assert_eq!(
            verify_bytes(&snapshot.bytes, &"0".repeat(64)),
            Err(ReadError::HashMismatch)
        );
        let mut value: Value = serde_json::from_slice(&snapshot.bytes).unwrap();
        value["resources"][0]["spec"]["ttl"] = json!("2m");
        assert_eq!(
            verify_bytes(&canonical::to_vec(&value).unwrap(), hex),
            Err(ReadError::HashMismatch)
        );
        assert_eq!(
            verify_bytes(&serde_json::to_vec_pretty(&value).unwrap(), hex),
            Err(ReadError::Noncanonical)
        );
        value["extra"] = json!(true);
        assert_eq!(
            verify_bytes(&canonical::to_vec(&value).unwrap(), hex),
            Err(ReadError::InvalidStructure)
        );
    }

    #[test]
    fn sidecar_reader_rejects_wrong_identity_missing_origins_and_missing_stamps() {
        let mut value = input();
        value["inputs"] = json!([{"path":"config.json","sha256":"b".repeat(64)}]);
        let normalized =
            document::normalize_direct_ir(&value, &"config.json".parse().unwrap()).unwrap();
        let candidate = candidate(&normalized.value).unwrap();
        let stamps = std::collections::BTreeMap::from([(
            "config.json".into(),
            FileStamp {
                size: 123,
                mtime_ms: 42,
            },
        )]);
        let bytes = sidecar(&candidate, &stamps).unwrap();
        let digest = candidate.id.strip_prefix("sha256:").unwrap();
        let restored = restore_with_sidecar(&candidate.bytes, &bytes, digest).unwrap();
        assert_eq!(
            restored["resources"],
            candidate.normalized.value["resources"]
        );
        assert_eq!(restored["inputs"], value["inputs"]);
        let original: Value = serde_json::from_slice(&bytes).unwrap();
        for change in ["id", "origin", "stamp", "extra"] {
            let mut sidecar = original.clone();
            match change {
                "id" => sidecar["snapshotId"] = json!(format!("sha256:{}", "0".repeat(64))),
                "origin" => sidecar["origins"] = json!({}),
                "stamp" => {
                    sidecar["inputs"][0].as_object_mut().unwrap().remove("size");
                }
                _ => sidecar["extra"] = json!(true),
            }
            assert!(
                restore_with_sidecar(
                    &candidate.bytes,
                    &canonical::to_vec(&sidecar).unwrap(),
                    digest
                )
                .is_err(),
                "{change}"
            );
        }
        assert_eq!(
            restore_with_sidecar(
                &candidate.bytes,
                &serde_json::to_vec_pretty(&original).unwrap(),
                digest
            ),
            Err(ReadError::Noncanonical)
        );
    }

    #[test]
    fn sidecars_require_file_stamps_and_complete_origins_without_changing_id() {
        let mut input = input();
        input["inputs"] = json!([{"path":"config.json","sha256":"b".repeat(64)}]);
        let normalized =
            document::normalize_direct_ir(&input, &"config.json".parse().unwrap()).unwrap();
        let candidate = candidate(&normalized.value).unwrap();
        let mut stamps = std::collections::BTreeMap::new();
        assert!(matches!(
            sidecar(&candidate, &stamps),
            Err(SidecarError::MissingStamp(_))
        ));
        stamps.insert(
            "config.json".into(),
            FileStamp {
                size: 100,
                mtime_ms: 42,
            },
        );
        let first = sidecar(&candidate, &stamps).unwrap();
        let value: Value = serde_json::from_slice(&first).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 5);
        assert_eq!(value["inputs"][0]["mtimeMs"], 42);
        assert_eq!(
            value["origins"]["Cache/cache"]["spec"]["source"],
            "config.json"
        );
        stamps.get_mut("config.json").unwrap().mtime_ms = 43;
        let second: Value = serde_json::from_slice(&sidecar(&candidate, &stamps).unwrap()).unwrap();
        assert_eq!(value["snapshotId"], second["snapshotId"]);
        assert_ne!(value, second);
    }

    #[test]
    fn projection_excludes_transport_and_resource_order_but_tracks_spec_changes() {
        let mut value = input();
        let first = candidate(&value).unwrap();
        value["frontend"]["version"] = json!("2.0.0");
        value["resources"].as_array_mut().unwrap().reverse();
        value["resources"][0]["spec"]["ttl"] = json!("1m");
        let second = candidate(&value).unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(first.bytes, second.bytes);
        let file: Value = serde_json::from_slice(&first.bytes).unwrap();
        assert_eq!(
            format!("sha256:{}", canonical::hash(&file["resources"]).unwrap()),
            first.id
        );
        assert!(file.get("frontend").is_none());
        assert!(file.get("inputs").is_none());
        value["resources"][0]["spec"]["ttl"] = json!("2m");
        assert_ne!(first.id, candidate(&value).unwrap().id);
    }
}
