use super::*;
use crate::operator_auth::Authority;
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(std::path::PathBuf);
impl Fixture {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "plugness-service-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[test]
fn shared_dispatch_common_params_and_bless_preserve_nonexpected_data() {
    let f = Fixture::new();
    let d = "d".parse().unwrap();
    let mut store = Store::open(&f.0, &d, Default::default()).unwrap();
    let a = Authority::generate().unwrap();
    let gate = Gate::local(&a);
    let mut s = Service {
        root: &f.0,
        store: &mut store,
        domain: &d,
        clock: 0,
        secrets: &[],
    };
    assert_eq!(
        s.call(&gate, "ledger.list", &json!({"domain":"d"}))
            .ok()
            .unwrap()["data"]["tasks"],
        json!([])
    );
    assert_eq!(
        s.call(&gate, "ledger.list", &json!({"extra":true}))
            .unwrap_err()
            .code,
        -32602
    );
    assert_eq!(
        s.call(&gate, "ledger.list", &json!({"domain":"other"}))
            .ok()
            .unwrap()["data"]["reason"],
        "domain_mismatch"
    );
    let input = json!({"operation":"ledger.list","params":{},"clock":"1970-01-01T09:00:00+09:00"});
    let v = json!({"description":"retain me","input":input,"expected":{"old":true}});
    let file = f.0.join("vector.json");
    std::fs::write(&file, serde_json::to_vec(&v).unwrap()).unwrap();
    let before = std::fs::read(&file).unwrap();
    let dry = s
        .call(
            &gate,
            "conformance.bless",
            &json!({"paths":["vector.json"],"reason":"fixture correction","dry_run":true}),
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(dry["data"]["written"], false);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    let done = s
        .call(
            &gate,
            "conformance.bless",
            &json!({"paths":["vector.json"],"reason":"fixture correction"}),
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(done["data"]["written"], true);
    let after: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(after["description"], v["description"]);
    assert_eq!(after["input"], v["input"]);
    assert_eq!(after["expected"]["data"]["tasks"], json!([]));
    assert_eq!(
        s.call(
            &gate,
            "conformance.call",
            &json!({"operation":"conformance.call","params":{}})
        )
        .unwrap_err()
        .code,
        -32602
    );
}
#[test]
fn agent_operator_denial_is_audited_and_connection_identity_cannot_be_forged() {
    let f = Fixture::new();
    let volume = f.0.join("volume");
    let private = plugness_platform::PrivateDirectory::create(&volume).unwrap();
    let d = "d".parse().unwrap();
    let mut store = Store::open(&f.0, &d, Default::default()).unwrap();
    let registry = std::sync::Arc::new(crate::agent_auth::Registry::default());
    registry
        .issue(
            crate::agent_auth::Identity {
                session: "s".into(),
                domain: "d".into(),
                blueprint: "b".into(),
                epoch: 1,
            },
            &volume,
        )
        .unwrap();
    let token = std::fs::read_to_string(volume.join("agent.token")).unwrap();
    let authority = Authority::generate().unwrap();
    let mut gate = Gate::new(&authority, "agent".into()).with_agents(registry.clone());
    gate.receive("ipc.hello",Some(&json!({"protocol":1,"role":"agent","session":"s","token":token,"client":{"name":"test","version":"1","language":"rust"}})),false).unwrap();
    let mut s = Service {
        root: &f.0,
        store: &mut store,
        domain: &d,
        clock: 0,
        secrets: &[],
    };
    assert_eq!(
        s.call(&gate, "approval.decide", &json!({}))
            .unwrap_err()
            .code,
        -32013
    );
    let raw: String = s
        .store
        .connection
        .query_row("SELECT payload FROM trail WHERE type='decision'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(raw.contains("operator_op_from_agent"));
    assert!(!raw.contains(&token));
    registry.revoke("s").unwrap();
    assert_eq!(
        s.call(&gate, "ledger.list", &json!({})).unwrap_err().code,
        -32012
    );
    drop(private);
}
#[test]
fn committed_terminal_event_is_replayed_and_unsubscribe_removes_it() {
    let f = Fixture::new();
    let d = "d".parse().unwrap();
    let mut store = Store::open(&f.0, &d, Default::default()).unwrap();
    let bp = "b".parse().unwrap();
    store.create_session_task(&d, "t", &bp, 0).unwrap();
    store
        .claim_session_task(
            &d,
            &crate::session_store::Claim {
                task_id: "t",
                owner: "worker",
                lease_id: "lease",
                clock: 1,
                lease_ms: 10000,
                max_concurrent: 1,
                budget_open: true,
            },
        )
        .unwrap();
    let fingerprint = "a".repeat(64).parse().unwrap();
    store
        .start_session_attempt(
            &d,
            &crate::session_store::StartAttempt {
                task_id: "t",
                owner: "worker",
                attempt_id: "attempt",
                session_id: "session",
                host: "codex",
                fingerprint: &fingerprint,
                clock: 2,
                host_pid: None,
            },
        )
        .unwrap();
    let authority = Authority::generate().unwrap();
    let gate = Gate::local(&authority);
    let mut s = Service {
        root: &f.0,
        store: &mut store,
        domain: &d,
        clock: 3,
        secrets: &[],
    };
    let current = s
        .call(
            &gate,
            "session.result",
            &json!({"session_id":"session","wait":false}),
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(current["data"]["status"], "running");
    assert_eq!(current["data"]["final"], false);
    let timeout = s
        .call(
            &gate,
            "session.result",
            &json!({"session_id":"session","timeout_ms":1}),
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(timeout["data"]["final"], false);
    let sub = s
        .call(
            &gate,
            "events.subscribe",
            &json!({"session":"session","from_seq":0}),
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    s.store
        .append_masked_event(
            &d,
            &plugness_ir::trail_record::Event {
                kind: "state_transition".into(),
                time: 4,
                session: Some("session".into()),
                task: Some("t".into()),
                attempt: Some("attempt".into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"from":"cancelling","to":"cancelled","reason":"host_exited"}),
            },
        )
        .unwrap();
    let events = s.events(&gate).ok().unwrap();
    let last = events.last().unwrap();
    let bytes = plugness_ir::ipc_wire::encode_line(last).unwrap();
    let event: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(event["method"], "event");
    assert_eq!(event["params"]["event"]["type"], "state_change");
    assert_eq!(event["params"]["event"]["data"]["to"], "cancelled");
    assert_eq!(event["params"]["event"]["time"], "1970-01-01T00:00:00.004Z");
    assert!(s.events(&gate).ok().unwrap().is_empty());
    assert_eq!(
        s.call(
            &gate,
            "events.unsubscribe",
            &json!({"subscription":sub["data"]["subscription"]})
        )
        .ok()
        .unwrap()["data"]["removed"],
        true
    );
}
#[test]
fn ledger_cursor_and_cache_age_purge_are_domain_scoped_and_audited() {
    let f = Fixture::new();
    let d = "d".parse().unwrap();
    let mut store = Store::open(&f.0, &d, Default::default()).unwrap();
    let bp = "b".parse().unwrap();
    for id in ["a", "b", "c"] {
        store.create_session_task(&d, id, &bp, 0).unwrap();
    }
    store.connection.execute("INSERT INTO result_cache(domain,key,blueprint_hash,data_version,plugness_version,result,created,expires) VALUES('d','old','hash','v','1','{}',0,100000),('d','new','hash','v','1','{}',9000,100000)",[]).unwrap();
    let authority = Authority::generate().unwrap();
    let gate = Gate::local(&authority);
    let mut s = Service {
        root: &f.0,
        store: &mut store,
        domain: &d,
        clock: 10000,
        secrets: &[],
    };
    let first = s
        .call(&gate, "ledger.list", &json!({"limit":2}))
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(first["data"]["complete"], false);
    assert_eq!(first["data"]["cursor"], "b");
    let next = s
        .call(&gate, "ledger.list", &json!({"limit":2,"cursor":"b"}))
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(next["data"]["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(next["data"]["complete"], true);
    assert_eq!(
        next["data"]["tasks"][0]["created"],
        "1970-01-01T00:00:00.000Z"
    );
    let vector = json!({"input":{"operation":"cache.purge","params":{"scope":{"older_than":"5s"}},"clock":"1970-01-01T00:00:10Z"},"expected":{}});
    let vector_path = f.0.join("purge-vector.json");
    std::fs::write(&vector_path, serde_json::to_vec(&vector).unwrap()).unwrap();
    let before = std::fs::read(&vector_path).unwrap();
    let dry = s
        .call(
            &gate,
            "conformance.bless",
            &json!({"paths":["purge-vector.json"],"reason":"isolated mutation","dry_run":true}),
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(dry["data"]["written"], false);
    assert_eq!(std::fs::read(&vector_path).unwrap(), before);
    let untouched: u64 = s
        .store
        .connection
        .query_row("SELECT COUNT(*) FROM result_cache", [], |r| r.get(0))
        .unwrap();
    assert_eq!(untouched, 2);
    let purged = s
        .call(&gate, "cache.purge", &json!({"scope":{"older_than":"5s"}}))
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(purged["data"]["purged"], 1);
    let count: u64 = s
        .store
        .connection
        .query_row(
            "SELECT COUNT(*) FROM trail WHERE type='config_change'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}
#[test]
fn authenticated_library_callback_routes_preserve_owner_lifetime() {
    let f = Fixture::new();
    let d = "d".parse().unwrap();
    let mut store = Store::open(&f.0, &d, Default::default()).unwrap();
    let authority = Authority::generate().unwrap();
    let gate = Gate::local(&authority);
    let mut s = Service {
        root: &f.0,
        store: &mut store,
        domain: &d,
        clock: 0,
        secrets: &[],
    };
    let registered = s
        .call(
            &gate,
            "library.callback.register",
            &json!({"name":"service-rule","kind":"rule"}),
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    let ticket = registered["data"]["registration"].clone();
    let root = f.0.clone();
    let worker = std::thread::spawn(move || {
        crate::callback_registry::invoke(
            &root,
            "service-rule",
            "rule",
            json!({"id":"real-request"}),
            std::time::Duration::from_secs(2),
        )
        .unwrap()
    });
    let job = loop {
        let value = s
            .call(
                &gate,
                "library.callback.next",
                &json!({"registration":ticket}),
            )
            .ok()
            .unwrap()["data"]
            .clone();
        if !value.is_null() {
            break value;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    };
    assert_eq!(job["request"]["id"], "real-request");
    s.call(&gate,"library.callback.complete",&json!({"registration":ticket,"id":job["id"],"response":{"decision":"deny","reason":"actual callback"}})).ok().unwrap();
    assert_eq!(worker.join().unwrap().unwrap()["decision"], "deny");
    drop(gate);
    assert!(
        crate::callback_registry::invoke(
            &f.0,
            "service-rule",
            "rule",
            json!({}),
            std::time::Duration::from_millis(10)
        )
        .is_none()
    );
}

#[test]
fn authenticated_policy_denial_precedes_note_file_and_ledger_mutation() {
    let f = Fixture::new();
    let d: plugness_types::DomainId = "default".parse().unwrap();
    let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":[],"domains":["default"],"policy":["base"],"shield":[],"shared":{"path":"shared","write_subdir":"main","notes":"notes"}}},{"kind":"Policy","name":"base","spec":{"rules":[{"id":"deny-note","tool":"plugness_note_append","decide":"deny"}]}}]});
    let ir =
        plugness_ir::document::normalize_direct_ir(&ir, &"fixture.json".parse().unwrap()).unwrap();
    let artifacts = crate::snapshot_publication::Artifacts::from_candidate(
        plugness_ir::snapshot::candidate(&ir.value).unwrap(),
        &Default::default(),
    )
    .unwrap();
    crate::snapshot_publication::publish(&f.0, &artifacts).unwrap();
    let mut store = Store::open(&f.0, &d, Default::default()).unwrap();
    store
        .create_session_task(&d, "task", &"main".parse().unwrap(), 0)
        .unwrap();
    store
        .claim_session_task(
            &d,
            &crate::session_store::Claim {
                task_id: "task",
                owner: "worker",
                lease_id: "lease",
                clock: 1,
                lease_ms: 60000,
                max_concurrent: 1,
                budget_open: true,
            },
        )
        .unwrap();
    let fingerprint = "a".repeat(64).parse().unwrap();
    let start = crate::session_store::StartAttempt {
        task_id: "task",
        owner: "worker",
        attempt_id: "attempt",
        session_id: "session",
        host: "codex",
        fingerprint: &fingerprint,
        clock: 2,
        host_pid: None,
    };
    store.start_session_attempt(&d, &start).unwrap();
    store.session_running(&d, &start, true).unwrap();
    let projection = json!({"snapshot_id":format!("sha256:{}",artifacts.digest().as_str()),"live_revision_at_start":0,"host":{"name":"codex"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"}});
    let record = json!({"session_id":"session","domain":"default","blueprint":"main","snapshot_id":artifacts.digest().as_str(),"task_id":"task","attempt_id":"attempt","host":"codex","workcell":{"mode":"copy","path":f.0,"base_commit":"none"},"fingerprint":projection,"fingerprint_sha256":plugness_ir::canonical::hash(&projection).unwrap(),"brief_sha256":"b".repeat(64),"launched_by":"plugness","live_revision_at_start":0,"copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
    crate::session_record::create(&f.0, &d, &"session".parse().unwrap(), &record).unwrap();
    crate::agent_auth::issue_session(&f.0, &mut store, &d, "session", "main", "task").unwrap();
    let registry = std::sync::Arc::new(crate::agent_auth::Registry::for_project(&f.0, &d));
    let token =
        std::fs::read_to_string(f.0.join(".plugness/state/sessions/session/agent.token")).unwrap();
    let authority = Authority::generate().unwrap();
    let mut gate = Gate::new(&authority, "agent".into()).with_agents(registry);
    gate.receive("ipc.hello",Some(&json!({"protocol":1,"role":"agent","session":"session","token":token,"client":{"name":"test","version":"1","language":"rust"}})),false).unwrap();
    let before = store.session_task(&d, "task").unwrap();
    let mut service = Service {
        root: &f.0,
        store: &mut store,
        domain: &d,
        clock: 3,
        secrets: &[],
    };
    let response = service
        .call(
            &gate,
            "note.append",
            &json!({"name":"review","text":"must not persist"}),
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(response["data"]["reason"], "policy_denied", "{response}");
    // The directories exist before the first call; no note was written.
    let notes = f.0.join("shared/default/notes");
    assert!(!notes.exists() || std::fs::read_dir(notes).unwrap().next().is_none());
    let count: u64 = service
        .store
        .connection
        .query_row("SELECT COUNT(*) FROM shared_notes", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
    let after = service.store.session_task(&d, "task").unwrap();
    assert_eq!(before.state, after.state);
    assert_eq!(before.updated, after.updated);
    assert_eq!(before.contract_version, after.contract_version);
    let rows = service
        .store
        .query_trail(
            &d,
            &crate::trail_store::Query {
                kind: Some("decision".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(rows.records.len(), 1);
    assert_eq!(rows.records[0]["session"], "session");
    assert_eq!(rows.records[0]["task"], "task");
    assert!(rows.records[0]["payload_digest"].is_string());
    assert!(!rows.records[0].to_string().contains(&token));
}
