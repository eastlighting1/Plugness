//! Process-owned invocation observers. Host JSON cannot mint an enforcement claim.
use std::{collections::BTreeMap,path::{Path,PathBuf},sync::{Arc,Mutex,OnceLock}};
use serde_json::Value;
use plugness_types::Name;
/// Implemented by a compiled adapter that owns the still-active host sandbox.
/// It must compare the exact pending invocation and inspect current native
/// handles/protocol state. A previous probe alone is not invocation enforcement.
pub trait Guard:Send+Sync {
    fn observe(&self,tool:&str,input:&Value,cwd:&Path)->Result<crate::fence_host_inputs::Runtime,&'static str>;
}
struct Entry{root:PathBuf,snapshot:String,generation:u64,guard:Arc<dyn Guard>}
#[derive(Default)]struct Registry{next:u64,entries:BTreeMap<String,Entry>}
static REGISTRY:OnceLock<Mutex<Registry>>=OnceLock::new();
pub struct Lease{session:String,generation:u64,_remote:crate::hook_invocation_ipc::Owner}
impl Drop for Lease{fn drop(&mut self){if let Ok(mut registry)=REGISTRY.get_or_init(Default::default).lock(){if registry.entries.get(&self.session).is_some_and(|e|e.generation==self.generation){registry.entries.remove(&self.session);}}}}
/// Registration is only possible in the trusted runtime process, after actual
/// host admission. The lease must outlive hook decisions and the host process.
pub fn register(prepared:&crate::session_preflight::Prepared,evidence:&crate::host_probe::HostEvidence,session:&Name,guard:Arc<dyn Guard>,now:u64)->Result<Lease,&'static str>{
    evidence.recheck(now)?;
    if !prepared.matches_host_evidence(evidence){return Err("invocation_probe_identity_mismatch");}
    register_observed(prepared,session,guard)
}
pub(crate) fn register_observed(prepared:&crate::session_preflight::Prepared,session:&Name,guard:Arc<dyn Guard>)->Result<Lease,&'static str>{
    let root=prepared.root().canonicalize().map_err(|_|"invocation_root_unavailable")?;
    let mut registry=REGISTRY.get_or_init(Default::default).lock().map_err(|_|"invocation_registry_unavailable")?;
    if registry.entries.contains_key(session.as_str()){return Err("invocation_owner_exists");}
    let remote=crate::hook_invocation_ipc::publish(&root,prepared.domain(),prepared.snapshot(),session,guard.clone())?;
    registry.next=registry.next.checked_add(1).ok_or("invocation_generation_exhausted")?;let generation=registry.next;
    registry.entries.insert(session.as_str().into(),Entry{root,snapshot:prepared.snapshot().as_str().into(),generation,guard});
    Ok(Lease{session:session.as_str().into(),generation,_remote:remote})
}
pub(crate) fn observe(root:&Path,snapshot:&plugness_types::Sha256,session:&Name,tool:&str,input:&Value,cwd:&Path)->Result<Option<crate::fence_host_inputs::Runtime>,&'static str>{
    let guard={let registry=REGISTRY.get_or_init(Default::default).lock().map_err(|_|"invocation_registry_unavailable")?;
        let Some(entry)=registry.entries.get(session.as_str()) else{drop(registry);return crate::hook_invocation_ipc::observe(root,snapshot,session,tool,input,cwd)};
        if root.canonicalize().ok().as_ref()!=Some(&entry.root)||entry.snapshot!=snapshot.as_str(){return Err("invocation_binding_mismatch");}
        entry.guard.clone()};
    // Do not hold the registry mutex across native checks or protocol I/O.
    guard.observe(tool,input,cwd).map(Some)
}
