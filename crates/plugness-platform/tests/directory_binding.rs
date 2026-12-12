#![cfg(windows)]
use plugness_platform::DirectoryBinding;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
#[test]
fn source_handle_denies_write_rename_and_multiple_links() {
    use std::io::Read;
    let fixture = Fixture::new();
    let path = fixture.0.join("source");
    fs::write(&path, b"source").unwrap();
    let parent = DirectoryBinding::open(&fixture.0).unwrap();
    let mut source = parent.open_source_file("source").unwrap();
    assert!(fs::OpenOptions::new().write(true).open(&path).is_err());
    assert!(fs::rename(&path, fixture.0.join("moved")).is_err());
    let mut bytes = Vec::new();
    source.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"source");
    drop(source);
    fs::hard_link(&path, fixture.0.join("alias")).unwrap();
    assert!(parent.open_source_file("source").is_err());
    assert!(parent.open_source_file("alias").is_err());
    fs::remove_file(fixture.0.join("alias")).unwrap();
    fs::rename(&path, fixture.0.join("moved")).unwrap();
    fs::create_dir(fixture.0.join("directory")).unwrap();
    assert!(parent.open_source_file("directory").is_err());
}
#[test]
fn workcell_files_are_exclusive_protected_and_non_overwriting() {
    use std::io::Write;
    let fixture = Fixture::new();
    let parent = DirectoryBinding::open(&fixture.0).unwrap();
    let mut file = parent.create_workcell_file("target").unwrap();
    file.write_all(b"preserved").unwrap();
    file.sync_all().unwrap();
    assert!(parent.open_source_file("target").is_err());
    drop(file);
    assert!(
        matches!(parent.create_workcell_file("target"), Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(fixture.0.join("target")).unwrap(), b"preserved");
    let output = std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", r#"
$ErrorActionPreference = 'Stop'
$sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$acl = [System.IO.File]::GetAccessControl($env:PLUGNESS_TEST_WORKCELL_FILE)
if (!$acl.AreAccessRulesProtected -or $acl.GetOwner([System.Security.Principal.SecurityIdentifier]).Value -ne $sid) { throw 'owner/protection mismatch' }
$rules = @($acl.GetAccessRules($true, $true, [System.Security.Principal.SecurityIdentifier]))
if ($rules.Count -ne 2) { throw 'unexpected rule count' }
foreach ($rule in $rules) {
 if ($rule.IsInherited -or $rule.IdentityReference.Value -notin @($sid, 'S-1-5-18') -or $rule.AccessControlType -ne 'Allow' -or $rule.FileSystemRights -ne 'FullControl' -or $rule.InheritanceFlags -ne 'None') { throw 'unexpected ACL grant' }
}
"#]).env("PLUGNESS_TEST_WORKCELL_FILE", fixture.0.join("target")).output().unwrap();
    assert!(
        output.status.success(),
        "file ACL assertion failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for name in ["../target", "NUL.txt", "x:ads", "a/b", "."] {
        assert!(parent.create_workcell_file(name).is_err());
        assert!(parent.open_source_file(name).is_err());
    }
}
#[test]
#[ignore = "requires Windows symbolic-link creation permission; run explicitly outside sandbox"]
fn source_file_reparse_point_is_refused() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("target"), b"target").unwrap();
    std::os::windows::fs::symlink_file(fixture.0.join("target"), fixture.0.join("link")).unwrap();
    let parent = DirectoryBinding::open(&fixture.0).unwrap();
    assert!(parent.open_source_file("link").is_err());
    assert!(parent.create_workcell_file("link").is_err());
}
#[test]
fn workcell_child_create_verify_inherit_and_preserve_existing() {
    let fixture = Fixture::new();
    let parent = DirectoryBinding::open(&fixture.0).unwrap();
    let child = parent.create_workcell_child("task-1").unwrap();
    let marker = child.path().join("marker");
    fs::write(&marker, b"preserve").unwrap();
    assert!(
        matches!(parent.create_workcell_child("task-1"), Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(&marker).unwrap(), b"preserve");
    drop(child);
    drop(parent.open_workcell_child("task-1").unwrap());
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", r#"
$ErrorActionPreference = 'Stop'
$sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$dir = [System.IO.Directory]::GetAccessControl($env:PLUGNESS_TEST_WORKCELL)
if (!$dir.AreAccessRulesProtected -or $dir.GetOwner([System.Security.Principal.SecurityIdentifier]).Value -ne $sid) { throw 'owner/protection mismatch' }
$file = [System.IO.File]::GetAccessControl([System.IO.Path]::Combine($env:PLUGNESS_TEST_WORKCELL, 'marker'))
foreach ($acl in @($dir, $file)) {
 $rules = @($acl.GetAccessRules($true, $true, [System.Security.Principal.SecurityIdentifier]))
 if ($rules.Count -ne 2) { throw 'unexpected rule count' }
 foreach ($rule in $rules) {
  if ($rule.IdentityReference.Value -notin @($sid, 'S-1-5-18') -or $rule.AccessControlType -ne 'Allow' -or $rule.FileSystemRights -ne 'FullControl') { throw 'unexpected ACL grant' }
 }
}
foreach ($rule in $file.GetAccessRules($true, $true, [System.Security.Principal.SecurityIdentifier])) { if (!$rule.IsInherited) { throw 'missing inheritance' } }
"#])
        .env("PLUGNESS_TEST_WORKCELL", fixture.0.join("task-1"))
        .output().unwrap();
    assert!(
        output.status.success(),
        "ACL fixture assertion failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
#[test]
fn workcell_child_rejects_broad_existing_and_bad_names_without_changes() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("broad")).unwrap();
    let parent = DirectoryBinding::open(&fixture.0).unwrap();
    assert!(parent.open_workcell_child("broad").is_err());
    for name in [
        "",
        ".",
        "..",
        "a/b",
        "a\\b",
        "token:ads",
        "CON.txt",
        "bad.",
        "bad ",
        "a\u{7f}",
    ] {
        assert!(parent.create_workcell_child(name).is_err());
        assert!(parent.open_workcell_child(name).is_err());
    }
    assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1);
}
#[test]
fn workcell_child_create_under_long_bound_parent() {
    let fixture = Fixture::new();
    let mut path = fs::canonicalize(&fixture.0).unwrap();
    for _ in 0..8 {
        path.push("long-directory-component-0123456789");
    }
    fs::create_dir_all(&path).unwrap();
    let parent = DirectoryBinding::open(&path).unwrap();
    let child = parent.create_workcell_child("task").unwrap();
    assert!(child.path().as_os_str().len() > 260);
    use std::io::{Read, Write};
    let mut file = child.create_workcell_file("long-file").unwrap();
    file.write_all(b"long bytes").unwrap();
    drop(file);
    let mut bytes = Vec::new();
    child
        .open_source_file("long-file")
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(bytes, b"long bytes");
    drop(child);
    drop(parent.open_workcell_child("task").unwrap());
}
#[test]
#[ignore = "requires Windows junction creation permission; run explicitly outside sandbox"]
fn rejects_junction_final_and_ancestor_without_following_target() {
    let fixture = Fixture::new();
    let outside = Fixture::new();
    fs::create_dir(outside.0.join("child")).unwrap();
    let link = fixture.0.join("junction");
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", "New-Item -ItemType Junction -Path $env:PLUGNESS_TEST_JUNCTION_LINK -Target $env:PLUGNESS_TEST_JUNCTION_TARGET -ErrorAction Stop | Out-Null"])
        .env("PLUGNESS_TEST_JUNCTION_LINK", &link)
        .env("PLUGNESS_TEST_JUNCTION_TARGET", &outside.0)
        .output().unwrap();
    assert!(output.status.success(), "junction fixture creation failed");
    let final_rejected = DirectoryBinding::open(&link).is_err();
    let ancestor_rejected = DirectoryBinding::open(&link.join("child")).is_err();
    fs::remove_dir(&link).unwrap();
    assert!(final_rejected && ancestor_rejected);
    assert!(outside.0.join("child").is_dir());
}
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "plugness-binding-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn ordinary_directory_is_pinned_without_private_acl_requirement() {
    let fixture = Fixture::new();
    let parent = fixture.0.join("parent");
    let child = parent.join("child");
    fs::create_dir_all(&child).unwrap();
    let binding = DirectoryBinding::open(&child).unwrap();
    assert_eq!(binding.path(), fs::canonicalize(&child).unwrap());
    assert!(binding.path().to_string_lossy().starts_with(r"\\?\"));
    assert!(fs::rename(&child, parent.join("moved")).is_err());
    assert!(fs::rename(&parent, fixture.0.join("moved-parent")).is_err());
    drop(binding);
    fs::rename(&child, parent.join("moved")).unwrap();
    fs::rename(&parent, fixture.0.join("moved-parent")).unwrap();
}
#[test]
fn long_existing_descendant_uses_internal_verbatim_paths() {
    let fixture = Fixture::new();
    let mut child = fs::canonicalize(&fixture.0).unwrap();
    for _ in 0..8 {
        child.push("long-directory-component-0123456789");
    }
    fs::create_dir_all(&child).unwrap();
    assert!(child.as_os_str().len() > 260);
    let binding = DirectoryBinding::open(&child).unwrap();
    assert_eq!(binding.path(), fs::canonicalize(&child).unwrap());
    drop(binding);
    let unprefixed = child.to_str().unwrap().strip_prefix(r"\\?\").unwrap();
    drop(DirectoryBinding::open(Path::new(unprefixed)).unwrap());
}
#[test]
fn rejects_namespaces_traversal_files_and_missing_directories() {
    for path in [
        r"relative",
        r"\\server\share\dir",
        r"\\?\UNC\server\share\dir",
        r"\\.\C:\dir",
        r"\\?\C:\a\..\b",
        r"C:\a\CON.txt",
        r"C:\a\bad.",
        r"C:\a\bad ",
        r"C:\a:stream",
    ] {
        assert!(DirectoryBinding::open(Path::new(path)).is_err(), "{path}");
    }
    let fixture = Fixture::new();
    let file = fixture.0.join("file");
    fs::write(&file, b"fixture").unwrap();
    assert!(DirectoryBinding::open(&file).is_err());
    assert!(DirectoryBinding::open(&fixture.0.join("missing")).is_err());
}

#[test]
fn ordinary_source_directory_pins_without_private_acl_assertion() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("ordinary")).unwrap();
    fs::write(fixture.0.join("ordinary/file"), b"content").unwrap();
    let parent = DirectoryBinding::open(&fixture.0).unwrap();
    let child = parent.open_source_directory("ordinary").unwrap();
    assert!(child.open_source_file("file").is_ok());
    assert!(fs::rename(fixture.0.join("ordinary"), fixture.0.join("moved")).is_err());
    assert!(parent.open_source_directory("../ordinary").is_err());
    drop(child);
    fs::rename(fixture.0.join("ordinary"), fixture.0.join("moved")).unwrap();
}
