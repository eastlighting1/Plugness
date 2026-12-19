use super::*;

#[test]
#[cfg_attr(not(feature = "test-fixtures"), ignore = "needs --features test-fixtures")]
fn eco018_approved_class_changes_only_next_native_turn_and_tightened_cap_stops_third() {
    struct Observer;
    impl plugness_core::codex_driver::InventoryObserver for Observer {
        fn observe(&mut self,process:&mut plugness_core::codex_process::Process,_:&mut plugness_ir::codex_connection::Connection,_:&serde_json::Value,timeout:Duration)->Result<BTreeSet<String>,plugness_core::session_driver::Error>{
            match process.poll(timeout).unwrap(){plugness_core::codex_process::Poll::Message(m)=>match m.as_ref(){plugness_ir::codex_wire::Message::Notification{method,params,..} if method=="fixture/inventory"=>Ok(serde_json::from_value(params.as_ref().unwrap()["tools"].clone()).unwrap()),_=>panic!("unexpected inventory")},_=>panic!("no inventory")}
        }
    }
    let mut f=Fixture::new(None);
    let mut raw=plugness_core::snapshot_store::load_artifacts(&f.root,&f.digest).unwrap();
    let project=raw["resources"].as_array_mut().unwrap().iter_mut().find(|r|r["kind"]=="Project").unwrap();
    project["spec"]["classes"]["standard"]["effort"]=json!("medium");
    project["spec"]["classes"]["deep"]=json!({"model":"deep-model","effort":"high","max_turns":10});
    project["spec"]["classes"]["fast"]=json!({"model":"fast-model","max_turns":10});
    raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Watch","name":"main","spec":{"alarms":[{"id":"cost","metric":"cost_micro_usd","op":"gt","threshold":10,"window":"5m"}]}}));
    let template=raw["resources"].as_array_mut().unwrap().iter_mut().find(|r|r["kind"]=="Brief" && r["name"]=="template").unwrap();
    template["spec"]["template"]=json!("Goal: {{goal}}\nInput: {{input}}\nDone: {{#each done_criteria}}{{this}}{{/each}}\nBase: {{base_commit}}");
    template["spec"]["optional"]=json!(["input"]);template["spec"]["types"]["input"]=json!("string");
    let mut brief:serde_json::Value=serde_json::from_slice(&fs::read(&f.runtime_brief).unwrap()).unwrap();brief["spec"]["values"]["input"]=json!("fixed input payload");fs::write(&f.runtime_brief,brief.to_string()).unwrap();
    let normalized=plugness_ir::document::normalize_direct_ir(&raw,&"fixture.json".parse().unwrap()).unwrap();
    let metadata=fs::metadata(f.root.join("input.txt")).unwrap();
    let stamps=BTreeMap::from([("input.txt".to_owned(),plugness_ir::snapshot::FileStamp{size:metadata.len(),mtime_ms:metadata.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64})]);
    let artifacts=plugness_core::snapshot_publication::Artifacts::from_candidate(plugness_ir::snapshot::candidate(&normalized.value).unwrap(),&stamps).unwrap();
    plugness_core::snapshot_publication::publish(&f.root,&artifacts).unwrap();plugness_core::active_reference::replace(&f.root,artifacts.digest()).unwrap();f.digest=artifacts.digest().clone();
    let config=f.root.join("managed-options-config");fs::create_dir(&config).unwrap();fs::write(config.join("config.toml"),"sandbox_mode = \"read-only\"\n").unwrap();
    let trace=f.root.join("actual-turn-options.json");
    let executable=PathBuf::from(env!("CARGO_BIN_EXE_plugness-test-codex"));
    let prepared=plugness_core::host_launcher::Prepared{executable_sha256:plugness_core::host_launcher::executable_digest(&executable).unwrap(),executable,version:"1.0.0".into(),arguments:vec!["managed-options".into(),serde_json::to_string(&f.tools()).unwrap().into(),trace.clone().into_os_string()]};
    let manifest=plugness_core::manifest_document::Manifest::from_value(&json!({"formatVersion":1,"profile":{"host":"codex","manifest_version":"fixture","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":f.tools(),"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{},"controlled_options":[]})).unwrap();
    let mut driver=plugness_core::codex_driver::CodexDriver::new(prepared,config).unwrap().with_project_identity(f.root.clone(),f.domain.clone()).unwrap().with_inventory_observer(Box::new(Observer)).with_runtime_manifest(manifest,"Read".into());
    let mut store=Store::open(&f.root,&f.domain,Default::default()).unwrap();let clock=FakeClock::new(1000).unwrap();let run=f.start(&mut store,&mut driver,&clock).unwrap();
    let local=|method:&str,params:&serde_json::Value|plugness_core::service_api::local_call(&f.root,&f.domain,method,params,1000).unwrap();
    let connection=rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    plugness_core::watch::emit(&mut store,&f.domain,&[json!({"name":"plugness.cost","unit":"micro_usd","value":7,"time":1000,"labels":{"domain":"default","blueprint":"worker","session":run.session,"estimated":"false"}})],1000).unwrap();
    plugness_core::watch_runtime::tick_for_query(&f.root,&mut store,&f.domain,1000).unwrap();
    run.inject_current(&mut store,&mut driver,&clock,"brief").unwrap();
    let wait_compaction=|driver:&mut plugness_core::codex_driver::CodexDriver|{let deadline=std::time::Instant::now()+Duration::from_secs(3);loop{assert!(std::time::Instant::now()<deadline);if matches!(driver.next(Duration::from_millis(20)).unwrap(),plugness_core::session_driver::HostEvent::Compacted){break;}}};
    wait_compaction(&mut driver);
    let before:serde_json::Value=serde_json::from_slice(&fs::read(&trace).unwrap()).unwrap();assert_eq!(before.as_array().unwrap().len(),1);assert_eq!(before[0]["model"],"model");assert_eq!(before[0]["effort"],"medium");
    let initial=before[0]["input"][0]["text"].as_str().unwrap();for field in ["Goal: Test","Input: fixed input payload","Done: Pass","Base: none"] {assert!(initial.contains(field),"missing {field} in actual input");}
    let persisted:serde_json::Value=serde_json::from_slice(&fs::read(f.root.join(format!(".plugness/state/sessions/{}/brief.values.json",run.session))).unwrap()).unwrap();
    for key in ["goal","input","done_criteria","base_commit"] {assert_eq!(persisted[key],brief["spec"]["values"][key]);}
    let request=json!({"session":run.session,"command":"change-class","class":"deep"});
    let pending=local("control.send",&request);assert_eq!(pending["status"],"ok","{pending}");assert_eq!(pending["data"]["applied"],false);
    let old_expiry:i64=connection.query_row("SELECT expires FROM approvals WHERE approval_id=?1",[pending["data"]["request_id"].as_str().unwrap()],|r|r.get(0)).unwrap();
    let timeout=local("live.set",&json!({"scope":"session","id":run.session,"key_path":"Project/demo:spec.approvals.timeout","value":"2m"}));assert_eq!(timeout["status"],"ok","{timeout}");
    let fast=local("control.send",&json!({"session":run.session,"command":"change-class","class":"fast"}));assert_eq!(fast["data"]["applied"],false,"{fast}");
    let duration:i64=connection.query_row("SELECT expires-requested FROM approvals WHERE approval_id=?1",[fast["data"]["request_id"].as_str().unwrap()],|r|r.get(0)).unwrap();assert_eq!(duration,120000);
    assert_eq!(connection.query_row("SELECT expires FROM approvals WHERE approval_id=?1",[pending["data"]["request_id"].as_str().unwrap()],|r|r.get::<_,i64>(0)).unwrap(),old_expiry);
    assert_eq!(local("approval.decide",&json!({"request_id":fast["data"]["request_id"],"decision":"deny"}))["status"],"ok");
    let alarm=local("live.set",&json!({"scope":"domain","key_path":"Watch/main:spec.alarms[cost].threshold","value":5}));assert_eq!(alarm["status"],"ok","{alarm}");
    assert_eq!(connection.query_row("SELECT state FROM watch_state WHERE alarm='cost'",[],|r|r.get::<_,String>(0)).unwrap(),"ok");
    plugness_core::watch_runtime::tick_for_query(&f.root,&mut store,&f.domain,61000).unwrap();
    assert_eq!(connection.query_row("SELECT state FROM watch_state WHERE alarm='cost'",[],|r|r.get::<_,String>(0)).unwrap(),"firing");
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&fs::read(&trace).unwrap()).unwrap(),before);
    let approved=local("approval.decide",&json!({"request_id":pending["data"]["request_id"],"decision":"approve"}));assert_eq!(approved["status"],"ok","{approved}");
    let applied=local("control.send",&request);assert_eq!(applied["status"],"ok","{applied}");
    let tightened=local("live.set",&json!({"scope":"session","id":run.session,"key_path":"Project/demo:spec.classes.deep.max_turns","value":2}));assert_eq!(tightened["status"],"ok","{tightened}");
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&fs::read(&trace).unwrap()).unwrap(),before,"mid-turn config must not start or replace the current turn");
    let applied_count=||connection.query_row("SELECT COUNT(*) FROM trail WHERE type='config_applied' AND json_extract(payload,'$.method')='runtime_change'",[],|r|r.get::<_,u64>(0)).unwrap();
    assert_eq!(applied_count(),0,"pending mid-turn changes are not SDK-applied evidence");
    driver.inject("finish first via steer").unwrap();
    let wait_submission=|driver:&mut plugness_core::codex_driver::CodexDriver|{let deadline=std::time::Instant::now()+Duration::from_secs(3);loop{assert!(std::time::Instant::now()<deadline);if matches!(driver.next(Duration::from_millis(20)).unwrap(),plugness_core::session_driver::HostEvent::Submitted{..}){break;}}};
    wait_submission(&mut driver);driver.inject("second input").unwrap();wait_compaction(&mut driver);
    let after:serde_json::Value=serde_json::from_slice(&fs::read(&trace).unwrap()).unwrap();assert_eq!(after.as_array().unwrap().len(),2);assert_eq!(after[0],before[0]);assert_eq!(after[1]["model"],"deep-model");assert_eq!(after[1]["effort"],"high");
    // Codex carries options and input together in turn/start; config_applied is
    // recorded after that request's successful ACK, not before the SDK input.
    assert_eq!(applied_count(),1);
    let (session,task,attempt,revision,payload):(String,String,String,u64,String)=connection.query_row("SELECT session,task,attempt,live_revision,payload FROM trail WHERE type='config_applied' AND json_extract(payload,'$.method')='runtime_change'",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).unwrap();
    assert_eq!(session,run.session);assert_eq!(task,"task-1");assert_eq!(attempt,run.attempt);
    let recorded:serde_json::Value=serde_json::from_str(&payload).unwrap();assert_eq!(recorded["revision"],revision);assert_eq!(revision,4);assert_eq!(recorded["snapshot_id"],f.digest.as_str());
    let items=recorded["items"].as_array().unwrap();
    assert_eq!(items,&vec![json!({"key":"Blueprint/worker:spec.class","from":"standard","to":"deep"})],"{recorded}");
    assert_eq!(connection.query_row("SELECT COUNT(*) FROM runtime_turns WHERE task_id='task-1'",[],|r|r.get::<_,u64>(0)).unwrap(),2);
    driver.inject("finish second via steer").unwrap();wait_submission(&mut driver);
    let rejected=driver.inject("third must be refused").unwrap_err();assert_eq!(rejected.reason,"max_turns");
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&fs::read(&trace).unwrap()).unwrap().as_array().unwrap().len(),2);
    let count:u64=connection.query_row("SELECT COUNT(*) FROM runtime_turns WHERE task_id='task-1'",[],|r|r.get(0)).unwrap();assert_eq!(count,2);
    assert!(driver.direct_child_reaped());
}

