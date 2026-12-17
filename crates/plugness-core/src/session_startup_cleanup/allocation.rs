//! Pre-host allocation ownership survives its creating process. A new claim
//! can reclaim only the old, dead owner's allocation with the same pinned mode
//! and base. Foreign directories and any started attempt require other recovery.
use super::*;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
fn key(task: &str) -> String {
    format!("idem/workcell-allocation/{task}")
}
fn mode(options: &Options<'_>) -> Value {
    match &options.workcell {
        Workcell::Copy | Workcell::CopyWithGit { .. } => json!({"mode":"copy","base":"none"}),
        Workcell::Git { base_commit, .. } => json!({"mode":"worktree","base":base_commit}),
    }
}
pub(crate) fn remember(
    prepared: &Prepared,
    options: &Options<'_>,
    session: &str,
    allocation: &Allocation,
    store: &Store,
    clock: i64,
) -> Result<(), &'static str> {
    let owner = plugness_platform::process_identity::capture(std::process::id())
        .map_err(|_| "allocation_owner")?
        .ok_or("allocation_owner")?;
    let baseline = allocation
        .baseline
        .as_ref()
        .map(|b| b.encode())
        .transpose()
        .map_err(|_| "allocation_baseline")?
        .map(|b| serde_json::from_slice::<Value>(&b))
        .transpose()
        .map_err(|_| "allocation_baseline")?;
    let value = json!({"schema":1,"session":session,"attempt":options.attempt,"path":allocation.path,"root":options.workcell_root.as_str(),"mode":mode(options),"git_ready":allocation.git_ready,"baseline":baseline,"owner_pid":owner.pid,"owner_birth":owner.birth});
    let bytes = serde_json::to_vec(&value).map_err(|_| "allocation_json")?;
    if bytes.len() > crate::workcell_diff::BASELINE_MAX_ENCODED_BYTES + 1024 * 1024 {
        return Err("allocation_limit");
    }
    let count=store.connection.execute("INSERT INTO result_cache(domain,key,blueprint_hash,data_version,plugness_version,result,created,expires) VALUES(?1,?2,'workcell-allocation',?3,?4,?5,?6,9223372036854775807) ON CONFLICT(domain,key) DO UPDATE SET data_version=excluded.data_version,result=excluded.result,created=excluded.created WHERE result_cache.blueprint_hash='workcell-allocation' AND (result_cache.data_version='complete' OR result_cache.data_version=excluded.data_version)",params![prepared.domain().as_str(),key(prepared.task_id()),session,env!("CARGO_PKG_VERSION"),bytes,clock]).map_err(|_|"allocation_store")?;
    if count != 1 {
        return Err("allocation_conflict");
    }
    Ok(())
}
/// The baseline in the record is as large as the project. Once the session has
/// its own copy, the record keeps nothing.
pub(crate) fn release(
    prepared: &Prepared,
    session: &str,
    store: &Store,
) -> Result<(), &'static str> {
    store.connection.execute("UPDATE result_cache SET data_version='complete',result=CAST('{}' AS BLOB) WHERE domain=?1 AND key=?2 AND blueprint_hash='workcell-allocation' AND data_version=?3",params![prepared.domain().as_str(),key(prepared.task_id()),session]).map_err(|_|"allocation_store")?;
    Ok(())
}
pub(crate) fn recover(
    prepared: &Prepared,
    options: &Options<'_>,
    store: &mut Store,
    clock: i64,
) -> Result<(), &'static str> {
    let bytes:Option<Vec<u8>>=store.connection.query_row("SELECT result FROM result_cache WHERE domain=?1 AND key=?2 AND blueprint_hash='workcell-allocation' AND data_version!='complete'",params![prepared.domain().as_str(),key(prepared.task_id())],|r|r.get(0)).optional().map_err(|_|"allocation_store")?;
    let Some(bytes) = bytes else { return Ok(()) };
    if bytes.len() > crate::workcell_diff::BASELINE_MAX_ENCODED_BYTES + 1024 * 1024 {
        return Err("allocation_limit");
    }
    let value = plugness_ir::document::parse_unique_json(&bytes).map_err(|_| "allocation_json")?;
    if value["schema"] != 1
        || value["mode"] != mode(options)
        || value["root"] != options.workcell_root.as_str()
    {
        return Err("allocation_contract_changed");
    }
    let session = value["session"]
        .as_str()
        .filter(|s| crate::session_store::id(s))
        .ok_or("allocation_session")?;
    let pid = value["owner_pid"]
        .as_u64()
        .and_then(|p| u32::try_from(p).ok())
        .filter(|p| *p > 0)
        .ok_or("allocation_owner")?;
    if plugness_platform::process_identity::capture(pid)
        .map_err(|_| "allocation_owner")?
        .is_some_and(|p| value["owner_birth"] == p.birth)
    {
        return Err("allocation_owner_alive");
    }
    let started: bool = store
        .connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND session_id=?2)",
            params![prepared.domain().as_str(), session],
            |r| r.get(0),
        )
        .map_err(|_| "allocation_store")?;
    if started {
        return Err("allocation_requires_session_resume");
    }
    // A native launch can precede its attempt insert. Stop its durable owned
    // group before touching any old allocation, even when no attempt exists.
    crate::startup_host_recovery::stop_orphans(prepared.root(), store, prepared.domain(), clock)
        .map_err(|_| "allocation_host_unconfirmed")?;
    let root = crate::workcell_paths::WorkcellRoot::open(prepared.root(), options.workcell_root)
        .map_err(|_| "allocation_root")?;
    let path = root
        .task_path(prepared.domain(), prepared.task_id())
        .map_err(|_| "allocation_path")?;
    if value["path"] != path.to_str().ok_or("allocation_path")? {
        return Err("allocation_path");
    }
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return release(prepared, session, store);
        }
        Err(_) => return Err("allocation_read"),
        Ok(_) => {}
    }
    let baseline = if value["baseline"].is_null() {
        None
    } else {
        Some(
            Baseline::decode(
                &serde_json::to_vec(&value["baseline"]).map_err(|_| "allocation_baseline")?,
                crate::workcell_diff::SNAPSHOT_MAX_BYTES,
            )
            .map_err(|_| "allocation_baseline")?,
        )
    };
    let mut allocation = Allocation {
        path: Some(path.clone()),
        baseline,
        git_ready: value["git_ready"].as_bool().ok_or("allocation_json")?,
    };
    if let Workcell::Git {
        base_commit,
        git,
        hooks,
    } = &options.workcell
    {
        if !allocation.git_ready && path.join(".git").exists() {
            crate::session_checkpoint_git::verify_resume(
                &path,
                prepared.root(),
                base_commit,
                base_commit,
                git,
                hooks,
                Duration::from_secs(30),
            )
            .map_err(|_| "allocation_git_changed")?;
            allocation.git_ready = true;
        }
    }
    cleanup(prepared, options, session, &allocation, store, clock)?;
    release(prepared, session, store)
}
