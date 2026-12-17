//! Native copy population and canonical inventory, not a ready host session.
#![cfg(windows)]
use plugness_core::{
    workcell_copy::{self, Limits},
    workcell_paths::{EmptyWorkcell, WorkcellRoot},
};
use plugness_ir::canonical;
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
#[test]
fn eco002_two_copy_tasks_keep_independent_same_path_edits(){
 let f=Fixture::new();fs::write(f.path.join("tracked"),b"base").unwrap();let root=f.root();let a=workcell_copy::populate(Fixture::empty(&root,"eco-a"),&f.path,Limits::default()).unwrap();let b=workcell_copy::populate(Fixture::empty(&root,"eco-b"),&f.path,Limits::default()).unwrap();assert_ne!(a.path(),b.path());assert_eq!(a.manifest_hash(),b.manifest_hash());
 let baseline_a=plugness_core::workcell_diff::capture(a.path(),65536).unwrap();let baseline_b=plugness_core::workcell_diff::capture(b.path(),65536).unwrap();fs::write(a.path().join("tracked"),b"task-a").unwrap();fs::write(b.path().join("tracked"),b"task-b").unwrap();assert_eq!(fs::read(a.path().join("tracked")).unwrap(),b"task-a");assert_eq!(fs::read(b.path().join("tracked")).unwrap(),b"task-b");assert_eq!(fs::read(f.path.join("tracked")).unwrap(),b"base");
 let da=plugness_core::workcell_diff::copy(a.path(),&baseline_a,65536).unwrap();let db=plugness_core::workcell_diff::copy(b.path(),&baseline_b,65536).unwrap();assert!(!da.is_empty());assert!(!db.is_empty());assert_ne!(da,db);
}
struct Fixture {
    path: PathBuf,
    parent: PathBuf,
}
impl Fixture {
    fn temporary_source() -> Self {
        let base = std::env::temp_dir();
        let path = base.join(format!(
            ".wc-{}-{}",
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
    fn new() -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .to_owned();
        assert!(base.join("crates/plugness-core/Cargo.toml").is_file());
        let path = base.join(format!(
            ".wc-{}-{}",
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
        fs::create_dir_all(self.path.join(".plugness/state/w")).unwrap();
        WorkcellRoot::open(&self.path, &".plugness/state/w".parse().unwrap()).unwrap()
    }
    fn empty(root: &WorkcellRoot, task: &str) -> EmptyWorkcell {
        root.create_empty(&"d".parse().unwrap(), task).unwrap()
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
        if name.to_string_lossy().starts_with(".wc-")
            && resolved.parent() == Some(self.parent.as_path())
            && resolved.file_name() == Some(name)
        {
            let _ = fs::remove_dir_all(resolved);
        }
    }
}
fn hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn copies_binary_and_empty_directories_with_exact_canonical_manifest() {
    let fixture = Fixture::new();
    let root = fixture.root();
    fs::create_dir(fixture.path.join("empty")).unwrap();
    fs::write(fixture.path.join("binary.dat"), [0, 255, 13, 10, 128]).unwrap();
    fs::write(fixture.path.join(".plugness/other"), b"retained").unwrap();
    fs::create_dir_all(fixture.path.join(".plugness/generated/bin")).unwrap();
    fs::write(fixture.path.join(".plugness/generated/bin/claude"), b"program").unwrap();
    fs::write(fixture.path.join(".plugness/generated/kept"), b"kept").unwrap();
    fs::write(
        fixture.path.join(".plugness/state/excluded"),
        b"must not copy",
    )
    .unwrap();
    let empty = Fixture::empty(&root, "copy");
    let path = empty.path().to_owned();
    let copied = workcell_copy::populate(empty, &fixture.path, Limits::default()).unwrap();
    assert_eq!(copied.path(), path);
    assert_eq!(
        fs::read(path.join("binary.dat")).unwrap(),
        [0, 255, 13, 10, 128]
    );
    assert_eq!(fs::read(path.join(".plugness/other")).unwrap(), b"retained");
    assert!(path.join("empty").is_dir());
    assert!(!path.join(".plugness/state").exists());
    assert!(!path.join(".plugness/generated/bin").exists());
    assert!(path.join(".plugness/generated/kept").exists());
    let expected = json!({"schema":1,"workcell_mode":"copy","entries":[
        {"path":".plugness","kind":"directory"},
        {"path":".plugness/generated","kind":"directory"},
        {"path":".plugness/generated/kept","kind":"file","size":4,"sha256":hash(b"kept")},
        {"path":".plugness/other","kind":"file","size":8,"sha256":hash(b"retained")},
        {"path":"binary.dat","kind":"file","size":5,"sha256":hash(&[0,255,13,10,128])},
        {"path":"empty","kind":"directory"}
    ]});
    assert_eq!(copied.manifest(), &expected);
    assert_eq!(copied.manifest_hash(), canonical::hash(&expected).unwrap());
    assert_eq!(copied.manifest_hash().len(), 64);
    drop(copied);
    assert_eq!(
        fs::read(path.join("binary.dat")).unwrap(),
        [0, 255, 13, 10, 128]
    );
}

#[test]
fn prepopulated_destination_and_limits_fail_without_deleting_existing_data() {
    let fixture = Fixture::new();
    let root = fixture.root();
    fs::write(fixture.path.join("payload"), b"source bytes").unwrap();
    let empty = Fixture::empty(&root, "collision");
    let path = empty.path().to_owned();
    fs::write(path.join("payload"), b"existing destination").unwrap();
    assert!(workcell_copy::populate(empty, &fixture.path, Limits::default()).is_err());
    assert_eq!(
        fs::read(path.join("payload")).unwrap(),
        b"existing destination"
    );
    for (task, limits) in [
        (
            "bytes",
            Limits {
                max_entries: 100,
                max_bytes: 1,
                max_depth: 64,
            },
        ),
        (
            "entries",
            Limits {
                max_entries: 1,
                max_bytes: 1024,
                max_depth: 64,
            },
        ),
        (
            "depth",
            Limits {
                max_entries: 100,
                max_bytes: 1024,
                max_depth: 1,
            },
        ),
    ] {
        fs::create_dir_all(fixture.path.join("deep/nested")).unwrap();
        fs::write(fixture.path.join("deep/nested/file"), b"nested").unwrap();
        let empty = Fixture::empty(&root, task);
        let path = empty.path().to_owned();
        assert!(workcell_copy::populate(empty, &fixture.path, limits).is_err());
        assert!(
            path.is_dir(),
            "failed population must not delete its destination"
        );
        assert_eq!(
            fs::read(fixture.path.join("payload")).unwrap(),
            b"source bytes"
        );
        assert!(root.create_empty(&"d".parse().unwrap(), task).is_err());
    }
}

#[test]
fn self_copy_custom_nested_destination_and_hardlinked_sources_are_refused() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let empty = Fixture::empty(&root, "self-copy");
    let path = empty.path().to_owned();
    assert!(workcell_copy::populate(empty, &path, Limits::default()).is_err());
    assert!(path.is_dir());
    fs::create_dir(fixture.path.join("custom")).unwrap();
    let custom = WorkcellRoot::open(&fixture.path, &"custom".parse().unwrap()).unwrap();
    let empty = Fixture::empty(&custom, "nested");
    let nested = empty.path().to_owned();
    assert!(workcell_copy::populate(empty, &fixture.path, Limits::default()).is_err());
    assert!(nested.is_dir());
    // OneDrive may refuse hardlink creation; source paths have no Workcell
    // root-length limit, so use a separately owned local temporary source.
    let source_fixture = Fixture::temporary_source();
    let source = &source_fixture.path;
    fs::write(source.join("original"), b"hardlinked bytes").unwrap();
    fs::hard_link(source.join("original"), source.join("alias")).unwrap();
    let empty = Fixture::empty(&root, "hardlink");
    let path = empty.path().to_owned();
    assert!(workcell_copy::populate(empty, source, Limits::default()).is_err());
    assert!(path.is_dir());
    assert_eq!(
        fs::read(source.join("original")).unwrap(),
        b"hardlinked bytes"
    );
    assert_eq!(fs::read(source.join("alias")).unwrap(), b"hardlinked bytes");
}

#[test]
fn state_exclusion_is_case_insensitive_but_only_at_the_source_root() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let source = fixture.path.join("source");
    fs::create_dir_all(source.join(".PLUGNESS/STATE")).unwrap();
    fs::create_dir_all(source.join("nested/.plugness/state")).unwrap();
    fs::write(source.join(".PLUGNESS/STATE/secret"), b"excluded").unwrap();
    fs::write(source.join(".PLUGNESS/other"), b"retained").unwrap();
    fs::write(
        source.join("nested/.plugness/state/file"),
        b"ordinary nested data",
    )
    .unwrap();
    let copied =
        workcell_copy::populate(Fixture::empty(&root, "case"), &source, Limits::default()).unwrap();
    assert!(!copied.path().join(".PLUGNESS/STATE").exists());
    assert_eq!(
        fs::read(copied.path().join(".PLUGNESS/other")).unwrap(),
        b"retained"
    );
    assert_eq!(
        fs::read(copied.path().join("nested/.plugness/state/file")).unwrap(),
        b"ordinary nested data"
    );
}
