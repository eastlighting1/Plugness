//! Ordered driver-start coordinator. Setup failure retains diagnostic files and
//! records T19; no tool execution can begin before observed inventory matches.
use crate::{
    clock::Clock,
    session_driver::{Driver, StartContext},
    session_preflight::Prepared,
    session_store::{Claim, StartAttempt},
    sqlite_store::Store,
    workcell_paths::WorkcellRoot,
};
use plugness_ir::{fingerprint, trail_record::Event};
use plugness_types::{Name, ProjectPath, Sha256};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Debug)]
pub struct Error {
    pub step: u8,
    pub reason: &'static str,
    pub cleanup_failed: bool,
    pub driver_reason: Option<&'static str>,
}
fn err(step: u8, reason: &'static str) -> Error {
    Error {
        step,
        reason,
        cleanup_failed: false,
        driver_reason: None,
    }
}
pub enum Workcell<'a> {
    Copy,
    CopyWithGit {
        git: &'a crate::git_process::Runner,
        hooks: &'a plugness_platform::PrivateDirectory,
    },
    Git {
        base_commit: &'a str,
        git: &'a crate::git_process::Runner,
        hooks: &'a plugness_platform::PrivateDirectory,
    },
}
pub struct Options<'a> {
    pub owner: &'a str,
    pub attempt: &'a str,
    pub lease: &'a str,
    pub lease_ms: i64,
    pub max_concurrent: u64,
    pub budget_open: bool,
    pub workcell_root: &'a ProjectPath,
    pub workcell: Workcell<'a>,
    pub expected_tools: &'a BTreeSet<String>,
    pub tool_check_timeout: Duration,
}
pub struct Running {
    pub network: Option<crate::egress_runtime::Proxy>,
    pub prepared: Prepared,
    pub session: String,
    pub attempt: String,
    pub owner: String,
    pub fingerprint: Sha256,
    pub workcell: PathBuf,
    pub volume: crate::session_volume::Volume,
    pub live_revision: u64,
    pub copy_manifest: Option<Value>,
    /// The instructions of the operator that the Agent has read.
    pub(crate) steered: std::sync::Mutex<BTreeSet<String>>,
}
/// M2 task executor is the admitted main session with a bound task. Automatic
/// Plugness tools are included by Port; callers cannot narrow the comparison.
pub fn expected_tools(prepared: &Prepared) -> Result<BTreeSet<String>, Error> {
    expected_tools_for_role(prepared, plugness_ir::tool_exposure::Role::Main)
}
pub fn expected_tools_for_role(
    prepared: &Prepared,
    role: plugness_ir::tool_exposure::Role,
) -> Result<BTreeSet<String>, Error> {
    let resources = prepared.ir()["resources"]
        .as_array()
        .ok_or_else(|| err(1, "tool_port_configuration"))?;
    let project = &resources
        .iter()
        .find(|r| r["kind"] == "Project")
        .ok_or_else(|| err(1, "tool_port_configuration"))?["spec"];
    let blueprint = &resources
        .iter()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == prepared.blueprint().as_str())
        .ok_or_else(|| err(1, "tool_port_configuration"))?["spec"];
    let port = plugness_ir::tool_port::Port::compile(
        project,
        blueprint,
        plugness_ir::tool_exposure::Session {
            role,
            task_bound: true,
        },
    )
    .map_err(|_| err(1, "tool_port_configuration"))?;
    Ok(port.tools().clone())
}
fn now(clock: &dyn Clock, step: u8) -> Result<i64, Error> {
    clock.now_ms().map_err(|_| err(step, "clock_failed"))
}
#[allow(clippy::too_many_arguments)]
fn failed(
    store: &mut Store,
    prepared: &Prepared,
    driver: &mut dyn Driver,
    step: u8,
    reason: &'static str,
    clock: &dyn Clock,
    options: &Options<'_>,
    session: &str,
    allocation: &crate::session_startup_cleanup::Allocation,
) -> Error {
    let mut failure = err(step, reason);
    failure.cleanup_failed = driver.stop().is_err();
    // A resume read may discover an unpaired external write. That quarantine
    // is not a failed allocation: retain its Workcell and durable intent.
    if store.session_task(prepared.domain(),prepared.task_id()).is_ok_and(|task|task.state=="reconcile") {
        if let Ok(now)=clock.now_ms(){
            if store.append_masked_event(prepared.domain(),&Event{kind:"host_event".into(),time:now,session:Some(session.into()),task:Some(prepared.task_id().into()),attempt:Some(options.attempt.into()),actor:"plugness".into(),live_revision:0,payload:json!({"event":"setup_recovery_quarantined","reason":reason,"workcell_preserved":true})}).is_err(){failure.cleanup_failed=true;}
        }else{failure.cleanup_failed=true;}
        return failure;
    }
    match clock.now_ms() {
        Ok(t) => {
            let terminal=match store.session_task(prepared.domain(),prepared.task_id()) {
                Ok(task) if task.state=="running"=>store.fail_running_session_setup(prepared.domain(),prepared.task_id(),
                    options.owner,options.attempt,session,t),
                Ok(_)=>store.fail_session_setup(prepared.domain(),prepared.task_id(),
                    if matches!(reason,"setup_failed"|"handle_in_use"|"host_start_failed"|"tool_mismatch"|"retries_exhausted"|"resume_failed") {reason}else{"setup_failed"},t),
                Err(error)=>Err(error),
            };
            if terminal.is_err() {
                failure.cleanup_failed = true;
            }
        }
        Err(_) => failure.cleanup_failed = true,
    }
    if !failure.cleanup_failed {
        match clock.now_ms() {
            Ok(now) => {
                if let Err(reason) = crate::session_startup_cleanup::cleanup(
                    prepared, options, session, allocation, store, now,
                ) {
                    failure.cleanup_failed = true;
                    let _=store.append_masked_event(prepared.domain(),&Event{kind:"host_event".into(),time:now,session:Some(session.into()),task:Some(prepared.task_id().into()),attempt:None,actor:"plugness".into(),live_revision:0,payload:json!({"event":"setup_cleanup","stage":"failed","reason":reason})});
                } else if crate::session_startup_cleanup::release(prepared,session,store).is_err() {
                    failure.cleanup_failed = true;
                }
            }
            Err(_) => failure.cleanup_failed = true,
        }
    }
    failure
}
/// Call after steps 1–3. The queue row intentionally survives fingerprint or
/// claim failure. Unsupported service plans are refused before any mutation.
pub fn start(
    prepared: Prepared,
    input: fingerprint::Input<'_>,
    options: Options<'_>,
    store: &mut Store,
    driver: &mut dyn Driver,
    clock: &dyn Clock,
) -> Result<Running, Error> {
    use rusqlite::OptionalExtension;
    let parent: Option<Option<String>> = store
        .connection
        .query_row(
            "SELECT parent_task_id FROM tasks WHERE domain=?1 AND task_id=?2",
            rusqlite::params![prepared.domain().as_str(), prepared.task_id()],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| err(1, "task_read_failed"))?;
    let role = if parent.flatten().is_some() {
        plugness_ir::tool_exposure::Role::Sub
    } else {
        plugness_ir::tool_exposure::Role::Main
    };
    if *options.expected_tools != expected_tools_for_role(&prepared, role)? {
        return Err(err(1, "tool_port_expectation_mismatch"));
    }
    if options.tool_check_timeout.is_zero() || options.tool_check_timeout > Duration::from_secs(60)
    {
        return Err(err(1, "invalid_tool_check_timeout"));
    }
    let spec = &prepared.ir()["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == prepared.blueprint().as_str())
        .unwrap()["spec"];
    // Load fixed gateway declarations before any host starts; fingerprinting
    // below also measures executable bytes. Secrets are fetched per call.
    crate::connector_service::tools(prepared.root(), prepared.ir(), spec)
        .map_err(|reason| err(1, reason))?;
    if spec["secrets"].as_object().is_some_and(|m| !m.is_empty()) {
        let project = prepared.ir()["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["kind"] == "Project")
            .ok_or_else(|| err(1, "project_missing"))?;
        // Reject a vault inside the copy source before creating a Workcell: a
        // private original path alone cannot prevent its copied bytes leaking.
        crate::credential_broker::from_snapshot(crate::credential_broker::Origin{root:prepared.root(),document:prepared.ir()},&project["spec"], spec, prepared.root(), None)
            .map_err(|reason| err(1, reason))?;
    }
    let (mode, base) = match &options.workcell {
        Workcell::Copy | Workcell::CopyWithGit { .. } => ("copy", "none"),
        Workcell::Git { base_commit, .. } => ("worktree", *base_commit),
    };
    if input
        .workcell
        .as_ref()
        .is_none_or(|w| w.mode != mode || w.base_commit != base)
        || !matches!(input.launched_by, Some(fingerprint::LaunchedBy::Plugness))
    {
        return Err(err(4, "workcell_fingerprint_mismatch"));
    }
    let live_revision = input
        .live_revision_at_start
        .and_then(|r| u64::try_from(r).ok())
        .ok_or_else(|| err(4, "live_revision_missing"))?;
    prepared.recheck().map_err(|e| err(e.step, e.reason))?;
    store
        .create_session_task(
            prepared.domain(),
            prepared.task_id(),
            prepared.blueprint(),
            now(clock, 3)?,
        )
        .map_err(|_| err(3, "task_create_failed"))?;
    let (projection, fingerprint) = prepared
        .fingerprint(input)
        .map_err(|e| err(e.step, e.reason))?;
    let session = crate::session_preflight::new_session_id(&fingerprint)
        .map_err(|e| err(e.step, e.reason))?;
    let mut knowledge_pin = projection["knowledge_index_version"]
        .as_i64()
        .map(|version| {
            crate::session_knowledge_pin::StartupPin::acquire(
                prepared.root(),
                prepared.domain(),
                session.as_str(),
                version,
            )
        })
        .transpose()
        .map_err(|reason| err(4, reason))?;
    store
        .claim_session_task(
            prepared.domain(),
            &Claim {
                task_id: prepared.task_id(),
                owner: options.owner,
                lease_id: options.lease,
                clock: now(clock, 5)?,
                lease_ms: options.lease_ms,
                max_concurrent: options.max_concurrent,
                budget_open: options.budget_open,
            },
        )
        .map_err(|_| err(5, "claim_failed"))?;
    let mut allocation = crate::session_startup_cleanup::Allocation::new();
    let setup = (|| -> Result<(PathBuf, crate::session_volume::Volume, Option<Value>), Error> {
        crate::workcell_paths::reserve(prepared.root(), options.workcell_root)
            .map_err(|_| err(6, "workcell_root_create_failed"))?;
        let root = WorkcellRoot::open(prepared.root(), options.workcell_root)
            .map_err(|e| match e {
                crate::workcell_paths::Error::RootTooLong => err(6, "workcell_root_too_long"),
                _ => err(6, "workcell_root_bind_failed"),
            })?;
        crate::session_startup_cleanup::recover(&prepared,&options,store,now(clock,6)?)
            .map_err(|reason|err(6,reason))?;
        // A retry continues in the Workcell of its last attempt: replacing it
        // would lose work. It stays in place when this start fails as well.
        let earlier = crate::session_step::earlier_workcell(store, &prepared, &root, mode, base)
            .map_err(|reason| err(6, reason))?;
        let (workcell, copy_manifest) = if let Some(earlier) = &earlier {
            (earlier.path.clone(), earlier.copy_manifest.clone())
        } else {
        let empty = root
            .create_empty(prepared.domain(), prepared.task_id())
            .map_err(|_| err(6, "workcell_reservation_failed"))?;
        allocation.path = Some(empty.path().to_owned());
        crate::session_startup_cleanup::remember(&prepared,&options,&session,&allocation,store,now(clock,6)?)
            .map_err(|reason|err(6,reason))?;
        match &options.workcell {
            Workcell::Copy | Workcell::CopyWithGit { .. } => {
                let shared = crate::knowledge_index::resource(prepared.ir(), "Blueprint", prepared.blueprint().as_str())
                    .ok()
                    .and_then(|spec| spec["shared"]["path"].as_str())
                    .map(|path| format!("{}/{}", path.trim_end_matches('/'), prepared.domain().as_str()));
                let left_out = shared
                    .into_iter()
                    .chain([options.workcell_root.as_str().to_owned()])
                    .collect::<Vec<_>>();
                let populated =
                    crate::workcell_copy::populate_without(empty, prepared.root(), Default::default(), &left_out)
                        .map_err(|error| match error {
                            crate::workcell_copy::Error::Path(path) => {
                                let mut error = err(6, "workcell_path_unsupported");
                                // The session ends here; one path stays in memory.
                                error.driver_reason = Some(Box::leak(path.into_boxed_str()));
                                error
                            }
                            crate::workcell_copy::Error::LimitExceeded => err(6, "workcell_too_large"),
                            _ => err(6, "workcell_copy_failed"),
                        })?;
                (
                    populated.path().to_owned(),
                    Some(populated.manifest().clone()),
                )
            }
            Workcell::Git {
                base_commit,
                git,
                hooks,
            } => (
                crate::workcell_git::populate(
                    empty,
                    prepared.root(),
                    base_commit,
                    git,
                    hooks,
                    Duration::from_secs(30),
                )
                .map_err(|error| match error {
                    crate::workcell_git::Error::UnsupportedVersion => err(6, "git_version_unsupported"),
                    _ => err(6, "setup_failed"),
                })?
                .path()
                .to_owned(),
                None,
            ),
        }
        };
        allocation.git_ready = mode == "worktree";
        if spec["secrets"].as_object().is_some_and(|m| !m.is_empty()) {
            let project = prepared.ir()["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["kind"] == "Project")
                .ok_or_else(|| err(6, "project_missing"))?;
            crate::credential_broker::from_snapshot(crate::credential_broker::Origin{root:prepared.root(),document:prepared.ir()},&project["spec"], spec, &workcell, None)
                .map_err(|reason| err(6, reason))?;
        }
        if mode == "copy" {
            allocation.baseline = Some(
                crate::workcell_diff::capture(&workcell, crate::workcell_diff::SNAPSHOT_MAX_BYTES)
                    .map_err(|error| match error {
                        crate::workcell_diff::Error::Limit => err(6, "workcell_too_large"),
                        _ => err(6, "workcell_baseline_capture_failed"),
                    })?,
            );
        }
        if earlier.is_none() {
        crate::session_startup_cleanup::remember(&prepared,&options,&session,&allocation,store,now(clock,6)?)
            .map_err(|reason|err(6,reason))?;
        }
        crate::failpoints::hit("FP-SES-STEP-6").map_err(|_| err(6, "setup_failed"))?;
        crate::failpoints::hit("FP-WCL-CREATED").map_err(|_| err(6, "setup_failed"))?;
        if let (Workcell::CopyWithGit { git, hooks }, None) = (&options.workcell, &earlier) {
            crate::session_copy_git::initialize(
                &workcell,
                prepared.domain(),
                prepared.task_id(),
                &crate::session_copy_git::Git { runner: git, hooks },
            )
            .map_err(|_| err(6, "copy_git_initialize_failed"))?;
        }
        crate::failpoints::hit("FP-SES-STEP-7").map_err(|_| err(7, "setup_failed"))?;
        let session_name: Name = session.parse().map_err(|_| err(7, "setup_failed"))?;
        let volume =
            crate::session_volume::Volume::open(prepared.root(), prepared.domain(), &session_name)
                .map_err(|_| err(7, "setup_failed"))?;
        if mode == "copy" {
            let bytes = match &earlier {
                // The delivered diff covers the work of every attempt.
                Some(earlier) => earlier.baseline.clone(),
                None => crate::workcell_diff::capture(&workcell, crate::workcell_diff::SNAPSHOT_MAX_BYTES)
                    .map_err(|_| err(6, "workcell_baseline_capture_failed"))?
                    .encode()
                    .map_err(|_| err(6, "workcell_baseline_encode_failed"))?,
            };
            crate::private_state::write(
                &prepared
                    .root()
                    .join(format!(".plugness/state/sessions/{session}/baseline.json")),
                &bytes,
                false,
            )
            .map_err(|_| err(7, "setup_failed"))?;
        }
        let brief_hash = crate::brief_runtime::persist(prepared.root(), &session, prepared.brief())
            .map_err(|_| err(7, "setup_failed"))?;
        let record = json!({"session_id":session,"domain":prepared.domain().as_str(),"blueprint":prepared.blueprint().as_str(),"snapshot_id":prepared.snapshot().as_str(),"task_id":prepared.task_id(),"attempt_id":options.attempt,"host":prepared.host(),"workcell":{"mode":mode,"path":workcell,"base_commit":base},"fingerprint":projection,"fingerprint_sha256":fingerprint.as_str(),"brief_sha256":brief_hash,"launched_by":"plugness","live_revision_at_start":live_revision,"copy_manifest":copy_manifest});
        crate::session_record::create(prepared.root(), prepared.domain(), &session_name, &record)
            .map_err(|_| err(7, "setup_failed"))?;
        crate::agent_auth::issue_session(
            prepared.root(),
            store,
            prepared.domain(),
            &session,
            prepared.blueprint().as_str(),
            prepared.task_id(),
        )
        .map_err(|reason| err(7, reason))?;
        Ok((workcell, volume, copy_manifest))
    })();
    let (workcell, volume, copy_manifest) = match setup {
        Ok(result) => result,
        Err(e) => {
            let mut failure = failed(
                store,
                &prepared,
                driver,
                e.step,
                e.reason,
                clock,
                &options,
                &session,
                &allocation,
            );
            failure.driver_reason = e.driver_reason;
            return Err(failure);
        }
    };
    let host_directory = volume.host_directory();
    if crate::failpoints::hit("FP-SES-STEP-8").is_err() {
        return Err(failed(
            store,
            &prepared,
            driver,
            8,
            "setup_failed",
            clock,
            &options,
            &session,
            &allocation,
        ));
    }
    let network =
        match crate::session_network::start(&prepared, &session, role).and_then(|network| {
            let environment = network
                .as_ref()
                .map(|p| p.environment())
                .unwrap_or_default();
            driver
                .configure_network(&environment)
                .map_err(|e| e.reason)?;
            Ok(network)
        }) {
            Ok(network) => network,
            Err(reason) => {
                return Err(failed(
                    store,
                    &prepared,
                    driver,
                    8,
                    reason,
                    clock,
                    &options,
                    &session,
                    &allocation,
                ));
            }
        };
    if crate::failpoints::hit("FP-SES-STEP-9").is_err() {
        return Err(failed(
            store,
            &prepared,
            driver,
            9,
            "host_start_failed",
            clock,
            &options,
            &session,
            &allocation,
        ));
    }
    if crate::startup_host_recovery::prepare(prepared.root(),prepared.domain(),prepared.task_id(),options.attempt,&session,driver).is_err(){return Err(failed(store,&prepared,driver,9,"host_identity_unavailable",clock,&options,&session,&allocation));}
    let pid = match driver.start(&StartContext {
        session_id: &session,
        workcell: &workcell,
        host_directory: &host_directory,
        brief: &prepared.brief().text,
        resume_session: None,
    }) {
        Ok(pid) => pid,
        Err(cause) => {
            let mut error = failed(
                store,
                &prepared,
                driver,
                9,
                "host_start_failed",
                clock,
                &options,
                &session,
                &allocation,
            );
            error.driver_reason = Some(cause.reason);
            return Err(error);
        }
    };
    let ownership=(|| {let identity=driver.recovery_identity().map_err(|_|())?;if let Some(identity)=identity {if identity.pid!=pid{return Err(())}crate::startup_host_recovery::remember(prepared.root(),prepared.domain(),prepared.task_id(),options.attempt,&session,&identity).map_err(|_|())?;}Ok::<(),()>(())})();
    if ownership.is_err(){return Err(failed(store,&prepared,driver,9,"host_identity_unavailable",clock,&options,&session,&allocation));}
    let attempt = StartAttempt {
        task_id: prepared.task_id(),
        owner: options.owner,
        attempt_id: options.attempt,
        session_id: &session,
        host: prepared.host(),
        fingerprint: &fingerprint,
        clock: match now(clock, 9) {
            Ok(t) => t,
            Err(e) => {
                return Err(failed(
                    store,
                    &prepared,
                    driver,
                    e.step,
                    e.reason,
                    clock,
                    &options,
                    &session,
                    &allocation,
                ));
            }
        },
        host_pid: Some(pid),
    };
    if store
        .start_session_attempt(prepared.domain(), &attempt)
        .is_err()
    {
        return Err(failed(
            store,
            &prepared,
            driver,
            9,
            "host_start_failed",
            clock,
            &options,
            &session,
            &allocation,
        ));
    }
    if crate::session_startup_cleanup::release(&prepared,&session,store).is_err() {
        return Err(failed(store,&prepared,driver,9,"allocation_store",clock,&options,&session,&allocation));
    }
    if crate::failpoints::hit("FP-HST-STARTED").is_err() {
        return Err(failed(
            store,
            &prepared,
            driver,
            9,
            "host_start_failed",
            clock,
            &options,
            &session,
            &allocation,
        ));
    }
    if let Some(handle) = spec["handle"].as_str() {
        if store
            .handle_attach(
                prepared.domain(),
                handle,
                &session,
                prepared.task_id(),
                attempt.clock,
            )
            .is_err()
        {
            return Err(failed(
                store,
                &prepared,
                driver,
                9,
                "handle_in_use",
                clock,
                &options,
                &session,
                &allocation,
            ));
        }
    }
    if crate::failpoints::hit("FP-SES-STEP-10").is_err() {
        return Err(failed(
            store,
            &prepared,
            driver,
            10,
            "host_start_failed",
            clock,
            &options,
            &session,
            &allocation,
        ));
    }
    let actual = match driver.loaded_tools(options.tool_check_timeout) {
        Ok(tools) => tools,
        Err(cause) => {
            let mut error=failed(
                store,
                &prepared,
                driver,
                10,
                "host_start_failed",
                clock,
                &options,
                &session,
                &allocation,
            );
            error.driver_reason=Some(cause.reason);
            return Err(error);
        }
    };
    if crate::failpoints::hit("FP-SES-STEP-11").is_err() {
        return Err(failed(
            store,
            &prepared,
            driver,
            11,
            "tool_mismatch",
            clock,
            &options,
            &session,
            &allocation,
        ));
    }
    if actual != *options.expected_tools {
        let payload = json!({"event":"tool_mismatch","missing":options.expected_tools.difference(&actual).collect::<Vec<_>>(),"unexpected":actual.difference(options.expected_tools).collect::<Vec<_>>()});
        let _ = store.append_masked_event(
            prepared.domain(),
            &Event {
                kind: "host_event".into(),
                time: match now(clock, 11) {
                    Ok(t) => t,
                    Err(e) => {
                        return Err(failed(
                            store,
                            &prepared,
                            driver,
                            e.step,
                            e.reason,
                            clock,
                            &options,
                            &session,
                            &allocation,
                        ));
                    }
                },
                session: Some(session.clone()),
                task: Some(prepared.task_id().into()),
                attempt: Some(options.attempt.into()),
                actor: "plugness".into(),
                live_revision,
                payload,
            },
        );
        return Err(failed(
            store,
            &prepared,
            driver,
            11,
            "tool_mismatch",
            clock,
            &options,
            &session,
            &allocation,
        ));
    }
    let attempt = StartAttempt {
        clock: match now(clock, 12) {
            Ok(t) => t,
            Err(e) => {
                return Err(failed(
                    store,
                    &prepared,
                    driver,
                    e.step,
                    e.reason,
                    clock,
                    &options,
                    &session,
                    &allocation,
                ));
            }
        },
        ..attempt
    };
    if store
        .session_running(prepared.domain(), &attempt, true)
        .is_err()
    {
        let cleanup_failed = driver.stop().is_err();
        return Err(Error {
            step: 12,
            reason: "lease_lost",
            cleanup_failed,
            driver_reason: None,
        });
    }
    if store.append_masked_event(prepared.domain(),&Event{kind:"session_start".into(),time:now(clock,12)?,session:Some(session.clone()),task:Some(prepared.task_id().into()),attempt:Some(options.attempt.into()),actor:"plugness".into(),live_revision,payload:json!({"fingerprint":fingerprint.as_str(),"snapshot_id":prepared.snapshot().as_str(),"blueprint":prepared.blueprint().as_str(),"launched_by":"plugness"})}).is_err() {
        let cleanup_failed=driver.stop().is_err(); return Err(Error{step:12,reason:"session_start_audit_failed",cleanup_failed,driver_reason:None});
    }
    if let Err(e) = driver.bind_runtime(
        &prepared,
        &session,
        options.attempt,
        options.owner,
        store,
        now(clock,12)?,
    ) {
        return Err(failed(
            store,
            &prepared,
            driver,
            12,
            e.reason,
            clock,
            &options,
            &session,
            &allocation,
        ));
    }
    if let Some(pin) = knowledge_pin.as_mut() {
        pin.commit();
    }
    Ok(Running {
        network,
        prepared,
        session,
        attempt: options.attempt.into(),
        owner: options.owner.into(),
        fingerprint,
        workcell,
        volume,
        live_revision,
        copy_manifest,
        steered: Default::default(),
    })
}
impl Running {
    pub fn copy_diff(&self) -> Result<Vec<u8>, Error> {
        if self.copy_manifest.is_none() {
            return Err(err(15, "not_copy_workcell"));
        }
        let path: ProjectPath = format!(".plugness/state/sessions/{}/baseline.json", self.session)
            .parse()
            .map_err(|_| err(15, "invalid_session"))?;
        let bytes = crate::apply_backup::observe(self.prepared.root(), &path, crate::workcell_diff::BASELINE_MAX_ENCODED_BYTES as u64)
            .map_err(|_| err(15, "baseline_read_failed"))?
            .ok_or_else(|| err(15, "baseline_missing"))?;
        let baseline = crate::workcell_diff::Baseline::decode(&bytes, crate::workcell_diff::SNAPSHOT_MAX_BYTES)
            .map_err(|_| err(15, "baseline_invalid"))?;
        crate::workcell_diff::copy(&self.workcell, &baseline, crate::workcell_diff::DIFF_MAX_BYTES)
            .map_err(|_| err(15, "diff_failed"))
    }
    pub fn workcell(&self) -> &Path {
        &self.workcell
    }
    /// Every injection (including after compaction) is audited before delivery.
    pub fn inject(
        &self,
        store: &mut Store,
        driver: &mut dyn Driver,
        clock: &dyn Clock,
        steering: &[crate::working_context::Steering<'_>],
        revision: u64,
        injection_id: &str,
    ) -> Result<(), Error> {
        let current = store
            .session_context(
                self.prepared.domain(),
                self.prepared.task_id(),
                &self.attempt,
                &self.session,
            )
            .map_err(|_| err(13, "task_read_failed"))?;
        let task = current.task;
        let handoff_path: ProjectPath =
            format!(".plugness/state/sessions/{}/handoff.md", self.session)
                .parse()
                .map_err(|_| err(13, "invalid_session"))?;
        let handoff = crate::apply_backup::observe(self.prepared.root(), &handoff_path, 32768)
            .map_err(|_| err(13, "handoff_read_failed"))?
            .map(String::from_utf8)
            .transpose()
            .map_err(|_| err(13, "handoff_encoding"))?;
        let injection_clock = now(clock, 13)?;
        let delegated = crate::task_turns::delegated(store, self.prepared.domain(), &task.id)
            .map_err(|_| err(13, "task_read_failed"))?
            .iter()
            .map(crate::task_turns::Delegated::summary)
            .collect::<Vec<_>>();
        let block = crate::working_context::build(
            &self.prepared.brief().text,
            &crate::working_context::TaskSummary {
                task_id: &task.id,
                state: &task.state,
                reason: task.reason.as_deref(),
                contract_version: task.contract_version,
                attempt_count: task.attempt_count,
                attempt_id: Some(&self.attempt),
                parent_task_id: current.parent.as_deref(),
                last_check_result: &current.check,
                artifact_keys: &current.artifacts,
                handoff: handoff.as_ref().map(|_| handoff_path.as_str()),
                delegated: &delegated,
            },
            steering,
            revision,
            injection_id,
        )
        .map_err(|_| {
            let audit = store.append_masked_event(
                self.prepared.domain(),
                &Event {
                    kind: "host_event".into(),
                    time: injection_clock,
                    session: Some(self.session.clone()),
                    task: Some(task.id.clone()),
                    attempt: Some(self.attempt.clone()),
                    actor: "plugness".into(),
                    live_revision: revision,
                    payload: json!({"event":"reinject","result":"refused","code":"PLG-9011"}),
                },
            );
            if audit.is_err() {
                err(13, "context_audit_failed")
            } else {
                err(13, "context_failed")
            }
        })?;
        // The first directive can start a model turn. Apply the same actual
        // four-scope budget gate used between turns before any host injection.
        let pinned=crate::pinned_decision::Pinned::from_preflight(&self.prepared,crate::pinned_decision::Identity{session:self.session.parse().map_err(|_|err(13,"invalid_session"))?,domain:self.prepared.domain().clone(),role:crate::task_turns::role(store,&self.prepared).map_err(|_|err(13,"pin_failed"))?,task:Some(self.prepared.task_id().into())}).map_err(|_|err(13,"pin_failed"))?;
        if pinned.budget().is_some(){
            let owner=crate::pinned_decision::BudgetGateOwner{attempt_id:&self.attempt,lease_owner:&self.owner,expected_epoch:task.epoch,clock:now(clock,13)?};
            let gate=pinned.apply_budget_gate(store,&owner,&[]).map_err(|_|err(13,"budget_gate_failed"))?;
            if gate.state()!=crate::budget_gate_store::GateState::Running{return Err(err(13,"budget_exhausted"))}
        }
        let event = Event {
            kind: "host_event".into(),
            time: now(clock, 13)?,
            session: Some(self.session.clone()),
            task: Some(task.id),
            attempt: Some(self.attempt.clone()),
            actor: "plugness".into(),
            live_revision: revision,
            payload: json!({}),
        };
        let injection = crate::working_context::prepare_injection(
            store,
            self.prepared.domain(),
            event,
            block,
            injection_id,
            revision,
        )
        .map_err(|_| err(13, "context_audit_failed"))?;
        crate::context_directive::publish(self.prepared.root(), self.prepared.domain(),
            &self.session.parse().map_err(|_| err(13, "context_record_failed"))?,
            &injection, driver.context_via_mcp())
            .map_err(|_| err(13, "context_record_failed"))?;
        if driver.context_via_mcp() {
            driver.inject("Read MCP resource plugness://directive before accepting the next prompt. Its contents are the current authoritative Plugness directive.")
                .map_err(|_| err(13, "context_delivery_failed"))?;
            return Ok(());
        }
        driver
            .inject(injection.block())
            .map_err(|cause| { let mut failure=err(13,"context_delivery_failed"); failure.driver_reason=Some(cause.reason); failure })?;
        crate::session_record::record_injected(
            self.prepared.root(),
            self.prepared.domain(),
            &self
                .session
                .parse()
                .map_err(|_| err(13, "context_record_failed"))?,
            &injection,
        )
        .map_err(|_| err(13, "context_record_failed"))
    }
    /// M2 single-session role; delegated role admission is added by M4.
    pub fn inject_current(
        &self,
        store: &mut Store,
        driver: &mut dyn Driver,
        clock: &dyn Clock,
        injection_id: &str,
    ) -> Result<(), Error> {
        let pinned = crate::pinned_decision::Pinned::from_preflight(
            &self.prepared,
            crate::pinned_decision::Identity {
                session: self
                    .session
                    .parse()
                    .map_err(|_| err(13, "invalid_session"))?,
                domain: self.prepared.domain().clone(),
                role: crate::task_turns::role(store, &self.prepared)
                    .map_err(|_| err(13, "pin_failed"))?,
                task: Some(self.prepared.task_id().into()),
            },
        )
        .map_err(|_| err(13, "pin_failed"))?;
        let view = pinned
            .read_turn_configuration()
            .map_err(|_| err(13, "live_read_failed"))?;
        if view.controls().stop {
            return Err(err(13, "session_stopped_or_paused"));
        }
        let steering = view
            .controls()
            .steer
            .iter()
            .map(|d| crate::working_context::Steering {
                id: &d.id,
                revision: d.rev,
                source: "operator",
                text: &d.text,
            })
            .collect::<Vec<_>>();
        self.inject(
            store,
            driver,
            clock,
            &steering,
            view.revision(),
            injection_id,
        )?;
        if let Ok(mut steered) = self.steered.lock() {
            steered.extend(steering.iter().map(|d| d.id.to_owned()));
        }
        Ok(())
    }
}
