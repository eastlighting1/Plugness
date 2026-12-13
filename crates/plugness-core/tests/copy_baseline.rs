//! Native immutable copy-baseline storage; no resume/checkpoint execution claim.
#![cfg(windows)]
use plugness_core::{
    copy_baseline::Store,
    workcell_copy::{self, CopiedWorkcell, Limits},
    workcell_paths::WorkcellRoot,
};
use plugness_types::Sha256;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    path: PathBuf,
    parent: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .to_owned();
        assert!(base.join("crates/plugness-core/Cargo.toml").is_file());
        let path = base.join(format!(
            ".cb-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let parent = fs::canonicalize(base).unwrap();
        assert_eq!(
            fs::canonicalize(&path).unwrap().parent(),
            Some(parent.as_path())
        );
        Self { path, parent }
    }
    fn root(&self) -> WorkcellRoot {
        fs::create_dir(self.path.join("cells")).unwrap();
        WorkcellRoot::open(&self.path, &"cells".parse().unwrap()).unwrap()
    }
    fn copied(&self, root: &WorkcellRoot) -> CopiedWorkcell {
        let source = self.path.join("source");
        fs::create_dir(&source).unwrap();
        fs::create_dir(source.join("empty")).unwrap();
        fs::write(source.join("data"), b"original baseline bytes").unwrap();
        fs::write(source.join("z-data"), b"second distinct blob").unwrap();
        let empty = root.create_empty(&"d".parse().unwrap(), "task").unwrap();
        workcell_copy::populate(empty, &source, Limits::default()).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let Some(name) = self.path.file_name() else {
            return;
        };
        let Ok(resolved) = fs::canonicalize(&self.path) else {
            return;
        };
        if name.to_string_lossy().starts_with(".cb-")
            && resolved.parent() == Some(self.parent.as_path())
            && resolved.file_name() == Some(name)
        {
            let _ = fs::remove_dir_all(resolved);
        }
    }
}
fn blob_hash(copied: &CopiedWorkcell) -> String {
    copied.manifest()["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "z-data")
        .unwrap()["sha256"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn generated_launcher_above_old_snapshot_bound_preserves_small_diff_bound() {
    use plugness_core::workcell_diff::{self,Baseline,SNAPSHOT_MAX_BYTES};
    let fixture=Fixture::new();
    let generated=fixture.path.join(".plugness/generated/bin");
    fs::create_dir_all(&generated).unwrap();
    fs::File::create(generated.join("codex.exe")).unwrap().set_len(17*1024*1024).unwrap();
    fs::write(fixture.path.join("source.py"),b"before").unwrap();
    assert!(workcell_diff::capture(&fixture.path,16*1024*1024).is_err());
    let baseline=workcell_diff::capture(&fixture.path,SNAPSHOT_MAX_BYTES).unwrap();
    let encoded=baseline.encode().unwrap();
    let decoded=Baseline::decode(&encoded,SNAPSHOT_MAX_BYTES).unwrap();
    assert!(Baseline::decode(&encoded,16*1024*1024).is_err());
    assert!(workcell_diff::capture(&fixture.path,SNAPSHOT_MAX_BYTES+1).is_err());
    fs::write(fixture.path.join("source.py"),b"after").unwrap();
    let diff=workcell_diff::copy(&fixture.path,&decoded,1024).unwrap();
    let value:serde_json::Value=serde_json::from_slice(&diff).unwrap();
    assert_eq!(value["changes"].as_array().unwrap().len(),1);
    assert_eq!(value["changes"][0]["path"],"source.py");
    assert!(workcell_diff::copy(&fixture.path,&decoded,1).is_err());
}

#[test]
fn published_baseline_is_idempotent_reopens_and_outlives_workcell_changes() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let copied = fixture.copied(&root);
    let path = fixture.path.join("baselines");
    let store = Store::create(&path, &root).unwrap();
    let hash = store.publish(&copied).unwrap();
    assert_eq!(hash.as_str(), copied.manifest_hash());
    let manifest_path = path.join(format!("{}.manifest.json", hash.as_str()));
    let original = fs::read(&manifest_path).unwrap();
    assert_eq!(store.publish(&copied).unwrap(), hash);
    assert_eq!(fs::read(&manifest_path).unwrap(), original);
    assert_eq!(fs::read_dir(&path).unwrap().count(), 3);
    let expected = copied.manifest().clone();
    fs::write(copied.path().join("data"), b"changed after publication").unwrap();
    drop(copied);
    drop(store);
    let reopened = Store::open(&path, &root).unwrap();
    assert_eq!(reopened.load(&hash).unwrap(), expected);
    let wrong: Sha256 = "f".repeat(64).parse().unwrap();
    assert!(reopened.load(&wrong).is_err());
    assert_eq!(reopened.load(&hash).unwrap(), expected);
}

#[test]
fn every_manifest_and_blob_is_verified_without_overwriting_corrupt_artifacts() {
    for fault in [
        "missing-blob",
        "corrupt-blob",
        "missing-manifest",
        "corrupt-manifest",
    ] {
        let fixture = Fixture::new();
        let root = fixture.root();
        let copied = fixture.copied(&root);
        let path = fixture.path.join("baselines");
        let store = Store::create(&path, &root).unwrap();
        let hash = store.publish(&copied).unwrap();
        let file = if fault.ends_with("blob") {
            path.join(format!("{}.blob", blob_hash(&copied)))
        } else {
            path.join(format!("{}.manifest.json", hash.as_str()))
        };
        if fault.starts_with("missing") {
            fs::remove_file(&file).unwrap();
        } else {
            fs::write(&file, b"corrupted artifact").unwrap();
        }
        assert!(store.load(&hash).is_err(), "accepted {fault}");
        if fault.starts_with("corrupt") {
            assert!(store.publish(&copied).is_err(), "silently repaired {fault}");
            assert_eq!(fs::read(&file).unwrap(), b"corrupted artifact");
        }
    }
}

#[test]
fn changed_copy_refuses_publication_and_store_locations_cannot_overlap_cells() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let copied = fixture.copied(&root);
    let invalid = root.path().join("baseline");
    assert!(Store::create(&invalid, &root).is_err());
    assert!(!invalid.exists());
    assert!(Store::open(root.path(), &root).is_err());
    let path = fixture.path.join("baselines");
    let store = Store::create(&path, &root).unwrap();
    fs::write(copied.path().join("data"), b"modified before publication").unwrap();
    assert!(store.publish(&copied).is_err());
    assert!(
        !path
            .join(format!("{}.manifest.json", copied.manifest_hash()))
            .exists()
    );
    assert_eq!(
        fs::read(copied.path().join("data")).unwrap(),
        b"modified before publication"
    );
}
