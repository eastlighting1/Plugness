//! Durable, private delivery inputs. The ledger row is the commit point; blobs
//! are immutable and hash checked before an interrupted check can be resumed.
use super::*;
use rusqlite::{OptionalExtension, params};
fn sql(_: rusqlite::Error) -> Error {
    Error::Invalid("pending_store")
}
fn key(task: &str, attempt: &str) -> String {
    format!("idem/delivery/{task}/{attempt}")
}
fn write_row(
    run: &Delivery,
    store: &Store,
    value: &Value,
    clock: i64,
    publication: bool,
) -> Result<(), Error> {
    let bytes = serde_json::to_vec(value).map_err(|_| Error::Invalid("pending_json"))?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(Error::Invalid("pending_limit"));
    }
    let generation = value["generation"]
        .as_u64()
        .ok_or(Error::Invalid("pending_generation"))?
        .to_string();
    let changed = if publication {
        store.connection.execute("UPDATE result_cache SET result=?1 WHERE domain=?2 AND key=?3 AND blueprint_hash='pending-delivery' AND data_version=?4",params![bytes,run.prepared.domain().as_str(),key(run.prepared.task_id(),&run.attempt),generation]).map_err(sql)?
    } else {
        store.connection.execute("INSERT INTO result_cache(domain,key,blueprint_hash,data_version,plugness_version,result,created,expires) VALUES(?1,?2,'pending-delivery',?3,?4,?5,?6,9223372036854775807) ON CONFLICT(domain,key) DO UPDATE SET result=excluded.result,data_version=excluded.data_version WHERE result_cache.blueprint_hash='pending-delivery' AND (CAST(result_cache.data_version AS INTEGER)<CAST(excluded.data_version AS INTEGER) OR result_cache.result=excluded.result)", params![run.prepared.domain().as_str(),key(run.prepared.task_id(), &run.attempt),generation,env!("CARGO_PKG_VERSION"),bytes,clock]).map_err(sql)?
    };
    if changed != 1 {
        return Err(Error::Invalid("pending_delivery_conflict"));
    }
    Ok(())
}
fn read(store: &Store, domain: &DomainId, task: &str, attempt: &str) -> Result<Value, Error> {
    let bytes: Vec<u8> = store.connection.query_row("SELECT result FROM result_cache WHERE domain=?1 AND key=?2 AND blueprint_hash='pending-delivery'",params![domain.as_str(),key(task,attempt)],|r|r.get(0)).map_err(sql)?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(Error::Invalid("pending_limit"));
    }
    serde_json::from_slice(&bytes).map_err(|_| Error::Invalid("pending_json"))
}
pub(super) fn save(
    run: &Delivery,
    store: &mut Store,
    output: &Value,
    files: &[File],
    planned: &[Value],
    clock: i64,
) -> Result<(), Error> {
    let eligible: bool = store.connection.query_row("SELECT EXISTS(SELECT 1 FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id WHERE t.domain=?1 AND t.task_id=?2 AND t.state='running' AND a.attempt_id=?3 AND a.session_id=?4 AND a.contract_version=t.contract_version AND a.ended IS NULL)",params![run.prepared.domain().as_str(),run.prepared.task_id(),run.attempt,run.session],|r|r.get(0)).map_err(sql)?;
    if !eligible { return Err(Error::Invalid("pending_attempt")); }
    let directory =
        crate::private_state::directory(run.prepared.root(), ".plugness/state/pending-delivery")
            .map_err(|_| Error::Invalid("pending_directory"))?;
    let mut blobs = Vec::new();
    for f in files {
        let hash = plugness_ir::canonical::sha256_hex(&f.bytes);
        let path = directory.join(&hash);
        match crate::private_state::write(&path, &f.bytes, false) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let rel = format!(".plugness/state/pending-delivery/{hash}")
                    .parse()
                    .map_err(|_| Error::Invalid("pending_path"))?;
                if crate::apply_backup::observe(run.prepared.root(), &rel, 64 * 1024 * 1024)
                    .map_err(|_| Error::Invalid("pending_blob"))?
                    != Some(f.bytes.clone())
                {
                    return Err(Error::Invalid("pending_blob"));
                }
            }
            Err(_) => return Err(Error::Invalid("pending_blob")),
        }
        blobs.push(json!({"name":f.name,"sha256":hash,"size":f.bytes.len()}));
    }
    // One attempt delivers again after a failed check and after each amendment.
    let status = store.ledger_status(run.prepared.domain(), run.prepared.task_id())?;
    let generation = status["check_failures"]
        .as_u64()
        .zip(status["contract_version"].as_u64())
        .map(|(failures, version)| failures + version.saturating_sub(1))
        .ok_or(Error::Invalid("pending_generation"))?;
    write_row(
        run,
        store,
        &json!({"schema":1,"generation":generation,"session":run.session,"attempt":run.attempt,"snapshot":run.prepared.snapshot().as_str(),"output":output,"files":blobs,"planned":planned,"published":false}),
        clock,
        false,
    )
}
pub(super) fn published(
    run: &Delivery,
    store: &Store,
    version: &str,
    check_ref: u64,
    clock: i64,
) -> Result<(), Error> {
    let mut value = read(
        store,
        run.prepared.domain(),
        run.prepared.task_id(),
        &run.attempt,
    )?;
    value["published"] = json!(true);
    value["artifact_version"] = json!(version);
    value["check_result_ref"] = json!(check_ref);
    write_row(run, store, &value, clock, true)
}
/// Requires a trusted executor and scanner supplied by the admitted daemon.
/// The persisted record grants no new host/process execution authority.
pub fn recover(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    task: &str,
    executor: &mut impl Executor,
    shield: &mut impl OutputShield,
    clock: &dyn Clock,
) -> Result<(), Error> {
    recover_inner(root, store, domain, task, executor, shield, clock, true)
}
pub fn recover_without_commands(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    task: &str,
    clock: &dyn Clock,
) -> Result<(), Error> {
    struct NoCommands;
    impl Executor for NoCommands {
        fn run(
            &mut self,
            command: &crate::output_check::CommandSpec,
        ) -> crate::output_check::CommandResult {
            crate::output_check::CommandResult::error(
                &command.id,
                "recovery_executor_not_configured",
            )
        }
    }
    recover_inner(
        root,
        store,
        domain,
        task,
        &mut NoCommands,
        &mut NoSelectedShield,
        clock,
        false,
    )
}
fn recover_inner(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    task: &str,
    executor: &mut impl Executor,
    shield: &mut impl OutputShield,
    clock: &dyn Clock,
    commands_available: bool,
) -> Result<(), Error> {
    let row: Option<(String,String)> = store.connection.query_row("SELECT a.attempt_id,a.session_id FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.task_id=?2 AND t.state='checking' AND a.contract_version=t.contract_version ORDER BY a.started DESC,a.attempt_id DESC LIMIT 1",params![domain.as_str(),task],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(sql)?;
    let Some((attempt, session)) = row else {
        return Err(Error::Invalid("pending_attempt"));
    };
    let value = read(store, domain, task, &attempt)?;
    if value["schema"] != 1 || value["session"] != session || value["attempt"] != attempt {
        return Err(Error::Invalid("pending_identity"));
    }
    let record = crate::session_record::read(
        root,
        domain,
        &session
            .parse()
            .map_err(|_| Error::Invalid("pending_session"))?,
    )
    .map_err(|_| Error::Invalid("pending_session"))?;
    if record["task_id"] != task
        || record["attempt_id"] != attempt
        || record["snapshot_id"] != value["snapshot"]
    {
        return Err(Error::Invalid("pending_identity"));
    }
    let digest: Sha256 = record["snapshot_id"]
        .as_str()
        .ok_or(Error::Invalid("pending_snapshot"))?
        .parse()
        .map_err(|_| Error::Invalid("pending_snapshot"))?;
    let ir = crate::session_snapshot::load_record(root,&record,&digest)
        .map_err(|_| Error::Invalid("pending_snapshot"))?;
    let run = Delivery {
        prepared: PreparedView {
            root: root.to_owned(),
            ir,
            snapshot: digest,
            domain: domain.clone(),
            blueprint: record["blueprint"]
                .as_str()
                .ok_or(Error::Invalid("pending_blueprint"))?
                .parse()
                .map_err(|_| Error::Invalid("pending_blueprint"))?,
            task: task.into(),
        },
        session,
        attempt,
        workcell: PathBuf::from(
            record["workcell"]["path"]
                .as_str()
                .ok_or(Error::Invalid("pending_workcell"))?,
        ),
        live_revision: record["live_revision_at_start"]
            .as_u64()
            .ok_or(Error::Invalid("pending_live"))?,
    };
    let planned = value["planned"]
        .as_array()
        .ok_or(Error::Invalid("pending_plan"))?
        .clone();
    let entries = value["files"]
        .as_array()
        .ok_or(Error::Invalid("pending_files"))?;
    if entries.is_empty() || entries.len() > 257 || planned.len() != entries.len() {
        return Err(Error::Invalid("pending_files"));
    }
    let mut files = Vec::new();
    let mut total = 0usize;
    for (entry, plan) in entries.iter().zip(&planned) {
        let hash: Sha256 = entry["sha256"]
            .as_str()
            .ok_or(Error::Invalid("pending_hash"))?
            .parse()
            .map_err(|_| Error::Invalid("pending_hash"))?;
        let name = entry["name"]
            .as_str()
            .ok_or(Error::Invalid("pending_name"))?;
        let name_path: ProjectPath = name.parse().map_err(|_| Error::Invalid("pending_name"))?;
        let rel = format!(".plugness/state/pending-delivery/{}", hash.as_str())
            .parse()
            .map_err(|_| Error::Invalid("pending_path"))?;
        let bytes = crate::apply_backup::observe(root, &rel, 64 * 1024 * 1024)
            .map_err(|_| Error::Invalid("pending_blob"))?
            .ok_or(Error::Invalid("pending_blob"))?;
        total = total
            .checked_add(bytes.len())
            .filter(|v| *v <= 256 * 1024 * 1024)
            .ok_or(Error::Invalid("pending_limit"))?;
        if plugness_ir::canonical::sha256_hex(&bytes) != hash.as_str()
            || entry["size"] != bytes.len()
            || plan["checksum"] != format!("sha256:{}", hash.as_str())
        {
            return Err(Error::Invalid("pending_blob"));
        }
        if value["published"] != true
            && name != "workcell.diff"
            && crate::apply_backup::observe(&run.workcell, &name_path, 64 * 1024 * 1024)
                .map_err(|_| Error::Invalid("pending_workcell"))?
                != Some(bytes.clone())
        {
            return Err(Error::Invalid("pending_workcell_changed"));
        }
        files.push(File {
            name: name.into(),
            bytes,
        });
    }
    if value["published"] == true {
        let version = crate::ledger_transition::artifact_version(&planned)?;
        if value["artifact_version"] != version {
            return Err(Error::Invalid("pending_plan"));
        }
        let local = Local::open(root).map_err(Error::Storage)?;
        for (file, plan) in files.iter().zip(&planned) {
            if local
                .get(
                    store,
                    domain,
                    plan["key"].as_str().ok_or(Error::Invalid("pending_plan"))?,
                    now(clock)?,
                )
                .map_err(Error::Storage)?
                != file.bytes
            {
                return Err(Error::Invalid("pending_artifact_conflict"));
            }
        }
        let spec = &run.prepared.ir()["resources"]
            .as_array()
            .ok_or(Error::Invalid("invalid_ir"))?
            .iter()
            .find(|r| r["kind"] == "Blueprint" && r["name"] == run.prepared.blueprint().as_str())
            .ok_or(Error::Invalid("missing_blueprint"))?["spec"];
        if let Some(check) = spec["check"].as_str() {
            let resource = run.prepared.ir()["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["kind"] == "Check" && r["name"] == check)
                .ok_or(Error::Invalid("check_missing"))?;
            if Contract::from_snapshot(check, &resource["spec"])
                .map_err(Error::Invalid)?
                .auto_accept()
            {
                transition(
                    store,
                    &run,
                    clock,
                    Event::Accept {
                        attempt: run.attempt.clone(),
                        artifact_version: version,
                        check_result_ref: value["check_result_ref"]
                            .as_u64()
                            .ok_or(Error::Invalid("pending_check"))?,
                        rationale: "Recovered pinned Check permits automatic acceptance".into(),
                        auto_accept: true,
                    },
                )?;
            }
        }
        return Ok(());
    }
    if !commands_available {
        let resources = run.prepared.ir()["resources"]
            .as_array()
            .ok_or(Error::Invalid("invalid_ir"))?;
        let bp = &resources
            .iter()
            .find(|r| r["kind"] == "Blueprint" && r["name"] == run.prepared.blueprint().as_str())
            .ok_or(Error::Invalid("missing_blueprint"))?["spec"];
        if let Some(name) = bp["check"].as_str() {
            let check = &resources
                .iter()
                .find(|r| r["kind"] == "Check" && r["name"] == name)
                .ok_or(Error::Invalid("check_missing"))?["spec"];
            if check["commands"].as_array().is_some_and(|a| !a.is_empty()) {
                return Err(Error::Invalid("recovery_executor_not_configured"));
            }
        }
    }
    deliver_inner(
        &run,
        store,
        Report {
            output: &value["output"],
            summary: "Recovered pending delivery",
            artifacts: &[],
            diff: &[],
        },
        executor,
        shield,
        clock,
        Some((files, planned)),
    )?;
    Ok(())
}
