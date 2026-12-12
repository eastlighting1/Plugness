//! One common suite for built-in, callback and subprocess adapters. Fixture
//! operations are mandatory: lack of restart/timeout evidence is a failed test.
use crate::backend::{self, Adapter};
use serde_json::{Value, json};
pub const SUITE_VERSION: &str = "1";
pub trait Fixtures {
    /// Stall the actual adapter and verify the core returns timeout in budget.
    fn timeout(&mut self) -> bool;
    /// Exercise sentinel data and inspect stdout/stderr/errors, excluding an
    /// authorized SecretStore.get result channel.
    fn secret_output(&mut self) -> bool;
    /// Mutate scratch state, restart the adapter and verify the state survives.
    /// Stateless interfaces must prove deterministic behavior after restart.
    fn restart(&mut self) -> bool;
}
pub fn common(adapter: &mut dyn Adapter, fixtures: &mut dyn Fixtures) -> Value {
    let interface = adapter.interface();
    let name = adapter.name();
    let handshake = json!({"protocol":1,"interface":interface,"core":{"name":"plugness","version":env!("CARGO_PKG_VERSION")}});
    let mut bad = handshake.clone();
    bad["protocol"] = json!(2);
    let handshake_ok = backend::dispatch(adapter, "handshake", &handshake).is_ok()
        && backend::dispatch(adapter, "handshake", &bad).is_err();
    let missing = adapter
        .operations()
        .first()
        .map(|op| format!("{interface}.{op}"));
    let domain_ok = missing.is_some_and(|method| {
        backend::dispatch(adapter, &method, &json!({})).is_err_and(|e| e.code == -32602)
    });
    let unknown_ok = backend::dispatch(
        adapter,
        &format!("{interface}.__conformance_unknown"),
        &json!({"domain":"conformance"}),
    )
    .is_err_and(|e| e.code == -32601);
    let error_ok = backend::Error::new("unknown-sentinel-value").wire()
        == json!({"code":-32000,"message":"backend_unavailable","data":{"reason":"backend_unavailable"}});
    let outcomes = [
        ("BT-ALL-01", handshake_ok),
        ("BT-ALL-02", domain_ok),
        ("BT-ALL-03", unknown_ok),
        ("BT-ALL-04", fixtures.timeout()),
        ("BT-ALL-05", error_ok),
        ("BT-ALL-06", fixtures.secret_output()),
        ("BT-ALL-07", fixtures.restart()),
    ];
    let passed = outcomes.iter().all(|(_, passed)| *passed);
    json!({"interface":interface,"adapter":name,"suite_version":SUITE_VERSION,"passed":passed,"tests":outcomes.into_iter().map(|(id,passed)|json!({"id":id,"result":if passed{"pass"}else{"fail"},"message":if passed{"verified"}else{"contract fixture failed"}})).collect::<Vec<_>>()})
}
