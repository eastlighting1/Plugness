//! Bounded, process-resident Rule Builder evidence cache for Reader preparation.
//! A hit still hashes every previously consumed input and rechecks extension
//! contents. Directory inventory prevents newly added/deleted inputs being hidden.
use crate::config_publish::Checked;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::SystemTime,
};
type Stamp = (u64, Option<SystemTime>, bool);
pub(crate) type Inventory = BTreeMap<PathBuf, Stamp>;
struct Entry {
    inventory: Inventory,
    checked: Arc<Checked>,
}
static CACHE: OnceLock<Mutex<BTreeMap<(PathBuf, PathBuf), Entry>>> = OnceLock::new();
const MAX_ROOTS: usize = 8;
const MAX_ENTRIES: usize = 50_000;

pub(crate) fn inventory(root: &Path, bundle: &Path) -> Option<Inventory> {
    fn visit(root: &Path, directory: &Path, result: &mut Inventory) -> Option<()> {
        for entry in fs::read_dir(directory).ok()? {
            let entry = entry.ok()?;
            let path = entry.path();
            let relative = path.strip_prefix(root).ok()?;
            if relative.starts_with(".git")
                || relative.starts_with(".plugness/state")
                || relative.starts_with(".plugness/golden")
            {
                continue;
            }
            let meta = fs::symlink_metadata(&path).ok()?;
            // A linked subtree has no safely bounded discovery stamp. Compile
            // normally instead of promising freshness for an unseen target.
            if meta.file_type().is_symlink() || result.len() >= MAX_ENTRIES {
                return None;
            }
            result.insert(
                path.clone(),
                (meta.len(), meta.modified().ok(), meta.is_dir()),
            );
            if meta.is_dir() {
                visit(root, &path, result)?;
            }
        }
        Some(())
    }
    let mut result = Inventory::new();
    visit(root, root, &mut result)?;
    for name in [
        "frontends.lock",
        "hosts/claude.yaml",
        "hosts/codex.yaml",
        "plugness-frontend-yaml",
        "plugness-frontend-onto",
        "plugness-frontend-yaml.exe",
        "plugness-frontend-onto.exe",
    ] {
        let path = bundle.join(name);
        match fs::metadata(&path) {
            Ok(meta) => {
                result.insert(path, (meta.len(), meta.modified().ok(), meta.is_dir()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
    }
    Some(result)
}
pub(crate) fn get(root: &Path, bundle: &Path) -> Option<Arc<Checked>> {
    let current = inventory(root, bundle)?;
    let key = (root.to_owned(), bundle.to_owned());
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    let entry = cache.get(&key)?;
    if entry.inventory != current
        || entry
            .checked
            .recheck(|_, b| std::str::from_utf8(b).is_ok() && !b.contains(&0))
            .is_err()
    {
        cache.remove(&key);
        return None;
    }
    Some(Arc::clone(&entry.checked))
}
pub(crate) fn put(root: &Path, bundle: &Path, before: Option<Inventory>, checked: Arc<Checked>) {
    let Some(before) = before else { return };
    if inventory(root, bundle).as_ref() != Some(&before) {
        return;
    }
    let Ok(mut cache) = CACHE.get_or_init(Default::default).lock() else {
        return;
    };
    if cache.len() >= MAX_ROOTS {
        cache.clear();
    }
    cache.insert(
        (root.to_owned(), bundle.to_owned()),
        Entry {
            inventory: before,
            checked,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        collections::BTreeSet,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn checked(root: &Path) -> Arc<Checked> {
        let path = "config.json".parse().unwrap();
        let result = crate::config_publish::check(
            crate::config_load::Request {
                project_root: root,
                source: crate::config_load::Source::DirectIr(&path),
                core_version: "0.1.0",
                compile_options: json!({}),
                limits: Default::default(),
                max_source_bytes: 1024 * 1024,
            },
            &BTreeSet::new(),
            &Default::default(),
            None,
            crate::extension_code::Limits {
                max_entries: 10,
                max_bytes: 1024,
            },
            |_, _| true,
        )
        .unwrap();
        let crate::config_publish::Check::Ready(checked) = result else {
            panic!("fixture rejected")
        };
        Arc::from(checked)
    }
    // verifies: DR-RDR-09 DR-RDR-17
    #[test]
    fn checked_cache_rehashes_sources_and_detects_discovered_files_without_activation() {
        let root = Root(std::env::temp_dir().join(format!(
            "reader-sources-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        fs::create_dir(&root.0).unwrap();
        let root_path = root.0.canonicalize().unwrap();
        let data = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]});
        fs::write(
            root_path.join("config.json"),
            serde_json::to_vec(&data).unwrap(),
        )
        .unwrap();
        let item = checked(&root_path);
        put(
            &root_path,
            &root_path,
            inventory(&root_path, &root_path),
            Arc::clone(&item),
        );
        let before = crate::reader_metrics::snapshot();
        assert!(Arc::ptr_eq(&item, &get(&root_path, &root_path).unwrap()));
        assert_eq!(crate::reader_metrics::snapshot().source - before.source, 1);
        assert!(!root_path.join(".plugness/state/active.json").exists());
        fs::write(root_path.join("new.yaml"), b"not valid config").unwrap();
        assert!(get(&root_path, &root_path).is_none());
        fs::remove_file(root_path.join("new.yaml")).unwrap();
        put(
            &root_path,
            &root_path,
            inventory(&root_path, &root_path),
            Arc::clone(&item),
        );
        // Preserve size and mtime: hashing, rather than metadata alone, detects it.
        let source = root_path.join("config.json");
        let stamp = fs::metadata(&source).unwrap().modified().unwrap();
        let bytes = fs::read(&source).unwrap();
        let replacement = String::from_utf8(bytes).unwrap().replace("\"m\"", "\"n\"");
        fs::write(&source, replacement).unwrap();
        fs::File::options()
            .write(true)
            .open(&source)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(stamp))
            .unwrap();
        assert!(get(&root_path, &root_path).is_none());
        assert!(!root_path.join(".plugness/state/active.json").exists());
    }
}
