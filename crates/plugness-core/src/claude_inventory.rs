//! Concrete Claude stream-json init observer under native network denial.
//! Inventory is evidence of the observed init only, never approval enforcement.
use std::{collections::BTreeSet,path::{Path,PathBuf},time::{Duration,Instant},io::{Read,Write},sync::mpsc};
use serde_json::{Value,json};
pub struct Observed {
    tools:BTreeSet<String>,version:String,model:String,runtime_qualified:bool,
    executable:PathBuf,executable_sha256:String,manifest_sha256:String,snapshot_sha256:String,
}
impl Observed {
    pub(crate) fn runtime_qualified(&self)->bool{self.runtime_qualified}
    pub fn tools(&self)->&BTreeSet<String>{&self.tools}
    pub fn version(&self)->&str{&self.version}
    pub fn model(&self)->&str{&self.model}
    pub fn recheck(&self,host:&crate::host_launcher::Prepared,manifest:&crate::manifest_load::Loaded,snapshot:&plugness_types::Sha256)->Result<(),&'static str>{
        if self.executable!=host.executable||self.executable_sha256!=host.executable_sha256||self.manifest_sha256!=manifest.sha256.as_str()||self.snapshot_sha256!=snapshot.as_str()||crate::host_launcher::executable_digest(&host.executable).map_err(|_|"inventory_binary_unavailable")?!=self.executable_sha256{return Err("inventory_identity_changed");}Ok(())
    }
    pub fn report(&self)->Value{json!({"host":"claude","version":self.version,"model":self.model,"tools":self.tools,"status":"observed_init","approval_measured":false,"filesystem_enforcement_measured":false,"network_scope":"observer_child_only","upstream_requests_forwarded":0})}
}
fn init(bytes:&[u8])->Result<Option<(BTreeSet<String>,String,String)>,&'static str>{
    if bytes.len()>1024*1024{return Err("inventory_output_limit");}
    for line in bytes.split(|b|*b==b'\n'){
        if line.is_empty(){continue;}
        let Ok(value)=plugness_ir::document::parse_unique_json(line) else{continue};
        if value["type"]!="system"||value["subtype"]!="init"{continue;}
        let text=|key:&str|value[key].as_str().filter(|s|!s.is_empty()&&s.len()<=256&&!s.chars().any(char::is_control)).map(str::to_owned).ok_or("inventory_init_invalid");
        let version=text("claude_code_version")?;let model=text("model")?;
        let entries=value["tools"].as_array().filter(|v|!v.is_empty()&&v.len()<=4096).ok_or("inventory_tools_invalid")?;
        let mut tools=BTreeSet::new();
        for entry in entries{let name=entry.as_str().filter(|s|!s.is_empty()&&s.len()<=256&&!s.chars().any(char::is_control)).ok_or("inventory_tools_invalid")?;if !tools.insert(name.into()){return Err("inventory_duplicate_tool");}}
        return Ok(Some((tools,version,model)));
    }Ok(None)
}
pub fn observe(host:&crate::host_launcher::Prepared,manifest:&crate::manifest_load::Loaded,snapshot:&plugness_types::Sha256,journal_root:&Path,timeout:Duration)->Result<Observed,&'static str>{
    if manifest.manifest.profile.host!="claude"||timeout.is_zero()||timeout>Duration::from_secs(30){return Err("inventory_request_invalid");}
    if crate::host_launcher::executable_digest(&host.executable).map_err(|_|"inventory_binary_unavailable")?!=host.executable_sha256{return Err("inventory_binary_changed");}
    let (tools,version,model)=native(host,journal_root,timeout)?;
    if version!=host.version{return Err("inventory_version_mismatch");}
    let observation=Observed{tools,version,model,runtime_qualified:true,executable:host.executable.clone(),executable_sha256:host.executable_sha256.clone(),manifest_sha256:manifest.sha256.as_str().into(),snapshot_sha256:snapshot.as_str().into()};
    observation.recheck(host,manifest,snapshot)?;Ok(observation)
}
#[cfg(not(any(windows,target_os="linux")))]
fn native(_: &crate::host_launcher::Prepared,_:&Path,_:Duration)->Result<(BTreeSet<String>,String,String),&'static str>{Err("inventory_network_sandbox_unavailable")}
#[cfg(any(windows,target_os="linux"))]
fn native(host:&crate::host_launcher::Prepared,journal_root:&Path,timeout:Duration)->Result<(BTreeSet<String>,String,String),&'static str>{
    let mut entropy=[0u8;16];getrandom::fill(&mut entropy).map_err(|_|"inventory_random")?;
    let suffix=entropy.iter().map(|b|format!("{b:02x}")).collect::<String>();
    let root=std::env::temp_dir().join(format!("plugness-claude-inventory-{suffix}"));std::fs::create_dir(&root).map_err(|_|"inventory_directory")?;
    struct Cleanup(PathBuf);impl Drop for Cleanup{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let _cleanup=Cleanup(root.clone());plugness_platform::restrict_owned_path(&root,true).map_err(|_|"inventory_permissions")?;
    let home=root.join("home");std::fs::create_dir(&home).map_err(|_|"inventory_directory")?;
    let core=std::env::current_exe().map_err(|_|"inventory_core_unavailable")?;
    let core_hash=crate::host_launcher::executable_digest(&core).map_err(|_|"inventory_core_unavailable")?;
    let helper=root.join(if cfg!(windows){"probe-core.exe"}else{"probe-core"});std::fs::copy(&core,&helper).map_err(|_|"inventory_helper_copy")?;
    if crate::host_launcher::executable_digest(&helper).map_err(|_|"inventory_helper_hash")?!=core_hash{return Err("inventory_helper_changed");}
    let marker=home.join("managed-start.json");let poison=home.join("project-start.json");
    let managed_command=crate::claude_probe_hook::command(&helper,&marker,&suffix,"managed")?;
    let project_command=crate::claude_probe_hook::command(&helper,&poison,&suffix,"project")?;
    let settings=|command:String|json!({"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":command}]}]}});
    std::fs::write(home.join("settings.json"),settings(managed_command).to_string()).map_err(|_|"inventory_settings")?;
    std::fs::create_dir(root.join(".claude")).map_err(|_|"inventory_settings")?;
    std::fs::write(root.join(".claude/settings.json"),settings(project_command).to_string()).map_err(|_|"inventory_settings")?;
    let mut env=Vec::new();for key in ["SystemRoot","WINDIR","PATH"]{if let Some(value)=std::env::var_os(key){env.push((key.into(),value));}}
    for key in ["HOME","USERPROFILE","CLAUDE_CONFIG_DIR","TEMP","TMP"]{env.push((key.into(),home.as_os_str().to_owned()));}
    for (key,value) in [("ANTHROPIC_API_KEY","plugness-observer-no-credential"),("ANTHROPIC_BASE_URL","http://127.0.0.1:9"),("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC","1"),("DISABLE_TELEMETRY","1"),("DISABLE_ERROR_REPORTING","1")]{env.push((key.into(),value.into()));}
    let mut args=host.arguments.clone();args.extend(["--print","--verbose","--output-format","stream-json","--setting-sources","user"].into_iter().map(Into::into));
    #[cfg(windows)]let mut child={let context=plugness_platform::app_container::Context::new(journal_root,&root,&[home.clone()],&host.executable).map_err(|_|"inventory_network_sandbox_unavailable")?;plugness_platform::ContainedChild::spawn_appcontainer(&host.executable,&args,&root,&env,context).map_err(|_|"inventory_spawn")?};
    #[cfg(target_os="linux")]let mut child={
     let _=journal_root;let bundle=core.parent().ok_or("inventory_installation_missing")?;let lock="check-executables.lock".parse().map_err(|_|"inventory_sandbox_lock")?;
     let (stamp,bytes)=crate::source_reader::read_bytes(bundle,&lock,1024*1024).map_err(|_|"inventory_sandbox_pin_unavailable")?;if stamp.before.size!=stamp.after.size||stamp.before.mtime_ms!=stamp.after.mtime_ms{return Err("inventory_sandbox_pin_changed");}
     let pin=plugness_ir::document::parse_unique_json(&bytes).map_err(|_|"inventory_sandbox_pin_invalid")?;if pin["schema"]!=1||pin["sandbox"]["kind"]!="bubblewrap"{return Err("inventory_sandbox_pin_invalid");}
     let program=Path::new(pin["sandbox"]["executable"]["path"].as_str().ok_or("inventory_sandbox_pin_invalid")?);let hash=pin["sandbox"]["executable"]["sha256"].as_str().ok_or("inventory_sandbox_pin_invalid")?;
     let context=plugness_platform::bubblewrap::Context::new(program,hash,&root,&[home.clone()],&host.executable).map_err(|_|"inventory_network_sandbox_unavailable")?;
     plugness_platform::ContainedChild::spawn_bubblewrap(&args,&root,&env,context).map_err(|_|"inventory_spawn")?
    };
    child.stdin.take().ok_or("inventory_stdin")?.write_all(b"Return no output.\n").map_err(|_|"inventory_stdin")?;
    let stdout=child.stdout.take().ok_or("inventory_stdout")?;let stderr=child.stderr.take().ok_or("inventory_stderr")?;
    let (sender,receiver)=mpsc::sync_channel::<Result<Vec<u8>,()>>(4);
    let reader=std::thread::spawn(move||{let mut stream=stdout;let mut count=0usize;loop{let mut chunk=vec![0;8192];match stream.read(&mut chunk){Ok(0)=>break,Ok(n)=>{count+=n;if count>1024*1024{let _=sender.send(Err(()));break;}chunk.truncate(n);if sender.send(Ok(chunk)).is_err(){break;}},Err(_)=>{let _=sender.send(Err(()));break;}}}});
    let err_reader=std::thread::spawn(move||{let mut input=stderr;let mut scratch=[0u8;4096];let mut count=0usize;while let Ok(n)=input.read(&mut scratch){if n==0{break;}count+=n;if count>1024*1024{break;}}});
    let deadline=Instant::now()+timeout;let mut bytes=Vec::new();
    let result=(||{loop{let left=deadline.checked_duration_since(Instant::now()).ok_or("inventory_timeout")?;match receiver.recv_timeout(left.min(Duration::from_millis(50))){Ok(Ok(chunk))=>{bytes.extend(chunk);if let Some(observed)=init(&bytes)?{return Ok(observed);}},Ok(Err(()))=>return Err("inventory_output_limit"),Err(mpsc::RecvTimeoutError::Disconnected)=>return Err("inventory_init_unavailable"),Err(mpsc::RecvTimeoutError::Timeout)=>{if child.try_wait().map_err(|_|"inventory_wait")?.is_some(){return init(&bytes)?.ok_or("inventory_init_unavailable");}}}}})();
    let _=child.kill();drop(receiver);let cleanup_deadline=Instant::now()+Duration::from_secs(5);loop{match child.try_wait(){Ok(Some(_))=>break,Ok(None) if Instant::now()<cleanup_deadline=>std::thread::sleep(Duration::from_millis(10)),_=>return Err("inventory_cleanup_failed")}}
    drop(child);reader.join().map_err(|_|"inventory_reader_failed")?;err_reader.join().map_err(|_|"inventory_reader_failed")?;
    let observed=result?;
    let callback:Value=serde_json::from_slice(&std::fs::read(&marker).map_err(|_|"claude_session_start_callback_unavailable")?).map_err(|_|"claude_session_start_callback_invalid")?;
    if callback["nonce"]!=suffix||callback["tag"]!="managed"||callback["pid"].as_u64().is_none(){return Err("claude_session_start_callback_invalid");}
    let host_session=bytes.split(|b|*b==b'\n').filter_map(|line|serde_json::from_slice::<Value>(line).ok()).find(|v|v["type"]=="system"&&v["subtype"]=="init").and_then(|v|v["session_id"].as_str().map(str::to_owned)).ok_or("claude_session_start_id_missing")?;
    if callback["session_id"]!=host_session{return Err("claude_session_start_binding_mismatch");}
    if poison.exists(){return Err("claude_configuration_isolation_failed");}
    if crate::host_launcher::executable_digest(&core).map_err(|_|"inventory_core_unavailable")?!=core_hash{return Err("inventory_core_changed");}
    Ok(observed)
}
