#![cfg(feature = "test-fixtures")]
use plugness_core::connector_gateway::{Context, Gateway, Reservation};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
struct C {
    events: Vec<Value>,
}
impl Context for C {
    fn authorize(&mut self, _: &str, _: &Value) -> Result<(), &'static str> {
        Ok(())
    }
    fn live(&mut self, _: &str, _: &str) -> Result<Value, &'static str> {
        Ok(json!({}))
    }
    fn audit(&mut self, v: Value) -> Result<(), &'static str> {
        self.events.push(v);
        Ok(())
    }
    fn secret(&mut self, _: &Value) -> Result<zeroize::Zeroizing<String>, &'static str> {
        Err("not_used")
    }
    fn shield(&mut self, _: &str, v: Value) -> Result<Value, &'static str> {
        Ok(v)
    }
    fn reserve(&mut self, _: &str, _: &str) -> Result<Reservation, &'static str> {
        Err("not_used")
    }
    fn complete(&mut self, _: &str, _: &str, _: &Value) -> Result<(), &'static str> {
        Err("not_used")
    }
    fn reconcile(&mut self, _: &str) -> Result<(), &'static str> {
        Err("not_used")
    }
    fn reconciled(&mut self) -> Result<(), &'static str> {
        Ok(())
    }
    fn http(&mut self, _: &Value, _: Duration) -> Result<Value, &'static str> {
        Err("not_used")
    }
}
fn root() -> std::path::PathBuf {
    std::env::current_dir().unwrap()
}
fn mcp(mode: &str) -> Value {
    json!({"kind":"Connector","name":"external","spec":{"type":"mcp","timeout":"2s","server":{"run":[env!("CARGO_BIN_EXE_plugness-test-connector"),mode]},"transport":"stdio","tools":[{"name":"lookup","description":"lookup","input":{"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]},"returns":["id"],"max_bytes":1024}]}})
}
#[test]
fn real_mcp_initialize_schema_call_and_drift() {
    let mut ctx = C { events: vec![] };
    let good = Gateway::load(&root(), &mcp("mcp")).unwrap();
    assert_eq!(
        good.call("lookup", &json!({"id":7}), &mut ctx).unwrap()["result"],
        json!({"id":7})
    );
    assert_eq!(
        good.call("lookup", &json!({"id":"bad"}), &mut ctx)
            .unwrap_err(),
        "schema_violation"
    );
    let drift = Gateway::load(&root(), &mcp("drift")).unwrap();
    assert_eq!(
        drift
            .call("lookup", &json!({"id":7}), &mut ctx)
            .unwrap_err(),
        "connector_schema_drift"
    );
}
#[test]
fn real_command_preserves_metacharacters_and_timeout_kills_child() {
    let mut ctx = C { events: vec![] };
    let spec = json!({"kind":"Connector","name":"cmd","spec":{"type":"command","timeout":"2s","tools":[{"name":"echo","description":"echo","input":{"type":"object","properties":{"arg":{"type":"string"}},"required":["arg"]},"argv":[env!("CARGO_BIN_EXE_plugness-test-connector"),"command","{arg}"],"returns":["value"],"output":"json"}]}});
    let g = Gateway::load(&root(), &spec).unwrap();
    let value = "a & echo INJECTED | $(bad)";
    assert_eq!(
        g.call("echo", &json!({"arg":value}), &mut ctx).unwrap()["result"],
        json!({"value":value})
    );
    let mut hang = spec;
    hang["spec"]["timeout"] = json!("100ms");
    hang["spec"]["tools"][0]["argv"][1] = json!("hang");
    let g = Gateway::load(&root(), &hang).unwrap();
    let start = Instant::now();
    assert_eq!(
        g.call("echo", &json!({"arg":"x"}), &mut ctx).unwrap_err(),
        "connector_timeout"
    );
    assert!(start.elapsed() < Duration::from_secs(3));
}
