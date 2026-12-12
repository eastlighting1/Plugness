//! Pure observations only: these tests do not simulate host acknowledgement.
use plugness_ir::{
    live_binding::{Catalog, Resource},
    live_control::{Directive, EffectiveControls},
    live_merge::Outcome,
    runtime_p2::{self, Error, Method, ObservedP2, Strategy, Target},
    schema::normalize_spec,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn catalog() -> Catalog {
    let project = normalize_spec(
        "Project",
        "demo",
        &json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}),
        &json!({}),
    )
    .unwrap()
    .value;
    let budget = normalize_spec("Budget", "main", &json!({"limits":{"session_usd":"2","task_usd":"10"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"2"}}}}), &project).unwrap().value;
    let check = normalize_spec(
        "Check",
        "verify",
        &json!({"schema":{"type":"object"}}),
        &project,
    )
    .unwrap()
    .value;
    Catalog::compile(&[
        Resource {
            kind: "Project",
            name: "demo",
            spec: &project,
        },
        Resource {
            kind: "Budget",
            name: "main",
            spec: &budget,
        },
        Resource {
            kind: "Check",
            name: "verify",
            spec: &check,
        },
    ])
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
fn values(rows: &[(&str, Value)]) -> BTreeMap<String, Outcome> {
    rows.iter()
        .map(|(key, value)| {
            (
                key.to_string(),
                Outcome {
                    value: value.clone(),
                    approval_pending: false,
                },
            )
        })
        .collect()
}
fn capture(c: &Catalog, rev: u64, rows: &[(&str, Value)]) -> ObservedP2 {
    ObservedP2::capture(c, rev, &values(rows), &controls()).unwrap()
}
fn strategies(view: &ObservedP2) -> BTreeMap<String, Strategy> {
    view.values()
        .keys()
        .map(|k| {
            (
                k.clone(),
                Strategy {
                    target: Target::Core,
                    method: Method::RuntimeChange,
                },
            )
        })
        .collect()
}

#[test]
fn deleting_override_restores_start_and_parent_leaf_representation_is_equal() {
    let c = catalog();
    let parent = capture(
        &c,
        1,
        &[(
            "Budget/main:spec.limits",
            json!({"session_usd":"1","task_usd":"10"}),
        )],
    );
    let leaf = capture(
        &c,
        2,
        &[("Budget/main:spec.limits.session_usd", json!("1"))],
    );
    assert!(
        runtime_p2::diff(&parent, &leaf, &BTreeMap::new())
            .unwrap()
            .is_empty()
    );
    let restored = capture(&c, 3, &[]);
    let changes = runtime_p2::diff(&leaf, &restored, &strategies(&restored)).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].key(), "Budget/main:spec.limits");
    assert_eq!(changes[0].before()["session_usd"], json!("1"));
    assert_eq!(changes[0].after()["session_usd"], json!("2"));
}

#[test]
fn p1_is_excluded_and_revision_and_strategy_fail_closed() {
    let c = catalog();
    let baseline = capture(&c, 5, &[]);
    let p1 = capture(
        &c,
        6,
        &[("Check/verify:spec.no_progress.same_call", json!(2))],
    );
    assert!(
        runtime_p2::diff(&baseline, &p1, &BTreeMap::new())
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        runtime_p2::diff(&p1, &baseline, &BTreeMap::new()),
        Err(Error::RevisionRegression)
    ));
    let changed = capture(
        &c,
        5,
        &[("Project/demo:spec.classes.standard.max_turns", json!(10))],
    );
    assert!(matches!(
        runtime_p2::diff(&baseline, &changed, &strategies(&changed)),
        Err(Error::RevisionConflict)
    ));
    let changed = capture(
        &c,
        6,
        &[("Project/demo:spec.classes.standard.max_turns", json!(10))],
    );
    assert!(matches!(
        runtime_p2::diff(&baseline, &changed, &BTreeMap::new()),
        Err(Error::Unsupported)
    ));
    let mut methods = strategies(&changed);
    methods
        .get_mut("Project/demo:spec.classes.standard.max_turns")
        .unwrap()
        .method = Method::Resume;
    assert!(matches!(
        runtime_p2::diff(&baseline, &changed, &methods),
        Err(Error::InvalidStrategy)
    ));
}

#[test]
fn pause_and_steer_withdrawal_are_explicit_sorted_changes() {
    let c = catalog();
    let mut active = controls();
    active.pause = true;
    active.steer = vec![
        Directive {
            id: "steer-2".into(),
            text: "second".into(),
            rev: 1,
        },
        Directive {
            id: "steer-10".into(),
            text: "first".into(),
            rev: 1,
        },
    ];
    let before = ObservedP2::capture(&c, 1, &BTreeMap::new(), &active).unwrap();
    assert_eq!(before.values()["control.steer"][0]["id"], json!("steer-10"));
    let after = capture(
        &c,
        2,
        &[("Project/demo:spec.classes.standard.max_turns", json!(10))],
    );
    let changes = runtime_p2::diff(&before, &after, &strategies(&after)).unwrap();
    assert_eq!(
        changes.iter().map(|c| c.key()).collect::<Vec<_>>(),
        vec![
            "Project/demo:spec.classes.standard.max_turns",
            "control.pause",
            "control.steer"
        ]
    );
    assert_eq!(changes[1].after(), &json!(false));
    assert_eq!(changes[2].after(), &json!([]));
}

#[test]
fn changed_model_cannot_be_authorized_by_caller_pending_flag() {
    let c = catalog();
    for pending in [false, true] {
        let mut forged = values(&[("Project/demo:spec.classes.standard.model", json!("other"))]);
        forged.values_mut().next().unwrap().approval_pending = pending;
        assert!(matches!(
            ObservedP2::capture(&c, 1, &forged, &controls()),
            Err(Error::UnsupportedExpansion)
        ));
    }
    let mut pending = values(&[("Project/demo:spec.classes.standard.model", json!("m"))]);
    pending.values_mut().next().unwrap().approval_pending = true;
    let observed = ObservedP2::capture(&c, 1, &pending, &controls()).unwrap();
    assert!(observed.approval_pending());
    assert!(
        runtime_p2::diff(&capture(&c, 0, &[]), &observed, &BTreeMap::new())
            .unwrap()
            .is_empty()
    );
}
