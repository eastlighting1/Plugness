use plugness_platform::SpawnAlone;
use super::*;
use serde_json::Value;
#[test]
fn reader_stored_session_vectors_and_authenticated_visibility() {
    let corpus_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance/core/reader/reader-v1.json");
    let corpus: Value = serde_json::from_slice(&fs::read(&corpus_path).unwrap()).unwrap();
    let vectors = corpus["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["input"]["operation"] == "run_config")
        .collect::<Vec<_>>();
    assert_eq!(vectors.len(), 10);
    let mut f = Fixture::new(None);
    let candidate = snapshot::candidate(&vectors[0]["fixture"]["irInline"]).unwrap();
    let artifacts = Artifacts::from_candidate(candidate, &BTreeMap::new()).unwrap();
    snapshot_publication::publish(&f.root, &artifacts).unwrap();
    f.digest = artifacts.digest().clone();
    let now = plugness_core::ipc_runtime::unix_millis().unwrap();
    let mut request = f.request();
    request.now = now;
    request.measurement.measured_at = now;
    let prepared = session_preflight::prepare(request).unwrap();
    let expected = session_lifecycle::expected_tools(&prepared).unwrap();
    let mut driver = f.driver(Some(json!(expected)), false);
    let mut store = Store::open(&f.root, &f.domain, StoreOptions::default()).unwrap();
    let clock = FakeClock::new(now).unwrap();
    let run = f
        .start_prepared(prepared, &mut store, &mut driver, &clock)
        .unwrap();
    let mut rows = Vec::new();
    for vector in vectors {
        let mut service = plugness_core::service_api::Service {
            root: &f.root,
            store: &mut store,
            domain: &f.domain,
            clock: now,
            secrets: &[],
        };
        let value = service
            .operator_call("reader.query", &vector["input"])
            .unwrap_or_else(|e| panic!("{}: {}", vector["id"], e.message));
        let actual = json!({"result":value["data"]});
        subset(&actual, &vector["expect"], vector["id"].as_str().unwrap());
        if actual["result"]["status"] == "error" {
            assert_eq!(actual["result"]["result"], json!({}));
        }
        rows.push(json!({"id":vector["id"],"root":f.root,"input":vector["input"],"expect":vector["expect"],"actual":actual}));
    }
    let authority = plugness_core::operator_auth::Authority::generate().unwrap();
    let registry = std::sync::Arc::new(plugness_core::agent_auth::Registry::for_project(
        &f.root, &f.domain,
    ));
    let token = fs::read_to_string(f.root.join(format!(
        ".plugness/state/sessions/{}/agent.token",
        run.session
    )))
    .unwrap();
    let mut gate = plugness_core::ipc_hello::Gate::new(&authority, "reader-vector-agent".into())
        .with_agents(registry);
    gate.receive("ipc.hello",Some(&json!({"protocol":1,"role":"agent","session":run.session,"token":token,"client":{"name":"reader-vector","version":"1","language":"rust"}})),false).unwrap();
    for operation in [
        "role",
        "effective_config",
        "provenance",
        "run_config",
        "diagnostics",
        "list",
    ] {
        let mut service = plugness_core::service_api::Service {
            root: &f.root,
            store: &mut store,
            domain: &f.domain,
            clock: now,
            secrets: &[],
        };
        let response = service
            .call(
                &gate,
                "reader.query",
                &json!({"operation":operation,"role":"other","attempt_id":"attempt"}),
            )
            .unwrap_or_else(|e| panic!("agent {operation}: {}", e.message));
        assert_eq!(response["status"], "error", "{response}");
        assert_eq!(response["data"]["reason"], "access_denied", "{response}");
    }
    if let Some(output) = std::env::var_os("PLUGNESS_READER_VECTORS_OUT") {
        let output = PathBuf::from(output);
        fs::create_dir_all(&output).unwrap();
        let requests = output.join("session-requests.json");
        fs::write(&requests, serde_json::to_vec_pretty(&rows).unwrap()).unwrap();
        let python = std::env::var_os("PLUGNESS_READER_PYTHON").expect("Python path required");
        let core = std::env::var_os("PLUGNESS_READER_CORE")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_plugness").into());
        let mut command = std::process::Command::new("node");
        command
            .arg(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../tools/conformance/test-reader-vectors.mjs"),
            )
            .arg(core)
            .arg(&requests)
            .arg(python)
            .arg(&corpus_path)
            .arg(&output)
            .env("PLUGNESS_READER_MATERIALIZED", "1");
        command
            .stdout(fs::File::create(output.join("harness.stdout.log")).unwrap())
            .stderr(fs::File::create(output.join("harness.stderr.log")).unwrap());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command.spawn_alone().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(180);
        let mut heartbeat = std::time::Instant::now();
        loop {
            if heartbeat.elapsed() >= Duration::from_secs(2) {
                store
                    .heartbeat_lease(
                        &f.domain,
                        "task-1",
                        "owner",
                        plugness_core::ipc_runtime::unix_millis().unwrap(),
                    )
                    .unwrap();
                heartbeat = std::time::Instant::now();
            }
            if let Some(status) = child.try_wait().unwrap() {
                assert!(
                    status.success(),
                    "{}",
                    fs::read_to_string(output.join("harness.stderr.log")).unwrap()
                );
                break;
            }
            if std::time::Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("Reader surface deadline");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        fs::write(output.join("authentication.json"),json!({"passed":true,"operations":6,"authentication":"persisted admitted-session token and live agent Gate","fake_host":true,"vendor_gate":false}).to_string()).unwrap();
    }
    driver.stop().unwrap();
}
fn subset(actual: &Value, expected: &Value, path: &str) {
    match expected {
        Value::Object(fields) => {
            assert!(actual.is_object(), "{path}: {actual}");
            for (k, v) in fields {
                subset(&actual[k], v, &format!("{path}/{k}"));
            }
        }
        Value::Array(_) => assert_eq!(actual, expected, "{path}"),
        _ => assert_eq!(actual, expected, "{path}"),
    }
}
