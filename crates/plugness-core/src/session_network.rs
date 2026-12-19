//! Session-owned proxy and authenticated per-request Live/Trail boundary.
use crate::{
    clock::Clock,
    egress_runtime::{Context, Policy, Proxy},
    session_preflight::Prepared,
    sqlite_store::Store,
};
use plugness_ir::{
    decision_configuration::Config,
    live_control::Controls,
    tool_exposure::{Role, Session},
    trail_record::Event,
};
use plugness_types::{DomainId, Name};
use serde_json::Value;
use std::{path::PathBuf, sync::Arc};

struct Boundary {
    root: PathBuf,
    domain: DomainId,
    session: Name,
    task: String,
    snapshot_id: String,
    config: Config,
    egress_name: String,
    egress: Value,
}
impl Context for Boundary {
    fn live(&self) -> Result<Policy, &'static str> {
        let controls = Controls::default();
        let live = crate::live_preparation::read(
            &self.root,
            &self.domain,
            &self.session,
            &crate::live_preparation::Context {
                catalog: self.config.catalog(),
                project: self.config.project(),
                blueprint: self.config.blueprint(),
                policies: self.config.policies(),
                start_controls: &controls,
            },
        )
        .map_err(|_| "live_unreadable")?;
        let mut spec = self.egress.clone();
        for key in ["allow", "allow_ip", "ports", "max_response_bytes"] {
            if let Some(value) = live
                .values
                .get(&format!("Egress/{}:spec.{key}", self.egress_name))
            {
                if value.approval_pending {
                    return Err("live_approval_pending");
                }
                spec[key] = value.value.clone();
            }
        }
        let web = live
            .values
            .get(&format!(
                "Blueprint/{}:spec.web",
                self.config.blueprint_name()
            ))
            .map_or(self.config.web(), |v| {
                v.value == "on" && !v.approval_pending
            });
        Policy::from_spec(web && !live.controls.stop, &spec, live.revision)
    }
    fn audit(&self, mut payload: Value) -> Result<(), &'static str> {
        payload["snapshot_id"] = serde_json::json!(self.snapshot_id);
        let mut store = Store::open(&self.root, &self.domain, Default::default())
            .map_err(|_| "trail_write_failed")?;
        let time = crate::clock::ProcessClock::from_environment()?.now_ms()?;
        store
            .append_masked_event(
                &self.domain,
                &Event {
                    kind: if payload["type"] == "egress_down" {
                        "host_event"
                    } else {
                        "egress"
                    }
                    .into(),
                    time,
                    session: Some(self.session.as_str().into()),
                    task: Some(self.task.clone()),
                    attempt: None,
                    actor: "plugness".into(),
                    live_revision: payload["live_revision"].as_u64().unwrap_or(0),
                    payload,
                },
            )
            .map_err(|_| "trail_write_failed")?;
        Ok(())
    }
}
pub fn start(
    prepared: &Prepared,
    session: &str,
    role: Role,
) -> Result<Option<Proxy>, &'static str> {
    start_document(
        prepared.root(),
        prepared.domain(),
        prepared.ir(),
        prepared.snapshot().as_str(),
        prepared.blueprint().as_str(),
        prepared.task_id(),
        session,
        role,
        true,
    )
}
pub(crate) fn start_record(
    root: &std::path::Path,
    domain: &DomainId,
    record: &Value,
    role: Role,
) -> Result<Option<Proxy>, &'static str> {
    let text = |key: &str| record[key].as_str().ok_or("session_invalid");
    if text("domain")? != domain.as_str() {
        return Err("domain_mismatch");
    }
    let digest = text("snapshot_id")?
        .parse()
        .map_err(|_| "snapshot_invalid")?;
    let ir =
        crate::session_snapshot::load_record(root,record,&digest)?;
    start_document(
        root,
        domain,
        &ir,
        text("snapshot_id")?,
        text("blueprint")?,
        text("task_id")?,
        text("session_id")?,
        role,
        false,
    )
}
#[allow(clippy::too_many_arguments)] // Each immutable session audit coordinate is explicit.
fn start_document(
    root: &std::path::Path,
    domain: &DomainId,
    document: &Value,
    snapshot_id: &str,
    blueprint: &str,
    task: &str,
    session: &str,
    role: Role,
    owner: bool,
) -> Result<Option<Proxy>, &'static str> {
    let Some(boundary) = boundary(root, domain, document, snapshot_id, blueprint, task, session, role)?
    else {
        return Ok(None);
    };
    let start = boundary.live()?;
    let mut proxy=Proxy::start_process(&worker_executable()?, start, boundary)?;
    proxy.bind_broker_session(root,domain.as_str(),session,snapshot_id)?;
    // A running session already registered its proxy. One Connector request gets
    // a short-lived proxy under the same Egress and Live rules.
    if !owner {
        return Ok(Some(proxy));
    }
    let pid=proxy.process_id().ok_or("proxy_identity")?;
    let identity=plugness_platform::process_identity::capture(pid).map_err(|_|"proxy_identity")?.ok_or("proxy_identity")?;
    let name:Name=session.parse().map_err(|_|"invalid_session")?;
    let relative=format!(".plugness/state/sessions/{}/egress.json",name.as_str());
    let path:plugness_types::ProjectPath=relative.parse().map_err(|_|"proxy_identity")?;
    let existing=crate::apply_backup::observe(root,&path,16384).map_err(|_|"proxy_identity")?;
    if existing.is_some() && available(root,&name){return Err("proxy_already_running");}
    let value=serde_json::json!({"schema":1,"session":session,"snapshot_id":snapshot_id,"pid":pid,"birth":identity.birth,"address":proxy.address().to_string()});
    crate::private_state::directory(root,&format!(".plugness/state/sessions/{}",name.as_str())).map_err(|_|"proxy_identity")?;
    crate::private_state::write(&root.join(path.as_str()),&serde_json::to_vec(&value).map_err(|_|"proxy_identity")?,existing.is_some()).map_err(|_|"proxy_identity")?;
    if !proxy.is_alive(){return Err("egress_down");}
    Ok(Some(proxy))
}
/// The Egress rules of a session for one URL. The proxy checks the connection
/// again; this answer lets the Fence refuse a call before it runs.
pub(crate) struct Reach {
    boundary: Arc<Boundary>,
    start: Policy,
}
impl Reach {
    pub(crate) fn open(
        prepared: &Prepared,
        session: &str,
        role: Role,
    ) -> Result<Option<Self>, &'static str> {
        let Some(boundary) = boundary(
            prepared.root(),
            prepared.domain(),
            prepared.ir(),
            prepared.snapshot().as_str(),
            prepared.blueprint().as_str(),
            prepared.task_id(),
            session,
            role,
        )?
        else {
            return Ok(None);
        };
        let start = boundary.live()?;
        Ok(Some(Self { boundary, start }))
    }
    /// For a call that names its session by the record.
    pub(crate) fn of_record(
        root: &std::path::Path,
        domain: &DomainId,
        record: &Value,
        role: Role,
    ) -> Result<Option<Self>, &'static str> {
        let text = |key: &str| record[key].as_str().ok_or("session_invalid");
        let digest = text("snapshot_id")?.parse().map_err(|_| "snapshot_invalid")?;
        let ir = crate::session_snapshot::load_record(root, record, &digest)?;
        let Some(boundary) = boundary(
            root, domain, &ir, text("snapshot_id")?, text("blueprint")?, text("task_id")?,
            text("session_id")?, role,
        )?
        else {
            return Ok(None);
        };
        let start = boundary.live()?;
        Ok(Some(Self { boundary, start }))
    }
    pub(crate) fn allows(&self, url: &str) -> Result<bool, &'static str> {
        crate::egress_runtime::allows(&self.start, &self.boundary.live()?, url)
    }
}
#[allow(clippy::too_many_arguments)] // Each immutable session audit coordinate is explicit.
fn boundary(
    root: &std::path::Path,
    domain: &DomainId,
    document: &Value,
    snapshot_id: &str,
    blueprint: &str,
    task: &str,
    session: &str,
    role: Role,
) -> Result<Option<Arc<Boundary>>, &'static str> {
    let config = Config::compile(
        document,
        blueprint,
        Session {
            role,
            task_bound: true,
        },
    )?;
    let Some(name) = config.blueprint()["egress"].as_str() else {
        return Ok(None);
    };
    let egress = document["resources"]
        .as_array()
        .and_then(|r| {
            r.iter()
                .find(|r| r["kind"] == "Egress" && r["name"] == name)
        })
        .ok_or("egress_missing")?["spec"]
        .clone();
    Ok(Some(Arc::new(Boundary {
        root: root.into(),
        domain: domain.clone(),
        session: session.parse().map_err(|_| "invalid_session")?,
        task: task.into(),
        snapshot_id: snapshot_id.into(),
        egress_name: name.into(),
        egress,
        config,
    })))
}

/// A PID is only observed here, never used as termination authority. Binding
/// its creation identity prevents PID reuse from resurrecting a dead proxy.
pub(crate) fn available(root:&std::path::Path,session:&Name)->bool{
    let read=||->Option<bool>{
        let path=format!(".plugness/state/sessions/{}/egress.json",session.as_str()).parse().ok()?;
        let bytes=crate::apply_backup::observe(root,&path,16384).ok()??;
        let v=plugness_ir::document::parse_unique_json(&bytes).ok()?;
        if v["schema"]!=1||v["session"]!=session.as_str(){return None;}
        let pid=u32::try_from(v["pid"].as_u64()?).ok()?;
        let observed=plugness_platform::process_identity::capture(pid).ok()??;
        Some(v["birth"]==observed.birth)
    };read()==Some(true)
}

fn worker_executable()->Result<PathBuf,&'static str>{
    let executable=std::env::current_exe().map_err(|_|"proxy_executable")?;
    if executable.file_name().is_some_and(|n|n==format!("plugness{}",std::env::consts::EXE_SUFFIX).as_str()){return Ok(executable);}
    // Integration tests execute the same shipped core entry point. This
    // compile-time test seam is absent from normal product binaries.
    #[cfg(feature="test-support")]
    // Cargo runs a test from `deps`, or since 1.100 from `build/<package>/<hash>/out`.
    if let Some(profile)=executable.ancestors().find(|p|p.file_name().is_some_and(|n|n=="deps"||n=="build")).and_then(|p|p.parent()) {
        return profile.join(format!("plugness{}",std::env::consts::EXE_SUFFIX)).canonicalize().map_err(|_|"proxy_executable");
    }
    Err("proxy_executable")
}
