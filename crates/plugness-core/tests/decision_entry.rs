use plugness_core::{
    decision_entry::{self, Context, Evaluation, Recorded},
    decision_record,
    decision_runtime::{Call, RecordedOutcome, Session},
    fence_host_inputs::Runtime,
    live_preparation,
    manifest_document::Manifest,
    policy_path_context::Roots,
    sqlite_store::{Options, Store},
    trail_store::PayloadStorage,
};
use plugness_ir::{
    canonical,
    decision::{Decision, ExtensionRound, Level, OnFlag, Outcome},
    delegation::Rules,
    live_binding::{Catalog, Resource},
    live_control::Controls,
    policy_set::PolicySet,
    tool_exposure::{Role, Session as RoleSession},
    tool_fence::{Fence, Network},
    tool_port::Port,
};
use plugness_types::{DomainId, Name};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn mismatched_request_session_is_audited_under_the_bound_session() {
    let fixture = Fixture::new();
    let session = fixture.session();
    let context = fixture.entry_context();
    let mut request = fixture.request();
    request.session = "other-session".into();
    let call = call(&request);
    let denied = decision(decision_entry::evaluate(&session, &context, &call));
    assert_eq!(denied.decision, Level::Deny);
    assert_eq!(denied.reason, "malformed_request");
    let mut store = Store::open(&fixture.root, &fixture.domain, Options::default()).unwrap();
    let Recorded::Decision(RecordedOutcome::Final(recorded)) = decision_entry::record(
        &mut store,
        &session,
        &context,
        &call,
        &[],
        PayloadStorage::Full,
    ) else {
        panic!("final record expected")
    };
    assert_eq!(recorded.decision.reason, "malformed_request");
    assert_eq!(recorded.seq, Some(1));
    let page = store
        .query_trail(
            &fixture.domain,
            &plugness_core::trail_store::Query::default(),
        )
        .unwrap();
    assert_eq!(page.records.len(), 1);
    let row = &page.records[0];
    assert_eq!(row["session"], fixture.id.as_str());
    let stages = row["payload"]["stages"].as_array().unwrap();
    assert!(
        stages
            .iter()
            .any(|stage| stage["request_session"] == "other-session"
                && stage["target_session"] == fixture.id.as_str()
                && stage["reason"] == "malformed_request")
    );
    assert_eq!(request.session, "other-session");
}

struct Fixture {
    root: PathBuf,
    workcell: PathBuf,
    domain: DomainId,
    id: Name,
    project: Value,
    blueprint: Value,
    policies: Vec<Value>,
    controls: Controls,
    catalog: Catalog,
    manifest: Manifest,
    port: Port,
    fence: Fence,
    policy: PolicySet,
    delegation: Rules,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-decision-entry-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let workcell = root.join("workcell");
        fs::create_dir_all(&workcell).unwrap();
        fs::create_dir_all(root.join(".plugness/live/domain")).unwrap();
        let project = json!({});
        let blueprint = json!({"instructions":"test","tools":["Read"],"policy":["base"],"shield":[],"web":"on"});
        let policies = vec![json!({"kind":"Policy","name":"base","spec":{"rules":rules("allow")}})];
        let catalog = Catalog::compile(&[
            Resource {
                kind: "Blueprint",
                name: "main",
                spec: &blueprint,
            },
            Resource {
                kind: "Policy",
                name: "base",
                spec: &policies[0]["spec"],
            },
        ])
        .unwrap();
        let manifest = Manifest::from_value(&json!({
            "formatVersion":1,"profile":{"host":"claude","manifest_version":"test",
            "version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},
            "hook_timeout":"none","tools":["Read"],"instruction_limit":100},
            "input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},
            "payload_fields":{},"controlled_options":[]
        }))
        .unwrap();
        let port = Port::compile(
            &project,
            &blueprint,
            RoleSession {
                role: Role::Main,
                task_bound: false,
            },
        )
        .unwrap();
        let fence = Fence::compile(&blueprint).unwrap();
        let policy = PolicySet::compile(&project, &blueprint, &policies).unwrap();
        let delegation = Rules::compile("main", &blueprint).unwrap();
        Self {
            root,
            workcell,
            domain: "default".parse().unwrap(),
            id: "session".parse().unwrap(),
            project,
            blueprint,
            policies,
            controls: Controls::default(),
            catalog,
            manifest,
            port,
            fence,
            policy,
            delegation,
        }
    }
    fn session(&self) -> Session<'_> {
        Session {
            domain: &self.domain,
            port: &self.port,
            fence: &self.fence,
            policy: &self.policy,
            delegation: &self.delegation,
            manifest: &self.manifest,
            roots: Roots {
                project: &self.root,
                cwd: &self.workcell,
                workcell: &self.workcell,
                shared: None,
                own: None,
            },
            web: true,
            on_flag: OnFlag::Mark,
        }
    }
    fn entry_context(&self) -> Context<'_> {
        Context {
            session_id: &self.id,
            blueprint_name: "main",
            shields: &[],
            shield_flag: false,
            live: live_preparation::Context {
                catalog: &self.catalog,
                project: &self.project,
                blueprint: &self.blueprint,
                policies: &self.policies,
                start_controls: &self.controls,
            },
        }
    }
    fn request(&self) -> decision_record::Context {
        decision_record::Context {
            domain: self.domain.clone(),
            session: self.id.as_str().into(),
            task: None,
            attempt: None,
            role: "main".into(),
            host: "claude".into(),
            phase: "pre_tool".into(),
            tool: "Read".into(),
            tool_input: json!({}),
            snapshot_id: "a".repeat(64).parse().unwrap(),
            extension_results: json!([]),
        }
    }
    fn live_path(&self) -> PathBuf {
        self.root.join(".plugness/live/domain/default.yaml")
    }
    fn write_live(&self, changes: &[Value], document_revision: u64) {
        let scope = json!({"domain":"default","session":null});
        let mut history = Vec::new();
        for (index, values) in changes.iter().enumerate() {
            let row = json!({"rev":index+1,"time":42,"scope":scope,"actor":"operator","op":"set","keys":{},"approval_id":null,"file_sha256":canonical::hash(values).unwrap()});
            history.extend(canonical::to_vec(&row).unwrap());
            history.push(b'\n');
        }
        fs::write(self.root.join(".plugness/live/history.jsonl"), history).unwrap();
        let values = changes.last().unwrap();
        let document = json!({"plugness_live":1,"scope":scope,"revision":document_revision,"updated":42,"values":values,"approvals":{},"sha256":canonical::hash(values).unwrap()});
        fs::write(self.live_path(), canonical::to_vec(&document).unwrap()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
fn rules(decide: &str) -> Value {
    json!([{"id":"read","tool":"Read","decide":decide}])
}
fn call(context: &decision_record::Context) -> Call<'_> {
    Call {
        context,
        target: None,
        chain: &[],
        runtime: Runtime {
            network: Network::None,
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        },
        extensions: &[],
        round: ExtensionRound::First,
        clock: 42,
    }
}
fn decision(result: Evaluation) -> Decision {
    match result {
        Evaluation::Decision(Outcome::Final(decision)) => decision,
        _ => panic!("expected final decision"),
    }
}

#[test]
fn each_call_reads_changed_live_revision_and_records_the_result() {
    let fixture = Fixture::new();
    let session = fixture.session();
    let context = fixture.entry_context();
    let request = fixture.request();
    let call = call(&request);
    assert_eq!(
        decision(decision_entry::evaluate(&session, &context, &call)).decision,
        Level::Allow
    );
    let deny = json!({"Policy/base:spec.rules":rules("deny")});
    fixture.write_live(std::slice::from_ref(&deny), 1);
    let mut store = Store::open(&fixture.root, &fixture.domain, Options::default()).unwrap();
    let Recorded::Decision(RecordedOutcome::Final(recorded)) = decision_entry::record(
        &mut store,
        &session,
        &context,
        &call,
        &[],
        PayloadStorage::Full,
    ) else {
        panic!("final record expected")
    };
    assert_eq!(recorded.decision.decision, Level::Deny);
    assert_eq!(recorded.decision.reason, "rule:base/read");
    assert_eq!(recorded.decision.live_revision, 1);
    assert_eq!(recorded.seq, Some(1));
    fixture.write_live(
        &[
            deny.clone(),
            json!({"Policy/base:spec.rules":rules("allow")}),
        ],
        2,
    );
    let next = decision(decision_entry::evaluate(&session, &context, &call));
    assert_eq!(next.decision, Level::Allow);
    assert_eq!(next.live_revision, 2);
    fixture.write_live(
        &[
            deny,
            json!({"Policy/base:spec.rules":rules("allow")}),
            json!({"control.stop":true}),
        ],
        3,
    );
    let stopped = decision(decision_entry::evaluate(&session, &context, &call));
    assert_eq!(stopped.reason, "stopped");
    assert_eq!(stopped.live_revision, 3);
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 1);
}

#[test]
fn malformed_live_denies_and_readonly_trail_failure_denies_without_a_row() {
    let fixture = Fixture::new();
    let session = fixture.session();
    let context = fixture.entry_context();
    let request = fixture.request();
    let call = call(&request);
    fs::write(fixture.live_path(), b"values: [unterminated").unwrap();
    let denied = decision(decision_entry::evaluate(&session, &context, &call));
    assert_eq!(denied.decision, Level::Deny);
    assert_eq!(denied.reason, "live_corrupt");
    fixture.write_live(&[json!({})], 1);
    let mut store = Store::open(&fixture.root, &fixture.domain, Options::default()).unwrap();
    let mut readonly =
        Store::open_readonly(&fixture.root, &fixture.domain, Options::default()).unwrap();
    let Recorded::Decision(RecordedOutcome::Final(failed)) = decision_entry::record(
        &mut readonly,
        &session,
        &context,
        &call,
        &[],
        PayloadStorage::Full,
    ) else {
        panic!("final record expected")
    };
    assert_eq!(failed.decision.decision, Level::Deny);
    assert_eq!(failed.decision.reason, "trail_write_failed");
    assert_eq!(failed.seq, None);
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 0);
}

#[test]
fn ahead_of_history_requires_recovery_without_returning_or_recording_a_decision() {
    let fixture = Fixture::new();
    fixture.write_live(&[json!({})], 2);
    let session = fixture.session();
    let context = fixture.entry_context();
    let request = fixture.request();
    let call = call(&request);
    assert!(matches!(
        decision_entry::evaluate(&session, &context, &call),
        Evaluation::RecoveryRequired
    ));
    let mut store = Store::open(&fixture.root, &fixture.domain, Options::default()).unwrap();
    assert!(matches!(
        decision_entry::record(
            &mut store,
            &session,
            &context,
            &call,
            &[],
            PayloadStorage::Full
        ),
        Recorded::RecoveryRequired
    ));
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 0);
}
