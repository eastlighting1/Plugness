//! Regression coverage for documented boundaries, not full vendor-story acceptance.
use plugness_core::{multiagent, session_store, sqlite_store::Store};
use serde_json::json;

#[test]
fn task_dispatch_is_separate_from_link_chain_and_intersects_live() {
    use plugness_ir::delegation::Rules;
    let spec=json!({"instructions":"Coordinate","tools":[],"delegate":[{"to":"worker","tools":[]}]});
    let rules=Rules::compile("main",&spec).unwrap();
    assert!(rules.evaluate_dispatch("worker",None).allowed);
    assert!(!rules.evaluate("worker",&["main".into()],None).allowed);
    assert!(!rules.evaluate_dispatch("main",None).allowed);
    assert!(!rules.evaluate_dispatch("other",None).allowed);
    let removed=Rules::compile("main",&json!({"instructions":"Coordinate","tools":[]})).unwrap();
    assert!(!rules.evaluate_dispatch("worker",Some(&removed)).allowed);
    assert!(!removed.evaluate_dispatch("worker",Some(&rules)).allowed);
}

#[test]
fn a_submitted_request_is_routed_and_serve_takes_it_from_the_queue() {
    let root = std::env::temp_dir().join(format!("story-serve-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let domain = "shop".parse().unwrap();
    let raw=json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
      {"kind":"Project","name":"demo","spec":{"domains":[{"id":"shop"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
      {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":["Read"],"domains":["shop"],"shield":[]}},
      {"kind":"Routes","name":"routes","spec":{"intent":{"task_types":{"bugfix":"worker"}}}},
      {"kind":"Operations","name":"ops","spec":{"dispatch":{"max_concurrent":12},"scale":{"k":4,"max":12}}}
    ]});
    let normalized=plugness_ir::document::normalize_direct_ir(&raw,&"fixture.json".parse().unwrap()).unwrap();
    let artifacts=plugness_core::snapshot_publication::Artifacts::from_candidate(plugness_ir::snapshot::candidate(&normalized.value).unwrap(),&Default::default()).unwrap();
    plugness_core::snapshot_publication::publish(&root,&artifacts).unwrap();
    plugness_core::active_reference::replace(&root,artifacts.digest()).unwrap();
    let call=|method:&str,params:serde_json::Value,clock|plugness_core::service_api::local_call(&root,&domain,method,&params,clock);
    // A request names its text. The Blueprint is the choice of the Router.
    assert_eq!(call("task.submit",json!({"task_type":"bugfix"}),100).unwrap_err().message,"invalid_params");
    assert_eq!(call("task.submit",json!({"text":"x","inputs":[],"input":[]}),100).unwrap_err().message,"invalid_params");
    let routed=call("task.submit",json!({"text":"The total is wrong","task_type":"bugfix","inputs":[],"base_commit":"HEAD","done_criteria":["Check passes"]}),100).unwrap();
    assert_eq!((&routed["data"]["routing"],&routed["data"]["blueprint"],&routed["data"]["basis"]),(&json!("assigned"),&json!("worker"),&json!("task_type")));
    // Without a rule, a model or an answer, a person decides.
    let review=call("task.submit",json!({"text":"Lunch?"}),101).unwrap();
    assert_eq!(review["data"]["routing"],"pending_review");
    // Delegation is the other way round: the caller chooses.
    assert_eq!(call("task.delegate",json!({"task_type":"bugfix","goal":"audit","inputs":[],"done_criteria":["audit"]}),101).unwrap_err().message,"invalid_params");
    let submit=std::process::Command::new(env!("CARGO_BIN_EXE_plugness")).arg("--root").arg(&root).args(["--domain","shop","--json","task","delegate","--blueprint","worker","--task-type","bugfix","--goal","audit","--done","audit","--base-commit","HEAD"]).output().unwrap();
    assert!(submit.status.success(),"{}",String::from_utf8_lossy(&submit.stderr));
    let queued:serde_json::Value=serde_json::from_slice(&submit.stdout).unwrap();
    assert_eq!(queued["status"],"ok");
    let task_id=queued["data"]["task_id"].as_str().unwrap().to_owned();
    let read=rusqlite::Connection::open(root.join(plugness_core::sqlite_store::PATH)).unwrap();
    let body:String=read.query_row("SELECT body FROM task_contracts WHERE task_id=?1",[&task_id],|r|r.get(0)).unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["task_type"],"bugfix");
    drop(read);
    let mut child=std::process::Command::new(env!("CARGO_BIN_EXE_plugness")).args(["--root"]).arg(&root).args(["--domain","shop","--json","serve"]).env("=C:","C:\\").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    // No host runs the model `m`, so the start fails. The task does not stay
    // in the queue without a reason.
    let mut state=String::new();
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let mut store=Store::open(&root,&domain,Default::default()).unwrap();
        state=store.session_task(&domain,&task_id).unwrap().state;
        // The daemon records the end of the worker after the worker ended the task.
        if state=="failed" && store.query_trail(&domain,&Default::default()).unwrap().records.iter().any(|r|r["payload"]["event"]=="worker_ended" && r["task"]==task_id.as_str()) {break;}
    }
    let _=child.kill(); let output=child.wait_with_output().unwrap();
    assert_eq!(state,"failed","{}",String::from_utf8_lossy(&output.stderr));
    let mut store=Store::open(&root,&domain,Default::default()).unwrap();
    let events=store.query_trail(&domain,&Default::default()).unwrap().records;
    assert!(events.iter().any(|r|r["payload"]["event"]=="worker_ended" && r["task"]==task_id.as_str() && r["payload"]["reason"].is_string()));
    drop(store); std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn fixed_story_handle_cannot_bind_two_concurrent_tasks() {
    let root = std::env::temp_dir().join(format!("story-handle-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let domain = "strategy".parse().unwrap();
    let mut store = Store::open(&root, &domain, Default::default()).unwrap();
    for task in ["rival-a", "rival-b"] {
        store.create_session_task(&domain, task, &"scout".parse().unwrap(), 1).unwrap();
    }
    store.handle_bind(&domain, "scout@strategy", "session-a", "rival-a", 0, None, 2).unwrap();
    let second = store.handle_bind(&domain, "scout@strategy", "session-b", "rival-b", 1, None, 3);
    assert!(matches!(second, Err(session_store::Error::Rejected("handle_in_use"))));
    println!("CS-C fixed scout@strategy: second task rejected with handle_in_use");
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn delegation_task_type_is_required_checked_and_persisted_before_effects() {
    let root = std::env::temp_dir().join(format!("story-delegate-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let domain = "shop".parse().unwrap();
    let mut store = Store::open(&root, &domain, Default::default()).unwrap();
    store.create_session_task(&domain, "parent", &"main".parse().unwrap(), 0).unwrap();
    store.claim_session_task(&domain, &session_store::Claim{task_id:"parent",owner:"main",lease_id:"lease",clock:1,lease_ms:600000,max_concurrent:3,budget_open:true}).unwrap();
    let fingerprint = "a".repeat(64).parse().unwrap();
    let attempt = session_store::StartAttempt{task_id:"parent",owner:"main",attempt_id:"attempt",session_id:"session",host:"codex",fingerprint:&fingerprint,clock:2,host_pid:None};
    store.start_session_attempt(&domain,&attempt).unwrap();
    store.session_running(&domain,&attempt,true).unwrap();
    let blueprint=json!({"instructions":"Coordinate work","domains":["shop"],"tools":["Read"],"delegate":[{"to":"implementer","task_types":["bugfix"],"tools":["Read","apply_patch"]}]});
    let targets=json!({"implementer":{"tools":["Read","apply_patch"],"handle":"implementer@shop","domains":["shop"]}});
    let scope=json!({"tools":["Read"]});
    let mut service=multiagent::Service{store:&mut store,domain:&domain,caller_task:"parent",caller_blueprint:"main",caller_session:"session",epoch:1,effective_blueprint:&blueprint,target_blueprints:&targets,remaining_budget:1_000_000,scope:&scope,live_revision:0,clock:3,cache:None};
    let mut request=json!({"blueprint":"implementer","task_type":"production-deploy","task":{"goal":"fix shipping","done_criteria":["tests pass"],"base_commit":"HEAD"}});
    for kind in [json!("production-deploy"),json!(null),json!(42),json!("Bugfix"),json!(""),json!("a".repeat(65))] {
        request["task_type"]=kind;
        assert!(service.call("delegate",&request).is_err());
    }
    request.as_object_mut().unwrap().remove("task_type");
    assert!(service.call("delegate",&request).is_err());
    let read=rusqlite::Connection::open(root.join(plugness_core::sqlite_store::PATH)).unwrap();
    let count:i64=read.query_row("SELECT COUNT(*) FROM tasks",[],|r|r.get(0)).unwrap();
    assert_eq!(count,1,"rejected types must not create children");
    let events=service.store.query_trail(&domain,&Default::default()).unwrap().records;
    assert!(!events.iter().any(|r|r["type"]=="delegation"));
    request["task_type"]=json!("bugfix");
    let mut mcp=plugness_core::mcp_server::Server::new(&blueprint,plugness_ir::tool_exposure::Session{role:plugness_ir::tool_exposure::Role::Main,task_bound:true}).unwrap();
    mcp.request("initialize",&json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"regression","version":"1"}}),|_,_|panic!("unexpected callback")).unwrap();
    mcp.request("notifications/initialized",&json!({}),|_,_|panic!("unexpected callback")).unwrap();
    let response=mcp.request("tools/call",&json!({"name":"plugness_delegate","arguments":request}),|method,params| {
        assert_eq!(method,"task.delegate");
        Ok(plugness_core::service_api::ok(service.call("delegate",params).unwrap()))
    }).unwrap();
    assert_eq!(response["isError"],false,"typed request must pass the public MCP schema");
    let result=&response["structuredContent"]["data"];
    assert_eq!(result["state"],"queued");
    let (body,brief):(String,String)=read.query_row("SELECT body,brief FROM task_contracts WHERE task_id=?1",[result["task_id"].as_str().unwrap()],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["task_type"],"bugfix");
    assert!(brief.contains("# Task type\nbugfix\n"));
    let events=service.store.query_trail(&domain,&Default::default()).unwrap().records;
    assert_eq!(events.iter().filter(|r|r["type"]=="delegation"&&r["payload"]["task_type"]=="bugfix").count(),2);
    let untyped=json!({"delegate":[{"to":"implementer","tools":["Read","apply_patch"]}]});
    service.effective_blueprint=&untyped;
    assert!(service.call("delegate",&request).is_err());
    request.as_object_mut().unwrap().remove("task_type");
    assert_eq!(service.call("delegate",&request).unwrap()["state"],"queued");
    println!("Typed delegation: missing/invalid/unlisted types have no effects; allowed type survives contract, brief and audit; legacy untyped requests remain supported");
    drop(read);
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}
