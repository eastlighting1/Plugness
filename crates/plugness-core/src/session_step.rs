//! Step-end order: checkpoint, handoff, committed Trail, latest-resume pointer.
use crate::{
    clock::Clock, session_lifecycle::Running, session_volume::Handoff, sqlite_store::Store,
};
use serde_json::{Value, json};
use std::time::Duration;
pub enum Mode<'a> {
    Copy,
    CopyGit {
        git: &'a crate::git_process::Runner,
        hooks: &'a plugness_platform::PrivateDirectory,
    },
    Git {
        base: &'a str,
        expected_head: &'a str,
        git: &'a crate::git_process::Runner,
        hooks: &'a plugness_platform::PrivateDirectory,
    },
}
#[derive(Debug)]
pub struct Error(pub &'static str);
pub fn checkpoint(
    run: &Running,
    store: &mut Store,
    mode: Mode<'_>,
    handoff: &Handoff<'_>,
    clock: &dyn Clock,
) -> Result<Value, Error> {
    let now = clock.now_ms().map_err(Error)?;
    let task = store
        .session_task(run.prepared.domain(), run.prepared.task_id())
        .map_err(|_| Error("task_read"))?;
    if task.state != "running"
        || task.lease_owner.as_deref() != Some(&run.owner)
        || task.lease_expires.is_none_or(|t| t <= now)
        || handoff.attempt_id != run.attempt
        || handoff.contract_version != task.contract_version
    {
        return Err(Error("step_identity_or_lease"));
    }
    let path: plugness_types::ProjectPath =
        format!(".plugness/state/sessions/{}/checkpoint.json", run.session)
            .parse()
            .map_err(|_| Error("session_id"))?;
    let lock_path = run.prepared.root().join(format!(
        ".plugness/state/sessions/{}/checkpoint.lock",
        run.session
    ));
    crate::private_state::new_file(&lock_path).map_err(|_| Error("checkpoint_lock"))?;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&lock_path)
        .map_err(|_| Error("checkpoint_lock"))?;
    let _lock = crate::file_lock::Guard::acquire(lock).map_err(|_| Error("checkpoint_busy"))?;
    let previous = crate::apply_backup::observe(run.prepared.root(), &path, 65536)
        .map_err(|_| Error("checkpoint_read"))?;
    let previous = previous
        .map(|b| {
            plugness_ir::document::parse_unique_json(&b).map_err(|_| Error("checkpoint_corrupt"))
        })
        .transpose()?;
    let pointer_step = previous
        .as_ref()
        .map(|v| {
            v["step"]
                .as_u64()
                .and_then(|n| n.checked_add(1))
                .ok_or(Error("checkpoint_corrupt"))
        })
        .transpose()?
        .unwrap_or(1);
    // Failed steps have no resume pointer, but still consume a step number.
    // Failure accounting belongs to the task and survives process restart.
    let (last_step, failures): (u64, u64) = store.connection.query_row(
        "SELECT COALESCE(MAX(CASE WHEN session=?3 THEN json_extract(payload,'$.step') END),0), COALESCE(SUM(CASE WHEN json_extract(payload,'$.checkpoint_error') IS NOT NULL THEN 1 ELSE 0 END),0) FROM trail WHERE domain=?1 AND task=?2 AND type='host_event' AND json_extract(payload,'$.event')='step_end'",
        rusqlite::params![run.prepared.domain().as_str(),run.prepared.task_id(),run.session],
        |row| Ok((row.get(0)?,row.get(1)?)),
    ).map_err(|_|Error("checkpoint_history"))?;
    let step = pointer_step.max(last_step.checked_add(1).ok_or(Error("step_overflow"))?);
    let attempt_checkpoint = || -> Result<Value, Error> {
        Ok(match &mode {
            Mode::Copy => {
                if std::fs::symlink_metadata(run.workcell.join(".git")).is_ok() {
                    return Err(Error("git_capability_required"));
                }
                let manifest = run
                    .volume
                    .checkpoint_all(&run.workcell, step)
                    .map_err(|_| Error("checkpoint_failed"))?;
                json!({"mode":"copy","manifest_sha256":plugness_ir::canonical::hash(&manifest).map_err(|_|Error("checkpoint_hash"))?})
            }
            Mode::CopyGit { git, hooks } => {
                let head = previous
                    .as_ref()
                    .and_then(|v| v["checkpoint"]["commit"].as_str());
                if previous.is_some() && head.is_none() {
                    return Err(Error("checkpoint_kind_changed"));
                }
                // A new session in an earlier Workcell continues its commits.
                let earlier = match head {
                    Some(_) => None,
                    None => crate::session_copy_git::head(
                        &run.workcell,
                        &crate::session_copy_git::Git { runner: git, hooks },
                    )
                    .map_err(|_| Error("checkpoint_failed"))?,
                };
                let head = head.or(earlier.as_deref());
                let result = crate::session_copy_git::checkpoint(
                    &run.workcell,
                    run.prepared.domain(),
                    run.prepared.task_id(),
                    &run.attempt,
                    step,
                    head,
                    &crate::session_copy_git::Git { runner: git, hooks },
                )
                .map_err(|_| Error("checkpoint_failed"))?;
                json!({"mode":"copy_git","commit":result.commit,"tree":result.tree})
            }
            Mode::Git {
                base,
                expected_head,
                git,
                hooks,
            } => {
                let resolved;
                let expected_head = if *expected_head == "HEAD" {
                    resolved = worktree_head(run.prepared.root(), &run.workcell, git)?;
                    resolved.as_str()
                } else { expected_head };
                let result = crate::session_checkpoint_git::checkpoint_step(
                    &run.workcell,
                    run.prepared.root(),
                    base,
                    expected_head,
                    run.prepared.domain(),
                    run.prepared.task_id(),
                    &run.attempt,
                    step,
                    git,
                    hooks,
                    Duration::from_secs(30),
                )
                .map_err(|_| Error("checkpoint_failed"))?;
                json!({"mode":"git","commit":result.commit,"tree":result.tree})
            }
        })
    };
    let checkpoint = attempt_checkpoint();
    let mut completed = handoff.completed.to_vec();
    let mut failed = handoff.failed.to_vec();
    if let Err(failure) = &checkpoint {
        failed.push(format!("Step {step} uncommitted: {}", failure.0));
    }
    if let Some(commit) = checkpoint.as_ref().ok().and_then(|v| v["commit"].as_str()) {
        completed.insert(0, format!("commit {commit}"));
    }
    let bound_handoff = Handoff {
        attempt_id: handoff.attempt_id,
        contract_version: handoff.contract_version,
        generated: handoff.generated,
        goal: handoff.goal,
        completed: &completed,
        verification: handoff.verification,
        failed: &failed,
        uncertain: handoff.uncertain,
        next: handoff.next,
        idempotency_keys: handoff.idempotency_keys,
    };
    let handoff = crate::session_volume::handoff(&bound_handoff)
        .map_err(|_| Error("handoff_invalid"))
        .and_then(|text| {
            run.volume
                .write_handoff(&text)
                .map(|()| text)
                .map_err(|_| Error("handoff_write"))
        });
    let record=store.append_masked_event(run.prepared.domain(),&plugness_ir::trail_record::Event{kind:"host_event".into(),time:now,session:Some(run.session.clone()),task:Some(run.prepared.task_id().into()),attempt:Some(run.attempt.clone()),actor:"plugness".into(),live_revision:run.live_revision,payload:json!({"event":"step_end","step":step,"commit":checkpoint.as_ref().ok().and_then(|v|v["commit"].as_str()),"result":if checkpoint.is_err() || handoff.is_err(){"failed"}else{"ok"},"uncommitted":checkpoint.is_err(),"checkpoint":checkpoint.as_ref().ok(),"checkpoint_error":checkpoint.as_ref().err().map(|e|e.0),"handoff_sha256":handoff.as_ref().ok().map(|text|plugness_ir::canonical::sha256_hex(text.as_bytes())),"handoff_error":handoff.as_ref().err().map(|e|e.0)})}).map_err(|_|Error("step_audit"))?;
    if checkpoint.is_err() && failures >= 1 {
        store
            .ledger_transition(
                run.prepared.domain(),
                &crate::ledger_transition::TransitionRequest {
                    task_id: run.prepared.task_id(),
                    clock: now,
                    actor: crate::ledger_transition::Actor::Core,
                    event: crate::ledger_transition::Event::FailRunning {
                        reason: "setup_failed".into(),
                        max_attempts: u64::MAX,
                    },
                },
            )
            .map_err(|_| Error("checkpoint_failure_transition"))?;
    }
    let checkpoint = checkpoint?;
    handoff?;
    let pointer = json!({"session":run.session,"domain":run.prepared.domain().as_str(),"attempt":run.attempt,"step":step,"checkpoint":checkpoint,"trail_seq":record["seq"]});
    crate::private_state::write(
        &run.prepared.root().join(path.as_str()),
        &plugness_ir::canonical::to_vec(&pointer).map_err(|_| Error("checkpoint_encode"))?,
        true,
    )
    .map_err(|_| Error("checkpoint_publish"))?;
    Ok(pointer)
}
/// The Workcell that the last attempt of this task left behind.
pub(crate) struct Earlier {
    pub path: std::path::PathBuf,
    pub copy_manifest: Option<Value>,
    pub baseline: Vec<u8>,
}
/// The session of the last attempt that started a host, with its start record.
pub(crate) fn last_session(
    store: &Store,
    root: &std::path::Path,
    domain: &plugness_types::DomainId,
    task: &str,
) -> Result<Option<(plugness_types::Name, Value)>, &'static str> {
    use rusqlite::OptionalExtension;
    let session: Option<String> = store
        .connection
        .query_row(
            "SELECT session_id FROM attempts WHERE domain=?1 AND task_id=?2 AND session_id IS NOT NULL ORDER BY started DESC LIMIT 1",
            rusqlite::params![domain.as_str(), task],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| "attempt_read_failed")?;
    let Some(session) = session else { return Ok(None) };
    let session: plugness_types::Name = session.parse().map_err(|_| "attempt_session_invalid")?;
    match crate::session_record::read(root, domain, &session) {
        Ok(record) => Ok(Some((session, record))),
        Err(crate::session_record::Error::Missing) => Ok(None),
        Err(_) => Err("session_record_failed"),
    }
}
pub(crate) fn earlier_workcell(
    store: &Store,
    prepared: &crate::session_preflight::Prepared,
    root: &crate::workcell_paths::WorkcellRoot,
    mode: &str,
    base: &str,
) -> Result<Option<Earlier>, &'static str> {
    let Ok(bound) = root.bind_existing(prepared.domain(), prepared.task_id()) else {
        return Ok(None);
    };
    let Some((session, record)) =
        last_session(store, prepared.root(), prepared.domain(), prepared.task_id())?
    else {
        return Ok(None);
    };
    let work = &record["workcell"];
    if work["path"].as_str().map(std::path::Path::new) != Some(bound.path())
        || work["mode"] != mode
        || work["base_commit"] != base
    {
        return Err("setup_failed");
    }
    let baseline = if mode == "copy" {
        let path: plugness_types::ProjectPath =
            format!(".plugness/state/sessions/{session}/baseline.json")
                .parse()
                .map_err(|_| "workcell_baseline_capture_failed")?;
        crate::apply_backup::observe(
            prepared.root(),
            &path,
            crate::workcell_diff::BASELINE_MAX_ENCODED_BYTES as u64,
        )
        .map_err(|_| "workcell_baseline_capture_failed")?
        .ok_or("workcell_baseline_capture_failed")?
    } else {
        Vec::new()
    };
    Ok(Some(Earlier {
        path: bound.path().to_owned(),
        copy_manifest: Some(record["copy_manifest"].clone()).filter(|v| !v.is_null()),
        baseline,
    }))
}
/// A host that ended inside a step left work that no step has committed, and
/// its conversation already reports that work as done. Commit it before the
/// conversation continues, so that both agree and nothing is lost.
pub(crate) fn recover_checkpoint(
    store: &mut Store,
    prepared: &crate::session_preflight::Prepared,
    selection: &crate::session_resume::Selection,
    record: &Value,
    mode: &crate::session_finish::Mode<'_>,
    clock: &dyn Clock,
) -> Result<Value, &'static str> {
    let session = selection.session_id();
    let name: plugness_types::Name = session.parse().map_err(|_| "resume_session_invalid")?;
    let workcell = std::path::Path::new(
        record["workcell"]["path"].as_str().ok_or("resume_record_missing")?,
    );
    let path: plugness_types::ProjectPath =
        format!(".plugness/state/sessions/{session}/checkpoint.json")
            .parse()
            .map_err(|_| "resume_checkpoint_invalid")?;
    let previous = crate::apply_backup::observe(prepared.root(), &path, 65536)
        .map_err(|_| "resume_checkpoint_invalid")?
        .map(|b| plugness_ir::document::parse_unique_json(&b).map_err(|_| "resume_checkpoint_invalid"))
        .transpose()?;
    let last: u64 = store
        .connection
        .query_row(
            "SELECT COALESCE(MAX(json_extract(payload,'$.step')),0) FROM trail WHERE domain=?1 AND session=?2 AND type='host_event' AND json_extract(payload,'$.event')='step_end'",
            rusqlite::params![prepared.domain().as_str(), session],
            |r| r.get(0),
        )
        .map_err(|_| "resume_checkpoint_invalid")?;
    let step = last.max(previous.as_ref().and_then(|v| v["step"].as_u64()).unwrap_or(0)) + 1;
    let (domain, task, attempt) = (prepared.domain(), prepared.task_id(), selection.attempt_id());
    let failed = "resume_checkpoint_failed";
    use crate::session_finish::Mode as Finish;
    let checkpoint = match mode {
        Finish::Copy => {
            let volume = crate::session_volume::Volume::open(prepared.root(), domain, &name)
                .map_err(|_| failed)?;
            let manifest = volume.checkpoint_all(workcell, step).map_err(|_| failed)?;
            json!({"mode":"copy","manifest_sha256":plugness_ir::canonical::hash(&manifest).map_err(|_| failed)?})
        }
        Finish::CopyGit { git, hooks } => {
            let git = crate::session_copy_git::Git { runner: git, hooks };
            let head = crate::session_copy_git::head(workcell, &git).map_err(|_| failed)?;
            let made = crate::session_copy_git::checkpoint(
                workcell, domain, task, attempt, step, head.as_deref(), &git,
            )
            .map_err(|_| failed)?;
            json!({"mode":"copy_git","commit":made.commit,"tree":made.tree})
        }
        Finish::Git { base, git, hooks, .. } => {
            let head = worktree_head(prepared.root(), workcell, git).map_err(|_| failed)?;
            let made = crate::session_checkpoint_git::checkpoint_step(
                workcell, prepared.root(), base, &head, domain, task, attempt, step, git, hooks,
                Duration::from_secs(30),
            )
            .map_err(|_| failed)?;
            json!({"mode":"git","commit":made.commit,"tree":made.tree})
        }
    };
    let event = store
        .append_masked_event(
            domain,
            &plugness_ir::trail_record::Event {
                kind: "host_event".into(),
                time: clock.now_ms()?,
                session: Some(session.into()),
                task: Some(task.into()),
                attempt: Some(attempt.into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"event":"step_end","step":step,"checkpoint":checkpoint,"recovered":true}),
            },
        )
        .map_err(|_| failed)?;
    let pointer = json!({"session":session,"domain":domain.as_str(),"attempt":attempt,"step":step,"checkpoint":checkpoint,"trail_seq":event["seq"]});
    crate::private_state::write(
        &prepared.root().join(path.as_str()),
        &plugness_ir::canonical::to_vec(&pointer).map_err(|_| failed)?,
        true,
    )
    .map_err(|_| failed)?;
    Ok(pointer)
}
fn worktree_head(
    root: &std::path::Path,
    workcell: &std::path::Path,
    git: &crate::git_process::Runner,
) -> Result<String, Error> {
    let args = ["-C".into(), workcell.as_os_str().to_owned(), "rev-parse".into(), "--verify".into(), "HEAD^{commit}".into()];
    let out = git
        .run(root, &args, Duration::from_secs(5), 4096)
        .map_err(|_| Error("checkpoint_failed"))?;
    Ok(String::from_utf8(out.stdout)
        .map_err(|_| Error("checkpoint_failed"))?
        .trim()
        .to_owned())
}
