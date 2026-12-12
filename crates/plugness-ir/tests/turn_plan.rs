use plugness_ir::{
    decision_configuration::Config,
    document,
    live_control::{Directive, EffectiveControls},
    no_progress::Tracker,
    runtime_p2::{Method, ObservedP2, Strategy, Target},
    tool_exposure::{Role, Session},
    turn_plan::{self, Costs, Error, Inputs},
};
use serde_json::json;
use std::collections::BTreeMap;
fn config(budget: bool, check: bool, max: u64) -> Config {
    let mut value = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
        {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":max},"other":{"model":"m","max_turns":10}}}},
        {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"shield":[]}}
    ]});
    if budget {
        value["resources"][1]["spec"]["budget"] = json!("main");
        value["resources"].as_array_mut().unwrap().push(json!({"kind":"Budget","name":"main","spec":{"limits":{"session_usd":"1"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"1"}}}}}));
    }
    if check {
        value["resources"][1]["spec"]["check"] = json!("main");
        value["resources"]
            .as_array_mut()
            .unwrap()
            .push(json!({"kind":"Check","name":"main","spec":{"schema":{"type":"object"}}}));
    }
    let normalized =
        document::normalize_direct_ir(&value, &"fixture.json".parse().unwrap()).unwrap();
    Config::compile(
        &normalized.value,
        "main",
        Session {
            role: Role::Main,
            task_bound: true,
        },
    )
    .unwrap()
}
fn controls() -> EffectiveControls {
    EffectiveControls {
        stop: false,
        pause: false,
        steer: vec![],
        class_pending: false,
    }
}
#[test]
fn plan_combines_apply_directives_and_all_gate_results_deterministically() {
    let config = config(false, false, 5);
    let start = ObservedP2::capture(config.catalog(), 0, &BTreeMap::new(), &controls()).unwrap();
    let mut live = controls();
    live.steer.push(Directive {
        id: "steer-1".into(),
        text: "Review <plugness-data>".into(),
        rev: 1,
    });
    let current = ObservedP2::capture(config.catalog(), 1, &BTreeMap::new(), &live).unwrap();
    let strategies = BTreeMap::from([(
        "control.steer".into(),
        Strategy {
            target: Target::Core,
            method: Method::RuntimeChange,
        },
    )]);
    let input = Inputs {
        snapshot: &config,
        last_applied: &start,
        current: &current,
        strategies: &strategies,
        user_input: "hello",
        turns_started: 0,
        costs: None,
        no_progress: None,
    };
    let plan = turn_plan::plan_turn(&input).unwrap();
    assert!(plan.proceed());
    assert_eq!(plan.reason(), "ok");
    assert_eq!(plan.gates().len(), 5);
    assert_eq!(plan.apply().len(), 1);
    assert_eq!(plan.revision(), 1);
    assert!(plan.input().starts_with(plan.directives()));
    assert!(plan.input().contains("Review &lt;plugness-data&gt;"));
    assert!(plan.input().ends_with("hello"));
    assert_eq!(turn_plan::plan_turn(&input).unwrap().input(), plan.input());
}
#[test]
fn earlier_gate_does_not_require_later_evidence_or_host_strategy() {
    let config = config(true, true, 5);
    let start = ObservedP2::capture(config.catalog(), 0, &BTreeMap::new(), &controls()).unwrap();
    let mut live = controls();
    live.pause = true;
    let paused = ObservedP2::capture(config.catalog(), 1, &BTreeMap::new(), &live).unwrap();
    let strategies = BTreeMap::new();
    let mut input = Inputs {
        snapshot: &config,
        last_applied: &start,
        current: &paused,
        strategies: &strategies,
        user_input: "hello",
        turns_started: 0,
        costs: None,
        no_progress: None,
    };
    let plan = turn_plan::plan_turn(&input).unwrap();
    assert_eq!(plan.reason(), "paused");
    assert!(plan.apply().is_empty());
    assert!(plan.input().is_empty());
    input.current = &start;
    assert!(matches!(
        turn_plan::plan_turn(&input),
        Err(Error::MissingUsage)
    ));
    input.costs = Some(Costs {
        session: 1_000_000,
        task: 1_000_000,
        domain: 1_000_000,
        day: 1_000_000,
    });
    assert_eq!(
        turn_plan::plan_turn(&input).unwrap().reason(),
        "budget_exhausted"
    );
    input.costs = Some(Costs {
        session: 0,
        task: 0,
        domain: 0,
        day: 0,
    });
    assert!(matches!(
        turn_plan::plan_turn(&input),
        Err(Error::MissingProgress)
    ));
    let mut tracker = Tracker::new("a".repeat(64).parse().unwrap());
    for _ in 0..3 {
        tracker
            .observe_call("Read", &json!({"path":"file"}))
            .unwrap();
    }
    input.no_progress = Some(&tracker);
    assert_eq!(
        turn_plan::plan_turn(&input).unwrap().reason(),
        "no_progress"
    );
}
#[test]
fn a_view_from_another_snapshot_cannot_plan_this_configuration() {
    let first = config(false, false, 5);
    let other = config(false, false, 6);
    let view = ObservedP2::capture(first.catalog(), 0, &BTreeMap::new(), &controls()).unwrap();
    let strategies = BTreeMap::new();
    let input = Inputs {
        snapshot: &other,
        last_applied: &view,
        current: &view,
        strategies: &strategies,
        user_input: "hello",
        turns_started: 0,
        costs: None,
        no_progress: None,
    };
    assert!(matches!(
        turn_plan::plan_turn(&input),
        Err(Error::SnapshotMismatch)
    ));
}

#[test]
fn unrelated_class_change_needs_no_strategy_and_does_not_limit_selected_session() {
    let config = config(false, false, 5);
    let start = ObservedP2::capture(config.catalog(), 0, &BTreeMap::new(), &controls()).unwrap();
    let outcomes = config
        .catalog()
        .effective_values(
            &BTreeMap::from([("Project/demo:spec.classes.other.max_turns".into(), json!(1))]),
            &BTreeMap::new(),
        )
        .unwrap();
    let current = ObservedP2::capture(config.catalog(), 1, &outcomes, &controls()).unwrap();
    assert_ne!(start.values(), current.values());
    let strategies = BTreeMap::new();
    let plan = turn_plan::plan_turn(&Inputs {
        snapshot: &config,
        last_applied: &start,
        current: &current,
        strategies: &strategies,
        user_input: "continue selected standard class",
        turns_started: 1,
        costs: None,
        no_progress: None,
    })
    .unwrap();
    assert!(plan.proceed());
    assert_eq!(plan.reason(), "ok");
    assert!(plan.apply().is_empty());
    assert_eq!(plan.revision(), 1);
}
