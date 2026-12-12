//! Local integration evidence; deterministic native fixtures do not certify vendor hosts.
use super::*;

#[test]
fn eco017_immutable_brief_and_separate_authenticated_steer_keep_original_contract() {
    let f = Fixture::new(None);
    plugness_core::active_reference::replace(&f.root, &f.digest).unwrap();
    let mut driver = f.driver(Some(json!(["Read"])), true);
    let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let run = f.start(&mut store, &mut driver, &clock).unwrap();
    let values_path = f.root.join(format!(".plugness/state/sessions/{}/brief.values.json", run.session));
    let original_values = fs::read(&values_path).unwrap();
    let original_runtime = fs::read(&f.runtime_brief).unwrap();
    let original_active = fs::read(f.root.join(".plugness/state/active.json")).unwrap();
    run.inject_current(&mut store, &mut driver, &clock, "brief").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        assert!(std::time::Instant::now() < deadline);
        if matches!(driver.next(Duration::from_millis(20)).unwrap(), plugness_core::session_driver::HostEvent::Compacted) { break; }
    }
    let original_directive = plugness_core::context_directive::read(&f.root, &f.domain, &run.session.parse().unwrap(), &mut store, 1000).unwrap();
    assert!(original_directive["text"].as_str().unwrap().contains("Test none"));
    let denied = plugness_core::service_api::local_call(&f.root, &f.domain, "live.set", &json!({"scope":"domain","key_path":"Brief/template:spec.template","value":"REPLACED {{goal}} {{base_commit}}"}), 1000).unwrap();
    assert_eq!(denied["status"], "error", "{denied}");
    assert_eq!(denied["data"]["reason"], "immutable_field", "{denied}");
    let steered = plugness_core::service_api::local_call(&f.root, &f.domain, "control.send", &json!({"session":run.session,"command":"steer","text":"inspect immutable-brief evidence next"}), 1000).unwrap();
    assert_eq!(steered["status"], "ok", "{steered}");
    let next = run.prepare_next_turn(&mut store, &clock, "after", &BTreeMap::new(), &[]).unwrap().unwrap();
    assert!(next.input().contains("inspect immutable-brief evidence next"));
    assert!(!next.input().contains("REPLACED"));
    run.inject_current(&mut store, &mut driver, &clock, "reinject-1").unwrap();
    let current_directive = plugness_core::context_directive::read(&f.root, &f.domain, &run.session.parse().unwrap(), &mut store, 1000).unwrap();
    assert!(current_directive["text"].as_str().unwrap().contains("Test none"));
    assert!(current_directive["text"].as_str().unwrap().contains("inspect immutable-brief evidence next"));
    assert_eq!(fs::read(&values_path).unwrap(), original_values);
    assert_eq!(fs::read(&f.runtime_brief).unwrap(), original_runtime);
    assert_eq!(fs::read(f.root.join(".plugness/state/active.json")).unwrap(), original_active);
    assert_eq!(store.session_task(&f.domain, "task-1").unwrap().state, "running");
    driver.stop().unwrap();
}

#[test]
fn eco029_competing_terminal_transitions_have_one_winner_and_reject_late_done() {
    use plugness_core::ledger_transition::{Actor, Event, TransitionRequest};
    let f = Fixture::new(None);
    let mut driver = f.driver(Some(json!(["Read"])), false);
    let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let run = f.start(&mut store, &mut driver, &clock).unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let outcomes = std::thread::scope(|scope| {
        let handles: Vec<_> = ["max_turns", "no_progress"].into_iter().map(|reason| {
            let root = &f.root; let domain = &f.domain; let barrier = barrier.clone();
            scope.spawn(move || {
                let mut writer = Store::open(root, domain, Default::default()).unwrap();
                barrier.wait();
                (reason, writer.ledger_transition(domain, &TransitionRequest { task_id:"task-1", clock:1001, actor:Actor::Core, event:Event::FailRunning { reason:reason.into(), max_attempts:1 } }).is_ok())
            })
        }).collect();
        handles.into_iter().map(|handle| handle.join().unwrap()).collect::<Vec<_>>()
    });
    assert_eq!(outcomes.iter().filter(|(_, success)| *success).count(), 1);
    let winner = outcomes.iter().find(|(_, success)| *success).unwrap().0;
    let task = store.session_task(&f.domain, "task-1").unwrap();
    assert_eq!(task.state, "failed");
    assert_eq!(task.reason.as_deref(), Some(winner));
    assert!(store.ledger_transition(&f.domain, &TransitionRequest { task_id:"task-1", clock:1002, actor:Actor::Core, event:Event::ReportDone { attempt:run.attempt.clone(), contract_version:1, summary:"late result".into(), artifacts:vec![], evidence:json!({}) } }).is_err());
    assert_eq!(store.session_task(&f.domain, "task-1").unwrap().state, "failed");
    let rows = store.query_trail(&f.domain, &Default::default()).unwrap().records;
    assert_eq!(rows.iter().filter(|r| r["type"] == "state_transition" && r["payload"]["trigger"] == "T13").count(), 1);
    assert!(store.verify_trail(&f.domain, 1000, None).unwrap() > 0);
    driver.stop().unwrap();
}
