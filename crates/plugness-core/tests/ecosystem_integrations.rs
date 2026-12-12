//! Executable local portions of ECO-046/047/054. Does not certify host SDK application.
use plugness_core::{live_runtime::Service, operator_auth::{Authority, Connection}, operator_home::Home,
    pinned_decision::{Identity, Pinned}, snapshot_publication::{self, Artifacts}, sqlite_store::{Store, Options, PATH}};
use plugness_types::{DomainId, Sha256};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::{Child, Command, Stdio},
    sync::atomic::{AtomicU64, Ordering}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn eco047_exact_documented_arithmetic_vectors_are_deterministic() {
    use plugness_ir::live_merge::{effective, MergeKind};
    let vectors=[
        (MergeKind::Intersect,json!(["a","b"]),json!(["b","c"]),json!(["b"])),
        (MergeKind::Min,json!(100),json!(60),json!(60)),
        (MergeKind::Min,json!(100),json!(140),json!(100)),
        (MergeKind::Max,json!(5),json!(8),json!(8)),
        (MergeKind::Max,json!(5),json!(2),json!(5)),
    ];
    for (kind,start,live,expected) in vectors {
        let first=effective(&kind,&start,Some(&live),None).unwrap();
        assert_eq!(first.value,expected);
        for _ in 0..10 { assert_eq!(effective(&kind,&start,Some(&live),None).unwrap(),first); }
    }
}
const MAX: &str = "Project/demo:spec.classes.standard.max_turns";
const TIMEOUT: &str = "Project/demo:spec.approvals.timeout";
struct Fixture { base: PathBuf, root: PathBuf, raw: Value, digest: Sha256 }
impl Fixture {
    fn new() -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let base=std::env::temp_dir().join(format!("ecosystem-integrations-{}-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let root=base.join("project"); fs::create_dir_all(&root).unwrap();
        let raw=json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"},{"id":"other"}],"classes":{"standard":{"model":"old-model","max_turns":20}}}},
            {"kind":"Blueprint","name":"main","spec":{"instructions":"Original instructions","tools":["Read"],"domains":["default","other"],"shield":[]}}
        ]});
        let digest=publish(&root,&raw);
        let f=Self{base,root,raw,digest};
        for (domain,session) in [("default","s-a1"),("default","s-a2"),("other","s-b1")] { f.session(domain,session,&f.digest); }
        f
    }
    fn session(&self, domain:&str, session:&str, digest:&Sha256) {
        let domain:DomainId=domain.parse().unwrap();
        drop(Store::open(&self.root,&domain,Options::default()).unwrap());
        let db=rusqlite::Connection::open(self.root.join(PATH)).unwrap();
        let task=format!("task-{session}");
        db.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES(?1,?2,'main','running',0,0,'plugness')",rusqlite::params![domain.as_str(),task]).unwrap();
        let fingerprint=json!({"snapshot_id":format!("sha256:{}",digest.as_str()),"live_revision_at_start":0,"host":{"name":"codex"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"}});
        let record=json!({"session_id":session,"domain":domain.as_str(),"blueprint":"main","snapshot_id":digest.as_str(),"task_id":task,"attempt_id":format!("attempt-{session}"),"host":"codex","workcell":{"mode":"copy","path":self.root,"base_commit":"none"},"fingerprint":fingerprint,"fingerprint_sha256":plugness_ir::canonical::hash(&fingerprint).unwrap(),"brief_sha256":"b".repeat(64),"launched_by":"plugness","live_revision_at_start":0,"copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
        plugness_core::session_record::create(&self.root,&domain,&session.parse().unwrap(),&record).unwrap();
    }
    fn pinned(&self,domain:&str,session:&str,digest:&Sha256)->Pinned {
        Pinned::load(&self.root,digest,"main",Identity{session:session.parse().unwrap(),domain:domain.parse().unwrap(),role:plugness_ir::tool_exposure::Role::Main,task:Some(format!("task-{session}"))}).unwrap()
    }
    fn call(&self,domain:&str,method:&str,params:Value)->Value { call(&self.root,domain,method,params) }
}
impl Drop for Fixture { fn drop(&mut self) { let _=fs::remove_dir_all(&self.base); } }
fn publish(root:&Path,raw:&Value)->Sha256 {
    let normalized=plugness_ir::document::normalize_direct_ir(raw,&"fixture.json".parse().unwrap()).unwrap();
    let artifacts=Artifacts::from_candidate(plugness_ir::snapshot::candidate(&normalized.value).unwrap(),&BTreeMap::new()).unwrap();
    snapshot_publication::publish(root,&artifacts).unwrap(); plugness_core::active_reference::replace(root,artifacts.digest()).unwrap(); artifacts.digest().clone()
}
fn call(root:&Path,domain:&str,method:&str,params:Value)->Value {
    let home_path=root.parent().unwrap().join(format!("operator-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
    let answer={
        let authority=Authority::publish(Home::create(&home_path,root,&[]).unwrap()).unwrap();
        let client=Home::open(&home_path,root,&[]).unwrap(); let token=client.read_token().unwrap();
        let connection=Connection::new(); let authenticated=token.with_value(|t|authority.authenticate(&connection,t)).unwrap();
        let operator=authority.operator(&connection,&authenticated);
        let domain=domain.parse().unwrap(); let mut store=Store::open(root,&domain,Options::default()).unwrap();
        Service{root,store:&mut store,domain:&domain,clock:1000,secrets:&[]}.dispatch(&operator,method,&params).unwrap()
    };
    fs::remove_dir_all(home_path).unwrap(); answer
}
#[test]
fn eco046_two_domains_three_sessions_preserve_scope_and_frozen_view_without_false_applied() {
    let f=Fixture::new();
    let a1=f.pinned("default","s-a1",&f.digest); let a2=f.pinned("default","s-a2",&f.digest); let b=f.pinned("other","s-b1",&f.digest);
    f.call("default","live.set",json!({"scope":"domain","key_path":MAX,"value":15}));
    let before=a1.read_turn_configuration().unwrap();
    assert_eq!(before.configuration().max_turns(),15);
    assert_eq!(a2.read_turn_configuration().unwrap().configuration().max_turns(),15);
    assert_eq!(b.read_turn_configuration().unwrap().configuration().max_turns(),20);
    f.call("default","live.set",json!({"scope":"session","id":"s-a1","key_path":MAX,"value":8}));
    let after=a1.read_turn_configuration().unwrap();
    assert_eq!(before.configuration().max_turns(),15,"already captured view must remain stable");
    assert_eq!(after.configuration().max_turns(),8);
    assert!(after.revision()>before.revision());
    assert_eq!(a2.read_turn_configuration().unwrap().configuration().max_turns(),15);
    assert_eq!(b.read_turn_configuration().unwrap().configuration().max_turns(),20);
    let db=rusqlite::Connection::open(f.root.join(PATH)).unwrap();
    let changes:i64=db.query_row("SELECT count(*) FROM trail WHERE type='config_change'",[],|r|r.get(0)).unwrap();
    let applied:i64=db.query_row("SELECT count(*) FROM trail WHERE type='config_applied'",[],|r|r.get(0)).unwrap();
    assert_eq!(changes,2); assert_eq!(applied,0,"saving Live is not host application");
}
#[test]
fn eco_immutable_existing_session_remains_pinned_when_new_session_uses_new_snapshot() {
    let mut f=Fixture::new(); let old=f.pinned("default","s-a1",&f.digest);
    f.raw["resources"][0]["spec"]["classes"]["standard"]["model"]=json!("new-model");
    f.raw["resources"][1]["spec"]["instructions"]=json!("New instructions");
    let fresh=publish(&f.root,&f.raw); assert_ne!(fresh,f.digest);
    f.session("default","s-new",&fresh);
    let new=f.pinned("default","s-new",&fresh);
    assert_eq!(old.snapshot_id(),&f.digest); assert_eq!(new.snapshot_id(),&fresh);
    assert_eq!(old.read_turn_configuration().unwrap().configuration().model(),"old-model");
    assert_eq!(new.read_turn_configuration().unwrap().configuration().model(),"new-model");
    assert_eq!(plugness_core::session_record::read(&f.root,&"default".parse().unwrap(),&"s-a1".parse().unwrap()).unwrap()["snapshot_id"],f.digest.as_str());
}
struct Worker(Child);
impl Drop for Worker { fn drop(&mut self) {let _=self.0.kill();let _=self.0.wait();} }
fn wait_file(path:&Path){let until=Instant::now()+Duration::from_secs(15);while !path.exists(){assert!(Instant::now()<until,"barrier timeout: {}",path.display());std::thread::sleep(Duration::from_millis(5));}}
fn race(f:&Fixture,number:u32,keys:[&str;2],values:[Value;2])->Vec<Value> {
    let go=f.base.join(format!("go-{number}")); let mut workers=vec![];
    for i in 0..2 {
        let ready=f.base.join(format!("ready-{number}-{i}")); let result=f.base.join(format!("result-{number}-{i}"));
        let mut command=Command::new(std::env::current_exe().unwrap());
        command.args(["--exact","eco_writer_child","--ignored","--test-threads=1","--nocapture"])
            .env("ECO_WRITER_ROOT",&f.root).env("ECO_WRITER_KEY",keys[i]).env("ECO_WRITER_VALUE",values[i].to_string())
            .env("ECO_WRITER_READY",&ready).env("ECO_WRITER_GO",&go).env("ECO_WRITER_RESULT",&result)
            .stdout(Stdio::null()).stderr(Stdio::piped());
        #[cfg(windows)] {use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
        workers.push((Worker(command.spawn().unwrap()),ready,result));
    }
    for (_,ready,_) in &workers {wait_file(ready);} fs::write(&go,b"go").unwrap();
    let until=Instant::now()+Duration::from_secs(20); let mut results=vec![];
    for (mut worker,_,result) in workers {loop{if let Some(status)=worker.0.try_wait().unwrap(){if !status.success(){use std::io::Read;let mut detail=String::new();worker.0.stderr.take().unwrap().take(8192).read_to_string(&mut detail).unwrap();panic!("writer failed {status}: {detail}");}break;}assert!(Instant::now()<until,"writer deadline");std::thread::sleep(Duration::from_millis(5));} results.push(serde_json::from_slice(&fs::read(result).unwrap()).unwrap());}
    results
}
#[test]
#[ignore="subprocess writer; parent supplies isolated project and barrier"]
fn eco_writer_child(){
    let root=PathBuf::from(std::env::var_os("ECO_WRITER_ROOT").unwrap());
    fs::write(std::env::var_os("ECO_WRITER_READY").unwrap(),b"ready").unwrap();
    wait_file(Path::new(&std::env::var_os("ECO_WRITER_GO").unwrap()));
    let value:Value=serde_json::from_str(&std::env::var("ECO_WRITER_VALUE").unwrap()).unwrap();
    let reply=call(&root,"default","live.set",json!({"scope":"domain","key_path":std::env::var("ECO_WRITER_KEY").unwrap(),"value":value}));
    fs::write(std::env::var_os("ECO_WRITER_RESULT").unwrap(),json!({"reply":reply,"value":value}).to_string()).unwrap();
}
#[test]
fn eco047_actual_writer_processes_merge_distinct_keys_and_serialize_same_key() {
    let f=Fixture::new(); let first=race(&f,1,[MAX,TIMEOUT],[json!(10),json!("2m")]);
    let mut revisions=first.iter().map(|v|v["reply"]["revision"].as_u64().unwrap()).collect::<Vec<_>>();revisions.sort();assert_eq!(revisions,vec![1,2]);
    let state=f.call("default","live.get",json!({"scope":"domain"}));
    assert_eq!(state["values"][MAX],10);assert_eq!(state["values"][TIMEOUT],"2m");
    let second=race(&f,2,[TIMEOUT,TIMEOUT],[json!("3m"),json!("4m")]);
    let winner=second.iter().max_by_key(|r|r["reply"]["revision"].as_u64().unwrap()).unwrap();
    assert_eq!(winner["reply"]["revision"],4);
    assert_eq!(f.call("default","live.get",json!({"scope":"domain"}))["values"][TIMEOUT],winner["value"]);
    let history=f.call("default","live.history",json!({}));
    assert_eq!(history["entries"].as_array().unwrap().iter().map(|e|e["revision"].as_u64().unwrap()).collect::<Vec<_>>(),vec![1,2,3,4]);
    let mut store=Store::open(&f.root,&"default".parse().unwrap(),Options::default()).unwrap();assert!(store.inspect_trail(&"default".parse().unwrap(),1000,None).unwrap().ok);
}

#[test]
#[cfg(feature = "failpoints")]
fn eco047_054_writer_killed_before_and_after_rename_recovers_without_false_applied() {
    use std::io::Write;
    for (point, committed) in [("FP-LIV-WIN", false), ("FP-LIV-RENAME", true)] {
        let f=Fixture::new();
        f.call("default","live.set",json!({"scope":"domain","key_path":MAX,"value":15}));
        let fault=f.base.join("fault-home");
        let private=plugness_platform::PrivateDirectory::create(&fault).unwrap();
        private.create_file("failpoints.json").unwrap().write_all(&serde_json::to_vec(&json!({point:{"nth":1,"action":"kill"}})).unwrap()).unwrap();
        drop(private);
        let go=f.base.join("go"); fs::write(&go,b"go").unwrap();
        let mut command=Command::new(std::env::current_exe().unwrap());
        command.args(["--exact","eco_writer_child","--ignored","--nocapture"])
            .env("PLUGNESS_HOME",fault).env("ECO_WRITER_ROOT",&f.root)
            .env("ECO_WRITER_KEY",MAX).env("ECO_WRITER_VALUE","10")
            .env("ECO_WRITER_READY",f.base.join("ready")).env("ECO_WRITER_GO",go)
            .env("ECO_WRITER_RESULT",f.base.join("result"));
        #[cfg(windows)] {use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
        let output=command.output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(&format!("PLUGNESS_FAILPOINT_FIRED {point} kill")));
        let recovered=f.call("default","live.get",json!({"scope":"domain"}));
        assert_eq!(recovered["values"][MAX],if committed {10} else {15});
        let history=f.call("default","live.history",json!({}));
        assert_eq!(history["entries"].as_array().unwrap().len(),if committed {2} else {1});
        let mut store=Store::open(&f.root,&"default".parse().unwrap(),Options::default()).unwrap();
        assert!(store.inspect_trail(&"default".parse().unwrap(),1000,None).unwrap().ok);
        let db=rusqlite::Connection::open(f.root.join(PATH)).unwrap();
        let applied:i64=db.query_row("SELECT count(*) FROM trail WHERE type='config_applied'",[],|r|r.get(0)).unwrap();
        assert_eq!(applied,0);
        let events:i64=db.query_row("SELECT count(*) FROM trail WHERE type='config_change'",[],|r|r.get(0)).unwrap();
        assert_eq!(events,if committed {2} else {1});
        f.call("default","live.set",json!({"scope":"domain","key_path":MAX,"value":8}));
        assert_eq!(f.pinned("default","s-a1",&f.digest).read_turn_configuration().unwrap().configuration().max_turns(),8);
    }
}
