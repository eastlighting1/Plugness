//! Runs claimed tasks for `serve` and for a Main that has no daemon: one child
//! process per task. The child measures its own host and renews the lease it
//! was claimed with. Ending the child ends its whole process tree.
use crate::{
    multiagent::runtime::{Coordinator, Hosts},
    session_store::{Error, Task},
    sqlite_store::Store,
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

struct Worker {
    child: plugness_platform::ContainedChild,
    report: Arc<Mutex<Vec<u8>>>,
    reader: std::thread::JoinHandle<()>,
}
pub struct Pool {
    root: PathBuf,
    domain: DomainId,
    executable: PathBuf,
    owner: String,
    host: Option<String>,
    /// The Blueprints that run on the host of the session they belong to.
    alike: Option<(std::collections::BTreeSet<String>, String)>,
    retries: u64,
    backoff: Backoff,
    seats: crate::multiagent::runtime::Seats,
    /// Time and result of the last Scaler evaluation.
    evaluated: Option<(i64, u64)>,
    workers: BTreeMap<String, Worker>,
    /// Children that never started, so that nothing is left to stop.
    absent: std::collections::BTreeSet<String>,
}
#[derive(Clone, Copy)]
pub struct Backoff {
    pub base_ms: u64,
    pub cap_ms: u64,
    pub jitter_permille: u64,
}
impl Backoff {
    pub fn of(operations: &Value) -> Self {
        let retries = &operations["scale"]["retries"];
        let duration = |key: &str, default: u64| {
            retries[key]
                .as_str()
                .and_then(|v| v.parse::<plugness_types::Duration>().ok())
                .map_or(default, |d| d.as_millis())
        };
        Self {
            base_ms: duration("backoff_base", 5_000),
            cap_ms: duration("backoff_cap", 300_000),
            jitter_permille: retries["jitter_permille"].as_u64().unwrap_or(100),
        }
    }
    pub fn after(&self, task: &str, attempts: u64, clock: i64) -> Result<i64, Error> {
        let delay = crate::multiagent::retry_delay(
            task,
            attempts.max(1).try_into().unwrap_or(u32::MAX),
            self.base_ms,
            self.cap_ms,
            self.jitter_permille,
        )?;
        i64::try_from(delay)
            .ok()
            .and_then(|delay| clock.checked_add(delay))
            .ok_or(Error::InvalidInput)
    }
}
/// The name a dispatcher claims with. Only the holder of this name can run the
/// claimed task, so it carries a random part.
pub fn owner(kind: &str) -> Result<String, &'static str> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| "random_unavailable")?;
    let nonce = random.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let pid = std::process::id();
    let mark = plugness_platform::process_identity::capture(pid)
        .ok()
        .flatten()
        .map(|seen| birth_mark(&seen.birth))
        .ok_or("process_identity_unavailable")?;
    Ok(format!("{kind}-{pid}-{mark}-{nonce}"))
}
fn birth_mark(birth: &str) -> String {
    plugness_ir::canonical::sha256_hex(birth.as_bytes())[..12].into()
}
/// Whether the dispatcher that claimed under this name has ended. Names of
/// another form are never presumed dead; their lease expires instead.
fn dispatcher_gone(owner: &str) -> bool {
    let mut parts = owner.split('-');
    let (Some("daemon" | "main"), Some(Ok(pid)), Some(mark), Some(_), None) = (
        parts.next(),
        parts.next().map(str::parse::<u32>),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return false;
    };
    match plugness_platform::process_identity::capture(pid) {
        Ok(None) => true,
        Ok(Some(seen)) => birth_mark(&seen.birth) != mark,
        Err(_) => false,
    }
}
fn drain(mut source: std::fs::File, keep: Arc<Mutex<Vec<u8>>>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        while let Ok(read) = source.read(&mut buffer) {
            if read == 0 {
                break;
            }
            if let Ok(mut kept) = keep.lock() {
                let room = (256 * 1024usize).saturating_sub(kept.len());
                kept.extend_from_slice(&buffer[..read.min(room)]);
            }
        }
    })
}
impl Pool {
    pub fn new(
        root: &Path,
        domain: &DomainId,
        owner: String,
        host: Option<String>,
    ) -> Result<Self, &'static str> {
        Ok(Self {
            root: root.to_owned(),
            domain: domain.clone(),
            executable: std::env::current_exe().map_err(|_| "installation_unavailable")?,
            owner,
            host,
            alike: None,
            retries: 3,
            backoff: Backoff::of(&Value::Null),
            seats: Default::default(),
            evaluated: None,
            workers: BTreeMap::new(),
            absent: Default::default(),
        })
    }
    pub fn owner(&self) -> &str {
        &self.owner
    }
    pub fn configure(&mut self, document: &Value, operations: &Value) {
        self.seats = crate::multiagent::runtime::Seats::of(document, &self.domain);
        self.retries = operations["scale"]["retries"]["max"].as_u64().unwrap_or(3).max(1);
        self.backoff = Backoff::of(operations);
    }
    fn host_of(&self, blueprint: &str) -> Option<&str> {
        self.host.as_deref().or_else(|| {
            let (names, host) = self.alike.as_ref()?;
            names.contains(blueprint).then_some(host.as_str())
        })
    }
    /// `--host` of a run also holds for the Agents that it starts, as far as
    /// their Class asks for the same vendor as the one of the lead.
    fn follow(&mut self, document: &Value, (lead, host): (&str, &str)) {
        let vendor = |name: &str| crate::host_select::for_blueprint(document, name);
        let names = document["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["kind"] == "Blueprint")
            .filter_map(|r| r["name"].as_str())
            .filter(|name| vendor(name) == vendor(lead))
            .map(str::to_owned)
            .collect();
        self.alike = Some((names, host.into()));
    }
    fn spawn(&self, task: &Task) -> Result<Worker, &'static str> {
        let environment: Vec<_> = plugness_platform::ContainedChild::inherited_environment()
            .into_iter()
            .filter(|(key, _)| key != "PLUGNESS_PROCESS_GROUP_TOKEN" && key != "PLUGNESS_SESSION")
            .collect();
        let cwd = std::env::current_dir().map_err(|_| "working_directory_unavailable")?;
        let mut child = plugness_platform::ContainedChild::spawn_with_args(
            &self.executable,
            &["--internal-task-worker".into()],
            &cwd,
            &environment,
        )
        .map_err(|_| "worker_start_failed")?;
        let input = json!({"root":self.root,"domain":self.domain.as_str(),"task":task.id,
            "owner":self.owner,"host":self.host_of(&task.blueprint)})
        .to_string();
        child
            .stdin
            .take()
            .ok_or("worker_start_failed")?
            .write_all(input.as_bytes())
            .map_err(|_| "worker_start_failed")?;
        let report = Arc::new(Mutex::new(Vec::new()));
        let reader = drain(child.stdout.take().ok_or("worker_start_failed")?, report.clone());
        drain(child.stderr.take().ok_or("worker_start_failed")?, Arc::default());
        Ok(Worker { child, report, reader })
    }
    /// A child that ended leaves either a finished task or one that another
    /// attempt must continue. Its host processes died with it.
    fn settle(&mut self, store: &mut Store, task: &str, report: &[u8]) -> Result<(), Error> {
        let now = crate::ipc_runtime::unix_millis().map_err(|_| Error::InvalidInput)?;
        let current = store.session_task(&self.domain, task)?;
        let report = serde_json::from_slice::<Value>(report).unwrap_or_default();
        let clock = now.max(current.updated);
        store.append_masked_event(
            &self.domain,
            &plugness_ir::trail_record::Event {
                kind: "host_event".into(),
                time: clock,
                session: None,
                task: Some(task.into()),
                attempt: None,
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"event":"worker_ended","state":current.state,
                    "reason":report["data"]["reason"],"detail":report["data"]["detail"],"driver_reason":report["data"]["driver_reason"],
                    "diagnostics":report["diagnostics"],"text":report["text"]}),
            },
        )?;
        if current.state != "checking"
            && current.lease_owner.as_deref() != Some(self.owner.as_str())
        {
            return Ok(());
        }
        let retry = self.backoff.after(task, current.attempt_count, clock)?;
        match current.state.as_str() {
            "claimed" => store.fail_session_setup(&self.domain, task, "host_start_failed", clock),
            "running" | "waiting" | "cancelling" => crate::startup_host_recovery::recover_task_after(
                &self.root,
                store,
                &self.domain,
                task,
                clock,
                self.retries,
                retry,
            ),
            "checking" => {
                let due = crate::task_turns::decision_due(store, &self.domain, task)?;
                if due {
                    return Ok(());
                }
                // The delivery is stored; only its check did not finish.
                use crate::startup_recovery::Pending;
                crate::startup_default::Owner { root: &self.root }
                    .check(store, &self.domain, task, clock)
            }
            _ => Ok(()),
        }
    }
    /// Ends every child and returns its task to the queue.
    pub fn close(&mut self, store: &mut Store) {
        // A worker whose task has ended is only removing its Workcell.
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline
            && self.workers.keys().any(|task| {
                store.session_task(&self.domain, task).is_ok_and(|t| {
                    matches!(t.state.as_str(), "done" | "failed" | "cancelled")
                })
            })
        {
            let domain = self.domain.clone();
            if self.poll(store, &domain).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        for task in self.workers.keys().cloned().collect::<Vec<_>>() {
            let claimed = store
                .session_task(&self.domain, &task)
                .is_ok_and(|t| t.state == "claimed");
            if !self.stop(&task).unwrap_or(false) {
                continue;
            }
            // Nothing failed: a task that had not begun goes back unchanged.
            let _ = if claimed {
                crate::multiagent::runtime::unclaim(store, &self.domain, &task, self.retries)
            } else {
                self.settle(store, &task, b"")
            };
        }
    }
}
impl Hosts for Pool {
    fn recover_pending(
        &mut self,
        root: &Path,
        store: &mut Store,
        domain: &DomainId,
        task: &str,
        clock: i64,
        step: &str,
        max_attempts: u64,
    ) -> Result<(), Error> {
        use crate::startup_recovery::Pending;
        let mut owner = crate::startup_default::Owner { root };
        match step {
            "lost_host" => owner.lost_host(store, domain, task, clock, max_attempts),
            "check" => owner.check(store, domain, task, clock),
            _ => owner.reconcile(store, domain, task, clock),
        }
    }
    fn poll(&mut self, store: &mut Store, _: &DomainId) -> Result<(), Error> {
        let mut ended = Vec::new();
        for (task, worker) in &mut self.workers {
            if worker
                .child
                .try_wait()
                .map_err(|_| Error::Rejected("host_poll_failed"))?
                .is_some()
            {
                ended.push(task.clone());
            }
        }
        for task in ended {
            let worker = self.workers.remove(&task).expect("listed above");
            // The child has ended; its last lines may still be on their way.
            let deadline = Instant::now() + Duration::from_secs(2);
            while !worker.reader.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            let report = worker.report.lock().map(|r| r.clone()).unwrap_or_default();
            drop(worker);
            self.settle(store, &task, &report)?;
        }
        Ok(())
    }
    fn target(&mut self, now_wanted: u64, operations: &Value, clock: i64) -> u64 {
        let interval = operations["scale"]["interval"]
            .as_str()
            .and_then(|v| v.parse::<plugness_types::Duration>().ok())
            .and_then(|d| i64::try_from(d.as_millis()).ok())
            // A Main waits for the tasks that it delegated.
            .filter(|_| self.owner.starts_with("daemon"))
            .unwrap_or(0);
        match self.evaluated {
            Some((at, target)) if clock >= at && clock - at < interval => target,
            _ => {
                self.evaluated = Some((clock, now_wanted));
                now_wanted
            }
        }
    }
    fn seats(&self) -> crate::multiagent::runtime::Seats {
        self.seats.clone()
    }
    fn abandoned(&mut self, task: &Task) -> Result<bool, Error> {
        if self.workers.contains_key(&task.id) {
            return Ok(false);
        }
        if task.state == "claimed" {
            return Ok(task.lease_owner.as_deref().is_some_and(dispatcher_gone));
        }
        crate::startup_host_recovery::owner_gone(&self.root, &self.domain, &task.id)
    }
    fn start_claimed(&mut self, store: &mut Store, _: &DomainId, task: &Task) -> Result<(), Error> {
        match self.spawn(task) {
            Ok(worker) => {
                self.absent.remove(&task.id);
                self.workers.insert(task.id.clone(), worker);
                Ok(())
            }
            Err(reason) => {
                self.absent.insert(task.id.clone());
                // The Ledger only says `host_start_failed`; the Trail says why.
                let now = crate::ipc_runtime::unix_millis().unwrap_or(task.updated);
                store.append_masked_event(
                    &self.domain,
                    &plugness_ir::trail_record::Event {
                        kind: "host_event".into(),
                        time: now.max(task.updated),
                        session: None,
                        task: Some(task.id.clone()),
                        attempt: None,
                        actor: "plugness".into(),
                        live_revision: 0,
                        payload: json!({"event":"worker_not_started","reason":reason}),
                    },
                )?;
                Err(Error::Rejected(reason))
            }
        }
    }
    fn stop(&mut self, task: &str) -> Result<bool, Error> {
        let Some(mut worker) = self.workers.remove(task) else {
            return Ok(self.absent.contains(task)
                || crate::startup_host_recovery::owner_gone(&self.root, &self.domain, task)?);
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        let _ = worker.child.kill();
        while worker.child.try_wait().ok().flatten().is_none() {
            if Instant::now() >= deadline {
                self.workers.insert(task.into(), worker);
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(worker);
        crate::startup_host_recovery::stop_task(&self.root, &self.domain, task)?;
        Ok(true)
    }
}
/// The dispatcher inside one Main run. It starts only the tasks that this Main
/// delegated; every other queued task stays for the daemon.
pub fn for_main(
    root: &Path,
    domain: &DomainId,
    document: &Value,
    task: &str,
    lead: (&str, &str),
    stop: &AtomicBool,
) -> Result<(), &'static str> {
    let mut store = Store::open(root, domain, Default::default()).map_err(|_| "ledger_unavailable")?;
    let operations = || {
        document["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["kind"] == "Operations")
            .map_or(Value::Null, |r| now(root, domain, document, r))
    };
    let owner = owner("main")?;
    let mut pool = Pool::new(root, domain, owner.clone(), None)?;
    pool.configure(document, &operations());
    pool.follow(document, lead);
    let coordinator = Coordinator {
        worker: owner,
        parent: Some(task.into()),
    };
    while !stop.load(Ordering::Acquire) {
        if let Ok(clock) = crate::ipc_runtime::unix_millis() {
            let operations = operations();
            pool.configure(document, &operations);
            pool.follow(document, lead);
            let open = budget_open(root, &mut store, domain, document, clock)
                && crate::external_sync::dispatchable(root, &store, domain);
            // A busy Ledger is retried on the next round.
            let _ = coordinator.tick(&mut store, domain, &operations, clock, open, &mut pool);
        }
        for _ in 0..5 {
            if stop.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    pool.close(&mut store);
    Ok(())
}
/// The values of a resource with the live changes that this Domain approved.
fn now(root: &Path, domain: &DomainId, document: &Value, resource: &Value) -> Value {
    let live = resource["name"]
        .as_str()
        .and_then(|name| name.parse().ok())
        .zip(resource["kind"].as_str())
        .and_then(|(name, kind)| {
            crate::service_api::effective_in(root, domain, document, kind, &name).ok()
        });
    live.unwrap_or_else(|| resource["spec"].clone())
}
/// No claim starts while a day or Domain ceiling is used up. Session and task
/// ceilings belong to the running task and are checked before its next turn.
pub fn budget_open(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    document: &Value,
    clock: i64,
) -> bool {
    let resources = || document["resources"].as_array().into_iter().flatten();
    let budgets: Vec<Value> = resources()
        .filter(|r| r["kind"] == "Budget")
        .map(|r| now(root, domain, document, r)["limits"].clone())
        .collect();
    let project = resources()
        .find(|r| r["kind"] == "Project")
        .map_or(Value::Null, |r| r["spec"]["limits"]["budget"].clone());
    let cap = |limits: &Value, key: &str| {
        limits[key]
            .as_str()
            .and_then(|v| v.parse::<plugness_types::UsdAmount>().ok())
            .and_then(|v| v.checked_micro_usd())
    };
    // A Budget without a ceiling of its own has the one of the project.
    let caps = |key: &str| {
        let all: Option<Vec<_>> = budgets
            .iter()
            .map(|limits| cap(limits, key).or_else(|| cap(&project, key)))
            .collect();
        match all {
            Some(all) if !all.is_empty() => all.into_iter().max(),
            Some(_) => cap(&project, key),
            None => None,
        }
    };
    let (day, total) = (caps("day_usd"), caps("domain_usd"));
    if day.is_none() && total.is_none() {
        return true;
    }
    match store.usage_totals_during_turn(domain, "-", "-", clock) {
        Ok(used) => {
            day.is_none_or(|cap| used.day.micro_usd < cap)
                && total.is_none_or(|cap| used.domain.micro_usd < cap)
        }
        Err(_) => false,
    }
}
