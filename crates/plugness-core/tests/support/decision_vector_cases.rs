//! Native production decision materialization; expected values stay in the corpus.
use plugness_platform::SpawnAlone;
use super::*;
use serde_json::Value;
use std::path::Path;
fn spec<'a>(raw:&'a mut Value,kind:&str,name:&str)->&'a mut Value{&mut raw["resources"].as_array_mut().unwrap().iter_mut().find(|r|r["kind"]==kind&&r["name"]==name).unwrap()["spec"]}
fn live(root:&Path,store:&mut Store,domain:&DomainId,clock:i64,params:Value)->Result<Value,plugness_core::live_runtime::Error>{
 let home_path=root.with_extension("operator");
 #[cfg(windows)]
 let home_path=PathBuf::from(home_path.to_str().unwrap().trim_start_matches("\\\\?\\"));
 // Declared before Home/Authority so their protected handles close before
 // removing this fixture-owned sibling, including during assertion unwinding.
 struct OperatorHome(PathBuf);impl Drop for OperatorHome{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
 let _cleanup=OperatorHome(home_path.clone());
 let home=if home_path.exists(){plugness_core::operator_home::Home::open(&home_path,root,&[])}else{plugness_core::operator_home::Home::create(&home_path,root,&[])}.unwrap();
 let authority=plugness_core::operator_auth::Authority::publish(home).unwrap();
 let client=plugness_core::operator_home::Home::open(&home_path,root,&[]).unwrap();
 let token=client.read_token().unwrap();
 let connection=plugness_core::operator_auth::Connection::new();
 let session=token.with_value(|value|authority.authenticate(&connection,value)).unwrap();
 let operator=authority.operator(&connection,&session);
 plugness_core::live_runtime::Service{root,store,domain,clock,secrets:&[]}.dispatch(&operator,"live.set",&params)
}
fn snapshot(f:&mut Fixture,raw:&Value){
 let normalized=document::normalize_direct_ir(raw,&"fixture.json".parse().unwrap()).unwrap();let metadata=fs::metadata(f.root.join("input.txt")).unwrap();let stamps=BTreeMap::from([("input.txt".into(),snapshot::FileStamp{size:metadata.len(),mtime_ms:metadata.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64})]);
 let artifacts=Artifacts::from_candidate(snapshot::candidate(&normalized.value).unwrap(),&stamps).unwrap();snapshot_publication::publish(&f.root,&artifacts).unwrap();f.digest=artifacts.digest().clone();plugness_core::active_reference::replace(&f.root,&f.digest).unwrap();
}
fn overwrite(path:&Path,bytes:&[u8]){#[cfg(windows)]if path.is_file(){let mut p=fs::metadata(path).unwrap().permissions();p.set_readonly(false);fs::set_permissions(path,p).unwrap();}fs::write(path,bytes).unwrap();}
struct WebOrigin{port:u16,hits:std::sync::Arc<std::sync::atomic::AtomicUsize>,stop:std::sync::Arc<std::sync::atomic::AtomicBool>,thread:Option<std::thread::JoinHandle<()>>}
impl WebOrigin{
 fn new()->Self{use std::io::{Read,Write};use std::sync::{Arc,atomic::{AtomicBool,AtomicUsize,Ordering}};let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();let port=listener.local_addr().unwrap().port();listener.set_nonblocking(true).unwrap();let hits=Arc::new(AtomicUsize::new(0));let stop=Arc::new(AtomicBool::new(false));let h=hits.clone();let s=stop.clone();let thread=std::thread::spawn(move||{while !s.load(Ordering::Acquire){match listener.accept(){Ok((mut stream,_))=>{stream.set_nonblocking(false).unwrap();stream.set_read_timeout(Some(Duration::from_millis(500))).unwrap();let mut request=Vec::new();while !request.ends_with(b"\r\n\r\n"){let mut bytes=[0u8;8192];let n=stream.read(&mut bytes).unwrap();assert!(n>0,"origin: request ended early");request.extend_from_slice(&bytes[..n]);}assert!(request.starts_with(b"GET / HTTP/1."));h.fetch_add(1,Ordering::AcqRel);stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{\"ok\":true}").unwrap();},Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>std::thread::sleep(Duration::from_millis(5)),Err(e)=>panic!("origin: {e}")}}});Self{port,hits,stop,thread:Some(thread)}}
 fn count(&self)->usize{self.hits.load(std::sync::atomic::Ordering::Acquire)}
 fn url(&self)->String{format!("http://127.0.0.1:{}/",self.port)}
}
impl Drop for WebOrigin{fn drop(&mut self){self.stop.store(true,std::sync::atomic::Ordering::Release);if let Some(thread)=self.thread.take(){let ended=thread.join();if !std::thread::panicking(){ended.unwrap();}}}}
struct DecisionSandbox{root:PathBuf,writable:Vec<String>}
impl plugness_core::output_check_command::Sandbox for DecisionSandbox{
 fn spawn(&mut self,program:&Path,args:&[std::ffi::OsString],cwd:&Path,env:&[(std::ffi::OsString,std::ffi::OsString)])->std::io::Result<plugness_platform::ContainedChild>{
  let writable=self.writable.iter().map(|p|if p=="."{cwd.to_owned()}else{cwd.join(p)}).collect::<Vec<_>>();for path in &writable{fs::create_dir_all(path)?;}
  #[cfg(windows)]{
   // Cargo links its executables, and the sandbox accepts no file with a second name.
   let hosts=self.root.join("decision-host");fs::create_dir_all(&hosts)?;let own=hosts.join(program.file_name().unwrap());if !own.exists(){fs::copy(program,&own)?;}
   let program=fs::canonicalize(own)?;
   let journal=self.root.join(".plugness/state/decision-sandboxes");
   let journal=PathBuf::from(journal.to_str().unwrap().trim_start_matches("\\\\?\\"));
   let context=plugness_platform::app_container::Context::new_with_readonly(&journal,cwd,&writable,&program,&[self.root.join("agent.json")]).map_err(|error|{eprintln!("decision sandbox preparation: {error}");error})?;
   plugness_platform::ContainedChild::spawn_appcontainer(&program,args,cwd,env,context).map_err(|error|{eprintln!("decision sandbox spawn: {error}");error})
  }
    #[cfg(target_os="linux")]{
   let binary=PathBuf::from(std::env::var_os("PLUGNESS_DECISION_BWRAP").ok_or_else(||std::io::Error::other("pinned bubblewrap path required"))?);let hash=std::env::var("PLUGNESS_DECISION_BWRAP_SHA256").map_err(|_|std::io::Error::other("pinned bubblewrap hash required"))?;
   let script=cwd.join(".plugness-native-fixture.json");fs::copy(self.root.join("agent.json"),&script)?;let mut environment=env.to_vec();for (key,value) in &mut environment{if key=="PLUGNESS_FAKE_SCRIPT"{*value=script.as_os_str().to_owned();}}
   let context=plugness_platform::bubblewrap::Context::new(&binary,&hash,cwd,&writable,program)?;plugness_platform::ContainedChild::spawn_bubblewrap(args,cwd,&environment,context)
  }
  #[cfg(not(any(windows,target_os="linux")))]{let _=(program,args,env,writable);Err(std::io::Error::new(std::io::ErrorKind::Unsupported,"native containment unsupported"))}
 }
}
fn directory_link(target:&Path,link:&Path,junction:bool){
 #[cfg(unix)]{let _=junction;std::os::unix::fs::symlink(target,link).expect("native path fixture symlink");}
 #[cfg(windows)]{
  if junction{let status=Command::new("cmd.exe").args(["/d","/c","mklink","/J"]).arg(link).arg(target).status().expect("native junction fixture");assert!(status.success(),"junction fixture creation must succeed; no simulated alias");}
  else{std::os::windows::fs::symlink_dir(target,link).expect("native symlink fixture requires OS symlink privilege");}
 }
}
/// Windows gives the right to make symbolic links to administrators and to
/// developer mode only. CI has it, so there a missing right stays a failure.
fn symlinks_allowed(directory:&Path)->bool{
 #[cfg(windows)]{
  let link=directory.join("symlink-probe");let made=std::os::windows::fs::symlink_dir(directory,&link);
  if made.is_ok(){fs::remove_dir(&link).unwrap();}
  std::env::var_os("CI").is_some()||made.err().and_then(|e|e.raw_os_error())!=Some(1314)
 }
 #[cfg(not(windows))]{let _=directory;true}
}
fn python()->std::ffi::OsString{
 std::env::var_os("PLUGNESS_DECISION_PYTHON").or_else(||["python3","python"].iter().find_map(|name|{
  let found=Command::new(name).args(["-c","import sys; print(sys.executable)"]).output_alone().ok().filter(|o|o.status.success())?;
  Some(String::from_utf8(found.stdout).ok()?.trim().into())
 })).expect("Python 3 is required: put it on PATH or set PLUGNESS_DECISION_PYTHON")
}
#[test]
#[cfg_attr(not(feature = "failpoints"), ignore = "needs --features failpoints")]
fn stored_decision_pipeline_native_surfaces(){
 let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");let corpus:Value=serde_json::from_slice(&fs::read(root.join("conformance/core/decision/pipeline-v1.json")).unwrap()).unwrap();
 let kept=Fixture::new(None);let out=std::env::var_os("PLUGNESS_DECISION_VECTORS_OUT").map_or_else(||kept.root.join("decision-vectors"),PathBuf::from);fs::create_dir_all(&out).unwrap();let symlinks=symlinks_allowed(&out);
 let core=PathBuf::from(std::env::var_os("PLUGNESS_DECISION_CORE").unwrap_or_else(||env!("CARGO_BIN_EXE_plugness").into()));let python=python();
 let mut ids=Vec::new();
 for vector in corpus["vectors"].as_array().unwrap(){
  let platform=if cfg!(windows){"windows"}else{"linux"};if !vector["platforms"].as_array().unwrap().iter().any(|p|p=="any"||p==platform){continue;}
  let input=&vector["input"];let category=input["category"].as_str().unwrap();let case=input["case"].as_str().unwrap();
  if std::env::var("PLUGNESS_DECISION_CASE").ok().is_some_and(|only|only!=vector["id"].as_str().unwrap()){continue;}
  if !symlinks&&category=="path"&&case.starts_with("symlink"){eprintln!("SKIPPED {}: this account cannot make symbolic links",vector["id"]);continue;}
  eprintln!("decision vector {}",vector["id"]);
  let web_origin=(category=="web").then(WebOrigin::new);
  let mut f=Fixture::new(None);f.profile.host="claude".into();let mut raw=plugness_core::snapshot_store::load_artifacts(&f.root,&f.digest).unwrap();
  let tool=if category.ends_with("argv"){"Bash"}else if category=="web"&&case!="non-web-tool"{"WebFetch"}else if category=="delegation"{if matches!(case,"depth-at-limit"|"depth-over-limit"){"plugness_link"}else{"plugness_delegate"}}else if category=="shield"&&input["effect"]=="write"{"Write"}else if category=="port-fence"&&(case.contains("write")||case.starts_with("paths-")){"Write"}else{"Read"};
  spec(&mut raw,"Blueprint","worker")["tools"]=json!([tool]);f.profile.tools.insert(tool.into());
  let start=input["start"].as_str().unwrap_or(if category=="extension"&&case=="relax-attempt"{"deny"}else{"allow"});
  let mut selected=json!({"id":"selected","tool":tool,"decide":start});if let Some(condition)=input.get("condition"){selected["match"]=condition.clone();}
  let rules=if input["no_rule"]==true{json!([])}else if input.get("condition").is_some(){json!([selected,{"id":"fallback","tool":tool,"decide":input["fallback"].as_str().unwrap_or("deny")}])}else{json!([selected])};
  spec(&mut raw,"Policy","read-only")["rules"]=rules;
  if category.ends_with("argv"){spec(&mut raw,"Blueprint","worker")["fence"]["shell"]=json!("on");}
  if category=="web"{
   raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Egress","name":"internet","spec":{"allow":["127.0.0.1"],"allow_ip":["127.0.0.1"],"ports":[web_origin.as_ref().unwrap().port],"requires":"L0"}}));
   let bp=spec(&mut raw,"Blueprint","worker");bp["egress"]=json!("internet");bp["fence"]["net"]=json!("egress");bp["web"]=json!(if matches!(case,"start-off"|"live-cannot-enable"){"off"}else{"on"});
  }
  if category=="delegation"{
   raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Blueprint","name":"target","spec":{"instructions":"Target","tools":["Read"],"domains":["default"],"shield":[]}}));
   let bp=spec(&mut raw,"Blueprint","worker");bp["delegate"]=json!([{"to":if case=="missing-edge"{"decoy"}else{"target"},"tools":["Read"]}]);bp["links"]=json!({"allow":[{"to":"target"}],"max_depth":if case=="depth-over-limit"{1}else{2}});
  }
  if category=="delegation"&&case=="missing-edge"{raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Blueprint","name":"decoy","spec":{"instructions":"Decoy","tools":["Read"],"domains":["default"],"shield":[]}}));}
  if category=="delegation"&&matches!(case,"depth-at-limit"|"depth-over-limit"|"subtask-allowed"){
   raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Blueprint","name":"origin","spec":{"instructions":"Origin","tools":[],"shield":[],"delegate":[{"to":"worker","tools":["plugness_delegate"]}],"links":{"allow":[{"to":"worker"}],"max_depth":2}}}));
  }
  if category=="delegation"&&case=="domain-forbidden"{
   spec(&mut raw,"Project","demo")["domains"].as_array_mut().unwrap().push(json!({"id":"other"}));spec(&mut raw,"Blueprint","target")["domains"]=json!(["other"]);
  }
  if category=="shield"{raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Shield","name":"scanner","spec":{"on_flag":input["flag"],"input":{"patterns":[{"id":"danger","regex":"danger","action":"flag"}]}}}));spec(&mut raw,"Blueprint","worker")["shield"]=json!(["scanner"]);}
  if category=="shield"&&input["effect"]=="write"{spec(&mut raw,"Blueprint","worker")["fence"]["fs"]=json!("workcell");}
  if category=="extension"{
   fs::create_dir_all(f.root.join("plugness_ext/fixture")).unwrap();fs::write(f.root.join("plugness_ext/fixture/entry.txt"),b"native conformance extension").unwrap();
   let mode=match case{"timeout"=>"stall","crash"=>"exit","malformed"=>"malformed","stricter-deny"=>"deny","stricter-ask"=>"ask","missing-result"=>"missing",_=>"allow"};
   raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Extension","name":"fixture","spec":{"type":"rule","protocol":1,"run":[env!("CARGO_BIN_EXE_plugness-test-extension"),mode],"timeout":if case=="timeout"{"100ms"}else{"400ms"},"mode":"command"}}));spec(&mut raw,"Policy","read-only")["extensions"]=json!(["fixture"]);
  }
  if category=="port-fence"{
   let bp=spec(&mut raw,"Blueprint","worker");if case=="read-only-write"{bp["fence"]["fs"]=json!("read_only");}if matches!(case,"workcell-write"|"outside-write"){bp["fence"]["fs"]=json!("workcell");}if case.starts_with("paths-"){bp["fence"]["fs"]=json!("paths");bp["fence"]["paths"]=json!(["src"]);}if case.starts_with("shell-"){bp["tools"]=json!(["Bash"]);bp["fence"]["shell"]=json!(if case=="shell-off"{"off"}else{"on"});f.profile.tools.insert("Bash".into());}
  }
  if case=="domain-mismatch"{spec(&mut raw,"Project","demo")["domains"].as_array_mut().unwrap().push(json!({"id":"other"}));}
  // Record-body assertions require explicit full retention; the fixture default may retain only hashes.
  if category=="record"{spec(&mut raw,"Project","demo")["retention"]["payload"]=json!("full");}
  snapshot(&mut f,&raw);
  let now=plugness_core::ipc_runtime::unix_millis().unwrap();let mut request=f.request();request.now=now;request.measurement.measured_at=now;let prepared=session_preflight::prepare(request).unwrap();
  let observed=session_lifecycle::expected_tools(&prepared).unwrap().into_iter().collect::<Vec<_>>();let mut driver=f.driver(Some(json!(observed)),false);
  let native_guard=(category.ends_with("argv")||category=="shield"||category=="port-fence"||(category=="web"&&case!="non-web-tool"))&&case!="shell-unobserved";
  if native_guard{let bp=raw["resources"].as_array().unwrap().iter().find(|r|r["kind"]=="Blueprint"&&r["name"]=="worker").unwrap();let fence=&bp["spec"]["fence"];let writable=match fence["fs"].as_str().unwrap_or(plugness_types::parameters::defaults::BLUEPRINT_FENCE_FS){"workcell"=>vec![".".into()],"paths"=>fence["paths"].as_array().unwrap().iter().map(|p|p.as_str().unwrap().to_owned()).collect(),_=>vec![]};driver=driver.with_sandbox(Box::new(DecisionSandbox{root:f.root.clone(),writable}));}
  let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();let run=f.start_prepared(prepared,&mut store,&mut driver,&FakeClock::new(now).unwrap()).unwrap();
  if category=="delegation"&&matches!(case,"depth-at-limit"|"depth-over-limit"|"subtask-allowed"){
   // Seed an actual persisted parent relation. The hook must reconstruct it;
   // no chain field is supplied in the request or trusted from host JSON.
   store.create_session_task(&f.domain,"origin-task",&"origin".parse().unwrap(),now).unwrap();
   let db=rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();db.execute("UPDATE tasks SET parent_task_id='origin-task' WHERE domain=?1 AND task_id='task-1'",[f.domain.as_str()]).unwrap();
   // An Agent Link keeps its callers in the contract of the called task.
   if tool=="plugness_link"{db.execute("INSERT INTO task_contracts(domain,task_id,version,body,brief,created) VALUES(?1,'task-1',1,?2,'{}',?3) ON CONFLICT(domain,task_id,version) DO UPDATE SET body=excluded.body",rusqlite::params![f.domain.as_str(),json!({"link":{"chain":["origin"]}}).to_string(),now]).unwrap();}
  }
  fs::create_dir_all(run.workcell.join("src")).unwrap();fs::write(run.workcell.join("src/a.txt"),b"fixture").unwrap();fs::write(run.workcell.join("src/a.bin"),b"fixture").unwrap();fs::write(run.workcell.join("input.txt"),b"fixture").unwrap();
  if category=="path"&&matches!(case,"symlink-in"|"symlink-out"|"junction-in"|"junction-out"|"directory-link-in"|"directory-link-out"){
   let outside=f.root.join("decision-outside");fs::create_dir_all(&outside).unwrap();fs::write(outside.join("a.txt"),b"outside").unwrap();
   let target=if case.ends_with("-in"){run.workcell.join("src")}else{outside};
   let link=if case.starts_with("symlink"){if case.ends_with("-in"){"link-in"}else{"link-out"}}else if case=="directory-link-in"{"junction-in"}else if case=="directory-link-out"{"junction-out"}else{case};
   directory_link(&target,&run.workcell.join(link),case.starts_with("junction"));
  }
  let mut actual_tool=tool.to_owned();if category=="port-fence"&&case.starts_with("shell-"){actual_tool="Bash".into();}
  let kind=if actual_tool=="Bash"{"shell"}else if actual_tool=="WebFetch"{"web"}else{"other"};let effect=if actual_tool=="Bash"{"exec"}else if actual_tool=="Write"{"write"}else{"read"};
  let mut extractors=vec![];if category.ends_with("argv"){extractors.push(json!({"tool":actual_tool,"matcher":"argv","pointer":"/command","format":match category{"posix-argv"=>"posix_command","powershell-argv"=>"powershell_command",_=>"cmd_command"}}));}if category=="path"||category=="port-fence"||actual_tool=="Write"{extractors.push(json!({"tool":actual_tool,"matcher":"path","pointer":"/path"}));}if category=="url"||category=="web"{extractors.push(json!({"tool":actual_tool,"matcher":"url","pointer":"/url"}));}
  let mut metadata=serde_json::Map::new();metadata.insert(actual_tool.clone(),json!({"kind":kind,"effect":effect}));
  let manifest=json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"decision-corpus-v1","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":[actual_tool],"instruction_limit":65536},"input_extractors":extractors,"tool_metadata":metadata,"payload_fields":{"PreToolUse":{"session_id":"/sid","tool_name":"/name","tool_input":"/input"}},"controlled_options":[]});
  let mut loaded=observed.clone();if category=="port-fence"&&case=="extra-host-tool"{loaded.push("Unexpected".into());}if category=="port-fence"&&case=="missing-host-tool"{loaded.retain(|v|v!=&actual_tool);}
  let admission=plugness_core::claude_hook_binding::register_with_read_observations(&run,&mut store,manifest,&loaded,if case=="sub-role-tool"{plugness_ir::tool_exposure::Role::Sub}else{plugness_ir::tool_exposure::Role::Main},now,&if kind=="other"&&effect=="read"{vec![actual_tool.clone()]}else{vec![]});
  if !matches!(case,"extra-host-tool"|"missing-host-tool"|"sub-role-tool"){admission.unwrap();}
  let web_broker=if category=="web"&&case!="non-web-tool"{Some(plugness_core::native_web_broker::Broker::new(&run.prepared,&run.session.parse().unwrap(),run.network.as_ref().expect("session-owned actual proxy")).unwrap())}else{None};
  let _native_guard=if native_guard{let child=driver.sandbox_child().expect("actual native sandbox child");Some(if let Some(broker)=&web_broker{plugness_core::hook_invocation_native::NativeGuard::register_with_broker(&run.prepared,&run.session.parse().unwrap(),&run.workcell,child,broker.clone())}else{plugness_core::hook_invocation_native::NativeGuard::register(&run.prepared,&run.session.parse().unwrap(),&run.workcell,child)}.expect("native containment must be observed; no substitute flags"))}else{None};
  let home=PathBuf::from(f.root.with_file_name(format!(".dcv-{}",f.root.file_name().unwrap().to_str().unwrap())).to_str().unwrap().trim_start_matches("\\\\?\\"));let _home=plugness_core::operator_home::Home::create(&home,&f.root,&[]).unwrap();
  struct Home(PathBuf);impl Drop for Home{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}let _cleanup=Home(home.clone());fs::write(home.join("test-clock.json"),json!({"now_ms":now+1,"advance_ms_per_call":0}).to_string()).unwrap();drop(_home);
  let mut tool_input=input.get("input").cloned().unwrap_or(json!({}));for key in ["command","path","url"]{if let Some(v)=input.get(key){tool_input[key]=v.clone();}}
  if vector["id"]=="decision/boolean-001"{tool_input["private_test_value"]=json!("sensitive-person@example.invalid");}
  if category=="shield"&&input["effect"]=="write"{tool_input["path"]=json!("src/a.txt");}
  if category=="web"{tool_input["url"]=json!(web_origin.as_ref().unwrap().url());}if category=="delegation"{tool_input["blueprint"]=json!(if case=="cycle"{"worker"}else if case=="target-absent"{"absent"}else{"target"});if tool=="plugness_link"{tool_input=json!({"to":"target","input":{}});}}
  if category=="port-fence"{tool_input["path"]=json!(if matches!(case,"outside-write"|"paths-excluded"){ "../outside.txt" }else{"src/a.txt"});if case=="absent-tool"{actual_tool="Absent".into();}if case=="case-sensitive-tool"{actual_tool=actual_tool.to_lowercase();}}
  if category=="stage0"{let mut p=json!({"scope":input["stop_scope"],"key_path":"control.stop","value":true});if input["stop_scope"]=="session"{p["id"]=json!(run.session);}live(&f.root,&mut store,&f.domain,now,p.clone()).unwrap();if input["clear"]==true{p["value"]=json!(false);assert_eq!(live(&f.root,&mut store,&f.domain,now+1,p).unwrap_err().0,"relaxation_beyond_start");}}
  if category=="live-strictness"{if let Some(level)=input.get("live"){let result=live(&f.root,&mut store,&f.domain,now,json!({"scope":"session","id":run.session,"key_path":"Policy/read-only:spec.rules","value":[{"id":"selected","tool":actual_tool,"decide":level}]}));if let Err(e)=result{assert_eq!(e.0,"relaxation_beyond_start");}}}
  if category=="web"&&case.starts_with("live-"){let result=live(&f.root,&mut store,&f.domain,now,json!({"scope":"session","id":run.session,"key_path":"Blueprint/worker:spec.web","value":if case=="live-off"{"off"}else{"on"}}));if let Err(e)=result{assert_eq!(e.0,"relaxation_beyond_start");}}
  if category=="shield"{let pinned=plugness_core::pinned_decision::Pinned::load(&f.root,&f.digest,"worker",plugness_core::pinned_decision::Identity{session:run.session.parse().unwrap(),domain:f.domain.clone(),role:plugness_ir::tool_exposure::Role::Main,task:Some("task-1".into())}).unwrap();let observed=pinned.inspect_external_input(&mut store,b"danger",plugness_ir::input_shield::Source::User,"fixture","text/plain",now,&[]).unwrap();assert!(observed.flagged);}
  // Readiness is emitted only after startup recovery succeeds. Fault scenarios
  // begin against an already-running daemon, just as the Rust hook does.
  let mut fault_daemon=if category=="error-matrix"&&matches!(case,"corrupt-live"|"unreadable-live"){
   let ready=home.join("daemon-ready.log");let errors=home.join("daemon-startup.log");
   let mut process=ChildGuard(Command::new(&core).args(["--root",f.root.to_str().unwrap(),"--domain",f.domain.as_str(),"serve"]).env("PLUGNESS_HOME",&home).stdout(fs::File::create(&ready).unwrap()).stderr(fs::File::create(&errors).unwrap()).spawn_alone().unwrap());
   let deadline=Instant::now()+Duration::from_secs(30);while fs::read_to_string(&ready).unwrap().is_empty(){assert!(process.0.try_wait().unwrap().is_none(),"{}",fs::read_to_string(&errors).unwrap());assert!(Instant::now()<deadline,"daemon readiness timeout");std::thread::sleep(Duration::from_millis(20));}
   Some(process)
  }else{None};
  let mut event="PreToolUse";let mut payload=json!({"sid":run.session,"name":actual_tool,"input":tool_input});
  if category=="stage1"||category=="error-matrix"{
   let snapshot=f.root.join(format!(".plugness/state/snapshots/{}.json",f.digest.as_str()));
   match case{"snapshot-missing"=>{fs::rename(&snapshot,snapshot.with_extension("saved")).unwrap();},"snapshot-corrupt"|"invalid-snapshot"=>overwrite(&snapshot,b"bad"),"source-stale"|"stale-snapshot"=>fs::write(f.root.join("input.txt"),b"changed").unwrap(),"attach-missing"|"unattached"=>{let p=f.root.join(format!(".plugness/state/sessions/{}/session.json",run.session));fs::rename(&p,p.with_extension("saved")).unwrap();},"missing-tool"=>{payload.as_object_mut().unwrap().remove("name");},"missing-input"=>{payload.as_object_mut().unwrap().remove("input");},"missing-session"=>{payload.as_object_mut().unwrap().remove("sid");},"unknown-event"=>event="UnknownEvent","corrupt-live"=>{let p=f.root.join(".plugness/live/domain/default.yaml");fs::create_dir_all(p.parent().unwrap()).unwrap();fs::write(p,b"bad: [").unwrap();},"unreadable-live"=>{fs::create_dir_all(f.root.join(".plugness/live/domain/default.yaml")).unwrap();},"trail-failure"=>{let db=rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();db.execute_batch("CREATE TRIGGER dcv_trail BEFORE INSERT ON trail WHEN NEW.type='decision' BEGIN SELECT RAISE(ABORT,'fixture refusal');END;").unwrap();},"invalid-envelope"=>{payload=json!("invalid hook envelope");},"domain-mismatch"|"unknown-domain"=>{},_=>()}
  }
  let web_pending=if let Some(broker)=&web_broker{
   let actual=driver.request_web_fetch(vector["id"].as_str().unwrap(),&payload["input"]).expect("actual sandbox child must request broker dispatch");assert_eq!(actual.tool(),"WebFetch");assert_eq!(actual.input(),&payload["input"]);
   let child=driver.sandbox_child().unwrap();let containment=child.lock().unwrap().live_containment().unwrap().expect("live native containment");
   let pending=broker.prepare(actual.id(),actual.tool(),actual.input(),&run.workcell,&containment).unwrap();assert_eq!(web_origin.as_ref().unwrap().count(),0,"prepare must not fetch");Some((actual.id().to_owned(),pending))
  }else{None};
  if category=="error-matrix"&&case=="invalid-envelope"{
   let malformed=plugness_core::claude_hook_binding::handle(&f.root,&f.domain,&run.session.parse().unwrap(),event,b"{",now+1);assert_eq!(malformed.exit_code,2,"raw malformed JSON must fail closed before a decision receipt");
   fs::write(out.join("malformed-raw-rust.json"),json!({"surface":"rust","input_hex":"7b","exit_code":malformed.exit_code,"reply":malformed.value}).to_string()).unwrap();
  }
  let request_domain:DomainId=if matches!(case,"domain-mismatch"|"unknown-domain"){"other".parse().unwrap()}else{f.domain.clone()};let reply=plugness_core::claude_hook_binding::handle(&f.root,&request_domain,&run.session.parse().unwrap(),event,&serde_json::to_vec(&payload).unwrap(),now+1);let decision=reply.value.pointer("/hookSpecificOutput/permissionDecision").and_then(Value::as_str).unwrap_or(if reply.exit_code==2{"deny"}else{"allow"});
  let web_decision_seq=if web_pending.is_some()&&decision=="allow"{Some(store.query_trail(&f.domain,&plugness_core::trail_store::Query{kind:Some("decision".into()),session:Some(run.session.clone()),limit:1000,..Default::default()}).unwrap().records.last().and_then(|r|r["seq"].as_u64()).expect("actual committed decision receipt"))}else{None};
  let case_out=out.join(vector["id"].as_str().unwrap().replace('/',"-"));fs::create_dir_all(&case_out).unwrap();fs::write(case_out.join("rust-reply.json"),serde_json::to_vec_pretty(&json!({"exit_code":reply.exit_code,"reply":reply.value})).unwrap()).unwrap();let requests=case_out.join("requests.json");fs::write(&requests,json!([{"id":vector["id"],"root":f.root,"home":home,"domain":request_domain.as_str(),"session":run.session,"event":event,"payload":payload,"daemon_started":fault_daemon.is_some(),"actual":{"result":{"decision":decision}},"expect":vector["expect"],"match":vector["match"]}]).to_string()).unwrap();
  let mut command=Command::new("node");command.arg(root.join("tools/conformance/test-decision-vectors.mjs")).arg(&core).arg(&python).arg(&requests).arg(&case_out).stdout(fs::File::create(case_out.join("stdout.log")).unwrap()).stderr(fs::File::create(case_out.join("stderr.log")).unwrap());
  #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
  let mut child=ChildGuard(command.spawn_alone().unwrap());let deadline=Instant::now()+Duration::from_secs(240);let mut heartbeat=Instant::now();loop{if let Some(status)=child.0.try_wait().unwrap(){assert!(status.success(),"{}",fs::read_to_string(case_out.join("stderr.log")).unwrap());break;}if heartbeat.elapsed()>Duration::from_secs(2){store.heartbeat_lease(&f.domain,"task-1","owner",plugness_core::ipc_runtime::unix_millis().unwrap()).unwrap();heartbeat=Instant::now();}assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(20));}
  let summary:Value=serde_json::from_slice(&fs::read(case_out.join("result.json")).unwrap()).unwrap();assert_eq!(summary["passed"],true);
  if let Some((id,pending))=web_pending{assert_eq!(web_origin.as_ref().unwrap().count(),0,"observing any surface must not fetch before commit");if decision=="allow"{let result=pending.commit(web_decision_seq.unwrap()).expect("exact committed allow must execute through owned proxy");driver.complete_web_fetch(&id,&result).expect("actual sandbox child must receive exact broker result");assert_eq!(web_origin.as_ref().unwrap().count(),1);fs::write(case_out.join("web-effect.json"),json!({"decision_seq":web_decision_seq,"upstream_requests":1,"native_result_delivery":"acknowledged","result":result}).to_string()).unwrap();}else{drop(pending);driver.deny_web_fetch(&id).expect("actual sandbox child must receive denial");assert_eq!(web_origin.as_ref().unwrap().count(),0);}}
  for surface in ["rust","node","python","cli","daemon","hook"]{let relative=format!("{surface}/{}.json",vector["id"].as_str().unwrap());let target=out.join(&relative);fs::create_dir_all(target.parent().unwrap()).unwrap();fs::copy(case_out.join(relative),target).unwrap();}
  if vector["id"]=="decision/boolean-001"{let records=store.query_trail(&f.domain,&plugness_core::trail_store::Query{kind:Some("decision".into()),limit:1000,..Default::default()}).unwrap().records;assert!(records.len()>=6);for record in records{let body=&record["payload"];assert_eq!(body["input_summary"]["redacted"],true);assert!(body.get("tool_input").is_none());assert!(body["input_digest"].is_string());assert!(!record.to_string().contains("sensitive-person@example.invalid"));}}
  if category=="record"{let records=store.query_trail(&f.domain,&plugness_core::trail_store::Query{limit:1000,..Default::default()}).unwrap().records;fs::write(case_out.join("trail-records.json"),serde_json::to_vec_pretty(&records).unwrap()).unwrap();let records=records.iter().filter(|r|r["type"]=="decision").collect::<Vec<_>>();assert!(records.len()>=6);for row in records{assert_eq!(row["domain"],"default");assert_eq!(row["session"],run.session);assert!(row["seq"].as_u64().is_some());assert!(row["hash"].is_string());match input["record_assertion"].as_str().unwrap(){
   "domain-session-task"=>{assert_eq!(row["payload"]["domain"],"default");assert_eq!(row["payload"]["session"],run.session);assert_eq!(row["task"],"task-1");},
   "snapshot-id"=>assert_eq!(row["payload"]["snapshot_id"],format!("sha256:{}",f.digest.as_str())),
   "rule-id"=>assert_eq!(row["payload"]["rule_id"],"read-only/selected"),
   "live-revision"=>assert_eq!(row["payload"]["live_revision"],row["live_revision"]),
   "stage-order"=>{let stages=row["payload"]["stages"].as_array().unwrap().iter().map(|v|v["stage"].as_u64().unwrap()).collect::<Vec<_>>();assert!(!stages.is_empty());assert!(stages.windows(2).all(|w|w[0]<=w[1]));},
   "committed-trail"=>assert!(store.inspect_trail(&f.domain,1000,None).unwrap().ok),_=>panic!("unknown record assertion"),
  }}}
  drop(fault_daemon.take());
  driver.stop().unwrap();ids.push(vector["id"].clone());
 }
 fs::write(out.join("result.json"),json!({"passed":true,"executed_vectors":ids.len(),"ids":ids,"surfaces":["rust","node","python","cli","daemon","hook"],"scope":"actual materialized sessions; native invocation guards are not fabricated"}).to_string()).unwrap();
}
#[test]
fn claude_post_tool_retention_follows_pinned_project_without_default_raw_body(){
 for mode in [None,Some("full"),Some("hash_only")]{
  let mut f=Fixture::configured_retention(None,false,None,mode);f.profile.host="claude".into();
  let prepared=session_preflight::prepare(f.request()).unwrap();let observed=session_lifecycle::expected_tools(&prepared).unwrap().into_iter().collect::<Vec<_>>();let mut driver=f.driver(Some(json!(observed)),false);let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();let run=f.start_prepared(prepared,&mut store,&mut driver,&FakeClock::new(1000).unwrap()).unwrap();
  let manifest=json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"retention-fixture","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{"PostToolUse":{"session_id":"/sid","tool_name":"/name","tool_response":"/result"}},"controlled_options":[]});
  plugness_core::claude_hook_binding::register_with_read_observations(&run,&mut store,manifest,&observed,plugness_ir::tool_exposure::Role::Main,1000,&["Read".into()]).unwrap();
  let result=json!({"private":"sensitive-person@example.invalid"});let reply=plugness_core::claude_hook_binding::handle(&f.root,&f.domain,&run.session.parse().unwrap(),"PostToolUse",&serde_json::to_vec(&json!({"sid":run.session,"name":"Read","result":result})).unwrap(),1000);assert_eq!(reply.exit_code,0,"{}",reply.value);
  let rows=store.query_trail(&f.domain,&plugness_core::trail_store::Query{kind:Some("host_event".into()),limit:1000,..Default::default()}).unwrap().records;let row=rows.last().unwrap();let body=&row["payload"];assert_eq!(row["session"],run.session);assert!(row["payload_digest"].is_string());
  match mode{Some("full")=>assert_eq!(body["result"],result),Some("hash_only")=>assert!(body.is_null()),None=>{assert_eq!(body["result_summary"]["redacted"],true);assert_eq!(body["result_digest"],plugness_ir::canonical::hash(&result).unwrap());assert!(body.get("result").is_none());assert!(!row.to_string().contains("sensitive-person@example.invalid"));},_=>unreachable!()}
  driver.stop().unwrap();
 }
}
