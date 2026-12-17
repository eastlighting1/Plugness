//! Artifact backend calls are core-only; a delivery permit comes from the checks.
use crate::{
    artifact_store::{self, DeliveryPermit, Local, Put},
    backend::{self, Adapter, Error, Result, integer, string},
    sqlite_store::Store,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};
pub struct Artifact {
    pub store: Store,
    local: Local,
    root: PathBuf,
    permit: DeliveryPermit,
    retention_ms: i64,
}
fn mapped(e: artifact_store::Error) -> Error {
    if let artifact_store::Error::Sql(error) = e {
        return error.into();
    }
    Error::new(match e {
        artifact_store::Error::NotFound => "not_found",
        artifact_store::Error::AlreadyExists => "conflict",
        artifact_store::Error::ChecksumMismatch => "integrity_error",
        artifact_store::Error::InvalidName
        | artifact_store::Error::Domain
        | artifact_store::Error::DeliveryDenied => "invalid_argument",
        _ => "backend_unavailable",
    })
}
impl Artifact {
    pub fn new(
        root: &Path,
        store: Store,
        permit: DeliveryPermit,
    ) -> std::result::Result<Self, Error> {
        Self::from_project(root, store, permit, &json!({}))
    }
    pub fn from_project(
        root: &Path,
        store: Store,
        permit: DeliveryPermit,
        project_spec: &Value,
    ) -> std::result::Result<Self, Error> {
        let retention_ms = backend::Retention::from_project(project_spec)?
            .ledger
            .as_millis() as i64;
        Ok(Self {
            store,
            local: Local::open(root).map_err(mapped)?,
            root: root
                .canonicalize()
                .map_err(|_| Error::new("backend_unavailable"))?,
            permit,
            retention_ms,
        })
    }
}
fn checked_key<'a>(
    d: &DomainId,
    key: &'a str,
) -> std::result::Result<(&'a str, &'a str, Option<u64>), Error> {
    let rest = key
        .strip_prefix(&format!("{}/", d.as_str()))
        .ok_or(Error::new("invalid_argument"))?;
    let (task, name) = rest.split_once('/').ok_or(Error::new("invalid_argument"))?;
    if !crate::brief_runtime::valid_task_id(task) {
        return Err(Error::new("invalid_argument"));
    }
    let (name, version) = if let Some((name, v)) = name.rsplit_once("@v") {
        let v = v
            .parse::<u64>()
            .map_err(|_| Error::new("invalid_argument"))?;
        if v < 2 {
            return Err(Error::new("invalid_argument"));
        }
        (name, Some(v))
    } else {
        (name, None)
    };
    if !artifact_store::valid_name(name) || key.len() > 255 {
        return Err(Error::new("invalid_argument"));
    }
    Ok((task, name, version))
}
impl Adapter for Artifact {
    fn interface(&self) -> &'static str {
        "ArtifactStore"
    }
    fn name(&self) -> &'static str {
        "local"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["put", "get", "stat", "list", "delete"]
    }
    fn call(&mut self, d: &DomainId, op: &str, p: &Value, deadline: Instant) -> Result {
        self.store
            .check_domain(d)
            .map_err(|_| Error::new("invalid_argument"))?;
        backend::checkpoint(deadline)?;
        self.store
            .connection
            .busy_timeout(deadline.saturating_duration_since(Instant::now()))?;
        if op == "list" {
            let prefix = string(p, "prefix")?;
            if !prefix.starts_with(&format!("{}/", d.as_str())) {
                return Err(Error::new("invalid_argument"));
            }
            let limit = integer(p, "limit")?;
            if !(1..=1000).contains(&limit) {
                return Err(Error::new("invalid_argument"));
            }
            let cursor = p["cursor"].as_str().unwrap_or("");
            let mut q=self.store.connection.prepare("SELECT key FROM artifact_index WHERE domain=?1 AND substr(key,1,length(?2))=?2 AND key>?3 ORDER BY key LIMIT ?4")?;
            let mut keys = q
                .query_map(params![d.as_str(), prefix, cursor, limit + 1], |r| {
                    r.get::<_, String>(0)
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let cursor = if keys.len() > limit as usize {
                keys.pop();
                keys.last().cloned()
            } else {
                None
            };
            return Ok(json!({"keys":keys,"cursor":cursor}));
        }
        let key = string(p, "key")?;
        let (task, name, version) = checked_key(d, key)?;
        match op {
            "put" => {
                let bytes = if let Some(text) = p["content"].as_str() {
                    text.as_bytes().to_vec()
                } else if let Some(array) = p["content"].as_array() {
                    array
                        .iter()
                        .map(|b| {
                            b.as_u64()
                                .and_then(|n| u8::try_from(n).ok())
                                .ok_or(Error::new("invalid_argument"))
                        })
                        .collect::<std::result::Result<Vec<_>, _>>()?
                } else {
                    return Err(Error::new("invalid_argument"));
                };
                let hash = string(p, "sha256")?;
                let hash = hash.strip_prefix("sha256:").unwrap_or(hash);
                hash.parse::<plugness_types::Sha256>()
                    .map_err(|_| Error::new("invalid_argument"))?;
                if plugness_ir::canonical::sha256_hex(&bytes) != hash {
                    return Err(Error::new("integrity_error"));
                }
                let media = string(p, "media_type")?;
                let existing = match self.local.stat(&self.store, d, key) {
                    Ok(value) => Some(value),
                    Err(artifact_store::Error::NotFound) => None,
                    Err(error) => return Err(mapped(error)),
                };
                if let Some(existing) = existing {
                    let old = self
                        .local
                        .get(&mut self.store, d, key, integer(p, "now").unwrap_or(0))
                        .map_err(mapped)?;
                    let old_media: String = self.store.connection.query_row(
                        "SELECT media_type FROM artifact_index WHERE domain=?1 AND key=?2",
                        params![d.as_str(), existing.key],
                        |r| r.get(0),
                    )?;
                    if old != bytes || old_media != media {
                        return Err(Error::new("conflict"));
                    }
                    return Ok(
                        json!({"key":existing.key,"sha256":hash,"size":existing.size,"location":existing.location}),
                    );
                }
                let previous:Option<u64>=self.store.connection.query_row("SELECT MAX(version) FROM artifact_index WHERE domain=?1 AND task_id=?2 AND lower(name)=lower(?3)",params![d.as_str(),task,name],|r|r.get(0))?;
                if version.unwrap_or(1)
                    != previous
                        .unwrap_or(0)
                        .checked_add(1)
                        .ok_or(Error::new("conflict"))?
                {
                    return Err(Error::new("conflict"));
                }
                let attempt:String=self.store.connection.query_row("SELECT attempt_id FROM attempts WHERE domain=?1 AND task_id=?2 AND ended IS NULL ORDER BY started DESC LIMIT 1",params![d.as_str(),task],|r|r.get(0)).optional()?.ok_or(Error::new("invalid_argument"))?;
                backend::checkpoint(deadline)?;
                let artifact = self
                    .local
                    .put_media(
                        &mut self.store,
                        d,
                        Put {
                            task_id: task,
                            attempt_id: &attempt,
                            name,
                            bytes: &bytes,
                            new_version: version.is_some(),
                            clock: integer(p, "now").unwrap_or(0),
                            live_revision: 0,
                        },
                        &self.permit,
                        media,
                    )
                    .map_err(mapped)?;
                Ok(
                    json!({"key":artifact.key,"sha256":hash,"size":artifact.size,"location":artifact.location}),
                )
            }
            "get" => {
                let bytes = self
                    .local
                    .get(&mut self.store, d, key, integer(p, "now").unwrap_or(0))
                    .map_err(mapped)?;
                Ok(
                    json!({"sha256":plugness_ir::canonical::sha256_hex(&bytes),"size":bytes.len(),"content":bytes}),
                )
            }
            "stat" => {
                let artifact = self.local.stat(&self.store, d, key).map_err(mapped)?;
                let (media, created): (String, i64) = self.store.connection.query_row(
                    "SELECT media_type,created FROM artifact_index WHERE domain=?1 AND key=?2",
                    params![d.as_str(), artifact.key],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                Ok(
                    json!({"sha256":artifact.checksum.strip_prefix("sha256:").unwrap_or(&artifact.checksum),"size":artifact.size,"media_type":media,"created":created}),
                )
            }
            "delete" => {
                let now = integer(p, "now")?;
                let reason = string(p, "reason")?;
                if reason != "retention" {
                    return Err(Error::new("invalid_argument"));
                }
                let artifact = self.local.stat(&self.store, d, key).map_err(mapped)?;
                let tx = self
                    .store
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                let eligible:bool=tx.query_row("SELECT created<=?3 AND NOT EXISTS(SELECT 1 FROM tasks t WHERE t.domain=a.domain AND t.state NOT IN ('done','failed','cancelled') AND (t.task_id=a.task_id OR t.task_id IN (SELECT value FROM json_each(a.ref_tasks)) OR EXISTS(SELECT 1 FROM attempts x,json_each(x.artifact_keys) k WHERE x.domain=t.domain AND x.task_id=t.task_id AND k.value=a.key))) FROM artifact_index a WHERE domain=?1 AND key=?2",params![d.as_str(),artifact.key,now.checked_sub(self.retention_ms).ok_or(Error::new("invalid_argument"))?],|r|r.get(0))?;
                if !eligible {
                    return Err(Error::new("referenced"));
                }
                crate::trail_store::append_in(
                    &tx,
                    d,
                    &plugness_ir::trail_record::Event {
                        kind: "artifact".into(),
                        time: now,
                        session: None,
                        task: Some(task.into()),
                        attempt: None,
                        actor: "plugness".into(),
                        live_revision: 0,
                        payload: json!({"op":"delete","key":key,"reason":"retention"}),
                    },
                )
                .map_err(|_| Error::new("backend_unavailable"))?;
                backend::checkpoint(deadline)?;
                tx.commit()?;
                // The audit is durable before deletion; reacquire the writer
                // lock and recheck references so a newly attached task wins.
                let tx = self
                    .store
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                let eligible:bool=tx.query_row("SELECT created<=?3 AND NOT EXISTS(SELECT 1 FROM tasks t WHERE t.domain=a.domain AND t.state NOT IN ('done','failed','cancelled') AND (t.task_id=a.task_id OR t.task_id IN (SELECT value FROM json_each(a.ref_tasks)) OR EXISTS(SELECT 1 FROM attempts x,json_each(x.artifact_keys) k WHERE x.domain=t.domain AND x.task_id=t.task_id AND k.value=a.key))) FROM artifact_index a WHERE domain=?1 AND key=?2",params![d.as_str(),artifact.key,now.checked_sub(self.retention_ms).ok_or(Error::new("invalid_argument"))?],|r|r.get(0))?;
                if !eligible {
                    return Err(Error::new("referenced"));
                }
                let path = self.root.join(&artifact.location);
                plugness_platform::restrict_owned_path(&path, false)
                    .map_err(|_| Error::new("backend_unavailable"))?;
                let mut permissions = std::fs::symlink_metadata(&path)
                    .map_err(|_| Error::new("backend_unavailable"))?
                    .permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                std::fs::set_permissions(&path, permissions)
                    .map_err(|_| Error::new("backend_unavailable"))?;
                std::fs::remove_file(&path).map_err(|_| Error::new("backend_unavailable"))?;
                tx.execute(
                    "DELETE FROM artifact_index WHERE domain=?1 AND key=?2",
                    params![d.as_str(), artifact.key],
                )?;
                tx.commit()?;
                Ok(json!({"ok":true}))
            }
            _ => Err(Error {
                code: -32601,
                reason: "unsupported",
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn immutable_backend_checksum_idempotency_and_retention() {
        let temp =
            std::env::temp_dir().join(format!("plugness-backend-artifact-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let root = temp.canonicalize().unwrap();
        let d: DomainId = "default".parse().unwrap();
        let store = Store::open(&root, &d, Default::default()).unwrap();
        store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task-1','worker','checking',0,0,'plugness')",[]).unwrap();
        store.connection.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','att-1','task-1',1,'ses-1','codex','fp',0)",[]).unwrap();
        let mut adapter = Artifact::from_project(
            &root,
            store,
            DeliveryPermit::after_checks(true, true).unwrap(),
            &json!({"retention":{"ledger":"2d"}}),
        )
        .unwrap();
        let key = "default/task-1/report.txt";
        let hash = plugness_ir::canonical::sha256_hex(b"report");
        let p = json!({"domain":"default","key":key,"content":"report","sha256":hash,"media_type":"text/plain","now":10});
        let first = backend::dispatch(&mut adapter, "ArtifactStore.put", &p).unwrap();
        assert_eq!(
            first,
            backend::dispatch(&mut adapter, "ArtifactStore.put", &p).unwrap()
        );
        let mut bad = p.clone();
        bad["sha256"] = json!("0".repeat(64));
        assert_eq!(
            backend::dispatch(&mut adapter, "ArtifactStore.put", &bad)
                .unwrap_err()
                .reason,
            "integrity_error"
        );
        assert_eq!(
            backend::dispatch(
                &mut adapter,
                "ArtifactStore.stat",
                &json!({"domain":"default","key":key})
            )
            .unwrap()["media_type"],
            "text/plain"
        );
        let request =
            json!({"domain":"default","key":key,"reason":"retention","now":3*86400000i64});
        assert_eq!(
            backend::dispatch(&mut adapter, "ArtifactStore.delete", &request)
                .unwrap_err()
                .reason,
            "referenced"
        );
        adapter
            .store
            .connection
            .execute("UPDATE tasks SET state='done' WHERE domain='default'", [])
            .unwrap();
        let mut early = request.clone();
        early["now"] = json!(86400000);
        assert_eq!(
            backend::dispatch(&mut adapter, "ArtifactStore.delete", &early)
                .unwrap_err()
                .reason,
            "referenced"
        );
        backend::dispatch(&mut adapter, "ArtifactStore.delete", &request).unwrap();
        assert_eq!(
            backend::dispatch(
                &mut adapter,
                "ArtifactStore.stat",
                &json!({"domain":"default","key":key})
            )
            .unwrap_err()
            .reason,
            "not_found"
        );
        drop(adapter);
        assert_eq!(
            root.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
