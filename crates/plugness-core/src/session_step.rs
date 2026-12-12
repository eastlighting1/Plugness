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
