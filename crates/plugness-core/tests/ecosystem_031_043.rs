//! Case-bound local integration evidence, not a vendor-host acceptance claim.
use plugness_core::{sqlite_store::{Store,Options,PATH},usage_store::StartUsage,watch};
use plugness_ir::budget::{ModelPrice,Prices,Tokens};
use plugness_types::DomainId;
use serde_json::json;
use std::{collections::BTreeMap,fs,path::PathBuf};
struct Fixture { root:PathBuf, domain:DomainId }
impl Fixture {
    fn new()->Self {
        let mut nonce=[0u8;16];getrandom::fill(&mut nonce).unwrap();
        let root=std::env::temp_dir().join(format!("ecosystem-031-043-{}",plugness_ir::canonical::sha256_hex(&nonce)));
        fs::create_dir(&root).unwrap();
        let f=Self{root,domain:"default".parse().unwrap()};drop(f.store());
        f.sql().execute_batch("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin,epoch,lease_owner,lease_expires) VALUES('default','task','worker','running',1,1,'plugness',3,'owner',100000); INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'session','codex','fixture',1); INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES('default','lease','task','owner',1,99999,100000);").unwrap();
        f.sql().execute("UPDATE attempts SET fingerprint=?1",[format!("sha256:{}","a".repeat(64))]).unwrap();f
    }
    fn store(&self)->Store { Store::open(&self.root,&self.domain,Options::default()).unwrap() }
    fn sql(&self)->rusqlite::Connection {rusqlite::Connection::open(self.root.join(PATH)).unwrap()}
    fn complete_turn(&self,store:&mut Store) {
        let prices=BTreeMap::from([("m".into(),ModelPrice{prices:Prices{input:2_000_000,output:4_000_000,cache_read:0,cache_write:0},max_output_tokens:None})]);
        let pending=store.start_usage(&self.domain,&StartUsage{task_id:"task",attempt_id:"attempt",expected_session_id:"session",turn_no:1,clock:1000,model:"m",price_table_version:"ecosystem-synthetic-v1",pricing:&prices,input_bytes:100,applied_rev:7},&[]).unwrap();
        let done=store.finish_usage(&self.domain,&pending,Some(Tokens{input:1000,output:500,..Default::default()}),1010,&[]).unwrap();
        assert_eq!(done.cost_micro_usd(),4000);assert!(done.applied());assert!(!done.estimated());
        let again=store.finish_usage(&self.domain,&pending,Some(Tokens{input:1000,output:500,..Default::default()}),1010,&[]).unwrap();assert!(!again.applied());
    }
}
impl Drop for Fixture {fn drop(&mut self){fs::remove_dir_all(&self.root).unwrap();}}

#[test]
fn tc_035_a_and_031_a_turn_price_version_and_collected_usage_are_exact() {
    let f=Fixture::new();let mut store=f.store();f.complete_turn(&mut store);
    let row:(i64,String,i64)=f.sql().query_row("SELECT cost_micro_usd,price_table_version,applied_rev FROM usage",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(row,(4000,"ecosystem-synthetic-v1".into(),7));
    // Synthetic terminal-state observation; transition/lease APIs have separate tests.
    f.sql().execute_batch("DELETE FROM leases; UPDATE tasks SET state='done',updated=1011,lease_owner=NULL,lease_expires=NULL;").unwrap();
    watch::collect(&f.root,&mut store,&f.domain,1012).unwrap();
    let points=watch::recent(&store,&f.domain,0,&json!({})).unwrap();
    assert_eq!(watch::catalog()["metrics_catalog"],1);
    for (name,unit,value,kind) in [("plugness.tokens","{token}",1000,Some("input")),("plugness.tokens","{token}",500,Some("output")),("plugness.cost","micro_usd",4000,None)] {
        let rows:Vec<_>=points.iter().filter(|p|p["name"]==name&&kind.is_none_or(|k|p["labels"]["kind"]==k)).collect();
        assert_eq!(rows.len(),1,"{points:?}");assert_eq!(rows[0]["unit"],unit);assert_eq!(rows[0]["value"],value);
        assert_eq!(rows[0]["labels"]["session"],"session");assert_eq!(rows[0]["labels"]["domain"],"default");
    }
    assert!(points.iter().any(|p|p["name"]=="plugness.task.count"&&p["labels"]["outcome"]=="done"&&p["value"]==1),"{points:?}");
    watch::collect(&f.root,&mut store,&f.domain,1013).unwrap();
    assert_eq!(watch::recent(&store,&f.domain,0,&json!({"name":"plugness.cost"})).unwrap().len(),1);
    assert!(store.verify_trail(&f.domain,100,None).is_ok());
}

#[test]
fn tc_031_b_invalid_unit_and_collector_failure_are_not_normal_metrics() {
    let f=Fixture::new();let mut store=f.store();f.complete_turn(&mut store);
    let bad=json!({"name":"plugness.cost","unit":"dollars","value":4000,"labels":{"domain":"default","blueprint":"worker","session":"session"},"time":1010});
    assert_eq!(watch::emit(&mut store,&f.domain,&[bad],1011),Err("invalid_argument"));
    assert!(watch::recent(&store,&f.domain,0,&json!({})).unwrap().is_empty());
    f.sql().execute_batch("CREATE TRIGGER reject_collection BEFORE INSERT ON metrics_buffer BEGIN SELECT RAISE(ABORT,'collector failed'); END;").unwrap();
    assert!(watch::collect(&f.root,&mut store,&f.domain,1012).is_err());
    assert!(watch::recent(&store,&f.domain,0,&json!({})).unwrap().is_empty());
    let checkpoint:i64=f.sql().query_row("SELECT COUNT(*) FROM watch_bookkeeping WHERE key='usage:attempt:1'",[],|r|r.get(0)).unwrap();assert_eq!(checkpoint,0);
    f.sql().execute_batch("DROP TRIGGER reject_collection").unwrap();
    watch::collect(&f.root,&mut store,&f.domain,1013).unwrap();
    assert_eq!(watch::recent(&store,&f.domain,0,&json!({"name":"plugness.cost"})).unwrap()[0]["value"],4000);
}

#[test]
fn tc_035_b_each_budget_scope_independently_blocks_the_next_turn() {
    use plugness_core::{budget_gate_store::BudgetGate,usage_store::BeginBudgetTurn};
    use plugness_ir::budget_configuration::{Limits,OnExhausted};
    for scope in ["session","task","domain","day"] {
        let f=Fixture::new();let mut store=f.store();f.complete_turn(&mut store);
        let totals=store.usage_totals(&f.domain,"other-task","other-session",1011).unwrap();
        assert_eq!((totals.session.micro_usd,totals.task.micro_usd,totals.domain.micro_usd,totals.day.micro_usd),(0,0,4000,4000));
        let tomorrow=store.usage_totals(&f.domain,"task","session",86_400_000).unwrap();
        assert_eq!((tomorrow.session.micro_usd,tomorrow.task.micro_usd,tomorrow.domain.micro_usd,tomorrow.day.micro_usd),(4000,4000,4000,0));
        let mut limits=Limits{session:None,task:None,domain:None,day:None};
        match scope{"session"=>limits.session=Some(3999),"task"=>limits.task=Some(3999),"domain"=>limits.domain=Some(3999),_=>limits.day=Some(3999)};
        let prices=BTreeMap::from([("m".into(),ModelPrice{prices:Prices{input:2_000_000,output:4_000_000,cache_read:0,cache_write:0},max_output_tokens:None})]);
        let next=StartUsage{task_id:"task",attempt_id:"attempt",expected_session_id:"session",turn_no:2,clock:1011,model:"m",price_table_version:"ecosystem-synthetic-v1",pricing:&prices,input_bytes:100,applied_rev:7};
        let gate=BudgetGate{task_id:"task",attempt_id:"attempt",expected_session_id:"session",lease_owner:"owner",expected_epoch:3,clock:1011,applied_rev:7,limits,on_exhausted:OnExhausted::Waiting,waiting_timeout_ms:1000};
        let budget_open=match store.begin_budget_turn(&f.domain,&gate,&next,&[]).unwrap(){BeginBudgetTurn::Exhausted(r)=>r.check().proceed,_=>panic!("{scope} allowed next turn")};
        assert!(!budget_open);
        store.create_session_task(&f.domain,"new-task",&"worker".parse().unwrap(),1011).unwrap();
        let claim=plugness_core::session_store::Claim{task_id:"new-task",owner:"owner",lease_id:"new-lease",clock:1011,lease_ms:1000,max_concurrent:8,budget_open};
        assert!(matches!(store.claim_session_task(&f.domain,&claim),Err(plugness_core::session_store::Error::Rejected("budget_closed"))));
        assert_eq!(store.session_task(&f.domain,"new-task").unwrap().state,"queued");
        let count:i64=f.sql().query_row("SELECT COUNT(*) FROM usage",[],|r|r.get(0)).unwrap();assert_eq!(count,1);
        let state:String=f.sql().query_row("SELECT state FROM tasks WHERE task_id='task'",[],|r|r.get(0)).unwrap();assert_eq!(state,"waiting");
    }
}

#[test]
fn tc_042_cli_library_exact_live_ledger_and_long_root_backend_faults() {
    use serde_json::Value;
    let f=Fixture::new();
    let cli=|args:&[&str]|->Value {
        let binary=std::env::var_os("PLUGNESS_ECO_CORE_BIN").unwrap_or_else(||env!("CARGO_BIN_EXE_plugness").into());
        let output=std::process::Command::new(binary).args(["--json","--root"]).arg(&f.root).args(["--domain","default"]).args(args).output().unwrap();
        assert!(output.status.success(),"exit={:?} stdout={} stderr={}",output.status.code(),String::from_utf8_lossy(&output.stdout),String::from_utf8_lossy(&output.stderr));
        let value:Value=serde_json::from_slice(&output.stdout).unwrap();assert_eq!(value["status"],"ok","{value}");value["data"].clone()
    };
    let raw=json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"shield":[]}}]});
    let normalized=plugness_ir::document::normalize_direct_ir(&raw,&"fixture.json".parse().unwrap()).unwrap();
    let artifacts=plugness_core::snapshot_publication::Artifacts::from_candidate(plugness_ir::snapshot::candidate(&normalized.value).unwrap(),&BTreeMap::new()).unwrap();
    plugness_core::snapshot_publication::publish(&f.root,&artifacts).unwrap();plugness_core::active_reference::replace(&f.root,artifacts.digest()).unwrap();
    let set=plugness_core::service_api::local_call(&f.root,&f.domain,"live.set",&json!({"scope":"domain","key_path":"Project/demo:spec.approvals.timeout","value":"2m"}),100).unwrap();assert_eq!(set["status"],"ok","{set}");
    let library=plugness_core::service_api::local_call(&f.root,&f.domain,"live.get",&json!({"scope":"domain"}),100).unwrap();
    assert_eq!(library["data"],cli(&["live","get","--scope","domain"]));
    cli(&["live","set","Project/demo:spec.approvals.timeout","\"3m\"","--scope","domain"]);
    let library=plugness_core::service_api::local_call(&f.root,&f.domain,"live.get",&json!({"scope":"domain"}),101).unwrap();
    assert_eq!(library["data"]["effective"]["Project/demo:spec.approvals.timeout"],"3m");
    assert_eq!(library["data"],cli(&["live","get","--scope","domain"]));
    let mut store=f.store();
    let library=plugness_core::service_api::Service{root:&f.root,store:&mut store,domain:&f.domain,clock:100,secrets:&[]}.operator_call("ledger.show",&json!({"task_id":"task"})).unwrap();
    let command=cli(&["ledger","show","task"]);
    assert_eq!(library["data"],command);
    drop(store);
    let mut reopened=f.store();
    let again=plugness_core::service_api::Service{root:&f.root,store:&mut reopened,domain:&f.domain,clock:101,secrets:&[]}.operator_call("ledger.show",&json!({"task_id":"task"})).unwrap();
    assert_eq!(library,again);
    let listing=cli(&["ledger","ls"]);
    assert!(listing.to_string().contains("task"));
    // CLI fault suites own their worker entry point. A Rust test harness is not
    // an alternate executable for --internal-backend-conformance.
    for name in ["live","artifact"] {let command=cli(&["backend","test",name]);assert_eq!(command["passed"],true,"{command}");}
}

