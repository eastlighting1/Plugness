//! Native transport conformance fixtures. Every permission comes from production.
use plugness_platform::SpawnAlone;
use super::*;
use std::{io::Write,process::{Command,Stdio},time::Instant};
struct ChildGuard(std::process::Child);
impl Drop for ChildGuard{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
#[test]
#[ignore]
fn conformance_daemon_worker(){
    let root=PathBuf::from(std::env::var_os("CNF_ROOT").unwrap());
    let path=PathBuf::from(std::env::var_os("CNF_HOME").unwrap());
    let home=plugness_core::operator_home::Home::open(&path,&root,&[]).unwrap();
    let mut server=plugness_core::ipc_daemon::Server::bind(home).unwrap();
    server.set_agents(std::sync::Arc::new(plugness_core::agent_auth::Registry::for_project(&root,&"default".parse().unwrap())));
    fs::write(path.join("ready"),b"ready").unwrap();
    let domain="default".parse().unwrap();
    // Each authenticated connection needs its own worker, as in the production
    // service loop. Serial dispatch makes simultaneous hook clients time out
    // while an earlier connection is still completing its exchange.
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        loop {
            workers.retain(|worker: &std::thread::ScopedJoinHandle<'_, ()>| !worker.is_finished());
            let mut session=match server.accept(Duration::from_secs(2)){Ok(s)=>s,Err(_)=>continue};
            let root=&root;
            let domain=&domain;
            workers.push(scope.spawn(move || {
                let mut store=Store::open(root,domain,Default::default()).unwrap();
                let mut service=plugness_core::service_api::Service{root,domain,store:&mut store,clock:1001,secrets:&[]};
                loop {match session.step(&mut service,Duration::from_secs(2)) {
                    Ok(plugness_core::ipc_daemon::Activity::Progress|plugness_core::ipc_daemon::Activity::Idle)=>(),
                    _=>break,
                }}
            }));
        }
    });
}
#[test]
fn native_hook_daemon_authentication_failure_never_replays_direct(){
    let mut f=Fixture::new(None);f.profile.host="claude".into();
    let observed=f.tools().into_iter().collect::<Vec<_>>();
    let mut driver=f.driver(Some(json!(observed)),false);
    let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();
    let run=f.start(&mut store,&mut driver,&FakeClock::new(1000).unwrap()).unwrap();
    let manifest=json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"conformance-hook","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{"PreToolUse":{"session_id":"/sid","tool_name":"/name","tool_input":"/input"}},"controlled_options":[]});
    plugness_core::claude_hook_binding::register_with_read_observations(&run,&mut store,manifest,&observed,plugness_ir::tool_exposure::Role::Main,1000,&["Read".into()]).unwrap();
    let home_path=PathBuf::from(f.root.with_file_name(format!(".cnf-{}",f.root.file_name().unwrap().to_str().unwrap())).to_str().unwrap().trim_start_matches("\\\\?\\"));
    struct HomeGuard(PathBuf);impl Drop for HomeGuard{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    let _cleanup=HomeGuard(home_path.clone());
    let home=plugness_core::operator_home::Home::create(&home_path,&f.root,&[]).unwrap();drop(home);
    fs::write(home_path.join("test-clock.json"),json!({"now_ms":1001,"advance_ms_per_call":0}).to_string()).unwrap();
    let invoke=||{
        let mut command=Command::new(env!("CARGO_BIN_EXE_plugness"));
        command.args(["hook","claude","PreToolUse"]).env("PLUGNESS_ROOT",&f.root).env("PLUGNESS_DOMAIN","default").env("PLUGNESS_SESSION",&run.session).env("PLUGNESS_HOME",&home_path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
        let mut child=command.spawn_alone().unwrap();child.stdin.take().unwrap().write_all(json!({"sid":run.session,"name":"Read","input":{}}).to_string().as_bytes()).unwrap();
        let output=child.wait_with_output().unwrap();let value:serde_json::Value=serde_json::from_slice(&output.stdout).unwrap();(output.status.code(),value)
    };
    let direct=invoke();assert_eq!(direct.0,Some(0));assert_eq!(direct.1["hookSpecificOutput"]["permissionDecision"],"allow");
    let mut command=Command::new(std::env::current_exe().unwrap());command.args(["--exact","conformance_cases::conformance_daemon_worker","--ignored","--nocapture"]).env("CNF_ROOT",&f.root).env("CNF_HOME",&home_path).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
    let mut daemon=ChildGuard(command.spawn_alone().unwrap());let deadline=Instant::now()+Duration::from_secs(5);
    while !home_path.join("ready").exists(){assert!(Instant::now()<deadline);assert!(daemon.0.try_wait().unwrap().is_none());std::thread::sleep(Duration::from_millis(10));}
    let through_daemon=invoke();assert_eq!(through_daemon,direct);
    let token_path=f.root.join(format!(".plugness/state/sessions/{}/agent.token",run.session));let token=fs::read(&token_path).unwrap();
    let private_path=PathBuf::from(token_path.parent().unwrap().to_str().unwrap().trim_start_matches("\\\\?\\"));let directory=plugness_platform::PrivateDirectory::open(&private_path).unwrap();directory.replace_file("agent.token",&[b'0';64]).unwrap();
    let before=store.query_trail(&f.domain,&plugness_core::trail_store::Query{limit:1000,..Default::default()}).unwrap().records.len();
    let denied=invoke();assert_eq!(denied.0,Some(2));assert_eq!(denied.1["hookSpecificOutput"]["permissionDecision"],"deny");assert!(denied.1["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap().contains("hook_authentication_failed"));
    let after=store.query_trail(&f.domain,&plugness_core::trail_store::Query{limit:1000,..Default::default()}).unwrap().records.len();assert_eq!(before,after,"uncertain/authenticated daemon failure must never replay direct");
    directory.replace_file("agent.token",&token).unwrap();drop(directory);daemon.0.kill().unwrap();daemon.0.wait().unwrap();
    assert_eq!(invoke(),direct);assert!(store.inspect_trail(&f.domain,1000,None).unwrap().ok);driver.stop().unwrap();
}


#[path="hook_vector_cases.rs"] mod hook_vectors;
#[path="decision_vector_cases.rs"] mod decision_vectors;
