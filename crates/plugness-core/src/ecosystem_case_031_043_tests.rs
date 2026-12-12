use crate::{sqlite_store::Store, live_runtime::Service};
use plugness_types::DomainId;
use plugness_ir::canonical;
use serde_json::{json,Value};
use std::collections::BTreeMap;
fn dispatch(f:&Fixture,store:&mut Store,method:&str,p:Value)->Result<Value,crate::live_runtime::Error>{
    let authority=crate::operator_auth::Authority::generate().unwrap();
    let connection=crate::operator_auth::Connection::new();
    let session=authority.test_authenticate(&connection);
    Service{root:&f.root,store,domain:&f.domain,clock:10,secrets:&[]}.dispatch(&authority.operator(&connection,&session),method,&p)
}
#[test]
fn tc_031_c_032_c_036_mixed_live_is_saved_without_fabricated_application(){
    let f=Fixture::new();let mut s=Store::open(&f.root,&f.domain,Default::default()).unwrap();
    crate::watch::emit(&mut s,&f.domain,&[json!({"name":"plugness.cost","unit":"micro_usd","value":7,"time":10,"labels":{"domain":"default","blueprint":"main","session":"session","estimated":"false"}})],10).unwrap();
    crate::watch_runtime::tick_for_query(&f.root,&mut s,&f.domain,10).unwrap();
    for (key,value) in [("Project/demo:spec.retention.payload",json!("full")),("Watch/main:spec.metrics",json!([])),("Watch/main:spec.alarms",json!([]))] {
        assert!(dispatch(&f,&mut s,"live.set",json!({"scope":"domain","key_path":key,"value":value})).is_err());
    }
    for (key,value,point,revision) in [
        ("Project/demo:spec.approvals.timeout",json!("2m"),"P1",1),
        ("Project/demo:spec.classes.standard.max_turns",json!(10),"P2",2),
        ("Watch/main:spec.alarms[cost].threshold",json!(5),"P3",3),
    ] {
        let out=dispatch(&f,&mut s,"live.set",json!({"scope":"domain","key_path":key,"value":value})).unwrap();
        assert_eq!(out["revision"],revision);assert_eq!(out["applied_at_point"],point);
    }
    assert_eq!(s.connection.query_row("SELECT COUNT(*) FROM trail WHERE type='config_change'",[],|r|r.get::<_,i64>(0)).unwrap(),3);
    assert_eq!(s.connection.query_row("SELECT COUNT(*) FROM trail WHERE type='config_applied'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    assert_eq!(f.pinned().read_turn_configuration().unwrap().configuration().max_turns(),10);
    assert_eq!(s.connection.query_row("SELECT state FROM watch_state WHERE alarm='cost'",[],|r|r.get::<_,String>(0)).unwrap(),"ok");
    crate::watch_runtime::tick_for_query(&f.root,&mut s,&f.domain,60010).unwrap();
    assert_eq!(s.connection.query_row("SELECT state FROM watch_state WHERE alarm='cost'",[],|r|r.get::<_,String>(0)).unwrap(),"firing");
    let out=dispatch(&f,&mut s,"live.set",json!({"scope":"session","id":"session","key_path":"Project/demo:spec.approvals.timeout","value":"3m"})).unwrap();assert_eq!(out["revision"],4);
    assert!(dispatch(&f,&mut s,"live.set",json!({"scope":"domain","key_path":"Project/demo:spec.approvals.timeout","value":42})).is_err());
    assert_eq!(dispatch(&f,&mut s,"live.get",json!({"scope":"session","id":"session"})).unwrap()["effective"]["Project/demo:spec.approvals.timeout"],"3m");
}
#[test]
fn tc_033_b_unknown_control_and_revoked_operator_cannot_change_live(){
    let f=Fixture::new();let mut s=Store::open(&f.root,&f.domain,Default::default()).unwrap();
    assert!(dispatch(&f,&mut s,"control.send",json!({"session":"session","command":"invented"})).is_err());
    let before=dispatch(&f,&mut s,"live.get",json!({"scope":"session","id":"session"})).unwrap();assert_eq!(before["revision"],0);
    let authority=crate::operator_auth::Authority::generate().unwrap();let connection=crate::operator_auth::Connection::new();let session=authority.test_authenticate(&connection);connection.close().unwrap();
    assert_eq!(Service{root:&f.root,store:&mut s,domain:&f.domain,clock:11,secrets:&[]}.dispatch(&authority.operator(&connection,&session),"control.send",&json!({"session":"session","command":"stop"})).unwrap_err().0,"operator_token_required");
    assert_eq!(dispatch(&f,&mut s,"live.get",json!({"scope":"session","id":"session"})).unwrap(),before);
}
#[test]
fn tc_033_a_independent_control_sessions_preserve_audit_before_consumption(){
    for command in ["stop","pause","resume","steer"] {
        let f=Fixture::new();let mut s=Store::open(&f.root,&f.domain,Default::default()).unwrap();
        if command=="resume" {dispatch(&f,&mut s,"control.send",json!({"session":"session","command":"pause"})).unwrap();}
        let mut p=json!({"session":"session","command":command});if command=="steer"{p["text"]=json!("inspect next");}
        let out=dispatch(&f,&mut s,"control.send",p).unwrap();assert_eq!(out["accepted"],true);
        let audit:i64=s.connection.query_row("SELECT COUNT(*) FROM trail WHERE type='control' AND json_extract(payload,'$.accepted')=1 AND json_extract(payload,'$.command')=?1",[command],|r|r.get(0)).unwrap();assert_eq!(audit,1);
        let pin=f.pinned();let view=pin.read_turn_configuration().unwrap();
        match command {"stop"=>assert!(view.controls().stop),"pause"=>assert!(view.controls().pause),"resume"=>assert!(!view.controls().pause),_=>assert_eq!(view.controls().steer.len(),1)};
    }
}
#[test]
fn tc_037_c_run_reader_during_live_writes_is_explicit_and_never_marks_saved_as_applied(){
    let f=Fixture::new();let mut s=Store::open(&f.root,&f.domain,Default::default()).unwrap();
    s.connection.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'session','codex',?1,0)",[format!("sha256:{}","a".repeat(64))]).unwrap();
    let secrets=[plugness_ir::trail_mask::Secret{name:"test-only".into(),value:"Work".into()}];
    let query=json!({"operation":"role","role":"main","attempt_id":"attempt"});
    let plain=crate::service_api::Service{root:&f.root,store:&mut s,domain:&f.domain,clock:10,secrets:&[]}.operator_call("reader.query",&query).unwrap();
    assert!(plain.to_string().contains("Work"),"{plain}");
    let masked=crate::service_api::Service{root:&f.root,store:&mut s,domain:&f.domain,clock:10,secrets:&secrets}.operator_call("reader.query",&query).unwrap();
    assert!(!masked.to_string().contains("Work"),"{masked}");
    let barrier=std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let writer=scope.spawn(||{let mut w=Store::open(&f.root,&f.domain,Default::default()).unwrap();barrier.wait();for n in 1..=12 {dispatch(&f,&mut w,"live.set",json!({"scope":"domain","key_path":"Project/demo:spec.approvals.timeout","value":format!("{}m",n+1)})).unwrap();}});
        barrier.wait();
        for _ in 0..12 {
            let result=crate::service_api::Service{root:&f.root,store:&mut s,domain:&f.domain,clock:10,secrets:&secrets}.operator_call("reader.query",&json!({"operation":"run_config","attempt_id":"attempt"}));
            if let Ok(out)=&result{assert!(!out.to_string().contains("Work"),"{out}");}
            match result {Ok(out)=>{assert_eq!(out["data"]["status"],"ok","{out}");let r=&out["data"]["result"];assert!(r["live_revision"].is_null(),"{out}");assert!(r["captured_live_revision"].as_u64().is_some_and(|v|v<=12),"{out}");},Err(e)=>assert!(matches!(e.message.as_str(),"live_unavailable"|"live_invalid"),"{}",e.message)}
        }
        writer.join().unwrap();
    });
    let out=crate::service_api::Service{root:&f.root,store:&mut s,domain:&f.domain,clock:10,secrets:&[]}.operator_call("reader.query",&json!({"operation":"run_config","attempt_id":"attempt"})).unwrap();
    assert_eq!(out["data"]["result"]["captured_live_revision"],12,"{out}");
    assert_eq!(s.connection.query_row("SELECT COUNT(*) FROM trail WHERE type='config_change'",[],|r|r.get::<_,i64>(0)).unwrap(),12);
    assert_eq!(s.connection.query_row("SELECT COUNT(*) FROM trail WHERE type='config_applied'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    assert!(crate::service_api::Service{root:&f.root,store:&mut s,domain:&f.domain,clock:10,secrets:&[]}.operator_call("reader.query",&json!({"operation":"run_config","attempt_id":"attempt","execute":"echo forbidden"})).is_err());
}
    struct Fixture {
        root: std::path::PathBuf,
        domain: DomainId,
        snapshot: plugness_types::Sha256,
    }
    impl Fixture {
        fn new() -> Self {
            static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "plugness-eco-live-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir(&root).unwrap();
            let root = root.canonicalize().unwrap();
            let domain = "default".parse().unwrap();
            let mut raw = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
                {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20},"deep":{"model":"deep","max_turns":40}},"limits":{"budget":{"session_usd":"5"}}}},
                {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"shield":[],"budget":"main"}},
                {"kind":"Budget","name":"main","spec":{"limits":{"session_usd":"2"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"2"}}}}}
            ]});
            raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Watch","name":"main","spec":{"alarms":[{"id":"cost","metric":"cost_micro_usd","op":"gt","threshold":10,"window":"5m"}]}}));
            let ir =
                plugness_ir::document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap())
                    .unwrap();
            let artifacts = crate::snapshot_publication::Artifacts::from_candidate(
                plugness_ir::snapshot::candidate(&ir.value).unwrap(),
                &BTreeMap::new(),
            )
            .unwrap();
            crate::snapshot_publication::publish(&root, &artifacts).unwrap();
            crate::active_reference::replace(&root, artifacts.digest()).unwrap();
            let snapshot = artifacts.digest().clone();
            let store = Store::open(&root, &domain, Default::default()).unwrap();
            store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task','main','running',0,0,'plugness')",[]).unwrap();
            let projection = json!({"snapshot_id":format!("sha256:{}",snapshot.as_str()),"live_revision_at_start":0,"host":{"name":"codex"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"}});
            let record = json!({"session_id":"session","domain":"default","blueprint":"main","snapshot_id":snapshot.as_str(),"task_id":"task","attempt_id":"attempt","host":"codex","workcell":{"mode":"copy","path":root,"base_commit":"none"},"fingerprint":projection,"fingerprint_sha256":canonical::hash(&projection).unwrap(),"brief_sha256":"b".repeat(64),"launched_by":"plugness","live_revision_at_start":0,"copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
            crate::session_record::create(&root, &domain, &"session".parse().unwrap(), &record)
                .unwrap();
            Self {
                root,
                domain,
                snapshot,
            }
        }
        fn pinned(&self) -> crate::pinned_decision::Pinned {
            crate::pinned_decision::Pinned::load(
                &self.root,
                &self.snapshot,
                "main",
                crate::pinned_decision::Identity {
                    session: "session".parse().unwrap(),
                    domain: self.domain.clone(),
                    role: plugness_ir::tool_exposure::Role::Main,
                    task: Some("task".into()),
                },
            )
            .unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }


