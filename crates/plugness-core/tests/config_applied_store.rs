//! Actual audit persistence, not evidence that a host acknowledged configuration.
use plugness_core::{
    config_applied_store::ConfigApplied,
    sqlite_store::{Options, PATH, Store},
};
use plugness_ir::{retention_policy::PayloadMode, runtime_p2::Method, trail_mask::Secret};
use plugness_types::{DomainId, Sha256};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};
struct Fixture {
    root: PathBuf,
    domain: DomainId,
    snapshot: Sha256,
}
impl Fixture {
    fn new() -> Self {
        static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "plugness-config-applied-{}-{}-{}",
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
            snapshot: "a".repeat(64).parse().unwrap(),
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
    fn request<'a>(&'a self, items: &'a [Value]) -> ConfigApplied<'a> {
        ConfigApplied {
            task_id: "task",
            attempt_id: "attempt",
            expected_session_id: "session",
            lease_owner: "worker",
            expected_epoch: 3,
            clock: 10,
            revision: 4,
            snapshot_id: &self.snapshot,
            items,
            method: Method::RuntimeChange,
            payload_mode: PayloadMode::Full,
        }
    }
    fn count(&self) -> i64 {
        self.db()
            .query_row("SELECT count(*) FROM trail", [], |r| r.get(0))
            .unwrap()
    }
    fn payload(&self) -> Value {
        serde_json::from_str(
            &self
                .db()
                .query_row(
                    "SELECT payload FROM trail ORDER BY seq DESC LIMIT 1",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .unwrap(),
        )
        .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let path = self.root.canonicalize().unwrap();
        assert_eq!(
            path.parent(),
            Some(std::env::temp_dir().canonicalize().unwrap().as_path())
        );
        assert!(
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("plugness-config-applied-")
        );
        fs::remove_dir_all(path).unwrap();
    }
}
#[test]
fn applied_audit_has_bound_envelope_sorted_items_and_explicit_method() {
    for (method, label) in [
        (Method::RuntimeChange, "runtime_change"),
        (Method::Resume, "resume"),
        (Method::NewThread, "new_thread"),
    ] {
        let f = Fixture::new();
        let items = [
            json!({"key":"control.steer","from":[],"to":[]}),
            json!({"key":"control.pause","from":true,"to":false}),
        ];
        let mut req = f.request(&items);
        req.method = method;
        let recorded = f
            .store()
            .record_config_applied(&f.domain, &req, &[])
            .unwrap();
        assert_eq!(recorded.seq(), 1);
        assert!(!recorded.hash().is_empty());
        let payload = f.payload();
        assert_eq!(payload["revision"], json!(4));
        assert_eq!(payload["method"], json!(label));
        assert_eq!(payload["items"][0]["key"], json!("control.pause"));
        assert_eq!(payload["items"][1]["key"], json!("control.steer"));
        let envelope: (String, String, String, String, String, i64) = f
            .db()
            .query_row(
                "SELECT type,actor,session,task,attempt,live_revision FROM trail",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(
            envelope,
            (
                "config_applied".into(),
                "plugness".into(),
                "session".into(),
                "task".into(),
                "attempt".into(),
                4
            )
        );
        assert_eq!(
            f.db()
                .query_row("SELECT state FROM tasks", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "running"
        );
    }
}
#[test]
fn malformed_items_and_stale_scope_are_rejected_without_audit() {
    for items in [
        vec![json!({"key":"x","from":0})],
        vec![json!({"key":"","from":0,"to":1})],
        vec![json!({"key":"x","from":0,"to":1,"extra":true})],
        vec![
            json!({"key":"x","from":0,"to":1}),
            json!({"key":"x","from":1,"to":2}),
        ],
        vec![json!({"key":"x","from":0.5,"to":1})],
    ] {
        let f = Fixture::new();
        assert!(
            f.store()
                .record_config_applied(&f.domain, &f.request(&items), &[])
                .is_err()
        );
        assert_eq!(f.count(), 0);
    }
    for fault in 0..6 {
        let f = Fixture::new();
        let mut req = f.request(&[]);
        match fault {
            0 => req.expected_epoch = 2,
            1 => req.expected_session_id = "other",
            2 => req.attempt_id = "other",
            3 => req.lease_owner = "other",
            4 => req.clock = 1000,
            _ => req.revision = 9_007_199_254_740_992,
        };
        assert!(
            f.store()
                .record_config_applied(&f.domain, &req, &[])
                .is_err()
        );
        assert_eq!(f.count(), 0);
    }
}
#[test]
fn failed_insert_does_not_advance_audit_sequence_and_empty_baseline_is_recordable() {
    let f = Fixture::new();
    f.db().execute_batch("CREATE TRIGGER refuse_config BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(
        f.store()
            .record_config_applied(&f.domain, &f.request(&[]), &[])
            .is_err()
    );
    assert_eq!(f.count(), 0);
    f.db().execute_batch("DROP TRIGGER refuse_config").unwrap();
    let row = f
        .store()
        .record_config_applied(&f.domain, &f.request(&[]), &[])
        .unwrap();
    assert_eq!(row.seq(), 1);
    assert_eq!(f.payload()["items"], json!([]));
}
#[test]
fn hash_only_omits_payload_and_matches_digest_of_full_masked_items() {
    let mut expected = None;
    for mode in [PayloadMode::Full, PayloadMode::HashOnly] {
        let f = Fixture::new();
        let items =
            [json!({"key":"control.steer","from":[],"to":[{"text":"fixture-private-token"}]})];
        let mut req = f.request(&items);
        req.payload_mode = mode;
        f.store()
            .record_config_applied(
                &f.domain,
                &req,
                &[Secret {
                    name: "credential".into(),
                    value: "fixture-private-token".into(),
                }],
            )
            .unwrap();
        let (body, digest): (Option<String>, String) = f
            .db()
            .query_row("SELECT payload,payload_digest FROM trail", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        if mode == PayloadMode::Full {
            let body = body.unwrap();
            assert!(!body.contains("fixture-private-token"));
            assert!(body.contains("REDACTED:secret://credential"));
            expected = Some(digest);
        } else {
            assert!(body.is_none());
            assert_eq!(Some(digest), expected);
        }
    }
}
