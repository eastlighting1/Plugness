//! Keeps the stores that a Project replaced up to date.
//!
//! The project database stays the transactional working copy: one SQLite
//! transaction covers a state change, its lease and its Trail record. Every
//! committed change is then given to the adapter in order and exactly once.
//! Two gates make the adapter binding instead of best effort: an allowed tool
//! call is released only after the Trail adapter has its record, and no task
//! is claimed while the Ledger or queue adapter is behind.
use crate::{
    backend::{Error, Result as Reply},
    external_backend::{self as external, configured},
    sqlite_store::Store,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock},
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, &'static str>;

/// Change capture for the Ledger and the queue. It is added to the database of
/// a project only when one of its Domains names an adapter for them.
const CAPTURE: &str = "
CREATE TABLE IF NOT EXISTS backend_links(domain TEXT NOT NULL,kind TEXT NOT NULL,extension TEXT NOT NULL,PRIMARY KEY(domain,kind));
CREATE TABLE IF NOT EXISTS backend_outbox(id INTEGER PRIMARY KEY AUTOINCREMENT,domain TEXT NOT NULL,kind TEXT NOT NULL,operation TEXT NOT NULL,body TEXT NOT NULL);
CREATE TRIGGER IF NOT EXISTS backend_task_insert AFTER INSERT ON tasks
WHEN EXISTS(SELECT 1 FROM backend_links WHERE domain=NEW.domain AND kind='ledger')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) VALUES(NEW.domain,'ledger','task.create',json_object('task_id',NEW.task_id,'parent_task_id',NEW.parent_task_id,'blueprint',NEW.blueprint,'contract_version',NEW.contract_version,'state',NEW.state,'reason',NEW.reason,'epoch',NEW.epoch,'lease_owner',NEW.lease_owner,'lease_expires',NEW.lease_expires,'attempt_count',NEW.attempt_count,'created',NEW.created,'updated',NEW.updated,'origin',NEW.origin,'not_before',NEW.not_before,'waiting_deadline',NEW.waiting_deadline));
END;
CREATE TRIGGER IF NOT EXISTS backend_task_update AFTER UPDATE ON tasks
WHEN EXISTS(SELECT 1 FROM backend_links WHERE domain=NEW.domain AND kind='ledger')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) SELECT NEW.domain,'ledger','contract.advance',json_object('task_id',NEW.task_id,'version',NEW.contract_version) WHERE NEW.contract_version>OLD.contract_version;
 INSERT INTO backend_outbox(domain,kind,operation,body) SELECT NEW.domain,'ledger','epoch.bump',json_object('task_id',NEW.task_id,'epoch',NEW.epoch) WHERE NEW.epoch>OLD.epoch;
 INSERT INTO backend_outbox(domain,kind,operation,body) SELECT NEW.domain,'ledger','task.transition',json_object('task_id',NEW.task_id,'from',OLD.state,'to',NEW.state,'reason',NEW.reason,'epoch',NEW.epoch,'now',NEW.updated,'lease_owner',NEW.lease_owner,'lease_expires',NEW.lease_expires) WHERE NEW.state IS NOT OLD.state;
 INSERT INTO backend_outbox(domain,kind,operation,body) SELECT NEW.domain,'ledger','lease.extend',json_object('task_id',NEW.task_id,'lease_owner',NEW.lease_owner,'lease_expires',NEW.lease_expires) WHERE NEW.state IS OLD.state AND NEW.lease_expires>OLD.lease_expires;
END;
CREATE TRIGGER IF NOT EXISTS backend_attempt_insert AFTER INSERT ON attempts
WHEN EXISTS(SELECT 1 FROM backend_links WHERE domain=NEW.domain AND kind='ledger')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) VALUES(NEW.domain,'ledger','attempt.create',json_object('attempt_id',NEW.attempt_id,'task_id',NEW.task_id,'contract_version',NEW.contract_version,'session_id',NEW.session_id,'host',NEW.host,'fingerprint',NEW.fingerprint,'started',NEW.started,'ended',NULL,'outcome',NULL,'artifact_keys',json(NEW.artifact_keys)));
 INSERT INTO backend_outbox(domain,kind,operation,body) SELECT NEW.domain,'ledger','attempt.update',json_object('attempt_id',NEW.attempt_id,'task_id',NEW.task_id,'ended',NEW.ended,'outcome',NEW.outcome,'artifact_keys',json(NEW.artifact_keys),'fingerprint',NEW.fingerprint) WHERE NEW.outcome IS NOT NULL;
END;
CREATE TRIGGER IF NOT EXISTS backend_attempt_update AFTER UPDATE ON attempts
WHEN (NEW.outcome IS NOT OLD.outcome OR NEW.artifact_keys IS NOT OLD.artifact_keys) AND EXISTS(SELECT 1 FROM backend_links WHERE domain=NEW.domain AND kind='ledger')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) VALUES(NEW.domain,'ledger','attempt.update',json_object('attempt_id',NEW.attempt_id,'task_id',NEW.task_id,'ended',NEW.ended,'outcome',NEW.outcome,'artifact_keys',json(NEW.artifact_keys),'fingerprint',NEW.fingerprint));
END;
CREATE TRIGGER IF NOT EXISTS backend_handle_insert AFTER INSERT ON handles
WHEN NEW.session_id IS NOT NULL AND EXISTS(SELECT 1 FROM backend_links WHERE domain=NEW.domain AND kind='ledger')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) VALUES(NEW.domain,'ledger','handle.cas',json_object('handle',NEW.handle,'expected',NULL,'new',NEW.session_id));
END;
CREATE TRIGGER IF NOT EXISTS backend_handle_update AFTER UPDATE ON handles
WHEN NEW.session_id IS NOT OLD.session_id AND EXISTS(SELECT 1 FROM backend_links WHERE domain=NEW.domain AND kind='ledger')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) VALUES(NEW.domain,'ledger','handle.cas',json_object('handle',NEW.handle,'expected',OLD.session_id,'new',NEW.session_id));
END;
CREATE TRIGGER IF NOT EXISTS backend_queue_insert AFTER INSERT ON hub_queue
WHEN EXISTS(SELECT 1 FROM backend_links WHERE domain=NEW.domain AND kind='queue')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) VALUES(NEW.domain,'queue','enqueue',json_object('now',NEW.enqueued,'message',json_object('message_id',NEW.message_id,'from',NEW.from_handle,'to',NEW.to_handle,'task_id',NEW.task_id,'type',NEW.type,'payload',json(NEW.payload),'chain',json(NEW.chain))));
END;
CREATE TRIGGER IF NOT EXISTS backend_queue_acked AFTER UPDATE ON hub_queue
WHEN NEW.state='acked' AND OLD.state<>'acked' AND EXISTS(SELECT 1 FROM backend_links WHERE domain=NEW.domain AND kind='queue')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) VALUES(NEW.domain,'queue','ack',json_object('message_id',NEW.message_id));
END;
CREATE TRIGGER IF NOT EXISTS backend_queue_delete AFTER DELETE ON hub_queue
WHEN OLD.state<>'acked' AND EXISTS(SELECT 1 FROM backend_links WHERE domain=OLD.domain AND kind='queue')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) VALUES(OLD.domain,'queue','ack',json_object('message_id',OLD.message_id));
END;
CREATE TRIGGER IF NOT EXISTS backend_queue_dead AFTER INSERT ON hub_dead
WHEN EXISTS(SELECT 1 FROM backend_links WHERE domain=NEW.domain AND kind='queue')
BEGIN
 INSERT INTO backend_outbox(domain,kind,operation,body) VALUES(NEW.domain,'queue','dead_letter',json_object('now',NEW.dead_at,'reason',NEW.reason,'message',json(NEW.raw)));
END;
";
const RELEASE: &str = "
DROP TRIGGER IF EXISTS backend_task_insert;DROP TRIGGER IF EXISTS backend_task_update;
DROP TRIGGER IF EXISTS backend_attempt_insert;DROP TRIGGER IF EXISTS backend_attempt_update;
DROP TRIGGER IF EXISTS backend_handle_insert;DROP TRIGGER IF EXISTS backend_handle_update;
DROP TRIGGER IF EXISTS backend_queue_insert;DROP TRIGGER IF EXISTS backend_queue_acked;
DROP TRIGGER IF EXISTS backend_queue_delete;DROP TRIGGER IF EXISTS backend_queue_dead;
DROP TABLE IF EXISTS backend_outbox;DROP TABLE IF EXISTS backend_links;
";
/// What a newly linked adapter has to learn about work that already exists.
const SEED: [(&str, &str); 3] = [
    (
        "ledger",
        "INSERT INTO backend_outbox(domain,kind,operation,body) SELECT domain,'ledger','task.create',json_object('task_id',task_id,'parent_task_id',parent_task_id,'blueprint',blueprint,'contract_version',contract_version,'state',state,'reason',reason,'epoch',epoch,'lease_owner',lease_owner,'lease_expires',lease_expires,'attempt_count',attempt_count,'created',created,'updated',updated,'origin',origin,'not_before',not_before,'waiting_deadline',waiting_deadline) FROM tasks WHERE domain=?1 ORDER BY created,parent_task_id IS NOT NULL,task_id",
    ),
    (
        "ledger",
        "INSERT INTO backend_outbox(domain,kind,operation,body) SELECT domain,'ledger','handle.cas',json_object('handle',handle,'expected',NULL,'new',session_id) FROM handles WHERE domain=?1 AND session_id IS NOT NULL",
    ),
    (
        "queue",
        "INSERT INTO backend_outbox(domain,kind,operation,body) SELECT domain,'queue','enqueue',json_object('now',enqueued,'message',json_object('message_id',message_id,'from',from_handle,'to',to_handle,'task_id',task_id,'type',type,'payload',json(payload),'chain',json(chain))) FROM hub_queue WHERE domain=?1 AND state<>'acked' ORDER BY seq",
    ),
];
fn captured(store: &Store) -> Result<bool> {
    store
        .connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='backend_links')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| "store_failed")
}
/// Make the database agree with the configuration of this Domain.
fn link(store: &mut Store, document: &Value, domain: &DomainId) -> Result<()> {
    let wanted: Vec<(&str, &str)> = ["ledger", "queue"]
        .into_iter()
        .filter_map(|kind| Some((kind, configured(document, kind)?)))
        .collect();
    if wanted.is_empty() && !captured(store)? {
        return Ok(());
    }
    let tx = store
        .connection
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| "store_failed")?;
    tx.execute_batch(CAPTURE).map_err(|_| "store_failed")?;
    for kind in ["ledger", "queue"] {
        let name = wanted.iter().find(|w| w.0 == kind).map(|w| w.1);
        let known: Option<String> = tx
            .query_row(
                "SELECT extension FROM backend_links WHERE domain=?1 AND kind=?2",
                params![domain.as_str(), kind],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| "store_failed")?;
        if known.as_deref() == name {
            continue;
        }
        for sql in [
            "DELETE FROM backend_outbox WHERE domain=?1 AND kind=?2",
            "DELETE FROM backend_links WHERE domain=?1 AND kind=?2",
        ] {
            tx.execute(sql, params![domain.as_str(), kind])
                .map_err(|_| "store_failed")?;
        }
        if let Some(name) = name {
            tx.execute(
                "INSERT INTO backend_links(domain,kind,extension) VALUES(?1,?2,?3)",
                params![domain.as_str(), kind, name],
            )
            .map_err(|_| "store_failed")?;
            for (_, sql) in SEED.iter().filter(|(of, _)| *of == kind) {
                tx.execute(sql, [domain.as_str()]).map_err(|_| "store_failed")?;
            }
        }
    }
    let linked: bool = tx
        .query_row("SELECT EXISTS(SELECT 1 FROM backend_links)", [], |r| r.get(0))
        .map_err(|_| "store_failed")?;
    if !linked {
        tx.execute_batch(RELEASE).map_err(|_| "store_failed")?;
    }
    tx.commit().map_err(|_| "store_failed")
}
/// One writer per Domain in this process. Another process is told apart by
/// the compare-and-set of each operation.
fn turn(root: &Path, domain: &DomainId, what: &str) -> Arc<Mutex<()>> {
    type Turns = Mutex<HashMap<(PathBuf, String, String), Arc<Mutex<()>>>>;
    static TURNS: OnceLock<Turns> = OnceLock::new();
    TURNS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry((root.to_owned(), domain.as_str().into(), what.into()))
        .or_default()
        .clone()
}
fn hold(turn: &Mutex<()>) -> MutexGuard<'_, ()> {
    turn.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
/// One sender per Domain and store over all processes, so that no change is
/// sent twice while its first delivery is still under way.
fn exclusive(root: &Path, domain: &DomainId, what: &str) -> Result<plugness_platform::PrivateLock> {
    let path = crate::private_state::directory(root, ".plugness/state/backend-locks")
        .map_err(|_| "backend_lock")?;
    let directory = plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(&path))
        .map_err(|_| "backend_lock")?;
    let name = format!("{what}-{}.lock", plugness_ir::canonical::sha256_hex(domain.as_str().as_bytes()));
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(lock) = directory.lock_file(&name) {
            return Ok(lock);
        }
        if Instant::now() >= end {
            return Err("backend_lock");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
/// Copies Trail records that the adapter does not have yet.
pub fn trail(
    root: &Path,
    document: &Value,
    store: &Store,
    domain: &DomainId,
    budget: Duration,
) -> Result<()> {
    if configured(document, "trail").is_none() {
        return Ok(());
    }
    let started = Instant::now();
    let turn = turn(root, domain, "trail");
    let _turn = hold(&turn);
    let call = |operation: &str, params: Value| {
        external::call(root, document, "trail", operation, domain, &params)
    };
    let mut conflicts = 0;
    'head: loop {
        let head = call("head", json!({})).map_err(|e| e.reason)?;
        let mut seq = head["seq"].as_u64().ok_or("integrity_error")?;
        let mut hash = head["hash"].as_str().ok_or("integrity_error")?.to_owned();
        let known: Option<String> = store
            .connection
            .query_row(
                "SELECT hash FROM trail WHERE domain=?1 AND seq=?2",
                params![domain.as_str(), seq],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| "store_failed")?;
        if seq > 0 && known.as_deref() != Some(hash.as_str()) {
            // The adapter holds another history. Nothing may be appended.
            return Err("trail_backend_diverged");
        }
        loop {
            let records = {
                let mut query = store
                    .connection
                    .prepare_cached(&format!(
                        "SELECT {} FROM trail WHERE domain=?1 AND seq>?2 ORDER BY seq LIMIT 200",
                        crate::trail_store::COLUMNS
                    ))
                    .map_err(|_| "store_failed")?;
                query
                    .query_map(params![domain.as_str(), seq], crate::trail_store::record)
                    .and_then(|rows| rows.collect::<rusqlite::Result<Vec<_>>>())
                    .map_err(|_| "store_failed")?
            };
            if records.is_empty() {
                return Ok(());
            }
            for record in records {
                if started.elapsed() >= budget {
                    return Err("timeout");
                }
                let target = (record["type"] == "redaction")
                    .then(|| record["payload"]["target_seq"].as_u64())
                    .flatten();
                let mut reply: Reply = Err(Error::new("unsupported"));
                if let Some(target) = target {
                    reply = call("redact", json!({"seq":target,"payload_digest":record["payload"]["deleted_digest"],"redaction_record":record}));
                }
                // A write-once store keeps the body and records the redaction.
                if reply.as_ref().is_err_and(|e| e.reason == "unsupported") {
                    reply = call("append", json!({"record":record,"expected_prev_hash":hash}));
                }
                match reply {
                    Ok(_) => (),
                    Err(e) if e.reason == "conflict" && conflicts < 5 => {
                        conflicts += 1;
                        continue 'head;
                    }
                    Err(e) => return Err(e.reason),
                }
                seq = record["seq"].as_u64().ok_or("integrity_error")?;
                hash = record["hash"].as_str().ok_or("integrity_error")?.to_owned();
            }
        }
    }
}
/// The shortest legal path between two task states. A change that the working
/// copy made in one step may need several in the adapter.
fn path(from: &str, to: &str) -> Option<Vec<&'static str>> {
    use crate::backend_ledger::PAIRS;
    let mut routes: Vec<Vec<&'static str>> = PAIRS
        .iter()
        .filter(|p| p.0 == from)
        .map(|p| vec![p.1])
        .collect();
    let mut index = 0;
    while index < routes.len() && index < 1000 {
        let route = routes[index].clone();
        let last = *route.last()?;
        if last == to {
            return Some(route);
        }
        for next in PAIRS.iter().filter(|p| p.0 == last) {
            if next.1 != from && !route.contains(&next.1) {
                let mut longer = route.clone();
                longer.push(next.1);
                routes.push(longer);
            }
        }
        index += 1;
    }
    None
}
/// The legal steps that lead from one state to another, for the suite.
pub(crate) fn steps(from: &str, to: &str) -> Vec<&'static str> {
    if from == to {
        return Vec::new();
    }
    path(from, to).unwrap_or_default()
}
fn seconds(expires: &Value, now: i64) -> i64 {
    expires
        .as_i64()
        .map_or(60, |at| (at - now + 999) / 1000)
        .max(1)
}
fn ledger_change(
    call: &dyn Fn(&str, Value) -> Reply,
    operation: &str,
    body: &Value,
) -> std::result::Result<(), Error> {
    let task = &body["task_id"];
    let moved = |from: &str, to: &str, now: i64| -> std::result::Result<(), Error> {
        if from == to {
            return Ok(());
        }
        let steps = path(from, to).ok_or(Error::new("invalid_transition"))?;
        let mut from = from.to_owned();
        for step in steps {
            let reply = if step == "claimed" {
                let owner = body["lease_owner"].as_str().unwrap_or("plugness");
                call("task.claim", json!({"task_id":task,"lease_owner":owner,"lease_seconds":seconds(&body["lease_expires"],now),"max_running":1_000_000,"now":now}))
            } else {
                call("task.transition", json!({"task_id":task,"from":from,"to":step,"reason":body["reason"],"actor":"plugness","expected_epoch":body["epoch"],"now":now}))
            };
            if let Err(error) = reply {
                // The answer to an earlier try may have been lost.
                let known = call("task.get", json!({"task_id":task}))?;
                if known["state"] != step {
                    return Err(error);
                }
            }
            from = step.to_owned();
        }
        Ok(())
    };
    match operation {
        "task.create" => {
            let state = body["state"].as_str().ok_or(Error::new("integrity_error"))?;
            let mut task = body.clone();
            for (key, value) in [
                ("state", json!("queued")),
                ("reason", Value::Null),
                ("lease_owner", Value::Null),
                ("lease_expires", Value::Null),
                ("waiting_deadline", Value::Null),
                ("attempt_count", json!(0)),
            ] {
                task[key] = value;
            }
            if let Err(error) = call("task.create", json!({"task":task})) {
                let known = call("task.get", json!({"task_id":body["task_id"]}))?;
                // A repeated delivery finds the task, maybe already moved on.
                if known["created"] != body["created"] {
                    return Err(error);
                }
                let at = known["state"].as_str().ok_or(Error::new("integrity_error"))?;
                return moved(at, state, body["updated"].as_i64().unwrap_or(0));
            }
            moved("queued", state, body["updated"].as_i64().unwrap_or(0))
        }
        "task.transition" => moved(
            body["from"].as_str().ok_or(Error::new("integrity_error"))?,
            body["to"].as_str().ok_or(Error::new("integrity_error"))?,
            body["now"].as_i64().unwrap_or(0),
        ),
        "lease.extend" => {
            let now = crate::ipc_runtime::unix_millis().unwrap_or(0);
            match call("lease.extend", json!({"task_id":task,"lease_owner":body["lease_owner"],"lease_seconds":seconds(&body["lease_expires"],now),"now":now})) {
                // A renewal that is already outdated changes nothing.
                Err(error) if error.reason != "conflict" => Err(error),
                _ => Ok(()),
            }
        }
        "contract.advance" | "epoch.bump" => {
            let (field, wanted) = if operation == "epoch.bump" {
                ("epoch", &body["epoch"])
            } else {
                ("contract_version", &body["version"])
            };
            let wanted = wanted.as_u64().ok_or(Error::new("integrity_error"))?;
            let known = call("task.get", json!({"task_id":task}))?;
            let mut at = known[field].as_u64().ok_or(Error::new("integrity_error"))?;
            while at < wanted {
                at = if operation == "epoch.bump" {
                    call("epoch.bump", json!({"root_task_id":task}))?["epoch"].as_u64()
                } else {
                    call("contract.advance", json!({"task_id":task,"expected_version":at,"brief_ref":format!("{}@v{}",task.as_str().unwrap_or(""),at+1)}))?
                        ["contract_version"]
                        .as_u64()
                }
                .ok_or(Error::new("integrity_error"))?;
            }
            Ok(())
        }
        "attempt.create" => call("attempt.create", json!({"attempt":body})).map(|_| ()),
        "attempt.update" => {
            let mut patch = json!({"artifact_keys":body["artifact_keys"],"fingerprint":body["fingerprint"]});
            if !body["outcome"].is_null() {
                patch["ended"] = body["ended"].clone();
                patch["outcome"] = body["outcome"].clone();
            }
            let Err(error) = call("attempt.update", json!({"attempt_id":body["attempt_id"],"patch":patch})) else {
                return Ok(());
            };
            let known = call("attempt.list", json!({"task_id":task}))?;
            let same = known["attempts"].as_array().is_some_and(|list| {
                list.iter()
                    .any(|a| a["attempt_id"] == body["attempt_id"] && a["outcome"] == body["outcome"])
            });
            if same { Ok(()) } else { Err(error) }
        }
        "handle.cas" => {
            let now = crate::ipc_runtime::unix_millis().unwrap_or(0);
            let Err(error) = call("handle.cas", json!({"handle":body["handle"],"expected":body["expected"],"new":body["new"],"now":now})) else {
                return Ok(());
            };
            let known = call("handle.get", json!({"handle":body["handle"]}))?;
            let known = known.get("session_id").unwrap_or(&known);
            if *known == body["new"] { Ok(()) } else { Err(error) }
        }
        _ => Err(Error::new("unsupported")),
    }
}
fn queue_change(
    call: &dyn Fn(&str, Value) -> Reply,
    operation: &str,
    body: &Value,
) -> std::result::Result<(), Error> {
    let mut params = body.clone();
    if operation == "enqueue" {
        // The working copy already enforced the configured length.
        params["max_length"] = json!(1_000_000);
    }
    match call(operation, params) {
        Err(error) if operation == "ack" && error.reason == "not_found" => Ok(()),
        reply => reply.map(|_| ()),
    }
}
fn waiting(store: &Store, domain: &DomainId, kind: &str) -> Result<bool> {
    store
        .connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM backend_outbox WHERE domain=?1 AND kind=?2)",
            params![domain.as_str(), kind],
            |r| r.get(0),
        )
        .map_err(|_| "store_failed")
}
fn outbox(
    root: &Path,
    document: &Value,
    store: &Store,
    domain: &DomainId,
    kind: &str,
) -> Result<()> {
    if configured(document, kind).is_none() || !captured(store)? || !waiting(store, domain, kind)? {
        return Ok(());
    }
    let turn = turn(root, domain, kind);
    let _turn = hold(&turn);
    let _lock = exclusive(root, domain, kind)?;
    let call = |operation: &str, params: Value| {
        external::call(root, document, kind, operation, domain, &params)
    };
    loop {
        let rows: Vec<(i64, String, String)> = {
            let mut query = store
                .connection
                .prepare_cached("SELECT id,operation,body FROM backend_outbox WHERE domain=?1 AND kind=?2 ORDER BY id LIMIT 200")
                .map_err(|_| "store_failed")?;
            query
                .query_map(params![domain.as_str(), kind], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .and_then(|rows| rows.collect())
                .map_err(|_| "store_failed")?
        };
        if rows.is_empty() {
            return Ok(());
        }
        for (id, operation, body) in rows {
            let body: Value = serde_json::from_str(&body).map_err(|_| "integrity_error")?;
            let result = if kind == "ledger" {
                ledger_change(&call, &operation, &body)
            } else {
                queue_change(&call, &operation, &body)
            };
            result.map_err(|error| error.reason)?;
            store
                .connection
                .execute("DELETE FROM backend_outbox WHERE id=?1", [id])
                .map_err(|_| "store_failed")?;
        }
    }
}
fn bookmark(store: &Store, domain: &DomainId, key: &str) -> Result<i64> {
    Ok(store
        .connection
        .query_row(
            "SELECT value FROM watch_bookkeeping WHERE domain=?1 AND key=?2",
            params![domain.as_str(), key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| "store_failed")?
        .unwrap_or(0))
}
fn remember(store: &Store, domain: &DomainId, key: &str, value: i64) -> Result<()> {
    store
        .connection
        .execute(
            "INSERT INTO watch_bookkeeping(domain,key,value) VALUES(?1,?2,?3) ON CONFLICT(domain,key) DO UPDATE SET value=excluded.value",
            params![domain.as_str(), key, value],
        )
        .map(|_| ())
        .map_err(|_| "store_failed")
}
/// The place in the working copy up to which an adapter was served. Another
/// adapter starts from the beginning.
fn place(document: &Value, kind: &str) -> Option<String> {
    Some(format!("backend:{kind}:{}", configured(document, kind)?))
}
fn metrics(root: &Path, document: &Value, store: &Store, domain: &DomainId) -> Result<()> {
    let Some(key) = place(document, "metrics") else {
        return Ok(());
    };
    let turn = turn(root, domain, "metrics");
    let _turn = hold(&turn);
    let _lock = exclusive(root, domain, "metrics")?;
    let mut last = bookmark(store, domain, &key)?;
    loop {
        let points: Vec<(i64, Value)> = {
            let mut query = store
                .connection
                .prepare_cached("SELECT metric_id,name,unit,value,labels,observed FROM metrics_buffer WHERE domain=?1 AND metric_id>?2 ORDER BY metric_id LIMIT 500")
                .map_err(|_| "store_failed")?;
            query
                .query_map(params![domain.as_str(), last], |r| {
                    let labels: String = r.get(4)?;
                    let mut labels: Value = serde_json::from_str(&labels).unwrap_or(json!({}));
                    let estimated = labels.as_object_mut().and_then(|l| l.remove("estimated"));
                    let mut point = json!({"name":r.get::<_,String>(1)?,"unit":r.get::<_,String>(2)?,"value":r.get::<_,i64>(3)?,"labels":labels,"time":r.get::<_,i64>(5)?});
                    if let Some(estimated) = estimated {
                        point["estimated"] = estimated;
                    }
                    Ok((r.get(0)?, point))
                })
                .and_then(|rows| rows.collect())
                .map_err(|_| "store_failed")?
        };
        let Some((end, _)) = points.last() else {
            return Ok(());
        };
        last = *end;
        let points: Vec<_> = points.into_iter().map(|(_, point)| point).collect();
        let now = crate::ipc_runtime::unix_millis().unwrap_or(0);
        external::call(root, document, "metrics", "emit", domain, &json!({"points":points,"now":now}))
            .map_err(|e| e.reason)?;
        remember(store, domain, &key, last)?;
    }
}
/// Replays the Live history of the working copy into the adapter.
pub fn live(root: &Path, document: &Value, store: &Store, domain: &DomainId) -> Result<()> {
    use crate::backend::Adapter;
    let Some(key) = place(document, "live") else {
        return Ok(());
    };
    let turn = turn(root, domain, "live");
    let _turn = hold(&turn);
    let _lock = exclusive(root, domain, "live")?;
    let call = |operation: &str, params: Value| {
        external::call(root, document, "live", operation, domain, &params).map_err(|e| e.reason)
    };
    let done = bookmark(store, domain, &key)?;
    let mut files = crate::backend_live::Files::open(root).map_err(|e| e.reason)?;
    let mut entries = Vec::new();
    loop {
        let from = entries
            .last()
            .and_then(|e: &Value| e["rev"].as_i64())
            .unwrap_or(0)
            + 1;
        let page = files
            .call(
                domain,
                "history_read",
                &json!({"from_revision":from,"limit":1000}),
                Instant::now() + Duration::from_secs(2),
            )
            .map_err(|e| e.reason)?;
        let page = page["entries"].as_array().ok_or("integrity_error")?;
        entries.extend(page.iter().cloned());
        if page.len() < 1000 {
            break;
        }
    }
    let mut scopes: HashMap<String, (i64, serde_json::Map<String, Value>)> = HashMap::new();
    for entry in entries {
        let revision = entry["rev"].as_i64().ok_or("integrity_error")?;
        let (scope, id) = match entry["scope"]["session"].as_str() {
            Some(session) => ("session", session.to_owned()),
            None => ("domain", domain.as_str().to_owned()),
        };
        let held = scopes.entry(format!("{scope}/{id}")).or_default();
        let expected = held.0;
        for (key, change) in entry["keys"].as_object().ok_or("integrity_error")? {
            if change["after"].is_null() {
                held.1.remove(key);
            } else {
                held.1.insert(key.clone(), change["after"].clone());
            }
        }
        held.0 = revision;
        if revision <= done {
            continue;
        }
        let params = json!({"scope":scope,"id":id,"expected_revision":expected,"values":held.1,"history_entry":entry});
        match call("write", params) {
            Ok(_) => (),
            Err("conflict") => {
                let known = call("read", json!({"scope":scope,"id":id}))?;
                if known["revision"].as_i64() != Some(revision) || known["values"] != json!(held.1) {
                    return Err("live_backend_diverged");
                }
            }
            Err(reason) => return Err(reason),
        }
        remember(store, domain, &key, revision)?;
    }
    Ok(())
}
/// Every replaced store of this Domain, with the first failure of each.
pub fn round(
    root: &Path,
    document: &Value,
    store: &Store,
    domain: &DomainId,
) -> Vec<(&'static str, &'static str)> {
    let mut failures = Vec::new();
    for (kind, result) in [
        ("trail", trail(root, document, store, domain, Duration::from_secs(20))),
        ("ledger", outbox(root, document, store, domain, "ledger")),
        ("queue", outbox(root, document, store, domain, "queue")),
        ("live", live(root, document, store, domain)),
        ("metrics", metrics(root, document, store, domain)),
    ] {
        if let Err(reason) = result {
            failures.push((kind, reason));
        }
    }
    failures
}
/// Before a session or daemon begins: every adapter passed its suite for its
/// current code, answers, and has all earlier changes.
pub fn prepare(root: &Path, document: &Value, store: &mut Store, domain: &DomainId) -> std::result::Result<(), String> {
    external::ready(root, document)?;
    link(store, document, domain).map_err(|reason| format!("backend link: {reason}"))?;
    for (kind, reason) in round(root, document, store, domain) {
        // Metrics never decide whether work may start.
        if kind != "metrics" {
            return Err(format!("backend {kind}: {reason}"));
        }
    }
    for (kind, operation, params) in [
        ("secret", "list", json!({})),
        ("index", "versions", json!({})),
        ("cache", "stats", json!({})),
        ("artifact", "list", json!({"prefix":format!("{}/",domain.as_str()),"limit":1})),
    ] {
        let Some(name) = configured(document, kind) else {
            continue;
        };
        if kind == "cache" && crate::callback_registry::backend_admitted(root, name) {
            continue;
        }
        external::call(root, document, kind, operation, domain, &params)
            .map_err(|error| format!("backend {kind}: {}", error.reason))?;
    }
    Ok(())
}
/// Whether a queued task may be claimed now. Changes are sent first.
pub fn dispatchable(root: &Path, store: &Store, domain: &DomainId) -> bool {
    let Some(document) = external::active(root) else {
        return true;
    };
    ["ledger", "queue"]
        .into_iter()
        .all(|kind| outbox(root, &document, store, domain, kind).is_ok())
}
/// LiveStore must answer before a Live change is published locally.
pub fn live_ready(root: &Path, store: &Store, domain: &DomainId) -> Result<()> {
    let Some(document) = external::active(root) else {
        return Ok(());
    };
    if configured(&document, "live").is_none() {
        return Ok(());
    }
    live(root, &document, store, domain)?;
    external::call(root, &document, "live", "read", domain, &json!({"scope":"domain","id":domain.as_str()}))
        .map(|_| ())
        .map_err(|e| e.reason)
}
/// Forward a Live change at once. A failure is repeated by the companion.
pub fn live_changed(root: &Path, store: &Store, domain: &DomainId) {
    if let Some(document) = external::active(root) {
        let _ = live(root, &document, store, domain);
    }
}
/// Runs until `stop`, next to one session.
pub fn accompany(root: &Path, domain: &DomainId, stop: &std::sync::atomic::AtomicBool) {
    let Ok(mut store) = Store::open(root, domain, Default::default()) else {
        return;
    };
    let mut companion = Companion::new(root, domain);
    loop {
        let last = stop.load(std::sync::atomic::Ordering::Acquire);
        if let Ok(now) = crate::ipc_runtime::unix_millis() {
            companion.tick(&mut store, now);
            let _ = crate::watch_runtime::approvals(root, &mut store, domain, now, true);
        }
        // The last round carries the end of the session.
        if last {
            return;
        }
        for _ in 0..5 {
            if stop.load(std::sync::atomic::Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
/// Background delivery for one run or daemon. It also reports, once per
/// change, that an adapter stopped or started to answer.
pub struct Companion {
    root: PathBuf,
    domain: DomainId,
    failing: Vec<(&'static str, &'static str)>,
}
impl Companion {
    pub fn new(root: &Path, domain: &DomainId) -> Self {
        Self {
            root: root.to_owned(),
            domain: domain.clone(),
            failing: Vec::new(),
        }
    }
    pub fn tick(&mut self, store: &mut Store, now: i64) {
        let Some(document) = external::active(&self.root) else {
            return;
        };
        let failures = round(&self.root, &document, store, &self.domain);
        for (kind, reason) in &failures {
            if !self.failing.iter().any(|known| known.0 == *kind) {
                eprintln!("Plugness backend {kind} is not available: {reason}");
                self.record(store, now, kind, "unavailable", Some(reason));
            }
        }
        for (kind, _) in std::mem::take(&mut self.failing) {
            if !failures.iter().any(|failure| failure.0 == kind) {
                eprintln!("Plugness backend {kind} is available again");
                self.record(store, now, kind, "available", None);
            }
        }
        self.failing = failures;
    }
    fn record(&self, store: &mut Store, now: i64, kind: &str, state: &str, reason: Option<&str>) {
        let _ = store.append_masked_event(
            &self.domain,
            &plugness_ir::trail_record::Event {
                kind: "host_event".into(),
                time: now,
                session: None,
                task: None,
                attempt: None,
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"event":"backend_state","backend":kind,"state":state,"reason":reason}),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[test]
    fn a_direct_change_follows_only_legal_steps() {
        assert_eq!(path("queued", "running").unwrap(), ["claimed", "running"]);
        assert_eq!(path("checking", "done").unwrap(), ["done"]);
        assert!(path("done", "queued").is_none());
    }
    /// The built-in Ledger stands in for an adapter: it has the same contract.
    #[test]
    fn captured_changes_rebuild_the_ledger_in_another_store() {
        let base = std::env::temp_dir().join(format!("plugness-outbox-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let domain: DomainId = "default".parse().unwrap();
        let open = |name: &str| {
            let root = base.join(name);
            std::fs::create_dir_all(&root).unwrap();
            Store::open(&root, &domain, Default::default()).unwrap()
        };
        let mut store = open("work");
        let document = json!({"resources":[{"kind":"Project","name":"p","spec":{"backends":{"ledger":{"extension":"pg"}}}}]});
        let run = |store: &Store, sql: &str| store.connection.execute_batch(sql).unwrap();
        run(&store, "INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','old','main','running',1,1,'host')");
        link(&mut store, &document, &domain).unwrap();
        run(&store, "INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','t','worker','queued',2,2,'plugness');
            UPDATE tasks SET state='claimed',lease_owner='w',lease_expires=60002,updated=3 WHERE task_id='t';
            INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('default','a','t',1,'s','codex','sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff',3);
            UPDATE tasks SET state='running',updated=4 WHERE task_id='t';
            UPDATE tasks SET epoch=2,contract_version=3,updated=5 WHERE task_id='t';
            INSERT INTO handles(domain,handle,session_id,task_id,version,updated) VALUES('default','worker@default','s','t',1,5);
            UPDATE tasks SET state='checking',lease_owner=NULL,lease_expires=NULL,updated=6 WHERE task_id='t';
            UPDATE attempts SET ended=7,outcome='submitted',artifact_keys='[\"default/t/a.txt\"]' WHERE attempt_id='a';
            UPDATE tasks SET state='done',updated=8 WHERE task_id='t'");
        let target = RefCell::new(crate::backend_ledger::Ledger { store: open("target") });
        let call = |operation: &str, mut params: Value| {
            params["domain"] = json!("default");
            crate::backend::dispatch(&mut *target.borrow_mut(), &format!("LedgerStore.{operation}"), &params)
        };
        let rows: Vec<(String, String)> = store
            .connection
            .prepare("SELECT operation,body FROM backend_outbox ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for (operation, body) in &rows {
            let body: Value = serde_json::from_str(body).unwrap();
            ledger_change(&call, operation, &body).unwrap_or_else(|e| panic!("{operation} {body}: {e:?}"));
        }
        // Delivered twice: the last message may be repeated after a crash.
        let (operation, body) = rows.last().unwrap();
        ledger_change(&call, operation, &serde_json::from_str(body).unwrap()).unwrap();
        let task = call("task.get", json!({"task_id":"t"})).unwrap();
        assert_eq!((&task["state"], &task["epoch"], &task["contract_version"]), (&json!("done"), &json!(2), &json!(3)));
        assert_eq!(call("task.get", json!({"task_id":"old"})).unwrap()["state"], "running");
        let attempts = call("attempt.list", json!({"task_id":"t"})).unwrap();
        assert_eq!(attempts["attempts"][0]["outcome"], "submitted");
        link(&mut store, &json!({"resources":[]}), &domain).unwrap();
        assert!(!captured(&store).unwrap());
        drop(store);
        drop(target);
        let _ = std::fs::remove_dir_all(&base);
    }
}
