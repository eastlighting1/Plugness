use plugness_core::workcell_diff;
use serde_json::Value;
use std::{fs, path::PathBuf};
#[cfg(target_os = "linux")]
#[test]
fn host_created_nested_directories_are_read_without_following_links() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let root = std::env::temp_dir().join(format!("plugness-diff-nested-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    let baseline = workcell_diff::capture(&root, 65536).unwrap();
    fs::create_dir(root.join("generated")).unwrap();
    fs::set_permissions(root.join("generated"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(root.join("generated/result"), b"actual output").unwrap();
    let bytes = workcell_diff::copy(&root, &baseline, 65536).unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(
        value["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["path"] == "generated/result")
    );
    symlink(root.join("generated"), root.join("escape")).unwrap();
    assert!(workcell_diff::capture(&root, 65536).is_err());
    fs::remove_file(root.join("escape")).unwrap();
    fs::remove_dir_all(&root).unwrap();
}
#[test]
fn copy_diff_preserves_old_new_and_binary_bytes_and_empty_is_zero() {
    let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/diff-tests");
    fs::create_dir_all(&parent).unwrap();
    let parent = parent.canonicalize().unwrap();
    let root = parent.join(format!("copy-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("deleted"), b"old").unwrap();
    fs::write(root.join("binary"), [0, 255]).unwrap();
    let baseline = workcell_diff::capture(&root, 65536).unwrap();
    let checkpoint = baseline.encode().unwrap();
    let restored = workcell_diff::Baseline::decode(&checkpoint, 65536).unwrap();
    assert_eq!(restored.encode().unwrap(), checkpoint);
    assert!(workcell_diff::Baseline::decode(&checkpoint, 1).is_err());
    let mut corrupt: Value = serde_json::from_slice(&checkpoint).unwrap();
    corrupt["entries"][0]["contentHex"] = serde_json::json!("0000");
    assert!(
        workcell_diff::Baseline::decode(&plugness_ir::canonical::to_vec(&corrupt).unwrap(), 65536)
            .is_err()
    );
    assert!(
        workcell_diff::copy(&root, &baseline, 65536)
            .unwrap()
            .is_empty()
    );
    fs::remove_file(root.join("deleted")).unwrap();
    fs::write(root.join("binary"), [255, 0, 1]).unwrap();
    fs::write(root.join("added"), b"new").unwrap();
    let bytes = workcell_diff::copy(&root, &baseline, 65536).unwrap();
    assert_eq!(workcell_diff::copy(&root, &restored, 65536).unwrap(), bytes);
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    let changes = value["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 3);
    let deleted = changes.iter().find(|v| v["path"] == "deleted").unwrap();
    assert_eq!(deleted["before"]["contentHex"], "6f6c64");
    assert!(deleted["after"].is_null());
    let binary = changes.iter().find(|v| v["path"] == "binary").unwrap();
    assert_eq!(binary["before"]["contentHex"], "00ff");
    assert_eq!(binary["after"]["contentHex"], "ff0001");
    assert!(workcell_diff::copy(&root, &baseline, 5).is_err());
    assert!(root.join("binary").exists());
    assert_eq!(root.parent(), Some(parent.as_path()));
    fs::remove_dir_all(root).unwrap();
}
