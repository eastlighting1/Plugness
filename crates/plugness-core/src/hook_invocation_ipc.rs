//! Exact-invocation observations from the process that owns the native sandbox.
//! Client authentication uses the current session token; server authentication
//! uses the native pipe peer PID plus creation identity, never a JSON PID claim.
use std::{path::{Path,PathBuf},sync::{Arc,atomic::{AtomicBool,Ordering}},thread::JoinHandle,time::{Duration,Instant},io::Read};
use serde_json::{Value,json};
use plugness_types::{DomainId,Name,Sha256};
use plugness_platform::{LocalPipe,LocalPipeListener};
use crate::{hook_invocation::Guard,fence_host_inputs::Runtime};
use plugness_ir::tool_fence::Network;
const LIMIT:usize=1024*1024;
fn random()->Result<String,&'static str>{let mut bytes=[0u8;32];getrandom::fill(&mut bytes).map_err(|_|"invocation_random")?;Ok(bytes.iter().map(|b|format!("{b:02x}")).collect())}
fn digest(v:&Value)->Result<String,&'static str>{use sha2::{Digest,Sha256};Ok(format!("{:x}",Sha256::digest(serde_json::to_vec(v).map_err(|_|"invocation_json")?)))}
fn write(pipe:&mut LocalPipe,value:&Value,deadline:Instant)->Result<(),&'static str>{let body=serde_json::to_vec(value).map_err(|_|"invocation_json")?;if body.len()>LIMIT{return Err("invocation_limit")};let mut bytes=(body.len() as u32).to_be_bytes().to_vec();bytes.extend(body);let mut sent=0;while sent<bytes.len(){let n=pipe.write(&bytes[sent..(sent+65536).min(bytes.len())],deadline.saturating_duration_since(Instant::now())).map_err(|_|"invocation_write")?;if n==0{return Err("invocation_closed")};sent+=n;}Ok(())}
fn exact(pipe:&mut LocalPipe,n:usize,deadline:Instant)->Result<Vec<u8>,&'static str>{let mut bytes=Vec::with_capacity(n);while bytes.len()<n{let chunk=pipe.read((n-bytes.len()).min(65536),deadline.saturating_duration_since(Instant::now())).map_err(|_|"invocation_read")?;if chunk.is_empty(){return Err("invocation_closed")};bytes.extend(chunk);}Ok(bytes)}
fn read(pipe:&mut LocalPipe,deadline:Instant)->Result<Value,&'static str>{let size=exact(pipe,4,deadline)?;let n=u32::from_be_bytes(size.try_into().map_err(|_|"invocation_frame")?) as usize;if n==0||n>LIMIT{return Err("invocation_limit")};plugness_ir::document::parse_unique_json(&exact(pipe,n,deadline)?).map_err(|_|"invocation_json")}
fn path(root:&Path,session:&Name)->PathBuf{root.join(format!(".plugness/state/sessions/{}/invocation-owner.json",session.as_str()))}
fn encode(runtime:Runtime)->Value{json!({"network":match runtime.network{Network::None=>"none",Network::Direct=>"direct",Network::ProxyAllowed=>"proxy_allowed",Network::ProxyDenied=>"proxy_denied",Network::Unknown=>"unknown"},"exec_filesystem_enforced":runtime.exec_filesystem_enforced,"exec_network_enforced":runtime.exec_network_enforced})}
fn decode(v:&Value)->Result<Runtime,&'static str>{Ok(Runtime{network:match v["network"].as_str(){Some("none")=>Network::None,Some("direct")=>Network::Direct,Some("proxy_allowed")=>Network::ProxyAllowed,Some("proxy_denied")=>Network::ProxyDenied,Some("unknown")=>Network::Unknown,_=>return Err("invocation_reply_invalid")},exec_filesystem_enforced:v["exec_filesystem_enforced"].as_bool().ok_or("invocation_reply_invalid")?,exec_network_enforced:v["exec_network_enforced"].as_bool().ok_or("invocation_reply_invalid")?})}
struct EndpointDirectory(PathBuf);impl Drop for EndpointDirectory{fn drop(&mut self){let _=std::fs::remove_dir(&self.0);}}
pub(crate) struct Owner{_endpoint_directory:Option<EndpointDirectory>,stop:Arc<AtomicBool>,thread:Option<JoinHandle<()>>,descriptor:PathBuf,generation:String}
impl Drop for Owner{fn drop(&mut self){self.stop.store(true,Ordering::Release);if let Some(thread)=self.thread.take(){let _=thread.join();}if std::fs::read(&self.descriptor).ok().and_then(|b|serde_json::from_slice::<Value>(&b).ok()).is_some_and(|v|v["generation"]==self.generation){let _=std::fs::remove_file(&self.descriptor);}}}
pub(crate) fn publish(root:&Path,domain:&DomainId,snapshot:&Sha256,session:&Name,guard:Arc<dyn Guard>)->Result<Owner,&'static str>{
 let root=root.canonicalize().map_err(|_|"invocation_root_unavailable")?;let generation=random()?;
 let owner=plugness_platform::process_identity::capture(std::process::id()).map_err(|_|"invocation_owner_identity")?.ok_or("invocation_owner_identity")?;
 #[cfg(windows)]let endpoint_directory:Option<EndpointDirectory>=None;
 #[cfg(windows)]let endpoint=format!("\\\\.\\pipe\\plugness-{}",&generation[..16]);
 #[cfg(not(windows))]let endpoint_directory={let folder=std::env::temp_dir().join(format!("pgi-{}",&generation[..24]));let private=plugness_platform::PrivateDirectory::create(&folder).map_err(|_|"invocation_endpoint_directory")?;drop(private);Some(EndpointDirectory(folder))};
 #[cfg(not(windows))]let endpoint=endpoint_directory.as_ref().unwrap().0.join("guard.sock").to_str().ok_or("invocation_endpoint")?.to_owned();
 let mut listener=LocalPipeListener::bind(&endpoint).map_err(|_|"invocation_bind")?;
 let descriptor=path(&root,session);let value=json!({"schema":1,"generation":generation,"endpoint":endpoint,"owner":{"pid":owner.pid,"birth":owner.birth},"root":root,"domain":domain.as_str(),"snapshot":snapshot.as_str(),"session":session.as_str()});
 crate::private_state::write(&descriptor,&serde_json::to_vec(&value).map_err(|_|"invocation_json")?,true).map_err(|_|"invocation_publish")?;
 let stop=Arc::new(AtomicBool::new(false));let stopped=stop.clone();let domain=domain.clone();let snapshot=snapshot.clone();let session=session.clone();let thread_generation=generation.clone();
 let thread=std::thread::spawn(move||{let auth=crate::agent_auth::Registry::for_project(&root,&domain);while !stopped.load(Ordering::Acquire){let Ok(mut pipe)=listener.accept(Duration::from_millis(50)) else{continue};let deadline=Instant::now()+Duration::from_millis(1500);let result=(||->Result<Value,&'static str>{
  let mut request=read(&mut pipe,deadline)?;let token=match request.get_mut("token"){Some(Value::String(token))=>zeroize::Zeroizing::new(std::mem::take(token)),_=>return Err("invocation_token")};let grant=auth.authenticate(session.as_str(),token.as_str())?;drop(token);request.as_object_mut().ok_or("invocation_request")?.remove("token");
  if request["generation"]!=thread_generation||request["root"]!=json!(root)||request["domain"]!=domain.as_str()||request["session"]!=session.as_str()||request["snapshot"]!=snapshot.as_str(){return Err("invocation_binding_mismatch")};
  let nonce=request["nonce"].as_str().filter(|n|n.len()==64&&n.bytes().all(|b|b.is_ascii_hexdigit())).ok_or("invocation_nonce")?;
  let tool=request["tool"].as_str().filter(|s|!s.is_empty()&&s.len()<=256).ok_or("invocation_tool")?;let input=&request["input"];if !input.is_object(){return Err("invocation_input")};let cwd=Path::new(request["cwd"].as_str().ok_or("invocation_cwd")?);
  let observed=auth.authorize(&grant,|identity|{if identity.domain!=domain.as_str(){return Err("invocation_domain")};guard.observe(tool,input,cwd)})??;
  Ok(json!({"nonce":nonce,"request_sha256":digest(&request)?,"runtime":encode(observed)}))
 })();let response=match result{Ok(value)=>value,Err(reason)=>json!({"error":reason})};let _=write(&mut pipe,&response,deadline);}});
 Ok(Owner{_endpoint_directory:endpoint_directory,stop,thread:Some(thread),descriptor,generation})
}
// Concurrent state writes can temporarily conflict with the no-write-sharing
// ancestor handles on Windows. Retry only that OS condition, re-running every
// path, reparse-point and DACL check on each attempt; exhaustion still denies.
fn observation_directory(path: &Path) -> std::io::Result<plugness_platform::PrivateDirectory> {
    #[cfg(windows)]
    let deadline=Instant::now()+Duration::from_millis(200);
    loop {
        match plugness_platform::PrivateDirectory::open(path) {
            #[cfg(windows)]
            Err(error) if error.raw_os_error()==Some(32) && Instant::now()<deadline => {
                std::thread::sleep(Duration::from_millis(2));
            }
            result => return result,
        }
    }
}
pub(crate) fn observe(root:&Path,snapshot:&Sha256,session:&Name,tool:&str,input:&Value,cwd:&Path)->Result<Option<Runtime>,&'static str>{
 let directory=observation_directory(crate::agent_auth::native_path(&root.join(format!(".plugness/state/sessions/{}",session.as_str())))).map_err(|_|"invocation_descriptor")?;
 let file=match directory.open_file("invocation-owner.json"){Ok(file)=>file,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),Err(_)=>return Err("invocation_descriptor")};let mut bytes=Vec::new();file.take(16385).read_to_end(&mut bytes).map_err(|_|"invocation_descriptor")?;if bytes.len()>16384{return Err("invocation_descriptor")};let owner=plugness_ir::document::parse_unique_json(&bytes).map_err(|_|"invocation_descriptor")?;
 let root=root.canonicalize().map_err(|_|"invocation_root_unavailable")?;if owner["schema"]!=1||owner["root"]!=json!(root)||owner["snapshot"]!=snapshot.as_str()||owner["session"]!=session.as_str(){return Err("invocation_binding_mismatch")};
 let pid=owner["owner"]["pid"].as_u64().and_then(|n|u32::try_from(n).ok()).ok_or("invocation_owner_identity")?;
 let current=plugness_platform::process_identity::capture(pid).map_err(|_|"invocation_owner_identity")?.ok_or("invocation_owner_dead")?;if owner["owner"]["birth"]!=current.birth{return Err("invocation_owner_reused")};
 let mut pipe=LocalPipe::connect(owner["endpoint"].as_str().ok_or("invocation_endpoint")?,Duration::from_millis(200)).map_err(|_|"invocation_owner_unavailable")?;if pipe.server_process_id().map_err(|_|"invocation_peer")?!=pid{return Err("invocation_peer_mismatch")};
 if plugness_platform::process_identity::capture(pid).map_err(|_|"invocation_owner_identity")?.as_ref()!=Some(&current){return Err("invocation_owner_reused")};
 let directory=observation_directory(crate::agent_auth::native_path(&root.join(format!(".plugness/state/sessions/{}",session.as_str())))).map_err(|_|"invocation_token")?;let mut file=directory.open_file("agent.token").map_err(|_|"invocation_token")?;if file.metadata().map_err(|_|"invocation_token")?.len()!=64{return Err("invocation_token")};let mut token=zeroize::Zeroizing::new([0u8;64]);file.read_exact(token.as_mut()).map_err(|_|"invocation_token")?;
 let nonce=random()?;let mut request=json!({"generation":owner["generation"],"root":root,"domain":owner["domain"],"snapshot":snapshot.as_str(),"session":session.as_str(),"nonce":nonce,"tool":tool,"input":input,"cwd":cwd});let expected=digest(&request)?;request["token"]=json!(std::str::from_utf8(token.as_ref()).map_err(|_|"invocation_token")?);
 let deadline=Instant::now()+Duration::from_millis(1500);let sent=write(&mut pipe,&request,deadline);if let Some(Value::String(secret))=request.get_mut("token"){use zeroize::Zeroize;secret.zeroize();}sent?;let reply=read(&mut pipe,deadline)?;if reply.get("error").is_some(){return Err("invocation_owner_denied")};if reply["nonce"]!=nonce||reply["request_sha256"]!=expected{return Err("invocation_reply_binding")};decode(&reply["runtime"]).map(Some)
}