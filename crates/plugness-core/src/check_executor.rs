//! Installation-pinned command executors with durable session-bound recovery.
//! A project/agent supplied executable name never causes PATH discovery.
use crate::{output_check::{Executor,CommandSpec,CommandResult},sqlite_store::Store};
use plugness_types::{DomainId,Sha256,ProjectPath};
use serde_json::{Value,json};
use std::{collections::BTreeMap,ffi::OsString,path::{Path,PathBuf}};
use rusqlite::OptionalExtension;
#[derive(Clone)]
pub struct Inventory { value:Value }
fn object(v:&Value,fields:&[&str])->Result<(),&'static str>{let m=v.as_object().ok_or("check_inventory_invalid")?;if m.len()!=fields.len()||fields.iter().any(|k|!m.contains_key(*k)){return Err("check_inventory_invalid")}Ok(())}
fn pinned(v:&Value)->Result<(PathBuf,Sha256),&'static str>{
    object(v,&["path","sha256"])?;let path=PathBuf::from(v["path"].as_str().ok_or("check_executable_invalid")?);
    if !path.is_absolute(){return Err("check_executable_invalid")}
    let hash:Sha256=v["sha256"].as_str().ok_or("check_hash_invalid")?.parse().map_err(|_|"check_hash_invalid")?;
    if crate::host_launcher::executable_digest(&path).map_err(|_|"check_executable_unavailable")?!=hash.as_str(){return Err("check_executable_changed")}
    Ok((path,hash))
}
impl Inventory {
    pub fn from_installation(bundle:&Path)->Result<Self,&'static str>{
        let path="check-executables.lock".parse().map_err(|_|"check_inventory_invalid")?;
        let (read,bytes)=crate::source_reader::read_bytes(bundle,&path,1024*1024).map_err(|_|"check_inventory_unavailable")?;
        if read.before.size!=read.after.size||read.before.mtime_ms!=read.after.mtime_ms{return Err("check_inventory_changed")}
        let value=plugness_ir::document::parse_unique_json(&bytes).map_err(|_|"check_inventory_invalid")?;
        Self::from_pinned(value)
    }
    fn from_pinned(value:Value)->Result<Self,&'static str>{
        match value["schema"].as_u64(){
            Some(1)=>object(&value,&["schema","platform","sandbox","executables","environment"])?,
            Some(2)=>object(&value,&["schema","platform","sandbox","executables","environment","runtime_files"])?,
            _=>return Err("check_inventory_invalid"),
        }
        if value["platform"]!=crate::frontend_launch::platform().map_err(|_|"check_platform")?{return Err("check_platform")}
        let sandbox=&value["sandbox"];object(sandbox,&["kind","executable"])?;
        match sandbox["kind"].as_str(){
            Some("bubblewrap") if cfg!(target_os="linux")=>{pinned(&sandbox["executable"])?;},
            Some("appcontainer") if cfg!(windows)&&sandbox["executable"].is_null()=>(),
            _=>return Err("check_sandbox_backend_unsupported"),
        }
        let entries=value["executables"].as_object().filter(|m|!m.is_empty()&&m.len()<=256).ok_or("check_inventory_invalid")?;
        for (alias,entry) in entries{if alias.is_empty()||alias.len()>128||alias.chars().any(char::is_control){return Err("check_alias_invalid")}pinned(entry)?;}
        if value["schema"]==2 {
            if !cfg!(windows){return Err("check_runtime_platform_unsupported")}
            let runtime=value["runtime_files"].as_array().filter(|files|files.len()<=128).ok_or("check_runtime_invalid")?;
            let roots=entries.values().map(|entry|pinned(entry).and_then(|(path,_)|path.parent().map(Path::to_owned).ok_or("check_runtime_invalid"))).collect::<Result<Vec<_>,_>>()?;
            let mut seen=std::collections::BTreeSet::new();
            for entry in runtime{let (path,_)=pinned(entry)?;if !seen.insert(path.clone())||!roots.iter().any(|root|plugness_platform::path_within(&path,root).unwrap_or(false)){return Err("check_runtime_invalid")}}
        }
        let env=value["environment"].as_object().filter(|m|m.len()<=8).ok_or("check_environment_invalid")?;
        for (k,v) in env{if !["SystemRoot","WINDIR","PATH","TEMP","TMP","LANG","LC_ALL","PYTHONDONTWRITEBYTECODE"].contains(&k.as_str())||v.as_str().is_none_or(|s|s.contains('\0'))||(k=="PYTHONDONTWRITEBYTECODE"&&v!="1"){return Err("check_environment_invalid")}}
        Ok(Self{value})
    }
    fn runner(&self,project:&Path,workcell:&Path,ir:&Value,blueprint:&str)->Result<Runner,&'static str>{
        // Recheck every binary when restoring and again before each command.
        Self::from_pinned(self.value.clone())?;
        let spec=&ir["resources"].as_array().ok_or("check_snapshot_invalid")?.iter().find(|r|r["kind"]=="Blueprint"&&r["name"]==blueprint).ok_or("check_blueprint_missing")?["spec"];
        plugness_ir::tool_fence::Fence::compile(spec).map_err(|_|"check_fence_invalid")?;
        let fence=&spec["fence"];
        // These are explicitly configured Core Check commands from a pinned
        // installation inventory, not model-issued shell tools. shell:off does
        // not disable completion checks. Filesystem/network Fence still applies.
        if fence["net"].as_str().unwrap_or(plugness_types::parameters::defaults::BLUEPRINT_FENCE_NET)!="off"{return Err("check_egress_backend_unsupported")}
        let writable:Vec<ProjectPath>=match fence["fs"].as_str().unwrap_or(plugness_types::parameters::defaults::BLUEPRINT_FENCE_FS){
            "read_only"=>vec![],"workcell"=>vec![".".parse().map_err(|_|"check_fence_invalid")?],
            "paths"=>fence["paths"].as_array().ok_or("check_fence_invalid")?.iter().map(|v|v.as_str().ok_or("check_fence_invalid")?.parse().map_err(|_|"check_fence_invalid")).collect::<Result<_,_>>()?,_=>return Err("check_fence_invalid")};
        let runtime_files=self.value["runtime_files"].as_array().into_iter().flatten().map(|entry|pinned(entry).map(|(path,_)|path)).collect::<Result<Vec<_>,_>>()?;
        let roots=self.value["executables"].as_object().unwrap().values().map(|entry|pinned(entry).and_then(|(path,_)|path.parent().map(Path::to_owned).ok_or("check_runtime_invalid"))).collect::<Result<Vec<_>,_>>()?;
        let mut runtime_directories=std::collections::BTreeSet::new();
        for path in &runtime_files{let root=roots.iter().find(|root|plugness_platform::path_within(path,root).unwrap_or(false)).ok_or("check_runtime_invalid")?;let mut parent=path.parent();while let Some(directory)=parent{if !plugness_platform::path_within(directory,root).map_err(|_|"check_runtime_invalid")?{break}runtime_directories.insert(directory.to_owned());if directory==root{break}parent=directory.parent();}}
        let sandbox=match self.value["sandbox"]["kind"].as_str(){
            Some("bubblewrap")=>{let (backend,hash)=pinned(&self.value["sandbox"]["executable"])?;Backend::Linux(crate::output_check_command::bubblewrap::Bubblewrap::new(&backend,&hash,workcell,&writable).map_err(|_|"check_sandbox_unavailable")?)},
            Some("appcontainer")=>Backend::Windows(crate::output_check_command::appcontainer::AppContainer::new_with_runtime(project,workcell,&writable,&runtime_files,&runtime_directories.into_iter().collect::<Vec<_>>()).map_err(|_|"check_sandbox_unavailable")?),
            _=>return Err("check_sandbox_backend_unsupported"),
        };
        let executables=self.value["executables"].as_object().unwrap().iter().map(|(k,v)|Ok((k.clone(),pinned(v)?.0))).collect::<Result<BTreeMap<_,_>,&'static str>>()?;
        let env:Vec<(OsString,OsString)>=self.value["environment"].as_object().unwrap().iter().map(|(k,v)|(k.into(),v.as_str().unwrap().into())).collect();
        let inner=crate::output_check_command::Runner::new(workcell,executables,env,sandbox).map_err(|_|"check_runner_unavailable")?;
        Ok(Runner{inventory:self.clone(),inner})
    }
}
enum Backend{Linux(crate::output_check_command::bubblewrap::Bubblewrap),Windows(crate::output_check_command::appcontainer::AppContainer)}
impl crate::output_check_command::Sandbox for Backend{
    fn command_exit(&self,code:i32)->Result<i32,&'static str>{match self{Self::Linux(b)=>crate::output_check_command::Sandbox::command_exit(b,code),Self::Windows(b)=>crate::output_check_command::Sandbox::command_exit(b,code)}}
    fn spawn(&mut self,p:&Path,a:&[OsString],c:&Path,e:&[(OsString,OsString)])->std::io::Result<plugness_platform::ContainedChild>{match self{Self::Linux(b)=>crate::output_check_command::Sandbox::spawn(b,p,a,c,e),Self::Windows(b)=>crate::output_check_command::Sandbox::spawn(b,p,a,c,e)}}
}
pub struct Runner {inventory:Inventory,inner:crate::output_check_command::Runner<Backend>}
impl Executor for Runner {
    fn run(&mut self,c:&CommandSpec)->CommandResult{
        if let Err(reason)=Inventory::from_pinned(self.inventory.value.clone()){return CommandResult::error(&c.id,reason)}
        self.inner.run(c)
    }
}
/// Lazy construction follows Workcell allocation and pins exact binaries to
/// the actual session/attempt before the first model instruction is injected.
pub struct Installed {bundle:PathBuf,runner:Option<Runner>}
impl Installed {pub fn new(bundle:&Path)->Self{Self{bundle:bundle.to_owned(),runner:None}}}
fn has_commands(ir:&Value,blueprint:&str)->bool{
    let Some(resources)=ir["resources"].as_array() else{return false};
    let Some(bp)=resources.iter().find(|r|r["kind"]=="Blueprint"&&r["name"]==blueprint) else{return false};
    let check=bp["spec"]["check"].as_str().or_else(||bp["spec"]["output_check"].as_str());
    check.is_some_and(|name|resources.iter().any(|r|r["kind"]=="Check"&&r["name"]==name&&r["spec"]["commands"].as_array().is_some_and(|v|!v.is_empty())))
}
impl Executor for Installed {
    fn release_session(&mut self) { self.runner.take(); }
    fn bind_session(&mut self,run:&crate::session_lifecycle::Running,store:&mut Store,clock:&dyn crate::clock::Clock)->Result<(),&'static str>{
        if !has_commands(run.prepared.ir(),run.prepared.blueprint().as_str()){return Ok(())}
        let inventory=Inventory::from_installation(&self.bundle)?;
        let runner=inventory.runner(run.prepared.root(),run.workcell(),run.prepared.ir(),run.prepared.blueprint().as_str())?;
        let payload=json!({"operation":"check_executor_pinned","schema":1,"snapshot":run.prepared.snapshot().as_str(),"workcell":run.workcell(),"inventory":inventory.value});
        store.append_masked_event(run.prepared.domain(),&plugness_ir::trail_record::Event{kind:"control".into(),time:clock.now_ms()?,session:Some(run.session.clone()),task:Some(run.prepared.task_id().into()),attempt:Some(run.attempt.clone()),actor:"plugness".into(),live_revision:run.live_revision,payload}).map_err(|_|"check_inventory_audit_failed")?;
        self.runner=Some(runner);Ok(())
    }
    fn run(&mut self,c:&CommandSpec)->CommandResult{match &mut self.runner{Some(r)=>r.run(c),None=>CommandResult::error(&c.id,"check_executor_not_bound")}}
}
/// Startup uses only a previously pinned, verified Trail inventory; never the
/// current PATH or a newly edited installation lock to resume an old command.
pub fn recover(root:&Path,store:&mut Store,domain:&DomainId,task:&str,clock:&dyn crate::clock::Clock)->Result<(),crate::session_store::Error>{
    use crate::session_store::Error;fn bad<T>(_:T)->Error{Error::Rejected("check_executor_recovery_invalid")}
    let identity:Option<(String,String)>=store.connection.query_row("SELECT attempt_id,session_id FROM attempts WHERE domain=?1 AND task_id=?2 ORDER BY started DESC,attempt_id DESC LIMIT 1",rusqlite::params![domain.as_str(),task],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    let Some((attempt,session))=identity else{return Err(Error::Rejected("check_executor_attempt_missing"))};
    store.verify_trail(domain,1_000_000,None).map_err(bad)?;
    let rows=store.query_trail(domain,&crate::trail_store::Query{kind:Some("control".into()),session:Some(session.clone()),task:Some(task.into()),attempt:Some(attempt.clone()),limit:1000,..Default::default()}).map_err(bad)?;
    if !rows.complete{return Err(Error::Rejected("check_executor_inventory_limit"))}
    let mut pins=rows.records.iter().filter(|r|r["payload"]["operation"]=="check_executor_pinned");
    let Some(pin)=pins.next() else{return crate::session_delivery::recover_without_commands(root,store,domain,task,clock).map_err(|_|Error::Rejected("delivery_recovery_failed"))};
    if pins.next().is_some(){return Err(Error::Rejected("check_executor_duplicate_inventory"))}
    let record=crate::session_record::read(root,domain,&session.parse().map_err(bad)?).map_err(bad)?;
    let p=&pin["payload"];if p["schema"]!=1||p["snapshot"]!=record["snapshot_id"]||p["workcell"]!=record["workcell"]["path"]||record["attempt_id"]!=attempt||record["task_id"]!=task{return Err(Error::Rejected("check_executor_identity_mismatch"))}
    let snapshot:Sha256=record["snapshot_id"].as_str().ok_or(Error::InvalidInput)?.parse().map_err(bad)?;
    let ir=crate::session_snapshot::load_record(root,&record,&snapshot).map_err(bad)?;
    let inventory=Inventory::from_pinned(p["inventory"].clone()).map_err(|_|Error::Rejected("check_executor_inventory_changed"))?;
    let mut runner=inventory.runner(root,Path::new(record["workcell"]["path"].as_str().ok_or(Error::InvalidInput)?),&ir,record["blueprint"].as_str().ok_or(Error::InvalidInput)?).map_err(|_|Error::Rejected("check_executor_sandbox_unavailable"))?;
    crate::session_delivery::recover(root,store,domain,task,&mut runner,&mut crate::session_delivery::NoSelectedShield,clock).map_err(|_|Error::Rejected("delivery_recovery_failed"))
}

#[cfg(all(test, windows))]
mod runtime_tests {
    use super::*;
    #[test]
    #[ignore = "explicit managed project/workcell and pinned checker lock required"]
    fn actual_managed_workcell_appcontainer_probe() {
        use crate::output_check::{Executor,Verdict};
        let path=|key|PathBuf::from(std::env::var_os(key).expect("explicit diagnostic path required"));
        let lock=path("PLUGNESS_TEST_PYTHON_LOCK");
        let project=path("PLUGNESS_TEST_CHECK_PROJECT");
        let workcell=path("PLUGNESS_TEST_CHECK_WORKCELL");
        assert!(lock.is_absolute()&&project.is_absolute()&&workcell.is_absolute());
        let inventory=Inventory::from_installation(lock.parent().unwrap()).unwrap();
        let ir=json!({"resources":[{"kind":"Blueprint","name":"main","spec":{"instructions":"Native checker probe","tools":[],"shield":[],"fence":{"fs":"workcell","net":"off","shell":"off"}}}]});
        let project_binding=plugness_platform::DirectoryBinding::open(&project).unwrap();
        let mut runner=inventory.runner(project_binding.path(),&workcell,&ir,"main").unwrap();
        let result=runner.run(&CommandSpec{id:"probe".into(),argv:vec!["python".into(),"-c".into(),"import unittest; print('checker-ready')".into()],cwd:".".into(),timeout:std::time::Duration::from_secs(30),ok_exit:vec![0]});
        assert_eq!(result.verdict,Verdict::Pass,"{result:?}");
    }
    #[test]
    #[ignore = "requires PLUGNESS_TEST_PYTHON_LOCK pointing to an explicitly pinned local runtime"]
    fn actual_python_hc01_checks_run_inside_appcontainer_with_model_shell_off() {
        use crate::output_check::{Executor, Verdict};
        let lock=PathBuf::from(std::env::var_os("PLUGNESS_TEST_PYTHON_LOCK").expect("explicit pinned checker lock required"));
        assert!(lock.is_absolute()&&lock.file_name().is_some_and(|name|name=="check-executables.lock"));
        let inventory=Inventory::from_installation(lock.parent().unwrap()).unwrap();
        let root=std::env::temp_dir().join(format!("plugness-check-python-{}",std::process::id()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
        let _cleanup=Cleanup(root.clone());
        let project=root.join("project");let workcell=root.join("workcell");
        std::fs::create_dir_all(project.join(".plugness/state")).unwrap();
        std::fs::create_dir_all(workcell.join("src")).unwrap();
        std::fs::create_dir_all(workcell.join("tests")).unwrap();
        let example=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/harness-code-project");
        for relative in ["src/totals.py","tests/test_totals.py"]{std::fs::copy(example.join(relative),workcell.join(relative)).unwrap();}
        let tests_before=std::fs::read(workcell.join("tests/test_totals.py")).unwrap();
        let original=std::fs::read_to_string(workcell.join("src/totals.py")).unwrap();
        assert!(original.contains("(unit_cents + shipping_cents) * quantity"),"HC01 intentionally failing baseline changed");
        let ir=json!({"resources":[{"kind":"Blueprint","name":"main","spec":{"instructions":"Synthetic checker test","tools":[],"shield":[],"fence":{"fs":"workcell","net":"off","shell":"off"}}}]});
        let mut runner=inventory.runner(&project,&workcell,&ir,"main").unwrap();
        let command=CommandSpec{id:"regression".into(),argv:vec!["python".into(),"-m".into(),"unittest".into(),"discover".into(),"-s".into(),"tests".into()],cwd:".".into(),timeout:std::time::Duration::from_secs(30),ok_exit:vec![0]};
        let baseline=runner.run(&command);
        assert_eq!(baseline.verdict,Verdict::Fail,"{baseline:?}");
        assert_eq!(baseline.exit_code,Some(1));
        std::fs::write(workcell.join("src/totals.py"),original.replace("(unit_cents + shipping_cents) * quantity","unit_cents * quantity + shipping_cents")).unwrap();
        let fixed=runner.run(&command);
        assert_eq!(fixed.verdict,Verdict::Pass,"{fixed:?}");
        assert_eq!(fixed.exit_code,Some(0));
        assert_eq!(std::fs::read(workcell.join("tests/test_totals.py")).unwrap(),tests_before);
        assert!(!workcell.join("tests/__pycache__").exists());
        assert!(!workcell.join("src/__pycache__").exists());
        assert_eq!(std::fs::read_dir(project.join(".plugness/state/check-sandboxes")).unwrap().count(),0,"sandbox ACL journals not cleaned");
        let mut installed=Installed{bundle:lock.parent().unwrap().to_owned(),runner:Some(runner)};
        installed.release_session();
        assert!(installed.runner.is_none());
        // Windows denies removal while the checker keeps its DirectoryBinding.
        // Terminal cleanup must be able to remove the exact owned Workcell.
        std::fs::remove_dir_all(&workcell).unwrap();
        assert!(!workcell.exists());
    }
    #[test]
    fn pinned_core_check_keeps_sandbox_with_model_shell_disabled() {
        let root=std::env::temp_dir().join(format!("plugness-check-runtime-{}",std::process::id()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
        let _cleanup=Cleanup(root.clone());
        let executable=root.join("synthetic.exe");let dependency=root.join("runtime.zip");
        std::fs::write(&executable,b"synthetic pinned executable").unwrap();
        std::fs::write(&dependency,b"synthetic pinned dependency").unwrap();
        let pin=|path:&Path|json!({"path":path,"sha256":crate::host_launcher::executable_digest(path).unwrap()});
        let value=json!({"schema":2,"platform":"windows-x64","sandbox":{"kind":"appcontainer","executable":null},"executables":{"python":pin(&executable)},"runtime_files":[pin(&dependency)],"environment":{"PYTHONDONTWRITEBYTECODE":"1"}});
        let inventory=Inventory::from_pinned(value.clone()).unwrap();
        let ir=json!({"resources":[{"kind":"Blueprint","name":"main","spec":{"instructions":"Synthetic checker test","tools":[],"shield":[],"fence":{"fs":"workcell","net":"off","shell":"off"}}}]});
        assert!(inventory.runner(&root,&root,&ir,"main").is_ok());
        let mut network=ir.clone();network["resources"][0]["spec"]["fence"]["net"]=json!("allow");
        assert!(inventory.runner(&root,&root,&network,"main").is_err());
        let mut environment=value.clone();environment["environment"]["PYTHONDONTWRITEBYTECODE"]=json!("0");
        assert!(Inventory::from_pinned(environment).is_err());
        std::fs::write(&dependency,b"changed dependency").unwrap();
        assert!(Inventory::from_pinned(value).is_err());
    }
}
