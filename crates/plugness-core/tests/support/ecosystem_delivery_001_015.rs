use super::*;

#[test]
fn eco014_live_output_rules_and_paths_recheck_preexisting_artifact_before_delivery(){
 for kind in ["path","rule"] {
    let mut f=Fixture::new(Some(json!({"schema":{"type":"object"},"retries":0,"auto_accept":true})));
    let mut ir=plugness_core::snapshot_store::load_artifacts(&f.root,&f.digest).unwrap();ir["resources"].as_array_mut().unwrap().iter_mut().find(|r|r["kind"]=="Blueprint").unwrap()["spec"]["shield"]=json!(["guard"]);
    ir["resources"].as_array_mut().unwrap().push(json!({"kind":"Shield","name":"guard","spec":{"output":{"allowed_paths":["src/**","docs/**"]}}}));
    let normalized=plugness_ir::document::normalize_direct_ir(&ir,&"fixture.json".parse().unwrap()).unwrap();let metadata=fs::metadata(f.root.join("input.txt")).unwrap();let stamps=BTreeMap::from([("input.txt".into(),plugness_ir::snapshot::FileStamp{size:metadata.len(),mtime_ms:metadata.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64})]);
    let artifacts=plugness_core::snapshot_publication::Artifacts::from_candidate(plugness_ir::snapshot::candidate(&normalized.value).unwrap(),&stamps).unwrap();plugness_core::snapshot_publication::publish(&f.root,&artifacts).unwrap();plugness_core::active_reference::replace(&f.root,artifacts.digest()).unwrap();f.digest=artifacts.digest().clone();
    let mut driver=f.driver(Some(json!(["Read"])),false);let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();let clock=FakeClock::new(1000).unwrap();let run=f.start(&mut store,&mut driver,&clock).unwrap();
    fs::create_dir(run.workcell().join("src")).unwrap();fs::write(run.workcell().join("src/result.txt"),b"safe payload created before Live").unwrap();
    let pinned=plugness_core::pinned_decision::Pinned::load(&f.root,&f.digest,f.blueprint.as_str(),plugness_core::pinned_decision::Identity{session:run.session.parse().unwrap(),domain:f.domain.clone(),role:plugness_ir::tool_exposure::Role::Main,task:Some("task-1".into())}).unwrap();
    let files=[session_delivery::File{name:"src/result.txt".into(),bytes:fs::read(run.workcell().join("src/result.txt")).unwrap()}];assert!(pinned.scan_output(&json!({}),&files,&[],1000).unwrap().is_empty());
    let (key,value)=if kind=="path"{("Shield/guard:spec.output.allowed_paths",json!(["docs/**"]))}else{("Shield/guard:spec.output.pii.patterns",json!([{"id":"new-rule","regex":"safe payload"}]))};
    let updated=plugness_core::service_api::local_call(&f.root,&f.domain,"live.set",&json!({"scope":"domain","key_path":key,"value":value}),1000).unwrap();assert_eq!(updated["status"],"ok","{updated}");
    let result=session_delivery::deliver(&run,&mut store,session_delivery::Report{output:&json!({}),summary:"retained artifact",artifacts:&["src/result.txt".parse().unwrap()],diff:b""},&mut Executor,&mut NoSelectedShield,&clock).unwrap();assert!(matches!(result,DeliveryOutcome::OutputBlocked));assert_eq!(store.session_task(&f.domain,"task-1").unwrap().state,"failed");
    let local=plugness_core::artifact_store::Local::open(&f.root).unwrap();assert!(local.list_versions(&store,&f.domain,"task-1","result.txt").unwrap().is_empty());
    let rows=store.query_trail(&f.domain,&Default::default()).unwrap().records;assert!(!rows.iter().any(|r|r["type"]=="artifact"&&r["payload"]["op"]=="put"));assert!(rows.iter().any(|r|r["type"]=="shield"&&r["payload"]["result"]=="block"));assert_eq!(fs::read(run.workcell().join("src/result.txt")).unwrap(),files[0].bytes);driver.stop().unwrap();
 }
}

#[test]
fn eco024_authenticated_live_retry_zero_applies_to_next_delivery(){
    let f=Fixture::new(Some(json!({"schema":{"type":"object","required":["ok"]},"retries":1,"auto_accept":true})));
    plugness_core::active_reference::replace(&f.root,&f.digest).unwrap();
    let mut driver=f.driver(Some(json!(["Read"])),false);let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();let clock=FakeClock::new(1000).unwrap();let run=f.start(&mut store,&mut driver,&clock).unwrap();
    let home_path=std::env::temp_dir().join(format!("eco024-home-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
    {
        let home=plugness_core::operator_home::Home::create(&home_path,&f.root,&[]).unwrap();let authority=plugness_core::operator_auth::Authority::publish(home).unwrap();
        let client=plugness_core::operator_home::Home::open(&home_path,&f.root,&[]).unwrap();let token=client.read_token().unwrap();let connection=plugness_core::operator_auth::Connection::new();let authenticated=token.with_value(|value|authority.authenticate(&connection,value)).unwrap();let operator=authority.operator(&connection,&authenticated);
        let mut service=plugness_core::live_runtime::Service{root:&f.root,store:&mut store,domain:&f.domain,clock:1001,secrets:&[]};
        service.dispatch(&operator,"live.set",&json!({"scope":"domain","key_path":"Check/check:spec.retries","value":0})).unwrap();
        assert_eq!(service.dispatch(&operator,"live.history",&json!({})).unwrap()["entries"].as_array().unwrap().len(),1);
    }
    let result=session_delivery::deliver(&run,&mut store,session_delivery::Report{output:&json!({}),summary:"invalid fixture output",artifacts:&[],diff:b""},&mut Executor,&mut NoSelectedShield,&clock).unwrap();
    driver.stop().unwrap();let _=fs::remove_dir_all(home_path);
    assert!(matches!(result,DeliveryOutcome::Failed),"Live retry=0 must prohibit repair; got {result:?}");
    assert_eq!(store.session_task(&f.domain,"task-1").unwrap().state,"failed");
    assert!(plugness_core::artifact_store::Local::open(&f.root).unwrap().list_versions(&store,&f.domain,"task-1","workcell.diff").unwrap().is_empty());
    let rows=store.query_trail(&f.domain,&Default::default()).unwrap().records;
    let check=rows.iter().find(|r|r["payload"]["event"]=="output_check_details").unwrap();
    assert_eq!(check["live_revision"],1);assert_eq!(check["payload"]["retries"],0);assert!(check["payload"]["check_identity"].is_string());
}

#[test]
fn eco002_unsaved_terminal_diff_keeps_workcell_and_audits_cleanup_failure() {
    use plugness_core::ledger_transition::{Actor, Event, TransitionRequest};
    let f=Fixture::new(None);let mut driver=f.driver(Some(json!(["Read"])),false);
    let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();let clock=FakeClock::new(1000).unwrap();
    let run=f.start(&mut store,&mut driver,&clock).unwrap();fs::write(run.workcell().join("input.txt"),b"must survive failed archive").unwrap();driver.stop().unwrap();
    store.ledger_transition(&f.domain,&TransitionRequest{task_id:"task-1",clock:1000,actor:Actor::Core,event:Event::FailRunning{reason:"setup_failed".into(),max_attempts:1}}).unwrap();
    // Obstruct the artifact directory before the first archival write. This is
    // a real disk write failure, not a mocked scanner or cleanup return value.
    let blocked=f.root.join(".plugness/state/artifacts");assert!(!blocked.exists());fs::write(&blocked,b"not a directory").unwrap();
    let result=plugness_core::session_cleanup::cleanup(&run,&mut store,&mut driver,&".plugness/state/w".parse().unwrap(),plugness_core::session_cleanup::Mode::Copy,&clock);
    assert_eq!(result.unwrap_err().reason,"diff_not_saved");assert!(run.workcell().exists());assert_eq!(fs::read(run.workcell().join("input.txt")).unwrap(),b"must survive failed archive");
    let rows=store.query_trail(&f.domain,&Default::default()).unwrap().records;
    assert!(rows.iter().any(|r|r["payload"]["outcome"]=="cleanup_failed"&&r["payload"]["reason"]=="diff_not_saved"));
    assert!(!rows.iter().any(|r|r["payload"]["outcome"]=="cleanup_complete"));
    fs::remove_file(&blocked).unwrap();
    plugness_core::session_cleanup::cleanup(&run,&mut store,&mut driver,&".plugness/state/w".parse().unwrap(),plugness_core::session_cleanup::Mode::Copy,&clock).unwrap();assert!(!run.workcell().exists());
    let local=plugness_core::artifact_store::Local::open(&f.root).unwrap();assert_eq!(local.list_versions(&store,&f.domain,"task-1","workcell.diff").unwrap().len(),1);
}

#[test]
fn eco014_actual_delivery_blocks_secret_pii_and_forbidden_diff_before_artifact_publication(){
    struct ProductionScanner{spec:serde_json::Value}
    impl session_delivery::OutputShield for ProductionScanner{
        fn check(&mut self,_:&[String],output:&serde_json::Value,files:&[session_delivery::File])->Result<(),&'static str>{
            let secret=[plugness_ir::trail_mask::Secret{name:"synthetic".into(),value:"synthetic-output-secret".into()}];
            if plugness_core::shield_runtime::inspect_output(std::slice::from_ref(&self.spec),output,files,&secret)?.is_empty(){Ok(())}else{Err("production_scan_blocked")}
        }
    }
    for variant in ["safe","secret","pii","path","schema"] {
        let schema=if variant=="schema"{json!({"type":"object","required":["required_field"]})}else{json!({"type":"object"})};let f=Fixture::new(Some(json!({"schema":schema,"retries":0,"auto_accept":true})));let mut driver=f.driver(Some(json!(["Read"])),false);
        let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();let clock=FakeClock::new(1000).unwrap();let run=f.start(&mut store,&mut driver,&clock).unwrap();
        let spec=plugness_ir::schema::normalize_spec("Shield","guard",&json!({"output":{"allowed_paths":["src/**"]}}),&serde_json::Value::Null).unwrap().value;let mut scanner=ProductionScanner{spec};
        let output=json!({"text":match variant{"secret"=>"synthetic-output-secret","pii"=>"person@example.com",_=>"safe"}});
        if variant=="safe"{fs::create_dir(run.workcell().join("src")).unwrap();fs::write(run.workcell().join("src/a"),b"new").unwrap();}
        assert!(plugness_core::artifact_store::Local::open(&f.root).unwrap().list_versions(&store,&f.domain,"task-1","workcell.diff").unwrap().is_empty());
        let diff=if variant=="path" {b"diff --git a/private/a b/private/a\n--- a/private/a\n+++ b/private/a\n@@ -1 +1 @@\n-old\n+new\n".as_slice()}else if variant=="safe"{b"diff --git a/src/a b/src/a\n--- /dev/null\n+++ b/src/a\n@@ -0,0 +1 @@\n+new\n".as_slice()}else{b"".as_slice()};
        let result=session_delivery::deliver(&run,&mut store,session_delivery::Report{output:&output,summary:"fixture",artifacts:&[],diff},&mut Executor,&mut scanner,&clock).unwrap();
        let local=plugness_core::artifact_store::Local::open(&f.root).unwrap();let artifacts=local.list_versions(&store,&f.domain,"task-1","workcell.diff").unwrap();
        if variant=="safe"{assert!(matches!(result,DeliveryOutcome::Done{..}));assert_eq!(artifacts.len(),1);assert!(artifacts[0].key.starts_with("default/"));assert_eq!(store.session_task(&f.domain,"task-1").unwrap().state,"done");}
        else{assert!(if variant=="schema"{matches!(result,DeliveryOutcome::Failed)}else{matches!(result,DeliveryOutcome::OutputBlocked)},"{variant}: {result:?}");assert!(artifacts.is_empty(),"{variant}");assert_eq!(store.session_task(&f.domain,"task-1").unwrap().state,"failed");}
        let trail=store.query_trail(&f.domain,&Default::default()).unwrap().records;assert!(trail.iter().any(|r|r["type"]==if variant=="schema"{"check_result"}else{"shield"}));assert!(store.verify_trail(&f.domain,1000,None).unwrap()>0);
        if variant=="safe"{
            assert_eq!(run.workcell().parent().unwrap().file_name().unwrap(),f.domain.as_str());
            assert!(trail.iter().all(|r|r["domain"]==f.domain.as_str()));
            let db=rusqlite::Connection::open_with_flags(f.root.join(plugness_core::sqlite_store::PATH),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let tagged:String=db.query_row("SELECT domain FROM tasks WHERE task_id='task-1'",[],|r|r.get(0)).unwrap();assert_eq!(tagged,f.domain.as_str());
            assert_eq!(local.get(&mut store,&f.domain,&artifacts[0].key,1001).unwrap(),diff);
            let other:DomainId="other".parse().unwrap();assert!(local.get(&mut store,&other,&artifacts[0].key,1001).is_err());assert!(store.session_task(&other,"task-1").is_err());assert!("".parse::<DomainId>().is_err());
        }
        driver.stop().unwrap();
    }
}



