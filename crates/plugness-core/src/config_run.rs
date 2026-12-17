//! Shared launcher/run coordinator. Unmeasured CLI inspection never starts a
//! model; measured callers use the same existing session lifecycle and delivery.
use crate::config_plan::Output;
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub project_root: &'a Path,
    pub direct_ir: Option<&'a plugness_types::ProjectPath>,
    pub bundle_root: &'a Path,
    pub search_directories: &'a [PathBuf],
    pub host: &'a str,
    pub domain: &'a str,
    pub blueprint: Option<&'a str>,
    pub brief_file: Option<&'a Path>,
    pub golden: Option<&'a str>,
    pub set: &'a [String],
    pub timeout: Duration,
    pub host_args: &'a [OsString],
    pub core_version: &'a str,
    /// A stored task that this run executes instead of creating one.
    pub work: Option<Work<'a>>,
}
#[derive(Clone, Copy)]
pub enum Work<'a> {
    /// Claimed by a dispatcher, which names the owner it claimed with.
    Claimed { task: &'a str, owner: &'a str },
    /// A queued task whose last session continues.
    Resume { task: &'a str },
}
impl<'a> Work<'a> {
    pub fn task(&self) -> &'a str {
        match self {
            Self::Claimed { task, .. } | Self::Resume { task } => task,
        }
    }
}
fn failure(code: u8, reason: &'static str) -> Output {
    Output {
        exit_code: code,
        data: json!({"reason":reason}),
        diagnostics: vec![],
        text: reason.into(),
    }
}
fn classify(_: &str, b: &[u8]) -> bool {
    std::str::from_utf8(b).is_ok() && !b.contains(&0)
}
pub fn inspect(request: Request<'_>) -> Output {
    if request.direct_ir.is_some() && (!request.set.is_empty() || request.golden.is_some()) {
        return failure(2, "direct_ir_conflict");
    }
    if request.timeout.is_zero()
        || request.timeout > Duration::from_secs(86400)
        || !matches!(request.host, "claude" | "codex")
        || request.domain.parse::<plugness_types::DomainId>().is_err()
        || request
            .blueprint
            .is_some_and(|b| b.parse::<plugness_types::Name>().is_err())
        || request
            .set
            .iter()
            .any(|s| crate::frontend_compile_params::SetArgument::parse(s).is_err())
    {
        return failure(2, "invalid_run_arguments");
    }
    let manifest = match crate::manifest_load::load(request.bundle_root, request.host) {
        Ok(m) => m,
        Err(_) => return failure(4, "host_manifest_unavailable"),
    };
    let document: Value = if let Some(id) = request.golden {
        if !request.set.is_empty() {
            return failure(2, "golden_set_overrides_not_supported");
        }
        match crate::config_golden::image(
            &crate::config_golden::Context {
                root: request.project_root,
                bundle: request.bundle_root,
                directories: request.search_directories,
            },
            id,
        ) {
            Ok(image) => image.value["ir"].clone(),
            Err(e) => {
                return Output {
                    exit_code: e.exit_code,
                    data: json!({"reason":e.reason,"details":e.details}),
                    diagnostics: e.diagnostics,
                    text: e.reason.into(),
                };
            }
        }
    } else {
        match crate::config_publish::check(
            crate::config_load::Request {
                project_root: request.project_root,
                source: crate::config_load::Source::Frontend {
                    explicit: None,
                    lock_path: &request.bundle_root.join("frontends.lock"),
                    search_directories: request.search_directories,
                    reproduce: false,
                },
                core_version: request.core_version,
                compile_options: json!({"selector":{"domain":request.domain,"blueprint":request.blueprint},"args":{"set":request.set}}),
                limits: Default::default(),
                max_source_bytes: plugness_ir::document::MAX_IR_BYTES as u64,
            }.with_ir(request.direct_ir),
            &manifest.manifest.profile.tools,
            &Default::default(),
            Some(&manifest.manifest.extractors),
            crate::extension_code::Limits {
                max_entries: 10000,
                max_bytes: 64 * 1024 * 1024,
            },
            classify,
        ) {
            Ok(crate::config_publish::Check::Ready(checked)) => checked.document().clone(),
            Ok(
                crate::config_publish::Check::Rejected(report)
                | crate::config_publish::Check::Pending(report),
            ) => {
                return Output {
                    exit_code: 3,
                    data: json!({"reason":"configuration_not_accepted","pending_rules":report.configuration.pending_rule_ids}),
                    diagnostics: report
                        .configuration
                        .frontend_diagnostics
                        .into_iter()
                        .chain(report.configuration.diagnostics.iter().map(|d| d.to_json()))
                        .collect(),
                    text: "Run configuration was not accepted.".into(),
                };
            }
            Err(e) => {
                let e = crate::cli_failure::from_error(&e, "frontend");
                return Output {
                    exit_code: e.exit_code,
                    data: json!({"reason":e.reason,"details":e.details}),
                    diagnostics: e.diagnostics,
                    text: e.reason.into(),
                };
            }
        }
    };
    let Some(resources) = document["resources"].as_array() else {
        return failure(3, "run_resources_missing");
    };
    let blueprints = resources
        .iter()
        .filter(|r| r["kind"] == "Blueprint" && request.blueprint.is_none_or(|b| r["name"] == b))
        .collect::<Vec<_>>();
    if blueprints.len() != 1 {
        return failure(2, "run_blueprint_missing_or_ambiguous");
    }
    let brief_name = if request.brief_file.is_some() {
        "runtime"
    } else {
        let briefs = resources
            .iter()
            .filter(|r| r["kind"] == "Brief" && r["spec"].get("from").is_some())
            .collect::<Vec<_>>();
        if briefs.len() != 1 {
            return failure(2, "run_brief_missing_or_ambiguous");
        }
        briefs[0]["name"].as_str().unwrap_or("")
    };
    let brief_path = request.brief_file.map(|p| {
        if p.is_absolute() {
            p.to_owned()
        } else {
            request.project_root.join(p)
        }
    });
    if let Err(e) = crate::brief_runtime::resolve(&document, brief_name, brief_path.as_deref()) {
        let mut out = failure(3, "run_brief_invalid");
        out.data["code"] = json!(e.code);
        out.data["path"] = json!(e.key_path);
        out.text = e.message();
        return out;
    }
    let prepared = match crate::host_launcher::prepare(
        &manifest.manifest,
        request.host_args,
        request.search_directories,
        &request.project_root.join(".plugness/generated/bin"),
        request.project_root,
    ) {
        Ok(p) => p,
        Err(e) => return failure(e.exit_code, e.reason),
    };
    Output{exit_code:4,data:json!({"reason":"trusted_host_measurement_required","host":request.host,"host_version":prepared.version,"host_sha256":prepared.executable_sha256,"manifest_sha256":manifest.sha256.as_str(),"blueprint":blueprints[0]["name"],"golden":request.golden,"model_started":false,"pending":["configuration_isolation","loaded_tool_inventory","enforcement_controls"]}),diagnostics:vec![],text:"Configuration is valid; fresh host control and inventory measurements are required before starting a session.".into()}
}
pub struct Execution<'a> {
    pub poll: crate::session_loop::Limits,
    pub finish: crate::session_finish::Mode<'a>,
    pub workcell_root: &'a plugness_types::ProjectPath,
    pub handoff: &'a crate::session_volume::Handoff<'a>,
    pub artifacts: &'a [plugness_types::ProjectPath],
    /// Present for a task that the Ledger already held.
    pub work: Option<Assigned>,
}
pub struct Assigned {
    /// The stored session to continue, whose checkpoint is up to date.
    pub resume: Option<crate::session_resume::Selection>,
    /// Keep the host until the delegating Agent has decided about the result.
    pub retain: bool,
    /// How a served task that got stuck returns to its queue. A task of a direct
    /// `plugness run` has no queue to return to.
    pub requeue: Option<(u64, crate::worker_pool::Backoff)>,
}
/// A finish mode borrows its resources, so every use gets its own value.
fn finish_mode<'a>(mode: &crate::session_finish::Mode<'a>) -> crate::session_finish::Mode<'a> {
    use crate::session_finish::Mode;
    match mode {
        Mode::Copy => Mode::Copy,
        Mode::CopyGit { git, hooks } => Mode::CopyGit { git, hooks },
        Mode::Git { base, head, git, hooks } => Mode::Git { base, head, git, hooks },
    }
}
fn begin(
    prepared: crate::session_preflight::Prepared,
    fingerprint: plugness_ir::fingerprint::Input<'_>,
    options: crate::session_lifecycle::Options<'_>,
    execution: &Execution<'_>,
    store: &mut crate::sqlite_store::Store,
    driver: &mut dyn crate::session_driver::Driver,
    clock: &dyn crate::clock::Clock,
) -> Result<crate::session_lifecycle::Running, crate::session_lifecycle::Error> {
    let Some(selection) = execution.work.as_ref().and_then(|w| w.resume.as_ref()) else {
        return crate::session_lifecycle::start(prepared, fingerprint, options, store, driver, clock);
    };
    let missing = || crate::session_lifecycle::Error {
        step: 1,
        reason: "resume_checkpoint_missing",
        cleanup_failed: false,
        driver_reason: None,
    };
    let path = format!(".plugness/state/sessions/{}/checkpoint.json", selection.session_id())
        .parse()
        .map_err(|_| missing())?;
    let latest = crate::apply_backup::observe(prepared.root(), &path, 65536)
        .ok()
        .flatten()
        .and_then(|bytes| plugness_ir::document::parse_unique_json(&bytes).ok())
        .ok_or_else(missing)?;
    let head = latest["checkpoint"]["commit"].as_str().unwrap_or_default();
    use crate::session_resume_start::Checkpoint;
    let checkpoint = match &execution.finish {
        crate::session_finish::Mode::Copy => Checkpoint::Copy {
            step: latest["step"].as_u64().ok_or_else(missing)?,
        },
        crate::session_finish::Mode::CopyGit { git, hooks } => Checkpoint::CopyGit { head, git, hooks },
        crate::session_finish::Mode::Git { git, hooks, .. } => Checkpoint::Git { head, git, hooks },
    };
    crate::session_resume_start::resume(prepared, selection, options, checkpoint, store, driver, clock)
}
/// Prompts wait while the session is paused or out of budget.
fn prompt(
    run: &crate::session_lifecycle::Running,
    store: &mut crate::sqlite_store::Store,
    driver: &mut dyn crate::session_driver::Driver,
    clock: &dyn crate::clock::Clock,
    deadline: Duration,
    kind: &str,
) -> Result<(), crate::session_lifecycle::Error> {
    let failed = |reason| crate::session_lifecycle::Error {
        step: 13,
        reason,
        cleanup_failed: false,
        driver_reason: None,
    };
    let mut injection = if kind == "brief" {
        kind.into()
    } else {
        run.next_injection(store, kind).map_err(|_| failed("context_audit_failed"))?
    };
    loop {
        match run.wait_turn(store, driver, clock, deadline) {
            Ok(crate::task_turns::Ready::Turn) => (),
            // The event pump that follows performs the stop.
            Ok(crate::task_turns::Ready::Ended) => return Ok(()),
            Ok(crate::task_turns::Ready::BudgetExhausted) => return Err(failed("budget_exhausted")),
            Err(crate::session_loop::Error::Deadline) => return Err(failed("run_deadline")),
            Err(crate::session_loop::Error::Driver(reason)) => return Err(failed(reason)),
            Err(_) => return Err(failed("run_driver_failed")),
        }
        match run.inject_current(store, driver, clock, &injection) {
            // The budget ran out just now: its own rule decides what follows.
            Err(e) if e.reason == "budget_exhausted" => continue,
            // Somebody paused, steered or changed the session just now.
            Err(e) if e.driver_reason == Some("live_changed") => {
                injection = run
                    .next_injection(store, "reinject")
                    .map_err(|_| failed("context_audit_failed"))?;
            }
            result => return result,
        }
    }
}
/// Stop after a failed input. An Agent that made no progress is stopped, and its
/// task waits in the queue for another attempt while its retries last.
fn stop_stuck(
    run: &crate::session_lifecycle::Running,
    store: &mut crate::sqlite_store::Store,
    driver: &mut dyn crate::session_driver::Driver,
    clock: &dyn crate::clock::Clock,
    reason: &'static str,
    cause: Option<&'static str>,
    requeue: Option<(u64, crate::worker_pool::Backoff)>,
) -> Output {
    use crate::ledger_transition::{Actor, Event, TransitionRequest};
    if cause != Some("no_progress") {
        return stop_failed_by(run, store, driver, clock, reason, cause);
    }
    if driver.stop().is_err() {
        return failure(7, "host_cleanup_failed");
    }
    let (domain, id) = (run.prepared.domain(), run.prepared.task_id());
    let moved = (|| {
        let task = store.session_task(domain, id).ok()?;
        if task.state != "running" {
            return None;
        }
        let now = clock.now_ms().ok()?.max(task.updated);
        let next = requeue.filter(|(limit, _)| task.attempt_count < *limit);
        let events = match next {
            Some((limit, backoff)) => vec![
                Event::Cancel {
                    reason: "stalled".into(),
                },
                Event::HostTerminated {
                    max_attempts: limit,
                    not_before: backoff.after(id, task.attempt_count, now).ok()?,
                },
            ],
            None => vec![Event::FailRunning {
                reason: "no_progress".into(),
                max_attempts: 1,
            }],
        };
        for event in events {
            store
                .ledger_transition(
                    domain,
                    &TransitionRequest {
                        task_id: id,
                        clock: now,
                        actor: Actor::Core,
                        event,
                    },
                )
                .ok()?;
        }
        Some(())
    })();
    if moved.is_none() {
        return stop_failed(run, store, driver, clock, reason);
    }
    let Ok(task) = store.session_task(domain, id) else {
        return failure(7, "run_failure_state_unavailable");
    };
    let mut output = failure(7, "no_progress");
    output.data["state"] = json!(task.state);
    output.data["task_reason"] = json!(task.reason);
    output.data["attempts"] = json!(task.attempt_count);
    output.data["session"] = json!(run.session);
    output.data["task"] = json!(id);
    output.data["workcell_preserved"] = json!(run.workcell());
    output
}
fn stop_failed(
    run: &crate::session_lifecycle::Running,
    store: &mut crate::sqlite_store::Store,
    driver: &mut dyn crate::session_driver::Driver,
    clock: &dyn crate::clock::Clock,
    reason: &'static str,
) -> Output {
    stop_failed_by(run, store, driver, clock, reason, None)
}
/// The task record keeps one of few reasons. The trail says what happened.
fn stop_failed_by(
    run: &crate::session_lifecycle::Running,
    store: &mut crate::sqlite_store::Store,
    driver: &mut dyn crate::session_driver::Driver,
    clock: &dyn crate::clock::Clock,
    reason: &'static str,
    cause: Option<&'static str>,
) -> Output {
    if let Ok(time) = clock.now_ms() {
        let _ = store.append_masked_event(run.prepared.domain(), &plugness_ir::trail_record::Event {
            kind: "host_event".into(),
            time,
            session: Some(run.session.clone()),
            task: Some(run.prepared.task_id().into()),
            attempt: Some(run.attempt.clone()),
            actor: "plugness".into(),
            live_revision: run.live_revision,
            payload: json!({"event":"session_failed","reason":reason,"driver_reason":cause}),
        });
    }
    if driver.stop().is_err() {
        return failure(7, "host_cleanup_failed");
    }
    let lost = cause == Some("lease_lost");
    if lost && clock
            .now_ms()
            .ok()
            .and_then(|now| {
                store
                    .release_lost_lease(run.prepared.domain(), run.prepared.task_id(), &run.attempt, now)
                    .ok()
            })
            .is_none() {
        return failure(7, "run_failure_transition_failed");
    }
    let task = match store.session_task(run.prepared.domain(), run.prepared.task_id()) {
        Ok(t) => t,
        Err(_) => return failure(7, "run_failure_state_unavailable"),
    };
    if task.state == "running" && !lost {
        let now = match clock.now_ms() {
            Ok(t) => t,
            Err(_) => return failure(7, "run_failure_clock_unavailable"),
        };
        if store
            .ledger_transition(
                run.prepared.domain(),
                &crate::ledger_transition::TransitionRequest {
                    task_id: run.prepared.task_id(),
                    clock: now,
                    actor: crate::ledger_transition::Actor::Core,
                    event: crate::ledger_transition::Event::FailRunning {
                        reason: if reason == "run_deadline" {
                            "no_progress"
                        } else {
                            "setup_failed"
                        }
                        .into(),
                        max_attempts: 1,
                    },
                },
            )
            .is_err()
        {
            return failure(7, "run_failure_transition_failed");
        }
    }
    let task=match store.session_task(run.prepared.domain(),run.prepared.task_id()) {
        Ok(task)=>task,Err(_)=>return failure(7,"run_failure_state_unavailable"),
    };
    let mut output = failure(
        if reason == "run_deadline" { 6 } else { 7 },
        if lost { "lease_lost" } else { reason },
    );
    if lost {
        output.text = if task.state == "queued" {
            format!(
                "lease_lost: this run stood still for longer than its lease, so the session was stopped. The task is in the queue again. Continue it with `plugness run --resume {}`, or let `plugness serve` start it",
                run.session
            )
        } else {
            format!(
                "lease_lost: this run stood still for longer than its lease, so the session was stopped. The task is now `{}`",
                task.state
            )
        };
        output.data["message"] = json!(output.text);
    }
    output.data["state"]=json!(task.state);
    output.data["task_reason"]=json!(task.reason);
    output.data["session"]=json!(run.session);
    output.data["task"]=json!(run.prepared.task_id());
    output.data["workcell_preserved"] = json!(run.workcell());
    output
}
#[allow(clippy::too_many_arguments)]
pub fn execute(
    prepared: crate::session_preflight::Prepared,
    fingerprint: plugness_ir::fingerprint::Input<'_>,
    options: crate::session_lifecycle::Options<'_>,
    execution: Execution<'_>,
    store: &mut crate::sqlite_store::Store,
    driver: &mut dyn crate::session_driver::Driver,
    executor: &mut impl crate::output_check::Executor,
    shield: &mut impl crate::session_delivery::OutputShield,
    clock: &dyn crate::clock::Clock,
) -> Output {
    let run =
        match begin(prepared, fingerprint, options, &execution, store, driver, clock)
        {
            Ok(r) => r,
            Err(e) => {
                let code = if e.cleanup_failed {
                    7
                } else {
                    match e.reason {
                        "invalid_tool_check_timeout" => 2,
                        "tool_port_configuration" | "tool_port_expectation_mismatch" => 3,
                        "required_service_unavailable" => 4,
                        _ => 5,
                    }
                };
                let mut output = failure(code, e.reason);
                match e.reason {
                    "workcell_path_unsupported" => output.text = format!("workcell_path_unsupported: an Agent cannot work with this path. A path has at most 240 characters and no name that Windows reserves. Shorten or move it: {}", e.driver_reason.unwrap_or_default()),
                    "git_version_unsupported" => output.text = "git_version_unsupported: a Workcell in a git worktree needs git 2.45.1 or later. Update git, or set `workcell: {mode: copy}`".into(),
                    "workcell_too_large" => output.text = "workcell_too_large: the files of this project exceed what a copied Workcell can hold (64 MiB). Use `workcell: {mode: worktree}` in a git repository, or move large files out of the project".into(),
                    _ => {}
                }
                output.data["setup_step"] = json!(e.step);
                output.data["cleanup_failed"] = json!(e.cleanup_failed);
                if let Some(reason)=e.driver_reason {
                    output.data["driver_reason"]=json!(reason);
                }
                return output;
            }
        };
    if let Err(reason)=executor.bind_session(&run,store,clock){return stop_failed(&run,store,driver,clock,reason);}
    let started = Instant::now();
    let resumed = execution.work.as_ref().is_some_and(|w| w.resume.is_some());
    let retain = execution.work.as_ref().is_some_and(|w| w.retain);
    let requeue = execution.work.as_ref().and_then(|w| w.requeue);
    let mut known = run.known(store).unwrap_or_default();
    let first = if resumed { "reinject" } else { "brief" };
    if let Err(e) = prompt(&run, store, driver, clock, execution.poll.deadline, first) {
        let mut output = stop_stuck(&run, store, driver, clock, e.reason, e.driver_reason, requeue);
        output.data["driver_reason"] = json!(e.driver_reason);
        return output;
    }
    crate::session_launch::started(&run.session, run.prepared.task_id(), &run.attempt, run.fingerprint.as_str());
    loop {
        let Some(remaining) = execution
            .poll
            .deadline
            .checked_sub(started.elapsed())
            .filter(|d| !d.is_zero())
        else {
            return stop_failed(&run, store, driver, clock, "run_deadline");
        };
        let submission = match run.wait_submission(
            store,
            driver,
            clock,
            crate::session_loop::Limits {
                poll: execution.poll.poll,
                deadline: remaining,
                max_attempts: execution.poll.max_attempts,
                retry_delay_ms: execution.poll.retry_delay_ms,
            },
        ) {
            Ok(crate::session_loop::Outcome::Submitted(s)) => s,
            Ok(crate::session_loop::Outcome::BudgetExhausted) => {
                return stop_failed(&run,store,driver,clock,"budget_exhausted");
            }
            Ok(crate::session_loop::Outcome::Lost) => {
                return stop_failed(&run, store, driver, clock, "run_host_lost");
            }
            Ok(crate::session_loop::Outcome::Cancelled) => {
                return stop_failed(&run, store, driver, clock, "run_task_cancelled");
            }
            Err(crate::session_loop::Error::Driver("no_progress")) => {
                return stop_stuck(&run, store, driver, clock, "no_progress", Some("no_progress"), requeue);
            }
            Err(error) => {
                return stop_failed_by(
                    &run,
                    store,
                    driver,
                    clock,
                    if matches!(error, crate::session_loop::Error::Deadline) {
                        "run_deadline"
                    } else {
                        "run_driver_failed"
                    },
                    match error {
                        crate::session_loop::Error::Driver(cause) => Some(cause),
                        _ => None,
                    },
                );
            }
        };
        let left = execution.poll.deadline.saturating_sub(started.elapsed());
        // The contract changed during this turn, or the operator gave an
        // instruction that the Agent has not read: its result is out of date.
        let amended = store
            .pending_amendments(run.prepared.domain(), run.prepared.task_id(), &run.attempt)
            .map(|pending| !pending.is_empty());
        match (amended, run.unread_steer(store)) {
            (Ok(false), Ok(false)) => (),
            (Ok(_), Ok(_)) => {
                known = run.known(store).unwrap_or_default();
                if let Err(error) = prompt(&run, store, driver, clock, left, "reinject") {
                    let mut output = stop_stuck(&run, store, driver, clock, error.reason, error.driver_reason, requeue);
                    output.data["driver_reason"] = json!(error.driver_reason);
                    return output;
                }
                continue;
            }
            _ => return stop_failed(&run, store, driver, clock, "run_driver_failed"),
        }
        match run.wait_answers(store, driver, clock, left) {
            Ok(false) => (),
            Ok(true) => {
                let left = execution.poll.deadline.saturating_sub(started.elapsed());
                if let Err(error) = prompt(&run, store, driver, clock, left, "reinject") {
                    let mut output = stop_stuck(&run, store, driver, clock, error.reason, error.driver_reason, requeue);
                    output.data["driver_reason"] = json!(error.driver_reason);
                    return output;
                }
                continue;
            }
            Err(crate::session_loop::Error::Deadline) => {
                return stop_failed(&run, store, driver, clock, "run_deadline");
            }
            Err(crate::session_loop::Error::Driver(cause)) => {
                return stop_failed_by(&run, store, driver, clock, "run_driver_failed", Some(cause));
            }
            Err(_) => return stop_failed(&run, store, driver, clock, "run_driver_failed"),
        }
        match run.wait_delegated(store, driver, clock, left, &known) {
            Ok(false) => (),
            Ok(true) => {
                known = match run.known(store) {
                    Ok(known) => known,
                    Err(_) => return stop_failed(&run, store, driver, clock, "run_driver_failed"),
                };
                let left = execution.poll.deadline.saturating_sub(started.elapsed());
                if let Err(error) = prompt(&run, store, driver, clock, left, "reinject") {
                    let mut output = stop_stuck(&run, store, driver, clock, error.reason, error.driver_reason, requeue);
                    output.data["driver_reason"] = json!(error.driver_reason);
                    return output;
                }
                continue;
            }
            Err(crate::session_loop::Error::Deadline) => {
                return stop_failed(&run, store, driver, clock, "run_deadline");
            }
            Err(crate::session_loop::Error::Driver(cause)) => {
                return stop_failed_by(&run, store, driver, clock, "run_driver_failed", Some(cause));
            }
            Err(_) => return stop_failed(&run, store, driver, clock, "run_driver_failed"),
        }
        let mode = finish_mode(&execution.finish);
        let outcome = match crate::session_finish::finish(
            &run,
            store,
            driver,
            crate::session_finish::Submitted {
                output: &submission.output,
                summary: &submission.summary,
                artifacts: execution.artifacts,
                handoff: execution.handoff,
            },
            mode,
            execution.workcell_root,
            executor,
            shield,
            clock,
        ) {
            Ok(o) => o,
            Err(error) => {
                let mut output = stop_failed(&run, store, driver, clock, "run_delivery_failed");
                output.data["detail"] = json!(format!("{error:?}"));
                return output;
            }
        };
        match outcome {
            crate::session_delivery::Outcome::Repair
            | crate::session_delivery::Outcome::OutputBlocked
                if store.session_task(run.prepared.domain(),run.prepared.task_id())
                    .is_ok_and(|task|task.state=="running") => {
                known = run.known(store).unwrap_or_default();
                let left = execution.poll.deadline.saturating_sub(started.elapsed());
                if let Err(error) =
                    prompt(&run, store, driver, clock, left, "check-fail")
                {
                    let mut output=stop_stuck(&run,store,driver,clock,"run_repair_injection_failed",error.driver_reason,requeue);
                    output.data["injection_reason"]=json!(error.reason);
                    output.data["driver_reason"]=json!(error.driver_reason);
                    return output;
                }
            }
            crate::session_delivery::Outcome::AwaitingAcceptance { .. }
                if clock.now_ms().is_ok_and(|now| {
                    crate::multiagent::hub::accept_answer(
                        store,
                        run.prepared.domain(),
                        run.prepared.task_id(),
                        now,
                    )
                    .unwrap_or(false)
                }) =>
            {
                executor.release_session();
                return finished(&run, store, driver, &execution, clock);
            }
            crate::session_delivery::Outcome::AwaitingAcceptance { .. } if retain => {
                use crate::task_turns::Decision;
                let left = execution.poll.deadline.saturating_sub(started.elapsed());
                match run.wait_decision(store, driver, clock, left) {
                    Ok(Decision::ChangesRequested) => {
                        let left = execution.poll.deadline.saturating_sub(started.elapsed());
                        if let Err(error) = prompt(&run, store, driver, clock, left, "reinject") {
                            let mut output =
                                stop_stuck(&run, store, driver, clock, "run_repair_injection_failed", error.driver_reason, requeue);
                            output.data["injection_reason"] = json!(error.reason);
                            output.data["driver_reason"] = json!(error.driver_reason);
                            return output;
                        }
                    }
                    Ok(Decision::Accepted) => {
                        executor.release_session();
                        return finished(&run, store, driver, &execution, clock);
                    }
                    // The event pump confirms the end of a cancelled task.
                    Ok(Decision::Ended) => continue,
                    Err(crate::session_loop::Error::Driver(cause)) => {
                        return stop_failed_by(&run, store, driver, clock, "run_decision_failed", Some(cause));
                    }
                    Err(_) => return stop_failed(&run, store, driver, clock, "run_decision_failed"),
                }
            }
            crate::session_delivery::Outcome::Done { .. }
            | crate::session_delivery::Outcome::AwaitingAcceptance { .. } => {
                let pending = matches!(
                    outcome,
                    crate::session_delivery::Outcome::AwaitingAcceptance { .. }
                );
                if pending && driver.stop().is_err() {
                    return failure(7, "host_cleanup_failed");
                }
                if let (false, Ok(now)) = (pending, clock.now_ms()) {
                    crate::multiagent::cache::remember(
                        run.prepared.root(),
                        store,
                        run.prepared.domain(),
                        run.prepared.task_id(),
                        now,
                    );
                }
                return Output {
                    exit_code: 0,
                    data: json!({"session":run.session,"task":run.prepared.task_id(),"state":if pending{"awaiting_acceptance"}else{"done"}}),
                    diagnostics: vec![],
                    text: if pending {
                        "Task delivered and awaits acceptance."
                    } else {
                        "Task completed."
                    }
                    .into(),
                };
            }
            _ => {
                return stop_failed(&run, store, driver, clock, "run_task_failed");
            }
        }
    }
}
/// The accepted result is stored; what remains is this host and its Workcell.
fn finished(
    run: &crate::session_lifecycle::Running,
    store: &mut crate::sqlite_store::Store,
    driver: &mut dyn crate::session_driver::Driver,
    execution: &Execution<'_>,
    clock: &dyn crate::clock::Clock,
) -> Output {
    let head = crate::apply_backup::observe(
        run.prepared.root(),
        &match format!(".plugness/state/sessions/{}/checkpoint.json", run.session).parse() {
            Ok(path) => path,
            Err(_) => return failure(7, "host_cleanup_failed"),
        },
        65536,
    )
    .ok()
    .flatten()
    .and_then(|bytes| plugness_ir::document::parse_unique_json(&bytes).ok())
    .and_then(|v| v["checkpoint"]["commit"].as_str().map(str::to_owned))
    .unwrap_or_default();
    let mode = match &execution.finish {
        crate::session_finish::Mode::Git { base, git, hooks, .. } => {
            crate::session_cleanup::Mode::Git { base, head: &head, git, hooks }
        }
        _ => crate::session_cleanup::Mode::Copy,
    };
    if crate::session_cleanup::cleanup(run, store, driver, execution.workcell_root, mode, clock).is_err() {
        let _ = driver.stop();
        return failure(7, "host_cleanup_failed");
    }
    Output {
        exit_code: 0,
        data: json!({"session":run.session,"task":run.prepared.task_id(),"state":"done"}),
        diagnostics: vec![],
        text: "Task completed.".into(),
    }
}
