//! Check → Shield → immutable artifact publication → optional acceptance.
//! Errors preserve the workcell; publication never implies automatic acceptance.
use crate::{
    artifact_store::{Artifact, DeliveryPermit, Local, Put},
    clock::Clock,
    ledger_transition::{Actor, Event, TransitionRequest},
    output_check::{Contract, Executor, Verdict},
    session_lifecycle::Running,
    sqlite_store::Store,
};
use plugness_types::{DomainId, Name, ProjectPath, Sha256};
use std::path::{Path, PathBuf};
mod pending;
pub use pending::{recover, recover_without_commands};
use serde_json::{Value, json};
struct PreparedView {
    root: PathBuf,
    ir: Value,
    snapshot: Sha256,
    domain: DomainId,
    blueprint: Name,
    task: String,
}
impl PreparedView {
    fn root(&self) -> &Path {
        &self.root
    }
    fn ir(&self) -> &Value {
        &self.ir
    }
    fn snapshot(&self) -> &Sha256 {
        &self.snapshot
    }
    fn domain(&self) -> &DomainId {
        &self.domain
    }
    fn blueprint(&self) -> &Name {
        &self.blueprint
    }
    fn task_id(&self) -> &str {
        &self.task
    }
}
struct Delivery {
    prepared: PreparedView,
    session: String,
    attempt: String,
    workcell: PathBuf,
    live_revision: u64,
}
impl From<&Running> for Delivery {
    fn from(r: &Running) -> Self {
        Self {
            prepared: PreparedView {
                root: r.prepared.root().to_owned(),
                ir: r.prepared.ir().clone(),
                snapshot: r.prepared.snapshot().clone(),
                domain: r.prepared.domain().clone(),
                blueprint: r.prepared.blueprint().clone(),
                task: r.prepared.task_id().to_owned(),
            },
            session: r.session.clone(),
            attempt: r.attempt.clone(),
            workcell: r.workcell.clone(),
            live_revision: r.live_revision,
        }
    }
}
pub struct File {
    pub name: String,
    pub bytes: Vec<u8>,
}
/// M5 scanner boundary. A backend error is blocking, never an implicit pass.
pub trait OutputShield {
    fn check(
        &mut self,
        selected: &[String],
        output: &Value,
        files: &[File],
    ) -> Result<(), &'static str>;
}
/// No additional caller scanner. The mandatory production scanner always runs
/// inside `deliver` before this optional extension point.
pub struct NoSelectedShield;
impl OutputShield for NoSelectedShield {
    fn check(&mut self, _: &[String], _: &Value, _: &[File]) -> Result<(), &'static str> {
        Ok(())
    }
}
#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    Ledger(crate::session_store::Error),
    Storage(crate::artifact_store::Error),
    Audit(crate::sqlite_store::Error),
}
impl From<crate::session_store::Error> for Error {
    fn from(e: crate::session_store::Error) -> Self {
        Self::Ledger(e)
    }
}
pub struct Report<'a> {
    pub output: &'a Value,
    pub summary: &'a str,
    pub artifacts: &'a [ProjectPath],
    pub diff: &'a [u8],
}
#[derive(Debug)]
pub enum Outcome {
    AwaitingAcceptance {
        artifacts: Vec<Artifact>,
        artifact_version: String,
        check_result_ref: u64,
        unverified: bool,
    },
    Done {
        artifacts: Vec<Artifact>,
    },
    Repair,
    Failed,
    CheckError,
    OutputBlocked,
}
fn now(clock: &dyn Clock) -> Result<i64, Error> {
    clock.now_ms().map_err(Error::Invalid)
}
fn transition(
    store: &mut Store,
    run: &Delivery,
    clock: &dyn Clock,
    event: Event,
) -> Result<(), Error> {
    store.ledger_transition(
        run.prepared.domain(),
        &TransitionRequest {
            task_id: run.prepared.task_id(),
            clock: now(clock)?,
            actor: Actor::Core,
            event,
        },
    )?;
    Ok(())
}
/// All bytes are captured once, checked and then published from those exact
/// buffers. Paths are bounded, project-relative and cannot traverse links.
pub fn deliver(
    run: &Running,
    store: &mut Store,
    report: Report<'_>,
    executor: &mut impl Executor,
    shield: &mut impl OutputShield,
    clock: &dyn Clock,
) -> Result<Outcome, Error> {
    let view = Delivery::from(run);
    let run = &view;
    let result = deliver_inner(run, store, report, executor, shield, clock, None);
    if matches!(result, Err(Error::Storage(_))) {
        audit(
            run,
            store,
            clock,
            "session_end",
            json!({"outcome":"cleanup_failed","reason":"artifact_store_failed","operator_alert":true}),
        )?;
    }
    result
}
fn deliver_inner(
    run: &Delivery,
    store: &mut Store,
    report: Report<'_>,
    executor: &mut impl Executor,
    shield: &mut impl OutputShield,
    clock: &dyn Clock,
    restored: Option<(Vec<File>, Vec<Value>)>,
) -> Result<Outcome, Error> {
    if report.artifacts.len() > 256 || report.diff.len() > 64 * 1024 * 1024 {
        return Err(Error::Invalid("delivery_limit"));
    }
    let recovering = restored.is_some();
    if !recovering
        && store
            .session_task(run.prepared.domain(), run.prepared.task_id())?
            .state
            != "running"
    {
        return Err(Error::Invalid("delivery_not_running"));
    }
    let (files, planned) = if let Some(saved) = restored {
        saved
    } else {
        let mut files = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut total = report.diff.len();
        for path in report.artifacts {
            if path.as_str() == "workcell.diff" || !seen.insert(path.as_str().to_ascii_lowercase())
            {
                return Err(Error::Invalid("duplicate_artifact"));
            }
            let bytes = crate::apply_backup::observe(&run.workcell, path, 64 * 1024 * 1024)
                .map_err(|_| Error::Invalid("unsafe_artifact"))?
                .ok_or(Error::Invalid("missing_artifact"))?;
            total = total
                .checked_add(bytes.len())
                .filter(|n| *n <= 256 * 1024 * 1024)
                .ok_or(Error::Invalid("delivery_limit"))?;
            files.push(File {
                name: path.as_str().into(),
                bytes,
            });
        }
        files.push(File {
            name: "workcell.diff".into(),
            bytes: report.diff.to_vec(),
        });
        let local = Local::open(run.prepared.root()).map_err(Error::Storage)?;
        let mut planned = Vec::new();
        for file in &files {
            let versions = local
                .list_versions(
                    store,
                    run.prepared.domain(),
                    run.prepared.task_id(),
                    &file.name,
                )
                .map_err(Error::Storage)?;
            let version = versions
                .last()
                .map_or(0, |a| a.version)
                .checked_add(1)
                .ok_or(Error::Invalid("artifact_version"))?;
            let base = format!(
                "{}/{}/{}",
                run.prepared.domain().as_str(),
                run.prepared.task_id(),
                file.name
            );
            let key = if version == 1 {
                base
            } else {
                format!("{base}@v{version}")
            };
            planned.push(json!({"key":key,"version":version,"checksum":format!("sha256:{}",plugness_ir::canonical::sha256_hex(&file.bytes))}));
        }
        (files, planned)
    };
    let version = crate::ledger_transition::artifact_version(&planned)?;
    let resources = run.prepared.ir()["resources"]
        .as_array()
        .ok_or(Error::Invalid("invalid_ir"))?;
    let blueprint_spec = &resources
        .iter()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == run.prepared.blueprint().as_str())
        .ok_or(Error::Invalid("missing_blueprint"))?["spec"];
    let project_spec = &resources
        .iter()
        .find(|r| r["kind"] == "Project")
        .ok_or(Error::Invalid("missing_project"))?["spec"];
    let mut summary_broker = crate::credential_broker::from_snapshot(
        crate::credential_broker::Origin {
            root: run.prepared.root(),
            document: run.prepared.ir(),
        },
        project_spec,
        blueprint_spec,
        &run.workcell,
        Some(run.prepared.root()),
    )
    .map_err(Error::Invalid)?;
    let credentials = summary_broker.inventory().map_err(Error::Invalid)?;
    let masked_summary = credentials
        .mask(&json!(report.summary))
        .map_err(Error::Invalid)?;
    let task = store.session_task(run.prepared.domain(), run.prepared.task_id())?;
    if !recovering {
        let output_hash = plugness_ir::canonical::hash(report.output)
            .map_err(|_| Error::Invalid("invalid_output"))?;
        if masked_summary.as_str().is_none_or(|s| s.trim().is_empty()) {
            return Err(Error::Invalid("invalid_summary"));
        }
        pending::save(run, store, report.output, &files, &planned, now(clock)?)?;
        transition(
            store,
            run,
            clock,
            Event::ReportDone {
                attempt: run.attempt.clone(),
                contract_version: task.contract_version,
                summary: masked_summary
                    .as_str()
                    .ok_or(Error::Invalid("invalid_summary"))?
                    .into(),
                artifacts: planned
                    .iter()
                    .map(|p| p["key"].as_str().unwrap().to_owned())
                    .collect(),
                evidence: json!({"output_sha256":output_hash}),
            },
        )?;
    }
    let spec = &run.prepared.ir()["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == run.prepared.blueprint().as_str())
        .unwrap()["spec"];
    let mut check_revision = run.live_revision;
    let check = spec
        .get("check")
        .and_then(Value::as_str)
        .map(|name| {
            let resource = run.prepared.ir()["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["kind"] == "Check" && r["name"] == name)
                .ok_or(Error::Invalid("check_missing"))?;
            // Check retries are P1: capture authenticated Live once for this
            // evaluation, while immutable schema/commands remain snapshot-bound.
            let pinned = crate::pinned_decision::Pinned::from_document(
                run.prepared.root(),
                run.prepared.snapshot(),
                run.prepared.blueprint().as_str(),
                crate::pinned_decision::Identity {
                    session: run.session.parse().map_err(|_| Error::Invalid("invalid_session"))?,
                    domain: run.prepared.domain().clone(),
                    role: plugness_ir::tool_exposure::Role::Main,
                    task: Some(run.prepared.task_id().into()),
                },
                run.prepared.ir(),
            ).map_err(|_| Error::Invalid("check_snapshot"))?;
            let observed = pinned.observe_runtime_p2()
                .map_err(|_| Error::Invalid("check_live_unavailable"))?;
            check_revision = observed.revision();
            let prefix = format!("Check/{name}:");
            let values = observed.outcomes().iter().filter_map(|(key, outcome)| {
                key.strip_prefix(&prefix).map(|path| (path.to_owned(), outcome.value.clone()))
            }).collect();
            let effective = plugness_ir::schema::resource_schema("Check")
                .ok_or(Error::Invalid("check_schema"))?
                .apply_live_values(&resource["spec"], &values)
                .map_err(|_| Error::Invalid("check_live_invalid"))?;
            Contract::from_snapshot(name, &effective).map_err(Error::Invalid)
        })
        .transpose()?;
    let unverified = check.is_none();
    crate::failpoints::hit("FP-OCK-RUNNING")
        .map_err(|_| Error::Invalid("injected_check_failure"))?;
    let mut result = check.as_ref().map(|c| c.evaluate(report.output, executor));
    // Infrastructure retry is bounded and consumes no agent repair budget.
    if result.as_ref().is_some_and(|r| r.verdict == Verdict::Error) {
        result = check.as_ref().map(|c| c.evaluate(report.output, executor));
    }
    let verdict = result.as_ref().map_or(Verdict::Pass, |r| r.verdict);

    // A recorded `pass` lets the delegating Agent accept at once. It is
    // therefore the last step: after the Output Shield and the storage.
    let record = |store: &mut Store, verdict: Verdict| -> Result<u64, Error> {
        let check_ref = store.record_ledger_check(
            run.prepared.domain(),
            run.prepared.task_id(),
            &run.attempt,
            &version,
            verdict.as_str(),
            now(clock)?,
        )?;
        let details = json!({"event":"output_check_details","check":check.as_ref().map(Contract::name),"check_identity":check.as_ref().map(Contract::identity),"retries":check.as_ref().map(Contract::retries),"unverified":unverified,"artifact_version":version,"check_result_ref":check_ref,"result":result.as_ref().map(|r|r.to_value())});
        audit_at(run, store, clock, "host_event", details, check_revision)?;
        Ok(check_ref)
    };
    if verdict != Verdict::Pass {
        record(store, verdict)?;
    }
    let retry_limit = check.as_ref().map_or(0, Contract::retries);
    if verdict == Verdict::Error {
        transition(
            store,
            run,
            clock,
            Event::CheckFailed {
                attempt: run.attempt.clone(),
                retry_limit,
                persistent_error: true,
            },
        )?;
        return Ok(Outcome::CheckError);
    }
    if verdict == Verdict::Fail {
        let used: u64 = store
            .ledger_status(run.prepared.domain(), run.prepared.task_id())?
            .get("check_failures")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if used < retry_limit {
            transition(
                store,
                run,
                clock,
                Event::CheckRetry {
                    attempt: run.attempt.clone(),
                    retry_limit,
                    feedback: serde_json::to_string(&result.as_ref().unwrap().to_value())
                        .map_err(|_| Error::Invalid("check_feedback"))?,
                },
            )?;
            return Ok(Outcome::Repair);
        }
        transition(
            store,
            run,
            clock,
            Event::CheckFailed {
                attempt: run.attempt.clone(),
                retry_limit,
                persistent_error: false,
            },
        )?;
        return Ok(Outcome::Failed);
    }
    let selected = spec["shield"]
        .as_array()
        .ok_or(Error::Invalid("shield_set_missing"))?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or(Error::Invalid("shield_name"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let production = (|| -> Result<Vec<crate::shield_runtime::Finding>, &'static str> {
        let pinned = crate::pinned_decision::Pinned::from_document(
            run.prepared.root(),
            run.prepared.snapshot(),
            run.prepared.blueprint().as_str(),
            crate::pinned_decision::Identity {
                session: run.session.parse().map_err(|_| "invalid_session")?,
                domain: run.prepared.domain().clone(),
                role: plugness_ir::tool_exposure::Role::Main,
                task: Some(run.prepared.task_id().into()),
            },
            run.prepared.ir(),
        )
        .map_err(|_| "shield_snapshot")?;
        let project = &run.prepared.ir()["resources"]
            .as_array()
            .ok_or("invalid_ir")?
            .iter()
            .find(|r| r["kind"] == "Project")
            .ok_or("missing_project")?["spec"];
        let mut broker = crate::credential_broker::from_snapshot(
            crate::credential_broker::Origin {
                root: run.prepared.root(),
                document: run.prepared.ir(),
            },
            project,
            spec,
            &run.workcell,
            Some(run.prepared.root()),
        )?;
        let secrets = broker.inventory()?;
        secrets.with_secrets(|secrets| {
            pinned.scan_output(
                report.output,
                &files,
                secrets,
                now(clock).map_err(|_| "shield_clock")?,
            )
        })
    })();
    let finding_values = production
        .as_ref()
        .map(|f| {
            f.iter()
                .map(crate::shield_runtime::Finding::value)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let shield_result = match production {
        Err(reason) => Err(reason),
        Ok(findings) if !findings.is_empty() => Err("output_shield_block"),
        Ok(_) => shield.check(&selected, report.output, &files),
    };
    audit(
        run,
        store,
        clock,
        "shield",
        json!({"direction":"output","result":if shield_result.is_ok(){"pass"}else{"block"},"reason":shield_result.err(),"artifact_version":version,"findings":finding_values,"files":crate::shield_runtime::digests(&files)}),
    )?;
    if shield_result.is_err() {
        // The M2 lifecycle owns the failure transition even when the scanner
        // implementation is supplied by a later milestone.
        record(store, Verdict::Fail)?;
        let used =
            store.ledger_status(run.prepared.domain(), run.prepared.task_id())?["check_failures"]
                .as_u64()
                .unwrap_or(0);
        let event = if used < retry_limit {
            Event::CheckRetry {
                attempt: run.attempt.clone(),
                retry_limit,
                feedback: "Output Shield blocked delivery".into(),
            }
        } else {
            Event::CheckFailed {
                attempt: run.attempt.clone(),
                retry_limit,
                persistent_error: false,
            }
        };
        transition(store, run, clock, event)?;
        return Ok(Outcome::OutputBlocked);
    }
    // Commands and output scanners must not make the checked workcell diverge
    // from the immutable bytes captured for this delivery. A mutated artifact
    // requires a fresh report/check, never acceptance of the earlier payload.
    for file in files.iter().filter(|f|f.name!="workcell.diff") {
        let path:ProjectPath=file.name.parse().map_err(|_|Error::Invalid("artifact_path"))?;
        if crate::apply_backup::observe(&run.workcell,&path,64*1024*1024)
            .map_err(|_|Error::Invalid("artifact_changed_during_check"))?!=Some(file.bytes.clone()) {
            audit(run,store,clock,"artifact",json!({"op":"put_failed","name":file.name,"reason":"artifact_changed_during_check","artifact_version":version}))?;
            return Err(Error::Invalid("artifact_changed_during_check"));
        }
    }
    let permit = DeliveryPermit::after_checks(true, true).map_err(Error::Storage)?;
    let local = Local::open(run.prepared.root()).map_err(Error::Storage)?;
    let mut artifacts = Vec::new();
    for (file, plan) in files.into_iter().zip(&planned) {
        let key = plan["key"].as_str().ok_or(Error::Invalid("pending_plan"))?;
        match local.stat(store, run.prepared.domain(), key) {
            Ok(existing) => {
                let bytes = local
                    .get(store, run.prepared.domain(), key, now(clock)?)
                    .map_err(Error::Storage)?;
                if bytes != file.bytes
                    || existing.checksum != plan["checksum"]
                    || existing.version != plan["version"]
                {
                    return Err(Error::Invalid("pending_artifact_conflict"));
                }
                artifacts.push(existing);
                continue;
            }
            Err(crate::artifact_store::Error::NotFound) => {}
            Err(e) => return Err(Error::Storage(e)),
        }
        let versions = local
            .list_versions(
                store,
                run.prepared.domain(),
                run.prepared.task_id(),
                &file.name,
            )
            .map_err(Error::Storage)?;
        if versions.last().map_or(1, |a| a.version + 1)
            != plan["version"]
                .as_u64()
                .ok_or(Error::Invalid("pending_plan"))?
        {
            return Err(Error::Invalid("pending_artifact_conflict"));
        }
        artifacts.push(
            local
                .put(
                    store,
                    run.prepared.domain(),
                    Put {
                        task_id: run.prepared.task_id(),
                        attempt_id: &run.attempt,
                        name: &file.name,
                        bytes: &file.bytes,
                        new_version: true,
                        clock: now(clock)?,
                        live_revision: run.live_revision,
                    },
                    &permit,
                )
                .map_err(Error::Storage)?,
        );
    }
    let check_ref = record(store, Verdict::Pass)?;
    pending::published(run, store, &version, check_ref, now(clock)?)?;
    if check.as_ref().is_some_and(Contract::auto_accept) {
        transition(
            store,
            run,
            clock,
            Event::Accept {
                attempt: run.attempt.clone(),
                artifact_version: version,
                check_result_ref: check_ref,
                rationale: "Pinned Check permits automatic acceptance".into(),
                auto_accept: true,
            },
        )?;
        Ok(Outcome::Done { artifacts })
    } else {
        Ok(Outcome::AwaitingAcceptance {
            artifacts,
            artifact_version: version,
            check_result_ref: check_ref,
            unverified,
        })
    }
}
fn audit(
    run: &Delivery,
    store: &mut Store,
    clock: &dyn Clock,
    kind: &str,
    payload: Value,
) -> Result<(), Error> {
    audit_at(run, store, clock, kind, payload, run.live_revision)
}
fn audit_at(
    run: &Delivery,
    store: &mut Store,
    clock: &dyn Clock,
    kind: &str,
    payload: Value,
    live_revision: u64,
) -> Result<(), Error> {
    store
        .append_masked_event(
            run.prepared.domain(),
            &plugness_ir::trail_record::Event {
                kind: kind.into(),
                time: now(clock)?,
                session: Some(run.session.clone()),
                task: Some(run.prepared.task_id().into()),
                attempt: Some(run.attempt.clone()),
                actor: "plugness".into(),
                live_revision,
                payload,
            },
        )
        .map_err(Error::Audit)?;
    Ok(())
}
