use plugness_core::{
    sqlite_store::{Options, PATH, Store},
    usage_store::{Error, StartUsage},
};
use plugness_ir::budget::{ModelPrice, Prices, Tokens};
use plugness_types::DomainId;
use rusqlite::Connection;
use std::{collections::BTreeMap, fs, path::PathBuf};
struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new() -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-usage-write-{}-{}-{}",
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
        f.db().execute_batch("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task','fixture','running',1,1,'plugness'); INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','attempt','task',1,'session','codex','fixture',1);").unwrap();
        f.db()
            .execute(
                "UPDATE attempts SET fingerprint=?1",
                [format!("sha256:{}", "a".repeat(64))],
            )
            .unwrap();
        f
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn db(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn prices() -> BTreeMap<String, ModelPrice> {
        BTreeMap::from([(
            "model-a".into(),
            ModelPrice {
                prices: Prices {
                    input: 1_000_000,
                    output: 1_000_000,
                    cache_read: 1_000_000,
                    cache_write: 1_000_000,
                },
                max_output_tokens: None,
            },
        )])
    }
    fn request(pricing: &BTreeMap<String, ModelPrice>) -> StartUsage<'_> {
        StartUsage {
            task_id: "task",
            attempt_id: "attempt",
            expected_session_id: "session",
            turn_no: 1,
            clock: 10,
            model: "model-a",
            price_table_version: "prices-v1",
            pricing,
            input_bytes: 6000,
            applied_rev: 0,
        }
    }
    fn counts(&self) -> (i64, i64) {
        self.db()
            .query_row(
                "SELECT (SELECT count(*) FROM usage),(SELECT count(*) FROM trail)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let root = self.root.canonicalize().unwrap();
        let temp = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(root.parent(), Some(temp.as_path()));
        assert!(
            root.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("plugness-usage-write-")
        );
        fs::remove_dir_all(root).unwrap();
    }
}
fn tokens() -> Tokens {
    Tokens {
        input: 2,
        output: 3,
        cache_read: 4,
        cache_write: 5,
    }
}

#[test]
fn starts_incomplete_then_persists_pinned_cost_and_exact_replay() {
    let f = Fixture::new();
    let mut store = f.store();
    let mut prices = Fixture::prices();
    let pending = store
        .start_usage(&f.domain, &Fixture::request(&prices), &[])
        .unwrap();
    assert_eq!(f.counts(), (1, 1));
    assert!(
        store
            .usage_totals(&f.domain, "task", "session", 20)
            .is_err()
    );
    prices.get_mut("model-a").unwrap().prices.input = 9_000_000;
    let result = store
        .finish_usage(&f.domain, &pending, Some(tokens()), 20, &[])
        .unwrap();
    assert!(result.applied());
    assert_eq!(result.cost_micro_usd(), 14);
    assert!(!result.estimated());
    let repeated = store
        .finish_usage(&f.domain, &pending, Some(tokens()), 20, &[])
        .unwrap();
    assert!(!repeated.applied());
    assert_eq!(repeated.trail_seq(), None);
    assert!(matches!(
        store.finish_usage(&f.domain, &pending, Some(Tokens::default()), 20, &[]),
        Err(Error::Conflict)
    ));
    assert_eq!(f.counts(), (1, 2));
    let totals = store
        .usage_totals(&f.domain, "task", "session", 20)
        .unwrap();
    assert_eq!(totals.domain.micro_usd, 14);
    assert!(!totals.domain.estimated);
    assert_eq!(store.verify_trail(&f.domain, 10, None).unwrap(), 2);
}

/// A delegation or Hub message is sent while the turn that requests it is open.
#[test]
fn totals_during_a_turn_leave_out_only_the_open_turn() {
    let f = Fixture::new();
    let mut store = f.store();
    let pending = store
        .start_usage(&f.domain, &Fixture::request(&Fixture::prices()), &[])
        .unwrap();
    let open = store
        .usage_totals_during_turn(&f.domain, "task", "session", 20)
        .unwrap();
    assert_eq!((open.task.micro_usd, open.task.estimated), (0, true));
    store
        .finish_usage(&f.domain, &pending, Some(tokens()), 20, &[])
        .unwrap();
    let closed = store
        .usage_totals_during_turn(&f.domain, "task", "session", 20)
        .unwrap();
    assert_eq!((closed.task.micro_usd, closed.task.estimated), (14, false));
}

// verifies: DR-BUD-07

#[test]
fn unknown_usage_is_conservatively_costed_and_audited_once() {
    let f = Fixture::new();
    let mut store = f.store();
    let prices = Fixture::prices();
    let pending = store
        .start_usage(&f.domain, &Fixture::request(&prices), &[])
        .unwrap();
    let result = store
        .finish_usage(&f.domain, &pending, None, 20, &[])
        .unwrap();
    assert!(result.estimated());
    assert_eq!(result.cost_micro_usd(), 19_384);
    store
        .finish_usage(&f.domain, &pending, None, 20, &[])
        .unwrap();
    let count: i64 = f
        .db()
        .query_row(
            "SELECT count(*) FROM trail WHERE type='usage_unknown'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
    let payload: String = f
        .db()
        .query_row(
            "SELECT payload FROM trail WHERE type='usage_unknown'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(value["turn"], 1);
    assert_eq!(value["estimated_micro_usd"], 19_384);
    assert!(
        store
            .usage_totals(&f.domain, "task", "session", 20)
            .unwrap()
            .domain
            .estimated
    );
}

#[test]
fn audit_failures_roll_back_both_start_and_finish() {
    let f = Fixture::new();
    let mut store = f.store();
    let prices = Fixture::prices();
    f.db().execute_batch("CREATE TRIGGER fail_audit BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(
        store
            .start_usage(&f.domain, &Fixture::request(&prices), &[])
            .is_err()
    );
    assert_eq!(f.counts(), (0, 0));
    f.db().execute_batch("DROP TRIGGER fail_audit;").unwrap();
    let pending = store
        .start_usage(&f.domain, &Fixture::request(&prices), &[])
        .unwrap();
    f.db().execute_batch("CREATE TRIGGER fail_audit BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(
        store
            .finish_usage(&f.domain, &pending, None, 20, &[])
            .is_err()
    );
    assert_eq!(f.counts(), (1, 1));
    assert!(
        store
            .usage_totals(&f.domain, "task", "session", 20)
            .is_err()
    );
    f.db().execute_batch("DROP TRIGGER fail_audit;").unwrap();
    assert!(
        store
            .finish_usage(&f.domain, &pending, None, 20, &[])
            .unwrap()
            .applied()
    );
}

#[test]
fn duplicate_start_wrong_database_and_incomplete_turn_do_not_create_costs() {
    let f = Fixture::new();
    let other = Fixture::new();
    let mut store = f.store();
    let prices = Fixture::prices();
    let pending = store
        .start_usage(&f.domain, &Fixture::request(&prices), &[])
        .unwrap();
    assert!(
        store
            .start_usage(&f.domain, &Fixture::request(&prices), &[])
            .is_err()
    );
    let mut second = Fixture::request(&prices);
    second.turn_no = 2;
    second.clock = 11;
    assert!(store.start_usage(&f.domain, &second, &[]).is_err());
    let mut foreign = other.store();
    let _other_pending = foreign
        .start_usage(&other.domain, &Fixture::request(&prices), &[])
        .unwrap();
    assert!(
        foreign
            .finish_usage(&other.domain, &pending, Some(tokens()), 20, &[])
            .is_err()
    );
    assert_eq!(other.counts(), (1, 1));
    assert!(
        store
            .finish_usage(&f.domain, &pending, Some(tokens()), 9, &[])
            .is_err()
    );
    assert_eq!(f.counts(), (1, 1));
    store
        .finish_usage(&f.domain, &pending, Some(tokens()), 20, &[])
        .unwrap();
    second.clock = 21;
    let next = store.start_usage(&f.domain, &second, &[]).unwrap();
    store
        .finish_usage(&f.domain, &next, Some(tokens()), 30, &[])
        .unwrap();
    assert_eq!(
        store
            .usage_totals(&f.domain, "task", "session", 30)
            .unwrap()
            .domain
            .micro_usd,
        28
    );
}

#[test]
fn large_tokens_are_rejected_even_when_price_is_zero_and_missing_model_is_estimated() {
    let f = Fixture::new();
    let mut store = f.store();
    let mut prices = Fixture::prices();
    prices.get_mut("model-a").unwrap().prices = Prices::default();
    let mut start = Fixture::request(&prices);
    start.model = "missing-model";
    let pending = store.start_usage(&f.domain, &start, &[]).unwrap();
    assert!(
        store
            .finish_usage(
                &f.domain,
                &pending,
                Some(Tokens {
                    input: u64::MAX,
                    ..Tokens::default()
                }),
                20,
                &[]
            )
            .is_err()
    );
    assert_eq!(f.counts(), (1, 1));
    let result = store
        .finish_usage(&f.domain, &pending, Some(tokens()), 20, &[])
        .unwrap();
    assert_eq!(result.cost_micro_usd(), 0);
    assert!(result.estimated());
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM trail WHERE type='usage_unknown'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[test]
fn concurrent_identical_finishes_record_cost_and_audit_only_once() {
    let f = Fixture::new();
    let mut first = f.store();
    let prices = Fixture::prices();
    let pending = first
        .start_usage(&f.domain, &Fixture::request(&prices), &[])
        .unwrap();
    let second = f.store();
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let jobs: Vec<_> = [first, second]
            .into_iter()
            .map(|mut store| {
                let pending = &pending;
                let domain = &f.domain;
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    store
                        .finish_usage(domain, pending, Some(tokens()), 20, &[])
                        .unwrap()
                })
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(results.iter().filter(|r| r.applied()).count(), 1);
    assert_eq!(f.counts(), (1, 2));
    assert_eq!(
        f.store()
            .usage_totals(&f.domain, "task", "session", 20)
            .unwrap()
            .domain
            .micro_usd,
        14
    );
}

#[test]
fn resumed_attempt_continues_task_turn_number_without_reset() {
    let f = Fixture::new();
    let mut store = f.store();
    let prices = Fixture::prices();
    let pending = store
        .start_usage(&f.domain, &Fixture::request(&prices), &[])
        .unwrap();
    store
        .finish_usage(&f.domain, &pending, Some(tokens()), 20, &[])
        .unwrap();
    f.db().execute_batch("UPDATE attempts SET ended=21,outcome='lost'; INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) SELECT domain,'resumed',task_id,contract_version,session_id,host,fingerprint,30 FROM attempts WHERE attempt_id='attempt';").unwrap();
    let mut next = Fixture::request(&prices);
    next.attempt_id = "resumed";
    next.clock = 31;
    assert!(store.start_usage(&f.domain, &next, &[]).is_err());
    next.turn_no = 2;
    let next = store.start_usage(&f.domain, &next, &[]).unwrap();
    store
        .finish_usage(&f.domain, &next, Some(tokens()), 40, &[])
        .unwrap();
    assert_eq!(
        store
            .usage_totals(&f.domain, "task", "session", 40)
            .unwrap()
            .task
            .micro_usd,
        28
    );
}

#[test]
fn changed_persisted_start_or_completion_is_not_accepted_as_replay() {
    let f = Fixture::new();
    let mut store = f.store();
    let prices = Fixture::prices();
    let pending = store
        .start_usage(&f.domain, &Fixture::request(&prices), &[])
        .unwrap();
    f.db()
        .execute("UPDATE usage SET price_table_version='other-version'", [])
        .unwrap();
    assert!(matches!(
        store.finish_usage(&f.domain, &pending, Some(tokens()), 20, &[]),
        Err(Error::BindingMismatch)
    ));
    f.db()
        .execute("UPDATE usage SET price_table_version='prices-v1'", [])
        .unwrap();
    store
        .finish_usage(&f.domain, &pending, Some(tokens()), 20, &[])
        .unwrap();
    assert!(
        !store
            .finish_usage(&f.domain, &pending, Some(tokens()), 30, &[])
            .unwrap()
            .applied()
    );
    f.db().execute("UPDATE usage SET ended=21", []).unwrap();
    assert!(matches!(
        store.finish_usage(&f.domain, &pending, Some(tokens()), 30, &[]),
        Err(Error::Conflict)
    ));
    assert_eq!(f.counts(), (1, 2));
}

fn recovery_request() -> plugness_core::usage_store::RecoverUsage<'static> {
    plugness_core::usage_store::RecoverUsage {
        task_id: "task",
        attempt_id: "attempt",
        expected_session_id: "session",
        turn_no: 1,
    }
}

#[test]
fn reopened_store_recovers_original_price_basis_without_caller_pricing() {
    let f = Fixture::new();
    {
        let mut store = f.store();
        let prices = Fixture::prices();
        drop(
            store
                .start_usage(&f.domain, &Fixture::request(&prices), &[])
                .unwrap(),
        );
    }
    let mut store = f.store();
    let pending = store.recover_usage(&f.domain, &recovery_request()).unwrap();
    assert_eq!(f.counts(), (1, 1));
    let result = store
        .finish_usage(&f.domain, &pending, Some(tokens()), 20, &[])
        .unwrap();
    assert_eq!(result.cost_micro_usd(), 14);
    assert_eq!(f.counts(), (1, 2));
    assert!(store.recover_usage(&f.domain, &recovery_request()).is_err());
    assert_eq!(store.verify_trail(&f.domain, 10, None).unwrap(), 2);
}

#[test]
fn recovery_refuses_redaction_and_changed_usage_metadata() {
    let f = Fixture::new();
    let mut store = f.store();
    let prices = Fixture::prices();
    drop(
        store
            .start_usage(&f.domain, &Fixture::request(&prices), &[])
            .unwrap(),
    );
    f.db()
        .execute("UPDATE usage SET price_table_version='changed'", [])
        .unwrap();
    assert!(store.recover_usage(&f.domain, &recovery_request()).is_err());
    f.db()
        .execute("UPDATE usage SET price_table_version='prices-v1'", [])
        .unwrap();
    f.db().execute("UPDATE trail SET payload=NULL", []).unwrap();
    assert!(store.recover_usage(&f.domain, &recovery_request()).is_err());
    assert_eq!(f.counts(), (1, 1));
    assert!(
        store
            .usage_totals(&f.domain, "task", "session", 20)
            .is_err()
    );
}

#[test]
fn recovery_rejects_ambiguous_start_audits_and_masked_price_commitment() {
    let f = Fixture::new();
    let mut store = f.store();
    let prices = Fixture::prices();
    drop(
        store
            .start_usage(&f.domain, &Fixture::request(&prices), &[])
            .unwrap(),
    );
    let body: String = f
        .db()
        .query_row("SELECT payload FROM trail", [], |r| r.get(0))
        .unwrap();
    store
        .append_masked_event(
            &f.domain,
            &plugness_ir::trail_record::Event {
                kind: "host_event".into(),
                time: 10,
                session: Some("session".into()),
                task: Some("task".into()),
                attempt: Some("attempt".into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload: serde_json::from_str(&body).unwrap(),
            },
        )
        .unwrap();
    assert!(matches!(
        store.recover_usage(&f.domain, &recovery_request()),
        Err(Error::Conflict)
    ));
    let f = Fixture::new();
    let mut store = f.store();
    let secrets = [plugness_ir::trail_mask::Secret {
        name: "model-name".into(),
        value: "model-a".into(),
    }];
    drop(
        store
            .start_usage(&f.domain, &Fixture::request(&prices), &secrets)
            .unwrap(),
    );
    assert!(store.recover_usage(&f.domain, &recovery_request()).is_err());
    assert_eq!(f.counts(), (1, 1));
}

#[test]
fn recovered_pending_can_retry_failed_audit_without_zero_cost_fallback() {
    let f = Fixture::new();
    let prices = Fixture::prices();
    drop(
        f.store()
            .start_usage(&f.domain, &Fixture::request(&prices), &[])
            .unwrap(),
    );
    let mut store = f.store();
    let pending = store.recover_usage(&f.domain, &recovery_request()).unwrap();
    f.db().execute_batch("CREATE TRIGGER fail_audit BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(
        store
            .finish_usage(&f.domain, &pending, None, 20, &[])
            .is_err()
    );
    assert_eq!(f.counts(), (1, 1));
    f.db().execute_batch("DROP TRIGGER fail_audit;").unwrap();
    let result = store
        .finish_usage(&f.domain, &pending, None, 20, &[])
        .unwrap();
    assert_eq!(result.cost_micro_usd(), 19_384);
    assert!(result.estimated());
}

#[test]
fn legacy_hash_only_start_is_not_reconstructed_from_current_prices() {
    let f = Fixture::new();
    let mut store = f.store();
    f.db().execute_batch("INSERT INTO usage(domain,attempt_id,turn_no,task_id,session_id,started,model,price_table_version,day,applied_rev) VALUES('default','attempt',1,'task','session',10,'model-a','prices-v1',0,0);").unwrap();
    store.append_masked_event(&f.domain,&plugness_ir::trail_record::Event{kind:"host_event".into(),time:10,session:Some("session".into()),task:Some("task".into()),attempt:Some("attempt".into()),actor:"plugness".into(),live_revision:0,payload:serde_json::json!({"event":"usage_start","turn_no":1,"model":"model-a","price_table_version":"prices-v1","input_bytes":6000,"price_basis_digest":"a".repeat(64)})}).unwrap();
    assert!(store.recover_usage(&f.domain, &recovery_request()).is_err());
    assert_eq!(f.counts(), (1, 1));
}

#[test]
fn recovery_preserves_missing_model_estimate_and_clock_regression_evidence() {
    let f = Fixture::new();
    let mut store = f.store();
    let prices = Fixture::prices();
    store
        .append_masked_event(
            &f.domain,
            &plugness_ir::trail_record::Event {
                kind: "host_event".into(),
                time: 100,
                session: Some("session".into()),
                task: Some("task".into()),
                attempt: Some("attempt".into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload: serde_json::json!({"event":"fixture"}),
            },
        )
        .unwrap();
    let mut request = Fixture::request(&prices);
    request.model = "missing-model";
    drop(store.start_usage(&f.domain, &request, &[]).unwrap());
    drop(store);
    let mut store = f.store();
    let pending = store.recover_usage(&f.domain, &recovery_request()).unwrap();
    let result = store
        .finish_usage(&f.domain, &pending, Some(tokens()), 20, &[])
        .unwrap();
    assert!(result.estimated());
    assert_eq!(result.cost_micro_usd(), 14);
    assert_eq!(store.verify_trail(&f.domain, 10, None).unwrap(), 3);
}

#[test]
fn valid_audit_record_with_inconsistent_price_commitment_is_refused() {
    let f = Fixture::new();
    let mut store = f.store();
    f.db().execute_batch("INSERT INTO usage(domain,attempt_id,turn_no,task_id,session_id,started,model,price_table_version,day,applied_rev) VALUES('default','attempt',1,'task','session',10,'model-a','prices-v1',0,0);").unwrap();
    store.append_masked_event(&f.domain,&plugness_ir::trail_record::Event{kind:"host_event".into(),time:10,session:Some("session".into()),task:Some("task".into()),attempt:Some("attempt".into()),actor:"plugness".into(),live_revision:0,payload:serde_json::json!({"event":"usage_start","accounting_schema":1,"turn_no":1,"model":"model-a","price_table_version":"prices-v1","input_bytes":6000,"price_basis":{"input":1_000_000,"output":1_000_000,"cache_read":1_000_000,"cache_write":1_000_000,"max_output_tokens":null,"estimated":false},"price_basis_digest":"0".repeat(64)})}).unwrap();
    assert_eq!(store.verify_trail(&f.domain, 10, None).unwrap(), 1);
    assert!(store.recover_usage(&f.domain, &recovery_request()).is_err());
    assert_eq!(f.counts(), (1, 1));
}

#[test]
fn masked_event_name_cannot_hide_an_ambiguous_start() {
    let f = Fixture::new();
    let mut store = f.store();
    let prices = Fixture::prices();
    let secrets = [plugness_ir::trail_mask::Secret {
        name: "event-name".into(),
        value: "usage_start".into(),
    }];
    drop(
        store
            .start_usage(&f.domain, &Fixture::request(&prices), &secrets)
            .unwrap(),
    );
    let body: String = f
        .db()
        .query_row("SELECT payload FROM trail", [], |r| r.get(0))
        .unwrap();
    let mut payload: serde_json::Value = serde_json::from_str(&body).unwrap();
    payload["event"] = serde_json::json!("usage_start");
    store
        .append_masked_event(
            &f.domain,
            &plugness_ir::trail_record::Event {
                kind: "host_event".into(),
                time: 10,
                session: Some("session".into()),
                task: Some("task".into()),
                attempt: Some("attempt".into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload,
            },
        )
        .unwrap();
    assert!(matches!(
        store.recover_usage(&f.domain, &recovery_request()),
        Err(Error::InvalidRow)
    ));
    assert_eq!(f.counts(), (1, 2));
}
