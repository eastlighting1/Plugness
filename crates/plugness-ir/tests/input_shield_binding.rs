use plugness_ir::{
    decision_configuration::Config,
    document,
    input_shield::{Source, Verdict},
    live_control::EffectiveControls,
    runtime_p2::ObservedP2,
    tool_exposure::{Role, Session},
};
use serde_json::json;
use std::collections::BTreeMap;

fn config(max: u64) -> Config {
    let raw = json!({"irVersion":plugness_types::IR_VERSION,
    "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},
    "inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":10}}}},
        {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":[],"domains":["default"],"shield":["selected"]}},
        {"kind":"Shield","name":"selected","spec":{"input":{"max_bytes":max}}},
        {"kind":"Shield","name":"other","spec":{"input":{"patterns":[{"id":"block-all","regex":".","action":"block"}]}}}
    ]});
    let normalized = document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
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
fn only_referenced_shields_use_captured_live_limits() {
    let config = config(20);
    let start = ObservedP2::capture(config.catalog(), 0, &BTreeMap::new(), &controls()).unwrap();
    let shields = config.input_shields(&start).unwrap();
    assert_eq!(shields.len(), 1);
    assert_eq!(shields[0].name(), "selected");
    assert_eq!(
        shields[0]
            .evaluate(b"hello", Source::User, "turn-1", "text/plain", None)
            .unwrap()
            .verdict(),
        Verdict::Pass
    );
    let effective = config
        .catalog()
        .effective_values(
            &BTreeMap::from([("Shield/selected:spec.input.max_bytes".into(), json!(4))]),
            &BTreeMap::new(),
        )
        .unwrap();
    let live = ObservedP2::capture(config.catalog(), 1, &effective, &controls()).unwrap();
    let shields = config.input_shields(&live).unwrap();
    let result = shields[0]
        .evaluate(b"hello", Source::User, "turn-1", "text/plain", None)
        .unwrap();
    assert_eq!(result.verdict(), Verdict::Block);
    assert_eq!(result.reason(), Some("size_limit"));
    assert!(result.delivery().is_none());
}
#[test]
fn shield_projection_rejects_another_snapshot() {
    let first = config(20);
    let other = config(30);
    let view = ObservedP2::capture(first.catalog(), 0, &BTreeMap::new(), &controls()).unwrap();
    assert!(matches!(
        other.input_shields(&view),
        Err("shield_snapshot_mismatch")
    ));
}
