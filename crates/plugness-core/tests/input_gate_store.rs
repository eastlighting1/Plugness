//! Actual SQLite persistence; no host dispatch or exit claim.
use plugness_core::{
    input_gate_store::InputGate,
    sqlite_store::{Options, PATH, Store},
};
use plugness_ir::{
    decision_configuration::Config,
    document,
    input_shield::Verdict,
    live_control::EffectiveControls,
    retention_policy::PayloadMode,
    runtime_p2::ObservedP2,
    tool_exposure::{Role, Session},
    trail_mask::Secret,
    turn_shield::CheckedInput,
};
use plugness_types::DomainId;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf};

struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new() -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-input-gate-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let f = Self {
            root,
            domain: "default".parse().unwrap(),
        };
        drop(f.store());
        f.db().execute_batch("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin,epoch,lease_owner,lease_expires) VALUES('default','task','main','running',1,1,'plugness',3,'worker',1000); INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'session','codex','fixture',1); INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES('default','lease','task','worker',1,999,1000);").unwrap();
        f.db()
            .execute(
                "UPDATE attempts SET fingerprint=?1",
                [format!("sha256:{}", "a".repeat(64))],
            )
            .unwrap();
        f
    }
    fn db(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn request(input: &CheckedInput) -> InputGate<'_> {
        InputGate {
            task_id: "task",
            attempt_id: "attempt",
            expected_session_id: "session",
            lease_owner: "worker",
            expected_epoch: 3,
            clock: 10,
            waiting_timeout_ms: 50,
            input,
            payload_mode: PayloadMode::Redacted,
        }
    }
    fn state(
        &self,
    ) -> (
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<i64>,
    ) {
        self.db()
            .query_row(
                "SELECT state,reason,waiting_deadline,lease_owner,lease_expires FROM tasks",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap()
    }
    fn count(&self) -> i64 {
        self.db()
            .query_row("SELECT count(*) FROM trail", [], |r| r.get(0))
            .unwrap()
    }
    fn payloads(&self) -> Vec<Value> {
        let db = self.db();
        let mut q = db
            .prepare("SELECT payload FROM trail ORDER BY seq")
            .unwrap();
        q.query_map([], |r| r.get::<_, Option<String>>(0))
            .unwrap()
            .map(|r| {
                r.unwrap()
                    .map(|s| serde_json::from_str(&s).unwrap())
                    .unwrap_or(Value::Null)
            })
            .collect()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let path = self.root.canonicalize().unwrap();
        let parent = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(path.parent(), Some(parent.as_path()));
        assert!(
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("plugness-input-gate-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}
fn checked(text: &str) -> CheckedInput {
    let raw = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
        {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":5}}}},
        {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"shield":["first","second"]}},
        {"kind":"Shield","name":"first","spec":{"input":{"patterns":[{"id":"flag","regex":"flag","action":"flag"}]}}},
        {"kind":"Shield","name":"second","spec":{"input":{"patterns":[{"id":"block","regex":"block","action":"block"}]}}}
    ]});
    let normalized = document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
    let config = Config::compile(
        &normalized.value,
        "main",
        Session {
            role: Role::Main,
            task_bound: true,
        },
    )
    .unwrap();
    let view = ObservedP2::capture(
        config.catalog(),
        4,
        &BTreeMap::new(),
        &EffectiveControls {
            stop: false,
            pause: false,
            steer: vec![],
            class_pending: false,
        },
    )
    .unwrap();
    CheckedInput::prepare(&config, &view, text, &BTreeMap::new()).unwrap()
}

#[test]
fn repair_input_requires_clock_at_or_after_check_retry_transition() {
    use plugness_core::ledger_transition::{Actor,Event,TransitionRequest};
    let fixture=Fixture::new();let mut store=fixture.store();let input=checked("safe repair directive");
    store.apply_input_gate(&fixture.domain,&Fixture::request(&input),&[]).unwrap();
    store.ledger_transition(&fixture.domain,&TransitionRequest {task_id:"task",clock:20,actor:Actor::Core,
        event:Event::ReportDone {attempt:"attempt".into(),contract_version:1,summary:"candidate".into(),
            artifacts:vec![],evidence:json!({"source":"test"})}}).unwrap();
    store.ledger_transition(&fixture.domain,&TransitionRequest {task_id:"task",clock:21,actor:Actor::Core,
        event:Event::CheckRetry {attempt:"attempt".into(),retry_limit:1,feedback:"repair required".into()}}).unwrap();
    let mut request=Fixture::request(&input);
    // An anchor sampled before host binding but started after it permanently
    // lags the lifecycle clock. It must not authorize the repair turn.
    request.clock=18;
    let before=fixture.count();
    assert!(store.apply_input_gate(&fixture.domain,&request,&[]).is_err());
    assert_eq!(fixture.count(),before);
    assert_eq!(fixture.state().0,"running");
    request.clock=22;
    store.apply_input_gate(&fixture.domain,&request,&[]).unwrap();
    assert!(fixture.count()>before);
}
#[test]
fn turn_flag_resets_at_next_user_input_even_same_clock_and_hash_only_retention() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    for (text, expected) in [("flag", true), ("clean", false)] {
        let input = checked(text);
        let mut request = Fixture::request(&input);
        request.payload_mode = PayloadMode::HashOnly;
        store
            .apply_input_gate(&fixture.domain, &request, &[])
            .unwrap();
        let flagged:bool=fixture.db().query_row("SELECT flagged FROM input_shield_state WHERE domain='default' AND session='session'",[],|r|r.get(0)).unwrap();
        assert_eq!(flagged, expected);
    }
    assert!(fixture.payloads().iter().all(Value::is_null));
}
#[test]
fn pass_and_flag_are_audited_without_state_change_even_with_incomplete_usage() {
    for (text, verdict) in [("safe", Verdict::Pass), ("flag", Verdict::Flag)] {
        let f = Fixture::new();
        f.db().execute_batch("INSERT INTO usage(domain,attempt_id,turn_no,task_id,session_id,started,day) VALUES('default','attempt',1,'task','session',1,0)").unwrap();
        let original = f.state();
        let input = checked(text);
        let result = f
            .store()
            .apply_input_gate(&f.domain, &Fixture::request(&input), &[])
            .unwrap();
        assert_eq!(result.verdict(), verdict);
        assert_eq!(result.trail_seqs().len(), 2);
        assert_eq!(result.waiting_deadline(), None);
        assert_eq!(f.state(), original);
        assert_eq!(f.count(), 2);
        for payload in f.payloads() {
            assert_eq!(payload.get("score_milli"), Some(&Value::Null));
            assert!(payload.get("score").is_none());
        }
    }
}
#[test]
fn block_waits_atomically_keeps_lease_and_does_not_end_attempt() {
    let f = Fixture::new();
    let input = checked("flag block");
    let result = f
        .store()
        .apply_input_gate(&f.domain, &Fixture::request(&input), &[])
        .unwrap();
    assert_eq!(result.verdict(), Verdict::Block);
    assert_eq!(result.waiting_deadline(), Some(60));
    assert_eq!(
        f.state(),
        (
            "waiting".into(),
            Some("input".into()),
            Some(60),
            Some("worker".into()),
            Some(1000)
        )
    );
    assert_eq!(f.count(), 3);
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM attempts WHERE ended IS NULL AND outcome IS NULL",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM leases WHERE released IS NULL",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    assert!(
        f.store()
            .apply_input_gate(&f.domain, &Fixture::request(&input), &[])
            .is_err()
    );
    assert_eq!(f.count(), 3);
}
#[test]
fn stale_ownership_and_audit_failures_leave_no_partial_records_or_transition() {
    for case in 0..6 {
        let f = Fixture::new();
        let input = checked("flag block");
        let before = f.state();
        let mut req = Fixture::request(&input);
        match case {
            0 => req.expected_epoch = 2,
            1 => req.lease_owner = "other",
            2 => req.expected_session_id = "other",
            3 => req.clock = 1000,
            4 => {
                f.db().execute_batch("CREATE TRIGGER fail_second BEFORE INSERT ON trail WHEN (SELECT count(*) FROM trail)=1 BEGIN SELECT RAISE(ABORT,'fixture audit failure'); END;").unwrap();
            }
            _ => {
                f.db().execute_batch("CREATE TRIGGER fail_transition BEFORE INSERT ON trail WHEN (SELECT count(*) FROM trail)=2 BEGIN SELECT RAISE(ABORT,'fixture transition failure'); END;").unwrap();
            }
        }
        assert!(f.store().apply_input_gate(&f.domain, &req, &[]).is_err());
        assert_eq!(f.count(), 0);
        assert_eq!(f.state(), before);
    }
}
#[test]
fn retention_omits_body_unless_full_and_full_masks_secrets() {
    let mut full_digests = None;
    for mode in [
        PayloadMode::Full,
        PayloadMode::Redacted,
        PayloadMode::HashOnly,
    ] {
        let f = Fixture::new();
        let input = checked("safe fixture-private-token");
        let mut req = Fixture::request(&input);
        req.payload_mode = mode;
        f.store()
            .apply_input_gate(
                &f.domain,
                &req,
                &[Secret {
                    name: "credential".into(),
                    value: "fixture-private-token".into(),
                }],
            )
            .unwrap();
        let payloads = f.payloads();
        let serialized = serde_json::to_string(&payloads).unwrap();
        assert!(!serialized.contains("fixture-private-token"));
        if mode == PayloadMode::Full {
            assert!(serialized.contains("REDACTED:secret://credential"));
        } else {
            assert!(!serialized.contains("safe "));
        }
        let db = f.db();
        let mut statement = db
            .prepare("SELECT payload_digest FROM trail ORDER BY seq")
            .unwrap();
        let digests = statement
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        if mode == PayloadMode::Full {
            full_digests = Some(digests);
        } else if mode == PayloadMode::HashOnly {
            assert!(payloads.iter().all(Value::is_null));
            assert_eq!(Some(digests), full_digests);
        }
    }
}
