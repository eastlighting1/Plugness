//! Shared authenticated JSON operation boundary used by IPC, MCP and bindings.
use crate::{
    ipc_connection::MessageService,
    ipc_handshake::{self, Action},
    ipc_hello::Gate,
    sqlite_store::Store,
};
use plugness_ir::{
    ipc_wire::{Message, RpcError},
    trail_mask::Secret,
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{ffi::OsString, path::Path};
#[path = "service_agent.rs"]
mod agent;
#[path = "service_conformance.rs"]
mod conformance;
#[path = "service_events.rs"]
pub(crate) mod events;
#[path = "service_knowledge_watch.rs"]
mod knowledge_watch;
#[path = "service_ledger.rs"]
mod ledger;
#[path = "service_reader.rs"]
mod reader;
#[path = "service_session.rs"]
mod sessions;
pub fn protocol(code: i64, reason: &str) -> RpcError {
    RpcError {
        code,
        message: reason.into(),
        data: Some(json!({"reason":reason})),
    }
}
pub fn ok(data: Value) -> Value {
    json!({"schema":1,"status":"ok","data":data,"diagnostics":[]})
}
pub fn failure(reason: &str) -> Value {
    json!({"schema":1,"status":"error","data":{"reason":reason},"diagnostics":[]})
}
pub struct Service<'a> {
    pub root: &'a Path,
    pub store: &'a mut Store,
    pub domain: &'a DomainId,
    pub clock: i64,
    pub secrets: &'a [Secret],
}
impl MessageService for Service<'_> {
    fn set_clock(&mut self, clock: i64) {
        self.clock = clock;
    }
    fn clock(&self) -> i64 {
        self.clock
    }
    fn poll_events(&mut self, gate: &Gate<'_>) -> Result<Vec<Message>, RpcError> {
        self.events(gate)
    }
    fn receive(&mut self, gate: &mut Gate<'_>, message: Message) -> Action {
        let message = match ipc_handshake::receive(gate, message) {
            Action::Dispatch(m) => m,
            other => return other,
        };
        let (id, method, params) = match message {
            Message::Request { id, method, params } => (Some(id), method, params),
            Message::Notification { method, params } => (None, method, params),
            _ => unreachable!(),
        };
        let result = self.call(gate, &method, params.as_ref().unwrap_or(&json!({})));
        if result.as_ref().is_err_and(|e| e.code == -32012) {
            gate.close();
        }
        match id {
            Some(id) => Action::Reply {
                message: Message::Response { id, result },
                close: gate.is_closed(),
            },
            None => Action::Silent {
                close: gate.is_closed(),
            },
        }
    }
}
impl Service<'_> {
    pub fn call(
        &mut self,
        gate: &Gate<'_>,
        method: &str,
        params: &Value,
    ) -> Result<Value, RpcError> {
        if !params.is_object() {
            return Err(protocol(-32602, "invalid_params"));
        }
        let mut normalized = params.clone();
        if let Some(d) = normalized.as_object_mut().unwrap().remove("domain") {
            if d.as_str() != Some(self.domain.as_str()) {
                return Ok(failure("domain_mismatch"));
            }
        }
        if let Some(r) = normalized.as_object_mut().unwrap().remove("root") {
            let r = r
                .as_str()
                .ok_or_else(|| protocol(-32602, "invalid_params"))?;
            if std::path::Path::new(r).canonicalize().ok() != self.root.canonicalize().ok() {
                return Ok(failure("root_mismatch"));
            }
        }
        let params = &normalized;
        if gate.is_agent() {
            let identity = gate
                .agent_identity()
                .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
            if identity.domain != self.domain.as_str() {
                return Err(protocol(-32012, "ipc_unauthorized"));
            }
            if !agent_method(method) {
                self.forbidden(&identity, method)?;
                return Err(protocol(-32013, "ipc_forbidden"));
            }
            if method == "hook.decide" {
                let mut p = params.clone();
                if p.get("session")
                    .is_some_and(|s| s != identity.session.as_str())
                {
                    return Ok(failure("session_mismatch"));
                }
                p["session"] = json!(identity.session);
                return self.hook(&p);
            }
            return self.agent_call(&identity, method, params);
        }
        if matches!(
            method,
            "conformance.call" | "conformance.bless" | "conformance.normalize"
        ) {
            return self.conformance(gate, method, params);
        }
        if matches!(method, "approval.list" | "approval.decide" | "serve.start") {
            let mut old = crate::ipc_approval::Service {
                store: self.store,
                domain: self.domain,
                clock: self.clock,
                secrets: self.secrets,
            };
            return match method {
                "approval.list" => old.list(gate, Some(params)),
                "approval.decide" => old.decide(gate, Some(params)),
                _ => old.serve_start(gate, Some(params)),
            };
        }
        if matches!(method, "events.subscribe" | "events.unsubscribe") {
            return self.event_call(gate, method, params);
        }
        let operator = gate
            .operator()
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        if method == "session.result" {
            return self.wait_session_result(gate, params);
        }
        if matches!(
            method,
            "live.get" | "live.set" | "live.history" | "control.send"
        ) {
            return crate::live_runtime::Service {
                root: self.root,
                store: self.store,
                domain: self.domain,
                clock: self.clock,
                secrets: self.secrets,
            }
            .dispatch(&operator, method, params)
            .map(ok)
            .or_else(|e| {
                if e.0 == "invalid_params" {
                    Err(protocol(-32602, e.0))
                } else {
                    Ok(failure(e.0))
                }
            });
        }
        if method == "library.backend.admit" {
            return operator
                .run(|| crate::library_backend::admit(self.root, gate.callback_owner(), params))
                .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        }
        if method.starts_with("library.callback.") {
            return operator
                .run(|| {
                    crate::callback_registry::dispatch(
                        self.root,
                        gate.callback_owner(),
                        method,
                        params,
                    )
                })
                .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        }
        operator
            .run(|| self.operator_call(method, params))
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?
    }
    fn forbidden(
        &mut self,
        id: &crate::agent_auth::Identity,
        method: &str,
    ) -> Result<(), RpcError> {
        let event = plugness_ir::trail_record::Event {
            kind: "decision".into(),
            time: self.clock,
            session: Some(id.session.clone()),
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: json!({"decision":"deny","reason":"operator_op_from_agent","method":method}),
        };
        self.store
            .append_event_with_secrets(
                self.domain,
                event,
                self.secrets,
                crate::trail_store::PayloadStorage::Full,
            )
            .map_err(|_| protocol(-32603, "trail_write_failed"))?;
        Ok(())
    }
    pub fn operator_call(&mut self, method: &str, params: &Value) -> Result<Value, RpcError> {
        if method == "session.run" {
            return self.run_session(params);
        }
        if method == "session.resume" {
            return self.resume_session(params);
        }
        if let Some(result) =
            crate::service_config_extra::call(self.root, self.store, self.domain, method, params)
        {
            return result;
        }
        let mut bound = params.clone();
        if matches!(method, "trail.query" | "trail.verify") {
            bound["domain"] = json!(self.domain.as_str());
        }
        if let Some(args) = configuration_args(method, &bound)? {
            let mut argv = vec![
                OsString::from("--json"),
                OsString::from("--root"),
                self.root.as_os_str().to_owned(),
            ];
            argv.extend(args.into_iter().map(OsString::from));
            let out = crate::cli_operation::run(argv);
            return serde_json::from_str(&out.stdout)
                .map_err(|_| protocol(-32603, "operation_output_invalid"));
        }
        match method {
            "task.delegate"
            | "task.collect"
            | "task.accept"
            | "task.request_changes"
            | "task.cancel" => crate::multiagent::operator_call(
                self.root,
                self.store,
                self.domain,
                method,
                params,
                self.clock,
            )
            .map(ok)
            .or_else(|e| match e {
                crate::session_store::Error::InvalidInput => {
                    Err(protocol(-32602, "invalid_params"))
                }
                crate::session_store::Error::Rejected(r) => Ok(failure(r)),
                crate::session_store::Error::NotFound => Ok(failure("not_found")),
                _ => Err(protocol(-32603, "store_failed")),
            }),
            "knowledge.build" => self.knowledge_build(params),
            "knowledge.search" => self.knowledge_operator(params),
            "watch.metrics" => self.watch_metrics(params),
            "ir.query" => self.ir_query(params),
            "reader.query" => self.reader_operator(params),
            "hook.decide" => self.hook(params),
            "ext.test" => {
                strict(params, &["name"], &["name"])?;
                Ok(
                    crate::development_ops::extension_test(self.root, text(params, "name")?)
                        .map(ok)
                        .unwrap_or_else(failure),
                )
            }
            "backend.test" => {
                strict(params, &["name", "interface"], &["name"])?;
                Ok(crate::backend_suite::run(
                    self.root,
                    text(params, "name")?,
                    params["interface"].as_str(),
                )
                .map(ok)
                .unwrap_or_else(failure))
            }
            "cache.purge" => self.purge(params),
            "ledger.show" | "ledger.list" => self.ledger(method, params),
            "session.result" => self.session_result(params),
            _ => Err(protocol(-32601, "method_not_found")),
        }
    }
    fn agent_call(
        &mut self,
        id: &crate::agent_auth::Identity,
        method: &str,
        params: &Value,
    ) -> Result<Value, RpcError> {
        self.dispatch_agent(id, method, params)
    }
}
pub fn agent_method(method: &str) -> bool {
    matches!(
        method,
        "context.directive"
            | "reader.query"
            | "ledger.list"
            | "ledger.show"
            | "task.delegate"
            | "task.collect"
            | "task.accept"
            | "task.request_changes"
            | "task.cancel"
            | "task.report_done"
            | "hub.send"
            | "note.append"
            | "knowledge.search"
            | "connector.call"
            | "hook.decide"
    )
}
pub fn text<'a>(p: &'a Value, key: &str) -> Result<&'a str, RpcError> {
    p[key]
        .as_str()
        .ok_or_else(|| protocol(-32602, "invalid_params"))
}
pub fn strict(p: &Value, allowed: &[&str], required: &[&str]) -> Result<(), RpcError> {
    let p = p
        .as_object()
        .ok_or_else(|| protocol(-32602, "invalid_params"))?;
    if p.keys().any(|k| !allowed.contains(&k.as_str()))
        || required.iter().any(|k| !p.contains_key(*k))
    {
        Err(protocol(-32602, "invalid_params"))
    } else {
        Ok(())
    }
}
fn configuration_args(method: &str, p: &Value) -> Result<Option<Vec<String>>, RpcError> {
    let (cmd, keys, required): (&[&str], &[&str], &[&str]) = match method {
        "config.validate" => (
            &["validate"],
            &["frontend", "ir_path", "reproduce", "blueprint", "set"],
            &[],
        ),
        "config.plan" => (&["plan"], &["host", "blueprint", "set"], &["host"]),
        "config.apply" => (
            &["apply"],
            &["host", "blueprint", "confirmed", "dry_run"],
            &["host", "confirmed"],
        ),
        "config.drift" => (&["drift"], &["host"], &[]),
        "config.freeze" => (&["freeze"], &["out"], &[]),
        "config.convert" => (&["convert"], &["to", "out"], &["to", "out"]),
        "config.explain" => (&["explain"], &["code"], &["code"]),
        "config.diff" => (&["diff"], &["a", "b"], &["a", "b"]),
        "golden.verify" => (&["golden", "verify"], &["golden_id"], &["golden_id"]),
        "doctor.run" => (&["doctor"], &["host", "probe", "require"], &[]),
        "trail.verify" => (&["trail", "verify"], &["domain", "head_hash"], &[]),
        "trail.query" => (
            &["trail", "query"],
            &["domain", "type", "session", "task", "from_seq", "limit"],
            &["domain"],
        ),
        "session.run" => (
            &["run"],
            &["blueprint", "brief", "host", "golden", "set", "timeout"],
            &["blueprint", "brief"],
        ),
        "pack.lock" => (&["pack", "lock"], &["check"], &[]),
        _ => return Ok(None),
    };
    strict(p, keys, required)?;
    let mut args = cmd.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for key in keys {
        let Some(value) = p.get(*key) else { continue };
        let positional = matches!(
            (method, *key),
            ("config.explain", "code")
                | ("config.diff", "a" | "b")
                | ("golden.verify", "golden_id")
                | ("session.run", "blueprint")
        );
        if positional {
            args.push(text(p, key)?.into());
            continue;
        }
        let flag = format!(
            "--{}",
            match *key {
                "head_hash" => "head".into(),
                "ir_path" => "ir".into(),
                "confirmed" => "yes".into(),
                _ => key.replace('_', "-"),
            }
        );
        if matches!(
            *key,
            "reproduce" | "confirmed" | "dry_run" | "probe" | "check"
        ) {
            match value.as_bool() {
                Some(true) => args.push(flag),
                Some(false) => (),
                None => return Err(protocol(-32602, "invalid_params")),
            };
        } else if *key == "set" {
            for item in value
                .as_array()
                .ok_or_else(|| protocol(-32602, "invalid_params"))?
            {
                args.push(flag.clone());
                args.push(
                    item.as_str()
                        .ok_or_else(|| protocol(-32602, "invalid_params"))?
                        .into(),
                );
            }
        } else {
            args.push(flag);
            args.push(match value {
                Value::String(s) => s.clone(),
                Value::Number(n) if n.as_u64().is_some() => n.to_string(),
                _ => return Err(protocol(-32602, "invalid_params")),
            });
        }
    }
    Ok(Some(args))
}

/// Direct library/CLI invocation is an OS-user operator boundary, never agent input.
/// Uses the same dispatcher and real short-lived authority as the IPC path.
pub fn local_call(
    root: &Path,
    domain: &DomainId,
    method: &str,
    params: &Value,
    clock: i64,
) -> Result<Value, RpcError> {
    // Explicit immutable configuration needs no Ledger. This OS-user operator
    // entry never grants an agent/session read capability.
    if method=="reader.query" {
        let mut query=params.as_object().cloned().ok_or_else(||protocol(-32602,"invalid_params"))?;
        if let Some(value)=query.remove("domain"){if value.as_str()!=Some(domain.as_str()){return Ok(failure("domain_mismatch"))}}
        if let Some(value)=query.remove("root"){
            let requested=value.as_str().ok_or_else(||protocol(-32602,"invalid_params"))?;
            if Path::new(requested).canonicalize().ok()!=root.canonicalize().ok(){return Ok(failure("root_mismatch"))}
        }
        let query=plugness_ir::reader::normalize_request(&Value::Object(query)).map_err(|_|protocol(-32602,"invalid_params"))?;
        if query["snapshot"].as_str().is_some_and(|s|s!="latest") && query.get("attempt_id").is_none() && query["operation"]!="run_config" {
            return reader::configuration_query(root,&query,&[]);
        }
    }
    let authority = crate::operator_auth::Authority::generate()
        .map_err(|_| protocol(-32603, "authority_unavailable"))?;
    let gate = Gate::local(&authority);
    let mut store = Store::open(root, domain, Default::default())
        .map_err(|_| protocol(-32603, "store_unavailable"))?;
    let mut service = Service {
        root,
        store: &mut store,
        domain,
        clock,
        secrets: &[],
    };

    service.call(&gate, method, params)
}
use std::sync::atomic::{AtomicBool, Ordering};
/// Run the physical local daemon. An explicit external PLUGNESS_HOME is preferred;
/// the canonical default is the core-private state/run directory excluded from Workcells.
pub fn serve_foreground(root: &Path, domain: &DomainId, stop: &AtomicBool) -> Result<(), RpcError> {
    serve_foreground_with_start(root, domain, stop, |_, _| {})
}
pub fn serve_foreground_with_start(
    root: &Path,
    domain: &DomainId,
    stop: &AtomicBool,
    on_start: impl FnOnce(&str, u32),
) -> Result<(), RpcError> {
    serve_loop(root, domain, stop, on_start, None)
}
/// Immutable scheduler identity. Live values are re-read at recovery and each P3 tick.
/// Replaces the former unbound `Scheduler.operations: &Value` API: callers must
/// bind the selected Operations resource from the applied snapshot once.
pub struct OperationsPin {
    root: std::path::PathBuf,
    snapshot: plugness_types::Sha256,
    name: plugness_types::Name,
    domain: DomainId,
}
impl OperationsPin {
    pub fn bind(root: &Path, domain: &DomainId, name: plugness_types::Name) -> Result<Self, RpcError> {
        let snapshot = crate::active_reference::read(root)
            .map_err(|_| protocol(-32603, "snapshot_invalid"))?
            .ok_or_else(|| protocol(-32603, "snapshot_absent"))?;
        let root = plugness_platform::DirectoryBinding::open(root).map_err(|_| protocol(-32603, "project_invalid"))?.path().to_path_buf();
        let pin = Self { root: root.clone(), snapshot, name, domain: domain.clone() };
        pin.effective(&root, domain)?;
        Ok(pin)
    }
    pub fn effective(&self, root: &Path, domain: &DomainId) -> Result<Value, RpcError> {
        use crate::backend::Adapter;
        let binding = plugness_platform::DirectoryBinding::open(root).map_err(|_| protocol(-32603, "project_invalid"))?;
        if domain != &self.domain || binding.path() != self.root {
            return Err(protocol(-32603, "scheduler_identity_mismatch"));
        }
        let ir = crate::snapshot_store::load_artifacts(root, &self.snapshot)
            .map_err(|_| protocol(-32603, "snapshot_invalid"))?;
        let rows = ir["resources"].as_array().ok_or_else(|| protocol(-32603, "snapshot_invalid"))?;
        if !rows.iter().filter(|r| r["kind"] == "Project").any(|r| r["spec"]["domains"].as_array().is_some_and(|domains| domains.iter().any(|d| d["id"] == domain.as_str()))) {
            return Err(protocol(-32603, "domain_missing"));
        }
        let resources = rows.iter().map(|r| Ok(plugness_ir::live_binding::Resource {
            kind: r["kind"].as_str().ok_or_else(|| protocol(-32603, "snapshot_invalid"))?,
            name: r["name"].as_str().ok_or_else(|| protocol(-32603, "snapshot_invalid"))?, spec: &r["spec"],
        })).collect::<Result<Vec<_>, RpcError>>()?;
        let catalog = plugness_ir::live_binding::Catalog::compile(&resources)
            .map_err(|_| protocol(-32603, "snapshot_invalid"))?;
        let resource = rows.iter().find(|r| r["kind"] == "Operations" && r["name"] == self.name.as_str())
            .ok_or_else(|| protocol(-32603, "operations_missing"))?;
        let mut backend = crate::backend_live::Files::open(root).map_err(|_| protocol(-32603, "live_unreadable"))?;
        let document = backend.call(domain, "read", &serde_json::json!({"scope":"domain","id":domain.as_str()}),
            std::time::Instant::now() + std::time::Duration::from_secs(2))
            .map_err(|_| protocol(-32603, "live_unreadable"))?;
        let prefix = format!("Operations/{}:", self.name.as_str());
        let values: std::collections::BTreeMap<String, Value> = serde_json::from_value(document["values"].clone()).map_err(|_| protocol(-32603, "live_invalid"))?;
        // Domain controls and other consumers' resources are not Operations
        // proposals. Validate this pin's complete set together against its schema.
        let values = values.into_iter().filter(|(key, _)| key.starts_with(&prefix)).collect();
        let effective = catalog.effective_values(&values, &Default::default()).map_err(|_| protocol(-32603, "live_invalid"))?;
        let selected = effective.iter().filter_map(|(key, value)| key.strip_prefix(&prefix).map(|key| (key.to_owned(), value.value.clone()))).collect();
        plugness_ir::schema::resource_schema("Operations").unwrap().apply_live_values(&resource["spec"], &selected)
            .map_err(|_| protocol(-32603, "live_invalid"))
    }
}
pub struct Scheduler<'a> {
    pub hosts: &'a mut dyn crate::multiagent::runtime::Hosts,
    pub budget_open: &'a mut dyn FnMut() -> bool,
    pub operations: &'a OperationsPin,
}
/// Scheduler inputs are admitted core-owned providers, never IPC request JSON.
pub fn serve_foreground_with_hosts(
    root: &Path,
    domain: &DomainId,
    stop: &AtomicBool,
    on_start: impl FnOnce(&str, u32),
    scheduler: Scheduler<'_>,
) -> Result<(), RpcError> {
    serve_loop(root, domain, stop, on_start, Some(scheduler))
}
fn serve_loop(
    root: &Path,
    domain: &DomainId,
    stop: &AtomicBool,
    on_start: impl FnOnce(&str, u32),
    mut scheduler: Option<Scheduler<'_>>,
) -> Result<(), RpcError> {
    let home = match std::env::var_os("PLUGNESS_HOME") {
        Some(p) => {
            let p = std::path::PathBuf::from(p);
            if p.exists() {
                crate::operator_home::Home::open(&p, root, &[])
            } else {
                crate::operator_home::Home::create(&p, root, &[])
            }
        }
        None => crate::operator_home::Home::project_default(root),
    }
    .map_err(|_| protocol(-32603, "operator_home_unavailable"))?;
    let mut server = crate::ipc_daemon::Server::bind(home)
        .map_err(|_| protocol(-32603, "daemon_bind_failed"))?;
    server.set_agents(std::sync::Arc::new(
        crate::agent_auth::Registry::for_project(root, domain),
    ));
    let mut dispatch_store = Store::open(root, domain, Default::default())
        .map_err(|_| protocol(-32603, "store_unavailable"))?;
    // RT-REC-05: no readiness callback, accepted operation or claim may run
    // until all six recovery stages have completed successfully.
    struct RecoveryOwner<'a>(&'a mut dyn crate::multiagent::runtime::Hosts, &'a Path);
    impl crate::startup_recovery::Pending for RecoveryOwner<'_> {
        fn lost_host(
            &mut self,
            s: &mut Store,
            d: &DomainId,
            t: &str,
            c: i64,
            max_attempts:u64,
        ) -> Result<(), crate::session_store::Error> {
            self.0.recover_pending(self.1, s, d, t, c, "lost_host",max_attempts)
        }
        fn check(
            &mut self,
            s: &mut Store,
            d: &DomainId,
            t: &str,
            c: i64,
        ) -> Result<(), crate::session_store::Error> {
            self.0.recover_pending(self.1, s, d, t, c, "check",3)
        }
        fn reconcile(
            &mut self,
            s: &mut Store,
            d: &DomainId,
            t: &str,
            c: i64,
        ) -> Result<(), crate::session_store::Error> {
            self.0.recover_pending(self.1, s, d, t, c, "reconcile",3)
        }
    }
    let recovery_clock = crate::ipc_runtime::unix_millis()
        .map_err(|_| protocol(-32603, "PLG-9065 recovery_clock_unavailable"))?;
    let recovered = if let Some(s) = scheduler.as_mut() {
        let operations = s.operations.effective(root, domain)?;
        let max_attempts = operations["scale"]["retries"]["max"]
            .as_u64()
            .unwrap_or(3);
        crate::startup_recovery::run(
            root,
            &mut dispatch_store,
            domain,
            recovery_clock,
            max_attempts,
            &mut RecoveryOwner(s.hosts, root),
        )
    } else {
        crate::startup_recovery::run(
            root,
            &mut dispatch_store,
            domain,
            recovery_clock,
            3,
            &mut crate::startup_default::Owner { root },
        )
    };
    recovered.map_err(|_| protocol(-32603, "PLG-9065 startup_recovery_failed"))?;
    on_start(server.endpoint_name(), std::process::id());
    let coordinator = crate::multiagent::runtime::Coordinator {
        worker: format!("daemon-{}", std::process::id()),
    };
    let mut next_tick = std::time::Instant::now();
    let mut blocked_recorded = false;
    let internal_stop = AtomicBool::new(false);
    let mut failure = None;
    std::thread::scope(|scope| {
        // Observation/export has its own connection and worker. A slow OTLP
        // endpoint cannot occupy the admission/decision loop.
        let watch_stop = &internal_stop;
        scope.spawn(move || {
            let Ok(mut store) = Store::open(root, domain, Default::default()) else {
                return;
            };
            let mut next = std::time::Instant::now();
            while !stop.load(Ordering::Acquire) && !watch_stop.load(Ordering::Acquire) {
                if std::time::Instant::now() >= next {
                    if let Ok(now) = crate::ipc_runtime::unix_millis() {
                        let _ = crate::watch_runtime::tick(root, &mut store, domain, now);
                    }
                    next = std::time::Instant::now() + std::time::Duration::from_secs(1);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
        let mut workers: Vec<std::thread::ScopedJoinHandle<'_, ()>> = Vec::new();
        while !stop.load(Ordering::Acquire) {
            if std::time::Instant::now() >= next_tick {
                next_tick = std::time::Instant::now() + std::time::Duration::from_secs(1);
                if let Ok(clock) = crate::ipc_runtime::unix_millis() {
                    if dispatch_store.expire_approvals(domain, clock, 100).is_err()
                        || crate::reconcile_sweep::sweep(&mut dispatch_store, domain, clock)
                            .is_err()
                    {
                        failure = Some(protocol(-32603, "approval_recovery_failed"));
                        break;
                    }
                    if let Some(s) = scheduler.as_mut() {
                        let operations = match s.operations.effective(root, domain) {
                            Ok(value) => value,
                            Err(error) => { failure = Some(error); break; }
                        };
                        if coordinator
                            .tick(
                                &mut dispatch_store,
                                domain,
                                &operations,
                                clock,
                                (s.budget_open)(),
                                s.hosts,
                            )
                            .is_err()
                        {
                            failure = Some(protocol(-32603, "scheduler_failed"));
                            break;
                        }
                    } else if !blocked_recorded {
                        let queued: u64 = dispatch_store
                            .connection
                            .query_row(
                                "SELECT COUNT(*) FROM tasks WHERE domain=?1 AND state='queued'",
                                [domain.as_str()],
                                |r| r.get(0),
                            )
                            .unwrap_or(0);
                        if queued > 0 {
                            let event = plugness_ir::trail_record::Event {
                                kind: "delegation".into(),
                                time: clock,
                                session: None,
                                task: None,
                                attempt: None,
                                actor: "plugness".into(),
                                live_revision: 0,
                                payload: json!({"step":"dispatch_blocked","reason":"trusted_host_measurement_required"}),
                            };
                            blocked_recorded =
                                dispatch_store.append_masked_event(domain, &event).is_ok();
                        }
                    }
                }
            }
            let mut i = 0;
            while i < workers.len() {
                if workers[i].is_finished() {
                    let h: std::thread::ScopedJoinHandle<'_, ()> = workers.swap_remove(i);
                    let _ = h.join();
                } else {
                    i += 1;
                }
            }
            if workers.len() >= crate::ipc_daemon::MAX_SESSIONS {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            }
            let mut session = match server.accept(std::time::Duration::from_millis(100)) {
                Ok(s) => s,
                Err(crate::ipc_daemon::Error::Transport(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) =>
                {
                    continue;
                }
                Err(_) => {
                    failure = Some(protocol(-32603, "daemon_accept_failed"));
                    break;
                }
            };
            let internal_stop = &internal_stop;
            workers.push(scope.spawn(move || {
                let Ok(mut store) = Store::open(root, domain, Default::default()) else {
                    return;
                };
                let mut service = Service {
                    root,
                    domain,
                    store: &mut store,
                    clock: 0,
                    secrets: &[],
                };
                while !stop.load(Ordering::Acquire) && !internal_stop.load(Ordering::Acquire) {
                    match session.poll_with_clock(
                        &mut service,
                        std::time::Duration::from_secs(5),
                        || crate::ipc_runtime::unix_millis().ok(),
                    ) {
                        Ok(
                            crate::ipc_daemon::Activity::Progress
                            | crate::ipc_daemon::Activity::Idle,
                        ) => (),
                        _ => break,
                    }
                }
            }));
        }
        internal_stop.store(true, Ordering::Release);
        if server.shutdown().is_err() {
            failure = Some(protocol(-32603, "daemon_shutdown_failed"));
        }
        for h in workers {
            if h.join().is_err() {
                failure = Some(protocol(-32603, "daemon_worker_failed"));
            }
        }
    });
    match failure {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

impl Service<'_> {
    fn hook(&mut self, p: &Value) -> Result<Value, RpcError> {
        strict(
            p,
            &["host", "event", "payload", "session"],
            &["host", "event", "payload", "session"],
        )?;
        if text(p, "host")? != "claude" {
            return Ok(failure("trusted_host_measurement_required"));
        }
        let session: plugness_types::Name = text(p, "session")?
            .parse()
            .map_err(|_| protocol(-32602, "invalid_params"))?;
        let bytes =
            serde_json::to_vec(&p["payload"]).map_err(|_| protocol(-32602, "invalid_params"))?;
        let (reply, receipt) = crate::claude_hook_binding::handle_recorded(
            self.root,
            self.domain,
            &session,
            text(p, "event")?,
            &bytes,
            self.clock,
        );
        let Some(receipt) = receipt else {
            return Ok(
                json!({"schema":1,"status":"error","data":{"reason":"hook_admission_failed","host_reply":reply.value,"host_exit_code":reply.exit_code},"diagnostics":[]}),
            );
        };
        Ok(ok(
            json!({"decision":receipt.decision.as_str(),"reason":receipt.reason,"rule_id":receipt.rule_id,"snapshot_id":receipt.snapshot_id,"live_revision":receipt.live_revision,"trail_seq":receipt.seq,"directives":[],"shield":null}),
        ))
    }
}
#[cfg(test)]
#[path = "service_api_tests.rs"]
mod tests;
