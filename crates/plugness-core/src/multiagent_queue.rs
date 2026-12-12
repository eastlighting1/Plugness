//! SQLite QueueStore: atomic leasing, stale-token rejection and durable dedup.
use super::{audit, handle, uuid};
use crate::{
    backend::{self, Adapter, Error, Result, string},
    sqlite_store::Store,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::time::Instant;

pub struct Queue {
    pub store: Store,
}
fn check_message(domain: &DomainId, m: &Value) -> std::result::Result<(), Error> {
    let o = m.as_object().ok_or(Error::new("invalid_argument"))?;
    if o.keys().any(|k| {
        !matches!(
            k.as_str(),
            "message_id" | "from" | "to" | "task_id" | "type" | "payload" | "chain"
        )
    }) {
        return Err(Error::new("invalid_argument"));
    }
    if !crate::session_store::id(string(m, "message_id")?) {
        return Err(Error::new("invalid_argument"));
    }
    for key in ["from", "to"] {
        handle(domain, string(m, key)?).map_err(|_| Error::new("invalid_argument"))?;
    }
    if !crate::session_store::id(string(m, "task_id")?) {
        return Err(Error::new("invalid_argument"));
    }
    let kind = string(m, "type")?;
    if ![
        "assign", "amend", "question", "progress", "submit", "cancel",
    ]
    .contains(&kind)
        || !m["payload"].is_object()
        || plugness_ir::canonical::to_vec(&m["payload"])
            .map_err(|_| Error::new("invalid_argument"))?
            .len()
            > 65536
    {
        return Err(Error::new("invalid_argument"));
    }
    if kind == "amend" && !matches!(m["payload"]["mode"].as_str(), Some("add" | "replace")) {
        return Err(Error::new("invalid_argument"));
    }
    let chain = m["chain"]
        .as_array()
        .ok_or(Error::new("invalid_argument"))?;
    if chain.len() > 16
        || chain
            .iter()
            .any(|v| v.as_str().is_none_or(|s| handle(domain, s).is_err()))
    {
        return Err(Error::new("invalid_argument"));
    }
    Ok(())
}
impl Adapter for Queue {
    fn interface(&self) -> &'static str {
        "QueueStore"
    }
    fn name(&self) -> &'static str {
        "sqlite"
    }
    fn operations(&self) -> &'static [&'static str] {
        &[
            "enqueue",
            "receive",
            "ack",
            "nack",
            "dead_letter",
            "dead_list",
            "length",
        ]
    }
    fn call(&mut self, domain: &DomainId, op: &str, p: &Value, deadline: Instant) -> Result {
        call_store(&mut self.store, domain, op, p, deadline)
    }
}
pub fn call_store(
    store: &mut Store,
    domain: &DomainId,
    op: &str,
    p: &Value,
    deadline: Instant,
) -> Result {
    store
        .check_domain(domain)
        .map_err(|_| Error::new("invalid_argument"))?;
    backend::checkpoint(deadline)?;
    store
        .connection
        .busy_timeout(deadline.saturating_duration_since(Instant::now()))?;
    let now = match p.get("now") {
        Some(v) => v.as_i64().ok_or(Error::new("invalid_argument"))?,
        None => std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Error::new("backend_unavailable"))?
            .as_millis()
            .try_into()
            .map_err(|_| Error::new("invalid_argument"))?,
    };
    if !crate::session_store::time(now) {
        return Err(Error::new("invalid_argument"));
    }
    let tx = store
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let d = domain.as_str();
    let result = match op {
        "enqueue" | "dead_letter" => {
            let max = p["max_length"].as_u64().unwrap_or(1000);
            if !(1..=1000000).contains(&max) {
                return Err(Error::new("invalid_argument"));
            }
            let m = &p["message"];
            let id = m["message_id"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or(uuid().map_err(|_| Error::new("backend_unavailable"))?);
            let dead = op == "dead_letter" || check_message(domain, m).is_err();
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM hub_queue WHERE domain=?1 AND message_id=?2)",
                params![d, id],
                |r| r.get(0),
            )?;
            let dead_exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM hub_dead WHERE domain=?1 AND message_id=?2)",
                params![d, id],
                |r| r.get(0),
            )?;
            if (exists && !dead) || dead_exists {
                tx.commit()?;
                return Ok(json!({"message_id":id,"accepted":!dead_exists,"duplicate":true}));
            }
            let count: u64 = if dead {
                tx.query_row("SELECT COUNT(*) FROM hub_dead WHERE domain=?1", [d], |r| {
                    r.get(0)
                })?
            } else {
                tx.query_row(
                    "SELECT COUNT(*) FROM hub_queue WHERE domain=?1 AND state!='acked'",
                    [d],
                    |r| r.get(0),
                )?
            };
            if count >= max {
                return Err(Error::new("queue_full"));
            }
            if dead {
                let reason = if op == "dead_letter" {
                    p["reason"].as_str().unwrap_or("no_route")
                } else {
                    "schema_violation"
                };
                tx.execute("INSERT INTO hub_dead(domain,message_id,raw,reason,dead_at) VALUES(?1,?2,?3,?4,?5)",params![d,id,m.to_string(),reason,now])?;
                tx.execute(
                    "DELETE FROM hub_queue WHERE domain=?1 AND message_id=?2",
                    params![d, id],
                )?;
                audit(
                    &tx,
                    domain,
                    now,
                    "message",
                    None,
                    0,
                    json!({"message_id":id,"reason":reason,"dead_letter":true}),
                )
                .map_err(|_| Error::new("backend_unavailable"))?;
                json!({"message_id":id,"accepted":false,"ok":true,"dead_letter":true,"reason":reason})
            } else {
                let seq: u64 = tx.query_row(
                    "SELECT COALESCE(MAX(seq),0)+1 FROM hub_queue WHERE domain=?1",
                    [d],
                    |r| r.get(0),
                )?;
                tx.execute("INSERT INTO hub_queue(domain,message_id,seq,from_handle,to_handle,task_id,type,payload,chain,enqueued,deliver_after,state) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10,'queued')",params![d,id,seq,string(m,"from")?,string(m,"to")?,string(m,"task_id")?,string(m,"type")?,m["payload"].to_string(),m["chain"].to_string(),now])?;
                audit(
                    &tx,
                    domain,
                    now,
                    "message",
                    Some(string(m, "task_id")?),
                    0,
                    json!({"message_id":id,"type":m["type"],"from":m["from"],"to":m["to"]}),
                )
                .map_err(|_| Error::new("backend_unavailable"))?;
                json!({"message_id":id,"accepted":true,"domain":d,"schema_version":1,"dead_letter":false})
            }
        }
        "receive" => {
            let to = string(p, "to")?;
            handle(domain, to).map_err(|_| Error::new("invalid_argument"))?;
            let lease = p["visibility_seconds"]
                .as_i64()
                .unwrap_or(60)
                .checked_mul(1000)
                .ok_or(Error::new("invalid_argument"))?;
            if lease <= 0 {
                return Err(Error::new("invalid_argument"));
            }
            let max = p["max"].as_u64().unwrap_or(1);
            if !(1..=1000).contains(&max) {
                return Err(Error::new("invalid_argument"));
            }
            let expires = now
                .checked_add(lease)
                .filter(|v| crate::session_store::time(*v))
                .ok_or(Error::new("invalid_argument"))?;
            let mut messages = Vec::new();
            for _ in 0..max {
                let row:Option<(String,String,String,String,String,String)>=tx.query_row("SELECT message_id,from_handle,task_id,type,payload,chain FROM hub_queue WHERE domain=?1 AND to_handle=?2 AND ((state='queued' AND deliver_after<=?3) OR (state='delivered' AND lease_expires<=?3)) ORDER BY seq LIMIT 1",params![d,to,now],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional()?;
                if let Some((id, from, task, kind, payload, chain)) = row {
                    let token = uuid().map_err(|_| Error::new("backend_unavailable"))?;
                    tx.execute("UPDATE hub_queue SET state='delivered',delivery_count=delivery_count+1,lease_token=?3,lease_expires=?4 WHERE domain=?1 AND message_id=?2",params![d,id,token,expires])?;
                    let count: u64 = tx.query_row(
                        "SELECT delivery_count FROM hub_queue WHERE domain=?1 AND message_id=?2",
                        params![d, id],
                        |r| r.get(0),
                    )?;
                    audit(&tx,domain,now,"message",Some(&task),0,json!({"message_id":id,"from":from,"to":to,"type":kind,"outcome":if count>1{"redelivery"}else{"delivery"}})).map_err(|_|Error::new("backend_unavailable"))?;
                    messages.push(json!({"message_id":id,"domain":d,"schema_version":1,"from":from,"to":to,"task_id":task,"type":kind,"payload":serde_json::from_str::<Value>(&payload).map_err(|_|Error::new("integrity_error"))?,"chain":serde_json::from_str::<Value>(&chain).map_err(|_|Error::new("integrity_error"))?,"lease_token":token,"lease_expires":expires}));
                } else {
                    break;
                }
            }
            json!({"messages":messages})
        }
        "ack" | "nack" => {
            let id = string(p, "message_id")?;
            let token = p["lease_token"].as_str();
            if let Some(token) = token {
                let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM hub_queue WHERE domain=?1 AND message_id=?2 AND lease_token=?3 AND (state='acked' OR lease_expires>?4))",params![d,id,token,now],|r|r.get(0))?;
                if !valid {
                    return Err(Error::new("conflict"));
                }
            }
            let delay = p["delay_seconds"]
                .as_i64()
                .unwrap_or(0)
                .checked_mul(1000)
                .filter(|v| *v >= 0)
                .ok_or(Error::new("invalid_argument"))?;
            let after = now
                .checked_add(delay)
                .ok_or(Error::new("invalid_argument"))?;
            let changed = if op == "ack" {
                tx.execute("UPDATE hub_queue SET state='acked',acked_at=COALESCE(acked_at,?3),lease_expires=NULL WHERE domain=?1 AND message_id=?2",params![d,id,now])?
            } else {
                tx.execute("UPDATE hub_queue SET state='queued',deliver_after=?3,lease_token=NULL,lease_expires=NULL,delivery_count=delivery_count+1 WHERE domain=?1 AND message_id=?2 AND state!='acked'",params![d,id,after])?
            };
            if changed != 1 {
                return Err(Error::new("not_found"));
            }
            audit(
                &tx,
                domain,
                now,
                "message",
                None,
                0,
                json!({"message_id":id,"outcome":op}),
            )
            .map_err(|_| Error::new("backend_unavailable"))?;
            json!({"ok":true})
        }
        "length" => {
            let count:u64=tx.query_row("SELECT COUNT(*) FROM hub_queue WHERE domain=?1 AND state!='acked' AND (?2 IS NULL OR to_handle=?2)",params![d,p["to"].as_str()],|r|r.get(0))?;
            json!({"length":count})
        }
        "dead_list" => {
            let limit = p["limit"].as_u64().unwrap_or(100);
            if !(1..=1000).contains(&limit) {
                return Err(Error::new("invalid_argument"));
            }
            let cursor = p["cursor"].as_str().unwrap_or("");
            let mut q=tx.prepare("SELECT message_id,raw,reason,dead_at FROM hub_dead WHERE domain=?1 AND message_id>?2 ORDER BY message_id LIMIT ?3")?;
            let messages=q.query_map(params![d,cursor,limit],|r|Ok(json!({"message_id":r.get::<_,String>(0)?,"raw":r.get::<_,String>(1)?,"reason":r.get::<_,String>(2)?,"dead_at":r.get::<_,i64>(3)?})))?.collect::<std::result::Result<Vec<_>,_>>()?;
            json!({"cursor":messages.last().map(|m|m["message_id"].clone()),"messages":messages})
        }
        _ => return Err(Error::new("unsupported")),
    };
    backend::checkpoint(deadline)?;
    tx.commit()?;
    Ok(result)
}

/// Executable default-adapter conformance, also used by `backend test queue`.
/// The caller supplies a scratch directory below its controlled workspace.
pub fn queue_conformance(root: &std::path::Path) -> Value {
    fn run(root: &std::path::Path) -> std::result::Result<Value, String> {
        let domain: DomainId = "conformance".parse().unwrap();
        let open = || Store::open(root, &domain, Default::default()).map_err(|e| format!("{e:?}"));
        let mut q = Queue { store: open()? };
        let mut passed = Vec::new();
        let call = |q: &mut Queue, op: &str, mut p: Value| {
            p["domain"] = json!("conformance");
            backend::dispatch(q, &format!("QueueStore.{op}"), &p).map_err(|e| format!("{e:?}"))
        };
        let message = |id: &str| json!({"message_id":id,"from":"main@conformance","to":"worker@conformance","task_id":"task","type":"assign","payload":{},"chain":[]});
        let check = |yes: bool, name: &str| if yes { Ok(()) } else { Err(name.to_owned()) };
        for id in ["first", "second"] {
            call(
                &mut q,
                "enqueue",
                json!({"message":message(id),"max_length":2,"now":0}),
            )?;
        }
        let first = call(
            &mut q,
            "receive",
            json!({"to":"worker@conformance","max":2,"visibility_seconds":1,"now":0}),
        )?;
        check(
            first["messages"][0]["message_id"] == "first"
                && first["messages"][1]["message_id"] == "second",
            "FIFO",
        )?;
        passed.push("BT-QUE-01");
        check(
            call(
                &mut q,
                "receive",
                json!({"to":"worker@conformance","now":999}),
            )?["messages"]
                == json!([]),
            "visibility",
        )?;
        check(
            call(
                &mut q,
                "receive",
                json!({"to":"worker@conformance","now":1000}),
            )?["messages"][0]["message_id"]
                == "first",
            "redelivery",
        )?;
        passed.push("BT-QUE-02");
        check(
            call(
                &mut q,
                "enqueue",
                json!({"message":message("first"),"max_length":2,"now":1001}),
            )?["duplicate"]
                == true,
            "duplicate",
        )?;
        passed.push("BT-QUE-04");
        check(
            call(
                &mut q,
                "enqueue",
                json!({"message":message("third"),"max_length":2,"now":1001}),
            )
            .is_err(),
            "capacity",
        )?;
        passed.push("BT-QUE-05");
        for id in ["first", "second"] {
            call(&mut q, "ack", json!({"message_id":id,"now":1002}))?;
        }
        call(&mut q, "ack", json!({"message_id":"first","now":1003}))?;
        check(call(&mut q, "length", json!({}))?["length"] == 0, "ack")?;
        passed.push("BT-QUE-03");
        call(
            &mut q,
            "dead_letter",
            json!({"message":message("bad"),"reason":"conformance","now":1004}),
        )?;
        check(
            call(&mut q, "dead_list", json!({}))?["messages"][0]["reason"] == "conformance",
            "dead_reason",
        )?;
        passed.push("BT-QUE-06");
        check(
            backend::dispatch(&mut q, "QueueStore.length", &json!({"domain":"other"})).is_err(),
            "domain",
        )?;
        passed.push("BT-QUE-07");
        call(
            &mut q,
            "enqueue",
            json!({"message":message("restart"),"now":1005}),
        )?;
        drop(q);
        let mut q = Queue { store: open()? };
        check(call(&mut q, "length", json!({}))?["length"] == 1, "restart")?;
        passed.push("BT-QUE-08");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let threads = (0..2)
            .map(|_| {
                let root = root.to_path_buf();
                let b = barrier.clone();
                std::thread::spawn(move || {
                    let domain = "conformance".parse().unwrap();
                    let mut q = Queue {
                        store: Store::open(&root, &domain, Default::default())
                            .map_err(|e| format!("{e:?}"))?,
                    };
                    b.wait();
                    backend::dispatch(
                        &mut q,
                        "QueueStore.receive",
                        &json!({"domain":"conformance","to":"worker@conformance","now":1006}),
                    )
                    .map_err(|e| format!("{e:?}"))
                })
            })
            .collect::<Vec<_>>();
        let mut seen = 0;
        for t in threads {
            seen += t.join().map_err(|_| "receiver panic".to_owned())??["messages"]
                .as_array()
                .ok_or("missing messages")?
                .len();
        }
        check(seen == 1, "concurrent_visibility")?;
        passed.push("BT-QUE-09");
        passed.sort();
        Ok(json!({"ok":true,"interface":"QueueStore","adapter":"sqlite","cases":passed}))
    }
    match run(root) {
        Ok(v) => v,
        Err(reason) => json!({"ok":false,"interface":"QueueStore","reason":reason}),
    }
}
