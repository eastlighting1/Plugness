use plugness_core::{service_api::OperationsPin, sqlite_store::Store};
use serde_json::json;
#[test]
fn authenticated_domain_operations_update_same_pin_and_next_dispatch() {
    let outer = std::env::temp_dir().join(format!("eco-p3-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    let _cleanup = Cleanup(outer.clone());
    let root = outer.join("project"); std::fs::create_dir_all(&root).unwrap();
    let d = "default".parse().unwrap();
    let raw = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
        {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
        {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[],"domains":["default"],"shield":[]}},
        {"kind":"Operations","name":"ops","spec":{"dispatch":{"max_concurrent":1,"policies":[{"id":"fifo","blueprint":"worker"}]},"scale":{"max":1}}}
    ]});
    let ir = plugness_ir::document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap().value;
    let artifacts = plugness_core::snapshot_publication::Artifacts::from_candidate(plugness_ir::snapshot::candidate(&ir).unwrap(), &Default::default()).unwrap();
    plugness_core::snapshot_publication::publish(&root, &artifacts).unwrap();
    plugness_core::active_reference::replace(&root, artifacts.digest()).unwrap();
    let pin = OperationsPin::bind(&root, &d, "ops".parse().unwrap()).unwrap();
    assert!(OperationsPin::bind(&root, &d, "missing".parse().unwrap()).is_err());
    assert!(OperationsPin::bind(&root, &"other".parse().unwrap(), "ops".parse().unwrap()).is_err());
    let mut store = Store::open(&root, &d, Default::default()).unwrap();
    for id in ["first", "second"] { store.create_session_task(&d, id, &"worker".parse().unwrap(), 0).unwrap(); }
    let claim = |store: &mut Store, operations: &serde_json::Value, clock| store.dispatch_next(&d, &plugness_core::multiagent::runtime::Dispatch { parent:None, owner:"daemon", lease_id:&format!("lease-{clock}"), clock, operations, budget_open:true }).unwrap();
    assert!(claim(&mut store, &pin.effective(&root, &d).unwrap(), 1).is_some());
    assert!(claim(&mut store, &pin.effective(&root, &d).unwrap(), 2).is_none());
    let home_path = outer.join("home");
    let authority = plugness_core::operator_auth::Authority::publish(plugness_core::operator_home::Home::create(&home_path, &root, &[]).unwrap()).unwrap();
    let client = plugness_core::operator_home::Home::open(&home_path, &root, &[]).unwrap();
    let token = client.read_token().unwrap(); let connection = plugness_core::operator_auth::Connection::new();
    let authenticated = token.with_value(|v| authority.authenticate(&connection, v)).unwrap();
    let operator = authority.operator(&connection, &authenticated);
    for (key, value) in [("dispatch.max_concurrent",2), ("scale.max",3), ("scale.retries.max",0)] {
        plugness_core::live_runtime::Service { root:&root, store:&mut store, domain:&d, clock:3, secrets:&[] }.dispatch(&operator,"live.set",&json!({"scope":"domain","key_path":format!("Operations/ops:spec.{key}"),"value":value})).unwrap();
    }
    let next = pin.effective(&root, &d).unwrap();
    assert_eq!(next["scale"]["max"],3); assert_eq!(next["scale"]["retries"]["max"],0);
    assert!(claim(&mut store, &next, 4).is_some());
    assert!(pin.effective(&root, &"other".parse().unwrap()).is_err());
    let other = outer.join("other"); std::fs::create_dir_all(&other).unwrap();
    plugness_core::snapshot_publication::publish(&other, &artifacts).unwrap();
    plugness_core::active_reference::replace(&other, artifacts.digest()).unwrap();
    assert!(pin.effective(&other, &d).is_err());
    let mut replacement = ir.clone();
    replacement["resources"].as_array_mut().unwrap().iter_mut().find(|r| r["kind"] == "Operations").unwrap()["spec"]["dispatch"]["lease"] = json!("20m");
    let replacement = plugness_core::snapshot_publication::Artifacts::from_candidate(plugness_ir::snapshot::candidate(&replacement).unwrap(), &Default::default()).unwrap();
    plugness_core::snapshot_publication::publish(&root, &replacement).unwrap();
    plugness_core::active_reference::replace(&root, replacement.digest()).unwrap();
    assert_eq!(pin.effective(&root, &d).unwrap()["dispatch"]["lease"], ir["resources"].as_array().unwrap().iter().find(|r| r["kind"] == "Operations").unwrap()["spec"]["dispatch"]["lease"]);
    assert!(root.join(".plugness/live/domain/default.yaml").is_file());
    std::fs::write(root.join(".plugness/live/domain/default.yaml"), b"corrupt").unwrap();
    assert!(pin.effective(&root, &d).is_err());
}
