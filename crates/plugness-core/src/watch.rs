//! Durable metric samples and fixed-window alarm transitions. Never a decision gate.
use crate::{
    backend::{self, Adapter, Error},
    sqlite_store::Store,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Instant};
pub const CATALOG: [(&str, &str, &str); 16] = [
    ("plugness.decision.count", "{decision}", "counter"),
    ("plugness.decision.latency", "us", "histogram"),
    ("plugness.turn.latency", "ms", "histogram"),
    ("plugness.session.duration", "s", "histogram"),
    ("plugness.tokens", "{token}", "counter"),
    ("plugness.cost", "micro_usd", "counter"),
    ("plugness.task.count", "{task}", "counter"),
    ("plugness.task.success_ratio", "permille", "gauge"),
    ("plugness.approval.count", "{request}", "counter"),
    ("plugness.approval.wait", "ms", "histogram"),
    ("plugness.budget.used_ratio", "permille", "gauge"),
    ("plugness.usage_unknown.count", "{turn}", "counter"),
    ("plugness.trail.write_failure.count", "{failure}", "counter"),
    ("plugness.egress.request.count", "{request}", "counter"),
    ("plugness.queue.length", "{task}", "gauge"),
    ("plugness.sessions.active", "{session}", "gauge"),
];
pub fn catalog() -> Value {
    json!({"metrics_catalog":1,"metrics":CATALOG.iter().map(|(n,u,k)|json!({"name":n,"unit":u,"kind":k})).collect::<Vec<_>>()})
}
static OBSERVATIONS: std::sync::Mutex<Vec<Value>> = std::sync::Mutex::new(Vec::new());
static DROPPED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Bounded, try-lock only: telemetry must never block a decision or hold its DB writer.
#[allow(clippy::too_many_arguments)]
pub fn observe(
    root: &std::path::Path,
    name: &str,
    value: i64,
    domain: &DomainId,
    blueprint: &str,
    session: &str,
    now: i64,
    labels: &[(&str, &str)],
) {
    if !CATALOG.iter().any(|(n, _, _)| *n == name) {
        return;
    }
    let mut p = point(name, value, domain, blueprint, session, now);
    p["_root"] = json!(root.to_string_lossy());
    for (k, v) in labels {
        p["labels"][*k] = json!(v);
    }
    if let Ok(mut queue) = OBSERVATIONS.try_lock() {
        if queue.len() < 4096 {
            queue.push(p);
            return;
        }
    }
    DROPPED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}
pub fn observe_decision_latency(
    root: &std::path::Path,
    domain: &DomainId,
    blueprint: &str,
    session: &str,
    elapsed_us: i64,
    clock: i64,
) {
    observe(
        root,
        "plugness.decision.latency",
        elapsed_us,
        domain,
        blueprint,
        session,
        clock,
        &[],
    );
}
type Result<T> = std::result::Result<T, &'static str>;
pub fn emit(store: &mut Store, d: &DomainId, points: &[Value], now: i64) -> Result<usize> {
    store.check_domain(d).map_err(|_| "domain_mismatch")?;
    for p in points {
        if !CATALOG
            .iter()
            .any(|(n, u, _)| p["name"] == *n && p["unit"] == *u)
            || p["value"].as_i64().is_none()
            || p["labels"]["domain"] != d.as_str()
            || !p["labels"]["blueprint"].is_string()
            || (!matches!(
                p["name"].as_str(),
                Some("plugness.queue.length" | "plugness.sessions.active")
            ) && !p["labels"]["session"].is_string())
        {
            let _=store.connection.execute("INSERT INTO watch_bookkeeping(domain,key,value) VALUES(?1,'dropped',1) ON CONFLICT(domain,key) DO UPDATE SET value=value+1",[d.as_str()]);
            return Err("invalid_argument");
        }
    }
    let tx = store
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| "store_failed")?;
    emit_in(&tx, d, points, now)?;
    tx.commit().map_err(|_| "store_failed")?;
    Ok(points.len())
}
fn emit_in(tx: &rusqlite::Transaction<'_>, d: &DomainId, points: &[Value], now: i64) -> Result<()> {
    tx.execute("DELETE FROM metrics_buffer WHERE domain=?1 AND (observed<?2 OR (exported=1 AND observed<?3))",params![d.as_str(),now.saturating_sub(86400000),now.saturating_sub(3600000)]).map_err(|_|"store_failed")?;
    let mut next:i64=tx.query_row("SELECT MAX(COALESCE(MAX(metric_id),0),COALESCE((SELECT value FROM watch_bookkeeping WHERE domain=?1 AND key='metric_sequence'),0))+1 FROM metrics_buffer WHERE domain=?1",[d.as_str()],|r|r.get(0)).map_err(|_|"store_failed")?;
    for p in points {
        let mut labels = p["labels"].clone();
        if p["estimated"] == true {
            labels["estimated"] = json!(true);
        }
        let labels = String::from_utf8(
            plugness_ir::canonical::to_vec(&labels).map_err(|_| "invalid_argument")?,
        )
        .unwrap();
        tx.execute("INSERT INTO metrics_buffer(domain,metric_id,name,unit,value,labels,observed,exported) VALUES(?1,?2,?3,?4,?5,?6,?7,0)",params![d.as_str(),next,p["name"].as_str(),p["unit"].as_str(),p["value"].as_i64(),labels,p["time"].as_i64().unwrap_or(now)]).map_err(|_|"store_failed")?;
        next += 1;
    }
    tx.execute("INSERT INTO watch_bookkeeping(domain,key,value) VALUES(?1,'metric_sequence',?2) ON CONFLICT(domain,key) DO UPDATE SET value=excluded.value",params![d.as_str(),next-1]).map_err(|_|"store_failed")?;
    let count: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM metrics_buffer WHERE domain=?1",
            [d.as_str()],
            |r| r.get(0),
        )
        .map_err(|_| "store_failed")?;
    if count > 100000 {
        tx.execute("DELETE FROM metrics_buffer WHERE domain=?1 AND metric_id IN (SELECT metric_id FROM metrics_buffer WHERE domain=?1 ORDER BY exported,observed,metric_id LIMIT ?2)",params![d.as_str(),count-100000]).map_err(|_|"store_failed")?;
        tx.execute("INSERT INTO watch_bookkeeping(domain,key,value) VALUES(?1,'dropped',?2) ON CONFLICT(domain,key) DO UPDATE SET value=value+excluded.value",params![d.as_str(),count-100000]).map_err(|_|"store_failed")?;
    }
    Ok(())
}
fn observed(
    store: &mut Store,
    d: &DomainId,
    points: &[Value],
    key: &str,
    value: i64,
    now: i64,
) -> Result<()> {
    let tx = store
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| "store_failed")?;
    let old: Option<i64> = tx
        .query_row(
            "SELECT value FROM watch_bookkeeping WHERE domain=?1 AND key=?2",
            params![d.as_str(), key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| "store_failed")?;
    if old.is_some_and(|v| v >= value) {
        return Ok(());
    }
    emit_in(&tx, d, points, now)?;
    tx.execute("INSERT INTO watch_bookkeeping(domain,key,value) VALUES(?1,?2,?3) ON CONFLICT(domain,key) DO UPDATE SET value=excluded.value",params![d.as_str(),key,value]).map_err(|_|"store_failed")?;
    tx.commit().map_err(|_| "store_failed")
}
pub fn recent(store: &Store, d: &DomainId, from: i64, filter: &Value) -> Result<Vec<Value>> {
    store.check_domain(d).map_err(|_| "domain_mismatch")?;
    let mut stmt=store.connection.prepare("SELECT name,unit,value,labels,observed FROM metrics_buffer WHERE domain=?1 AND observed>=?2 ORDER BY observed,metric_id").map_err(|_|"reader_failure")?;
    let rows = stmt
        .query_map(params![d.as_str(), from], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })
        .map_err(|_| "reader_failure")?;
    let mut out = vec![];
    for row in rows {
        let (n, u, v, l, t) = row.map_err(|_| "reader_failure")?;
        let mut labels: Value = serde_json::from_str(&l).map_err(|_| "reader_failure")?;
        if filter["name"].as_str().is_some_and(|s| s != n)
            || filter["names"]
                .as_array()
                .is_some_and(|a| !a.contains(&json!(n)))
            || ["blueprint", "session"]
                .iter()
                .any(|k| filter[*k].as_str().is_some_and(|s| labels[*k] != s))
        {
            continue;
        }
        let estimated = labels.as_object_mut().and_then(|l| l.remove("estimated"));
        let mut p = json!({"name":n,"unit":u,"value":v,"labels":labels,"time":t});
        if estimated == Some(json!(true)) {
            p["estimated"] = json!(true);
        }
        out.push(p);
    }
    Ok(out)
}
fn point(name: &str, value: i64, d: &DomainId, bp: &str, session: &str, time: i64) -> Value {
    let unit = CATALOG.iter().find(|(n, _, _)| *n == name).unwrap().1;
    json!({"name":name,"unit":unit,"value":value,"labels":{"domain":d.as_str(),"blueprint":bp,"session":session},"time":time})
}
/// Read committed records once per stable record key; never count a poll twice.
pub fn collect(root: &std::path::Path, store: &mut Store, d: &DomainId, now: i64) -> Result<()> {
    let root_key = root
        .canonicalize()
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .into_owned();
    let points = if let Ok(mut queue) = OBSERVATIONS.try_lock() {
        let mut points = vec![];
        let mut i = 0;
        while i < queue.len() {
            if queue[i]["labels"]["domain"] == d.as_str() && queue[i]["_root"] == root_key {
                points.push(queue.remove(i));
            } else {
                i += 1;
            }
        }
        points
    } else {
        vec![]
    };
    if !points.is_empty() {
        let _ = emit(store, d, &points, now);
    }
    let last: i64 = store
        .connection
        .query_row(
            "SELECT value FROM watch_bookkeeping WHERE domain=?1 AND key='trail_seq'",
            [d.as_str()],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| "reader_failure")?
        .unwrap_or(0);
    let records = store
        .query_trail(
            d,
            &crate::trail_store::Query {
                from_seq: (last + 1) as u64,
                limit: 1000,
                ..Default::default()
            },
        )
        .map_err(|_| "reader_failure")?
        .records;
    let mut high = last;
    let mut points = vec![];
    for r in records {
        high = high.max(r["seq"].as_i64().unwrap_or(last));
        let session = r["session"].as_str().unwrap_or("");
        let bp:String=store.connection.query_row("SELECT t.blueprint FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.session_id=?2",params![d.as_str(),session],|r|r.get(0)).optional().map_err(|_|"reader_failure")?.unwrap_or_default();
        let time = r["time"].as_i64().unwrap_or(now);
        let (name, extra) = match r["type"].as_str() {
            Some("decision") => (
                "plugness.decision.count",
                Some(("decision", r["payload"]["decision"].clone())),
            ),
            Some("egress") => (
                "plugness.egress.request.count",
                Some(("decision", r["payload"]["decision"].clone())),
            ),
            _ => continue,
        };
        let mut p = point(name, 1, d, &bp, session, time);
        if let Some((k, v)) = extra {
            p["labels"][k] = v;
        }
        points.push(p);
    }
    observed(store, d, &points, "trail_seq", high, now)?;
    // Usage rows are emitted once after the turn ends; all values are actual ledger observations.
    type UsageRow = (
        String,
        i64,
        String,
        String,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    );
    let usages: Vec<UsageRow> = {
        let mut s=store.connection.prepare("SELECT u.attempt_id,u.turn_no,u.session_id,t.blueprint,COALESCE(u.tokens_input,0),COALESCE(u.tokens_output,0),COALESCE(u.tokens_cache_read,0),COALESCE(u.tokens_cache_write,0),COALESCE(u.cost_micro_usd,0),u.estimated,u.started,u.ended FROM usage u JOIN tasks t ON t.domain=u.domain AND t.task_id=u.task_id WHERE u.domain=?1 AND u.ended IS NOT NULL AND NOT EXISTS(SELECT 1 FROM watch_bookkeeping w WHERE w.domain=u.domain AND w.key='usage:'||u.attempt_id||':'||u.turn_no)").map_err(|_|"reader_failure")?;
        let rows = s
            .query_map([d.as_str()], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                ))
            })
            .map_err(|_| "reader_failure")?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(|_| "reader_failure")?
    };
    for (a, n, session, bp, input, output, read, write, cost, estimated, start, end) in usages {
        let mut ps = vec![];
        for (kind, value) in [
            ("input", input),
            ("output", output),
            ("cache_read", read),
            ("cache_write", write),
        ] {
            let mut p = point("plugness.tokens", value, d, &bp, &session, end);
            p["labels"]["kind"] = json!(kind);
            if estimated == 1 {
                p["estimated"] = json!(true);
            }
            ps.push(p);
        }
        let mut p = point("plugness.cost", cost, d, &bp, &session, end);
        if estimated == 1 {
            p["estimated"] = json!(true);
            ps.push(point(
                "plugness.usage_unknown.count",
                1,
                d,
                &bp,
                &session,
                end,
            ));
        }
        ps.push(p);
        ps.push(point(
            "plugness.turn.latency",
            end.saturating_sub(start),
            d,
            &bp,
            &session,
            end,
        ));
        observed(store, d, &ps, &format!("usage:{a}:{n}"), 1, now)?;
    }
    let completed: Vec<(String, String, String, i64, String)> = {
        let mut s=store.connection.prepare("SELECT t.task_id,t.blueprint,t.state,t.updated,COALESCE((SELECT session_id FROM attempts a WHERE a.domain=t.domain AND a.task_id=t.task_id ORDER BY started DESC LIMIT 1),'') FROM tasks t WHERE t.domain=?1 AND t.state IN ('done','failed','cancelled') AND NOT EXISTS(SELECT 1 FROM watch_bookkeeping w WHERE w.domain=t.domain AND w.key='task:'||t.task_id)").map_err(|_|"reader_failure")?;
        let rows = s
            .query_map([d.as_str()], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .map_err(|_| "reader_failure")?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(|_| "reader_failure")?
    };
    for (task, bp, state, end, session) in completed {
        let mut p = point("plugness.task.count", 1, d, &bp, &session, end);
        p["labels"]["outcome"] = json!(state);
        observed(store, d, &[p], &format!("task:{task}"), 1, now)?;
    }
    let ended: Vec<(String, String, i64, i64)> = {
        let mut s=store.connection.prepare("SELECT a.session_id,t.blueprint,a.started,a.ended FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.ended IS NOT NULL AND NOT EXISTS(SELECT 1 FROM watch_bookkeeping w WHERE w.domain=a.domain AND w.key='ended:'||a.session_id)").map_err(|_|"reader_failure")?;
        let rows = s
            .query_map([d.as_str()], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .map_err(|_| "reader_failure")?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(|_| "reader_failure")?
    };
    for (session, bp, start, end) in ended {
        observed(
            store,
            d,
            &[point(
                "plugness.session.duration",
                end.saturating_sub(start) / 1000,
                d,
                &bp,
                &session,
                end,
            )],
            &format!("ended:{session}"),
            1,
            now,
        )?;
    }
    let approvals: Vec<(String, String, String, String, i64, i64)> = {
        let mut s=store.connection.prepare("SELECT a.approval_id,COALESCE(a.session_id,''),COALESCE(t.blueprint,''),a.status,a.requested,COALESCE(a.decided,a.expires) FROM approvals a LEFT JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.status IN ('approved','denied','timeout','consumed') AND NOT EXISTS(SELECT 1 FROM watch_bookkeeping w WHERE w.domain=a.domain AND w.key='approval:'||a.approval_id)").map_err(|_|"reader_failure")?;
        let rows = s
            .query_map([d.as_str()], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .map_err(|_| "reader_failure")?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(|_| "reader_failure")?
    };
    for (id, session, bp, state, start, end) in approvals {
        let mut p = point("plugness.approval.count", 1, d, &bp, &session, end);
        p["labels"]["state"] = json!(match state.as_str() {
            "timeout" => "expired",
            "consumed" => "approved",
            s => s,
        });
        observed(
            store,
            d,
            &[
                p,
                point(
                    "plugness.approval.wait",
                    end.saturating_sub(start),
                    d,
                    &bp,
                    &session,
                    end,
                ),
            ],
            &format!("approval:{id}"),
            1,
            now,
        )?;
    }
    let mut points = vec![];
    for (state, name) in [
        ("queued", "plugness.queue.length"),
        ("running", "plugness.sessions.active"),
    ] {
        let mut s=store.connection.prepare("SELECT blueprint,SUM(CASE WHEN state=?2 THEN 1 ELSE 0 END) FROM tasks WHERE domain=?1 GROUP BY blueprint").map_err(|_|"reader_failure")?;
        let rows = s
            .query_map(params![d.as_str(), state], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|_| "reader_failure")?;
        for r in rows {
            let (bp, v) = r.map_err(|_| "reader_failure")?;
            points.push(point(name, v, d, &bp, "", now));
        }
    }
    let ratios: Vec<(String, i64, i64)> = {
        let mut s=store.connection.prepare("SELECT blueprint,SUM(CASE WHEN state='done' THEN 1 ELSE 0 END),SUM(CASE WHEN state IN ('done','failed','cancelled') THEN 1 ELSE 0 END) FROM tasks WHERE domain=?1 GROUP BY blueprint").map_err(|_|"reader_failure")?;
        let rows = s
            .query_map([d.as_str()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|_| "reader_failure")?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(|_| "reader_failure")?
    };
    for (bp, done, total) in ratios {
        points.push(point(
            "plugness.task.success_ratio",
            if total == 0 {
                0
            } else {
                done.saturating_mul(1000) / total
            },
            d,
            &bp,
            "",
            now,
        ));
    }
    emit(store, d, &points, now)?;
    Ok(())
}
pub fn metrics(
    store: &Store,
    d: &DomainId,
    now: i64,
    window: i64,
    filter: &Value,
) -> Result<Value> {
    let samples = recent(store, d, now.saturating_sub(window), filter)?;
    let mut grouped: BTreeMap<String, Value> = BTreeMap::new();
    for p in samples {
        let key = format!("{}:{}", p["name"], p["labels"]);
        let kind = CATALOG
            .iter()
            .find(|(n, _, _)| p["name"] == *n)
            .ok_or("reader_failure")?
            .2;
        let entry = grouped.entry(key).or_insert_with(|| {
            let mut zero = p.clone();
            zero["value"] = json!(0);
            zero
        });
        entry["value"] = if kind == "gauge" {
            p["value"].clone()
        } else {
            json!(
                entry["value"]
                    .as_i64()
                    .unwrap_or(0)
                    .saturating_add(p["value"].as_i64().unwrap_or(0))
            )
        };
        entry["time"] = p["time"].clone();
        if p["estimated"] == true {
            entry["estimated"] = json!(true);
        }
    }
    let mut s = store
        .connection
        .prepare("SELECT alarm,state,since FROM watch_state WHERE domain=?1 ORDER BY alarm")
        .map_err(|_| "reader_failure")?;
    let alarms=s.query_map([d.as_str()],|r|Ok(json!({"rule":r.get::<_,String>(0)?,"state":r.get::<_,String>(1)?,"since":r.get::<_,i64>(2)?}))).map_err(|_|"reader_failure")?.collect::<std::result::Result<Vec<_>,_>>().map_err(|_|"reader_failure")?;
    Ok(
        json!({"metrics_catalog":1,"time":now,"metrics":grouped.into_values().collect::<Vec<_>>(),"alarms":alarms}),
    )
}
pub fn evaluate(
    store: &mut Store,
    d: &DomainId,
    alarms: &[Value],
    now: i64,
    mut notify: impl FnMut(&Value) -> bool,
) -> Result<()> {
    let pending: Vec<(String, i64, String)> = {
        let mut stmt=store.connection.prepare("SELECT alarm,time,payload FROM watch_notifications WHERE domain=?1 AND attempted=0 ORDER BY time,alarm").map_err(|_|"reader_failure")?;
        let rows = stmt
            .query_map([d.as_str()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|_| "reader_failure")?;
        rows.collect::<std::result::Result<_, _>>()
            .map_err(|_| "reader_failure")?
    };
    for (id, time, payload) in pending {
        let payload = serde_json::from_str(&payload).map_err(|_| "reader_failure")?;
        notify_alarm(store, d, &id, time, &payload, &mut notify)?;
    }
    for alarm in alarms {
        let id = alarm["id"].as_str().ok_or("invalid_alarm")?;
        let previous: Option<(String, i64)> = store
            .connection
            .query_row(
                "SELECT state,evaluated FROM watch_state WHERE domain=?1 AND alarm=?2",
                params![d.as_str(), id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| "reader_failure")?;
        if previous
            .as_ref()
            .is_some_and(|(_, t)| now.saturating_sub(*t) < 60000)
        {
            continue;
        }
        if alarm["domain"].as_str().is_some_and(|v| v != d.as_str()) {
            continue;
        }
        let window = alarm["window"]
            .as_str()
            .unwrap_or("5m")
            .parse::<plugness_types::Duration>()
            .map_err(|_| "invalid_alarm")?
            .as_millis() as i64;
        let (metric, label, divisor) = match alarm["metric"].as_str().ok_or("invalid_alarm")? {
            "decision_latency_ms" => ("plugness.decision.latency", None, 1000),
            "tokens_input" => ("plugness.tokens", Some(("kind", "input")), 1),
            "tokens_output" => ("plugness.tokens", Some(("kind", "output")), 1),
            "cost_micro_usd" => ("plugness.cost", None, 1),
            "task_success_permille" => ("plugness.task.success_ratio", None, 1),
            "decisions_allow" => ("plugness.decision.count", Some(("decision", "allow")), 1),
            "decisions_ask" => ("plugness.decision.count", Some(("decision", "ask")), 1),
            "decisions_deny" => ("plugness.decision.count", Some(("decision", "deny")), 1),
            name => (name, None, 1),
        };
        let values = metrics(
            store,
            d,
            now,
            window,
            &json!({"name":metric,"blueprint":alarm["blueprint"]}),
        )?;
        let value = if alarm["metric"] == "decision_latency_ms" {
            let mut points: Vec<i64> = recent(
                store,
                d,
                now.saturating_sub(window),
                &json!({"name":metric,"blueprint":alarm["blueprint"]}),
            )?
            .iter()
            .filter_map(|p| p["value"].as_i64())
            .collect();
            points.sort_unstable();
            if points.is_empty() {
                None
            } else {
                Some(points[(points.len() * 95).div_ceil(100) - 1] / 1000)
            }
        } else if alarm["metric"] == "task_success_permille" {
            let points = recent(
                store,
                d,
                now.saturating_sub(window),
                &json!({"name":"plugness.task.count","blueprint":alarm["blueprint"]}),
            )?;
            let mut done = 0i64;
            let mut total = 0i64;
            for p in points {
                let count = p["value"].as_i64().unwrap_or(0);
                if p["labels"]["outcome"] == "done" {
                    done = done.saturating_add(count);
                    total = total.saturating_add(count);
                } else if p["labels"]["outcome"] == "failed" {
                    total = total.saturating_add(count);
                }
            }
            if total == 0 {
                None
            } else {
                Some(done.saturating_mul(1000) / total)
            }
        } else {
            Some(values["metrics"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| label.is_none_or(|(key, v)| p["labels"][key] == v))
                .fold(0i64, |n, p| {
                    n.saturating_add(p["value"].as_i64().unwrap_or(0))
                })
                / divisor)
        };
        // A latency or a success ratio of nothing is not a low value.
        let measured = value.is_some();
        let value = value.unwrap_or(0);
        let threshold = alarm["threshold"].as_i64().ok_or("invalid_alarm")?;
        let fire = match alarm["op"].as_str() {
            Some("gt") => value > threshold,
            Some("gte") => value >= threshold,
            Some("lt") => value < threshold,
            Some("lte") => value <= threshold,
            _ => return Err("invalid_alarm"),
        };
        let fire = fire && measured;
        let state = if fire { "firing" } else { "ok" };
        let notification = json!({"alarm_id":id,"state":state,"value":value,"threshold":threshold,"domain":d.as_str(),"time":now});
        let tx = store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| "store_failed")?;
        let latest: Option<(String, i64)> = tx
            .query_row(
                "SELECT state,evaluated FROM watch_state WHERE domain=?1 AND alarm=?2",
                params![d.as_str(), id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| "reader_failure")?;
        if latest
            .as_ref()
            .is_some_and(|(_, t)| now.saturating_sub(*t) < 60000)
        {
            continue;
        }
        let changed = latest.as_ref().map_or(fire, |(s, _)| s != state);
        if changed {
            crate::trail_store::append_in(
                &tx,
                d,
                &plugness_ir::trail_record::Event {
                    kind: "alarm".into(),
                    time: now,
                    session: None,
                    task: None,
                    attempt: None,
                    actor: "plugness".into(),
                    live_revision: 0,
                    payload: notification.clone(),
                },
            )
            .map_err(|_| "trail_write_failed")?;
            tx.execute(
                "INSERT INTO watch_notifications(domain,alarm,time,payload) VALUES(?1,?2,?3,?4)",
                params![d.as_str(), id, now, notification.to_string()],
            )
            .map_err(|_| "store_failed")?;
        }
        tx.execute("INSERT INTO watch_state(domain,alarm,state,since,evaluated) VALUES(?1,?2,?3,?4,?4) ON CONFLICT(domain,alarm) DO UPDATE SET state=excluded.state,since=CASE WHEN state<>excluded.state THEN excluded.since ELSE since END,evaluated=excluded.evaluated",params![d.as_str(),id,state,now]).map_err(|_|"store_failed")?;
        tx.commit().map_err(|_| "store_failed")?;
        if changed {
            notify_alarm(store, d, id, now, &notification, &mut notify)?;
        }
    }
    Ok(())
}
fn notify_alarm(
    store: &mut Store,
    d: &DomainId,
    id: &str,
    time: i64,
    payload: &Value,
    notify: &mut impl FnMut(&Value) -> bool,
) -> Result<()> {
    if !notify(payload) {
        let _=store.connection.execute("INSERT INTO watch_bookkeeping(domain,key,value) VALUES(?1,'dropped',1) ON CONFLICT(domain,key) DO UPDATE SET value=value+1",[d.as_str()]);
    }
    store
        .connection
        .execute(
            "UPDATE watch_notifications SET attempted=1 WHERE domain=?1 AND alarm=?2 AND time=?3",
            params![d.as_str(), id, time],
        )
        .map_err(|_| "store_failed")?;
    Ok(())
}
pub struct Metrics {
    pub store: Store,
}
impl Adapter for Metrics {
    fn interface(&self) -> &'static str {
        "MetricsSink"
    }
    fn name(&self) -> &'static str {
        "default"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["emit", "flush", "recent"]
    }
    fn call(&mut self, d: &DomainId, op: &str, p: &Value, deadline: Instant) -> backend::Result {
        backend::checkpoint(deadline)?;
        self.store
            .check_domain(d)
            .map_err(|_| Error::new("invalid_argument"))?;
        self.store
            .connection
            .busy_timeout(deadline.saturating_duration_since(Instant::now()))?;
        let result = match op {
            "emit" => emit(
                &mut self.store,
                d,
                p["points"]
                    .as_array()
                    .ok_or(Error::new("invalid_argument"))?,
                p["now"].as_i64().unwrap_or(0),
            )
            .map(|accepted| json!({"accepted":accepted}))
            .map_err(Error::new),
            "flush" => Ok(json!({"ok":true})),
            "recent" => recent(
                &self.store,
                d,
                p["now"]
                    .as_i64()
                    .unwrap_or(0)
                    .saturating_sub(p["window_seconds"].as_i64().unwrap_or(86400) * 1000),
                p,
            )
            .map(|points| json!({"points":points}))
            .map_err(Error::new),
            _ => Err(Error::new("unsupported")),
        };
        backend::checkpoint(deadline)?;
        result
    }
}
