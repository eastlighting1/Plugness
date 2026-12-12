//! Terminal cleanup is permitted only after a checksum-verified saved diff.
use crate::{
    clock::Clock, session_driver::Driver, session_lifecycle::Running, sqlite_store::Store,
};
use plugness_types::ProjectPath;
use serde_json::json;
mod recovery;
pub use recovery::recover_pending;
use std::{
    path::Path,
    time::{Duration, Instant},
};
#[derive(Debug)]
pub struct Error {
    pub reason: &'static str,
}
fn error(reason: &'static str) -> Error {
    Error { reason }
}
/// Called only after host shutdown and diagnostic preservation. Clear the
/// Windows read-only attribute on a verified ordinary single-link child; ACLs
/// and parent bindings are preserved. Never chmod Unix files world-writable.
pub(crate) fn remove_owned_file(path: &Path) -> Result<(), Error> {
    let parent = plugness_platform::DirectoryBinding::open(
        path.parent().ok_or_else(|| error("cleanup_path"))?,
    )
    .map_err(|_| error("cleanup_binding"))?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| error("cleanup_path"))?;
    let file = parent
        .open_source_file(name)
        .map_err(|_| error("cleanup_file"))?;
    #[cfg(windows)]
    let mut permissions = file
        .metadata()
        .map_err(|_| error("cleanup_file"))?
        .permissions();
    drop(file);
    #[cfg(windows)]
    if permissions.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(path, permissions).map_err(|_| error("cleanup_permissions"))?;
    }
    std::fs::remove_file(path).map_err(|_| error("cleanup_failed"))
}
pub enum Mode<'a> {
    Copy,
    Git {
        base: &'a str,
        head: &'a str,
        git: &'a crate::git_process::Runner,
        hooks: &'a plugness_platform::PrivateDirectory,
    },
}
fn inventory(
    path: &Path,
    files: &mut Vec<std::path::PathBuf>,
    dirs: &mut Vec<std::path::PathBuf>,
    depth: u8,
) -> Result<(), Error> {
    if depth > 64 || files.len() + dirs.len() > 100_000 {
        return Err(error("cleanup_limit"));
    }
    for entry in std::fs::read_dir(path).map_err(|_| error("cleanup_read"))? {
        let entry = entry.map_err(|_| error("cleanup_read"))?;
        let metadata =
            std::fs::symlink_metadata(entry.path()).map_err(|_| error("cleanup_read"))?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(error("cleanup_link"));
            }
        }
        if metadata.file_type().is_symlink() {
            return Err(error("cleanup_link"));
        }
        if metadata.is_dir() {
            inventory(&entry.path(), files, dirs, depth + 1)?;
            dirs.push(entry.path());
        } else if metadata.is_file() {
            files.push(entry.path());
        } else {
            return Err(error("cleanup_special_file"));
        }
    }
    Ok(())
}
pub fn cleanup(
    run: &Running,
    store: &mut Store,
    driver: &mut dyn Driver,
    root: &ProjectPath,
    mode: Mode<'_>,
    clock: &dyn Clock,
) -> Result<(), Error> {
    let result = cleanup_inner(run, store, driver, root, mode, clock);
    if let Err(failure) = &result {
        store.append_masked_event(run.prepared.domain(),&plugness_ir::trail_record::Event{kind:"session_end".into(),time:clock.now_ms().map_err(error)?,session:Some(run.session.clone()),task:Some(run.prepared.task_id().into()),attempt:Some(run.attempt.clone()),actor:"plugness".into(),live_revision:run.live_revision,payload:json!({"outcome":"cleanup_failed","reason":failure.reason,"operator_alert":true})}).map_err(|_|error("cleanup_audit_failed"))?;
    }
    result
}
fn cleanup_inner(
    run: &Running,
    store: &mut Store,
    driver: &mut dyn Driver,
    root: &ProjectPath,
    mode: Mode<'_>,
    clock: &dyn Clock,
) -> Result<(), Error> {
    let now = clock.now_ms().map_err(error)?;
    let task = store
        .session_task(run.prepared.domain(), run.prepared.task_id())
        .map_err(|_| error("ledger_unavailable"))?;
    if !matches!(task.state.as_str(), "done" | "failed" | "cancelled") {
        return Err(error("task_not_terminal"));
    }
    driver.stop().map_err(|_| error("host_cleanup_failed"))?;
    let workspace = crate::workcell_paths::WorkcellRoot::open(run.prepared.root(), root)
        .map_err(|_| error("unsafe_workcell"))?;
    let bound = workspace
        .bind_existing(run.prepared.domain(), run.prepared.task_id())
        .map_err(|_| error("unsafe_workcell"))?;
    if bound.path() != run.workcell {
        return Err(error("workcell_identity_mismatch"));
    }
    let actual_diff = match &mode {
        Mode::Copy => run.copy_diff().map_err(|_| error("diff_capture_failed"))?,
        Mode::Git {
            base,
            head,
            git,
            hooks,
        } => crate::workcell_diff::git(
            &run.workcell,
            run.prepared.root(),
            base,
            head,
            git,
            hooks,
            Duration::from_secs(30),
            16 * 1024 * 1024,
        )
        .map_err(|_| error("diff_capture_failed"))?,
    };
    let local = crate::artifact_store::Local::open(run.prepared.root())
        .map_err(|_| error("artifact_unavailable"))?;
    if matches!(task.state.as_str(), "failed" | "cancelled") {
        local
            .preserve_terminal_diff(
                store,
                run.prepared.domain(),
                crate::artifact_store::Put {
                    task_id: run.prepared.task_id(),
                    attempt_id: &run.attempt,
                    name: "workcell.diff",
                    bytes: &actual_diff,
                    new_version: true,
                    clock: now,
                    live_revision: run.live_revision,
                },
                &crate::artifact_store::TerminationConfirmed::new(),
            )
            .map_err(|_| error("diff_not_saved"))?;
    }
    let versions = local
        .list_versions(
            store,
            run.prepared.domain(),
            run.prepared.task_id(),
            "workcell.diff",
        )
        .map_err(|_| error("diff_not_saved"))?;
    let diff = versions.last().ok_or_else(|| error("diff_not_saved"))?;
    let attempt_bound:bool=store.connection.query_row("SELECT EXISTS(SELECT 1 FROM artifact_index WHERE domain=?1 AND key=?2 AND task_id=?3 AND attempt_id=?4)",rusqlite::params![run.prepared.domain().as_str(),diff.key,run.prepared.task_id(),run.attempt],|r|r.get(0)).map_err(|_|error("diff_not_saved"))?;
    if !attempt_bound {
        return Err(error("diff_attempt_mismatch"));
    }
    let saved = local
        .get(store, run.prepared.domain(), &diff.key, now)
        .map_err(|_| error("diff_integrity_failed"))?;
    if saved != actual_diff {
        return Err(error("diff_changed_after_delivery"));
    }
    let record = crate::session_record::read(
        run.prepared.root(),
        run.prepared.domain(),
        &run.session.parse().map_err(|_| error("invalid_session"))?,
    )
    .map_err(|_| error("session_record_failed"))?;
    recovery::remember(run, store, root, &mode, &record, &diff.key, &saved, now)?;
    let result = (|| {
        crate::failpoints::hit("FP-WCL-CLEANUP-MID").map_err(|_| error("cleanup_failed"))?;
        match mode {
            Mode::Copy => {
                if record["workcell"]["mode"] != "copy" {
                    return Err(error("workcell_mode_mismatch"));
                }
                let mut files = Vec::new();
                let mut dirs = Vec::new();
                inventory(bound.path(), &mut files, &mut dirs, 0)?;
                // No recursive-delete primitive follows a swapped child link.
                // Parent remains bound; the host tree has already been stopped.
                for path in files {
                    remove_owned_file(&path)?;
                }
                for path in dirs {
                    std::fs::remove_dir(path).map_err(|_| error("cleanup_failed"))?;
                }
                drop(bound);
                std::fs::remove_dir(&run.workcell).map_err(|_| error("cleanup_failed"))?;
            }
            Mode::Git {
                base,
                head,
                git,
                hooks,
            } => {
                if record["workcell"]["mode"] != "worktree"
                    || record["workcell"]["base_commit"] != base
                {
                    return Err(error("workcell_mode_mismatch"));
                }
                crate::session_checkpoint_git::verify_resume(
                    &run.workcell,
                    run.prepared.root(),
                    base,
                    head,
                    git,
                    hooks,
                    Duration::from_secs(30),
                )
                .map_err(|_| error("git_workcell_changed"))?;
                drop(bound);
                let ctx = crate::workcell_git::Context {
                    git,
                    hooks: hooks.path(),
                    launch_cwd: run
                        .prepared
                        .root()
                        .ancestors()
                        .last()
                        .ok_or_else(|| error("invalid_root"))?,
                    deadline: Instant::now() + Duration::from_secs(30),
                };
                ctx.run(
                    run.prepared.root(),
                    &[
                        "worktree",
                        "remove",
                        "--force",
                        run.workcell
                            .to_str()
                            .ok_or_else(|| error("invalid_workcell_path"))?,
                    ],
                )
                .map_err(|_| error("git_cleanup_failed"))?;
            }
        }
        Ok(())
    })();
    store.append_masked_event(run.prepared.domain(),&plugness_ir::trail_record::Event{kind:"session_end".into(),time:now,session:Some(run.session.clone()),task:Some(run.prepared.task_id().into()),attempt:Some(run.attempt.clone()),actor:"plugness".into(),live_revision:run.live_revision,payload:json!({"reason":if result.is_ok(){"cleanup_complete"}else{"cleanup_failed"},"diff_key":diff.key})}).map_err(|_|error("cleanup_audit_failed"))?;
    if result.is_ok() {
        recovery::complete(store, run.prepared.domain(), &run.session)?;
    }
    result
}
