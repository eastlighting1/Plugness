//! Host-origin attachment from compiled observations. No JSON proof loader exists.
use crate::{host_probe::HostEvidence,session_preflight::Prepared,sqlite_store::Store};
use plugness_types::Name;
use serde_json::Value;

pub struct Admission<'a> {
    pub prepared: Prepared,
    pub evidence: &'a HostEvidence,
    pub fingerprint: plugness_ir::fingerprint::Input<'a>,
    pub manifest: Value,
    /// Exact inventory obtained by the compiled observer, not hook JSON.
    pub loaded: &'a [String],
    pub non_network_reads: &'a [String],
    pub session: &'a str,
    pub attempt: &'a str,
    pub clock: i64,
}
/// The adapter owns the host/probe protocol. Unsupported protocols return an
/// error; an environment variable or manifest cannot select another adapter.
pub trait Observer: Send+Sync {
    fn with_admission(&self,root:&std::path::Path,event:&str,payload:&Value,attach:&mut dyn FnMut(Admission<'_>)->Result<(),&'static str>)->Result<(),&'static str>;
}
static OBSERVER:std::sync::OnceLock<Box<dyn Observer>>=std::sync::OnceLock::new();
/// Process bootstrap only. An RPC request cannot install or replace this hook.
pub fn install(observer:Box<dyn Observer>)->Result<(),&'static str>{OBSERVER.set(observer).map_err(|_|"headless_observer_already_installed")}
pub(crate) fn first_call(root:&std::path::Path,event:&str,payload:&Value)->Result<(plugness_types::DomainId,Name),&'static str>{
    if event!="SessionStart"{return Err("session_attach_required");}
    let observer:&dyn Observer=OBSERVER.get().map(|v|v.as_ref()).unwrap_or(&NativeObserver);
    let mut invoked=false;let mut selected=None;
    observer.with_admission(root,event,payload,&mut |admission|{
        if invoked{return Err("headless_admission_reused");}invoked=true;
        if admission.prepared.root().canonicalize().ok()!=root.canonicalize().ok(){return Err("headless_root_mismatch");}
        selected=Some((admission.prepared.domain().clone(),admission.session.parse().map_err(|_|"invalid_session")?));
        attach(admission,event,payload)
    })?;
    if !invoked{return Err("headless_admission_missing");}selected.ok_or("headless_admission_missing")
}
pub fn attach(admission:Admission<'_>,event:&str,payload:&Value)->Result<(),&'static str>{
    let Admission{prepared,evidence,fingerprint,manifest,loaded,non_network_reads,session,attempt,clock}=admission;
    if clock<0{return Err("headless_clock_invalid");}
    evidence.recheck(clock as u64)?;
    if prepared.host()!="claude"||!prepared.matches_host_evidence(evidence){return Err("headless_probe_identity_mismatch");}
    prepared.recheck().map_err(|_|"snapshot_stale")?;
    let session_name:Name=session.parse().map_err(|_|"invalid_session")?;
    let parsed=crate::manifest_document::Manifest::from_value(&manifest).map_err(|_|"invalid_manifest")?;
    let pointer=parsed.payload_fields.get(event).and_then(|fields|fields.get("session_id")).ok_or("manifest_event_unverified")?;
    if payload.pointer(pointer).and_then(Value::as_str)!=Some(session){return Err("hook_session_mismatch");}
    let expected=crate::session_lifecycle::expected_tools(&prepared).map_err(|_|"inventory_configuration_failed")?;
    if loaded.iter().collect::<std::collections::BTreeSet<_>>()!=expected.iter().collect::<std::collections::BTreeSet<_>>(){return Err("inventory_admission_failed");}
    let mut store=Store::open(prepared.root(),prepared.domain(),Default::default()).map_err(|_|"ledger_unavailable")?;
    let attached=crate::session_headless::attach_prepared(&prepared,fingerprint,&mut store,session,attempt,clock).map_err(|_|"headless_attach_failed")?;
    let record=crate::session_record::read(prepared.root(),prepared.domain(),&session_name).map_err(|_|"session_attach_required")?;
    if record["launched_by"]!="host"||record["workcell"]["mode"]!="none"{return Err("headless_identity_mismatch");}
    let digest=record["fingerprint_sha256"].as_str().ok_or("fingerprint_missing")?.parse().map_err(|_|"fingerprint_invalid")?;
    let revision=record["live_revision_at_start"].as_u64().ok_or("revision_missing")?;
    let root=prepared.root().to_path_buf();let domain=prepared.domain().clone();let task=prepared.task_id().to_owned();let blueprint=prepared.blueprint().as_str().to_owned();
    let volume=crate::session_volume::Volume::open(&root,&domain,&session_name).map_err(|_|"session_volume_failed")?;
    let run=crate::session_lifecycle::Running{network:None,prepared,session:session.into(),attempt:attached.attempt,owner:"host".into(),fingerprint:digest,workcell:root.clone(),volume,live_revision:revision,copy_manifest:None};
    crate::claude_hook_binding::register_with_read_observations(&run,&mut store,manifest,loaded,plugness_ir::tool_exposure::Role::Main,clock,non_network_reads)?;
    let token=root.join(format!(".plugness/state/sessions/{session}/agent.token"));
    if !token.exists(){crate::agent_auth::issue_session(&root,&mut store,&domain,session,&blueprint,&task)?;}
    Ok(())
}

/// Built-in qualification dispatch. A separate sandboxed probe can establish
/// binary runtime capability, but cannot attest the already-running caller's
/// loaded inventory. Do not bind that caller until its pinned protocol exports
/// an authenticated inventory channel.
struct NativeObserver;
impl Observer for NativeObserver {
 fn with_admission(&self,root:&std::path::Path,event:&str,_payload:&Value,_attach:&mut dyn FnMut(Admission<'_>)->Result<(),&'static str>)->Result<(),&'static str>{
  if event!="SessionStart"{return Err("session_attach_required");}
  let snapshot=crate::active_reference::read(root).map_err(|_|"headless_active_reference_invalid")?.ok_or("headless_snapshot_missing")?;
  crate::snapshot_store::check_hook_sources(root,&snapshot)?;
  let core=std::env::current_exe().map_err(|_|"headless_core_unavailable")?;
  let bundle=core.parent().ok_or("headless_bundle_unavailable")?;
  let manifest=crate::manifest_load::load(bundle,"claude").map_err(|_|"headless_manifest_unavailable")?;
  let search=std::env::var_os("PATH").map(|p|std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
  let host=crate::host_launcher::prepare(&manifest.manifest,&[],&search,&root.join(".plugness/generated/bin"),root).map_err(|e|e.reason)?;
  let _observed=crate::claude_inventory::observe(&host,&manifest,&snapshot,&root.join(".plugness/state/sandbox-journal"),std::time::Duration::from_secs(30))?;
  // Hook JSON is not inventory, and this isolated child is not the caller.
  Err("claude_headless_caller_inventory_channel_unavailable")
 }
}