use plugness_core::{
    approval_store::CreateAsk,
    decision_record::{self, Context},
    sqlite_store::{Options, PATH, Store},
    trail_store::{PayloadStorage, Query},
};
use plugness_ir::{
    approval::{AskSubject, Status},
    canonical,
    decision::{Decision, Level},
    trail_mask::Secret,
    trail_record::Event,
};
use plugness_types::{DomainId, Name, Sha256};
use rusqlite::Connection;
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    domain: DomainId,
    session: Name,
    snapshot: Sha256,
    input: Sha256,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-approval-store-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self {
            root,
            domain: "default".parse().unwrap(),
            session: "session".parse().unwrap(),
            snapshot: "a".repeat(64).parse().unwrap(),
            input: canonical::hash(&json!({"command":"echo test"}))
                .unwrap()
                .parse()
                .unwrap(),
        }
    }
    fn store(&self) -> Store {
        Store::open(&self.root, &self.domain, Options::default()).unwrap()
    }
    fn connection(&self) -> Connection {
        Connection::open(self.root.join(PATH)).unwrap()
    }
    fn commit(&self, store: &mut Store, level: Level, mode: PayloadStorage) -> u64 {
        self.commit_bound(store, level, mode, "main", None, None)
    }
    fn commit_bound(
        &self,
        store: &mut Store,
        level: Level,
        mode: PayloadStorage,
        role: &str,
        task: Option<&str>,
        attempt: Option<&str>,
    ) -> u64 {
        let context = Context {
            domain: self.domain.clone(),
            session: self.session.as_str().into(),
            task: task.map(str::to_owned),
            attempt: attempt.map(str::to_owned),
            role: role.into(),
            host: "codex".into(),
            phase: "approval_request".into(),
            tool: "Shell".into(),
            tool_input: json!({"command":"echo test"}),
            snapshot_id: self.snapshot.clone(),
            extension_results: json!([]),
        };
        let decision = Decision {
            decision: level,
            reason: "rule:base/check".into(),
            rule_id: Some("base/check".into()),
            live_revision: 2,
            stages: vec![],
            time: 10,
        };
        decision_record::commit(store, &context, decision, &[], mode)
            .seq
            .unwrap()
    }
    fn request<'a>(&'a self, decision_seq: u64, summary: &'a str) -> CreateAsk<'a> {
        CreateAsk {
            decision_seq,
            session: &self.session,
            tool: "Shell",
            input_digest: &self.input,
            snapshot_id: &self.snapshot,
            summary,
            clock: 20,
            timeout_ms: 1000,
        }
    }
    fn approval_count(&self) -> i64 {
        self.connection()
            .query_row("SELECT count(*) FROM approvals", [], |row| row.get(0))
            .unwrap()
    }
}

#[test]
fn subagent_task_and_attempt_bind_subject_from_the_committed_envelope() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let seq = fixture.commit_bound(
        &mut store,
        Level::Ask,
        PayloadStorage::Full,
        "sub",
        Some("task1"),
        Some("attempt1"),
    );
    let created = store
        .create_ask_approval(
            &fixture.domain,
            &fixture.request(seq, "review sub call"),
            &[],
        )
        .unwrap();
    let mut subject = AskSubject {
        domain: &fixture.domain,
        session: &fixture.session,
        tool: "Shell",
        input_digest: &fixture.input,
        snapshot_id: &fixture.snapshot,
        decision_seq: seq,
        rule_id: Some("base/check"),
        role: "sub",
        task: Some("task1"),
        attempt: Some("attempt1"),
        host: "codex",
        phase: "approval_request",
    };
    assert_eq!(created.subject_digest, subject.digest().unwrap());
    subject.attempt = Some("attempt2");
    assert_ne!(created.subject_digest, subject.digest().unwrap());
    subject.attempt = Some("attempt1");
    subject.task = Some("task2");
    assert_ne!(created.subject_digest, subject.digest().unwrap());
    let page = store
        .query_trail(&fixture.domain, &Query::default())
        .unwrap();
    assert!(page.records[0]["payload"].get("task").is_none());
    assert!(page.records[0]["payload"].get("attempt").is_none());
    assert_eq!(page.records[1]["task"], "task1");
    assert_eq!(page.records[1]["attempt"], "attempt1");
    let task: String = fixture
        .connection()
        .query_row("SELECT task_id FROM approvals", [], |row| row.get(0))
        .unwrap();
    assert_eq!(task, "task1");
    let retried = store
        .create_ask_approval(&fixture.domain, &fixture.request(seq, "retry"), &[])
        .unwrap();
    assert_eq!(retried.approval_id, created.approval_id);
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 2);
}

#[test]
fn concurrent_store_connections_create_exactly_one_request_for_one_decision() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let seq = fixture.commit(&mut store, Level::Ask, PayloadStorage::Full);
    let first = fixture.store();
    let second = fixture.store();
    let barrier = std::sync::Barrier::new(2);
    let approvals = std::thread::scope(|scope| {
        let create = |mut writer: Store| {
            barrier.wait();
            writer
                .create_ask_approval(
                    &fixture.domain,
                    &fixture.request(seq, "concurrent review"),
                    &[],
                )
                .unwrap()
        };
        let first = scope.spawn(move || create(first));
        let second = scope.spawn(move || create(second));
        [first.join().unwrap(), second.join().unwrap()]
    });
    assert_eq!(approvals[0], approvals[1]);
    assert_eq!(approvals[0].approval_id, "apr-2");
    assert_eq!(fixture.approval_count(), 1);
    assert_eq!(store.verify_trail(&fixture.domain, 10, None).unwrap(), 2);
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn request_id_follows_new_trail_sequence_and_retries_do_not_create_new_grants() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let decision_seq = fixture.commit(&mut store, Level::Ask, PayloadStorage::Full);
    store
        .append_masked_event(
            &fixture.domain,
            &Event {
                kind: "host_event".into(),
                time: 11,
                session: Some("session".into()),
                task: None,
                attempt: None,
                actor: "host".into(),
                live_revision: 2,
                payload: json!({"event":"intervening"}),
            },
        )
        .unwrap();
    let first = store
        .create_ask_approval(
            &fixture.domain,
            &fixture.request(decision_seq, "review command"),
            &[],
        )
        .unwrap();
    assert_eq!(first.approval_id, "apr-3");
    assert_eq!(first.status, Status::Pending);
    assert_eq!(first.requested, 20);
    assert_eq!(first.expires, 1020);
    let mut retry = fixture.request(decision_seq, "changed summary");
    retry.clock = 30;
    retry.timeout_ms = 5000;
    let duplicate = store
        .create_ask_approval(&fixture.domain, &retry, &[])
        .unwrap();
    assert_eq!(duplicate.approval_id, first.approval_id);
    assert_eq!(duplicate.subject_digest, first.subject_digest);
    assert_eq!(duplicate.subject_summary, first.subject_summary);
    assert_eq!(duplicate.expires, first.expires);
    assert_eq!(fixture.approval_count(), 1);
    assert_eq!(store.verify_trail(&fixture.domain, 20, None).unwrap(), 3);
    let page = store
        .query_trail(&fixture.domain, &Query::default())
        .unwrap();
    let event = &page.records[2];
    assert_eq!(event["type"], "approval_request");
    assert_eq!(event["payload"]["approval_id"], first.approval_id);
    assert_eq!(event["payload"]["kind"], "ask");
    assert_eq!(
        event["payload"]["subject_digest"],
        first.subject_digest.as_str()
    );
    assert_eq!(event["payload"]["expires"], first.expires);
    let next_decision = fixture.commit(&mut store, Level::Ask, PayloadStorage::Full);
    let next = store
        .create_ask_approval(
            &fixture.domain,
            &fixture.request(next_decision, "same call again"),
            &[],
        )
        .unwrap();
    assert_eq!(next.approval_id, "apr-5");
    assert_ne!(next.subject_digest, first.subject_digest);
    retry.clock = first.expires;
    assert!(
        store
            .create_ask_approval(&fixture.domain, &retry, &[])
            .is_err()
    );
    assert_eq!(fixture.approval_count(), 2);
    assert_eq!(store.verify_trail(&fixture.domain, 20, None).unwrap(), 6);
    let status: String = fixture
        .connection()
        .query_row(
            "SELECT status FROM approvals WHERE approval_id=?1",
            [&first.approval_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(status, "timeout");
    let retried = store
        .create_ask_approval(&fixture.domain, &retry, &[])
        .unwrap();
    assert_eq!(retried.status, Status::Timeout);
    assert_eq!(store.verify_trail(&fixture.domain, 20, None).unwrap(), 6);
}

#[test]
fn creation_requires_real_ask_payload_and_matching_session_tool_and_digests() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let allow = fixture.commit(&mut store, Level::Allow, PayloadStorage::Full);
    let deny = fixture.commit(&mut store, Level::Deny, PayloadStorage::Full);
    let hidden = fixture.commit(&mut store, Level::Ask, PayloadStorage::HashOnly);
    let ask = fixture.commit(&mut store, Level::Ask, PayloadStorage::Full);
    for seq in [allow, deny, hidden, 999] {
        assert!(
            store
                .create_ask_approval(&fixture.domain, &fixture.request(seq, "review"), &[])
                .is_err()
        );
    }
    let other_session: Name = "other".parse().unwrap();
    let other_digest: Sha256 = "b".repeat(64).parse().unwrap();
    for field in ["session", "tool", "input", "snapshot", "clock", "timeout"] {
        let mut request = fixture.request(ask, "review");
        match field {
            "session" => request.session = &other_session,
            "tool" => request.tool = "Other",
            "input" => request.input_digest = &other_digest,
            "snapshot" => request.snapshot_id = &other_digest,
            "clock" => request.clock = i64::MAX,
            "timeout" => request.timeout_ms = 0,
            _ => unreachable!(),
        }
        assert!(
            store
                .create_ask_approval(&fixture.domain, &request, &[])
                .is_err(),
            "{field}"
        );
    }
    assert!(
        store
            .create_ask_approval(
                &"other".parse().unwrap(),
                &fixture.request(ask, "review"),
                &[]
            )
            .is_err()
    );
    assert_eq!(fixture.approval_count(), 0);
    assert_eq!(store.verify_trail(&fixture.domain, 20, None).unwrap(), 4);
}

#[test]
fn masks_summary_and_rolls_back_both_tables_on_either_insert_failure() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let ask = fixture.commit(&mut store, Level::Ask, PayloadStorage::Full);
    let connection = fixture.connection();
    for trigger in [
        "CREATE TRIGGER fail_approval BEFORE INSERT ON approvals BEGIN SELECT RAISE(ABORT,'fixture failure'); END",
        "CREATE TRIGGER fail_approval BEFORE INSERT ON trail WHEN NEW.type='approval_request' BEGIN SELECT RAISE(ABORT,'fixture failure'); END",
    ] {
        connection.execute_batch(trigger).unwrap();
        assert!(
            store
                .create_ask_approval(&fixture.domain, &fixture.request(ask, "review"), &[])
                .is_err()
        );
        assert_eq!(fixture.approval_count(), 0);
        assert_eq!(store.verify_trail(&fixture.domain, 20, None).unwrap(), 1);
        connection
            .execute_batch("DROP TRIGGER fail_approval")
            .unwrap();
    }
    let secrets = [Secret {
        name: "credential".into(),
        value: "fixture-private-token".into(),
    }];
    let approval = store
        .create_ask_approval(
            &fixture.domain,
            &fixture.request(ask, "review fixture-private-token"),
            &secrets,
        )
        .unwrap();
    assert_eq!(approval.approval_id, "apr-2");
    assert!(!approval.subject_summary.contains("fixture-private-token"));
    assert!(approval.subject_summary.contains("REDACTED"));
    let saved: String = connection
        .query_row("SELECT subject_summary FROM approvals", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(saved, approval.subject_summary);
    let page = store
        .query_trail(&fixture.domain, &Query::default())
        .unwrap();
    assert!(
        !serde_json::to_string(&page.records)
            .unwrap()
            .contains("fixture-private-token")
    );
    assert_eq!(store.verify_trail(&fixture.domain, 20, None).unwrap(), 2);
}
