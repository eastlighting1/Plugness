//! Bounded session-token hook client. Never reads the operator credential.
//! Only an unavailable endpoint before sending bytes allows direct fallback.
use crate::claude_hook_runtime::{Reply,deny,decision_reply};
use plugness_ir::ipc_wire::{Message,Id};
use serde_json::{Value,json};
use std::{path::Path,time::{Duration,Instant},io::Read};
fn absent(e:&std::io::Error)->bool{matches!(e.kind(),std::io::ErrorKind::NotFound|std::io::ErrorKind::ConnectionRefused)}
pub(crate) fn call(root:&Path,domain:&plugness_types::DomainId,session:&plugness_types::Name,event:&str,bytes:&[u8])->Result<Option<Reply>,&'static str>{
    let home=match std::env::var_os("PLUGNESS_HOME"){Some(path)=>crate::operator_home::Home::open(Path::new(&path),root,&[]),None=>crate::operator_home::Home::project_default(root)};
    let home=match home{Ok(h)=>h,Err(crate::operator_home::Error::Io(e)) if absent(&e)=>return Ok(None),Err(_)=>return Err("hook_home_unavailable")};
    let endpoint=home.endpoint_name().map_err(|_|"hook_endpoint_unavailable")?;
    let deadline=Instant::now()+Duration::from_millis(1500);
    let mut pipe=match plugness_platform::LocalPipe::connect(&endpoint,Duration::from_millis(150)){Ok(p)=>p,Err(e) if absent(&e)=>return Ok(None),Err(_)=>return Err("hook_connect_failed")};
    let directory=plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(&root.join(format!(".plugness/state/sessions/{}",session.as_str())))).map_err(|_|"hook_token_unavailable")?;
    let mut file=directory.open_file("agent.token").map_err(|_|"hook_token_unavailable")?;
    if file.metadata().map_err(|_|"hook_token_unavailable")?.len()!=64{return Err("hook_token_invalid");}
    let mut token=zeroize::Zeroizing::new([0u8;64]);file.read_exact(token.as_mut()).map_err(|_|"hook_token_unavailable")?;
    let token=std::str::from_utf8(token.as_ref()).map_err(|_|"hook_token_invalid")?;
    let payload=crate::claude_hook_runtime::parse_payload(bytes)?;
    let mut hello=Message::Request{id:Id::String("hook-hello".into()),method:"ipc.hello".into(),params:Some(json!({"protocol":1,"role":"agent","session":session.as_str(),"token":token,"client":{"name":"plugness-hook","version":env!("CARGO_PKG_VERSION"),"language":"rust"}}))};
    let result=crate::ipc_client::exchange(&mut pipe,&hello,"hook-hello",deadline.saturating_duration_since(Instant::now()));
    // Drop the JSON copy of the secret as soon as hello has been exchanged.
    if let Message::Request{params:Some(ref mut p),..}=hello {if let Some(Value::String(s))=p.get_mut("token"){use zeroize::Zeroize;s.zeroize();}}
    let acknowledgement=result.map_err(|_|"hook_authentication_failed")?;
    if acknowledgement["protocol"]!=1||acknowledgement["role"]!="agent"{return Err("hook_authentication_failed");}
    let request=Message::Request{id:Id::String("hook-operation".into()),method:"hook.decide".into(),params:Some(json!({"root":root,"domain":domain.as_str(),"session":session.as_str(),"host":"claude","event":event,"payload":payload}))};
    let response=crate::ipc_client::exchange(&mut pipe,&request,"hook-operation",deadline.saturating_duration_since(Instant::now())).map_err(|_|"hook_rpc_uncertain")?;
    if response["status"]=="ok" {
        let decision=response["data"]["decision"].as_str().filter(|v|["allow","ask","deny"].contains(v)).ok_or("hook_reply_invalid")?;
        let reason=response["data"]["reason"].as_str().ok_or("hook_reply_invalid")?;
        return Ok(Some(decision_reply(decision,reason)));
    }
    if let Some(reply)=response["data"].get("host_reply") {
        let exit=response["data"]["host_exit_code"].as_u64().and_then(|v|u8::try_from(v).ok()).ok_or("hook_reply_invalid")?;
        return Ok(Some(Reply{value:reply.clone(),exit_code:exit}));
    }
    Ok(Some(deny("hook_rpc_denied")))
}
