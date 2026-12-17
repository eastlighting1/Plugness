//! What the Ledger knows about a task that already exists: which Blueprint and
//! contract it has and how its first run was started. A dispatcher, a worker
//! and `run --resume` start such a task from here, never from request data.
use crate::{session_store::Error, sqlite_store::Store};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

pub struct Stored {
    pub task: String,
    pub blueprint: String,
    /// The first version of the contract. Amendments reach a session as
    /// messages, so its Brief stays the one that it was started with.
    pub contract: Value,
    run: Value,
    /// The last session, which a later attempt can continue.
    pub last: Option<(plugness_types::Name, Value)>,
}
impl Stored {
    pub fn load(root: &Path, store: &mut Store, domain: &DomainId, task: &str) -> Result<Self, Error> {
        let row = store.session_task(domain, task)?;
        let contract = body(store, domain, task)?.ok_or(Error::Rejected("task_contract_missing"))?;
        let last = crate::session_step::last_session(store, root, domain, task)
            .map_err(Error::Rejected)?;
        let mut run = contract["run"].clone();
        // A delegated task runs under the options of the Main that created it,
        // except for the host, which follows from its own Class.
        let mut child = task.to_owned();
        for _ in 0..64 {
            if !run.is_null() {
                break;
            }
            let parent: Option<String> = store.connection.query_row(
                "SELECT parent_task_id FROM tasks WHERE domain=?1 AND task_id=?2",
                params![domain.as_str(), child],
                |r| r.get(0),
            )?;
            let Some(parent) = parent else { break };
            if let Some(inherited) = body(store, domain, &parent)? {
                run = inherited["run"].clone();
                if let Some(options) = run.as_object_mut() {
                    options.remove("host");
                    options.remove("host_args");
                }
            }
            child = parent;
        }
        Ok(Self {
            task: task.into(),
            blueprint: row.blueprint,
            contract,
            run,
            last,
        })
    }
    fn run(&self, key: &str) -> &Value {
        &self.run[key]
    }
    pub fn set(&self) -> Vec<String> {
        strings(self.run("set"))
    }
    pub fn golden(&self) -> Option<&str> {
        self.run("golden").as_str()
    }
    pub fn direct_ir(&self) -> Option<plugness_types::ProjectPath> {
        self.run("ir").as_str()?.parse().ok()
    }
    pub fn host_args(&self) -> Vec<std::ffi::OsString> {
        strings(self.run("host_args")).into_iter().map(Into::into).collect()
    }
    pub fn host(&self) -> Option<&str> {
        self.last
            .as_ref()
            .and_then(|(_, record)| record["host"].as_str())
            .or_else(|| self.run("host").as_str())
    }
    /// The Brief document of the contract. `HEAD` stays the commit that the
    /// first attempt resolved it to.
    pub fn brief(&self, ir: &Value) -> Result<Value, crate::brief_runtime::Error> {
        let mut contract = self.contract.clone();
        if let Some(base) = self
            .last
            .as_ref()
            .and_then(|(_, record)| record["workcell"]["base_commit"].as_str())
            .filter(|base| *base != "none")
        {
            contract["base_commit"] = json!(base);
            if contract["brief"]["values"].is_object() {
                contract["brief"]["values"]["base_commit"] = json!(base);
            }
        }
        crate::brief_runtime::from_contract(ir, &self.task, &contract)
    }
}
fn body(store: &Store, domain: &DomainId, task: &str) -> Result<Option<Value>, Error> {
    let raw: Option<String> = store
        .connection
        .query_row(
            "SELECT body FROM task_contracts WHERE domain=?1 AND task_id=?2 ORDER BY version LIMIT 1",
            params![domain.as_str(), task],
            |r| r.get(0),
        )
        .optional()?;
    raw.map(|raw| serde_json::from_str(&raw).map_err(|_| Error::Rejected("task_contract_invalid")))
        .transpose()
}
fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}
/// The contract of a task that a person starts with a Brief. It keeps the Brief
/// and the launch options, so that a later attempt runs under the same terms.
pub fn contract(
    brief: &crate::brief_runtime::RenderedBrief,
    request: &crate::config_run::Request<'_>,
) -> Value {
    let mut run = json!({"host":request.host,"set":request.set,
        "host_args":request.host_args.iter().filter_map(|a|a.to_str()).collect::<Vec<_>>()});
    if let Some(id) = request.golden {
        run["golden"] = json!(id);
    }
    if let Some(path) = request.direct_ir {
        run["ir"] = json!(path.as_str());
    }
    let mut body = json!({"goal":brief.values.get("goal"),"done_criteria":brief.values.get("done_criteria"),
        "base_commit":brief.values.get("base_commit"),
        "brief":{"from":brief.template_name(),"values":brief.values},"run":run});
    body.as_object_mut().unwrap().retain(|_, v| !v.is_null());
    body
}
/// A task that never started takes the terms of the latest `run`.
pub fn record(
    store: &mut Store,
    domain: &DomainId,
    task: &str,
    blueprint: &plugness_types::Name,
    body: &Value,
    brief: &str,
    clock: i64,
) -> Result<(), Error> {
    store.create_session_task(domain, task, blueprint, clock)?;
    let tx = store.connection.transaction()?;
    tx.execute(
        "DELETE FROM task_contracts WHERE domain=?1 AND task_id=?2 AND EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2 AND state='queued' AND attempt_count=0 AND parent_task_id IS NULL)",
        params![domain.as_str(), task],
    )?;
    tx.execute(
        "INSERT INTO task_contracts(domain,task_id,version,body,brief,created) SELECT ?1,?2,contract_version,?3,?4,?5 FROM tasks WHERE domain=?1 AND task_id=?2 AND NOT EXISTS(SELECT 1 FROM task_contracts WHERE domain=?1 AND task_id=?2)",
        params![domain.as_str(), task, body.to_string(), brief, clock],
    )?;
    tx.commit()?;
    Ok(())
}
/// A worker process of the dispatcher. The claim arrives on stdin: the owner
/// name is the authority over the claimed task and must not show in argv.
pub fn worker(input: &[u8]) -> crate::config_plan::Output {
    let failure = |code: u8, reason: &str| crate::config_plan::Output {
        exit_code: code,
        data: json!({"reason":reason,"model_started":false}),
        diagnostics: vec![],
        text: reason.into(),
    };
    let Ok(request) = plugness_ir::document::parse_unique_json(input) else {
        return failure(2, "worker_input_invalid");
    };
    let text = |key: &str| request[key].as_str().unwrap_or_default();
    let root = std::path::PathBuf::from(text("root"));
    let Ok(domain) = text("domain").parse::<DomainId>() else {
        return failure(2, "worker_input_invalid");
    };
    let loaded = Store::open(&root, &domain, Default::default())
        .map_err(Error::from)
        .and_then(|mut store| Stored::load(&root, &mut store, &domain, text("task")));
    let stored = match loaded {
        Ok(stored) => stored,
        Err(_) => return failure(5, "worker_task_unavailable"),
    };
    execute(
        &root,
        &domain,
        &stored,
        request["host"].as_str(),
        None,
        crate::config_run::Work::Claimed { task: &stored.task, owner: text("owner") },
    )
    .unwrap_or_else(|reason| failure(4, reason))
}
/// Runs a stored task in this process through the ordinary measured launch.
pub fn execute(
    root: &Path,
    domain: &DomainId,
    stored: &Stored,
    host: Option<&str>,
    timeout: Option<Duration>,
    work: crate::config_run::Work<'_>,
) -> Result<crate::config_plan::Output, &'static str> {
    let executable = std::env::current_exe().map_err(|_| "installation_unavailable")?;
    let bundle = executable.parent().ok_or("installation_unavailable")?;
    let cwd = std::env::current_dir().map_err(|_| "working_directory_unavailable")?;
    let path = std::env::var_os("PATH");
    let directories =
        crate::frontend_paths::directories(&cwd, &[bundle.to_owned()], path.as_deref())
            .map_err(|_| "frontend_search_path_invalid")?;
    let (set, direct_ir, host_args) = (stored.set(), stored.direct_ir(), stored.host_args());
    let host = host
        .or_else(|| stored.host())
        .or_else(|| {
            crate::host_select::for_run(&crate::host_select::Source {
                root,
                bundle,
                directories: &directories,
                domain: domain.as_str(),
                blueprint: Some(&stored.blueprint),
                set: &set,
                direct_ir: direct_ir.as_ref(),
                golden: stored.golden(),
            })
        })
        .unwrap_or("claude");
    Ok(crate::config_launcher::run(
        crate::config_run::Request {
            direct_ir: direct_ir.as_ref(),
            project_root: root,
            bundle_root: bundle,
            search_directories: &directories,
            host,
            domain: domain.as_str(),
            blueprint: Some(&stored.blueprint),
            brief_file: None,
            golden: stored.golden(),
            set: &set,
            timeout: timeout.unwrap_or(Duration::from_secs(86400)),
            host_args: &host_args,
            core_version: env!("CARGO_PKG_VERSION"),
            work: Some(work),
        },
        &mut crate::config_launcher::Native,
    ))
}
