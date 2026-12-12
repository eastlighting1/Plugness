//! Synthetic process/SQLite tests. Authentication remains a unit-test fixture;
//! the executable path is supplied by the checked build, never guessed.
use crate::{
    approval_lifecycle::OperatorDecision,
    codex_approval_decision::Scope,
    codex_approval_transport::{Owner, Status},
    codex_process::{Limits, Process},
    decision_record::Context,
    decision_runtime::Call,
    fence_host_inputs::Runtime,
    manifest_document::Manifest,
    operator_auth::{Authority, Connection},
    pinned_decision::{Admitted, HostEnvironment, Identity, Pinned, Workspace},
    snapshot_publication::{self, Artifacts},
    sqlite_store::{Options, PATH, Store},
    trail_store::{PayloadStorage, Query},
};
use plugness_ir::{
    canonical,
    codex_approval::Parsed,
    codex_wire::Message,
    decision::{ExtensionRound, Level},
    document, snapshot,
    tool_exposure::{Role, Session as RoleSession},
    tool_fence::Network,
    tool_port::Port,
};
use plugness_types::{DomainId, Sha256};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    domain: DomainId,
    digest: Sha256,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-human-resolve-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}},"approvals":{"timeout":"15m"}}},
            {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"policy":["base"],"shield":[],"web":"on","fence":{"shell":"on"}}},
            {"kind":"Policy","name":"base","spec":{"rules":[{"id":"read","tool":"Read","decide":"ask"}]}}
        ]});
        let normalized =
            document::normalize_direct_ir(&input, &"config.json".parse().unwrap()).unwrap();
        let artifacts = Artifacts::from_candidate(
            snapshot::candidate(&normalized.value).unwrap(),
            &BTreeMap::new(),
        )
        .unwrap();
        snapshot_publication::publish(&root, &artifacts).unwrap();
        Self {
            root,
            domain: "default".parse().unwrap(),
            digest: artifacts.digest().clone(),
        }
    }
    fn admitted(&self, store: &mut Store) -> Admitted {
        let manifest = Manifest::from_value(&json!({
            "formatVersion":1,"profile":{"host":"codex","manifest_version":"test","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":100},
            "input_extractors":[{"tool":"Read","matcher":"argv","pointer":"/params/command","format":"posix_command"}],"tool_metadata":{"Read":{"kind":"shell","effect":"exec"}},"payload_fields":{},"controlled_options":[]
        })).unwrap();
        let port = Port::compile(
            &json!({}),
            &json!({"instructions":"Work","tools":["Read"],"shield":[]}),
            RoleSession {
                role: Role::Main,
                task_bound: false,
            },
        )
        .unwrap();
        Pinned::load(
            &self.root,
            &self.digest,
            "main",
            Identity {
                session: "session".parse().unwrap(),
                domain: self.domain.clone(),
                role: Role::Main,
                task: None,
            },
        )
        .unwrap()
        .admit(
            store,
            manifest,
            &port.tools().iter().cloned().collect::<Vec<_>>(),
            40,
            0,
            Workspace {
                workcell: &self.root,
                shared: None,
            },
        )
        .unwrap()
    }
    fn process(&self, expected: &str) -> Process {
        let executable = PathBuf::from(std::env::var_os("PLUGNESS_TEST_CODEX_EXE").expect("test-fixtures requires PLUGNESS_TEST_CODEX_EXE from cargo compiler-artifact.executable"));
        assert!(
            executable.is_absolute() && executable.is_file(),
            "explicit synthetic fixture executable required"
        );
        let mut command = Command::new(executable);
        command.arg("approval-bridge")
            .env("PLUGNESS_FIXTURE_APPROVAL_PARAMS",json!({"threadId":"thread","turnId":"turn","itemId":"item","command":"pwd","cwd":self.root}).to_string())
            .env("PLUGNESS_FIXTURE_EXPECT_DECISION",expected)
            .env_remove("PLUGNESS_FIXTURE_APPROVAL_METHOD")
            .env_remove("PLUGNESS_FIXTURE_CANCEL_BEFORE_RESPONSE");
        Process::spawn(&mut command, Limits::default()).unwrap()
    }
    fn context(&self, parsed: &Parsed) -> Context {
        Context {
            domain: self.domain.clone(),
            session: "session".into(),
            task: None,
            attempt: None,
            role: "main".into(),
            host: "codex".into(),
            phase: "approval_request".into(),
            tool: "Read".into(),
            tool_input: parsed.decision_input(),
            snapshot_id: self.digest.clone(),
            extension_results: json!([]),
        }
    }
    fn state(&self, id: &str) -> String {
        rusqlite::Connection::open(self.root.join(PATH))
            .unwrap()
            .query_row(
                "SELECT status FROM approvals WHERE approval_id=?1",
                [id],
                |row| row.get(0),
            )
            .unwrap()
    }
    fn stop(&self) {
        self.live(json!({"control.stop":true}));
    }
    fn live(&self, values: serde_json::Value) {
        let scope = json!({"domain":"default","session":null});
        let hash = canonical::hash(&values).unwrap();
        fs::create_dir_all(self.root.join(".plugness/live/domain")).unwrap();
        let document = json!({"plugness_live":1,"scope":scope,"revision":1,"sha256":hash,"updated":43,"values":values,"approvals":{}});
        fs::write(
            self.root.join(".plugness/live/domain/default.yaml"),
            canonical::to_vec(&document).unwrap(),
        )
        .unwrap();
        let mut history = canonical::to_vec(&json!({"rev":1,"time":43,"scope":scope,"actor":"operator","op":"set","keys":{},"approval_id":null,"file_sha256":hash})).unwrap();
        history.push(b'\n');
        fs::write(self.root.join(".plugness/live/history.jsonl"), history).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
fn call(context: &Context, clock: i64) -> Call<'_> {
    Call {
        context,
        target: None,
        chain: &[],
        runtime: Runtime {
            network: Network::None,
            exec_filesystem_enforced: true,
            exec_network_enforced: true,
        },
        extensions: &[],
        round: ExtensionRound::First,
        clock,
    }
}

#[test]
fn authenticated_human_resolution_rechecks_before_one_time_response() {
    for scenario in [
        "approve",
        "deny",
        "stop",
        "changed_input",
        "readonly",
        "consume_failure",
        "changed_ask",
    ] {
        let fixture = Fixture::new();
        let mut store = Store::open(&fixture.root, &fixture.domain, Options::default()).unwrap();
        let admitted = fixture.admitted(&mut store);
        let scope = Scope {
            admitted: &admitted,
            thread: "thread",
            turn: "turn",
            tool: "Read",
        };
        let expected = if matches!(scenario, "deny" | "stop" | "readonly") {
            "decline"
        } else {
            "accept"
        };
        let (mut owner, _) = Owner::start(
            fixture.process(expected),
            scope,
            "fixture-client",
            "1",
            Duration::from_secs(5),
        )
        .unwrap();
        let parsed =
            Parsed::parse(&owner.receive(Duration::from_secs(5)).unwrap().unwrap()).unwrap();
        let mut context = fixture.context(&parsed);
        let environment = HostEnvironment {
            cwd: &fixture.root,
            shield_flag: false,
        };
        assert_eq!(
            owner
                .decide(
                    parsed.id(),
                    &mut store,
                    &environment,
                    &call(&context, 42),
                    &[],
                    PayloadStorage::Full
                )
                .unwrap(),
            Status::AwaitApproval
        );
        let id = owner.approval_id(parsed.id()).unwrap().to_owned();
        let authority = Authority::generate().unwrap();
        let connection = Connection::new();
        let session = authority.test_authenticate(&connection);
        let outcome = store
            .decide_approval(
                &fixture.domain,
                &id.parse().unwrap(),
                &authority.operator(&connection, &session),
                if scenario == "deny" {
                    OperatorDecision::Deny
                } else {
                    OperatorDecision::Approve
                },
                43,
            )
            .unwrap();
        if scenario == "stop" {
            fixture.stop();
        }
        if scenario == "changed_ask" {
            fixture.live(json!({"Policy/base:spec.rules":[{"id":"new-review","tool":"Read","decide":"ask"}]}));
        }
        if scenario == "changed_input" {
            context.tool_input["params"]["command"] = json!("echo different");
        }
        if scenario == "consume_failure" {
            rusqlite::Connection::open(fixture.root.join(PATH)).unwrap().execute_batch("CREATE TRIGGER fail_consume BEFORE UPDATE ON approvals WHEN NEW.status='consumed' BEGIN SELECT RAISE(ABORT,'fixture refusal'); END").unwrap();
        }
        let mut readonly =
            Store::open_readonly(&fixture.root, &fixture.domain, Options::default()).unwrap();
        let selected = if scenario == "readonly" {
            &mut readonly
        } else {
            &mut store
        };
        let result = owner.decide(
            parsed.id(),
            selected,
            &environment,
            &call(&context, 44),
            &[],
            PayloadStorage::Full,
        );
        if matches!(scenario, "changed_input" | "consume_failure") {
            assert!(result.is_err(), "{scenario}");
            assert!(owner.is_closed());
            assert_eq!(fixture.state(&id), "approved");
            continue;
        }
        if scenario == "changed_ask" {
            assert_eq!(result.unwrap(), Status::AwaitApproval);
            let replacement = owner.approval_id(parsed.id()).unwrap().to_owned();
            assert_ne!(replacement, id);
            assert_eq!(fixture.state(&id), "approved");
            assert_eq!(fixture.state(&replacement), "pending");
            assert_eq!(owner.pending_count(), 1);
            // The synthetic child is still waiting: a changed obligation must not
            // send the first operator's acceptance or consume its approval.
            continue;
        }
        let Status::Resolved {
            decision,
            approval_id,
            approval_audit_seq,
            ..
        } = result.unwrap()
        else {
            panic!("resolved expected: {scenario}")
        };
        assert_eq!(approval_id, id);
        assert_eq!(approval_audit_seq, outcome.audit_seq);
        assert_eq!(
            decision,
            if scenario == "approve" {
                Level::Allow
            } else {
                Level::Deny
            }
        );
        assert_eq!(
            fixture.state(&id),
            match scenario {
                "approve" => "consumed",
                "deny" => "denied",
                _ => "approved",
            }
        );
        assert_eq!(owner.pending_count(), 0);
        assert!(
            matches!(owner.receive(Duration::from_secs(5)).unwrap(),Some(Message::Notification{method,..})if method=="serverRequest/resolved")
        );
        assert!(
            matches!(owner.receive(Duration::from_secs(5)).unwrap(),Some(Message::Notification{method,..})if method=="fixture/complete")
        );
        let before = store
            .query_trail(&fixture.domain, &Query::default())
            .unwrap()
            .records
            .len();
        assert!(
            owner
                .decide(
                    parsed.id(),
                    &mut store,
                    &environment,
                    &call(&context, 45),
                    &[],
                    PayloadStorage::Full
                )
                .is_err()
        );
        assert_eq!(
            store
                .query_trail(&fixture.domain, &Query::default())
                .unwrap()
                .records
                .len(),
            before
        );
    }
}
