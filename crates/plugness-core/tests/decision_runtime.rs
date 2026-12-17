use plugness_core::{
    decision_record::Context,
    decision_runtime::{self, Call, Live, RecordedOutcome, Session},
    fence_host_inputs::Runtime,
    manifest_document::Manifest,
    policy_path_context::Roots,
    sqlite_store::{Options, Store},
    trail_store::{PayloadStorage, Query},
};
use plugness_ir::{
    decision::{Decision, ExtensionResult, ExtensionRound, Level, OnFlag, Outcome},
    delegation::Rules,
    policy_set::PolicySet,
    tool_exposure::{Role, Session as RoleSession},
    tool_fence::{Fence, Network},
    tool_port::Port,
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    workcell: PathBuf,
    domain: DomainId,
    manifest: Manifest,
    port: Port,
    fence: Fence,
    policy: PolicySet,
    delegation: Rules,
}
impl Fixture {
    fn new(extensions: Value) -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-decision-runtime-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let workcell = root.join("workcell");
        fs::create_dir_all(&workcell).unwrap();
        let blueprint =
            json!({"instructions":"test","tools":["Read","Write"],"policy":["base"],"shield":[]});
        let manifest = Manifest::from_value(&json!({
            "formatVersion":1,"profile":{"host":"claude","manifest_version":"test",
                "version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},
                "hook_timeout":"none","tools":["Read","Write"],"instruction_limit":100},
            "input_extractors":[{"tool":"Write","matcher":"path","pointer":"/path"}],
            "tool_metadata":{"Read":{"kind":"other","effect":"read"},"Write":{"kind":"other","effect":"write"}},
            "payload_fields":{},"controlled_options":[]
        })).unwrap();
        let port = Port::compile(
            &json!({}),
            &blueprint,
            RoleSession {
                role: Role::Main,
                task_bound: false,
            },
        )
        .unwrap();
        let fence = Fence::compile(&blueprint).unwrap();
        let policy = PolicySet::compile(&json!({}),&blueprint,&[json!({"kind":"Policy","name":"base","spec":{
            "rules":[{"id":"read","tool":"Read","decide":"allow"},{"id":"write","tool":"Write","decide":"allow"}],"extensions":extensions}})]).unwrap();
        let delegation = Rules::compile("main", &blueprint).unwrap();
        Self {
            root,
            workcell,
            domain: "default".parse().unwrap(),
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
            web: false,
            on_flag: OnFlag::Mark,
        }
    }
    fn context(&self, tool: &str, input: Value) -> Context {
        Context {
            domain: self.domain.clone(),
            session: "session".into(),
            task: None,
            attempt: None,
            role: "main".into(),
            host: "claude".into(),
            phase: "pre_tool".into(),
            tool: tool.into(),
            tool_input: input,
            snapshot_id: "a".repeat(64).parse().unwrap(),
            extension_results: json!([{"caller":"must be replaced"}]),
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
fn live() -> Live<'static> {
    Live {
        revision: 7,
        stop: false,
        shield_flag: false,
        web: None,
        on_flag: None,
        policy: None,
        delegation: None,
    }
}
fn call<'a>(
    context: &'a Context,
    extensions: &'a [ExtensionResult],
    round: ExtensionRound,
) -> Call<'a> {
    Call {
        context,
        target: None,
        chain: &[],
        runtime: Runtime {
            network: Network::None,
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        },
        extensions,
        round,
        clock: 42,
    }
}
fn final_decision(outcome: Outcome) -> Decision {
    match outcome {
        Outcome::Final(decision) => decision,
        _ => panic!("expected final decision"),
    }
}

#[test]
fn stage_priority_precedes_bad_input_and_real_path_policy_composition() {
    let fixture = Fixture::new(json!([]));
    let mut session = fixture.session();
    let missing = fixture.root.join("absent-root");
    session.roots.cwd = &missing;
    let mut context = fixture.context("Write", json!({"path":null}));
    context.domain = "other".parse().unwrap();
    let mut state = live();
    state.stop = true;
    let stopped = final_decision(decision_runtime::evaluate(
        &session,
        &state,
        &call(&context, &[], ExtensionRound::First),
    ));
    assert_eq!(stopped.reason, "stopped");
    assert_eq!(stopped.stages.len(), 1);
    state.stop = false;
    let mismatch = final_decision(decision_runtime::evaluate(
        &session,
        &state,
        &call(&context, &[], ExtensionRound::First),
    ));
    assert_eq!(mismatch.reason, "domain_mismatch");
    assert_eq!(mismatch.stages.len(), 2);
    context.domain = fixture.domain.clone();
    context.tool = "Unknown".into();
    let denied = final_decision(decision_runtime::evaluate(
        &session,
        &state,
        &call(&context, &[], ExtensionRound::First),
    ));
    assert_eq!(denied.reason, "not_in_port");
    assert_eq!(denied.stages.len(), 3);

    let session = fixture.session();
    let read = fixture.context("Read", json!({}));
    assert_eq!(
        final_decision(decision_runtime::evaluate(
            &session,
            &state,
            &call(&read, &[], ExtensionRound::First)
        ))
        .decision,
        Level::Allow
    );
    let inside = fixture.context("Write", json!({"path":"new.txt"}));
    assert_eq!(
        final_decision(decision_runtime::evaluate(
            &session,
            &state,
            &call(&inside, &[], ExtensionRound::First)
        ))
        .decision,
        Level::Allow
    );
    let outside = fixture.context("Write", json!({"path":"../outside.txt"}));
    let denied = final_decision(decision_runtime::evaluate(
        &session,
        &state,
        &call(&outside, &[], ExtensionRound::First),
    ));
    assert_eq!(denied.reason, "fence");
    assert_eq!(denied.stages.len(), 3);
    assert!(!fixture.workcell.join("new.txt").exists());
    let live_policy=PolicySet::compile(&json!({}),&json!({"policy":["tight"]}),&[json!({"kind":"Policy","name":"tight","spec":{"rules":[{"id":"read","tool":"Read","decide":"deny"}]}})]).unwrap();
    let mut state = live();
    state.policy = Some(&live_policy);
    let denied = final_decision(decision_runtime::evaluate(
        &session,
        &state,
        &call(&read, &[], ExtensionRound::First),
    ));
    assert_eq!(denied.reason, "rule:tight/read");
    assert_eq!(denied.live_revision, 7);
}

#[test]
fn domain_mismatch_is_audited_in_the_session_domain() {
    let fixture = Fixture::new(json!([]));
    let session = fixture.session();
    let mut context = fixture.context("Read", json!({}));
    context.domain = "other".parse().unwrap();
    let mut store = Store::open(&fixture.root, &fixture.domain, Options::default()).unwrap();
    let RecordedOutcome::Final(recorded) = decision_runtime::record(
        &mut store,
        &session,
        &live(),
        &call(&context, &[], ExtensionRound::First),
        &[],
        PayloadStorage::Full,
    ) else {
        panic!("final expected")
    };
    assert_eq!(recorded.decision.reason, "domain_mismatch");
    assert_eq!(recorded.seq, Some(1));
    let page = store
        .query_trail(&fixture.domain, &Query::default())
        .unwrap();
    assert_eq!(page.records[0]["domain"], fixture.domain.as_str());
    assert_eq!(
        page.records[0]["payload"]["stages"][1]["request_domain"],
        "other"
    );
    assert_eq!(
        page.records[0]["payload"]["stages"][1]["target_domain"],
        fixture.domain.as_str()
    );
    assert_eq!(context.domain.as_str(), "other");
}
#[test]
fn extension_pending_never_records_final_answer_and_readonly_failure_denies() {
    let fixture = Fixture::new(json!(["check"]));
    let session = fixture.session();
    let state = live();
    let context = fixture.context("Read", json!({}));
    let mut store = Store::open(&fixture.root, &fixture.domain, Options::default()).unwrap();
    let pending = decision_runtime::record(
        &mut store,
        &session,
        &state,
        &call(&context, &[], ExtensionRound::First),
        &[],
        PayloadStorage::Full,
    );
    match pending {
        RecordedOutcome::NeedsExtensions(Outcome::NeedsExtensions { names, .. }) => {
            assert_eq!(names, vec!["check"])
        }
        _ => panic!("pending extensions expected"),
    }
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 0);
    let extensions = [ExtensionResult {
        name: "check".into(),
        decision: Level::Ask,
        reason: "review".into(),
    }];
    let final_call = call(&context, &extensions, ExtensionRound::Final);
    let RecordedOutcome::Final(recorded) = decision_runtime::record(
        &mut store,
        &session,
        &state,
        &final_call,
        &[],
        PayloadStorage::Full,
    ) else {
        panic!("final expected")
    };
    assert_eq!(recorded.decision.decision, Level::Ask);
    assert_eq!(recorded.decision.reason, "extension:check");
    assert_eq!(recorded.seq, Some(1));
    let mut reader =
        Store::open_readonly(&fixture.root, &fixture.domain, Options::default()).unwrap();
    let page = reader
        .query_trail(&fixture.domain, &Query::default())
        .unwrap();
    assert_eq!(page.records.len(), 1);
    assert_eq!(page.records[0]["time"], 42);
    assert_eq!(
        page.records[0]["payload"]["extension_results"],
        json!([{"name":"check","decision":"ask","reason":"review"}])
    );
    let RecordedOutcome::Final(failed) = decision_runtime::record(
        &mut reader,
        &session,
        &state,
        &final_call,
        &[],
        PayloadStorage::Full,
    ) else {
        panic!("final expected")
    };
    assert_eq!(failed.decision.decision, Level::Deny);
    assert_eq!(failed.decision.reason, "trail_write_failed");
    assert!(failed.seq.is_none());
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 1);
    // Native controlled-host adapter: write-before-allow failure suppresses
    // actual execution; disabling this gate demonstrably executes the child.
    for enforce in [true, false] {
        if !enforce || failed.decision.decision == Level::Allow {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .current_dir(&fixture.workcell)
                .args(["--exact", "native_trail_effect_child", "--ignored"])
                .output()
                .unwrap();
            assert!(output.status.success());
        }
        assert_eq!(fixture.workcell.join("forbidden-effect").exists(), !enforce);
    }
}

#[test]
#[ignore = "native subprocess fixture invoked by the Trail parent test"]
fn native_trail_effect_child() {
    fs::write("forbidden-effect", b"executed without durable decision").unwrap();
}
