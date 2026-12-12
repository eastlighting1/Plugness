//! Session-bound IPC capability tokens. Secrets never implement Debug or Serialize.
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, RwLock},
};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub session: String,
    pub domain: String,
    pub blueprint: String,
    pub epoch: u64,
}
struct Entry {
    token: Zeroizing<[u8; 64]>,
    identity: Identity,
    generation: Arc<()>,
}
#[derive(Default)]
pub struct Registry {
    entries: RwLock<BTreeMap<String, Entry>>,
    project: Option<(std::path::PathBuf, plugness_types::DomainId)>,
}
pub struct Grant {
    identity: Identity,
    generation: std::sync::Weak<()>,
}
impl Grant {
    pub fn identity(&self) -> &Identity {
        &self.identity
    }
}
pub(crate) fn native_path(path: &Path) -> &Path {
    #[cfg(windows)]
    {
        if let Some(s) = path.to_str().and_then(|s| s.strip_prefix("\\\\?\\")) {
            return Path::new(s);
        }
    }
    path
}
impl Registry {
    pub fn for_project(root: &Path, domain: &plugness_types::DomainId) -> Self {
        Self {
            entries: Default::default(),
            project: Some((root.to_owned(), domain.clone())),
        }
    }
    fn persisted(&self, session: &str) -> Result<Option<Entry>, &'static str> {
        self.persisted_for(session, false)
    }
    fn persisted_for(&self, session: &str, inventory_only: bool) -> Result<Option<Entry>, &'static str> {
        let Some((root, domain)) = &self.project else {
            return Ok(None);
        };
        let name: plugness_types::Name = session.parse().map_err(|_| "ipc_unauthorized")?;
        let record =
            crate::session_record::read(root, domain, &name).map_err(|_| "ipc_unauthorized")?;
        let mut store = crate::sqlite_store::Store::open_readonly(root, domain, Default::default())
            .map_err(|_| "ipc_unauthorized")?;
        let task = record["task_id"].as_str().ok_or("ipc_unauthorized")?;
        let state = store
            .session_task(domain, task)
            .map_err(|_| "ipc_unauthorized")?;
        if !matches!(
            state.state.as_str(),
            "running" | "waiting" | "checking" | "cancelling"
        ) && !(inventory_only && state.state == "claimed") {
            return Err("ipc_unauthorized");
        }
        let active:u64=store.connection.query_row("SELECT COUNT(*) FROM attempts WHERE domain=?1 AND task_id=?2 AND session_id=?3 AND ended IS NULL",rusqlite::params![domain.as_str(),task,session],|r|r.get(0)).map_err(|_|"ipc_unauthorized")?;
        if active != 1 {
            return Err("ipc_unauthorized");
        }
        let directory = plugness_platform::PrivateDirectory::open(native_path(
            &root.join(format!(".plugness/state/sessions/{session}")),
        ))
        .map_err(|_| "ipc_unauthorized")?;
        use std::io::Read;
        let mut token = Zeroizing::new([0u8; 64]);
        let mut file = directory
            .open_file("agent.token")
            .map_err(|_| "ipc_unauthorized")?;
        if file.metadata().map_err(|_| "ipc_unauthorized")?.len() != 64 {
            return Err("ipc_unauthorized");
        }
        file.read_exact(token.as_mut())
            .map_err(|_| "ipc_unauthorized")?;
        let mut data = Vec::new();
        directory
            .open_file("agent.identity.json")
            .map_err(|_| "ipc_unauthorized")?
            .take(4097)
            .read_to_end(&mut data)
            .map_err(|_| "ipc_unauthorized")?;
        if data.len() > 4096 {
            return Err("ipc_unauthorized");
        }
        let meta: serde_json::Value =
            serde_json::from_slice(&data).map_err(|_| "ipc_unauthorized")?;
        let current_epoch:u64=store.connection.query_row("WITH RECURSIVE a(task_id,parent_task_id,epoch) AS (SELECT task_id,parent_task_id,epoch FROM tasks WHERE domain=?1 AND task_id=?2 UNION ALL SELECT t.task_id,t.parent_task_id,t.epoch FROM tasks t JOIN a ON t.task_id=a.parent_task_id WHERE t.domain=?1) SELECT epoch FROM a WHERE parent_task_id IS NULL",rusqlite::params![domain.as_str(),task],|r|r.get(0)).map_err(|_|"ipc_unauthorized")?;
        if meta["epoch"].as_u64() != Some(current_epoch) {
            return Err("ipc_unauthorized");
        }
        if meta["token_sha256"] != plugness_ir::canonical::sha256_hex(token.as_ref())
            || meta["session"] != session
            || meta["domain"] != domain.as_str()
            || meta["blueprint"] != record["blueprint"]
        {
            return Err("ipc_unauthorized");
        }
        Ok(Some(Entry {
            token,
            identity: Identity {
                session: session.into(),
                domain: domain.as_str().to_owned(),
                blueprint: record["blueprint"]
                    .as_str()
                    .ok_or("ipc_unauthorized")?
                    .into(),
                epoch: meta["epoch"].as_u64().ok_or("ipc_unauthorized")?,
            },
            generation: Arc::new(()),
        }))
    }
    /// Startup may inspect schemas before admission; it never receives an IPC
    /// Grant. A fresh persisted token/attempt/epoch check is required each time.
    pub(crate) fn authenticate_inventory(&self, session: &str, token: &str) -> Result<Identity, &'static str> {
        let entry = self.persisted_for(session, true)?.ok_or("ipc_unauthorized")?;
        if token.len() != 64 || !bool::from(entry.token.as_ref().ct_eq(token.as_bytes())) {
            return Err("ipc_unauthorized");
        }
        Ok(entry.identity)
    }
    /// Called only after session admission. The caller supplies the private Session Volume.
    /// Publication completes before the token becomes usable; replacement revokes old grants.
    pub fn issue(&self, identity: Identity, volume: &Path) -> Result<(), &'static str> {
        if identity.session.parse::<plugness_types::Name>().is_err()
            || identity.domain.parse::<plugness_types::DomainId>().is_err()
            || identity.blueprint.parse::<plugness_types::Name>().is_err()
        {
            return Err("invalid_identity");
        }
        let directory = plugness_platform::PrivateDirectory::open(native_path(volume))
            .map_err(|_| "session_volume_unavailable")?;
        let mut raw = Zeroizing::new([0u8; 32]);
        getrandom::fill(raw.as_mut()).map_err(|_| "random_unavailable")?;
        let mut token = Zeroizing::new([0u8; 64]);
        let hex = b"0123456789abcdef";
        for (i, b) in raw.iter().enumerate() {
            token[i * 2] = hex[(b >> 4) as usize];
            token[i * 2 + 1] = hex[(b & 15) as usize];
        }
        let mut entries = self.entries.write().map_err(|_| "authority_unavailable")?;
        let meta = serde_json::json!({"session":identity.session,"domain":identity.domain,"blueprint":identity.blueprint,"epoch":identity.epoch,"token_sha256":plugness_ir::canonical::sha256_hex(token.as_ref())});
        directory
            .replace_file(
                "agent.identity.json",
                &serde_json::to_vec(&meta).map_err(|_| "token_publication_failed")?,
            )
            .map_err(|_| "token_publication_failed")?;
        directory
            .replace_file("agent.token", token.as_ref())
            .map_err(|_| "token_publication_failed")?;
        entries.insert(
            identity.session.clone(),
            Entry {
                token,
                identity,
                generation: Arc::new(()),
            },
        );
        Ok(())
    }
    pub fn revoke(&self, session: &str) -> Result<(), &'static str> {
        if let Some((root, _)) = &self.project {
            session
                .parse::<plugness_types::Name>()
                .map_err(|_| "invalid_identity")?;
            let path = root.join(format!(".plugness/state/sessions/{session}"));
            let directory = plugness_platform::PrivateDirectory::open(native_path(&path))
                .map_err(|_| "authority_unavailable")?;
            directory
                .replace_file("agent.identity.json", b"{}")
                .map_err(|_| "authority_unavailable")?;
        }
        self.entries
            .write()
            .map_err(|_| "authority_unavailable")?
            .remove(session);
        Ok(())
    }
    pub fn authenticate(&self, session: &str, token: &str) -> Result<Grant, &'static str> {
        if let Some(entry) = self.persisted(session)? {
            let mut entries = self.entries.write().map_err(|_| "ipc_unauthorized")?;
            if !entries
                .get(session)
                .is_some_and(|e| bool::from(e.token.as_ref().ct_eq(entry.token.as_ref())))
            {
                entries.insert(session.into(), entry);
            }
        }
        let entries = self.entries.read().map_err(|_| "ipc_unauthorized")?;
        let e = entries.get(session).ok_or("ipc_unauthorized")?;
        if token.len() != 64 || !bool::from(e.token.as_ref().ct_eq(token.as_bytes())) {
            return Err("ipc_unauthorized");
        }
        Ok(Grant {
            identity: e.identity.clone(),
            generation: Arc::downgrade(&e.generation),
        })
    }
    pub fn authorize<T>(
        &self,
        grant: &Grant,
        f: impl FnOnce(&Identity) -> T,
    ) -> Result<T, &'static str> {
        let persisted = self.persisted(&grant.identity.session)?;
        let entries = self.entries.read().map_err(|_| "ipc_unauthorized")?;
        let e = entries
            .get(&grant.identity.session)
            .ok_or("ipc_unauthorized")?;
        if persisted.is_some_and(|p| !bool::from(p.token.as_ref().ct_eq(e.token.as_ref()))) {
            return Err("ipc_unauthorized");
        }
        if grant
            .generation
            .upgrade()
            .is_none_or(|g| !Arc::ptr_eq(&g, &e.generation))
        {
            return Err("ipc_unauthorized");
        }
        Ok(f(&e.identity))
    }
}
/// Publish a capability for an admitted session. Its epoch is derived from Ledger.
pub(crate) fn issue_session(
    root: &Path,
    store: &mut crate::sqlite_store::Store,
    domain: &plugness_types::DomainId,
    session: &str,
    blueprint: &str,
    task: &str,
) -> Result<(), &'static str> {
    let epoch:u64=store.connection.query_row("WITH RECURSIVE a(task_id,parent_task_id,epoch) AS (SELECT task_id,parent_task_id,epoch FROM tasks WHERE domain=?1 AND task_id=?2 UNION ALL SELECT t.task_id,t.parent_task_id,t.epoch FROM tasks t JOIN a ON t.task_id=a.parent_task_id WHERE t.domain=?1) SELECT epoch FROM a WHERE parent_task_id IS NULL",rusqlite::params![domain.as_str(),task],|r|r.get(0)).map_err(|_|"agent_identity_unavailable")?;
    Registry::default().issue(
        Identity {
            session: session.into(),
            domain: domain.as_str().into(),
            blueprint: blueprint.into(),
            epoch,
        },
        &root.join(format!(".plugness/state/sessions/{session}")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn claimed_attempt_can_inspect_inventory_but_cannot_acquire_call_grant() {
        use serde_json::json;
        let temp = std::env::temp_dir().join(format!("plugness-inventory-auth-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let root = temp.canonicalize().unwrap();
        let domain = "default".parse().unwrap();
        let session = "ses-inventory".parse().unwrap();
        let snapshot = "a".repeat(64);
        let projection = json!({"snapshot_id":format!("sha256:{snapshot}"),"live_revision_at_start":0,"host":{"name":"codex"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"}});
        let hash = plugness_ir::canonical::hash(&projection).unwrap();
        let record = json!({"session_id":"ses-inventory","domain":"default","blueprint":"worker","snapshot_id":snapshot,"task_id":"task-1","attempt_id":"att-1","host":"codex","workcell":{"mode":"copy","path":root,"base_commit":"none"},"fingerprint":projection,"fingerprint_sha256":hash,"brief_sha256":"b".repeat(64),"launched_by":"plugness","live_revision_at_start":0,"copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
        crate::session_record::create(&root, &domain, &session, &record).unwrap();
        let mut store = crate::sqlite_store::Store::open(&root, &domain, Default::default()).unwrap();
        store.create_session_task(&domain,"task-1",&"worker".parse().unwrap(),1000).unwrap();
        store.claim_session_task(&domain,&crate::session_store::Claim{task_id:"task-1",owner:"owner",lease_id:"lease",clock:1000,lease_ms:30000,max_concurrent:1,budget_open:true}).unwrap();
        issue_session(&root,&mut store,&domain,"ses-inventory","worker","task-1").unwrap();
        let token = std::fs::read_to_string(root.join(".plugness/state/sessions/ses-inventory/agent.token")).unwrap();
        let registry = Registry::for_project(&root,&domain);
        assert!(registry.authenticate_inventory("ses-inventory",&token).is_err());
        let fingerprint = hash.parse().unwrap();
        let attempt = crate::session_store::StartAttempt{task_id:"task-1",owner:"owner",attempt_id:"att-1",session_id:"ses-inventory",host:"codex",fingerprint:&fingerprint,clock:1000,host_pid:Some(1)};
        store.start_session_attempt(&domain,&attempt).unwrap();
        assert!(registry.authenticate_inventory("ses-inventory",&token).is_ok());
        assert!(registry.authenticate_inventory("ses-inventory",&"0".repeat(64)).is_err());
        assert!(registry.authenticate("ses-inventory",&token).is_err());
        store.session_running(&domain,&attempt,true).unwrap();
        assert!(registry.authenticate("ses-inventory",&token).is_ok());
        registry.revoke("ses-inventory").unwrap();
        assert!(registry.authenticate_inventory("ses-inventory",&token).is_err());
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn token_rotation_and_revocation_invalidate_existing_grants() {
        let dir = std::env::temp_dir().join(format!("plugness-agent-auth-{}", std::process::id()));
        let _ = std::fs::remove_dir(&dir);
        let private = plugness_platform::PrivateDirectory::create(&dir).unwrap();
        let identity = Identity {
            session: "s".into(),
            domain: "d".into(),
            blueprint: "b".into(),
            epoch: 3,
        };
        let registry = Registry::default();
        registry.issue(identity.clone(), &dir).unwrap();
        let token = std::fs::read_to_string(dir.join("agent.token")).unwrap();
        assert_eq!(token.len(), 64);
        assert!(registry.authenticate("other", &token).is_err());
        assert!(registry.authenticate("s", &"0".repeat(64)).is_err());
        let grant = registry.authenticate("s", &token).unwrap();
        assert_eq!(registry.authorize(&grant, |i| i.epoch), Ok(3));
        registry.issue(identity, &dir).unwrap();
        assert!(registry.authorize(&grant, |_| ()).is_err());
        assert!(registry.authenticate("s", &token).is_err());
        let new = std::fs::read_to_string(dir.join("agent.token")).unwrap();
        let grant = registry.authenticate("s", &new).unwrap();
        registry.revoke("s").unwrap();
        assert!(registry.authorize(&grant, |_| ()).is_err());
        drop(private);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
