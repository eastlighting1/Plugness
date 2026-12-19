//! Stored native hook fail-closed vectors, executed against protected admitted fixtures.
use plugness_platform::SpawnAlone;
use super::*;
use serde_json::Value;
use std::path::Path;
fn overwrite(path:&Path,bytes:&[u8]) {
    #[cfg(windows)] if path.is_file(){let mut permissions=fs::metadata(path).unwrap().permissions();permissions.set_readonly(false);fs::set_permissions(path,permissions).unwrap();}
    fs::write(path,bytes).unwrap();
}
fn output(value:&Value,exit:i32)->Value {
    let reason=value.pointer("/hookSpecificOutput/permissionDecisionReason").or_else(||value.get("reason")).and_then(Value::as_str);
    let decision=value.pointer("/hookSpecificOutput/permissionDecision").and_then(Value::as_str).unwrap_or(if exit==0{"allow"}else{"deny"});
    json!({"result":{"decision":decision,"exit":exit,"prefix":reason.and_then(|r|r.split_whitespace().next()).filter(|r|r.starts_with("PLG-"))}})
}
#[test]
#[cfg_attr(not(feature = "failpoints"), ignore = "needs --features failpoints")]
fn stored_hook_vectors_native_surfaces(){
    assert!(plugness_core::failpoints::enabled(),"native hook corpus needs test-support build");
    let corpus=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance/core/hook/hook-v1.json");
    let doc:Value=serde_json::from_slice(&fs::read(corpus).unwrap()).unwrap();
    let out=std::env::var_os("PLUGNESS_HOOK_VECTORS_OUT").map(PathBuf::from);
    let core=std::env::var_os("PLUGNESS_HOOK_CORE").map(PathBuf::from).unwrap_or_else(||env!("CARGO_BIN_EXE_plugness").into());
    let mut executed=Vec::new();
    for vector in doc["vectors"].as_array().unwrap(){
      let scenario=vector["input"]["scenario"].as_str().unwrap();
      if std::env::var("PLUGNESS_HOOK_CASE").ok().is_some_and(|only|only!=scenario){continue;}
      for surface in ["cli","daemon","hook"] {
        if matches!(scenario,"first-attach"|"second-call") {
            let carrier=Fixture::new(None);let result=carrier.root.join("headless-result.json");
            // PrivateDirectory accepts ordinary local paths, not canonicalize's
            // Windows verbatim spelling. Keep the same directory identity.
            let home=PathBuf::from(carrier.root.join("headless-home").to_str().unwrap().trim_start_matches("\\\\?\\"));
            let mut worker=Command::new(std::env::current_exe().unwrap());
            worker.args(["--exact","conformance_cases::hook_vectors::host_origin_bootstrap_worker","--ignored","--nocapture"])
                .env("CNF_HEADLESS_RESULT",&result).env("CNF_HEADLESS_HOME",&home).env("CNF_HEADLESS_CORE",&core)
                .env("CNF_HEADLESS_SURFACE",surface).env("CNF_HEADLESS_SCENARIO",scenario).env("PLUGNESS_HOME",&home)
                .env_remove("PLUGNESS_ROOT").env_remove("PLUGNESS_SESSION").env_remove("PLUGNESS_DOMAIN");
            #[cfg(windows)]{use std::os::windows::process::CommandExt;worker.creation_flags(0x08000000);}
            let result_process=worker.output_alone().unwrap();assert!(result_process.status.success(),"{}",String::from_utf8_lossy(&result_process.stderr));
            let actual:Value=serde_json::from_slice(&fs::read(result).unwrap()).unwrap();assert_eq!(actual,vector["expect"],"{} {surface}",vector["id"]);
            if let Some(out)=&out{let p=out.join(surface).join(format!("{}.json",vector["id"].as_str().unwrap()));fs::create_dir_all(p.parent().unwrap()).unwrap();fs::write(p,serde_json::to_vec_pretty(&actual).unwrap()).unwrap();}
            continue;
        }
        let mut f=Fixture::new(None);f.profile.host="claude".into();
        if scenario=="observe-open" {
            let mut raw=plugness_core::snapshot_store::load_artifacts(&f.root,&f.digest).unwrap();
            for r in raw["resources"].as_array_mut().unwrap(){if r["kind"]=="Project"{r["spec"]["hooks"]["observe_fail_open"]=json!(true);}}
            let candidate=snapshot::candidate(&raw).unwrap();let metadata=fs::metadata(f.root.join("input.txt")).unwrap();let stamps=BTreeMap::from([("input.txt".into(),snapshot::FileStamp{size:metadata.len(),mtime_ms:metadata.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64})]);let artifacts=Artifacts::from_candidate(candidate,&stamps).unwrap();snapshot_publication::publish(&f.root,&artifacts).unwrap();f.digest=artifacts.digest().clone();
        }
        let observed=f.tools().into_iter().collect::<Vec<_>>();let mut driver=f.driver(Some(json!(observed)),false);
        let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();let run=f.start(&mut store,&mut driver,&FakeClock::new(1000).unwrap()).unwrap();
        let manifest=json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"stored-hook-v1","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{"PreToolUse":{"session_id":"/sid","tool_name":"/name","tool_input":"/input"},"SessionStart":{"session_id":"/sid"},"PostToolUse":{"session_id":"/sid","tool_name":"/name","tool_response":"/response"}},"controlled_options":[]});
        plugness_core::claude_hook_binding::register_with_read_observations(&run,&mut store,manifest,&observed,plugness_ir::tool_exposure::Role::Main,1000,&["Read".into()]).unwrap();
        let home_path=PathBuf::from(f.root.with_file_name(format!(".hcv-{}",f.root.file_name().unwrap().to_str().unwrap())).to_str().unwrap().trim_start_matches("\\\\?\\"));
        struct Cleanup(PathBuf);impl Drop for Cleanup{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
        let _cleanup=Cleanup(home_path.clone());
        // Release the protected directory handles before cleanup on Windows.
        let _home=plugness_core::operator_home::Home::create(&home_path,&f.root,&[]).unwrap();
        fs::write(home_path.join("test-clock.json"),json!({"now_ms":1001,"advance_ms_per_call":0}).to_string()).unwrap();
        let session_dir=f.root.join(format!(".plugness/state/sessions/{}",run.session));
        let snapshot_path=f.root.join(format!(".plugness/state/snapshots/{}.json",f.digest.as_str()));
        let mut event="PreToolUse";let mut bytes=json!({"sid":run.session,"name":"Read","input":{}}).to_string().into_bytes();
        let mut db_saved=None;
        match scenario {
            "invalid-input"=>bytes=b"{".to_vec(),
            "unknown-event"=>event="UnknownEvent",
            "timeout"|"panic"=>{let private=plugness_platform::PrivateDirectory::open(&home_path).unwrap();private.create_file("failpoints.json").unwrap().write_all(json!({"FP-HOOK-PANIC":{"action":if scenario=="timeout"{"delay(5000)"}else{"error(panic)"},"nth":1}}).to_string().as_bytes()).unwrap();},
            "unreachable-failed"|"prefix-unreachable"=>{drop(store);let path=f.root.join(plugness_core::sqlite_store::PATH);let saved=path.with_extension("hcv-saved");fs::rename(&path,&saved).unwrap();fs::create_dir(&path).unwrap();db_saved=Some((path,saved));},
            "snapshot-invalid"|"prefix-snapshot"|"parallel-deny"=>overwrite(&snapshot_path,b"invalid"),
            "snapshot-stale"|"prefix-stale"=>fs::write(f.root.join("input.txt"),b"changed source bytes").unwrap(),
            "live-corrupt"=>{let p=f.root.join(".plugness/live/domain/default.yaml");fs::create_dir_all(p.parent().unwrap()).unwrap();overwrite(&p,b"not: [valid");},
            "live-unreadable"=>{let p=f.root.join(".plugness/live/domain/default.yaml");fs::create_dir_all(&p).unwrap();},
            "trail-failed"=>{let db=rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();db.execute_batch("CREATE TRIGGER hcv_deny_decision BEFORE INSERT ON trail WHEN NEW.type='decision' BEGIN SELECT RAISE(ABORT,'fixture write refusal'); END;").unwrap();},
            "level-below"=>{let p=session_dir.join("session.json");let mut record:Value=serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();record["fingerprint"]["measured_levels"]=json!({"POL":"L0","FNC":"L0","EGR":"L0"});record["fingerprint_sha256"]=json!(plugness_ir::canonical::hash(&record["fingerprint"]).unwrap());overwrite(&p,&serde_json::to_vec(&record).unwrap());},
            "not-attached"|"prefix-unattached"=>{let p=session_dir.join("session.json");fs::rename(&p,session_dir.join("session.absent.json")).unwrap();},
            "observe-open"|"observe-closed"=>{event="PostToolUse";bytes=json!({"sid":run.session,"name":"Read","response":"observed body"}).to_string().into_bytes();let db=rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();db.execute_batch("CREATE TRIGGER hcv_deny_observation BEFORE INSERT ON trail WHEN NEW.type='host_event' AND NEW.actor='host' BEGIN SELECT RAISE(ABORT,'fixture observation refusal'); END;").unwrap();},
            _=>(),
        }
        let mut daemon=None;
        if surface=="daemon"&&!matches!(scenario,"unreachable-failed"|"unreachable-success"|"prefix-unreachable") {
            let mut command=Command::new(std::env::current_exe().unwrap());command.args(["--exact","conformance_cases::conformance_daemon_worker","--ignored","--nocapture"]).env("CNF_ROOT",&f.root).env("CNF_HOME",&home_path).env("PLUGNESS_HOME",&home_path).stdout(Stdio::null()).stderr(Stdio::null());
            #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
            let mut child=ChildGuard(command.spawn_alone().unwrap());let deadline=Instant::now()+Duration::from_secs(5);while !home_path.join("ready").exists(){assert!(Instant::now()<deadline);assert!(child.0.try_wait().unwrap().is_none());std::thread::sleep(Duration::from_millis(10));}daemon=Some(child);
        }
        let invoke=||{
            let mut command=Command::new(&core);command.args(["hook","claude",event]).env("PLUGNESS_ROOT",&f.root).env("PLUGNESS_SESSION",&run.session).env("PLUGNESS_HOME",&home_path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            if scenario=="no-domain"{command.env_remove("PLUGNESS_DOMAIN");}else{command.env("PLUGNESS_DOMAIN","default");}
            #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
            let mut child=command.spawn_alone().unwrap();child.stdin.take().unwrap().write_all(&bytes).unwrap();let result=child.wait_with_output().unwrap();let value:Value=serde_json::from_slice(&result.stdout).unwrap_or_else(|_|panic!("{} {surface}: {}",vector["id"],String::from_utf8_lossy(&result.stderr)));
            let actual=output(&value,result.status.code().unwrap());
            assert_eq!(actual,vector["expect"],"{} {surface}: raw reply {value}; stderr {}",vector["id"],String::from_utf8_lossy(&result.stderr));
            actual
        };
        let started=Instant::now();let actual=invoke();assert_eq!(actual,vector["expect"],"{} {surface}",vector["id"]);
        if scenario=="timeout"{assert!(started.elapsed()<Duration::from_millis(4000),"the hook waited for its delayed handler (5 s)");}
        if scenario.starts_with("parallel-"){std::thread::scope(|scope|{let calls=(0..8).map(|_|scope.spawn(&invoke)).collect::<Vec<_>>();for call in calls{assert_eq!(call.join().unwrap(),actual);}});}
        if matches!(scenario,"snapshot-invalid"|"snapshot-stale"|"level-below"|"no-domain"|"not-attached"){assert_eq!(invoke(),actual,"persistent fail-closed state");}
        if matches!(scenario,"observe-open"|"observe-closed"){let mut audit=Store::open(&f.root,&f.domain,Default::default()).unwrap();let records=audit.query_trail(&f.domain,&plugness_core::trail_store::Query{limit:1000,..Default::default()}).unwrap();assert_eq!(records.records.iter().filter(|r|r["payload"]["event"]=="hook_observe_failed").count(),1);}
        drop(daemon);
        if let Some((path,saved))=db_saved{fs::remove_dir(path).unwrap();fs::rename(saved,f.root.join(plugness_core::sqlite_store::PATH)).unwrap();}
        driver.stop().unwrap();
        if let Some(out)=&out{let p=out.join(surface).join(format!("{}.json",vector["id"].as_str().unwrap()));fs::create_dir_all(p.parent().unwrap()).unwrap();fs::write(p,serde_json::to_vec_pretty(&actual).unwrap()).unwrap();}
      }
      executed.push(vector["id"].clone());
    }
    if let Some(out)=out{fs::create_dir_all(&out).unwrap();fs::write(out.join("result.json"),json!({"passed":true,"executed_vectors":executed.len(),"ids":executed,"surfaces":["cli","daemon","hook"],"scope":"native test-support process failures and real admitted fixtures; no vendor claim"}).to_string()).unwrap();}
}

/// The actual first command runs in an isolated native test worker so its
/// compiled Observer cannot leak into other vectors. Reentry uses the core CLI.
#[test]
#[ignore="native first-hook worker, dispatched only by stored hook corpus"]
fn host_origin_bootstrap_worker(){
    use plugness_core::{claude_headless,session_driver::StartContext};
    struct State{prepared:session_preflight::Prepared,evidence:plugness_core::host_probe::HostEvidence,manifest:Value,loaded:Vec<String>}
    struct Observer(std::sync::Mutex<Option<State>>);
    impl claude_headless::Observer for Observer{
        fn with_admission(&self,root:&Path,event:&str,payload:&Value,attach:&mut dyn FnMut(claude_headless::Admission<'_>)->Result<(),&'static str>)->Result<(),&'static str>{
            let state=self.0.lock().map_err(|_|"fixture_observer_lock")?.take().ok_or("fixture_observer_reused")?;
            if event!="SessionStart"||payload["sid"]!="fake-thread"||root.canonicalize().ok()!=state.prepared.root().canonicalize().ok(){return Err("fixture_observer_binding")}
            let hashes=BTreeMap::new();
            attach(claude_headless::Admission{prepared:state.prepared,evidence:&state.evidence,
                fingerprint:fingerprint::Input{plugness_version:Some("0.1.0"),driver_version:Some("1.0.0"),extension_code_hashes:Some(&hashes),live_revision_at_start:Some(0),workcell:Some(fingerprint::Workcell{mode:"none",base_commit:"none"}),launched_by:Some(fingerprint::LaunchedBy::Host),..Default::default()},
                manifest:state.manifest,loaded:&state.loaded,non_network_reads:&["Read".into()],session:"fake-thread",attempt:"host-attempt",clock:1000})
        }
    }
    let result_path=PathBuf::from(std::env::var_os("CNF_HEADLESS_RESULT").unwrap());
    let home=PathBuf::from(std::env::var_os("CNF_HEADLESS_HOME").unwrap());
    let core=PathBuf::from(std::env::var_os("CNF_HEADLESS_CORE").unwrap());
    let surface=std::env::var("CNF_HEADLESS_SURFACE").unwrap();let scenario=std::env::var("CNF_HEADLESS_SCENARIO").unwrap();
    let mut f=Fixture::new(None);f.profile.host="claude".into();
    let manifest=json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"native-headless-fixture-1","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"mechanisms":{"EGR":["fixture_approval"],"FNC":["fixture_approval"],"POL":["fixture_approval"]},"hook_timeout":"none","tools":f.tools(),"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{"PreToolUse":{"session_id":"/sid","tool_name":"/name","tool_input":"/input"},"SessionStart":{"session_id":"/sid"}},"controlled_options":[]});
    let evidence=crate::launcher_bridge::headless_evidence(&mut f,&manifest);
    let prepared=session_preflight::prepare(f.request()).unwrap();
    let expected=session_lifecycle::expected_tools(&prepared).unwrap();
    let mut driver=f.driver(Some(json!(expected)),false);
    let host_directory=f.root.join("native-headless-host");fs::create_dir(&host_directory).unwrap();
    driver.start(&StartContext{session_id:"fake-thread",workcell:&f.root,host_directory:&host_directory,brief:"native first-hook fixture",resume_session:None}).unwrap();
    assert_eq!(driver.host_session_id(),Some("fake-thread"),"hook session must come from actual native thread response");
    let loaded=driver.loaded_tools(Duration::from_secs(3)).unwrap().into_iter().collect::<Vec<_>>();
    assert_eq!(loaded.iter().collect::<std::collections::BTreeSet<_>>(),expected.iter().collect());
    assert!(plugness_core::session_record::read(&f.root,&f.domain,&"fake-thread".parse().unwrap()).is_err());
    claude_headless::install(Box::new(Observer(std::sync::Mutex::new(Some(State{prepared,evidence,manifest,loaded}))))).unwrap();
    let _home=plugness_core::operator_home::Home::create(&home,&f.root,&[]).unwrap();
    fs::write(home.join("test-clock.json"),json!({"now_ms":1001,"advance_ms_per_call":0}).to_string()).unwrap();
    let mut daemon=None;
    if surface=="daemon"{
        let mut command=Command::new(std::env::current_exe().unwrap());command.args(["--exact","conformance_cases::conformance_daemon_worker","--ignored","--nocapture"]).env("CNF_ROOT",&f.root).env("CNF_HOME",&home).env("PLUGNESS_HOME",&home).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
        let mut child=ChildGuard(command.spawn_alone().unwrap());let deadline=Instant::now()+Duration::from_secs(5);while !home.join("ready").exists(){assert!(Instant::now()<deadline);assert!(child.0.try_wait().unwrap().is_none());std::thread::sleep(Duration::from_millis(10));}daemon=Some(child);
    }
    let previous=std::env::current_dir().unwrap();std::env::set_current_dir(&f.root).unwrap();
    let first=plugness_core::claude_hook_runtime::command(&["hook".into(),"claude".into(),"SessionStart".into()],br#"{"sid":"fake-thread"}"#);
    std::env::set_current_dir(previous).unwrap();assert_eq!(first.exit_code,0,"{}",first.value);
    let record=plugness_core::session_record::read(&f.root,&f.domain,&"fake-thread".parse().unwrap()).unwrap();
    assert_eq!(record["launched_by"],"host");assert_eq!(record["workcell"]["mode"],"none");
    let event=if scenario=="first-attach"{"SessionStart"}else{"PreToolUse"};
    let bytes=if event=="SessionStart"{json!({"sid":"fake-thread"})}else{json!({"sid":"fake-thread","name":"Read","input":{}})};
    let invoke=||{
        let mut command=Command::new(&core);command.args(["hook","claude",event]).env("PLUGNESS_ROOT",&f.root).env("PLUGNESS_DOMAIN",f.domain.as_str()).env("PLUGNESS_SESSION","fake-thread").env("PLUGNESS_HOME",&home).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
        let mut child=command.spawn_alone().unwrap();child.stdin.take().unwrap().write_all(bytes.to_string().as_bytes()).unwrap();let result=child.wait_with_output().unwrap();let value:Value=serde_json::from_slice(&result.stdout).unwrap();output(&value,result.status.code().unwrap())
    };
    let actual=invoke();assert_eq!(invoke(),actual);
    let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();
    let starts=store.query_trail(&f.domain,&plugness_core::trail_store::Query{kind:Some("session_start".into()),..Default::default()}).unwrap();assert_eq!(starts.records.len(),1);
    let after=plugness_core::session_record::read(&f.root,&f.domain,&"fake-thread".parse().unwrap()).unwrap();assert_eq!(record["attempt_id"],after["attempt_id"]);assert_eq!(record["fingerprint_sha256"],after["fingerprint_sha256"]);
    drop(daemon);driver.stop().unwrap();fs::write(result_path,serde_json::to_vec(&actual).unwrap()).unwrap();
}
