//! Pure normalized configuration binding and prepared Live projection only.
use plugness_ir::{
    live_merge::Outcome, schema::normalize_spec, turn_configuration::TurnConfiguration,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
fn normalized(kind: &str, name: &str, raw: Value) -> Value {
    let context = if kind == "Blueprint" {
        project()
    } else {
        json!({})
    };
    normalize_spec(kind, name, &raw, &context).unwrap().value
}
fn project() -> Value {
    normalized(
        "Project",
        "demo",
        json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","effort":"medium","max_turns":20},"fast":{"model":"small","max_turns":10}},"limits":{"max_turns":20}}),
    )
}
fn blueprint() -> Value {
    normalized(
        "Blueprint",
        "main",
        json!({"instructions":"Work","tools":["Read"],"check":"verify"}),
    )
}
fn check() -> Value {
    normalized("Check", "verify", json!({"schema":{"type":"object"}}))
}
fn compiled() -> TurnConfiguration {
    TurnConfiguration::compile(
        "demo",
        &project(),
        "main",
        &blueprint(),
        Some(("verify", &check())),
    )
    .unwrap()
}
fn changes(rows: &[(&str, Value, bool)]) -> BTreeMap<String, Outcome> {
    rows.iter()
        .map(|(key, value, pending)| {
            (
                key.to_string(),
                Outcome {
                    value: value.clone(),
                    approval_pending: *pending,
                },
            )
        })
        .collect()
}
#[test]
fn normalized_default_class_selects_exact_model_effort_and_optional_check() {
    let c = compiled();
    assert_eq!(c.class_name(), "standard");
    assert_eq!(c.model(), "m");
    assert_eq!(c.effort(), Some("medium"));
    assert_eq!(c.max_turns(), 20);
    assert_eq!(c.check_name(), Some("verify"));
    assert_eq!(c.no_progress().unwrap().same_call(), 3);
    assert_eq!(c.no_progress().unwrap().idle_turns(), 4);
    let mut bp = blueprint();
    bp.as_object_mut().unwrap().remove("check");
    bp["class"] = json!("fast");
    let c = TurnConfiguration::compile("demo", &project(), "main", &bp, None).unwrap();
    assert_eq!(c.class_name(), "fast");
    assert_eq!(c.model(), "small");
    assert_eq!(c.effort(), None);
    assert!(c.no_progress().is_none());
    assert_eq!(c.check_name(), None);
}
#[test]
fn missing_bindings_and_even_unselected_class_above_project_cap_are_rejected() {
    let p = project();
    let bp = blueprint();
    let ck = check();
    let mut missing = bp.clone();
    missing["class"] = json!("missing");
    assert!(
        TurnConfiguration::compile("demo", &p, "main", &missing, Some(("verify", &ck))).is_err()
    );
    assert!(TurnConfiguration::compile("demo", &p, "main", &bp, None).is_err());
    assert!(TurnConfiguration::compile("demo", &p, "main", &bp, Some(("wrong", &ck))).is_err());
    let mut p = p;
    p["classes"]["fast"]["max_turns"] = json!(21);
    assert!(TurnConfiguration::compile("demo", &p, "main", &bp, Some(("verify", &ck))).is_err());
}
#[test]
fn prepared_leaf_tightening_and_unrelated_resources_use_exact_bindings() {
    let c = compiled();
    let live = changes(&[
        (
            "Project/demo:spec.classes.standard.max_turns",
            json!(7),
            false,
        ),
        ("Check/verify:spec.no_progress.same_call", json!(2), false),
        ("Check/verify:spec.no_progress.idle_turns", json!(1), false),
        (
            "Project/democracy:spec.classes.standard.max_turns",
            json!(1),
            true,
        ),
        (
            "Check/verify-other:spec.no_progress.same_call",
            json!(2),
            true,
        ),
    ]);
    let effective = c.effective(&live).unwrap();
    assert_eq!(effective.max_turns(), 7);
    assert_eq!(effective.no_progress().unwrap().same_call(), 2);
    assert_eq!(effective.no_progress().unwrap().idle_turns(), 1);
    assert!(!effective.approval_pending());
    assert_eq!(effective.model(), "m");
    let larger = changes(&[
        (
            "Project/demo:spec.classes.standard.max_turns",
            json!(30),
            false,
        ),
        ("Check/verify:spec.no_progress.same_call", json!(9), false),
    ]);
    assert!(c.effective(&larger).is_err());
    let larger_threshold = changes(&[("Check/verify:spec.no_progress.same_call", json!(9), false)]);
    assert_eq!(
        c.effective(&larger_threshold)
            .unwrap()
            .no_progress()
            .unwrap()
            .same_call(),
        3
    );
}
#[test]
fn pending_identity_changes_preserve_prepared_start_values_and_never_grant_raw_changes() {
    let c = compiled();
    let pending = changes(&[
        ("Blueprint/main:spec.class", json!("standard"), true),
        ("Project/demo:spec.classes.standard.model", json!("m"), true),
        (
            "Project/demo:spec.classes.standard.effort",
            json!("medium"),
            true,
        ),
    ]);
    let e = c.effective(&pending).unwrap();
    assert!(e.approval_pending());
    assert_eq!(e.class_name(), "standard");
    assert_eq!(e.model(), "m");
    assert_eq!(e.effort(), Some("medium"));
    for (path, value) in [
        ("Blueprint/main:spec.class", json!("fast")),
        ("Project/demo:spec.classes.standard.model", json!("other")),
        ("Project/demo:spec.classes.standard.effort", json!("high")),
    ] {
        assert!(c.effective(&changes(&[(path, value, true)])).is_err());
    }
}
#[test]
fn parent_threshold_updates_are_checked_and_overlap_or_immutable_changes_refuse() {
    let c = compiled();
    let parent = changes(&[(
        "Check/verify:spec.no_progress",
        json!({"same_call":2,"idle_turns":2}),
        false,
    )]);
    assert!(c.effective(&parent).is_err());
    let mut overlap = parent;
    overlap.insert(
        "Check/verify:spec.no_progress.same_call".into(),
        Outcome {
            value: json!(2),
            approval_pending: false,
        },
    );
    assert!(c.effective(&overlap).is_err());
    for (path, value) in [
        ("Blueprint/main:spec.check", json!("other")),
        ("Check/verify:spec.schema", json!({"type":"string"})),
        ("Project/demo:spec.limits.max_turns", json!(10)),
    ] {
        assert!(c.effective(&changes(&[(path, value, false)])).is_err());
    }
}
