//! Real local Git fixtures only; never touches the user's repository.
#![cfg(windows)]
use plugness_core::{
    git_process::Runner,
    workcell_git,
    workcell_paths::{EmptyWorkcell, WorkcellRoot},
};
use plugness_platform::PrivateDirectory;
use std::{
    ffi::OsString,
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
#[test]
fn eco002_two_git_tasks_from_same_base_keep_independent_same_path_edits(){
 let f=Fixture::new();let root=f.root();let a=workcell_git::populate(Fixture::empty(&root,"eco-a"),&f.repo,"HEAD",&f.runner,f.hooks(),Duration::from_secs(10)).unwrap();let b=workcell_git::populate(Fixture::empty(&root,"eco-b"),&f.repo,"HEAD",&f.runner,f.hooks(),Duration::from_secs(10)).unwrap();
 assert_eq!(a.base_commit(),b.base_commit());assert_ne!(a.path(),b.path());fs::write(a.path().join("tracked"),"task-a").unwrap();fs::write(b.path().join("tracked"),"task-b").unwrap();assert_eq!(fs::read(a.path().join("tracked")).unwrap(),b"task-a");assert_eq!(fs::read(b.path().join("tracked")).unwrap(),b"task-b");assert_eq!(fs::read(f.repo.join("tracked")).unwrap(),b"first");
 let capture=|cell:&plugness_core::workcell_git::GitWorkcell|plugness_core::workcell_diff::git(cell.path(),&f.repo,cell.base_commit(),cell.base_commit(),&f.runner,f.hooks(),Duration::from_secs(10),65536).unwrap();let first=capture(&a);let second=capture(&b);assert!(!first.is_empty());assert!(!second.is_empty());assert_ne!(first,second);
}
#[test]
fn checkpoint_commits_untracked_files_and_empty_steps_with_resume_cas() {
    use plugness_core::session_checkpoint_git::{checkpoint, verify_resume};
    let fixture = Fixture::new();
    let root = fixture.root();
    let cell = workcell_git::populate(
        Fixture::empty(&root, "checkpoint"),
        &fixture.repo,
        "HEAD",
        &fixture.runner,
        fixture.hooks(),
        Duration::from_secs(30),
    )
    .unwrap();
    let base = cell.base_commit();
    assert!(
        plugness_core::workcell_diff::git(
            cell.path(),
            &fixture.repo,
            base,
            base,
            &fixture.runner,
            fixture.hooks(),
            Duration::from_secs(30),
            1024 * 1024
        )
        .unwrap()
        .is_empty()
    );
    fs::write(cell.path().join("untracked"), "new evidence").unwrap();
    let diff = plugness_core::workcell_diff::git(
        cell.path(),
        &fixture.repo,
        base,
        base,
        &fixture.runner,
        fixture.hooks(),
        Duration::from_secs(30),
        1024 * 1024,
    )
    .unwrap();
    let diff: serde_json::Value = serde_json::from_slice(&diff).unwrap();
    assert_eq!(diff["untracked"][0]["path"], "untracked");
    let first = checkpoint(
        cell.path(),
        &fixture.repo,
        base,
        base,
        "step-1",
        &fixture.runner,
        fixture.hooks(),
        Duration::from_secs(30),
    )
    .unwrap();
    assert_ne!(first.commit, base);
    assert!(
        !plugness_core::workcell_diff::git(
            cell.path(),
            &fixture.repo,
            base,
            &first.commit,
            &fixture.runner,
            fixture.hooks(),
            Duration::from_secs(30),
            1024 * 1024
        )
        .unwrap()
        .is_empty()
    );
    verify_resume(
        cell.path(),
        &fixture.repo,
        base,
        &first.commit,
        &fixture.runner,
        fixture.hooks(),
        Duration::from_secs(30),
    )
    .unwrap();
    assert!(
        verify_resume(
            cell.path(),
            &fixture.repo,
            base,
            base,
            &fixture.runner,
            fixture.hooks(),
            Duration::from_secs(30)
        )
        .is_err()
    );
    assert!(
        checkpoint(
            cell.path(),
            &fixture.repo,
            base,
            base,
            "stale",
            &fixture.runner,
            fixture.hooks(),
            Duration::from_secs(30)
        )
        .is_err()
    );
    let second = checkpoint(
        cell.path(),
        &fixture.repo,
        base,
        &first.commit,
        "step-2",
        &fixture.runner,
        fixture.hooks(),
        Duration::from_secs(30),
    )
    .unwrap();
    assert_ne!(second.commit, first.commit);
    assert_eq!(second.tree, first.tree);
    assert_eq!(fixture.git(&["rev-parse", "HEAD"]).trim(), base);
    fixture.git(&["config", "filter.unsafe.clean", "false"]);
    assert!(
        checkpoint(
            cell.path(),
            &fixture.repo,
            base,
            &second.commit,
            "step-3",
            &fixture.runner,
            fixture.hooks(),
            Duration::from_secs(30)
        )
        .is_err()
    );
}
struct Fixture {
    path: PathBuf,
    parent: PathBuf,
    repo: PathBuf,
    runner: Runner,
    hooks: Option<PrivateDirectory>,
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
            ".wg-{:x}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64,
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let parent = fs::canonicalize(base).unwrap();
        let discovery = Command::new("where.exe").arg("git.exe").output().unwrap();
        assert!(
            discovery.status.success(),
            "Git is required for native Workcell tests"
        );
        let executable = String::from_utf8(discovery.stdout)
            .unwrap()
            .lines()
            .map(|line| PathBuf::from(line.trim()))
            .find(|path| path.is_absolute() && path.is_file())
            .expect("existing absolute Git executable");
        let runner = Runner::new(&executable).unwrap();
        let hooks = PrivateDirectory::create(&path.join("empty-hooks")).unwrap();
        let repo = path.join("repo");
        fs::create_dir(&repo).unwrap();
        let fixture = Self {
            path,
            parent,
            repo,
            runner,
            hooks: Some(hooks),
        };
        fixture.git(&["init", "--quiet"]);
        fixture.commit("first");
        fixture
    }
    fn hooks(&self) -> &PrivateDirectory {
        self.hooks.as_ref().unwrap()
    }
    fn git(&self, args: &[&str]) -> String {
        let mut argv: Vec<OsString> = vec![
            "-c".into(),
            format!("core.hooksPath={}", self.hooks().path().display()).into(),
            "-c".into(),
            "core.fsmonitor=false".into(),
            "-c".into(),
            "core.autocrlf=false".into(),
            "-c".into(),
            "protocol.allow=never".into(),
            "-c".into(),
            "user.name=Fixture".into(),
            "-c".into(),
            "user.email=fixture@example.invalid".into(),
        ];
        argv.extend(args.iter().map(OsString::from));
        let output = self
            .runner
            .run(&self.repo, &argv, Duration::from_secs(10), 1024 * 1024)
            .unwrap();
        assert!(output.success, "fixture Git command failed: {args:?}");
        String::from_utf8(output.stdout).unwrap()
    }
    fn commit(&self, text: &str) {
        fs::write(self.repo.join("tracked"), text).unwrap();
        self.git(&["add", "--", "tracked"]);
        self.git(&["commit", "--quiet", "-m", "fixture"]);
    }
    fn root(&self) -> WorkcellRoot {
        fs::create_dir(self.path.join("cells")).unwrap();
        WorkcellRoot::open(&self.path, &"cells".parse().unwrap()).unwrap()
    }
    fn empty(root: &WorkcellRoot, task: &str) -> EmptyWorkcell {
        root.create_empty(&"d".parse().unwrap(), task).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // Release the owned hooks guard before removing the fixture tree.
        self.hooks.take();
        let Some(name) = self.path.file_name() else {
            return;
        };
        let Ok(resolved) = fs::canonicalize(&self.path) else {
            return;
        };
        if name.to_string_lossy().starts_with(".wg-")
            && resolved.parent() == Some(self.parent.as_path())
            && resolved.file_name() == Some(name)
        {
            let _ = fs::remove_dir_all(resolved);
        }
    }
}

#[test]
fn populates_resolved_commits_without_repository_hooks_or_fsmonitor() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let first = fixture
        .git(&["rev-parse", "--verify", "HEAD"])
        .trim()
        .to_owned();
    fixture.git(&["branch", "base"]);
    fixture.commit("second");
    let head = fixture
        .git(&["rev-parse", "--verify", "HEAD"])
        .trim()
        .to_owned();
    assert_ne!(first, head);
    let hooks = fixture.repo.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    fs::write(
        hooks.join("post-checkout"),
        b"#!/bin/sh\necho hook > hook-fired\n",
    )
    .unwrap();
    fs::write(
        hooks.join("fsmonitor"),
        b"#!/bin/sh\necho monitor > monitor-fired\n",
    )
    .unwrap();
    let monitor = hooks.join("fsmonitor").to_string_lossy().replace('\\', "/");
    fixture.git(&["config", "core.fsmonitor", &monitor]);
    for (task, reference, expected, content) in [
        ("head", "HEAD", head.as_str(), b"second".as_slice()),
        ("base", "base", first.as_str(), b"first".as_slice()),
    ] {
        let expected_path = root.task_path(&"d".parse().unwrap(), task).unwrap();
        let result = workcell_git::populate(
            Fixture::empty(&root, task),
            &fixture.repo,
            reference,
            &fixture.runner,
            fixture.hooks(),
            Duration::from_secs(10),
        );
        let copied = result.unwrap_or_else(|error| {
            panic!(
                "populate {task} failed: {error:?}; metadata={}, tracked={}",
                expected_path.join(".git").exists(),
                expected_path.join("tracked").exists()
            )
        });
        assert_eq!(copied.base_commit(), expected);
        assert_eq!(fs::read(copied.path().join("tracked")).unwrap(), content);
        assert!(!copied.path().join("hook-fired").exists());
        assert!(!copied.path().join("monitor-fired").exists());
    }
    assert!(!fixture.repo.join("hook-fired").exists());
    assert!(!fixture.repo.join("monitor-fired").exists());
}

#[test]
fn filters_invalid_base_and_prepopulated_targets_refuse_without_overwriting() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let empty = Fixture::empty(&root, "invalid-ref");
    let target = empty.path().to_owned();
    assert!(
        workcell_git::populate(
            empty,
            &fixture.repo,
            "--not-a-ref",
            &fixture.runner,
            fixture.hooks(),
            Duration::from_secs(10)
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    let empty = Fixture::empty(&root, "collision");
    let target = empty.path().to_owned();
    fs::write(target.join("marker"), b"preserve").unwrap();
    assert!(
        workcell_git::populate(
            empty,
            &fixture.repo,
            "HEAD",
            &fixture.runner,
            fixture.hooks(),
            Duration::from_secs(10)
        )
        .is_err()
    );
    assert_eq!(fs::read(target.join("marker")).unwrap(), b"preserve");
    assert!(!target.join(".git").exists());
    fixture.git(&[
        "config",
        "filter.fixture.smudge",
        "echo filter > filter-fired",
    ]);
    let empty = Fixture::empty(&root, "filter");
    let target = empty.path().to_owned();
    assert!(matches!(
        workcell_git::populate(
            empty,
            &fixture.repo,
            "HEAD",
            &fixture.runner,
            fixture.hooks(),
            Duration::from_secs(10)
        ),
        Err(workcell_git::Error::UnsupportedRepository)
    ));
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    assert!(!fixture.repo.join("filter-fired").exists());
}

#[test]
fn symlink_and_gitlink_tree_entries_are_refused_before_target_mutation() {
    for mode in ["120000", "160000"] {
        let fixture = Fixture::new();
        let root = fixture.root();
        let object = if mode == "120000" {
            fs::write(fixture.repo.join("link-content"), b"../outside").unwrap();
            fixture
                .git(&["hash-object", "-w", "--", "link-content"])
                .trim()
                .to_owned()
        } else {
            fixture
                .git(&["rev-parse", "--verify", "HEAD"])
                .trim()
                .to_owned()
        };
        fixture.git(&[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("{mode},{object},unsafe-entry"),
        ]);
        fixture.git(&["commit", "--quiet", "-m", "unsafe tree fixture"]);
        let empty = Fixture::empty(&root, "unsafe-tree");
        let path = empty.path().to_owned();
        assert!(matches!(
            workcell_git::populate(
                empty,
                &fixture.repo,
                "HEAD",
                &fixture.runner,
                fixture.hooks(),
                Duration::from_secs(10)
            ),
            Err(workcell_git::Error::UnsafeTree)
        ));
        assert_eq!(fs::read_dir(&path).unwrap().count(), 0);
    }
}

#[test]
fn unsupported_long_git_destination_is_preserved_without_mutation() {
    let fixture = Fixture::new();
    let base_len = fixture.path.as_os_str().to_string_lossy().encode_utf16().count();
    let cells = "c".repeat(80usize.saturating_sub(base_len).max(5));
    fs::create_dir(fixture.path.join(&cells)).unwrap();
    let root = WorkcellRoot::open(&fixture.path, &cells.parse().unwrap()).unwrap();
    let domain = "d".repeat(64).parse().unwrap();
    let task = "t".repeat(128);
    let empty = root.create_empty(&domain, &task).unwrap();
    let target = empty.path().to_owned();
    assert!(target.as_os_str().to_string_lossy().encode_utf16().count() > 260);
    let outcome = workcell_git::populate(
        empty,
        &fixture.repo,
        "HEAD",
        &fixture.runner,
        fixture.hooks(),
        Duration::from_secs(10),
    );
    assert!(matches!(
        outcome,
        Err(workcell_git::Error::UnsupportedRepository)
    ));
    assert_eq!(fs::read_dir(target).unwrap().count(), 0);
    assert!(!fixture.repo.join(".git/worktrees").exists());
}

#[test]
fn replacement_refs_cannot_change_the_resolved_base_content() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let original = fixture
        .git(&["rev-parse", "--verify", "HEAD"])
        .trim()
        .to_owned();
    fixture.commit("replacement");
    let replacement = fixture
        .git(&["rev-parse", "--verify", "HEAD"])
        .trim()
        .to_owned();
    fixture.git(&["replace", &original, &replacement]);
    // Establish that the fixture actually has an active replacement mapping.
    assert_eq!(
        fixture.git(&["show", &format!("{original}:tracked")]),
        "replacement"
    );
    let copied = workcell_git::populate(
        Fixture::empty(&root, "replacement"),
        &fixture.repo,
        &original,
        &fixture.runner,
        fixture.hooks(),
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(copied.base_commit(), original);
    assert_eq!(fs::read(copied.path().join("tracked")).unwrap(), b"first");
}

#[test]
fn case_colliding_tree_paths_are_rejected_before_checkout() {
    let fixture = Fixture::new();
    let root = fixture.root();
    let object = fixture
        .git(&["rev-parse", "HEAD:tracked"])
        .trim()
        .to_owned();
    for name in ["Case", "case"] {
        fixture.git(&[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("100644,{object},{name}"),
        ]);
    }
    fixture.git(&["commit", "--quiet", "-m", "case collision"]);
    let tree = fixture.git(&["ls-tree", "--name-only", "HEAD"]);
    assert!(tree.lines().any(|line| line == "Case"));
    assert!(tree.lines().any(|line| line == "case"));
    let empty = Fixture::empty(&root, "case-collision");
    let path = empty.path().to_owned();
    let outcome = workcell_git::populate(
        empty,
        &fixture.repo,
        "HEAD",
        &fixture.runner,
        fixture.hooks(),
        Duration::from_secs(10),
    );
    match outcome {
        Err(workcell_git::Error::UnsafeTree) => (),
        Err(error) => panic!("unexpected refusal: {error:?}"),
        Ok(_) => panic!("colliding tree was accepted"),
    }
    assert_eq!(fs::read_dir(path).unwrap().count(), 0);
}
