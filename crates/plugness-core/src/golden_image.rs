//! Self-contained, content-addressed golden images. Callers must pass accepted IR.
use plugness_ir::{canonical, document, snapshot};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub const MAX_BYTES: usize = 64 * 1024 * 1024;
#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    Io(std::io::Error),
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
#[derive(Debug, Clone)]
pub struct Image {
    pub id: String,
    pub bytes: Vec<u8>,
    pub value: Value,
}
fn invalid(s: &'static str) -> Error {
    Error::Invalid(s)
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str, Error> {
    v[k].as_str().ok_or_else(|| invalid("required_string"))
}
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
/// Neutral pack hash matches the frontend catalog; metadata itself is excluded.
pub fn pack_hash(pack: &Value) -> Result<String, Error> {
    // OF-IMP-06 hashes the exact embedded profile bytes, unlike YAML packs.
    if pack["format"] == "ontology-profile" {
        text(pack, "name")?
            .parse::<plugness_types::Name>()
            .map_err(|_| invalid("pack_name"))?;
        pack["version"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid("pack_version"))?;
        return Ok(digest(text(pack, "content")?.as_bytes()));
    }
    let name = text(pack, "name")?;
    name.parse::<plugness_types::Name>()
        .map_err(|_| invalid("pack_name"))?;
    let version = pack["version"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(|| invalid("pack_version"))?;
    let scope = text(pack, "scope")?;
    if !["project", "any"].contains(&scope) {
        return Err(invalid("pack_scope"));
    }
    let uses = pack["uses"]
        .as_array()
        .ok_or_else(|| invalid("pack_uses"))?;
    if uses.iter().any(|v| !v.is_string()) {
        return Err(invalid("pack_uses"));
    }
    let mut files = BTreeMap::new();
    for file in pack["files"]
        .as_array()
        .ok_or_else(|| invalid("pack_files"))?
    {
        let path = text(file, "path")?;
        let parsed = path
            .parse::<plugness_types::ProjectPath>()
            .map_err(|_| invalid("pack_path"))?;
        if parsed.as_str() == "." {
            return Err(invalid("pack_path"));
        }
        let content = text(file, "content")?;
        if files.insert(path, content).is_some() {
            return Err(invalid("pack_duplicate_file"));
        }
    }
    if files.is_empty() {
        return Err(invalid("pack_files"));
    }
    let mut entries: Vec<_> = files
        .into_iter()
        .filter(|(p, _)| *p != "pack.meta.yaml")
        .collect();
    entries.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    let entries: Vec<_> = entries.into_iter().map(|(p,c)| json!({"path":p,"sha256":digest(c.strip_prefix('\u{feff}').unwrap_or(c).replace("\r\n","\n").as_bytes())})).collect();
    canonical::hash(
        &json!({"name":name,"version":version,"scope":scope,"uses":uses,"files":entries}),
    )
    .map_err(|_| invalid("pack_hash"))
}
fn validate(v: &Value) -> Result<(), Error> {
    if v.as_object().is_none_or(|o| o.len() != 7) || v["formatVersion"] != 1 {
        return Err(invalid("golden_format"));
    }
    let candidate = snapshot::candidate(&v["ir"]).map_err(|_| invalid("golden_ir"))?;
    if v["snapshotId"] != candidate.id {
        return Err(invalid("snapshot_id"));
    }
    if text(v, "hostManifestVersion")?.is_empty() {
        return Err(invalid("host_manifest_version"));
    }
    crate::frontend_lock::Lock::parse(
        &canonical::to_vec(&v["frontendsLock"]).map_err(|_| invalid("frontends_lock"))?,
    )
    .map_err(|_| invalid("frontends_lock"))?;
    if !v["frontendsLock"]["frontends"]
        .as_array()
        .is_some_and(|entries| {
            entries.iter().any(|entry| {
                entry["name"] == v["ir"]["frontend"]["name"]
                    && entry["version"] == v["ir"]["frontend"]["version"]
                    && entry["sha256"] == v["ir"]["frontend"]["binarySha256"]
            })
        })
    {
        return Err(invalid("frontend_identity_not_locked"));
    }
    let lock = &v["packsLock"];
    if lock.as_object().is_none_or(|o| o.len() != 2) || lock["lockVersion"] != 1 {
        return Err(invalid("packs_lock"));
    }
    let mut required = BTreeMap::new();
    for item in lock["packs"]
        .as_array()
        .ok_or_else(|| invalid("packs_lock"))?
    {
        if item.as_object().is_none_or(|o| o.len() != 3) {
            return Err(invalid("packs_lock"));
        }
        let name = text(item, "name")?;
        let version = item["version"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid("pack_version"))?;
        let hash = text(item, "contentSha256")?;
        name.parse::<plugness_types::Name>()
            .map_err(|_| invalid("pack_name"))?;
        hash.parse::<plugness_types::Sha256>()
            .map_err(|_| invalid("pack_hash"))?;
        if required
            .insert(format!("{name}@{version}"), hash.to_owned())
            .is_some()
        {
            return Err(invalid("pack_duplicate"));
        }
    }
    let mut included = BTreeMap::new();
    for pack in v["packs"]
        .as_array()
        .ok_or_else(|| invalid("pack_content_missing"))?
    {
        let key = format!(
            "{}@{}",
            text(pack, "name")?,
            pack["version"]
                .as_u64()
                .ok_or_else(|| invalid("pack_version"))?
        );
        if included.insert(key, pack_hash(pack)?).is_some() {
            return Err(invalid("pack_duplicate"));
        }
    }
    if included != required {
        return Err(invalid("pack_content_missing_or_mismatch"));
    }
    let mut used = BTreeMap::new();
    for input in v["ir"]["inputs"]
        .as_array()
        .ok_or_else(|| invalid("ir_inputs"))?
    {
        if let Some(key) = input["path"]
            .as_str()
            .and_then(|p| p.strip_prefix("plugness:pack/"))
        {
            if required.get(key).map(String::as_str) != input["sha256"].as_str() {
                return Err(invalid("pack_input_mismatch"));
            }
            used.insert(key.to_owned(), input["sha256"].as_str().unwrap().to_owned());
        }
    }
    if used != required {
        return Err(invalid("pack_input_mismatch"));
    }
    Ok(())
}
pub fn build(
    ir: Value,
    packs_lock: Value,
    frontends_lock: Value,
    host_manifest_version: String,
    mut packs: Vec<Value>,
) -> Result<Image, Error> {
    let candidate = snapshot::candidate(&ir).map_err(|_| invalid("golden_ir"))?;
    packs.sort_by_key(|p| {
        (
            p["name"].as_str().unwrap_or("").to_owned(),
            p["version"].as_u64().unwrap_or(0),
        )
    });
    let value = json!({"formatVersion":1,"ir":candidate.normalized.value,"snapshotId":candidate.id,"packsLock":packs_lock,"frontendsLock":frontends_lock,"hostManifestVersion":host_manifest_version,"packs":packs});
    validate(&value)?;
    let bytes = canonical::to_vec(&value).map_err(|_| invalid("golden_canonical"))?;
    if bytes.len() > MAX_BYTES {
        return Err(invalid("golden_size"));
    }
    Ok(Image {
        id: format!("sha256:{}", digest(&bytes)),
        bytes,
        value,
    })
}
/// No source paths are opened. Every byte needed to select configuration is embedded.
pub fn read(bytes: &[u8]) -> Result<Image, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(invalid("golden_size"));
    }
    let value = document::parse(bytes).map_err(|_| invalid("golden_json"))?;
    validate(&value)?;
    if canonical::to_vec(&value).map_err(|_| invalid("golden_canonical"))? != bytes {
        return Err(invalid("golden_noncanonical"));
    }
    Ok(Image {
        id: format!("sha256:{}", digest(bytes)),
        bytes: bytes.to_vec(),
        value,
    })
}
pub fn verify(image: &Image, current_ir: &Value) -> Result<bool, Error> {
    let checked = read(&image.bytes)?;
    if checked.id != image.id {
        return Err(invalid("golden_id"));
    }
    Ok(snapshot::candidate(current_ir)
        .map_err(|_| invalid("current_ir"))?
        .id
        == checked.value["snapshotId"])
}
pub fn publish(root: &Path, image: &Image) -> Result<PathBuf, Error> {
    let checked = read(&image.bytes)?;
    if checked.id != image.id {
        return Err(invalid("golden_id"));
    }
    let root = root.canonicalize()?;
    let parent = crate::apply_backup::parents(&root, ".plugness/golden", true)
        .map_err(|_| invalid("golden_parent"))?;
    let path = parent.join(format!("{}.json", checked.id.trim_start_matches("sha256:")));
    if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink() || !m.is_file()) {
        return Err(invalid("golden_path"));
    }
    crate::atomic_file::write_immutable(&path, &checked.bytes)?;
    crate::failpoints::hit("FP-GOLDEN-WRITE").map_err(|_| invalid("injected_golden_failure"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ir() -> Value {
        json!({"irVersion":"plugness.dev/ir/v1alpha1","frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]})
    }
    fn frontends() -> Value {
        json!({"formatVersion":1,"frontends":[{"name":"ir","version":"0.1.0","platform":"windows-x64","sha256":"a".repeat(64)}]})
    }
    fn plain() -> Image {
        build(
            ir(),
            json!({"lockVersion":1,"packs":[]}),
            frontends(),
            "1".into(),
            vec![],
        )
        .unwrap()
    }
    #[test]
    fn deterministic_source_free_read_and_resource_drift() {
        let image = plain();
        assert_eq!(image.bytes, plain().bytes);
        assert_eq!(read(&image.bytes).unwrap().id, image.id);
        assert!(verify(&image, &ir()).unwrap());
        let mut changed = ir();
        changed["resources"][0]["spec"]["classes"]["standard"]["model"] = json!("changed");
        assert!(!verify(&image, &changed).unwrap());
        let mut malformed = image.value.clone();
        malformed["snapshotId"] = json!("sha256:bad");
        assert!(read(&canonical::to_vec(&malformed).unwrap()).is_err());
        let mut spoofed = image.clone();
        spoofed.id = "sha256:bad".into();
        assert!(verify(&spoofed, &ir()).is_err());
    }
    #[test]
    fn embedded_packs_must_match_lock_inputs_and_actual_bytes() {
        let pack = json!({"name":"reviewer","version":1,"scope":"any","uses":[],"files":[{"path":"base.yaml","content":"kind: Policy\n"}]});
        let hash = pack_hash(&pack).unwrap();
        let lock =
            json!({"lockVersion":1,"packs":[{"name":"reviewer","version":1,"contentSha256":hash}]});
        let mut source = ir();
        source["inputs"] = json!([{"path":"plugness:pack/reviewer@1","sha256":hash}]);
        let image = build(
            source.clone(),
            lock.clone(),
            frontends(),
            "1".into(),
            vec![pack.clone()],
        )
        .unwrap();
        assert!(read(&image.bytes).is_ok());
        assert!(
            build(
                source.clone(),
                lock.clone(),
                frontends(),
                "1".into(),
                vec![]
            )
            .is_err()
        );
        let mut changed = pack.clone();
        changed["files"][0]["content"] = json!("tampered");
        assert!(
            build(
                source.clone(),
                lock.clone(),
                frontends(),
                "1".into(),
                vec![changed]
            )
            .is_err()
        );
        source["inputs"][0]["sha256"] = json!("b".repeat(64));
        assert!(build(source, lock, frontends(), "1".into(), vec![pack]).is_err());
    }
    #[test]
    fn canonical_image_rejects_unknown_fields_duplicate_keys_and_whitespace() {
        let image = plain();
        let mut bytes = image.bytes.clone();
        bytes.push(b'\n');
        assert!(read(&bytes).is_err());
        let mut v = image.value;
        v["unexpected"] = json!(true);
        assert!(read(&canonical::to_vec(&v).unwrap()).is_err());
        assert!(read(br#"{"formatVersion":1,"formatVersion":1}"#).is_err());
    }
    #[test]
    fn immutable_publication_is_repeatable_and_source_independent() {
        let path = std::env::temp_dir().join(format!("plugness-golden-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let image = plain();
        let file = publish(&path, &image).unwrap();
        assert_eq!(file, publish(&path, &image).unwrap());
        assert_eq!(read(&std::fs::read(file).unwrap()).unwrap().id, image.id);
        std::fs::remove_dir_all(path).unwrap();
    }
}
