//! Domain-scoped immutable local artifacts. Delivery is the only write caller.
use crate::{sqlite_store::Store, trail_store};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::json;
use std::path::{Path, PathBuf};
#[derive(Debug)]
pub enum Error {
    InvalidName,
    Domain,
    NotFound,
    AlreadyExists,
    ChecksumMismatch,
    DeliveryDenied,
    Io(std::io::Error),
    Store(crate::sqlite_store::Error),
    Sql(rusqlite::Error),
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sql(e)
    }
}
impl From<crate::sqlite_store::Error> for Error {
    fn from(e: crate::sqlite_store::Error) -> Self {
        Self::Store(e)
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
pub struct DeliveryPermit(());
/// Issued only by core cleanup after its owned driver confirms termination.
pub struct TerminationConfirmed(());
impl TerminationConfirmed {
    pub(crate) fn new() -> Self {
        Self(())
    }
}
impl DeliveryPermit {
    /// Core coordination assertion, not a host-enforced capability. The delivery
    /// coordinator must pass its actual Output Check and Shield results.
    pub fn after_checks(check_passed: bool, shield_passed: bool) -> Result<Self, Error> {
        if check_passed && shield_passed {
            Ok(Self(()))
        } else {
            Err(Error::DeliveryDenied)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn immutable_versions_casefold_domain_and_corruption_are_enforced() {
        let temp = std::env::temp_dir().join(format!("plugness-artifact-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let root = temp.canonicalize().unwrap();
        let domain: DomainId = "default".parse().unwrap();
        let mut store =
            Store::open(&root, &domain, crate::sqlite_store::Options::default()).unwrap();
        store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task-1','worker','checking',0,0,'plugness')",[]).unwrap();
        store.connection.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','att-1','task-1',1,'ses-1','codex','fp',0)",[]).unwrap();
        let local = Local::open(&root).unwrap();
        let permit = DeliveryPermit::after_checks(true, true).unwrap();
        let orphan =
            crate::private_state::directory(&root, ".plugness/state/artifacts/default/task-1")
                .unwrap();
        crate::private_state::write(&orphan.join("report.md"), b"report", false).unwrap();
        assert!(matches!(
            local.stat(&store, &domain, "default/task-1/report.md"),
            Err(Error::NotFound)
        ));
        let request = |name, new_version| Put {
            task_id: "task-1",
            attempt_id: "att-1",
            name,
            bytes: b"report",
            new_version,
            clock: 1,
            live_revision: 0,
        };
        let first = local
            .put(&mut store, &domain, request("report.md", false), &permit)
            .unwrap();
        assert_eq!(
            local.get(&mut store, &domain, &first.key, 2).unwrap(),
            b"report"
        );
        assert!(matches!(
            local.put(&mut store, &domain, request("REPORT.md", false), &permit),
            Err(Error::AlreadyExists)
        ));
        let second = local
            .put(&mut store, &domain, request("report.md", true), &permit)
            .unwrap();
        assert_eq!(second.version, 2);
        assert!(second.key.ends_with("@v2"));
        assert_eq!(
            local
                .list_versions(&store, &domain, "task-1", "REPORT.md")
                .unwrap()
                .len(),
            2
        );
        assert!(matches!(
            local.get(&mut store, &"other".parse().unwrap(), &first.key, 2),
            Err(Error::Domain)
        ));
        let target = root.join(&first.location);
        let mut permissions = std::fs::metadata(&target).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(&target, permissions).unwrap();
        std::fs::write(&target, b"tamper").unwrap();
        assert!(matches!(
            local.get(&mut store, &domain, &first.key, 3),
            Err(Error::ChecksumMismatch)
        ));
        let audit:String=store.connection.query_row("SELECT payload FROM trail WHERE domain='default' AND type='artifact' ORDER BY seq DESC LIMIT 1",[],|r|r.get(0)).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&audit).unwrap()["attempt_id"],
            "att-1"
        );
        assert!(store.verify_trail(&domain, 100, None).is_ok());
        drop(store);
        let mut permissions = std::fs::metadata(root.join(&second.location))
            .unwrap()
            .permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(root.join(second.location), permissions).unwrap();
        assert_eq!(
            root.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn portable_names_are_closed() {
        for bad in ["../x", "CON.txt", "a/..", "a.", "a@v2", "a:b", "a//b"] {
            assert!(!valid_name(bad));
        }
        assert!(valid_name("docs/report-1.md"));
    }
}
pub struct Put<'a> {
    pub task_id: &'a str,
    pub attempt_id: &'a str,
    pub name: &'a str,
    pub bytes: &'a [u8],
    pub new_version: bool,
    pub clock: i64,
    pub live_revision: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    pub key: String,
    pub version: u64,
    pub checksum: String,
    pub size: u64,
    pub location: String,
}
pub struct Local {
    root: PathBuf,
}
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('/').all(|part| {
            let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
            (1..=128).contains(&part.len())
                && part != "."
                && part != ".."
                && !part.ends_with('.')
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
                && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                && !(stem.len() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && matches!(stem.as_bytes()[3], b'1'..=b'9'))
        })
}
impl Local {
    pub fn open(root: &Path) -> Result<Self, Error> {
        Ok(Self {
            root: root.canonicalize()?,
        })
    }
    pub fn put(
        &self,
        store: &mut Store,
        domain: &DomainId,
        request: Put<'_>,
        _permit: &DeliveryPermit,
    ) -> Result<Artifact, Error> {
        self.put_media(store, domain, request, _permit, "application/octet-stream")
    }
    pub fn put_media(
        &self,
        store: &mut Store,
        domain: &DomainId,
        request: Put<'_>,
        _permit: &DeliveryPermit,
        media_type: &str,
    ) -> Result<Artifact, Error> {
        self.put_kind(store, domain, request, media_type, false)
    }
    /// Diagnostic-only archival. It cannot upload arbitrary Agent artifacts or
    /// authorize acceptance; terminal task and latest attempt are rechecked.
    pub fn preserve_terminal_diff(
        &self,
        store: &mut Store,
        domain: &DomainId,
        request: Put<'_>,
        _termination: &TerminationConfirmed,
    ) -> Result<Artifact, Error> {
        store.check_domain(domain).map_err(|_| Error::Domain)?;
        if request.name != "workcell.diff" || !eligible(&store.connection, domain, &request, true)?
        {
            return Err(Error::DeliveryDenied);
        }
        let existing:Option<(String,String)>=store.connection.query_row("SELECT key,attempt_id FROM artifact_index WHERE domain=?1 AND task_id=?2 AND name='workcell.diff' ORDER BY version DESC LIMIT 1",params![domain.as_str(),request.task_id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        if let Some((key, attempt)) = existing {
            if attempt == request.attempt_id
                && self.get(store, domain, &key, request.clock)? == request.bytes
            {
                return self.stat(store, domain, &key);
            }
        }
        self.put_kind(
            store,
            domain,
            request,
            "application/vnd.plugness.terminal-diff",
            true,
        )
    }
    fn put_kind(
        &self,
        store: &mut Store,
        domain: &DomainId,
        request: Put<'_>,
        media_type: &str,
        terminal_diff: bool,
    ) -> Result<Artifact, Error> {
        if media_type.is_empty()
            || media_type.len() > 255
            || !media_type.is_ascii()
            || media_type.bytes().any(|b| b.is_ascii_control())
        {
            return Err(Error::InvalidName);
        }
        store.check_domain(domain).map_err(|_| Error::Domain)?;
        if !valid_name(request.name) || !crate::brief_runtime::valid_task_id(request.task_id) {
            return Err(Error::InvalidName);
        }
        let base = format!("{}/{}/{}", domain.as_str(), request.task_id, request.name);
        if base.len() > 255 {
            return Err(Error::InvalidName);
        }
        let tx = store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let permitted = eligible(&tx, domain, &request, terminal_diff)?;
        if !permitted {
            return Err(Error::DeliveryDenied);
        }
        let previous:Option<u64>=tx.query_row("SELECT MAX(version) FROM artifact_index WHERE domain=?1 AND task_id=?2 AND lower(name)=lower(?3)",params![domain.as_str(),request.task_id,request.name],|r|r.get(0))?;
        if previous.is_some() && !request.new_version {
            return Err(Error::AlreadyExists);
        }
        let version = previous
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(Error::InvalidName)?;
        let key = if version == 1 {
            base
        } else {
            format!("{base}@v{version}")
        };
        if key.len() > 255 {
            return Err(Error::InvalidName);
        }
        let location = format!(".plugness/state/artifacts/{key}");
        let artifact = Artifact {
            key,
            version,
            checksum: format!(
                "sha256:{}",
                plugness_ir::canonical::sha256_hex(request.bytes)
            ),
            size: request.bytes.len() as u64,
            location,
        };
        let event = plugness_ir::trail_record::Event {
            kind: "artifact".into(),
            time: request.clock,
            session: None,
            task: Some(request.task_id.into()),
            attempt: Some(request.attempt_id.into()),
            actor: "plugness".into(),
            live_revision: request.live_revision,
            payload: json!({"op":"put","key":artifact.key,"version":version,"checksum":artifact.checksum,"size":artifact.size,"attempt_id":request.attempt_id,"purpose":if terminal_diff{"terminal_diagnostic"}else{"delivery"}}),
        };
        trail_store::append_in(&tx, domain, &event)?;
        tx.commit()?; // audit must be durable before the artifact is made visible
        let publication = (|| -> Result<(), Error> {
            let tx = store
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let still_permitted = eligible(&tx, domain, &request, terminal_diff)?;
            if !still_permitted {
                return Err(Error::DeliveryDenied);
            }
            let latest:Option<u64>=tx.query_row("SELECT MAX(version) FROM artifact_index WHERE domain=?1 AND task_id=?2 AND lower(name)=lower(?3)",params![domain.as_str(),request.task_id,request.name],|r|r.get(0))?;
            if latest != previous {
                return Err(Error::AlreadyExists);
            }
            // The configured store has the complete object before the key exists.
            if let Some(document) = crate::external_backend::active(&self.root)
                .filter(|d| crate::external_backend::configured(d, "artifact").is_some())
            {
                crate::external_backend::put_artifact(
                    &self.root,
                    &document,
                    domain,
                    &artifact.key,
                    request.bytes,
                    media_type,
                    request.clock,
                )
                .map_err(|reason| Error::Io(std::io::Error::other(reason)))?;
            }
            let parent = artifact
                .location
                .rsplit_once('/')
                .ok_or(Error::InvalidName)?
                .0;
            crate::private_state::directory(&self.root, parent).map_err(|_| Error::InvalidName)?;
            let target = self.root.join(&artifact.location);
            match crate::private_state::write(&target, request.bytes, false) {
                Ok(()) => (),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    // A crash after file publication but before index commit is
                    // recoverable only when the complete immutable bytes match.
                    let path = artifact.location.parse().map_err(|_| Error::InvalidName)?;
                    let existing = crate::apply_backup::observe(
                        &self.root,
                        &path,
                        artifact.size.saturating_add(1),
                    )
                    .map_err(|_| Error::ChecksumMismatch)?;
                    if existing.as_deref() != Some(request.bytes) {
                        return Err(Error::AlreadyExists);
                    }
                }
                Err(error) => return Err(Error::Io(error)),
            }
            plugness_platform::restrict_owned_path(&target, false)?;
            let mut permissions = std::fs::metadata(&target)?.permissions();
            permissions.set_readonly(true);
            std::fs::set_permissions(target, permissions)?;
            tx.execute("INSERT INTO artifact_index(domain,key,task_id,attempt_id,name,version,checksum,size,location,created,media_type) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",params![domain.as_str(),artifact.key,request.task_id,request.attempt_id,request.name,version,artifact.checksum,artifact.size,artifact.location,request.clock,media_type])?;
            tx.commit()?;
            Ok(())
        })();
        if let Err(error) = publication {
            // No index row is visible until complete file publication commits.
            let mut failed = event;
            failed.payload["op"] = json!("put_failed");
            store.append_masked_event(domain, &failed)?;
            return Err(error);
        }
        crate::failpoints::hit("FP-ART-WRITE")
            .map_err(|f| Error::Io(std::io::Error::other(f.reason())))?;
        Ok(artifact)
    }
    pub fn stat(&self, store: &Store, domain: &DomainId, key: &str) -> Result<Artifact, Error> {
        store.check_domain(domain).map_err(|_| Error::Domain)?;
        if !key.starts_with(&format!("{}/", domain.as_str())) {
            return Err(Error::Domain);
        }
        store.connection.query_row("SELECT key,version,checksum,size,location FROM artifact_index WHERE domain=?1 AND lower(key)=lower(?2)",params![domain.as_str(),key],|r|Ok(Artifact{key:r.get(0)?,version:r.get(1)?,checksum:r.get(2)?,size:r.get(3)?,location:r.get(4)?})).optional()?.ok_or(Error::NotFound)
    }
    pub fn get(
        &self,
        store: &mut Store,
        domain: &DomainId,
        key: &str,
        clock: i64,
    ) -> Result<Vec<u8>, Error> {
        let artifact = self.stat(store, domain, key)?;
        let path = artifact.location.parse().map_err(|_| Error::InvalidName)?;
        let observed =
            crate::apply_backup::observe(&self.root, &path, artifact.size.saturating_add(1));
        if matches!(observed, Ok(None)) {
            // The local copy may be gone; the configured store still has it.
            let document = crate::external_backend::active(&self.root).ok_or(Error::NotFound)?;
            let answer = crate::external_backend::call(
                &self.root,
                &document,
                "artifact",
                "get",
                domain,
                &json!({"key":artifact.key}),
            )
            .map_err(|_| Error::NotFound)?;
            let bytes = crate::external_backend::content(&answer).ok_or(Error::ChecksumMismatch)?;
            let sum = format!("sha256:{}", plugness_ir::canonical::sha256_hex(&bytes));
            return if sum == artifact.checksum {
                Ok(bytes)
            } else {
                Err(Error::ChecksumMismatch)
            };
        }
        let unreadable = observed.is_err();
        let bytes = observed.ok().flatten().unwrap_or_default();
        if unreadable
            || bytes.len() as u64 != artifact.size
            || format!("sha256:{}", plugness_ir::canonical::sha256_hex(&bytes)) != artifact.checksum
        {
            let attempt: Option<String> = store
                .connection
                .query_row(
                    "SELECT attempt_id FROM artifact_index WHERE domain=?1 AND key=?2",
                    params![domain.as_str(), artifact.key],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            store.append_masked_event(domain,&plugness_ir::trail_record::Event{kind:"artifact".into(),time:clock,session:None,task:artifact.key.split('/' ).nth(1).map(str::to_owned),attempt:attempt.clone(),actor:"plugness".into(),live_revision:0,payload:json!({"op":"verify_failed","key":key,"version":artifact.version,"checksum":artifact.checksum,"size":artifact.size,"attempt_id":attempt})})?;
            return Err(Error::ChecksumMismatch);
        }
        Ok(bytes)
    }
    pub fn list_versions(
        &self,
        store: &Store,
        domain: &DomainId,
        task: &str,
        name: &str,
    ) -> Result<Vec<Artifact>, Error> {
        store.check_domain(domain).map_err(|_| Error::Domain)?;
        if !valid_name(name) {
            return Err(Error::InvalidName);
        }
        let mut query=store.connection.prepare("SELECT key,version,checksum,size,location FROM artifact_index WHERE domain=?1 AND task_id=?2 AND lower(name)=lower(?3) ORDER BY version")?;
        Ok(query
            .query_map(params![domain.as_str(), task, name], |r| {
                Ok(Artifact {
                    key: r.get(0)?,
                    version: r.get(1)?,
                    checksum: r.get(2)?,
                    size: r.get(3)?,
                    location: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?)
    }
}
fn eligible(
    connection: &rusqlite::Connection,
    domain: &DomainId,
    request: &Put<'_>,
    terminal: bool,
) -> Result<bool, rusqlite::Error> {
    let sql = if terminal {
        "SELECT EXISTS(SELECT 1 FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id WHERE t.domain=?1 AND t.task_id=?2 AND t.state IN ('failed','cancelled') AND a.attempt_id=?3 AND a.contract_version=t.contract_version AND a.attempt_id=(SELECT latest.attempt_id FROM attempts latest WHERE latest.domain=t.domain AND latest.task_id=t.task_id ORDER BY latest.started DESC,latest.attempt_id DESC LIMIT 1))"
    } else {
        "SELECT EXISTS(SELECT 1 FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id WHERE t.domain=?1 AND t.task_id=?2 AND t.state='checking' AND a.attempt_id=?3 AND a.contract_version=t.contract_version)"
    };
    connection.query_row(
        sql,
        params![domain.as_str(), request.task_id, request.attempt_id],
        |r| r.get(0),
    )
}
#[cfg(test)]
mod terminal_tests {
    use super::*;
    #[test]
    fn terminal_archive_is_restricted_latest_attempt_and_retry_idempotent() {
        let path =
            std::env::temp_dir().join(format!("plugness-terminal-diff-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let root = path.canonicalize().unwrap();
        let domain: DomainId = "default".parse().unwrap();
        let mut store = Store::open(&root, &domain, Default::default()).unwrap();
        store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task','worker','checking',0,0,'plugness')",[]).unwrap();
        store.connection.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','att-1','task',1,'session-1','codex','fp',1)",[]).unwrap();
        let local = Local::open(&root).unwrap();
        let token = TerminationConfirmed::new();
        let request = |name| Put {
            task_id: "task",
            attempt_id: "att-1",
            name,
            bytes: b"diagnostic diff",
            new_version: false,
            clock: 2,
            live_revision: 0,
        };
        assert!(matches!(
            local.preserve_terminal_diff(&mut store, &domain, request("workcell.diff"), &token),
            Err(Error::DeliveryDenied)
        ));
        store
            .connection
            .execute("UPDATE tasks SET state='failed' WHERE domain='default'", [])
            .unwrap();
        assert!(matches!(
            local.preserve_terminal_diff(&mut store, &domain, request("agent-report.txt"), &token),
            Err(Error::DeliveryDenied)
        ));
        let first = local
            .preserve_terminal_diff(&mut store, &domain, request("workcell.diff"), &token)
            .unwrap();
        assert_eq!(
            local
                .preserve_terminal_diff(&mut store, &domain, request("workcell.diff"), &token)
                .unwrap(),
            first
        );
        let (count, media): (u64, String) = store
            .connection
            .query_row(
                "SELECT COUNT(*),MAX(media_type) FROM artifact_index",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(media, "application/vnd.plugness.terminal-diff");
        let audits:u64=store.connection.query_row("SELECT COUNT(*) FROM trail WHERE json_extract(payload,'$.purpose')='terminal_diagnostic'",[],|r|r.get(0)).unwrap();
        assert_eq!(audits, 1);
        assert!(matches!(
            local.put(
                &mut store,
                &domain,
                request("report.txt"),
                &DeliveryPermit::after_checks(true, true).unwrap()
            ),
            Err(Error::DeliveryDenied)
        ));
        store.connection.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','att-2','task',1,'session-2','codex','fp',3)",[]).unwrap();
        assert!(matches!(
            local.preserve_terminal_diff(&mut store, &domain, request("workcell.diff"), &token),
            Err(Error::DeliveryDenied)
        ));
        drop(store);
        let target = root.join(first.location);
        let mut permissions = std::fs::metadata(&target).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(target, permissions).unwrap();
        assert_eq!(
            root.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
