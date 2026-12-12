//! Pure no-progress evidence only: no host events, persistent counters or T13 mutation.
use plugness_ir::{
    no_progress::{Limits, Tracker},
    schema::normalize_spec,
};
use plugness_types::Sha256;
use serde_json::{Value, json};
fn digest(byte: char) -> Sha256 {
    byte.to_string().repeat(64).parse().unwrap()
}
fn limits(same: u64, idle: u64) -> Limits {
    Limits::compile(&json!({"same_call":same,"idle_turns":idle})).unwrap()
}
#[test]
fn normalized_check_defaults_are_three_and_four_and_cannot_disable_with_zero() {
    let normalized = normalize_spec(
        "Check",
        "check",
        &json!({"schema":{"type":"object"}}),
        &json!({}),
    )
    .unwrap();
    let configured = Limits::from_check("check", &normalized.value).unwrap();
    assert_eq!(configured.same_call(), 3);
    assert_eq!(configured.idle_turns(), 4);
    for invalid in [
        json!(false),
        json!({"same_call":0,"idle_turns":4}),
        json!({"same_call":1,"idle_turns":4}),
        json!({"same_call":3,"idle_turns":0}),
        json!({"same_call":1001,"idle_turns":4}),
        json!({"same_call":3,"idle_turns":1001}),
        json!({"n":5}),
        json!({"same_call":3,"idle_turns":4,"disabled":true}),
    ] {
        assert!(
            Limits::compile(&invalid).is_err(),
            "accepted invalid thresholds {invalid}"
        );
    }
}
#[test]
fn canonical_argument_order_matches_but_changed_tool_or_arguments_break_the_streak() {
    let mut tracker = Tracker::new(digest('a'));
    let policy = limits(3, 4);
    let first: Value = serde_json::from_str(r#"{"z":[1,2],"a":true}"#).unwrap();
    let reordered: Value = serde_json::from_str(r#"{"a":true,"z":[1,2]}"#).unwrap();
    tracker.observe_call("Read", &first).unwrap();
    assert_eq!(tracker.same_call_count(), 1);
    assert!(!tracker.check(&policy).exhausted());
    tracker.observe_call("Read", &reordered).unwrap();
    assert_eq!(tracker.same_call_count(), 2);
    assert!(!tracker.check(&policy).exhausted());
    tracker.observe_call("Read", &first).unwrap();
    assert!(tracker.check(&policy).same_call);
    tracker.observe_call("Write", &first).unwrap();
    assert_eq!(tracker.same_call_count(), 1);
    tracker
        .observe_call("Write", &json!({"a":true,"z":[2,1]}))
        .unwrap();
    assert_eq!(tracker.same_call_count(), 1);
    assert!(!tracker.check(&policy).exhausted());
}
#[test]
fn explicit_diff_baseline_counts_first_unchanged_turn_and_changed_diff_resets() {
    let mut tracker = Tracker::new(digest('a'));
    let policy = limits(3, 2);
    assert_eq!(tracker.idle_turn_count(), 0);
    tracker.complete_turn(digest('a')).unwrap();
    assert_eq!(tracker.idle_turn_count(), 1);
    assert!(!tracker.check(&policy).idle_turns);
    tracker.complete_turn(digest('a')).unwrap();
    assert_eq!(tracker.idle_turn_count(), 2);
    assert!(tracker.check(&policy).idle_turns);
    tracker.complete_turn(digest('b')).unwrap();
    assert_eq!(tracker.idle_turn_count(), 0);
    assert!(!tracker.check(&policy).exhausted());
    tracker.complete_turn(digest('b')).unwrap();
    assert_eq!(tracker.idle_turn_count(), 1);
    let mut one = Tracker::new(digest('a'));
    one.complete_turn(digest('a')).unwrap();
    assert!(one.check(&limits(3, 1)).idle_turns);
}
#[test]
fn failed_observation_never_changes_prior_digest_or_either_counter() {
    let mut tracker = Tracker::new(digest('a'));
    let valid = json!({"x":1});
    tracker.observe_call("Read", &valid).unwrap();
    tracker.observe_call("Read", &valid).unwrap();
    tracker.complete_turn(digest('a')).unwrap();
    let mut deep = json!(null);
    for _ in 0..40 {
        deep = json!([deep]);
    }
    for invalid in [
        json!({"x":1.5}),
        json!({"x":9_007_199_254_740_992u64}),
        json!({"x":"\u{0}"}),
        json!({"x":"x".repeat(1_048_577)}),
        deep,
    ] {
        assert!(tracker.observe_call("Other", &invalid).is_err());
        assert_eq!(tracker.same_call_count(), 2);
        assert_eq!(tracker.idle_turn_count(), 1);
    }
    assert!(tracker.observe_call("", &valid).is_err());
    assert_eq!(tracker.same_call_count(), 2);
    assert!("invalid".parse::<Sha256>().is_err());
    assert_eq!(tracker.idle_turn_count(), 1);
    tracker.observe_call("Read", &valid).unwrap();
    assert_eq!(tracker.same_call_count(), 3);
}
#[test]
fn tightening_uses_each_minimum_and_checks_existing_evidence_without_reset() {
    let start = limits(5, 4);
    let tightened = start.tighten(limits(3, 9));
    assert_eq!(tightened.same_call(), 3);
    assert_eq!(tightened.idle_turns(), 4);
    let mut tracker = Tracker::new(digest('a'));
    for _ in 0..3 {
        tracker.observe_call("Read", &json!({})).unwrap();
    }
    assert!(!tracker.check(&start).exhausted());
    assert!(tracker.check(&tightened).same_call);
    assert_eq!(tracker.same_call_count(), 3);
    assert_eq!(tracker.idle_turn_count(), 0);
}
