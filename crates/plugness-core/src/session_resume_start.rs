//! Resume only a stored eligible host session, after its checkpoint is restored
//! or verified. Never chooses the host's most recent unrelated conversation.
use crate::{
    clock::Clock,
    session_driver::{Driver, StartContext},
    session_lifecycle::{Error, Options, Running},
    session_preflight::Prepared,
    session_resume::Selection,
    session_store::{Claim, StartAttempt},
    sqlite_store::Store,
};
use std::time::Duration;
pub enum Checkpoint<'a> {
    Copy {
        step: u64,
    },
    CopyGit {
        head: &'a str,
        git: &'a crate::git_process::Runner,
        hooks: &'a plugness_platform::PrivateDirectory,
    },
    Git {
        head: &'a str,
        git: &'a crate::git_process::Runner,
        hooks: &'a plugness_platform::PrivateDirectory,
    },
}
fn error(step: u8, reason: &'static str) -> Error {
    Error {
        step,
        reason,
        cleanup_failed: false,
        driver_reason: None,
    }
}
#[allow(clippy::too_many_arguments)]
pub fn resume(
    prepared: Prepared,
    selection: &Selection,
    options: Options<'_>,
    checkpoint: Checkpoint<'_>,
    store: &mut Store,
    driver: &mut dyn Driver,
    clock: &dyn Clock,
) -> Result<Running, Error> {
    let role = if crate::multiagent::authority::delegated_tools(
        store,
        prepared.domain(),
        prepared.task_id(),
    )
    .map_err(|_| error(1, "task_read_failed"))?
    .is_some()
    {
        plugness_ir::tool_exposure::Role::Sub
    } else {
        plugness_ir::tool_exposure::Role::Main
    };
    if *options.expected_tools
        != crate::session_lifecycle::expected_tools_for_role(&prepared, role)?
    {
        return Err(error(1, "tool_port_expectation_mismatch"));
    }
    if selection.domain() != prepared.domain()
        || selection.task_id() != prepared.task_id()
        || selection.host() != prepared.host()
    {
        return Err(error(1, "resume_identity_mismatch"));
    }
    let session: plugness_types::Name = selection
        .session_id()
        .parse()
        .map_err(|_| error(1, "resume_session_invalid"))?;
    let record = crate::session_record::read(prepared.root(), prepared.domain(), &session)
        .map_err(|_| error(1, "resume_record_missing"))?;
    if record["snapshot_id"] != prepared.snapshot().as_str()
        || record["blueprint"] != prepared.blueprint().as_str()
        || record["fingerprint_sha256"] != selection.fingerprint().as_str()
        || record["fingerprint"]["brief_hash"] != prepared.brief().fingerprint_brief_hash
        || record["fingerprint"]["host"]["binary_version"] != prepared.host_version()
    {
        return Err(error(1, "resume_immutable_mismatch"));
    }
    prepared.recheck().map_err(|e| error(e.step, e.reason))?;
    let checkpoint_path: plugness_types::ProjectPath = format!(
        ".plugness/state/sessions/{}/checkpoint.json",
        session.as_str()
    )
    .parse()
    .map_err(|_| error(1, "resume_checkpoint_invalid"))?;
    let checkpoint_bytes = crate::apply_backup::observe(prepared.root(), &checkpoint_path, 65536)
        .map_err(|_| error(1, "resume_checkpoint_invalid"))?
        .ok_or_else(|| error(1, "resume_checkpoint_missing"))?;
    let latest = plugness_ir::document::parse_unique_json(&checkpoint_bytes)
        .map_err(|_| error(1, "resume_checkpoint_invalid"))?;
    if latest["domain"] != prepared.domain().as_str() || latest["session"] != session.as_str() {
        return Err(error(1, "resume_checkpoint_identity"));
    }
    let tx = store
        .connection
        .transaction()
        .map_err(|_| error(1, "resume_checkpoint_audit"))?;
    let audit = crate::trail_store::read_in(
        &tx,
        prepared.domain(),
        latest["trail_seq"]
            .as_u64()
            .ok_or_else(|| error(1, "resume_checkpoint_audit"))?,
    )
    .map_err(|_| error(1, "resume_checkpoint_audit"))?
    .ok_or_else(|| error(1, "resume_checkpoint_audit"))?;
    if audit["session"] != session.as_str()
        || audit["task"] != prepared.task_id()
        || audit["payload"]["event"] != "step_end"
        || audit["payload"]["step"] != latest["step"]
        || audit["payload"]["checkpoint"] != latest["checkpoint"]
    {
        return Err(error(1, "resume_checkpoint_audit"));
    }
    tx.commit()
        .map_err(|_| error(1, "resume_checkpoint_audit"))?;
    match &checkpoint {
        Checkpoint::Copy { step } => {
            if latest["step"] != *step || latest["checkpoint"]["mode"] != "copy" {
                return Err(error(1, "resume_checkpoint_not_latest"));
            }
            let path: plugness_types::ProjectPath = format!(
                ".plugness/state/sessions/{}/checkpoint-{step}.json",
                session.as_str()
            )
            .parse()
            .map_err(|_| error(1, "resume_checkpoint_invalid"))?;
            let bytes = crate::apply_backup::observe(prepared.root(), &path, 1024 * 1024)
                .map_err(|_| error(1, "resume_checkpoint_invalid"))?
                .ok_or_else(|| error(1, "resume_checkpoint_missing"))?;
            if latest["checkpoint"]["manifest_sha256"] != plugness_ir::canonical::sha256_hex(&bytes)
            {
                return Err(error(1, "resume_checkpoint_changed"));
            }
        }
        Checkpoint::CopyGit { head, .. } => {
            if latest["checkpoint"]["mode"] != "copy_git" || latest["checkpoint"]["commit"] != *head
            {
                return Err(error(1, "resume_checkpoint_not_latest"));
            }
        }
        Checkpoint::Git { head, .. } => {
            if latest["checkpoint"]["mode"] != "git" || latest["checkpoint"]["commit"] != *head {
                return Err(error(1, "resume_checkpoint_not_latest"));
            }
        }
    }
    let now = clock.now_ms().map_err(|_| error(5, "clock_failed"))?;
    store
        .claim_session_resume(
            prepared.domain(),
            &Claim {
                task_id: prepared.task_id(),
                owner: options.owner,
                lease_id: options.lease,
                clock: now,
                lease_ms: options.lease_ms,
                max_concurrent: options.max_concurrent,
                budget_open: options.budget_open,
            },
            selection,
        )
        .map_err(|_| error(5, "resume_claim_conflict"))?;
    let setup = (|| -> Result<Running, Error> {
        let root =
            crate::workcell_paths::WorkcellRoot::open(prepared.root(), options.workcell_root)
                .map_err(|_| error(6, "resume_failed"))?;
        let bound = root
            .bind_existing(prepared.domain(), prepared.task_id())
            .map_err(|_| error(6, "resume_failed"))?;
        let stored = std::path::Path::new(
            record["workcell"]["path"]
                .as_str()
                .ok_or_else(|| error(6, "resume_failed"))?,
        );
        if bound.path() != stored {
            return Err(error(6, "resume_failed"));
        }
        let volume =
            crate::session_volume::Volume::open(prepared.root(), prepared.domain(), &session)
                .map_err(|_| error(6, "resume_failed"))?;
        match checkpoint {
            Checkpoint::Copy { step } => {
                if record["workcell"]["mode"] != "copy" {
                    return Err(error(6, "resume_failed"));
                }
                volume
                    .restore_copy(bound.path(), step)
                    .map_err(|_| error(6, "resume_failed"))?;
            }
            Checkpoint::CopyGit { head, git, hooks } => {
                if record["workcell"]["mode"] != "copy" {
                    return Err(error(6, "resume_failed"));
                }
                crate::session_copy_git::restore(
                    bound.path(),
                    prepared.domain(),
                    prepared.task_id(),
                    head,
                    &crate::session_copy_git::Git { runner: git, hooks },
                )
                .map_err(|_| error(6, "resume_failed"))?;
            }
            Checkpoint::Git { head, git, hooks } => {
                if record["workcell"]["mode"] != "worktree" {
                    return Err(error(6, "resume_failed"));
                }
                let base = record["workcell"]["base_commit"]
                    .as_str()
                    .ok_or_else(|| error(6, "resume_failed"))?;
                crate::session_checkpoint_git::verify_resume(
                    bound.path(),
                    prepared.root(),
                    base,
                    head,
                    git,
                    hooks,
                    Duration::from_secs(30),
                )
                .map_err(|_| error(6, "resume_failed"))?;
            }
        }
        crate::agent_auth::issue_session(
            prepared.root(),
            store,
            prepared.domain(),
            session.as_str(),
            prepared.blueprint().as_str(),
            prepared.task_id(),
        )
        .map_err(|_| error(7, "agent_token_failed"))?;
        let host_directory = volume.host_directory();
        let network = crate::session_network::start(&prepared, session.as_str(), role)
            .map_err(|reason| error(8, reason))?;
        driver
            .configure_network(
                &network
                    .as_ref()
                    .map(|p| p.environment())
                    .unwrap_or_default(),
            )
            .map_err(|e| error(8, e.reason))?;
        crate::startup_host_recovery::prepare(prepared.root(),prepared.domain(),prepared.task_id(),options.attempt,session.as_str(),driver).map_err(|_|error(9,"host_identity_unavailable"))?;
        let pid = driver
            .start(&StartContext {
                session_id: session.as_str(),
                workcell: bound.path(),
                host_directory: &host_directory,
                brief: &prepared.brief().text,
                resume_session: Some(selection.session_id()),
            })
            .map_err(|_| error(9, "resume_failed"))?;
        if let Some(identity)=driver.recovery_identity().map_err(|_|error(9,"host_identity_unavailable"))? {if identity.pid!=pid{return Err(error(9,"host_identity_mismatch"))}crate::startup_host_recovery::remember(prepared.root(),prepared.domain(),prepared.task_id(),options.attempt,session.as_str(),&identity).map_err(|_|error(9,"host_identity_unavailable"))?;}
        let attempt = StartAttempt {
            task_id: prepared.task_id(),
            owner: options.owner,
            attempt_id: options.attempt,
            session_id: session.as_str(),
            host: prepared.host(),
            fingerprint: selection.fingerprint(),
            clock: clock.now_ms().map_err(|_| error(9, "clock_failed"))?,
            host_pid: Some(pid),
        };
        store
            .start_session_attempt(prepared.domain(), &attempt)
            .map_err(|_| error(9, "resume_failed"))?;
        if driver
            .loaded_tools(options.tool_check_timeout)
            .map_err(|_| error(10, "host_start_failed"))?
            != *options.expected_tools
        {
            return Err(error(11, "tool_mismatch"));
        }
        store
            .session_running(
                prepared.domain(),
                &StartAttempt {
                    clock: clock.now_ms().map_err(|_| error(12, "clock_failed"))?,
                    ..attempt
                },
                true,
            )
            .map_err(|_| error(12, "lease_lost"))?;
        driver
            .bind_runtime(
                &prepared,
                session.as_str(),
                options.attempt,
                options.owner,
                store,
                clock.now_ms().map_err(|_| error(12, "clock_failed"))?,
            )
            .map_err(|e| error(12, e.reason))?;
        Ok(Running {
            steered: Default::default(),
            network,
            workcell: bound.path().to_owned(),
            volume,
            live_revision: record["live_revision_at_start"]
                .as_u64()
                .ok_or_else(|| error(7, "resume_failed"))?,
            copy_manifest: if record["copy_manifest"].is_null() {
                None
            } else {
                Some(record["copy_manifest"].clone())
            },
            session: session.as_str().into(),
            attempt: options.attempt.into(),
            owner: options.owner.into(),
            fingerprint: selection.fingerprint().clone(),
            prepared,
        })
    })();
    match setup {
        Ok(run) => Ok(run),
        Err(mut failure) => {
            failure.cleanup_failed = driver.stop().is_err();
            if store.session_task(selection.domain(),selection.task_id()).is_ok_and(|task|task.state=="reconcile") {
                return Err(failure);
            }
            if let Ok(now) = clock.now_ms() {
                if store
                    .fail_session_setup(
                        selection.domain(),
                        selection.task_id(),
                        "resume_failed",
                        now,
                    )
                    .is_err()
                {
                    failure.cleanup_failed = true;
                }
            } else {
                failure.cleanup_failed = true;
            }
            Err(failure)
        }
    }
}
