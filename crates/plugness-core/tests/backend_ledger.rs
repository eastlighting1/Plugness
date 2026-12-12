use plugness_core::{
    backend::{Adapter, Error},
    backend_ledger::{Ledger, PAIRS},
    sqlite_store::{Options, PATH, Store},
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Fixture {
    root: PathBuf,
    domain: DomainId,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-bkd-ledger-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self {
            root,
            domain: "default".parse().unwrap(),
        }
    }
    fn adapter(&self) -> Ledger {
        Ledger {
            store: Store::open(&self.root, &self.domain, Options::default()).unwrap(),
        }
    }
    fn task(&self, id: &str) -> Value {
        json!({"task":{"task_id":id,"blueprint":"worker","state":"queued","contract_version":1,"epoch":0,"attempt_count":0,"created":0,"updated":0,"origin":"plugness"}})
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}
fn call(a: &mut Ledger, op: &str, p: Value) -> std::result::Result<Value, Error> {
    a.call(
        &"default".parse().unwrap(),
        op,
        &p,
        Instant::now() + Duration::from_secs(10),
    )
}
#[test]
fn create_roundtrip_isolation_idempotence_restart_and_contract_cas() {
    let f = Fixture::new();
    let mut a = f.adapter();
    let p = f.task("task");
    let original = call(&mut a, "task.create", p.clone()).unwrap();
    assert_eq!(call(&mut a, "task.create", p.clone()).unwrap(), original);
    let mut changed = p.clone();
    changed["task"]["created"] = json!(1);
    changed["task"]["updated"] = json!(1);
    assert_eq!(
        call(&mut a, "task.create", changed).unwrap_err().reason,
        "conflict"
    );
    assert!(
        a.call(
            &"other".parse().unwrap(),
            "task.get",
            &json!({"task_id":"task"}),
            Instant::now() + Duration::from_secs(1)
        )
        .is_err()
    );
    drop(a);
    let mut a = f.adapter();
    assert_eq!(
        call(&mut a, "task.get", json!({"task_id":"task"})).unwrap(),
        original
    );
    assert_eq!(
        call(
            &mut a,
            "contract.advance",
            json!({"task_id":"task","expected_version":1,"brief_ref":"brief-v2"})
        )
        .unwrap()["contract_version"],
        2
    );
    assert_eq!(
        call(
            &mut a,
            "contract.advance",
            json!({"task_id":"task","expected_version":1,"brief_ref":"brief-v3"})
        )
        .unwrap_err()
        .reason,
        "conflict"
    );
    let list = call(&mut a, "task.list", json!({"limit":1})).unwrap();
    assert_eq!(list["tasks"].as_array().unwrap().len(), 1);
}
#[test]
fn all_100_state_pairs_and_epoch_cas() {
    let f = Fixture::new();
    let mut a = f.adapter();
    let states = [
        "queued",
        "claimed",
        "running",
        "waiting",
        "checking",
        "reconcile",
        "cancelling",
        "done",
        "failed",
        "cancelled",
    ];
    for (i, from) in states.iter().enumerate() {
        for (j, to) in states.iter().enumerate() {
            let id = format!("t{i}-{j}");
            call(&mut a, "task.create", f.task(&id)).unwrap();
            let db = rusqlite::Connection::open(f.root.join(PATH)).unwrap();
            db.execute(
                "UPDATE tasks SET state=?1 WHERE task_id=?2",
                rusqlite::params![from, id],
            )
            .unwrap();
            let p = json!({"task_id":id,"from":from,"to":to,"expected_epoch":0,"actor":"plugness","reason":null,"now":1});
            let result = call(&mut a, "task.transition", p);
            let valid = PAIRS.iter().any(|(x, y, _)| x == from && y == to);
            assert_eq!(result.is_ok(), valid, "{from}->{to}: {result:?}");
            let state: String = db
                .query_row("SELECT state FROM tasks WHERE task_id=?1", [&id], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(state, if valid { *to } else { *from });
        }
    }
    call(&mut a, "task.create", f.task("epoch")).unwrap();
    let p = json!({"task_id":"epoch","from":"queued","to":"claimed","expected_epoch":1,"actor":"plugness","now":1});
    assert_eq!(
        call(&mut a, "task.transition", p).unwrap_err().reason,
        "conflict"
    );
}
#[test]
fn sixteen_claim_handle_and_epoch_writers() {
    let f = Fixture::new();
    let mut a = f.adapter();
    call(&mut a, "task.create", f.task("task")).unwrap();
    drop(a);
    for op in ["task.claim", "handle.cas", "epoch.bump"] {
        let barrier = Arc::new(Barrier::new(16));
        let results = std::thread::scope(|s| {
            let mut joins = vec![];
            for i in 0..16 {
                let barrier = barrier.clone();
                let mut a = f.adapter();
                joins.push(s.spawn(move||{barrier.wait();let p=match op{"task.claim"=>json!({"task_id":"task","lease_owner":"same-owner","lease_seconds":10,"max_running":2,"now":1}),"handle.cas"=>json!({"handle":"worker@default","expected":null,"new":format!("session{i}")}),_=>json!({"root_task_id":"task"})};call(&mut a,op,p)}));
            }
            joins
                .into_iter()
                .map(|j| j.join().unwrap())
                .collect::<Vec<_>>()
        });
        if op == "epoch.bump" {
            let mut epochs = results
                .into_iter()
                .map(|r| r.unwrap()["epoch"].as_u64().unwrap())
                .collect::<Vec<_>>();
            epochs.sort();
            assert_eq!(epochs, (1..=16).collect::<Vec<_>>());
        } else {
            assert_eq!(
                results.iter().filter(|r| r.is_ok()).count(),
                1,
                "{op}: {results:?}"
            );
        }
    }
}
#[test]
fn attempts_end_once_without_double_claim_count_and_expire_claims_only() {
    let f = Fixture::new();
    let mut a = f.adapter();
    for id in ["claimed", "running"] {
        call(&mut a, "task.create", f.task(id)).unwrap();
        call(
            &mut a,
            "task.claim",
            json!({"task_id":id,"lease_owner":"owner","lease_seconds":1,"max_running":3,"now":1}),
        )
        .unwrap();
    }
    let p = json!({"attempt":{"attempt_id":"attempt","task_id":"running","session_id":"session","host":"codex","contract_version":1,"fingerprint":format!("sha256:{}","a".repeat(64)),"started":2}});
    let attempt = call(&mut a, "attempt.create", p.clone()).unwrap();
    assert_eq!(call(&mut a, "attempt.create", p).unwrap(), attempt);
    assert_eq!(
        call(&mut a, "task.get", json!({"task_id":"running"})).unwrap()["attempt_count"],
        1
    );
    call(&mut a,"task.transition",json!({"task_id":"running","from":"claimed","to":"running","expected_epoch":0,"actor":"plugness","now":2})).unwrap();
    call(
        &mut a,
        "lease.extend",
        json!({"task_id":"running","lease_owner":"owner","lease_seconds":999,"now":10}),
    )
    .unwrap();
    assert_eq!(
        call(&mut a, "task.get", json!({"task_id":"running"})).unwrap()["lease_expires"],
        1010
    );
    let p = json!({"attempt_id":"attempt","patch":{"ended":20,"outcome":"submitted"}});
    call(&mut a, "attempt.update", p.clone()).unwrap();
    assert_eq!(
        call(&mut a, "attempt.update", p).unwrap_err().reason,
        "conflict"
    );
    assert_eq!(
        call(&mut a, "attempt.list", json!({"task_id":"running"})).unwrap()["attempts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        call(&mut a, "lease.expire", json!({"now":2000})).unwrap(),
        json!({"task_ids":["claimed"]})
    );
    assert_eq!(
        call(&mut a, "task.get", json!({"task_id":"running"})).unwrap()["state"],
        "running"
    );
}
#[test]
fn failed_trail_insert_rolls_back_transition() {
    let f = Fixture::new();
    let mut a = f.adapter();
    call(&mut a, "task.create", f.task("task")).unwrap();
    let db = rusqlite::Connection::open(f.root.join(PATH)).unwrap();
    db.execute_batch("CREATE TRIGGER reject_trail BEFORE INSERT ON trail BEGIN SELECT RAISE(ABORT,'test failure'); END;").unwrap();
    assert!(call(&mut a,"task.transition",json!({"task_id":"task","from":"queued","to":"claimed","actor":"plugness","expected_epoch":0,"now":1})).is_err());
    assert_eq!(
        call(&mut a, "task.get", json!({"task_id":"task"})).unwrap()["state"],
        "queued"
    );
}

#[test]
fn killed_writer_child() {
    let Some(root) = std::env::var_os("PLUGNESS_LEDGER_CRASH_FIXTURE") else {
        return;
    };
    let root = PathBuf::from(root);
    let _store = Store::open(&root, &"default".parse().unwrap(), Options::default()).unwrap();
    let mut db = rusqlite::Connection::open(root.join(PATH)).unwrap();
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .unwrap();
    tx.execute(
        "UPDATE tasks SET state='claimed' WHERE domain='default' AND task_id='task'",
        [],
    )
    .unwrap();
    fs::write(
        root.join("writer-entered"),
        b"after update, before Trail and commit",
    )
    .unwrap();
    loop {
        std::thread::park();
    }
}
#[test]
fn killed_mid_transaction_leaves_old_state_and_no_partial_trail() {
    let f = Fixture::new();
    let mut a = f.adapter();
    call(&mut a, "task.create", f.task("task")).unwrap();
    drop(a);
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "killed_writer_child", "--nocapture"])
        .env("PLUGNESS_LEDGER_CRASH_FIXTURE", &f.root)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !f.root.join("writer-entered").exists() {
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("child did not enter writer transaction");
        }
        assert!(child.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(5));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let mut a = f.adapter();
    assert_eq!(
        call(&mut a, "task.get", json!({"task_id":"task"})).unwrap()["state"],
        "queued"
    );
    let db = rusqlite::Connection::open(f.root.join(PATH)).unwrap();
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM trail", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}
