//! Durable native host containment ownership and R0 recovery.
//! Only the trusted driver can publish a process token. Recovery never turns a
//! bare Ledger PID or a caller-supplied identifier into termination authority.
use crate::{
    ledger_transition::{Actor, Event, TransitionRequest},
    session_store::Error,
    sqlite_store::Store,
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
fn rejected() -> Error {
    Error::Rejected("host_recovery_ownership_invalid")
}
fn folder(root: &Path, domain: &DomainId) -> Result<PathBuf, Error> {
    crate::private_state::directory(
        root,
        &format!(".plugness/state/process-owners/{}", domain.as_str()),
    )
    .map_err(|_| rejected())
}
pub fn prepare(root:&Path,domain:&DomainId,task:&str,attempt:&str,session:&str,driver:&mut dyn crate::session_driver::Driver)->Result<(),Error>{
    let mut random=[0u8;32];getrandom::fill(&mut random).map_err(|_|rejected())?;let token=random.iter().map(|b|format!("{b:02x}")).collect::<String>();
    if !driver.configure_recovery(&token).map_err(|_|rejected())? {return Ok(())}
    if ![task,attempt,session].iter().all(|v|crate::session_store::id(v)){return Err(rejected())}
    let owner=plugness_platform::process_identity::capture(std::process::id()).map_err(|_|rejected())?.ok_or_else(rejected)?;
    let value=json!({"owner_pid":owner.pid,"owner_birth":owner.birth,"schema":1,"domain":domain.as_str(),"task":task,"attempt":attempt,"session":session,"pid":0,"birth":"pending","token":token,"terminated":false});
    crate::private_state::write(&folder(root,domain)?.join(format!("{attempt}.json")),&serde_json::to_vec(&value).map_err(|_|rejected())?,false).map_err(|_|rejected())
}
pub fn remember(
    root: &Path,
    domain: &DomainId,
    task: &str,
    attempt: &str,
    session: &str,
    identity: &plugness_platform::process_identity::Identity,
) -> Result<(), Error> {
    if ![task, attempt, session]
        .iter()
        .all(|v| crate::session_store::id(v))
        || identity
            .group_token
            .as_ref()
            .is_none_or(|v| v.len() != 64 || !v.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(rejected());
    }
    let owner=plugness_platform::process_identity::capture(std::process::id()).map_err(|_|rejected())?.ok_or_else(rejected)?;
    let value = json!({"owner_pid":owner.pid,"owner_birth":owner.birth,"schema":1,"domain":domain.as_str(),"task":task,"attempt":attempt,"session":session,"pid":identity.pid,"birth":identity.birth,"token":identity.group_token,"terminated":false});
    let path = folder(root, domain)?.join(format!("{attempt}.json"));
    let replacing=path.exists();
    if replacing {let previous=records(root,domain)?.into_iter().find(|(p,_)|p.file_name()==path.file_name()).ok_or_else(rejected)?.1;if previous["pid"]!=0||previous["token"]!=value["token"]||previous["task"]!=task||previous["terminated"]!=false{return Err(rejected())}}
    crate::private_state::write(
        &path,
        &serde_json::to_vec(&value).map_err(|_| rejected())?,
        replacing,
    )
    .map_err(|_| rejected())
}
fn records(root: &Path, domain: &DomainId) -> Result<Vec<(PathBuf, Value)>, Error> {
    let path = folder(root, domain)?;
    let directory =
        plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(&path))
            .map_err(|_| rejected())?;
    let mut entries = vec![];
    let mut examined=0;
    for entry in std::fs::read_dir(directory.path()).map_err(|_| rejected())? {
        examined+=1;
        if examined > 10000 {
            return Err(rejected());
        }
        let entry = entry.map_err(|_| rejected())?;
        let name = entry.file_name().into_string().map_err(|_| rejected())?;
        if name.starts_with(".plugness-private-") {drop(directory.open_file(&name).map_err(|_|rejected())?);std::fs::remove_file(directory.path().join(&name)).map_err(|_|rejected())?;continue}
        if !name.ends_with(".json") {
            return Err(rejected());
        }
        let mut bytes = vec![];
        directory
            .open_file(&name)
            .map_err(|_| rejected())?
            .take(16385)
            .read_to_end(&mut bytes)
            .map_err(|_| rejected())?;
        if bytes.len() > 16384 {
            return Err(rejected());
        }
        let v = plugness_ir::document::parse_unique_json(&bytes).map_err(|_| rejected())?;
        if v.as_object().is_none_or(|v|v.len()!=11)||v["token"].as_str().is_none_or(|v|v.len()!=64||!v.bytes().all(|b|b.is_ascii_hexdigit()))||v["owner_pid"].as_u64().is_none_or(|p|p==0||p>u32::MAX as u64)||v["owner_birth"].as_str().is_none_or(str::is_empty)||v["schema"] != 1
            || v["domain"] != domain.as_str()
            || v["terminated"].as_bool().is_none()
            || v["pid"]
                .as_u64()
                .is_none_or(|p| p > u32::MAX as u64)
            || v["birth"].as_str().is_none_or(str::is_empty)
            || ["task", "attempt", "session"]
                .iter()
                .any(|k| v[k].as_str().is_none_or(|s| !crate::session_store::id(s)))
            || name != format!("{}.json", v["attempt"].as_str().unwrap())
        {
            return Err(rejected());
        }
        entries.push((entry.path(), v));
    }
    Ok(entries)
}
fn stop_record(path: &Path, value: &mut Value) -> Result<(), Error> {
    if value["terminated"] == true {
        return Ok(());
    }
    let identity = plugness_platform::process_identity::Identity {
        pid: value["pid"].as_u64().unwrap() as u32,
        birth: value["birth"].as_str().unwrap().into(),
        group_token: value["token"].as_str().map(str::to_owned),
    };
    plugness_platform::process_identity::terminate(&identity, Duration::from_secs(5))
        .map_err(|_| Error::Rejected("host_shutdown_unconfirmed"))?;
    value["terminated"] = json!(true);
    crate::private_state::write(
        path,
        &serde_json::to_vec(value).map_err(|_| rejected())?,
        true,
    )
    .map_err(|_| rejected())
}
/// Must run before claimed leases are released: a killed startup may have
/// spawned a native host before it inserted its attempt row.
pub fn stop_orphans(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    clock: i64,
) -> Result<Vec<String>, Error> {
    let mut stopped = std::collections::BTreeSet::new();
    for (path, mut value) in records(root, domain)? {
        let task = value["task"].as_str().unwrap().to_owned();
        let state = store.session_task(domain, &task)?;
        let owner_alive=plugness_platform::process_identity::capture(value["owner_pid"].as_u64().unwrap() as u32).map_err(|_|Error::Rejected("host_owner_observation_failed"))?.is_some_and(|observed|observed.birth==value["owner_birth"].as_str().unwrap());
        if owner_alive && state.lease_expires.is_some_and(|expires|expires>clock) && value["terminated"]==false {continue}
        stop_record(&path, &mut value)?;
        if state.state == "claimed" {
            let tx = store
                .connection
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let changed=tx.execute("UPDATE attempts SET ended=?4,outcome='lost' WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND ended IS NULL",rusqlite::params![domain.as_str(),task,value["attempt"].as_str().unwrap(),clock])?;
            if changed > 0 {
                crate::trail_store::append_in(
                    &tx,
                    domain,
                    &plugness_ir::trail_record::Event {
                        kind: "host_event".into(),
                        time: clock,
                        session: Some(value["session"].as_str().unwrap().into()),
                        task: Some(task.clone()),
                        attempt: Some(value["attempt"].as_str().unwrap().into()),
                        actor: "plugness".into(),
                        live_revision: 0,
                        payload: json!({"event":"startup_host_lost","confirmed_absent":true}),
                    },
                )?;
            }
            tx.commit()?;
        }
        if matches!(
            state.state.as_str(),
            "running" | "waiting" | "checking" | "reconcile" | "cancelling"
        ) {
            stopped.insert(task);
        }
    }
    Ok(stopped.into_iter().collect())
}
pub fn recover_task(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    task: &str,
    clock: i64,
    max_attempts: u64,
) -> Result<(), Error> {
    let state = store.session_task(domain, task)?;
    use rusqlite::OptionalExtension;
    let active:Option<String>=store.connection.query_row("SELECT attempt_id FROM attempts WHERE domain=?1 AND task_id=?2 AND ended IS NULL ORDER BY started DESC LIMIT 1",rusqlite::params![domain.as_str(),task],|r|r.get(0)).optional()?;
    let mut found = false;
    for (path, mut value) in records(root, domain)? {
        if value["task"] == task
            && active
                .as_ref()
                .is_some_and(|attempt| value["attempt"] == attempt.as_str())
        {
            stop_record(&path, &mut value)?;
            found = true;
        }
    }
    if !found {
        return Err(Error::Rejected("host_recovery_owner_missing"));
    }
    let event = match state.state.as_str() {
        "checking" | "reconcile" | "queued" | "claimed" | "done" | "failed" | "cancelled" => {
            return Ok(());
        }
        "running" if state.attempt_count >= max_attempts => Event::FailRunning {
            reason: "retries_exhausted".into(),
            max_attempts,
        },
        "running" => Event::HostLost {
            confirmed_absent: true,
            max_attempts,
            not_before: clock,
        },
        "waiting" => Event::WaitExpired { host_gone: true },
        "cancelling" => Event::HostTerminated {
            max_attempts,
            not_before: clock,
        },
        _ => return Err(rejected()),
    };
    let result = store.ledger_transition(
        domain,
        &TransitionRequest {
            task_id: task,
            clock,
            actor: Actor::Core,
            event,
        },
    );
    match result {
        Ok(_) => Ok(()),
        Err(Error::Rejected("write_unresolved")) => store
            .ledger_transition(
                domain,
                &TransitionRequest {
                    task_id: task,
                    clock,
                    actor: Actor::Core,
                    event: Event::WriteUnconfirmed,
                },
            )
            .map(|_| ()),
        Err(e) => Err(e),
    }
}
