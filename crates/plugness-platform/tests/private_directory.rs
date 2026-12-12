//! Native Windows handle/ACL tests; no daemon token or other-user claim.
#![cfg(windows)]

use plugness_platform::PrivateDirectory;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-private-directory-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // This directory was exclusively created by this fixture. Junctions
        // created below are removed explicitly before ordinary tree cleanup.
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn creates_reopens_and_reads_private_children_without_overwriting() {
    let fixture = Fixture::new();
    let path = fixture.0.join("private");
    let directory = PrivateDirectory::create(&path).unwrap();
    assert_eq!(directory.path(), path);
    let mut file = directory.create_file("operator.token").unwrap();
    file.write_all(b"synthetic-fixture").unwrap();
    file.sync_all().unwrap();
    drop(file);
    assert!(directory.create_file("operator.token").is_err());
    drop(directory);
    let directory = PrivateDirectory::open(&path).unwrap();
    let mut text = String::new();
    directory
        .open_file("operator.token")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "synthetic-fixture");
    assert!(directory.open_file("missing").is_err());
    assert!(PrivateDirectory::create(&path).is_err());
}

#[test]
fn retained_directory_and_ancestor_handles_block_rename_until_drop() {
    let fixture = Fixture::new();
    let parent = fixture.0.join("ancestor");
    fs::create_dir(&parent).unwrap();
    let path = parent.join("private");
    let directory = PrivateDirectory::create(&path).unwrap();
    let moved = parent.join("renamed");
    let parent_moved = fixture.0.join("ancestor-renamed");
    assert!(fs::rename(&path, &moved).is_err());
    assert!(fs::rename(&parent, &parent_moved).is_err());
    assert!(path.is_dir());
    drop(directory);
    fs::rename(&path, &moved).unwrap();
    fs::rename(&parent, &parent_moved).unwrap();
    assert!(parent_moved.join("renamed").is_dir());
}

#[test]
fn broad_acl_and_ambiguous_child_names_are_rejected() {
    let fixture = Fixture::new();
    let broad = fixture.0.join("broad");
    fs::create_dir(&broad).unwrap();
    // Explicit well-known Everyone SID avoids localized account names.
    let output = Command::new("icacls.exe")
        .arg(&broad)
        .args(["/grant", "*S-1-1-0:(OI)(CI)F"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "failed to prepare broad ACL fixture"
    );
    assert!(PrivateDirectory::open(&broad).is_err());
    let directory = PrivateDirectory::create(&fixture.0.join("private")).unwrap();
    for name in [
        "",
        ".",
        "..",
        "../escape",
        "..\\escape",
        "nested/file",
        "nested\\file",
        "token:stream",
        "C:\\escape",
        "CON",
        "token.",
        "token ",
    ] {
        assert!(
            directory.create_file(name).is_err(),
            "create accepted {name:?}"
        );
        assert!(directory.open_file(name).is_err(), "open accepted {name:?}");
    }
    assert!(!fixture.0.join("escape").exists());
}

#[test]
#[ignore = "requires Windows junction creation permission; run explicitly outside sandbox"]
fn junction_ancestor_is_rejected_without_creating_a_child() {
    let fixture = Fixture::new();
    let target = fixture.0.join("target");
    fs::create_dir(&target).unwrap();
    let private = PrivateDirectory::create(&target.join("existing")).unwrap();
    drop(private);
    let link = fixture.0.join("junction");
    let output = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command",
        "New-Item -ItemType Junction -Path $env:PLUGNESS_TEST_JUNCTION_LINK -Target $env:PLUGNESS_TEST_JUNCTION_TARGET -ErrorAction Stop | Out-Null"])
        .env("PLUGNESS_TEST_JUNCTION_LINK", &link)
        .env("PLUGNESS_TEST_JUNCTION_TARGET", &target)
        .output().unwrap();
    assert!(
        output.status.success(),
        "junction fixture creation failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let create_failed = PrivateDirectory::create(&link.join("new")).is_err();
    let open_failed = PrivateDirectory::open(&link.join("existing")).is_err();
    // Remove the junction itself before any assertions can unwind the fixture.
    fs::remove_dir(&link).unwrap();
    assert!(create_failed);
    assert!(open_failed);
    assert!(!target.join("new").exists());
    assert!(target.join("existing").is_dir());
}
