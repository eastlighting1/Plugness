//! Diagnostic observations, never an authorization substitute for a Trail write.
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
static OBSERVED: OnceLock<Mutex<BTreeMap<(PathBuf, String), bool>>> = OnceLock::new();
fn root(database: &str) -> Option<&Path> {
    Path::new(database).parent()?.parent()?.parent()
}
pub(crate) fn observe(database: Option<&str>, domain: &DomainId, committed: bool) {
    let Some(root) = database.and_then(root) else {
        return;
    };
    if let Ok(mut states) = OBSERVED.get_or_init(Default::default).lock() {
        if (states.len() < 1024 || states.contains_key(&(root.to_owned(), domain.as_str().into())))
            && states.insert((root.to_owned(), domain.as_str().into()), committed)
                == Some(committed)
        {
            return;
        }
    }
    // Disk-full/read-only may also prevent this diagnostic. Same-process state
    // remains available; another process must report unknown rather than invent
    // a successful write when neither source supplies an observation.
    let path = root.join(format!(
        ".plugness/state/trail-health-{}.json",
        domain.as_str()
    ));
    let bytes = serde_json::to_vec(
        &json!({"schema":1,"domain":domain.as_str(),"last_write_committed":committed}),
    );
    if let Ok(bytes) = bytes {
        if let (Some(parent), Some(name)) =
            (path.parent(), path.file_name().and_then(|n| n.to_str()))
        {
            if let Ok(directory) =
                plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(parent))
            {
                let _ = directory.replace_file(name, &bytes);
            }
        }
    }
}
pub fn inspect(root: &Path, domain: &DomainId) -> Value {
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(_) => {
            return json!({"state":"unavailable","trail_unavailable":true,"reason":"project_unreadable"});
        }
    };
    let database = root.join(crate::sqlite_store::PATH);
    if database.exists()
        && crate::sqlite_store::Store::open_readonly(&root, domain, Default::default()).is_err()
    {
        return json!({"state":"unavailable","trail_unavailable":true,"reason":"store_unreadable"});
    }
    let memory = OBSERVED
        .get()
        .and_then(|m| m.lock().ok())
        .and_then(|m| m.get(&(root.clone(), domain.as_str().into())).copied());
    let value = memory.or_else(|| {
        let path: plugness_types::ProjectPath =
            format!(".plugness/state/trail-health-{}.json", domain.as_str())
                .parse()
                .ok()?;
        let bytes = crate::apply_backup::observe(&root, &path, 4096).ok()??;
        let value = plugness_ir::document::parse_unique_json(&bytes).ok()?;
        if value["schema"] != 1 || value["domain"] != domain.as_str() {
            return None;
        }
        value["last_write_committed"].as_bool()
    });
    match value {
        Some(true) => {
            json!({"state":"last_write_succeeded","trail_unavailable":false,"reason":"committed_append_observed","current_writability":"not_probed"})
        }
        Some(false) => {
            json!({"state":"unavailable","trail_unavailable":true,"reason":"append_failed"})
        }
        None => {
            json!({"state":"unknown","trail_unavailable":null,"reason":"no_committed_write_observation"})
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failure_is_observed_and_only_a_committed_append_clears_it() {
        let path = std::env::temp_dir().join(format!(
            "plugness-trail-health-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        let domain = "default".parse().unwrap();
        let mut store =
            crate::sqlite_store::Store::open(&path, &domain, Default::default()).unwrap();
        assert_eq!(inspect(&path, &domain)["state"], "unknown");
        store
            .connection
            .execute_batch("PRAGMA query_only=ON")
            .unwrap();
        let event = plugness_ir::trail_record::Event {
            kind: "host_event".into(),
            time: 1,
            session: None,
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: json!({}),
        };
        assert!(store.append_masked_event(&domain, &event).is_err());
        assert_eq!(inspect(&path, &domain)["trail_unavailable"], true);
        store
            .connection
            .execute_batch("PRAGMA query_only=OFF")
            .unwrap();
        store.append_masked_event(&domain, &event).unwrap();
        assert_eq!(inspect(&path, &domain)["trail_unavailable"], false);
        let marker: Value = serde_json::from_slice(
            &std::fs::read(path.join(".plugness/state/trail-health-default.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(marker["last_write_committed"], true);
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}
