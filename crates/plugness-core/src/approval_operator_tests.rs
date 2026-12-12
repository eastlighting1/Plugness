//! Actual SQLite mutations under the in-memory operator guard and IPC service.
//! No socket transport, protected token publication or production agent auth.
use crate::{
    approval_lifecycle::OperatorDecision,
    approval_store::{CreateAsk, Error},
    decision_record::{self, Context},
    operator_auth::{Authority, Connection},
    sqlite_store::{Options, PATH, Store},
    trail_store::{PayloadStorage, Query},
};
use plugness_ir::{
    approval::{ApprovalId, Status},
    canonical,
    decision::{Decision, Level},
};
use plugness_types::{DomainId, Sha256};
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Barrier,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-approval-operator-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self {
            root,
            domain: "default".parse().unwrap(),
        }
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn sql(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.root.join(PATH)).unwrap()
    }
    fn create(&self, store: &mut Store) -> ApprovalId {
        self.create_for_session(store, "session")
    }
    fn create_for_session(&self, store: &mut Store, session_name: &str) -> ApprovalId {
        let snapshot = "a".repeat(64).parse().unwrap();
        let input = json!({"command":"echo test"});
        let digest = canonical::hash(&input).unwrap().parse().unwrap();
        let session = session_name.parse().unwrap();
        let context = Context {
            domain: self.domain.clone(),
            session: session_name.into(),
            task: None,
            attempt: None,
            role: "main".into(),
            host: "codex".into(),
            phase: "approval_request".into(),
            tool: "Shell".into(),
            tool_input: input,
            snapshot_id: snapshot,
            extension_results: json!([]),
        };
        let decision = Decision {
            decision: Level::Ask,
            reason: "review".into(),
            rule_id: Some("base/review".into()),
            live_revision: 1,
            stages: vec![],
            time: 10,
        };
        let seq = decision_record::commit(store, &context, decision, &[], PayloadStorage::Full)
            .seq
            .unwrap();
        store
            .create_ask_approval(
                &self.domain,
                &CreateAsk {
                    decision_seq: seq,
                    session: &session,
                    tool: "Shell",
                    input_digest: &digest,
                    snapshot_id: &context.snapshot_id,
                    summary: "review",
                    clock: 20,
                    timeout_ms: 10,
                },
                &[],
            )
            .unwrap()
            .approval_id
            .parse()
            .unwrap()
    }
    fn state(&self, id: &ApprovalId) -> String {
        self.sql()
            .query_row(
                "SELECT status FROM approvals WHERE domain=?1 AND approval_id=?2",
                rusqlite::params![self.domain.as_str(), id.as_str()],
                |row| row.get(0),
            )
            .unwrap()
    }
    fn subject(&self, id: &ApprovalId) -> Sha256 {
        self.sql()
            .query_row(
                "SELECT subject_digest FROM approvals WHERE domain=?1 AND approval_id=?2",
                rusqlite::params![self.domain.as_str(), id.as_str()],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
            .parse()
            .unwrap()
    }
    fn approve(&self, store: &mut Store, id: &ApprovalId) -> u64 {
        let authority = Authority::generate().unwrap();
        let connection = Connection::new();
        let session = authority.test_authenticate(&connection);
        store
            .decide_approval(
                &self.domain,
                id,
                &authority.operator(&connection, &session),
                OperatorDecision::Approve,
                25,
            )
            .unwrap()
            .audit_seq
    }
}

#[test]
fn inspection_pending_expiry_commits_once_at_the_boundary() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let subject = fixture.subject(&id);
    let pending = store
        .inspect_ask_approval(&fixture.domain, &id, &subject, 29)
        .unwrap();
    assert_eq!(pending.status, Status::Pending);
    assert!(!pending.expired);
    assert_eq!(pending.audit_seq, id.sequence());
    let expired = store
        .inspect_ask_approval(&fixture.domain, &id, &subject, 30)
        .unwrap();
    assert_eq!(expired.status, Status::Timeout);
    assert!(expired.expired);
    assert!(expired.audit_seq > id.sequence());
    assert_eq!(fixture.state(&id), "timeout");
    assert_eq!(
        store
            .inspect_ask_approval(&fixture.domain, &id, &subject, 31)
            .unwrap(),
        expired
    );
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 3);
}

#[test]
fn inspection_expired_approved_is_observation_not_state_change() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let subject = fixture.subject(&id);
    let audit = fixture.approve(&mut store, &id);
    let observed = store
        .inspect_ask_approval(&fixture.domain, &id, &subject, 30)
        .unwrap();
    assert_eq!(observed.status, Status::Approved);
    assert!(observed.expired);
    assert_eq!(observed.audit_seq, audit);
    assert_eq!(fixture.state(&id), "approved");
    assert!(
        store
            .consume_ask_approval(&fixture.domain, &id, &subject, 30)
            .is_err()
    );
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 3);
}

#[test]
fn inspection_consumed_uses_original_approved_audit() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let subject = fixture.subject(&id);
    let audit = fixture.approve(&mut store, &id);
    store
        .consume_ask_approval(&fixture.domain, &id, &subject, 26)
        .unwrap();
    let observed = store
        .inspect_ask_approval(&fixture.domain, &id, &subject, 27)
        .unwrap();
    assert_eq!(observed.status, Status::Consumed);
    assert!(!observed.expired);
    assert_eq!(observed.audit_seq, audit);
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 3);
}

#[test]
fn inspection_rejects_subject_mismatch_and_regressed_or_unbounded_clock() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let subject = fixture.subject(&id);
    let wrong = "b".repeat(64).parse().unwrap();
    for (digest, clock) in [(&wrong, 30), (&subject, 19), (&subject, i64::MAX)] {
        assert!(
            store
                .inspect_ask_approval(&fixture.domain, &id, digest, clock)
                .is_err()
        );
        assert_eq!(fixture.state(&id), "pending");
    }
    fixture.approve(&mut store, &id);
    assert!(
        store
            .inspect_ask_approval(&fixture.domain, &id, &subject, 24)
            .is_err()
    );
    assert_eq!(fixture.state(&id), "approved");
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 3);
}

#[test]
fn inspection_rejects_tampered_terminal_audit() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let subject = fixture.subject(&id);
    let audit = fixture.approve(&mut store, &id);
    // Simulate out-of-band database corruption, beyond the normal append-only
    // trigger. Verified reading must still refuse the altered audit payload.
    fixture
        .sql()
        .execute_batch("DROP TRIGGER trail_no_update")
        .unwrap();
    fixture.sql().execute("UPDATE trail SET payload=json_set(payload,'$.outcome','denied') WHERE domain=?1 AND seq=?2", rusqlite::params![fixture.domain.as_str(), audit]).unwrap();
    assert!(
        store
            .inspect_ask_approval(&fixture.domain, &id, &subject, 26)
            .is_err()
    );
    assert_eq!(fixture.state(&id), "approved");
}

#[test]
fn consumption_requires_matching_unexpired_approved_subject_and_is_one_use() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let subject = fixture.subject(&id);
    assert!(
        store
            .consume_ask_approval(&fixture.domain, &id, &subject, 26)
            .is_err()
    );
    let audit = fixture.approve(&mut store, &id);
    let wrong: Sha256 = "b".repeat(64).parse().unwrap();
    for (digest, clock) in [(&wrong, 26), (&subject, 24), (&subject, 30)] {
        assert!(
            store
                .consume_ask_approval(&fixture.domain, &id, digest, clock)
                .is_err()
        );
        assert_eq!(fixture.state(&id), "approved");
    }
    let used = store
        .consume_ask_approval(&fixture.domain, &id, &subject, 26)
        .unwrap();
    assert_eq!(used.approval_id(), id.as_str());
    assert_eq!(used.subject_digest(), &subject);
    assert_eq!(used.consumed_at(), 26);
    assert_eq!(used.approval_audit_seq(), audit);
    assert_eq!(fixture.state(&id), "consumed");
    assert!(
        store
            .consume_ask_approval(&fixture.domain, &id, &subject, 27)
            .is_err()
    );
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 3);
}

#[test]
fn concurrent_consumers_cannot_receive_two_one_use_receipts() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let subject = fixture.subject(&id);
    fixture.approve(&mut store, &id);
    let mut first = fixture.store();
    let mut second = fixture.store();
    let barrier = Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let one = scope.spawn(|| {
            barrier.wait();
            first.consume_ask_approval(&fixture.domain, &id, &subject, 26)
        });
        let two = scope.spawn(|| {
            barrier.wait();
            second.consume_ask_approval(&fixture.domain, &id, &subject, 26)
        });
        [one.join().unwrap(), two.join().unwrap()]
    });
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(fixture.state(&id), "consumed");
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 3);
}

#[test]
fn missing_or_inconsistent_operator_audit_cannot_authorize_consumption() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let subject = fixture.subject(&id);
    let sql = fixture.sql();
    // A claimed approved row alone is not an operator authorization receipt.
    sql.execute("UPDATE approvals SET status='approved',decided=25,decided_by='operator' WHERE approval_id=?1",[id.as_str()]).unwrap();
    assert!(
        store
            .consume_ask_approval(&fixture.domain, &id, &subject, 26)
            .is_err()
    );
    assert_eq!(fixture.state(&id), "approved");

    let audited = fixture.create(&mut store);
    let audited_subject = fixture.subject(&audited);
    let audit_seq = fixture.approve(&mut store, &audited);
    sql.execute(
        "UPDATE approvals SET decided_by='forged-operator' WHERE approval_id=?1",
        [audited.as_str()],
    )
    .unwrap();
    assert!(
        store
            .consume_ask_approval(&fixture.domain, &audited, &audited_subject, 26)
            .is_err()
    );
    assert_eq!(fixture.state(&audited), "approved");
    sql.execute(
        "UPDATE approvals SET decided_by='operator' WHERE approval_id=?1",
        [audited.as_str()],
    )
    .unwrap();
    // Retention can remove a valid audit payload without breaking its chain;
    // missing authorization evidence must still prevent grant consumption.
    sql.execute(
        "UPDATE trail SET payload=NULL WHERE domain=?1 AND seq=?2",
        rusqlite::params![fixture.domain.as_str(), audit_seq],
    )
    .unwrap();
    assert!(
        store
            .consume_ask_approval(&fixture.domain, &audited, &audited_subject, 26)
            .is_err()
    );
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 5);
}

#[test]
fn consumption_update_failure_preserves_the_unconsumed_approved_record() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let subject = fixture.subject(&id);
    fixture.approve(&mut store, &id);
    let sql = fixture.sql();
    sql.execute_batch("CREATE TRIGGER fail_consume BEFORE UPDATE ON approvals WHEN NEW.status='consumed' BEGIN SELECT RAISE(ABORT,'fixture failure'); END").unwrap();
    assert!(
        store
            .consume_ask_approval(&fixture.domain, &id, &subject, 26)
            .is_err()
    );
    assert_eq!(fixture.state(&id), "approved");
    let consumed: Option<i64> = sql
        .query_row(
            "SELECT consumed FROM approvals WHERE approval_id=?1",
            [id.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(consumed, None);
    sql.execute_batch("DROP TRIGGER fail_consume").unwrap();
    assert!(
        store
            .consume_ask_approval(&fixture.domain, &id, &subject, 26)
            .is_ok()
    );
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 3);
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn authorized_decisions_commit_one_audit_and_expiry_overrides_operator_approval() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let authority = Authority::generate().unwrap();
    let connection = Connection::new();
    let session = authority.test_authenticate(&connection);
    let operator = authority.operator(&connection, &session);
    for (decision, clock, status, actor) in [
        (OperatorDecision::Approve, 25, Status::Approved, "operator"),
        (OperatorDecision::Deny, 25, Status::Denied, "operator"),
        (OperatorDecision::Approve, 30, Status::Timeout, "plugness"),
    ] {
        let id = fixture.create(&mut store);
        let result = store
            .decide_approval(&fixture.domain, &id, &operator, decision, clock)
            .unwrap();
        assert_eq!(result.status, status);
        assert_eq!(fixture.state(&id), status.as_str());
        let page = store
            .query_trail(&fixture.domain, &Query::default())
            .unwrap();
        let event = page
            .records
            .iter()
            .find(|row| row["seq"] == result.audit_seq)
            .unwrap();
        assert_eq!(event["type"], "approval_decision");
        assert_eq!(event["actor"], actor);
        assert_eq!(event["payload"]["decided_by"], actor);
        assert_eq!(event["payload"]["outcome"], status.as_str());
        assert_eq!(event["payload"]["approval_id"], id.as_str());
        assert!(
            store
                .decide_approval(
                    &fixture.domain,
                    &id,
                    &operator,
                    OperatorDecision::Approve,
                    clock
                )
                .is_err()
        );
    }
    assert_eq!(store.verify_trail(&fixture.domain, 20, None).unwrap(), 9);
}

#[test]
fn wrong_authority_connection_rotation_and_close_never_mutate_or_audit() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let authority = Authority::generate().unwrap();
    let connection = Connection::new();
    let session = authority.test_authenticate(&connection);
    let other = Authority::generate().unwrap();
    let other_connection = Connection::new();
    for operator in [
        other.operator(&connection, &session),
        authority.operator(&other_connection, &session),
    ] {
        assert!(matches!(
            store.decide_approval(
                &fixture.domain,
                &id,
                &operator,
                OperatorDecision::Approve,
                25
            ),
            Err(Error::Unauthorized(_))
        ));
    }
    authority.rotate().unwrap();
    assert!(matches!(
        store.decide_approval(
            &fixture.domain,
            &id,
            &authority.operator(&connection, &session),
            OperatorDecision::Approve,
            25
        ),
        Err(Error::Unauthorized(_))
    ));
    let fresh_connection = Connection::new();
    let fresh_session = authority.test_authenticate(&fresh_connection);
    let operator = authority.operator(&fresh_connection, &fresh_session);
    fresh_connection.close().unwrap();
    assert!(matches!(
        store.decide_approval(
            &fixture.domain,
            &id,
            &operator,
            OperatorDecision::Approve,
            25
        ),
        Err(Error::Unauthorized(_))
    ));
    assert_eq!(fixture.state(&id), "pending");
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 2);
}

#[test]
fn concurrent_operators_race_one_pending_cas_and_one_audit() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let mut first = fixture.store();
    let mut second = fixture.store();
    let authority = Authority::generate().unwrap();
    let first_connection = Connection::new();
    let second_connection = Connection::new();
    let first_session = authority.test_authenticate(&first_connection);
    let second_session = authority.test_authenticate(&second_connection);
    let first_operator = authority.operator(&first_connection, &first_session);
    let second_operator = authority.operator(&second_connection, &second_session);
    let barrier = Barrier::new(2);
    let outcomes = std::thread::scope(|scope| {
        let approve = scope.spawn(|| {
            barrier.wait();
            first.decide_approval(
                &fixture.domain,
                &id,
                &first_operator,
                OperatorDecision::Approve,
                25,
            )
        });
        let deny = scope.spawn(|| {
            barrier.wait();
            second.decide_approval(
                &fixture.domain,
                &id,
                &second_operator,
                OperatorDecision::Deny,
                25,
            )
        });
        [approve.join().unwrap(), deny.join().unwrap()]
    });
    assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
    assert!(
        outcomes
            .iter()
            .any(|outcome| matches!(outcome, Err(Error::Invalid("approval_already_decided"))))
    );
    let winner = outcomes.into_iter().find_map(Result::ok).unwrap();
    assert_eq!(fixture.state(&id), winner.status.as_str());
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 3);
}

#[test]
fn failed_audit_insert_rolls_back_operator_state_change() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let authority = Authority::generate().unwrap();
    let connection = Connection::new();
    let session = authority.test_authenticate(&connection);
    let operator = authority.operator(&connection, &session);
    let sql = fixture.sql();
    sql.execute_batch("CREATE TRIGGER fail_operator_audit BEFORE INSERT ON trail WHEN NEW.type='approval_decision' BEGIN SELECT RAISE(ABORT,'fixture failure'); END").unwrap();
    assert!(
        store
            .decide_approval(
                &fixture.domain,
                &id,
                &operator,
                OperatorDecision::Approve,
                25
            )
            .is_err()
    );
    assert_eq!(fixture.state(&id), "pending");
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 2);
    sql.execute_batch("DROP TRIGGER fail_operator_audit")
        .unwrap();
    let approved = store
        .decide_approval(
            &fixture.domain,
            &id,
            &operator,
            OperatorDecision::Approve,
            25,
        )
        .unwrap();
    assert_eq!(approved.status, Status::Approved);
    assert_eq!(approved.audit_seq, 3);
}

mod ipc {
    use super::*;
    use crate::{ipc_approval::Service, ipc_handshake::Action, ipc_hello::Gate};
    use plugness_ir::{
        ipc_wire::{Id, Message},
        trail_mask::Secret,
    };
    use serde_json::Value;

    pub(super) fn gate(authority: &Authority) -> Gate<'_> {
        let mut gate = Gate::new(authority, "fixture".into());
        authority.test_with_token(|token| {
            gate.receive("ipc.hello", Some(&json!({"protocol":1,"role":"operator","token":token,"client":{"name":"test","version":"1","language":"rust"}})),false).unwrap();
        });
        gate
    }
    fn request(params: Value) -> Message {
        Message::Request {
            id: Id::String("original-id".into()),
            method: "approval.decide".into(),
            params: Some(params),
        }
    }
    pub(super) fn reply(action: Action) -> Result<Value, plugness_ir::ipc_wire::RpcError> {
        let Action::Reply {
            message: Message::Response { id, result },
            ..
        } = action
        else {
            panic!("response expected")
        };
        assert!(id == Id::String("original-id".into()));
        result
    }
    pub(super) fn count(fixture: &Fixture) -> i64 {
        fixture
            .sql()
            .query_row("SELECT COUNT(*) FROM trail", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn ipc_decisions_envelopes_expiry_and_masked_reason() {
        let fixture = Fixture::new();
        let mut store = fixture.store();
        let authority = Authority::generate().unwrap();
        let mut gate = gate(&authority);
        let secrets = [Secret {
            name: "fixture".into(),
            value: "sentinel-private-note".into(),
        }];
        for (decision, clock, expected) in [
            ("approve", 25, "approved"),
            ("deny", 25, "denied"),
            ("approve", 30, "timed_out"),
        ] {
            let id = fixture.create(&mut store);
            let params = json!({"request_id":id.as_str(),"decision":decision,"reason":"review sentinel-private-note"});
            let mut service = Service {
                store: &mut store,
                domain: &fixture.domain,
                clock,
                secrets: &secrets,
            };
            let result = reply(service.receive(&mut gate, request(params.clone())))
                .unwrap_or_else(|_| panic!("operation success"));
            assert_eq!(result["status"], "ok");
            assert_eq!(result["data"]["status"], expected);
            assert_eq!(result["data"]["request_id"], id.as_str());
            let seq = result["data"]["trail_seq"].as_u64().unwrap();
            let payload: String = fixture
                .sql()
                .query_row("SELECT payload FROM trail WHERE seq=?1", [seq], |row| {
                    row.get(0)
                })
                .unwrap();
            assert!(!payload.contains("sentinel-private-note"));
            let payload: Value = serde_json::from_str(&payload).unwrap();
            assert!(
                payload["operator_reason"]
                    .as_str()
                    .unwrap()
                    .starts_with("review ")
            );
            let before = count(&fixture);
            let repeated = reply(service.receive(&mut gate, request(params)))
                .unwrap_or_else(|_| panic!("operation envelope"));
            assert_eq!(repeated["status"], "error");
            assert!(repeated["diagnostics"].to_string().contains("PLG-9042"));
            assert_eq!(count(&fixture), before);
        }
        let before = count(&fixture);
        let result = reply(
            Service {
                store: &mut store,
                domain: &fixture.domain,
                clock: 25,
                secrets: &[],
            }
            .receive(
                &mut gate,
                request(json!({"request_id":"apr-999999","decision":"approve"})),
            ),
        )
        .unwrap_or_else(|_| panic!("missing operation envelope"));
        assert_eq!(result["status"], "error");
        assert!(result["diagnostics"].to_string().contains("PLG-9041"));
        assert_eq!(count(&fixture), before);
    }

    #[test]
    fn ipc_invalid_params_unauthenticated_and_rotated_do_not_mutate() {
        let fixture = Fixture::new();
        let mut store = fixture.store();
        let id = fixture.create(&mut store);
        let authority = Authority::generate().unwrap();
        let mut authenticated = gate(&authority);
        let valid = json!({"request_id":id.as_str(),"decision":"approve"});
        let before = count(&fixture);
        for params in [
            json!({"request_id":id.as_str(),"decision":"approve","domain":"default"}),
            json!({"request_id":id.as_str(),"decision":"approve","reason":null}),
        ] {
            let error = reply(
                Service {
                    store: &mut store,
                    domain: &fixture.domain,
                    clock: 25,
                    secrets: &[],
                }
                .receive(&mut authenticated, request(params)),
            )
            .err()
            .unwrap();
            assert_eq!(error.code, -32602);
        }
        let mut new = Gate::new(&authority, "new".into());
        let error = reply(
            Service {
                store: &mut store,
                domain: &fixture.domain,
                clock: 25,
                secrets: &[],
            }
            .receive(&mut new, request(valid.clone())),
        )
        .err()
        .unwrap();
        assert_eq!(error.code, -32010);
        authority.rotate().unwrap();
        let error = reply(
            Service {
                store: &mut store,
                domain: &fixture.domain,
                clock: 25,
                secrets: &[],
            }
            .receive(&mut authenticated, request(valid)),
        )
        .err()
        .unwrap();
        assert_eq!(error.code, -32012);
        assert!(authenticated.is_closed());
        assert_eq!(fixture.state(&id), "pending");
        assert_eq!(count(&fixture), before);
    }

    #[test]
    fn ipc_notification_executes_once_and_storage_failure_rolls_back() {
        let fixture = Fixture::new();
        let mut store = fixture.store();
        let authority = Authority::generate().unwrap();
        let mut gate = gate(&authority);
        let id = fixture.create(&mut store);
        let notification = Message::Notification {
            method: "approval.decide".into(),
            params: Some(json!({"request_id":id.as_str(),"decision":"deny"})),
        };
        let action = Service {
            store: &mut store,
            domain: &fixture.domain,
            clock: 25,
            secrets: &[],
        }
        .receive(&mut gate, notification.clone());
        assert!(matches!(action, Action::Silent { close: false }));
        assert_eq!(fixture.state(&id), "denied");
        let before = count(&fixture);
        assert!(matches!(
            Service {
                store: &mut store,
                domain: &fixture.domain,
                clock: 25,
                secrets: &[]
            }
            .receive(&mut gate, notification),
            Action::Silent { close: false }
        ));
        assert_eq!(count(&fixture), before);
        let id = fixture.create(&mut store);
        fixture.sql().execute_batch("CREATE TRIGGER fail_ipc_audit BEFORE INSERT ON trail WHEN NEW.type='approval_decision' BEGIN SELECT RAISE(ABORT,'sentinel-sql-private'); END").unwrap();
        let before = count(&fixture);
        let error=reply(Service{store:&mut store,domain:&fixture.domain,clock:25,secrets:&[]}.receive(&mut gate,request(json!({"request_id":id.as_str(),"decision":"approve","reason":"sentinel-private-reason"})))).err().unwrap();
        assert_eq!(error.code, -32603);
        assert_eq!(error.message, "internal_error");
        assert_eq!(error.data, Some(json!({"reason":"internal_error"})));
        assert_eq!(fixture.state(&id), "pending");
        assert_eq!(count(&fixture), before);
    }
}

mod ipc_list {
    use super::ipc::{count, gate, reply};
    use super::*;
    use crate::{ipc_approval::Service, ipc_hello::Gate};
    use plugness_ir::ipc_wire::{Id, Message};
    use serde_json::Value;
    fn request(params: Option<Value>) -> Message {
        Message::Request {
            id: Id::String("original-id".into()),
            method: "approval.list".into(),
            params,
        }
    }
    fn list(
        store: &mut Store,
        domain: &DomainId,
        gate: &mut Gate<'_>,
        params: Option<Value>,
    ) -> Result<Value, plugness_ir::ipc_wire::RpcError> {
        reply(
            Service {
                store,
                domain,
                clock: 100,
                secrets: &[],
            }
            .receive(gate, request(params)),
        )
    }
    #[test]
    fn list_filters_scope_status_and_session_without_expiring_or_mutating() {
        let fixture = Fixture::new();
        let mut store = fixture.store();
        let pending = fixture.create(&mut store);
        let other_session = fixture.create_for_session(&mut store, "other");
        let approved = fixture.create(&mut store);
        fixture.approve(&mut store, &approved);
        let denied = fixture.create(&mut store);
        let expired = fixture.create(&mut store);
        let authority = Authority::generate().unwrap();
        let mut gate = gate(&authority);
        for (id, clock) in [(&denied, 25), (&expired, 30)] {
            store
                .decide_approval(
                    &fixture.domain,
                    id,
                    &gate.operator().unwrap(),
                    OperatorDecision::Deny,
                    clock,
                )
                .unwrap();
        }
        let other = Fixture {
            root: fixture.root.clone(),
            domain: "other-domain".parse().unwrap(),
        };
        let mut other_store = other.store();
        let _other_id = other.create(&mut other_store);
        // Both fixtures share one root; retain the owner until all stores close.
        std::mem::forget(other);
        let before = count(&fixture);
        let mut readonly =
            Store::open_readonly(&fixture.root, &fixture.domain, Options::default()).unwrap();
        let result = list(&mut readonly, &fixture.domain, &mut gate, None)
            .unwrap_or_else(|_| panic!("readonly listing"));
        assert_eq!(result["status"], "ok");
        let rows = result["data"]["requests"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().any(|r| r["request_id"] == pending.as_str()));
        assert!(
            rows.iter()
                .any(|r| r["request_id"] == other_session.as_str())
        );
        for row in rows {
            assert_eq!(row["domain"], "default");
            assert_eq!(row["tool"], "Shell");
            assert_eq!(row["status"], "pending");
            assert_eq!(row["created"], 20);
            assert_eq!(row["expires"], 30);
        }
        for (params, id, status) in [
            (json!({"session":"other"}), &other_session, "pending"),
            (json!({"status":"approved"}), &approved, "approved"),
            (json!({"status":"denied"}), &denied, "denied"),
            (json!({"status":"timed_out"}), &expired, "timed_out"),
        ] {
            let result = list(&mut readonly, &fixture.domain, &mut gate, Some(params))
                .unwrap_or_else(|_| panic!("filtered listing"));
            let rows = result["data"]["requests"].as_array().unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["request_id"], id.as_str());
            assert_eq!(rows[0]["status"], status);
        }
        assert_eq!(fixture.state(&pending), "pending");
        assert_eq!(fixture.state(&approved), "approved");
        assert_eq!(count(&fixture), before);
    }
    #[test]
    fn list_rejects_invalid_params_unauthorized_and_tampered_evidence() {
        let fixture = Fixture::new();
        let mut store = fixture.store();
        let id = fixture.create(&mut store);
        let authority = Authority::generate().unwrap();
        let mut authenticated = gate(&authority);
        let before = count(&fixture);
        for params in [
            json!({"status":"timeout"}),
            json!({"status":"consumed"}),
            json!({"status":null}),
            json!({"session":null}),
            json!({"domain":"default"}),
            json!([]),
        ] {
            assert_eq!(
                list(
                    &mut store,
                    &fixture.domain,
                    &mut authenticated,
                    Some(params)
                )
                .err()
                .unwrap()
                .code,
                -32602
            );
        }
        let mut unauthenticated = Gate::new(&authority, "new".into());
        assert_eq!(
            list(&mut store, &fixture.domain, &mut unauthenticated, None)
                .err()
                .unwrap()
                .code,
            -32010
        );
        authority.rotate().unwrap();
        assert_eq!(
            list(&mut store, &fixture.domain, &mut authenticated, None)
                .err()
                .unwrap()
                .code,
            -32012
        );
        assert!(authenticated.is_closed());
        let mut authenticated = gate(&authority);
        fixture.sql().execute("UPDATE approvals SET subject_summary='tampered private summary' WHERE approval_id=?1",[id.as_str()]).unwrap();
        let error = list(&mut store, &fixture.domain, &mut authenticated, None)
            .err()
            .unwrap();
        assert_eq!(error.code, -32603);
        assert_eq!(error.message, "internal_error");
        assert_eq!(error.data, Some(json!({"reason":"internal_error"})));
        assert_eq!(count(&fixture), before);
    }

    #[test]
    fn oversized_list_returns_busy_without_partial_results_or_audit() {
        let fixture = Fixture::new();
        let mut store = fixture.store();
        let id = fixture.create(&mut store);
        // Synthetic excess rows exercise the pre-validation bound; they are
        // deliberately not evidence-backed approvals and must never be listed.
        fixture.sql().execute(
            "WITH RECURSIVE n(x) AS (SELECT 10000 UNION ALL SELECT x+1 FROM n WHERE x<10999) INSERT INTO approvals(domain,approval_id,kind,session_id,status,subject_digest,subject_summary,requested,expires) SELECT domain,'apr-'||n.x,kind,session_id,status,subject_digest,subject_summary,requested,expires FROM approvals,n WHERE approval_id=?1",
            [id.as_str()],
        ).unwrap();
        let authority = Authority::generate().unwrap();
        let mut authenticated = gate(&authority);
        let before = count(&fixture);
        assert!(matches!(
            store.list_approvals(
                &fixture.domain,
                &authenticated.operator().unwrap(),
                Status::Pending,
                None
            ),
            Err(Error::Invalid("approval_list_busy"))
        ));
        let error = list(&mut store, &fixture.domain, &mut authenticated, None)
            .err()
            .unwrap();
        assert_eq!(error.code, -32015);
        assert_eq!(count(&fixture), before);
        assert_eq!(fixture.state(&id), "pending");
    }
}

#[test]
fn ipc_failed_response_flush_preserves_commit_and_permanently_blocks_replay() {
    use crate::{
        ipc_approval::Service,
        ipc_connection::{Connection as IpcConnection, Error as IpcError},
    };
    use plugness_ir::ipc_wire::{self, Frame, Id, Message};
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let authority = Authority::generate().unwrap();
    let mut connection = IpcConnection::new(&authority, "mutation-fixture".into());
    let mut service = Service {
        store: &mut store,
        domain: &fixture.domain,
        clock: 25,
        secrets: &[],
    };
    authority.test_with_token(|token| {
        let mut hello=serde_json::to_vec(&json!({"jsonrpc":"2.0","id":"hello","method":"ipc.hello","params":{"protocol":1,"role":"operator","token":token,"client":{"name":"fixture","version":"1","language":"rust"}}})).unwrap();
        hello.push(b'\n');
        let step=connection.feed(&mut service,&hello).unwrap();
        assert_eq!(step.consumed,hello.len()); assert!(!step.close);
        assert!(matches!(ipc_wire::parse_line(step.output.as_ref().unwrap()),Ok(Frame::Single(Message::Response{result:Ok(_),..}))));
        connection.acknowledge_write(true).unwrap();
    });
    let before = ipc::count(&fixture);
    let mut bytes=serde_json::to_vec(&json!({"jsonrpc":"2.0","id":"commit-once","method":"approval.decide","params":{"request_id":id.as_str(),"decision":"approve"}})).unwrap();
    bytes.push(b'\n');
    let step = connection.feed(&mut service, &bytes).unwrap();
    assert_eq!(step.consumed, bytes.len());
    assert!(!step.close);
    // These are prepared output bytes, not evidence of delivery to the peer.
    let Frame::Single(Message::Response {
        id: response_id,
        result: Ok(value),
    }) = ipc_wire::parse_line(step.output.as_ref().unwrap()).unwrap()
    else {
        panic!("success response prepared")
    };
    assert!(response_id == Id::String("commit-once".into()));
    assert_eq!(value["data"]["status"], "approved");
    assert_eq!(fixture.state(&id), "approved");
    assert_eq!(ipc::count(&fixture), before + 1);
    assert!(matches!(
        connection.feed(&mut service, &bytes),
        Err(IpcError::WritePending)
    ));
    connection.acknowledge_write(false).unwrap();
    assert!(connection.is_closed());
    assert!(matches!(
        connection.feed(&mut service, &bytes),
        Err(IpcError::Closed)
    ));
    assert_eq!(fixture.state(&id), "approved");
    assert_eq!(ipc::count(&fixture), before + 1);
}

#[cfg(windows)]
#[test]
#[ignore = "requires unrestricted local named-pipe client access"]
fn physical_pipe_authentication_commits_once_and_bad_token_never_mutates() {
    use crate::{
        ipc_approval::Service,
        ipc_daemon::{Activity, Server},
        operator_home::Home,
    };
    use std::{
        fs::OpenOptions,
        io::{BufRead, BufReader, Write},
        sync::mpsc,
        time::Duration,
    };
    let fixture = Fixture::new();
    let project = fixture.root.join("project");
    fs::create_dir(&project).unwrap();
    let home_path = fixture.root.join("private-home");
    let mut server = Server::bind(Home::create(&home_path, &project, &[]).unwrap()).unwrap();
    let endpoint = server.endpoint_name().to_owned();
    let client_home = Home::open(&home_path, &project, &[]).unwrap();
    let token = client_home.read_token().unwrap();
    let mut store = fixture.store();
    let approved = fixture.create(&mut store);
    let refused = fixture.create(&mut store);
    let before = ipc::count(&fixture);
    std::thread::scope(|scope| {
        let serving = scope.spawn(|| {
            for index in 0..2 {
                let mut session = server.accept(Duration::from_secs(5)).unwrap();
                let mut done = false;
                for _ in 0..8 {
                    let activity = session
                        .step(
                            &mut Service {
                                store: &mut store,
                                domain: &fixture.domain,
                                clock: 25,
                                secrets: &[],
                            },
                            Duration::from_secs(2),
                        )
                        .unwrap();
                    if index == 0 && fixture.state(&approved) == "approved" {
                        done = true;
                        break;
                    }
                    if index == 1 && activity == Activity::Closed {
                        done = true;
                        break;
                    }
                }
                assert!(done, "bounded server fixture did not finish");
                session.close();
            }
        });
        for valid in [true, false] {
            let id = if valid {
                approved.as_str()
            } else {
                refused.as_str()
            };
            let hello=token.with_value(|secret|json!({"jsonrpc":"2.0","id":"hello","method":"ipc.hello","params":{"protocol":1,"role":"operator","token":if valid {secret}else{"invalid-token"},"client":{"name":"fixture","version":"1","language":"rust"}}}));
            let mut input = serde_json::to_vec(&hello).unwrap();
            input.push(b'\n');
            input.extend(serde_json::to_vec(&json!({"jsonrpc":"2.0","id":"decide","method":"approval.decide","params":{"request_id":id,"decision":"approve"}})).unwrap());
            input.push(b'\n');
            let endpoint = endpoint.clone();
            let (sender, receiver) = mpsc::sync_channel(1);
            let client = std::thread::spawn(move || {
                let result = (|| -> std::io::Result<Vec<serde_json::Value>> {
                    let mut pipe = OpenOptions::new().read(true).write(true).open(endpoint)?;
                    pipe.write_all(&input)?;
                    let mut reader = BufReader::new(pipe);
                    let mut values = Vec::new();
                    for _ in 0..if valid { 2 } else { 1 } {
                        let mut line = String::new();
                        if reader.read_line(&mut line)? == 0 {
                            return Err(std::io::ErrorKind::UnexpectedEof.into());
                        }
                        values.push(
                            serde_json::from_str(&line)
                                .map_err(|_| std::io::Error::other("invalid fixture reply"))?,
                        );
                    }
                    Ok(values)
                })();
                let _ = sender.send(result);
            });
            // A worker owns blocking client I/O; the parent waits only a fixed
            // budget. Server sessions also have bounded accept/read/write waits.
            let result = receiver
                .recv_timeout(Duration::from_secs(8))
                .expect("client reply deadline");
            client.join().unwrap();
            let values = result.expect("native client exchange");
            if valid {
                assert_eq!(values[0]["id"], "hello");
                assert_eq!(values[0]["result"]["role"], "operator");
                assert_eq!(values[1]["id"], "decide");
                assert_eq!(values[1]["result"]["data"]["status"], "approved");
            } else {
                assert_eq!(values[0]["error"]["code"], -32012);
            }
        }
        serving.join().unwrap();
    });
    assert_eq!(fixture.state(&approved), "approved");
    assert_eq!(fixture.state(&refused), "pending");
    assert_eq!(ipc::count(&fixture), before + 1);
}

#[cfg(windows)]
#[test]
#[ignore = "requires unrestricted local named-pipe client access"]
fn idle_physical_connection_does_not_block_second_approval_commit() {
    use crate::{ipc_approval::Service, ipc_daemon::Server, operator_home::Home};
    use std::{
        fs::OpenOptions,
        io::{BufRead, BufReader, Write},
        sync::mpsc,
        time::{Duration, Instant},
    };
    let fixture = Fixture::new();
    let project = fixture.root.join("project");
    fs::create_dir(&project).unwrap();
    let home_path = fixture.root.join("private-home");
    let mut server = Server::bind(Home::create(&home_path, &project, &[]).unwrap()).unwrap();
    let endpoint = server.endpoint_name().to_owned();
    let home = Home::open(&home_path, &project, &[]).unwrap();
    let token = home.read_token().unwrap();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let before = ipc::count(&fixture);
    // First peer sends no hello. Keep both sides alive throughout the second
    // peer's commit, rather than obtaining progress by closing the idle peer.
    let idle_client = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&endpoint)
        .unwrap();
    let mut idle_session = server.accept(Duration::from_secs(3)).unwrap();
    let hello=token.with_value(|secret|json!({"jsonrpc":"2.0","id":"hello-second","method":"ipc.hello","params":{"protocol":1,"role":"operator","token":secret,"client":{"name":"fixture","version":"1","language":"rust"}}}));
    let mut input = serde_json::to_vec(&hello).unwrap();
    input.push(b'\n');
    input.extend(serde_json::to_vec(&json!({"jsonrpc":"2.0","id":"second-commit","method":"approval.decide","params":{"request_id":id.as_str(),"decision":"approve"}})).unwrap());
    input.push(b'\n');
    let (sender, receiver) = mpsc::sync_channel(1);
    let client = std::thread::spawn(move || {
        let result = (|| -> std::io::Result<Vec<serde_json::Value>> {
            let mut pipe = OpenOptions::new().read(true).write(true).open(endpoint)?;
            pipe.write_all(&input)?;
            let mut reader = BufReader::new(pipe);
            let mut replies = Vec::new();
            for _ in 0..2 {
                let mut line = String::new();
                if reader.read_line(&mut line)? == 0 {
                    return Err(std::io::ErrorKind::UnexpectedEof.into());
                }
                replies.push(
                    serde_json::from_str(&line)
                        .map_err(|_| std::io::Error::other("invalid fixture reply"))?,
                );
            }
            Ok(replies)
        })();
        let _ = sender.send(result);
    });
    let started = Instant::now();
    // This call must be possible while idle_session still owns its connection.
    let mut active = server.accept(Duration::from_secs(3)).unwrap();
    for _ in 0..8 {
        active
            .step(
                &mut Service {
                    store: &mut store,
                    domain: &fixture.domain,
                    clock: 25,
                    secrets: &[],
                },
                Duration::from_secs(1),
            )
            .unwrap();
        if fixture.state(&id) == "approved" {
            break;
        }
    }
    assert_eq!(fixture.state(&id), "approved");
    let result = receiver
        .recv_timeout(Duration::from_secs(3))
        .expect("second client reply deadline");
    client.join().unwrap();
    let replies = result.expect("second client exchange");
    assert_eq!(replies[0]["id"], "hello-second");
    assert_eq!(replies[0]["result"]["role"], "operator");
    assert_eq!(replies[1]["id"], "second-commit");
    assert_eq!(replies[1]["result"]["data"]["status"], "approved");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "second peer waited for idle hello expiry"
    );
    assert_eq!(ipc::count(&fixture), before + 1);
    active.close();
    idle_session.close();
    drop(idle_client);
}

#[cfg(windows)]
#[test]
#[ignore = "requires unrestricted local named-pipe client access"]
fn physical_shutdown_revokes_surviving_session_without_committing_queued_approval() {
    use crate::{
        ipc_approval::Service,
        ipc_daemon::{Activity, Server},
        operator_home::Home,
    };
    use std::{
        fs::OpenOptions,
        io::{BufRead, BufReader, Write},
        sync::mpsc,
        time::{Duration, Instant},
    };
    let fixture = Fixture::new();
    let project = fixture.root.join("project");
    fs::create_dir(&project).unwrap();
    let home_path = fixture.root.join("private-home");
    let mut server = Server::bind(Home::create(&home_path, &project, &[]).unwrap()).unwrap();
    let home = Home::open(&home_path, &project, &[]).unwrap();
    let token = home.read_token().unwrap();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let before = ipc::count(&fixture);
    let mut client = OpenOptions::new()
        .read(true)
        .write(true)
        .open(server.endpoint_name())
        .unwrap();
    let mut session = server.accept(Duration::from_secs(3)).unwrap();
    let hello=token.with_value(|secret|json!({"jsonrpc":"2.0","id":"hello-shutdown","method":"ipc.hello","params":{"protocol":1,"role":"operator","token":secret,"client":{"name":"fixture","version":"1","language":"rust"}}}));
    let mut bytes = serde_json::to_vec(&hello).unwrap();
    bytes.push(b'\n');
    client.write_all(&bytes).unwrap();
    let (sender, receiver) = mpsc::sync_channel(1);
    let reader = std::thread::spawn(move || {
        let mut reader = BufReader::new(client);
        let mut line = String::new();
        let result = reader.read_line(&mut line).and_then(|count| {
            if count == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            serde_json::from_str::<serde_json::Value>(&line)
                .map_err(|_| std::io::Error::other("invalid fixture reply"))
        });
        let _ = sender.send((reader.into_inner(), result));
    });
    assert_eq!(
        session
            .step(
                &mut Service {
                    store: &mut store,
                    domain: &fixture.domain,
                    clock: 25,
                    secrets: &[]
                },
                Duration::from_secs(2)
            )
            .unwrap(),
        Activity::Progress
    );
    let (mut client, result) = receiver
        .recv_timeout(Duration::from_secs(3))
        .expect("hello response deadline");
    reader.join().unwrap();
    let reply = result.expect("hello response");
    assert_eq!(reply["result"]["role"], "operator");
    assert_eq!(reply["id"], "hello-shutdown");
    // Bytes are queued before shutdown, so refusal cannot be explained by an
    // unconnected client or a failed client write.
    let mut queued=serde_json::to_vec(&json!({"jsonrpc":"2.0","id":"after-stop","method":"approval.decide","params":{"request_id":id.as_str(),"decision":"approve"}})).unwrap();
    queued.push(b'\n');
    client.write_all(&queued).unwrap();
    server.shutdown().unwrap();
    drop(server);
    assert!(
        Server::bind(Home::open(&home_path, &project, &[]).unwrap()).is_err(),
        "surviving session must retain home lease"
    );
    let outcome = session.step(
        &mut Service {
            store: &mut store,
            domain: &fixture.domain,
            clock: 25,
            secrets: &[],
        },
        Duration::from_secs(1),
    );
    assert!(matches!(outcome, Ok(Activity::Closed) | Err(_)));
    assert_eq!(fixture.state(&id), "pending");
    assert_eq!(ipc::count(&fixture), before);
    drop(session);
    drop(client);
    // Native cancellation may drain asynchronously. Do not require immediate
    // endpoint reuse, but never retry a mutation while waiting for release.
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match Server::bind(Home::open(&home_path, &project, &[]).unwrap()) {
            Ok(mut restarted) => {
                restarted.shutdown().unwrap();
                break;
            }
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => panic!("endpoint lease was not released after session drop"),
        }
    }
    assert_eq!(fixture.state(&id), "pending");
    assert_eq!(ipc::count(&fixture), before);
}

#[cfg(windows)]
#[test]
#[ignore = "requires unrestricted local named-pipe client access"]
fn physical_runtime_racing_operators_commit_one_decision_with_separate_stores() {
    physical_runtime_race(false);
}

#[cfg(windows)]
#[test]
#[ignore = "requires unrestricted local named-pipe client access"]
fn physical_runtime_samples_fresh_clock_after_waiting_for_approval_request() {
    physical_runtime_race(true);
}

#[cfg(windows)]
fn physical_runtime_race(expire_before_send: bool) {
    use crate::{
        ipc_daemon::Server,
        ipc_runtime::{self, Worker},
        operator_home::Home,
    };
    use std::{
        fs::OpenOptions,
        io::{BufRead, BufReader, Write},
        sync::{atomic::AtomicBool, mpsc},
        time::{Duration, Instant},
    };
    let fixture = Fixture::new();
    let project = fixture.root.join("project");
    fs::create_dir(&project).unwrap();
    let home_path = fixture.root.join("private-home");
    let server = Server::bind(Home::create(&home_path, &project, &[]).unwrap()).unwrap();
    let endpoint = server.endpoint_name().to_owned();
    let client_home = Home::open(&home_path, &project, &[]).unwrap();
    let token = client_home.read_token().unwrap();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let before = ipc::count(&fixture);
    let stop = AtomicBool::new(false);
    let now = std::sync::atomic::AtomicI64::new(25);
    struct StopOnDrop<'a>(&'a AtomicBool);
    impl Drop for StopOnDrop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    std::thread::scope(|scope| {
        let _stop_on_failure = StopOnDrop(&stop);
        let factory = || {
            Store::open(&fixture.root, &fixture.domain, Options::default())
                .map(|store| Worker {
                    store,
                    domain: fixture.domain.clone(),
                    secrets: vec![],
                })
                .map_err(|_| ipc_runtime::Error::WorkerInitialization)
        };
        let clock = || Ok(now.load(Ordering::Acquire));
        let (finished_tx, finished_rx) = mpsc::sync_channel(1);
        let stop_ref = &stop;
        let serving = scope.spawn(move || {
            let result =
                ipc_runtime::run(server, stop_ref, &factory, &clock, Duration::from_secs(2));
            let _ = finished_tx.send(result);
        });
        let (ready_tx, ready_rx) = mpsc::channel();
        let (results_tx, results_rx) = mpsc::channel();
        let mut starts = Vec::new();
        let mut clients = Vec::new();
        for index in 0..2 {
            let endpoint = endpoint.clone();
            let mut hello=token.with_value(|secret|serde_json::to_vec(&json!({"jsonrpc":"2.0","id":index,"method":"ipc.hello","params":{"protocol":1,"role":"operator","token":secret,"client":{"name":"fixture","version":"1","language":"rust"}}})).unwrap());
            hello.push(b'\n');
            let decision = if index == 0 { "approve" } else { "deny" };
            let mut request=serde_json::to_vec(&json!({"jsonrpc":"2.0","id":index+10,"method":"approval.decide","params":{"request_id":id.as_str(),"decision":decision}})).unwrap();
            request.push(b'\n');
            let ready = ready_tx.clone();
            let results = results_tx.clone();
            let (start_tx, start_rx) = mpsc::sync_channel(1);
            starts.push(start_tx);
            clients.push(std::thread::spawn(move || {
                let result = (|| -> std::io::Result<serde_json::Value> {
                    let deadline = Instant::now() + Duration::from_secs(3);
                    let mut pipe = loop {
                        match OpenOptions::new().read(true).write(true).open(&endpoint) {
                            Ok(pipe) => break pipe,
                            Err(error)
                                if error.raw_os_error() == Some(231)
                                    && Instant::now() < deadline =>
                            {
                                std::thread::sleep(Duration::from_millis(10))
                            }
                            Err(error) => return Err(error),
                        }
                    };
                    pipe.write_all(&hello)?;
                    let mut reader = BufReader::new(pipe);
                    let mut line = String::new();
                    if reader.read_line(&mut line)? == 0 {
                        return Err(std::io::ErrorKind::UnexpectedEof.into());
                    }
                    let accepted: serde_json::Value = serde_json::from_str(&line)
                        .map_err(|_| std::io::Error::other("invalid hello response"))?;
                    if accepted["result"]["role"] != "operator" {
                        return Err(std::io::Error::other("hello denied"));
                    }
                    ready
                        .send(())
                        .map_err(|_| std::io::Error::other("fixture ready channel"))?;
                    start_rx
                        .recv_timeout(Duration::from_secs(3))
                        .map_err(|_| std::io::Error::other("fixture start deadline"))?;
                    reader.get_mut().write_all(&request)?;
                    line.clear();
                    if reader.read_line(&mut line)? == 0 {
                        return Err(std::io::ErrorKind::UnexpectedEof.into());
                    }
                    serde_json::from_str(&line)
                        .map_err(|_| std::io::Error::other("invalid decision response"))
                })();
                let _ = results.send((index, result));
            }));
        }
        for _ in 0..2 {
            ready_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("two authenticated clients deadline");
        }
        // Hello used 25; the approval dispatch must sample after its read.
        if expire_before_send {
            now.store(31, Ordering::Release);
        }
        for start in starts {
            start.send(()).unwrap();
        }
        let mut successes = 0;
        let mut conflicts = 0;
        for _ in 0..2 {
            let (index, result) = results_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("racing response deadline");
            let response = result.expect("native client request");
            assert_eq!(response["id"], index + 10);
            match response["result"]["status"].as_str() {
                Some("ok") => {
                    if expire_before_send {
                        assert_eq!(response["result"]["data"]["status"], "timed_out");
                    }
                    successes += 1;
                }
                Some("error") => {
                    assert!(
                        response["result"]["diagnostics"]
                            .to_string()
                            .contains("PLG-9042")
                    );
                    conflicts += 1;
                }
                _ => panic!("unexpected operation response"),
            }
        }
        for client in clients {
            client.join().unwrap();
        }
        assert_eq!((successes, conflicts), (1, 1));
        stop.store(true, Ordering::Release);
        let report = finished_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("runner shutdown deadline")
            .expect("runner result");
        serving.join().unwrap();
        assert_eq!(report.accepted, 2);
        assert_eq!(report.completed + report.failed, 2);
    });
    if expire_before_send {
        assert_eq!(fixture.state(&id), "timeout");
    } else {
        assert!(matches!(fixture.state(&id).as_str(), "approved" | "denied"));
    }
    assert_eq!(ipc::count(&fixture), before + 1);
}

#[cfg(windows)]
#[test]
#[ignore = "requires unrestricted local named-pipe client access"]
fn physical_runtime_authenticated_idle_outlives_short_write_deadline() {
    physical_runtime_idle(false);
}

#[cfg(windows)]
#[test]
#[ignore = "requires unrestricted local named-pipe client access"]
fn physical_runtime_stop_interrupts_idle_poll_despite_long_write_deadline() {
    physical_runtime_idle(true);
}

#[cfg(windows)]
fn physical_runtime_idle(stop_while_idle: bool) {
    use crate::{
        ipc_daemon::Server,
        ipc_runtime::{self, Worker},
        operator_home::Home,
    };
    use std::{
        fs::OpenOptions,
        io::{BufRead, BufReader, Write},
        sync::{atomic::AtomicBool, mpsc},
        time::{Duration, Instant},
    };
    let fixture = Fixture::new();
    let project = fixture.root.join("project");
    fs::create_dir(&project).unwrap();
    let home_path = fixture.root.join("private-home");
    let server = Server::bind(Home::create(&home_path, &project, &[]).unwrap()).unwrap();
    let endpoint = server.endpoint_name().to_owned();
    let home = Home::open(&home_path, &project, &[]).unwrap();
    let token = home.read_token().unwrap();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let before = ipc::count(&fixture);
    let mut hello=token.with_value(|secret|serde_json::to_vec(&json!({"jsonrpc":"2.0","id":"idle-hello","method":"ipc.hello","params":{"protocol":1,"role":"operator","token":secret,"client":{"name":"fixture","version":"1","language":"rust"}}})).unwrap());
    hello.push(b'\n');
    let mut request=serde_json::to_vec(&json!({"jsonrpc":"2.0","id":"after-idle","method":"approval.decide","params":{"request_id":id.as_str(),"decision":"approve"}})).unwrap();
    request.push(b'\n');
    let stop = AtomicBool::new(false);
    let clock_calls = AtomicU64::new(0);
    struct StopOnDrop<'a>(&'a AtomicBool);
    impl Drop for StopOnDrop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    std::thread::scope(|scope| {
        let _stop_on_failure = StopOnDrop(&stop);
        let factory = || {
            Store::open(&fixture.root, &fixture.domain, Options::default())
                .map(|store| Worker {
                    store,
                    domain: fixture.domain.clone(),
                    secrets: vec![],
                })
                .map_err(|_| ipc_runtime::Error::WorkerInitialization)
        };
        let (finished_tx, finished_rx) = mpsc::sync_channel(1);
        let stop_ref = &stop;
        let calls = &clock_calls;
        let serving = scope.spawn(move || {
            let timeout = if stop_while_idle {
                Duration::from_secs(60)
            } else {
                Duration::from_millis(150)
            };
            let result = ipc_runtime::run(
                server,
                stop_ref,
                &factory,
                &|| {
                    calls.fetch_add(1, Ordering::AcqRel);
                    Ok(25)
                },
                timeout,
            );
            let _ = finished_tx.send(result);
        });
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (continue_tx, continue_rx) = mpsc::sync_channel::<bool>(1);
        let (result_tx, result_rx) = mpsc::sync_channel(1);
        let client = std::thread::spawn(move || {
            let result = (|| -> std::io::Result<Option<serde_json::Value>> {
                let mut pipe = OpenOptions::new().read(true).write(true).open(endpoint)?;
                pipe.write_all(&hello)?;
                let mut reader = BufReader::new(pipe);
                let mut line = String::new();
                if reader.read_line(&mut line)? == 0 {
                    return Err(std::io::ErrorKind::UnexpectedEof.into());
                }
                let hello: serde_json::Value = serde_json::from_str(&line)
                    .map_err(|_| std::io::Error::other("invalid hello"))?;
                if hello["result"]["role"] != "operator" {
                    return Err(std::io::Error::other("hello rejected"));
                }
                ready_tx
                    .send(())
                    .map_err(|_| std::io::Error::other("ready channel"))?;
                let send = continue_rx
                    .recv_timeout(Duration::from_secs(5))
                    .map_err(|_| std::io::Error::other("idle fixture deadline"))?;
                if !send {
                    return Ok(None);
                }
                reader.get_mut().write_all(&request)?;
                line.clear();
                if reader.read_line(&mut line)? == 0 {
                    return Err(std::io::ErrorKind::UnexpectedEof.into());
                }
                serde_json::from_str(&line)
                    .map(Some)
                    .map_err(|_| std::io::Error::other("invalid approval reply"))
            })();
            let _ = result_tx.send(result);
        });
        ready_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("authenticated idle readiness");
        let before_idle = clock_calls.load(Ordering::Acquire);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(
            clock_calls.load(Ordering::Acquire),
            before_idle,
            "idle polls must not sample the dispatch clock"
        );
        if stop_while_idle {
            let started = Instant::now();
            stop.store(true, Ordering::Release);
            let report = finished_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("idle shutdown must not wait 60 seconds")
                .expect("runner shutdown");
            assert!(started.elapsed() < Duration::from_secs(2));
            assert_eq!(report.accepted, 1);
            // Keep the client open until shutdown has completed: client EOF
            // must not be the mechanism that unblocks the runtime.
            continue_tx.send(false).unwrap();
            assert!(
                result_rx
                    .recv_timeout(Duration::from_secs(2))
                    .unwrap()
                    .unwrap()
                    .is_none()
            );
        } else {
            continue_tx.send(true).unwrap();
            let reply = result_rx
                .recv_timeout(Duration::from_secs(3))
                .expect("approval after idle deadline")
                .expect("approval after idle")
                .unwrap();
            assert_eq!(reply["id"], "after-idle");
            assert_eq!(reply["result"]["data"]["status"], "approved");
            stop.store(true, Ordering::Release);
            let report = finished_rx
                .recv_timeout(Duration::from_secs(3))
                .expect("runtime shutdown deadline")
                .expect("runner shutdown");
            assert_eq!(report.accepted, 1);
        }
        client.join().unwrap();
        serving.join().unwrap();
    });
    assert_eq!(
        fixture.state(&id),
        if stop_while_idle {
            "pending"
        } else {
            "approved"
        }
    );
    assert_eq!(
        ipc::count(&fixture),
        before + if stop_while_idle { 0 } else { 1 }
    );
}

#[test]
fn remote_serve_start_uses_trusted_context_and_does_not_mutate_sqlite() {
    use crate::{
        ipc_approval::Service, ipc_handshake::Action, ipc_hello::Gate,
        serve_operation::RunningDaemon,
    };
    use plugness_ir::ipc_wire::{Id, Message};
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let id = fixture.create(&mut store);
    let authority = Authority::generate().unwrap();
    let mut gate = ipc::gate(&authority);
    let context = std::sync::Arc::new(RunningDaemon::new("trusted-endpoint".into()));
    gate.set_daemon(context.clone());
    let request = |params| Message::Request {
        id: Id::String("original-id".into()),
        method: "serve.start".into(),
        params,
    };
    let before = ipc::count(&fixture);
    for params in [None, Some(json!({}))] {
        let result = ipc::reply(
            Service {
                store: &mut store,
                domain: &fixture.domain,
                clock: 25,
                secrets: &[],
            }
            .receive(&mut gate, request(params)),
        )
        .unwrap_or_else(|_| panic!("already running response"));
        assert_eq!(
            result,
            json!({"schema":1,"status":"ok","data":{"started":false,"reason":"already_running","pid":std::process::id(),"endpoint":"trusted-endpoint"},"diagnostics":[]})
        );
    }
    for params in [
        json!({"pid":7}),
        json!({"endpoint":"untrusted"}),
        json!([]),
        serde_json::Value::Null,
    ] {
        let error = ipc::reply(
            Service {
                store: &mut store,
                domain: &fixture.domain,
                clock: 25,
                secrets: &[],
            }
            .receive(&mut gate, request(Some(params))),
        )
        .err()
        .unwrap();
        assert_eq!(error.code, -32602);
    }
    for params in [None, Some(json!({"pid":7}))] {
        let action = Service {
            store: &mut store,
            domain: &fixture.domain,
            clock: 25,
            secrets: &[],
        }
        .receive(
            &mut gate,
            Message::Notification {
                method: "serve.start".into(),
                params,
            },
        );
        assert!(matches!(action, Action::Silent { close: false }));
    }
    let mut missing_context = ipc::gate(&authority);
    let error = ipc::reply(
        Service {
            store: &mut store,
            domain: &fixture.domain,
            clock: 25,
            secrets: &[],
        }
        .receive(&mut missing_context, request(None)),
    )
    .err()
    .unwrap();
    assert_eq!(error.code, -32603);
    let mut unauthenticated = Gate::new(&authority, "new".into());
    unauthenticated.set_daemon(context);
    let error = ipc::reply(
        Service {
            store: &mut store,
            domain: &fixture.domain,
            clock: 25,
            secrets: &[],
        }
        .receive(&mut unauthenticated, request(None)),
    )
    .err()
    .unwrap();
    assert_eq!(error.code, -32010);
    authority.rotate().unwrap();
    let error = ipc::reply(
        Service {
            store: &mut store,
            domain: &fixture.domain,
            clock: 25,
            secrets: &[],
        }
        .receive(&mut gate, request(None)),
    )
    .err()
    .unwrap();
    assert_eq!(error.code, -32012);
    assert!(gate.is_closed());
    assert_eq!(fixture.state(&id), "pending");
    assert_eq!(ipc::count(&fixture), before);
}
