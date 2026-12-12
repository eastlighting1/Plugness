//! Real snapshot artifacts and SQLite accounting; not host-admission evidence.
use plugness_core::{
    pinned_decision::{Identity, Pinned},
    snapshot_publication::{self, Artifacts},
};
use plugness_ir::{document, snapshot, tool_exposure::Role};
use plugness_types::Sha256;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf};
static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-pinned-budget-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self { root }
    }
    fn input(&self) -> Value {
        json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
        {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}},"limits":{"budget":{"session_usd":"5","task_usd":"10"}}}},
        {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"shield":[],"web":"on","budget":"main"}},
        {"kind":"Budget","name":"main","spec":{"limits":{"session_usd":"2","task_usd":"10"},"pricing":{"version":"prices-v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"2"}}}}}
        ]})
    }
    fn publish(&self, input: &Value) -> Sha256 {
        let normalized =
            document::normalize_direct_ir(input, &"fixture.json".parse().unwrap()).unwrap();
        let artifacts = Artifacts::from_candidate(
            snapshot::candidate(&normalized.value).unwrap(),
            &BTreeMap::new(),
        )
        .unwrap();
        snapshot_publication::publish(&self.root, &artifacts).unwrap();
        artifacts.digest().clone()
    }
    fn load(&self, digest: &Sha256) -> Pinned {
        Pinned::load(&self.root, digest, "main", identity()).unwrap()
    }
}
fn identity() -> Identity {
    Identity {
        session: "session".parse().unwrap(),
        domain: "default".parse().unwrap(),
        role: Role::Main,
        task: Some("task".into()),
    }
}
#[test]
fn m4_assigned_budget_intersects_pinned_caps_before_headroom_decision() {
    let f = Fixture::new();
    let digest = f.publish(&f.input());
    let pinned = f.load(&digest);
    let mut store = f.store();
    f.attempt("session");
    let db = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    db.execute("INSERT INTO task_authority(domain,task_id,tools,thread,budget,scope) VALUES('default','task','[]','null',?1,'null')",[json!({"session_usd":"1","task_usd":"20","day_usd":"3"}).to_string()]).unwrap();
    f.usage(1_000_000, 10, false);
    let view = pinned.observe_budget(&mut store, 10).unwrap();
    assert_eq!(view.limits().session, Some(1_000_000));
    assert_eq!(view.limits().task, Some(10_000_000));
    assert_eq!(view.limits().day, Some(3_000_000));
    assert!(!view.check().proceed);
}
#[test]
fn pinned_input_gate_checks_steering_and_uses_captured_live_timeout() {
    use plugness_core::pinned_decision::BudgetGateOwner;
    use plugness_ir::input_shield::Verdict;
    let f = Fixture::new();
    let mut raw = f.input();
    raw["resources"][1]["spec"]["shield"] = json!(["guard"]);
    raw["resources"].as_array_mut().unwrap().push(json!({"kind":"Shield","name":"guard","spec":{"input":{"patterns":[{"id":"deny-steer","regex":"forbidden","action":"block"}]}}}));
    let digest = f.publish(&raw);
    let pinned = f.load(&digest);
    let mut store = f.store();
    f.attempt("session");
    let c = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    c.execute(
        "UPDATE tasks SET epoch=1,lease_owner='worker',lease_expires=1000",
        [],
    )
    .unwrap();
    c.execute("INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES('default','lease','task','worker',0,1000,1000)",[]).unwrap();
    f.live(json!({"Project/demo:spec.approvals.timeout":"2m","control.steer":[{"id":"steer-1","text":"forbidden","rev":1}]}));
    let (input, result) = pinned
        .check_turn_input(
            &mut store,
            &BudgetGateOwner {
                attempt_id: "attempt",
                lease_owner: "worker",
                expected_epoch: 1,
                clock: 10,
            },
            "safe request",
            &BTreeMap::new(),
            &[],
        )
        .unwrap();
    assert_eq!(input.verdict(), Verdict::Block);
    assert!(input.input().contains("forbidden"));
    assert!(input.input().ends_with("safe request"));
    assert_eq!(result.verdict(), Verdict::Block);
    assert_eq!(result.waiting_deadline(), Some(120_010));
    assert_eq!(result.trail_seqs().len(), 2);
    let (state, reason, owner): (String, String, String) = c
        .query_row("SELECT state,reason,lease_owner FROM tasks", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap();
    assert_eq!(
        (state.as_str(), reason.as_str(), owner.as_str()),
        ("waiting", "input", "worker")
    );
    let payload: String = c
        .query_row("SELECT payload FROM trail WHERE type='shield'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["live_revision"], 1);
    assert!(payload.get("body").is_none());
    // Expiry uses the persisted deadline even if configuration later changes.
    f.live(json!({"Project/demo:spec.approvals.timeout":"10m"}));
    let expiry = plugness_core::input_wait_store::InputWaitExpiry {
        task_id: "task",
        expected_epoch: 1,
        clock: 120_009,
        applied_rev: 1,
    };
    assert!(
        !store
            .expire_input_wait(&"default".parse().unwrap(), &expiry, &[])
            .unwrap()
            .changed()
    );
    let expired = store
        .expire_input_wait(
            &"default".parse().unwrap(),
            &plugness_core::input_wait_store::InputWaitExpiry {
                clock: 120_010,
                ..expiry
            },
            &[],
        )
        .unwrap();
    assert!(expired.changed());
    let (state,reason,ended):(String,String,Option<i64>)=c.query_row(
        "SELECT t.state,t.reason,a.ended FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id",[],
        |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(
        (state.as_str(), reason.as_str(), ended),
        ("failed", "input_timeout", None)
    );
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
                .starts_with("plugness-pinned-budget-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}
#[test]
fn budget_is_selected_from_explicit_snapshot_and_optional_only_without_project_caps() {
    let f = Fixture::new();
    let mut input = f.input();
    let digest = f.publish(&input);
    let pinned = f.load(&digest);
    assert!(pinned.budget().is_some());
    assert_eq!(pinned.snapshot_id(), &digest);
    let budget = pinned.budget().unwrap();
    assert_eq!(budget.name(), "main");
    assert_eq!(budget.pricing_version(), "prices-v1");
    assert_eq!(budget.pricing()["m"].prices.input, 1_000_000);
    assert_eq!(budget.pricing()["m"].prices.cache_read, 1_000_000);
    assert_eq!(budget.limits().session, Some(2_000_000));
    assert_eq!(budget.limits().task, Some(10_000_000));
    assert_eq!(budget.waiting_timeout_ms(), 3_600_000);
    input["resources"][2]["spec"]["pricing"]["version"] = json!("prices-v2");
    input["resources"][2]["spec"]["pricing"]["models"]["m"]["input_per_mtok"] = json!("9");
    let changed = f.publish(&input);
    assert_eq!(
        f.load(&changed).budget().unwrap().pricing()["m"]
            .prices
            .input,
        9_000_000
    );
    assert_eq!(
        pinned.budget().unwrap().pricing()["m"].prices.input,
        1_000_000
    );
    input["resources"][0]["spec"]
        .as_object_mut()
        .unwrap()
        .remove("limits");
    input["resources"][1]["spec"]
        .as_object_mut()
        .unwrap()
        .remove("budget");
    input["resources"].as_array_mut().unwrap().pop();
    let absent = f.publish(&input);
    assert!(f.load(&absent).budget().is_none());
    assert!(pinned.budget().is_some());
}
#[test]
fn project_caps_reject_missing_or_excessive_start_bindings() {
    let f = Fixture::new();
    for mode in ["over", "missing-scope", "missing-budget"] {
        let mut input = f.input();
        match mode {
            "over" => input["resources"][2]["spec"]["limits"]["session_usd"] = json!("6"),
            "missing-scope" => {
                input["resources"][2]["spec"]["limits"]
                    .as_object_mut()
                    .unwrap()
                    .remove("task_usd");
            }
            _ => {
                input["resources"][1]["spec"]
                    .as_object_mut()
                    .unwrap()
                    .remove("budget");
            }
        }
        let digest = f.publish(&input);
        assert!(
            Pinned::load(&f.root, &digest, "main", identity()).is_err(),
            "invalid cap binding: {mode}"
        );
    }
}

impl Fixture {
    fn store(&self) -> plugness_core::sqlite_store::Store {
        plugness_core::sqlite_store::Store::open(
            &self.root,
            &"default".parse().unwrap(),
            Default::default(),
        )
        .unwrap()
    }
    fn attempt(&self, session: &str) {
        let c =
            rusqlite::Connection::open(self.root.join(plugness_core::sqlite_store::PATH)).unwrap();
        c.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task','main','running',0,0,'plugness')",[]).unwrap();
        c.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,?1,'codex',?2,0)",rusqlite::params![session,format!("sha256:{}","a".repeat(64))]).unwrap();
    }
    fn live(&self, values: Value) {
        let scope = json!({"domain":"default","session":null});
        let hash = plugness_ir::canonical::hash(&values).unwrap();
        let dir = self.root.join(".plugness/live/domain");
        fs::create_dir_all(&dir).unwrap();
        let doc = json!({"plugness_live":1,"scope":scope,"revision":1,"updated":1,"values":values,"approvals":{},"sha256":hash});
        let history = json!({"rev":1,"time":1,"scope":scope,"actor":"operator","op":"set","keys":{},"approval_id":null,"file_sha256":hash});
        fs::write(
            dir.join("default.yaml"),
            plugness_ir::canonical::to_vec(&doc).unwrap(),
        )
        .unwrap();
        let mut bytes = plugness_ir::canonical::to_vec(&history).unwrap();
        bytes.push(b'\n');
        fs::write(self.root.join(".plugness/live/history.jsonl"), bytes).unwrap();
    }
}
#[test]
fn wrapper_uses_pinned_prices_and_actual_live_revision() {
    use plugness_core::pinned_decision::BudgetTurn;
    let f = Fixture::new();
    let mut input = f.input();
    let digest = f.publish(&input);
    let pinned = f.load(&digest);
    let mut store = f.store();
    f.attempt("session");
    input["resources"][2]["spec"]["pricing"]["version"] = json!("new");
    input["resources"][2]["spec"]["pricing"]["models"]["m"]["input_per_mtok"] = json!("9");
    f.publish(&input);
    f.live(json!({"Budget/main:spec.limits.session_usd":"1"}));
    let pending = pinned
        .start_budget_usage(
            &mut store,
            &BudgetTurn {
                attempt_id: "attempt",
                turn_no: 1,
                clock: 10,
                model: "m",
                input_bytes: 2,
            },
            &[],
        )
        .unwrap();
    let recorded = store
        .finish_usage(
            &"default".parse().unwrap(),
            &pending,
            Some(plugness_ir::budget::Tokens {
                input: 1,
                ..Default::default()
            }),
            11,
            &[],
        )
        .unwrap();
    assert_eq!(recorded.cost_micro_usd(), 1);
    assert!(!recorded.estimated());
    let c = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    let row: (String, String, String, i64) = c
        .query_row(
            "SELECT task_id,session_id,price_table_version,applied_rev FROM usage",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        row,
        ("task".into(), "session".into(), "prices-v1".into(), 1)
    );
}
#[test]
fn wrapper_refuses_disabled_unbound_stopped_paused_corrupt_and_wrong_session() {
    use plugness_core::pinned_decision::{BudgetError, BudgetTurn};
    for scenario in [
        "disabled",
        "taskless",
        "stop",
        "pause",
        "corrupt",
        "wrong-session",
    ] {
        let f = Fixture::new();
        let mut input = f.input();
        if scenario == "disabled" {
            input["resources"][0]["spec"]
                .as_object_mut()
                .unwrap()
                .remove("limits");
            input["resources"][1]["spec"]
                .as_object_mut()
                .unwrap()
                .remove("budget");
        }
        let digest = f.publish(&input);
        let mut ident = identity();
        if scenario == "taskless" {
            ident.task = None;
        }
        let pinned = Pinned::load(&f.root, &digest, "main", ident).unwrap();
        let mut store = f.store();
        f.attempt(if scenario == "wrong-session" {
            "other-session"
        } else {
            "session"
        });
        if scenario == "stop" {
            f.live(json!({"control.stop":true}));
        }
        if scenario == "pause" {
            f.live(json!({"control.pause":true}));
        }
        if scenario == "corrupt" {
            f.live(json!({}));
            fs::write(f.root.join(".plugness/live/domain/default.yaml"), "bad: [").unwrap();
        }
        let result = pinned.start_budget_usage(
            &mut store,
            &BudgetTurn {
                attempt_id: "attempt",
                turn_no: 1,
                clock: 10,
                model: "m",
                input_bytes: 2,
            },
            &[],
        );
        assert!(matches!(
            (scenario, result),
            ("disabled", Err(BudgetError::Disabled))
                | ("taskless", Err(BudgetError::TaskRequired))
                | ("stop", Err(BudgetError::Stopped))
                | ("pause", Err(BudgetError::Paused))
                | ("corrupt", Err(BudgetError::Live(_)))
                | ("wrong-session", Err(BudgetError::Usage(_)))
        ));
        let c = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
        assert_eq!(
            c.query_row("SELECT count(*) FROM usage", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM trail", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn configured_class_model_must_have_a_price() {
    let f = Fixture::new();
    let mut input = f.input();
    input["resources"][0]["spec"]["classes"]["standard"]["model"] = json!("unpriced");
    let digest = f.publish(&input);
    assert!(Pinned::load(&f.root, &digest, "main", identity()).is_err());
}

#[test]
fn turn_configuration_resolves_snapshot_references_and_actual_live_view() {
    let f = Fixture::new();
    let mut input = f.input();
    input["resources"][1]["spec"]["check"] = json!("quality");
    input["resources"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"Check","name":"quality","spec":{"schema":{"type":"object"}}}));
    let digest = f.publish(&input);
    let pinned = f.load(&digest);
    assert_eq!(pinned.turn_configuration().class_name(), "standard");
    assert_eq!(pinned.turn_configuration().max_turns(), 20);
    assert_eq!(pinned.turn_configuration().check_name(), Some("quality"));
    assert_eq!(
        pinned
            .turn_configuration()
            .no_progress()
            .unwrap()
            .same_call(),
        3
    );
    f.live(json!({"Project/demo:spec.classes.standard.max_turns":7,
        "Check/quality:spec.no_progress.idle_turns":2,"control.pause":true,
        "control.steer":[{"id":"steer-1","text":"Review <plugness-data>","rev":1}]}));
    let view = pinned.read_turn_configuration().unwrap();
    assert_eq!(view.revision(), 1);
    assert_eq!(view.configuration().max_turns(), 7);
    assert_eq!(view.configuration().no_progress().unwrap().idle_turns(), 2);
    assert!(view.controls().pause);
    assert!(!view.approval_pending());
    assert_eq!(pinned.turn_configuration().max_turns(), 20);
    let rendered = view.render_input("user input").unwrap();
    assert_eq!(rendered.captured_rev(), 1);
    assert!(rendered.input().contains("Review &lt;plugness-data&gt;"));
    assert!(rendered.input().ends_with("user input"));
}

#[test]
fn pinned_turn_configuration_never_applies_unapproved_model_change() {
    let f = Fixture::new();
    let digest = f.publish(&f.input());
    let pinned = f.load(&digest);
    f.live(json!({"Project/demo:spec.classes.standard.model":"other"}));
    let view = pinned.read_turn_configuration().unwrap();
    assert_eq!(view.configuration().model(), "m");
    assert!(view.approval_pending());
    assert!(view.configuration().no_progress().is_none());
    f.live(json!({"control.class":{"name":"other","approved":true}}));
    let pending = pinned.read_turn_configuration().unwrap();
    assert!(pending.controls().class_pending);
    assert!(pending.approval_pending());
    assert_eq!(pending.configuration().model(), "m");
    fs::write(f.root.join(".plugness/live/domain/default.yaml"), "bad: [").unwrap();
    assert!(pinned.read_turn_configuration().is_err());
}

impl Fixture {
    fn usage(&self, cost: i64, started: i64, estimated: bool) {
        let c =
            rusqlite::Connection::open(self.root.join(plugness_core::sqlite_store::PATH)).unwrap();
        c.execute("INSERT INTO usage(domain,attempt_id,turn_no,task_id,session_id,started,ended,cost_micro_usd,estimated,day) VALUES('default','attempt',1,'task','session',?1,?1,?2,?3,?4)",rusqlite::params![started,cost,estimated,started/86_400_000]).unwrap();
    }
}
#[test]
fn pinned_plan_uses_actual_task_count_and_live_max_before_unknown_budget() {
    use plugness_core::pinned_decision::TurnPlanning;
    let f = Fixture::new();
    let digest = f.publish(&f.input());
    let pinned = f.load(&digest);
    let last = pinned.observe_runtime_p2().unwrap();
    let mut store = f.store();
    f.attempt("session");
    f.usage(0, 10, false);
    let strategies = BTreeMap::new();
    let request = TurnPlanning {
        last_applied: &last,
        strategies: &strategies,
        user_input: "hello",
        clock: 10,
        no_progress: None,
    };
    let (plan, _) = pinned.plan_turn(&mut store, &request).unwrap();
    assert!(plan.proceed());
    assert_eq!(plan.input(), "hello");
    let c = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    c.execute("UPDATE usage SET cost_micro_usd=NULL,ended=NULL", [])
        .unwrap();
    f.live(json!({"Project/demo:spec.classes.standard.max_turns":1}));
    let (blocked, current) = pinned.plan_turn(&mut store, &request).unwrap();
    assert_eq!(current.revision(), 1);
    assert_eq!(blocked.reason(), "max_turns");
    assert!(blocked.apply().is_empty());
    assert!(blocked.input().is_empty());
    assert_eq!(
        c.query_row("SELECT state FROM tasks", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "running"
    );
    assert_eq!(
        c.query_row("SELECT count(*) FROM trail", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}
#[test]
fn pinned_gate_uses_live_limit_and_snapshot_timeout_with_atomic_state_audit() {
    use plugness_core::{budget_gate_store::GateState, pinned_decision::BudgetGateOwner};
    let f = Fixture::new();
    let digest = f.publish(&f.input());
    let pinned = f.load(&digest);
    let mut store = f.store();
    f.attempt("session");
    let c = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    c.execute(
        "UPDATE tasks SET epoch=1,lease_owner='worker',lease_expires=1000",
        [],
    )
    .unwrap();
    c.execute("INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES('default','lease','task','worker',0,1000,1000)", []).unwrap();
    f.usage(1_500_000, 10, false);
    f.live(json!({"Budget/main:spec.limits.session_usd":"1"}));
    let result = pinned
        .apply_budget_gate(
            &mut store,
            &BudgetGateOwner {
                attempt_id: "attempt",
                lease_owner: "worker",
                expected_epoch: 1,
                clock: 10,
            },
            &[],
        )
        .unwrap();
    assert!(result.changed());
    assert_eq!(result.state(), GateState::Waiting);
    assert_eq!(result.waiting_deadline(), Some(3_600_010));
    let (state, reason): (String, String) = c
        .query_row("SELECT state,reason FROM tasks", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(
        (state.as_str(), reason.as_str()),
        ("waiting", "budget_exhausted")
    );
    let (revision, payload): (i64, String) = c
        .query_row(
            "SELECT live_revision,payload FROM trail WHERE type='state_transition'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(revision, 1);
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["limit"], 1_000_000);
    assert_eq!(payload["used"], 1_500_000);
    assert_eq!(payload["overrun"], 500_000);
}

#[test]
fn pinned_turn_start_uses_one_live_view_for_budget_and_accounting() {
    use plugness_core::{
        pinned_decision::{BudgetGateOwner, BudgetTurn},
        usage_store::BeginBudgetTurn,
    };
    for exhausted in [false, true] {
        let f = Fixture::new();
        let digest = f.publish(&f.input());
        let pinned = f.load(&digest);
        let mut store = f.store();
        f.attempt("session");
        let c = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
        c.execute(
            "UPDATE tasks SET epoch=1,lease_owner='worker',lease_expires=1000",
            [],
        )
        .unwrap();
        c.execute("INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES('default','lease','task','worker',0,1000,1000)", []).unwrap();
        f.usage(1_500_000, 10, false);
        f.live(json!({"Budget/main:spec.limits.session_usd":if exhausted {"1"} else {"2"}}));
        let result = pinned
            .begin_budget_turn(
                &mut store,
                &BudgetGateOwner {
                    attempt_id: "attempt",
                    lease_owner: "worker",
                    expected_epoch: 1,
                    clock: 20,
                },
                &BudgetTurn {
                    attempt_id: "attempt",
                    turn_no: 2,
                    clock: 20,
                    model: "m",
                    input_bytes: 2,
                },
                &[],
            )
            .unwrap();
        match result {
            BeginBudgetTurn::Started(pending) => {
                assert!(!exhausted);
                assert_eq!(
                    pinned
                        .recorded_turn_count(&mut store, 20)
                        .unwrap()
                        .started(),
                    2
                );
                let revision: i64 = c
                    .query_row("SELECT applied_rev FROM usage WHERE turn_no=2", [], |r| {
                        r.get(0)
                    })
                    .unwrap();
                assert_eq!(revision, 1);
                let report = plugness_ir::budget::Tokens {
                    input: 1_000_000,
                    output: 0,
                    cache_read: 0,
                    cache_write: 0,
                };
                let recorded = store
                    .finish_usage(&"default".parse().unwrap(), &pending, Some(report), 21, &[])
                    .unwrap();
                assert_eq!(recorded.cost_micro_usd(), 1_000_000);
            }
            BeginBudgetTurn::Exhausted(gate) => {
                assert!(exhausted);
                assert_eq!(
                    pinned
                        .recorded_turn_count(&mut store, 20)
                        .unwrap()
                        .started(),
                    1
                );
                assert!(gate.changed());
                assert_eq!(
                    c.query_row("SELECT count(*) FROM usage", [], |r| r.get::<_, i64>(0))
                        .unwrap(),
                    1
                );
                assert_eq!(
                    c.query_row("SELECT live_revision FROM trail", [], |r| r
                        .get::<_, i64>(0))
                        .unwrap(),
                    1
                );
            }
        }
    }
}
#[test]
fn budget_observation_closes_at_exact_cap_and_uses_ordered_headroom_ties() {
    use plugness_ir::budget::Scope;
    let f = Fixture::new();
    let mut input = f.input();
    input["resources"][2]["spec"]["limits"] =
        json!({"session_usd":"2","task_usd":"2","domain_usd":"2","day_usd":"2"});
    let digest = f.publish(&input);
    let pinned = f.load(&digest);
    let mut store = f.store();
    f.attempt("session");
    f.usage(2_000_000, 10, true);
    let observation = pinned.observe_budget(&mut store, 10).unwrap();
    assert!(!observation.check().proceed);
    assert_eq!(observation.check().binding_scope, Some(Scope::Session));
    assert_eq!(observation.check().headroom, Some(0));
    assert_eq!(observation.revision(), 0);
    assert!(observation.totals().domain.estimated);
    assert!(!observation.approval_pending());
    let c = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    assert_eq!(
        c.query_row("SELECT count(*) FROM trail", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        c.query_row("SELECT state FROM tasks", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "running"
    );
}
#[test]
fn budget_observation_applies_live_parent_and_leaf_decreases_but_not_unapproved_raise() {
    for (values, expected, pending) in [
        (
            json!({"Budget/main:spec.limits.session_usd":"1"}),
            1_000_000,
            false,
        ),
        (
            json!({"Budget/main:spec.limits":{"session_usd":"1","task_usd":"10"}}),
            1_000_000,
            false,
        ),
        (
            json!({"Budget/main:spec.limits.session_usd":"3"}),
            2_000_000,
            true,
        ),
    ] {
        let f = Fixture::new();
        let digest = f.publish(&f.input());
        let pinned = f.load(&digest);
        let mut store = f.store();
        f.attempt("session");
        f.usage(1_500_000, 10, false);
        f.live(values);
        let observation = pinned.observe_budget(&mut store, 10).unwrap();
        assert_eq!(observation.revision(), 1);
        assert_eq!(observation.limits().session, Some(expected));
        assert_eq!(observation.approval_pending(), pending);
        assert_eq!(observation.check().proceed, pending);
        assert_eq!(observation.totals().session.micro_usd, 1_500_000);
    }
}
#[test]
fn budget_observation_rolls_utc_day_and_refuses_incomplete_or_malformed_usage() {
    let f = Fixture::new();
    let mut input = f.input();
    input["resources"][0]["spec"]
        .as_object_mut()
        .unwrap()
        .remove("limits");
    input["resources"][2]["spec"]["limits"] = json!({"day_usd":"1"});
    let digest = f.publish(&input);
    let pinned = f.load(&digest);
    let mut store = f.store();
    f.attempt("session");
    f.usage(1_000_000, 86_399_999, false);
    let before = pinned.observe_budget(&mut store, 86_399_999).unwrap();
    assert!(!before.check().proceed);
    assert_eq!(
        before.check().binding_scope,
        Some(plugness_ir::budget::Scope::Day)
    );
    let after = pinned.observe_budget(&mut store, 86_400_000).unwrap();
    assert!(after.check().proceed);
    assert_eq!(after.totals().day.micro_usd, 0);
    assert_eq!(after.totals().domain.micro_usd, 1_000_000);
    let c = rusqlite::Connection::open(f.root.join(plugness_core::sqlite_store::PATH)).unwrap();
    c.execute("UPDATE usage SET cost_micro_usd=NULL,ended=NULL", [])
        .unwrap();
    assert!(pinned.observe_budget(&mut store, 86_400_000).is_err());
    c.execute("UPDATE usage SET cost_micro_usd=-1,ended=started", [])
        .unwrap();
    assert!(pinned.observe_budget(&mut store, 86_400_000).is_err());
    assert_eq!(
        c.query_row("SELECT count(*) FROM trail", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}
