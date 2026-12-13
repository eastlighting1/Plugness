//! Windows Workcell path observations and retained directory handles. These
//! tests do not create sessions, Ledger rows, git worktrees or copy-mode cells.
#![cfg(windows)]
use plugness_core::workcell_paths::WorkcellRoot;
use plugness_types::{DomainId, ProjectPath};
use std::{
    fs,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf, PathBuf);
impl Fixture {
    fn new() -> Self {
        let implement = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .to_owned();
        assert!(implement.join("crates/plugness-core/Cargo.toml").is_file());
        let root = implement.join(format!(
            ".wcl-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let trusted_parent = fs::canonicalize(&implement).unwrap();
        assert_eq!(
            fs::canonicalize(&root).unwrap().parent(),
            Some(trusted_parent.as_path())
        );
        Self(root, trusted_parent)
    }
    fn root(&self, name: &str) -> WorkcellRoot {
        fs::create_dir(self.0.join(name)).unwrap();
        WorkcellRoot::open(&self.0, &name.parse().unwrap()).unwrap()
    }
    fn sized_root(&self, units: usize) -> ProjectPath {
        let prefix = self.0.as_os_str().encode_wide().count() + 1;
        assert!(
            prefix < units,
            "fixture parent must leave room for boundary test"
        );
        let name = "r".repeat(units - prefix);
        fs::create_dir(self.0.join(&name)).unwrap();
        name.parse().unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // Delete only the exact exclusively-created fixture beneath Implement.
        // Refuse cleanup if the name or resolved parent changed unexpectedly.
        let Some(name) = self.0.file_name() else {
            return;
        };
        if !name.to_string_lossy().starts_with(".wcl-test-") {
            return;
        }
        let Ok(resolved) = fs::canonicalize(&self.0) else {
            return;
        };
        if resolved.parent() == Some(self.1.as_path()) && resolved.file_name() == Some(name) {
            let _ = fs::remove_dir_all(&resolved);
        }
    }
}

#[test]
fn validates_portable_domain_and_task_segments_without_creating_paths() {
    let fixture = Fixture::new();
    let root = fixture.root("cells");
    let domain: DomainId = "default".parse().unwrap();
    for task in ["t-1", "Task_1.2", "a", &"a".repeat(128)] {
        let path = root.task_path(&domain, task).unwrap();
        assert_eq!(path, root.path().join("default").join(task));
        assert!(!path.exists());
    }
    for task in [
        "",
        ".",
        "..",
        "../outside",
        "a/b",
        "a\\b",
        "a:b",
        "CON",
        "con.txt",
        "NUL",
        "LPT1.log",
        "task.",
        "task ",
        "한글",
        "a?b",
        "a\n",
        &"a".repeat(129),
    ] {
        assert!(root.task_path(&domain, task).is_err(), "accepted {task:?}");
    }
    for domain in ["con", "nul", "com1", "lpt9"] {
        assert!(root.task_path(&domain.parse().unwrap(), "t-1").is_err());
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    assert!(root.bind_existing(&domain, "t-1").is_err());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    assert!(!fixture.0.join(".plugness").exists());
}

#[test]
fn existing_root_and_bound_cell_pin_ancestors_until_all_owners_drop() {
    let fixture = Fixture::new();
    assert!(WorkcellRoot::open(&fixture.0, &".".parse().unwrap()).is_err());
    assert!(WorkcellRoot::open(&fixture.0, &"missing".parse().unwrap()).is_err());
    fs::write(fixture.0.join("file"), b"preserve").unwrap();
    assert!(WorkcellRoot::open(&fixture.0, &"file".parse().unwrap()).is_err());
    let parent = fixture.0.join("parent");
    fs::create_dir(&parent).unwrap();
    let cells = parent.join("cells");
    fs::create_dir(&cells).unwrap();
    let root = WorkcellRoot::open(&fixture.0, &"parent/cells".parse().unwrap()).unwrap();
    let domain = "default".parse().unwrap();
    let cell = root.task_path(&domain, "task-1").unwrap();
    fs::create_dir_all(&cell).unwrap();
    let bound = root.bind_existing(&domain, "task-1").unwrap();
    assert_eq!(bound.path(), fs::canonicalize(&cell).unwrap());
    let moved = fixture.0.join("moved");
    assert!(fs::rename(&parent, &moved).is_err());
    drop(root);
    assert!(fs::rename(&parent, &moved).is_err());
    drop(bound);
    fs::rename(&parent, &moved).unwrap();
    assert!(moved.join("cells/default/task-1").is_dir());
    assert_eq!(fs::read(fixture.0.join("file")).unwrap(), b"preserve");
}

#[test]
fn root_boundary_and_long_cell_use_native_long_paths() {
    let fixture = Fixture::new();
    let configured = fixture.sized_root(120);
    let root = WorkcellRoot::open(&fixture.0, &configured).unwrap();
    let domain: DomainId = "d".repeat(64).parse().unwrap();
    let task = "t".repeat(128);
    let path = root.task_path(&domain, &task).unwrap();
    assert!(path.as_os_str().encode_wide().count() > 260);
    assert!(path.to_string_lossy().starts_with(r"\\?\"));
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("data"), b"long path fixture").unwrap();
    let bound = root.bind_existing(&domain, &task).unwrap();
    assert_eq!(
        fs::read(bound.path().join("data")).unwrap(),
        b"long path fixture"
    );
    let too_long = fixture.sized_root(121);
    assert!(WorkcellRoot::open(&fixture.0, &too_long).is_err());
}

#[test]
fn empty_creation_is_exact_fresh_and_never_deletes_on_drop_or_duplicate() {
    let fixture = Fixture::new();
    let root = fixture.root("cells");
    let domain: DomainId = "default".parse().unwrap();
    let expected = root.task_path(&domain, "task-1").unwrap();
    let cell = root.create_empty(&domain, "task-1").unwrap();
    assert_eq!(cell.path(), expected);
    assert_eq!(cell.domain(), &domain);
    assert_eq!(cell.task_id(), "task-1");
    assert_eq!(fs::read_dir(cell.path()).unwrap().count(), 0);
    fs::write(cell.path().join("marker"), b"preserve task content").unwrap();
    assert!(root.create_empty(&domain, "task-1").is_err());
    assert_eq!(
        fs::read(expected.join("marker")).unwrap(),
        b"preserve task content"
    );
    drop(cell);
    assert!(expected.is_dir());
    assert!(root.create_empty(&domain, "task-1").is_err());
    assert_eq!(
        fs::read(expected.join("marker")).unwrap(),
        b"preserve task content"
    );
    let second = root.create_empty(&domain, "task-2").unwrap();
    assert_eq!(second.path(), root.task_path(&domain, "task-2").unwrap());
    assert_eq!(fs::read_dir(second.path()).unwrap().count(), 0);
    drop(second);
    assert!(root.task_path(&domain, "task-2").unwrap().is_dir());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    assert_eq!(
        fs::read_dir(root.path().join("default")).unwrap().count(),
        2
    );
    assert!(!fixture.0.join(".plugness").exists());
}

#[test]
fn empty_creation_validates_before_mutation_and_refuses_unprotected_domain() {
    let fixture = Fixture::new();
    let root = fixture.root("cells");
    let domain: DomainId = "new-domain".parse().unwrap();
    for task in [
        "..",
        "escape/child",
        "a:b",
        "NUL",
        "task.",
        &"a".repeat(129),
    ] {
        assert!(root.create_empty(&domain, task).is_err());
        assert!(!root.path().join(domain.as_str()).exists());
    }
    assert!(
        root.create_empty(&"con".parse().unwrap(), "valid-task")
            .is_err()
    );
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    let broad = root.path().join(domain.as_str());
    fs::create_dir(&broad).unwrap();
    fs::write(broad.join("marker"), b"unowned existing content").unwrap();
    assert!(root.create_empty(&domain, "task-1").is_err());
    assert!(!broad.join("task-1").exists());
    assert_eq!(
        fs::read(broad.join("marker")).unwrap(),
        b"unowned existing content"
    );
    assert_eq!(fs::read_dir(&broad).unwrap().count(), 1);
}

#[test]
fn concurrent_empty_creation_has_one_winner_and_preserves_its_directory() {
    let fixture = Fixture::new();
    let root = fixture.root("cells");
    let domain: DomainId = "fresh-domain".parse().unwrap();
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let attempt = || {
            barrier.wait();
            root.create_empty(&domain, "same-task")
        };
        let first = scope.spawn(attempt);
        let second = scope.spawn(attempt);
        // Keep both results alive: the winning guard must outlive both attempts.
        (first.join().unwrap(), second.join().unwrap())
    });
    let (winner, error) = match results {
        (Ok(winner), Err(error)) | (Err(error), Ok(winner)) => (winner, error),
        _ => panic!("exactly one create_empty attempt must succeed"),
    };
    assert!(
        matches!(error, plugness_core::workcell_paths::Error::Io(error)
        if error.kind() == std::io::ErrorKind::AlreadyExists)
    );
    let path = winner.path().to_owned();
    assert_eq!(path, root.task_path(&domain, "same-task").unwrap());
    fs::write(
        path.join("winner-marker"),
        b"successful creator owns this directory",
    )
    .unwrap();
    drop(winner);
    assert_eq!(
        fs::read(path.join("winner-marker")).unwrap(),
        b"successful creator owns this directory"
    );
    assert_eq!(
        fs::read_dir(root.path().join(domain.as_str()))
            .unwrap()
            .count(),
        1
    );
}
