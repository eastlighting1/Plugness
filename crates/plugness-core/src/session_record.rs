//! Immutable start facts and separate, audited mutable injection progress.
use plugness_types::{DomainId, Name, Sha256};
use serde_json::{Value, json};
use std::path::Path;
#[derive(Debug)]
pub enum Error {
    Invalid,
    Missing,
    Io(std::io::Error),
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, Error> {
    v[key].as_str().ok_or(Error::Invalid)
}
fn validate(v: &Value, domain: &DomainId, session: &Name) -> Result<(), Error> {
    let obj = v.as_object().ok_or(Error::Invalid)?;
    if obj.len() != 14
        || text(v, "session_id")? != session.as_str()
        || text(v, "domain")? != domain.as_str()
    {
        return Err(Error::Invalid);
    }
    for key in ["blueprint", "attempt_id", "host"] {
        text(v, key)?.parse::<Name>().map_err(|_| Error::Invalid)?;
    }
    if !crate::brief_runtime::valid_task_id(text(v, "task_id")?) {
        return Err(Error::Invalid);
    }
    for key in ["snapshot_id", "fingerprint_sha256", "brief_sha256"] {
        text(v, key)?
            .parse::<Sha256>()
            .map_err(|_| Error::Invalid)?;
    }
    let revision = v["live_revision_at_start"].as_u64().ok_or(Error::Invalid)?;
    let projection = &v["fingerprint"];
    let bytes = plugness_ir::canonical::to_vec(projection).map_err(|_| Error::Invalid)?;
    if !projection.is_object()
        || plugness_ir::canonical::sha256_hex(&bytes) != text(v, "fingerprint_sha256")?
        || projection["snapshot_id"] != format!("sha256:{}", text(v, "snapshot_id")?)
        || projection["live_revision_at_start"] != revision
        || projection["host"]["name"] != v["host"]
        || projection["launched_by"] != v["launched_by"]
        || !matches!(text(v, "launched_by")?, "plugness" | "host")
    {
        return Err(Error::Invalid);
    }
    if let Some(golden)=projection.get("golden_id"){
        golden.as_str().and_then(|s|s.strip_prefix("sha256:")).ok_or(Error::Invalid)?.parse::<Sha256>().map_err(|_|Error::Invalid)?;
    }
    let work = &v["workcell"];
    let mode = text(work, "mode")?;
    let base = text(work, "base_commit")?;
    if work.as_object().is_none_or(|o| o.len() != 3)
        || !Path::new(text(work, "path")?).is_absolute()
        || !matches!(mode, "worktree" | "copy" | "none")
        || (matches!(mode, "copy" | "none") && base != "none")
        || (mode == "none" && v["launched_by"] != "host")
        || (mode == "worktree"
            && !(matches!(base.len(), 40 | 64)
                && base
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))))
        || projection["workcell"]["mode"] != mode
        || projection["workcell"]["base_commit"] != base
    {
        return Err(Error::Invalid);
    }
    let manifest = &v["copy_manifest"];
    if matches!(mode, "worktree" | "none") {
        if !manifest.is_null() {
            return Err(Error::Invalid);
        }
    } else {
        if manifest["schema"] != 1 || manifest["workcell_mode"] != "copy" {
            return Err(Error::Invalid);
        }
        let mut names = std::collections::BTreeSet::new();
        for entry in manifest["entries"].as_array().ok_or(Error::Invalid)? {
            let path = text(entry, "path")?;
            path.parse::<plugness_types::ProjectPath>()
                .map_err(|_| Error::Invalid)?;
            if !names.insert(path.to_lowercase()) {
                return Err(Error::Invalid);
            }
            match text(entry, "kind")? {
                "directory" => {}
                "file" => {
                    text(entry, "sha256")?
                        .parse::<Sha256>()
                        .map_err(|_| Error::Invalid)?;
                    entry["size"].as_u64().ok_or(Error::Invalid)?;
                }
                _ => return Err(Error::Invalid),
            }
        }
    }
    Ok(())
}
fn relative(session: &Name, file: &str) -> String {
    format!(".plugness/state/sessions/{}/{file}", session.as_str())
}
fn load(root: &Path, session: &Name, file: &str) -> Result<Option<Value>, Error> {
    let path = relative(session, file)
        .parse()
        .map_err(|_| Error::Invalid)?;
    let bytes =
        crate::apply_backup::observe(root, &path, 1024 * 1024).map_err(|_| Error::Invalid)?;
    bytes
        .map(|b| serde_json::from_slice(&b).map_err(|_| Error::Invalid))
        .transpose()
}
pub fn create(root: &Path, domain: &DomainId, session: &Name, record: &Value) -> Result<(), Error> {
    validate(record, domain, session)?;
    let root = root.canonicalize()?;
    crate::private_state::directory(
        &root,
        &format!(".plugness/state/sessions/{}", session.as_str()),
    )?;
    let bytes = plugness_ir::canonical::to_vec(record).map_err(|_| Error::Invalid)?;
    crate::private_state::write(&root.join(relative(session, "session.json")), &bytes, false)?;
    Ok(())
}
pub fn read(root: &Path, domain: &DomainId, session: &Name) -> Result<Value, Error> {
    let root = root.canonicalize()?;
    let record = load(&root, session, "session.json")?.ok_or(Error::Missing)?;
    validate(&record, domain, session)?;
    Ok(record)
}
/// Call after host delivery. Injection cannot be constructed without a committed
/// reinjection Trail event; its session/domain binding prevents cross-session use.
pub fn record_injected(
    root: &Path,
    domain: &DomainId,
    session: &Name,
    injection: &crate::working_context::Injection,
) -> Result<(), Error> {
    if injection.domain != domain.as_str() || injection.session.as_deref() != Some(session.as_str())
    {
        return Err(Error::Invalid);
    }
    let root = root.canonicalize()?;
    read(&root, domain, session)?;
    if let Some(old) = load(&root, session, "injection.json")? {
        if old["domain"] != domain.as_str()
            || old["session_id"] != session.as_str()
            || old["trail_seq"]
                .as_u64()
                .is_none_or(|s| s >= injection.trail_seq)
            || old["last_injected_rev"]
                .as_u64()
                .is_none_or(|r| r > injection.revision)
        {
            return Err(Error::Invalid);
        }
    }
    let state = json!({"domain":domain.as_str(),"session_id":session.as_str(),"last_injected_rev":injection.revision,"trail_seq":injection.trail_seq});
    let bytes = plugness_ir::canonical::to_vec(&state).map_err(|_| Error::Invalid)?;
    crate::private_state::write(
        &root.join(relative(session, "injection.json")),
        &bytes,
        true,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn immutable_facts_and_committed_session_bound_progress() {
        let temp =
            std::env::temp_dir().join(format!("plugness-session-record-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let root = temp.canonicalize().unwrap();
        let domain: DomainId = "default".parse().unwrap();
        let session: Name = "ses-1".parse().unwrap();
        let snapshot = "a".repeat(64);
        let projection = json!({"snapshot_id":format!("sha256:{snapshot}"),"live_revision_at_start":1,"host":{"name":"codex"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"}});
        let hash = plugness_ir::canonical::hash(&projection).unwrap();
        let record = json!({"session_id":"ses-1","domain":"default","blueprint":"worker","snapshot_id":snapshot,"task_id":"task-1","attempt_id":"att-1","host":"codex","workcell":{"mode":"copy","path":root,"base_commit":"none"},"fingerprint":projection,"fingerprint_sha256":hash,"brief_sha256":"b".repeat(64),"launched_by":"plugness","live_revision_at_start":1,"copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
        create(&root, &domain, &session, &record).unwrap();
        assert_eq!(read(&root, &domain, &session).unwrap(), record);
        assert!(create(&root, &domain, &session, &record).is_err());
        assert!(read(&root, &"other".parse().unwrap(), &session).is_err());
        let mut changed = record.clone();
        changed["fingerprint"]["live_revision_at_start"] = json!(2);
        assert!(validate(&changed, &domain, &session).is_err());
        let mut store =
            crate::sqlite_store::Store::open(&root, &domain, Default::default()).unwrap();
        let block="<plugness-directive rev=\"2\" id=\"reinject-1\" source=\"plugness\">\ncontext</plugness-directive>".to_owned();
        let event = plugness_ir::trail_record::Event {
            kind: "host_event".into(),
            time: 1,
            session: Some("ses-1".into()),
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 2,
            payload: json!({}),
        };
        let injection = crate::working_context::prepare_injection(
            &mut store,
            &domain,
            event,
            block,
            "reinject-1",
            2,
        )
        .unwrap();
        record_injected(&root, &domain, &session, &injection).unwrap();
        assert!(record_injected(&root, &domain, &session, &injection).is_err());
        assert_eq!(read(&root, &domain, &session).unwrap(), record);
        assert_eq!(
            load(&root, &session, "injection.json").unwrap().unwrap()["last_injected_rev"],
            2
        );
        drop(store);
        assert_eq!(
            root.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
