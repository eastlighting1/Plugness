//! Complete one submitted step through real checkpoint/diff/Delivery boundaries.
//! Terminal outcomes clean up only after the actual diff is safely preserved.
use crate::{
    clock::Clock,
    output_check::Executor,
    session_delivery::{self, Outcome, OutputShield, Report},
    session_driver::Driver,
    session_lifecycle::Running,
    sqlite_store::Store,
};
use plugness_types::ProjectPath;
use serde_json::Value;
use std::time::Duration;
pub enum Mode<'a> {
    Copy,
    CopyGit {
        git: &'a crate::git_process::Runner,
        hooks: &'a plugness_platform::PrivateDirectory,
    },
    Git {
        base: &'a str,
        head: &'a str,
        git: &'a crate::git_process::Runner,
        hooks: &'a plugness_platform::PrivateDirectory,
    },
}
#[derive(Debug)]
pub enum Error {
    Step(crate::session_step::Error),
    Diff,
    Handoff(&'static str),
    HostCleanup,
    Delivery(session_delivery::Error),
    Cleanup(crate::session_cleanup::Error),
}
pub struct Submitted<'a> {
    pub output: &'a Value,
    pub summary: &'a str,
    pub artifacts: &'a [ProjectPath],
    pub handoff: &'a crate::session_volume::Handoff<'a>,
}
#[allow(clippy::too_many_arguments)]
pub fn finish(
    run: &Running,
    store: &mut Store,
    driver: &mut dyn Driver,
    submission: Submitted<'_>,
    mode: Mode<'_>,
    workcell_root: &ProjectPath,
    executor: &mut impl Executor,
    shield: &mut impl OutputShield,
    clock: &dyn Clock,
) -> Result<Outcome, Error> {
    let step_mode = match &mode {
        Mode::Copy => crate::session_step::Mode::Copy,
        Mode::CopyGit { git, hooks } => crate::session_step::Mode::CopyGit { git, hooks },
        Mode::Git {
            base,
            head,
            git,
            hooks,
        } => crate::session_step::Mode::Git {
            base,
            expected_head: head,
            git,
            hooks,
        },
    };
    let mut derived =
        crate::session_handoff::derive(run, store, clock.now_ms().map_err(Error::Handoff)?)
            .map_err(Error::Handoff)?;
    derived.annotate(submission.handoff);
    let checkpoint =
        match crate::session_step::checkpoint(run, store, step_mode, &derived.view(), clock) {
            Ok(value) => value,
            Err(e) => {
                // First uncommitted step and handoff write failure are retryable. Only
                // the task's terminal checkpoint failure shuts down the host here.
                let task = store
                    .session_task(run.prepared.domain(), run.prepared.task_id())
                    .map_err(|_| Error::HostCleanup)?;
                if matches!(task.state.as_str(), "failed" | "cancelled" | "done") {
                    driver.stop().map_err(|_| Error::HostCleanup)?;
                }
                return Err(Error::Step(e));
            }
        };
    let diff = match &mode {
        Mode::Copy | Mode::CopyGit { .. } => run.copy_diff().map_err(|_| Error::Diff)?,
        Mode::Git {
            base, git, hooks, ..
        } => crate::workcell_diff::git(
            &run.workcell,
            run.prepared.root(),
            base,
            checkpoint["checkpoint"]["commit"]
                .as_str()
                .ok_or(Error::Diff)?,
            git,
            hooks,
            Duration::from_secs(30),
            16 * 1024 * 1024,
        )
        .map_err(|_| Error::Diff)?,
    };
    let outcome = session_delivery::deliver(
        run,
        store,
        Report {
            output: submission.output,
            summary: submission.summary,
            artifacts: submission.artifacts,
            diff: &diff,
        },
        executor,
        shield,
        clock,
    )
    .map_err(Error::Delivery)?;
    let now = clock.now_ms().map_err(Error::Handoff)?;
    let mut final_handoff =
        crate::session_handoff::derive(run, store, now).map_err(Error::Handoff)?;
    final_handoff.annotate(submission.handoff);
    let text = crate::session_volume::handoff(&final_handoff.view())
        .map_err(|_| Error::Handoff("handoff_render"))?;
    run.volume
        .write_handoff(&text)
        .map_err(|_| Error::Handoff("handoff_write"))?;
    store.append_masked_event(run.prepared.domain(),&plugness_ir::trail_record::Event{kind:"host_event".into(),time:now,session:Some(run.session.clone()),task:Some(run.prepared.task_id().into()),attempt:Some(run.attempt.clone()),actor:"plugness".into(),live_revision:run.live_revision,payload:serde_json::json!({"event":"handoff_updated","sha256":plugness_ir::canonical::sha256_hex(text.as_bytes())})}).map_err(|_|Error::Handoff("handoff_audit"))?;
    let terminal = store
        .session_task(run.prepared.domain(), run.prepared.task_id())
        .map_err(|_| Error::HostCleanup)?;
    if matches!(terminal.state.as_str(), "done" | "failed" | "cancelled") {
        executor.release_session();
        let cleanup = match mode {
            Mode::Copy | Mode::CopyGit { .. } => crate::session_cleanup::Mode::Copy,
            Mode::Git {
                base, git, hooks, ..
            } => crate::session_cleanup::Mode::Git {
                base,
                head: checkpoint["checkpoint"]["commit"]
                    .as_str()
                    .ok_or(Error::Diff)?,
                git,
                hooks,
            },
        };
        crate::session_cleanup::cleanup(run, store, driver, workcell_root, cleanup, clock)
            .map_err(Error::Cleanup)?;
    }
    Ok(outcome)
}
