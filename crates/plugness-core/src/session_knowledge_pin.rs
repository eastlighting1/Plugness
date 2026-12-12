//! A startup owns only its newly inserted pin. The private per-session lock
//! serializes concurrent first hooks until attachment succeeds or rolls back.
//! Process death releases the lock but conservatively retains its orphan pin;
//! recovery must establish that no startup/attempt can resume before removing it.
use crate::sqlite_store::Store;
use plugness_types::DomainId;
use rusqlite::params;
use std::path::Path;

pub(crate) struct StartupPin {
    store: Store,
    domain: DomainId,
    session: String,
    version: i64,
    created: bool,
    _lock: plugness_platform::PrivateLock,
}
impl StartupPin {
    pub(crate) fn acquire(
        root: &Path,
        domain: &DomainId,
        session: &str,
        version: i64,
    ) -> Result<Self, &'static str> {
        let path = crate::private_state::directory(root, ".plugness/state/knowledge-startup")
            .map_err(|_| "index_pin_lock_failed")?;
        let directory =
            plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(&path))
                .map_err(|_| "index_pin_lock_failed")?;
        let key = plugness_ir::canonical::sha256_hex(
            format!("{}\0{session}", domain.as_str()).as_bytes(),
        );
        let lock = directory
            .lock_file(&format!("{key}.lock"))
            .map_err(|_| "index_pin_busy")?;
        let store = Store::open(root, domain, Default::default()).map_err(|_| "index_missing")?;
        let created = store.connection.execute(
            "INSERT INTO knowledge_pins(domain,session,version) VALUES(?1,?2,?3) ON CONFLICT(domain,session) DO NOTHING",
            params![domain.as_str(), session, version],
        ).map_err(|_| "index_missing")? == 1;
        let guard = Self {
            store,
            domain: domain.clone(),
            session: session.into(),
            version,
            created,
            _lock: lock,
        };
        crate::knowledge_index::pin(&guard.store, domain, session, version)?;
        Ok(guard)
    }
    pub(crate) fn commit(&mut self) {
        self.created = false;
    }
}
impl Drop for StartupPin {
    fn drop(&mut self) {
        if self.created {
            // Keep a live attachment if later startup cleanup could not stop it.
            // A failed cleanup never makes a still-used index collectible.
            let _ = self.store.connection.execute(
                "DELETE FROM knowledge_pins WHERE domain=?1 AND session=?2 AND version=?3 AND NOT EXISTS(SELECT 1 FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.session_id=?2 AND t.state IN ('claimed','running','waiting','checking','reconcile','cancelling'))",
                params![self.domain.as_str(), self.session, self.version],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_start_releases_only_owned_pin_and_serializes_first_hooks() {
        let mut entropy = [0u8; 16];
        getrandom::fill(&mut entropy).unwrap();
        let root = std::env::temp_dir().join(format!(
            "plugness-start-pin-{}",
            plugness_ir::canonical::sha256_hex(&entropy)
        ));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let domain: DomainId = "default".parse().unwrap();
        let store = Store::open(&root, &domain, Default::default()).unwrap();
        store.connection.execute("INSERT INTO knowledge_versions(domain,name,version,index_id,documents,chunks,created) VALUES('default','docs',1,'index',0,0,0)", []).unwrap();
        let count = || {
            store
                .connection
                .query_row("SELECT COUNT(*) FROM knowledge_pins", [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap()
        };
        let guard = StartupPin::acquire(&root, &domain, "fresh", 1).unwrap();
        assert_eq!(count(), 1);
        let mut retention = Store::open(&root, &domain, Default::default()).unwrap();
        assert!(crate::knowledge_index::drop_version(&mut retention, &domain, 1, 1).is_err());
        assert!(matches!(
            StartupPin::acquire(&root, &domain, "fresh", 1),
            Err("index_pin_busy")
        ));
        drop(guard); // claim/setup failure before an attempt is attached
        assert_eq!(count(), 0);
        let mut guard = StartupPin::acquire(&root, &domain, "fresh", 1).unwrap();
        guard.commit();
        drop(guard);
        assert_eq!(count(), 1);
        let active = StartupPin::acquire(&root, &domain, "active", 1).unwrap();
        retention
            .attach_headless(
                &domain,
                &crate::session_headless::Attach {
                    task: "active-task",
                    blueprint: &"main".parse().unwrap(),
                    session: "active",
                    attempt: "active-attempt",
                    host: "claude",
                    fingerprint: &"a".repeat(64).parse().unwrap(),
                    clock: 1,
                    live_revision: 0,
                },
            )
            .unwrap();
        drop(active);
        assert_eq!(count(), 2, "a live attachment survives failed cleanup");
        drop(StartupPin::acquire(&root, &domain, "fresh", 1).unwrap());
        assert_eq!(
            count(),
            2,
            "a later failed start cannot remove a preexisting pin"
        );
        assert!(matches!(
            StartupPin::acquire(&root, &domain, "fresh", 2),
            Err("immutable_start_value")
        ));
        assert_eq!(count(), 2);
    }
}
