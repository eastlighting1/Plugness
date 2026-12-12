#[path = "../examples/support/decision_vectors.rs"]
mod decision_vectors;

#[test]
fn shared_decision_gate_vectors_use_injected_clock_and_default_deny() {
    for raw in [
        include_str!("../../../conformance/core/m0/decision-no-rule.json"),
        include_str!("../../../conformance/core/m0/decision-stopped.json"),
        include_str!("../../../conformance/core/m0/decision-domain.json"),
    ] {
        let fixture: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert_eq!(
            decision_vectors::evaluate(&fixture["input"]).unwrap(),
            fixture["expected"]
        );
    }
}
