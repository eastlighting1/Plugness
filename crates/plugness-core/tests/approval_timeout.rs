use plugness_core::{
    manifest_document::Manifest,
    pinned_decision::{Admitted, Identity, Pinned, Workspace},
    snapshot_publication::{self, Artifacts},
    sqlite_store::{Options, Store},
};
use plugness_ir::{
    canonical,
    decision_configuration::Config,
    document, snapshot,
    tool_exposure::{Role, Session},
};
use plugness_types::Sha256;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-approval-timeout-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }
    fn publish(&self, timeout: Option<&str>) -> (Sha256, Vec<String>) {
        let mut input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"project-special","spec":{"default_domain":"main","domains":[{"id":"main"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":["Read"],"shield":[],"policy":["base"]}},
            {"kind":"Policy","name":"base","spec":{"rules":[{"id":"read","tool":"Read","decide":"ask"}]}}
        ]});
        if let Some(timeout) = timeout {
            input["resources"][0]["spec"]["approvals"] = json!({"timeout":timeout});
        }
        let normalized =
            document::normalize_direct_ir(&input, &"config.json".parse().unwrap()).unwrap();
        let config = Config::compile(
            &normalized.value,
            "worker",
            Session {
                role: Role::Main,
                task_bound: false,
            },
        )
        .unwrap();
        assert_eq!(config.project_name(), "project-special");
        let tools = config.port().tools().iter().cloned().collect();
        let artifacts = Artifacts::from_candidate(
            snapshot::candidate(&normalized.value).unwrap(),
            &BTreeMap::new(),
        )
        .unwrap();
        snapshot_publication::publish(&self.root, &artifacts).unwrap();
        (artifacts.digest().clone(), tools)
    }
    fn admit(&self, timeout: Option<&str>) -> Admitted {
        let (digest, tools) = self.publish(timeout);
        let domain = "main".parse().unwrap();
        let mut store = Store::open(&self.root, &domain, Options::default()).unwrap();
        let manifest=Manifest::from_value(&json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"test","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":100},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{},"controlled_options":[]})).unwrap();
        Pinned::load(
            &self.root,
            &digest,
            "worker",
            Identity {
                session: "session".parse().unwrap(),
                domain,
                role: Role::Main,
                task: None,
            },
        )
        .unwrap()
        .admit(
            &mut store,
            manifest,
            &tools,
            100,
            0,
            Workspace {
                workcell: &self.root,
                shared: None,
            },
        )
        .unwrap()
    }
    fn live(&self, domain: Value, session: Value) {
        let mut history = vec![];
        for (rev, session_id, values, path) in [
            (1, None, domain, "domain/main.yaml"),
            (2, Some("session"), session, "session/session.yaml"),
        ] {
            let scope = json!({"domain":"main","session":session_id});
            let digest = canonical::hash(&values).unwrap();
            let doc = json!({"plugness_live":1,"scope":scope,"revision":rev,"sha256":digest,"updated":100,"values":values,"approvals":{}});
            let path = self.root.join(".plugness/live").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, canonical::to_vec(&doc).unwrap()).unwrap();
            history.extend(canonical::to_vec(&json!({"rev":rev,"time":100,"scope":scope,"actor":"operator","op":"set","keys":{},"approval_id":null,"file_sha256":digest})).unwrap());
            history.push(b'\n');
        }
        fs::write(self.root.join(".plugness/live/history.jsonl"), history).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn pinned_default_and_explicit_timeout_ignore_new_active_snapshot() {
    let fixture = Fixture::new();
    let admitted = fixture.admit(None);
    assert_eq!(admitted.approval_timeout_ms(), Ok(900_000));
    fixture.publish(Some("1s"));
    assert_eq!(admitted.approval_timeout_ms(), Ok(900_000));
    let another = Fixture::new();
    assert_eq!(
        another.admit(Some("1500ms")).approval_timeout_ms(),
        Ok(1500)
    );
}
#[test]
fn exact_project_live_timeout_selects_session_then_domain_and_reads_each_creation() {
    let fixture = Fixture::new();
    let admitted = fixture.admit(Some("2m"));
    fixture.live(
        json!({"Project/project-special:spec.approvals.timeout":"30s"}),
        json!({}),
    );
    assert_eq!(admitted.approval_timeout_ms(), Ok(30_000));
    fixture.live(
        json!({"Project/project-special:spec.approvals.timeout":"30s"}),
        json!({"Project/project-special:spec.approvals.timeout":"1500ms"}),
    );
    assert_eq!(admitted.approval_timeout_ms(), Ok(1500));
    fixture.live(
        json!({}),
        json!({"Project/project-special:spec.approvals.timeout":"3m"}),
    );
    assert_eq!(admitted.approval_timeout_ms(), Ok(180_000));
}
#[test]
fn invalid_or_shadowed_live_values_and_stop_have_no_timeout_fallback() {
    let fixture = Fixture::new();
    let admitted = fixture.admit(None);
    for domain in [
        json!({"Project/wrong:spec.approvals.timeout":"1s"}),
        json!({"Project/project-special:spec.approvals.timeout":4}),
    ] {
        fixture.live(
            domain,
            json!({"Project/project-special:spec.approvals.timeout":"2s"}),
        );
        assert_eq!(admitted.approval_timeout_ms(), Err("live_corrupt"));
    }
    fixture.live(json!({"control.stop":true}), json!({"control.stop":false}));
    assert_eq!(admitted.approval_timeout_ms(), Err("stopped"));
}
#[test]
fn corrupt_history_and_recovery_required_remain_distinct() {
    let fixture = Fixture::new();
    let admitted = fixture.admit(None);
    fixture.live(json!({}), json!({}));
    fs::write(
        fixture.root.join(".plugness/live/history.jsonl"),
        b"broken\n",
    )
    .unwrap();
    assert_eq!(admitted.approval_timeout_ms(), Err("live_corrupt"));
    fixture.live(json!({}), json!({}));
    fs::write(fixture.root.join(".plugness/live/history.jsonl"), b"").unwrap();
    assert_eq!(
        admitted.approval_timeout_ms(),
        Err("live_recovery_required")
    );
}
#[test]
fn unavailable_pinned_root_does_not_use_start_timeout() {
    let fixture = Fixture::new();
    let admitted = fixture.admit(None);
    let moved = fixture.root.with_extension("temporarily-unavailable");
    // A scanner can briefly hold a newly created database open on Windows.
    let rename = |from: &PathBuf, to: &PathBuf| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            match fs::rename(from, to) {
                Ok(()) => break,
                Err(e) if cfg!(windows) && e.raw_os_error() == Some(32)
                    && std::time::Instant::now() < deadline =>
                    std::thread::sleep(std::time::Duration::from_millis(20)),
                Err(e) => panic!("rename fixture: {e}"),
            }
        }
    };
    rename(&fixture.root, &moved);
    let result = admitted.approval_timeout_ms();
    rename(&moved, &fixture.root);
    assert_eq!(result, Err("live_read_failed"));
}

#[test]
fn regular_file_live_ancestor_is_corrupt_not_absent() {
    let fixture = Fixture::new();
    let admitted = fixture.admit(None);
    fs::write(fixture.root.join(".plugness/live"), b"not a directory").unwrap();
    assert_eq!(admitted.approval_timeout_ms(), Err("live_corrupt"));
}
