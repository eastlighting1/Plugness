//! Unmanaged Claude stream-json baseline. Unsupported init/effort observations
//! fail before a prompt; request values never stand in for observed identity.
use crate::eval_runtime::{Error,Request,RunEvidence};
use serde_json::{Value,json};
use std::{ffi::OsString,path::Path,io::{Read,Write,BufRead},sync::mpsc,time::{Duration,Instant}};
fn unavailable(reason:&'static str)->Error{Error::unavailable(reason)}
struct Child{
 process:plugness_platform::ContainedChild,
 input:Option<mpsc::SyncSender<(Vec<u8>,mpsc::Sender<bool>)>>,
 output:mpsc::Receiver<Result<Value,&'static str>>,
 workers:Vec<std::thread::JoinHandle<()>>,
}
impl Child{
 fn send(&self,value:Value)->Result<(),Error>{
    let mut bytes=serde_json::to_vec(&value).map_err(|_|unavailable("baseline_request_encoding"))?;
    if bytes.len()>1024*1024{return Err(unavailable("baseline_request_limit"))}bytes.push(b'\n');
    let (ack,done)=mpsc::channel();self.input.as_ref().ok_or_else(||unavailable("baseline_closed"))?.try_send((bytes,ack)).map_err(|_|unavailable("baseline_write_backpressure"))?;
    if done.recv_timeout(Duration::from_secs(5))!=Ok(true){return Err(unavailable("baseline_write_failed"))}Ok(())
 }
 fn read(&self,deadline:Instant)->Result<Value,Error>{
    let left=deadline.checked_duration_since(Instant::now()).ok_or_else(||unavailable("baseline_timeout"))?;
    self.output.recv_timeout(left).map_err(|_|unavailable("baseline_timeout_or_eof"))?.map_err(unavailable)
 }
 fn stop(&mut self)->Result<(),Error>{
    self.input.take();
    self.process.kill().map_err(|_|unavailable("baseline_host_cleanup"))?;
    let deadline=Instant::now()+Duration::from_secs(5);
    loop{if self.process.try_wait().map_err(|_|unavailable("baseline_host_cleanup"))?.is_some(){break}if Instant::now()>=deadline{return Err(unavailable("baseline_host_cleanup"))}std::thread::sleep(Duration::from_millis(5));}
    for worker in self.workers.drain(..){worker.join().map_err(|_|unavailable("baseline_worker_cleanup"))?;}Ok(())
 }
}
impl Drop for Child{fn drop(&mut self){let _=self.stop();}}
pub fn run(request:&Request,bundle:&Path)->Result<RunEvidence,Error>{
    if request.value()["api"]["provider"]!="anthropic"{return Err(unavailable("baseline_provider_mismatch"))}
    let started=Instant::now();let timeout=request.value()["timeout_seconds"].as_u64().filter(|v|*v>0&&*v<=86400).ok_or_else(||unavailable("eval_timeout_invalid"))?;
    let deadline=started+Duration::from_secs(timeout);
    let manifest=crate::manifest_load::load(bundle,"claude").map_err(|_|unavailable("eval_host_manifest"))?;
    let directories=std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>();
    let host=crate::host_launcher::prepare(&manifest.manifest,&[],&directories,&bundle.join("bin"),request.root()).map_err(|_|unavailable("eval_native_host_unavailable"))?;
    if request.value()["host"]["version"]!=host.version{return Err(unavailable("eval_host_version_mismatch"))}
    let home_path=request.output_dir().join("baseline-host-home");
    let _home=plugness_platform::PrivateDirectory::create(&home_path).map_err(|_|unavailable("eval_private_home"))?;
    let (base,token)=request.proxy();let mut env:Vec<(OsString,OsString)>=Vec::new();
    for key in ["SystemRoot","WINDIR","PATH","TEMP","TMP"]{if let Some(value)=std::env::var_os(key){env.push((key.into(),value));}}
    env.extend([("HOME".into(),home_path.as_os_str().to_owned()),("USERPROFILE".into(),home_path.as_os_str().to_owned()),("CLAUDE_CONFIG_DIR".into(),home_path.as_os_str().to_owned()),("ANTHROPIC_BASE_URL".into(),base.into()),("ANTHROPIC_API_KEY".into(),token.into())]);
    let mut args=host.arguments.clone();args.extend(["--print","--verbose","--input-format","stream-json","--output-format","stream-json","--model",request.model(),"--effort",request.effort()].into_iter().map(Into::into));
    let mut process=plugness_platform::ContainedChild::spawn_with_args(&host.executable,&args,request.root(),&env).map_err(|_|unavailable("baseline_host_spawn"))?;
    let mut stdin=process.stdin.take().ok_or_else(||unavailable("baseline_stdio"))?;let stdout=process.stdout.take().ok_or_else(||unavailable("baseline_stdio"))?;let mut stderr=process.stderr.take().ok_or_else(||unavailable("baseline_stdio"))?;
    let (input,commands)=mpsc::sync_channel::<(Vec<u8>,mpsc::Sender<bool>)>(4);let (events,output)=mpsc::sync_channel(128);
    let writer=std::thread::spawn(move||{while let Ok((bytes,ack))=commands.recv(){let ok=stdin.write_all(&bytes).and_then(|_|stdin.flush()).is_ok();let _=ack.send(ok);if !ok{break}}});
    let reader=std::thread::spawn(move||{let mut reader=std::io::BufReader::new(stdout);loop{let mut bytes=Vec::new();let value=match (&mut reader).take(8*1024*1024+1).read_until(b'\n',&mut bytes){Ok(0)=>break,Ok(_) if bytes.len()<=8*1024*1024=>plugness_ir::document::parse_unique_json(&bytes).map_err(|_|"baseline_invalid_json"),_=>Err("baseline_output_limit")};if events.try_send(value).is_err(){break}}});
    let drainer=std::thread::spawn(move||{let mut buffer=[0u8;4096];while let Ok(n)=stderr.read(&mut buffer){if n==0{break}}});
    let mut child=Child{process,input:Some(input),output,workers:vec![writer,reader,drainer]};
    let result=(||{
        child.send(json!({"type":"control_request","request_id":"eval-initialize","request":{"subtype":"initialize"}}))?;
        let mut events=Vec::new();let init_deadline=deadline.min(Instant::now()+Duration::from_secs(10));
        let init=loop{let value=child.read(init_deadline)?;events.push(json!({"method":"claude/stream","params":value}));if value["type"]=="system"&&value["subtype"]=="init"{break value}if value["type"]!="control_response"{return Err(unavailable("baseline_native_init_unavailable"))}};
        let model=init["model"].as_str().ok_or_else(||unavailable("eval_observed_model_unavailable"))?.to_owned();
        let effort=init["effort"].as_str().ok_or_else(||unavailable("eval_observed_effort_unavailable"))?.to_owned();
        if model!=request.model()||effort!=request.effort(){return Err(unavailable("eval_observed_model_effort_mismatch"))}
        let session=init["session_id"].as_str().ok_or_else(||unavailable("eval_session_identity"))?.to_owned();
        let inventory=init["tools"].as_array().filter(|v|v.iter().all(Value::is_string)).ok_or_else(||unavailable("eval_native_inventory_unavailable"))?.clone();
        child.send(json!({"type":"user","message":{"role":"user","content":request.value()["prompt"]},"parent_tool_use_id":null,"session_id":session}))?;
        loop{let value=child.read(deadline)?;if events.len()>=10000{return Err(unavailable("eval_host_event_limit"))}events.push(json!({"method":"claude/stream","params":value}));
            if value["type"]=="control_request"{return Err(unavailable("baseline_native_approval_required"))}
            if value["type"]=="result"{
                if value["is_error"]==true||value["subtype"]!="success"{return Err(unavailable("eval_native_turn_failed"))}
                if value["session_id"]!=session{return Err(unavailable("eval_session_identity_mismatch"))}
                let turns=value["num_turns"].as_u64().filter(|v|*v>0).ok_or_else(||unavailable("eval_observed_turns_unavailable"))?;
                let text=value["result"].as_str().ok_or_else(||unavailable("eval_final_output_unavailable"))?;
                for (index,event) in events.iter_mut().enumerate(){event["seq"]=json!(index+1);event["source"]=json!("native_protocol");event["type"]=json!("native_host_observation");}
                return Ok(RunEvidence{managed:false,root:request.root().into(),domain:"default".parse().unwrap(),session,task:request.value()["task"].as_str().unwrap().into(),model,effort,host:"claude".into(),host_version:host.version.clone(),final_output:json!(text),turns,duration_ms:started.elapsed().as_millis() as u64,
                    condition_observations:json!({"name":"host-default","applied":true,"managed":false,"plugness_controls":false,"plugness_instructions":false,"native_events":events}),runtime_observations:json!({"host_stopped":false,"tool_inventory":inventory,"usage":value["usage"],"instruction_loading":"unobserved"})});
            }
        }
    })();
    child.stop()?;result.map(|mut evidence|{evidence.runtime_observations["host_stopped"]=json!(true);evidence})
}
