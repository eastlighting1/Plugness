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
}
fn stop_failed(
    run: &crate::session_lifecycle::Running,
    store: &mut crate::sqlite_store::Store,
    driver: &mut dyn crate::session_driver::Driver,
    clock: &dyn crate::clock::Clock,
    reason: &'static str,
) -> Output {
    if driver.stop().is_err() {
        return failure(7, "host_cleanup_failed");
    }
    let task = match store.session_task(run.prepared.domain(), run.prepared.task_id()) {
        Ok(t) => t,
        Err(_) => return failure(7, "run_failure_state_unavailable"),
    };
    if task.state == "running" {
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
    let mut output = failure(if reason == "run_deadline" { 6 } else { 7 }, reason);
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
        match crate::session_lifecycle::start(prepared, fingerprint, options, store, driver, clock)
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
                output.data["setup_step"] = json!(e.step);
                output.data["cleanup_failed"] = json!(e.cleanup_failed);
                if let Some(reason)=e.driver_reason {output.data["driver_reason"]=json!(reason);}
                return output;
            }
        };
    if let Err(reason)=executor.bind_session(&run,store,clock){return stop_failed(&run,store,driver,clock,reason);}
    let started = Instant::now();
    let mut repair = 0u64;
    if let Err(e) = run.inject_current(store, driver, clock, "brief") {
        return stop_failed(&run, store, driver, clock, e.reason);
    }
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
            Err(error) => {
                return stop_failed(
                    &run,
                    store,
                    driver,
                    clock,
                    if matches!(error, crate::session_loop::Error::Deadline) {
                        "run_deadline"
                    } else {
                        "run_driver_failed"
                    },
                );
            }
        };
        let mode = match &execution.finish {
            crate::session_finish::Mode::Copy => crate::session_finish::Mode::Copy,
            crate::session_finish::Mode::CopyGit { git, hooks } => {
                crate::session_finish::Mode::CopyGit { git, hooks }
            }
            crate::session_finish::Mode::Git {
                base,
                head,
                git,
                hooks,
            } => crate::session_finish::Mode::Git {
                base,
                head,
                git,
                hooks,
            },
        };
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
            Err(_) => {
                return stop_failed(&run, store, driver, clock, "run_delivery_failed");
            }
        };
        match outcome {
            crate::session_delivery::Outcome::Repair
            | crate::session_delivery::Outcome::OutputBlocked
                if store.session_task(run.prepared.domain(),run.prepared.task_id())
                    .is_ok_and(|task|task.state=="running") => {
                repair += 1;
                if let Err(error) = run
                    .inject_current(store, driver, clock, &format!("check-fail-{repair}"))
                {
                    let mut output=stop_failed(&run,store,driver,clock,"run_repair_injection_failed");
                    output.data["injection_reason"]=json!(error.reason);
                    output.data["driver_reason"]=json!(error.driver_reason);
                    return output;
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
