//! Trusted-core Ledger persistence adapter (Annex C9.3). Agent tool dispatch must
//! use typed lifecycle guards; this interface is never advertised to agents.
use crate::{
    backend::{self, Adapter, Error, Result, integer, string},
    session_store,
    sqlite_store::Store,
    trail_store,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Value, json};
use std::time::Instant;
pub struct Ledger {
    pub store: Store,
}
const TASK: &str = "SELECT json_object('task_id',task_id,'parent_task_id',parent_task_id,'blueprint',blueprint,'contract_version',contract_version,'state',state,'reason',reason,'epoch',epoch,'lease_owner',lease_owner,'lease_expires',lease_expires,'attempt_count',attempt_count,'created',created,'updated',updated,'origin',origin,'not_before',not_before,'waiting_deadline',waiting_deadline) FROM tasks WHERE domain=?1 AND task_id=?2";
const ATTEMPT: &str = "SELECT json_object('attempt_id',attempt_id,'task_id',task_id,'contract_version',contract_version,'session_id',session_id,'host',host,'fingerprint',fingerprint,'started',started,'ended',ended,'outcome',outcome,'artifact_keys',json(artifact_keys),'check_failures',check_failures,'last_heartbeat',last_heartbeat,'host_pid',host_pid) FROM attempts WHERE domain=?1 AND attempt_id=?2";
fn get(tx: &Transaction<'_>, sql: &str, d: &str, id: &str) -> Result {
    let raw: Option<String> = tx.query_row(sql, params![d, id], |r| r.get(0)).optional()?;
    serde_json::from_str(&raw.ok_or(Error::new("not_found"))?)
        .map_err(|_| Error::new("integrity_error"))
}
fn ident<'a>(v: &'a Value, k: &str) -> std::result::Result<&'a str, Error> {
    let s = string(v, k)?;
    if !session_store::id(s) {
        return Err(Error::new("invalid_argument"));
    }
    Ok(s)
}
fn clock(v: &Value, k: &str) -> std::result::Result<i64, Error> {
    let n = integer(v, k)?;
    if !session_store::time(n) {
        return Err(Error::new("invalid_argument"));
    }
    Ok(n)
}
fn session_error(e: session_store::Error) -> Error {
    match e {
        session_store::Error::NotFound => Error::new("not_found"),
        session_store::Error::InvalidInput => Error::new("invalid_argument"),
        session_store::Error::Rejected("concurrency_full") => Error::new("concurrency_limit"),
        session_store::Error::Rejected(_) => Error::new("conflict"),
        session_store::Error::Sql(e) => e.into(),
        _ => Error::new("backend_unavailable"),
    }
}
pub const PAIRS: &[(&str, &str, &str)] = &[
    ("queued", "claimed", "T01"),
    ("claimed", "running", "T02"),
    ("claimed", "queued", "T03"),
    ("running", "waiting", "T04"),
    ("waiting", "running", "T05"),
    ("running", "checking", "T06"),
    ("checking", "running", "T07"),
    ("checking", "done", "T08"),
    ("checking", "failed", "T09"),
    ("running", "reconcile", "T10"),
    ("reconcile", "running", "T11"),
    ("reconcile", "failed", "T12"),
    ("running", "failed", "T13"),
    ("queued", "cancelling", "T14"),
    ("claimed", "cancelling", "T15"),
    ("running", "cancelling", "T16"),
    ("waiting", "cancelling", "T17"),
    ("cancelling", "cancelled", "T18"),
    ("claimed", "failed", "T19"),
    ("waiting", "failed", "T20"),
    ("running", "queued", "T21"),
    ("cancelling", "queued", "T22"),
    ("cancelling", "reconcile", "T23"),
    ("reconcile", "cancelled", "T24"),
    ("cancelling", "failed", "T25"),
];
impl Adapter for Ledger {
    fn interface(&self) -> &'static str {
        "LedgerStore"
    }
    fn name(&self) -> &'static str {
        "sqlite"
    }
    fn operations(&self) -> &'static [&'static str] {
        &[
            "task.create",
            "task.get",
            "task.list",
            "task.transition",
            "task.claim",
            "lease.extend",
            "lease.expire",
            "attempt.create",
            "attempt.update",
            "attempt.list",
            "handle.get",
            "handle.cas",
            "contract.advance",
            "epoch.bump",
        ]
    }
    fn call(&mut self, domain: &DomainId, op: &str, p: &Value, deadline: Instant) -> Result {
        self.store
            .check_domain(domain)
            .map_err(|_| Error::new("invalid_argument"))?;
        backend::checkpoint(deadline)?;
        self.store
            .connection
            .busy_timeout(deadline.saturating_duration_since(Instant::now()))?;
        let d = domain.as_str();
        if op == "lease.extend" {
            let id = ident(p, "task_id")?;
            let owner = ident(p, "lease_owner")?;
            let now = clock(p, "now")?;
            if integer(p, "lease_seconds")? <= 0 {
                return Err(Error::new("invalid_argument"));
            }
            self.store
                .heartbeat_lease(domain, id, owner, now)
                .map_err(session_error)?;
            let tx = self.store.connection.transaction()?;
            return get(&tx, TASK, d, id);
        }
        if op == "lease.expire" {
            let now = clock(p, "now")?;
            let ids = {
                let mut q=self.store.connection.prepare("SELECT task_id FROM tasks WHERE domain=?1 AND state='claimed' AND lease_expires<=?2 ORDER BY task_id")?;
                q.query_map(params![d, now], |r| r.get::<_, String>(0))?
                    .collect::<std::result::Result<Vec<_>, _>>()?
            };
            let mut expired = vec![];
            for id in ids {
                backend::checkpoint(deadline)?;
                let tx = self
                    .store
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                let changed=tx.execute("UPDATE tasks SET state='queued',reason='lease_expired',lease_owner=NULL,lease_expires=NULL,updated=?3 WHERE domain=?1 AND task_id=?2 AND state='claimed' AND lease_expires<=?3 AND updated<=?3",params![d,id,now])?;
                if changed == 1 {
                    tx.execute("UPDATE leases SET released=?3,release_reason='lease_expired' WHERE domain=?1 AND task_id=?2 AND released IS NULL",params![d,id,now])?;
                    session_store::record(
                        &tx,
                        domain,
                        &id,
                        "claimed",
                        "queued",
                        Some("lease_expired"),
                        "T03",
                        now,
                    )
                    .map_err(session_error)?;
                    backend::checkpoint(deadline)?;
                    tx.commit()?;
                    expired.push(id);
                }
            }
            return Ok(json!({"task_ids":expired}));
        }
        let tx = self.store.connection.transaction_with_behavior(
            if matches!(op, "task.get" | "task.list" | "attempt.list" | "handle.get") {
                TransactionBehavior::Deferred
            } else {
                TransactionBehavior::Immediate
            },
        )?;
        let result = match op {
            "task.get" => get(&tx, TASK, d, ident(p, "task_id")?)?,
            "task.create" => {
                let input = &p["task"];
                let id = ident(input, "task_id")?;
                let bp = string(input, "blueprint")?;
                bp.parse::<plugness_types::Name>()
                    .map_err(|_| Error::new("invalid_argument"))?;
                let created = clock(input, "created")?;
                let updated = clock(input, "updated")?;
                if input["state"] != "queued"
                    || updated < created
                    || input["contract_version"].as_i64() != Some(1)
                    || input["epoch"].as_i64() != Some(0)
                    || input["attempt_count"].as_i64() != Some(0)
                    || !input["lease_owner"].is_null()
                    || !input["lease_expires"].is_null()
                    || !matches!(input["origin"].as_str(), Some("plugness" | "host"))
                {
                    return Err(Error::new("invalid_argument"));
                }
                let parent = input["parent_task_id"].as_str();
                if parent.is_some_and(|s| !session_store::id(s)) {
                    return Err(Error::new("invalid_argument"));
                }
                let not_before = input
                    .get("not_before")
                    .map(|_| clock(input, "not_before"))
                    .transpose()?
                    .unwrap_or(0);
                let expected = json!({"task_id":id,"parent_task_id":parent,"blueprint":bp,"contract_version":1,"state":"queued","reason":input["reason"],"epoch":0,"lease_owner":null,"lease_expires":null,"attempt_count":0,"created":created,"updated":updated,"origin":input["origin"],"not_before":not_before,"waiting_deadline":null});
                match get(&tx, TASK, d, id) {
                    Ok(old) => {
                        if old != expected {
                            return Err(Error::new("conflict"));
                        }
                        old
                    }
                    Err(e) if e.reason == "not_found" => {
                        tx.execute("INSERT INTO tasks(domain,task_id,parent_task_id,blueprint,state,reason,created,updated,origin,not_before) VALUES(?1,?2,?3,?4,'queued',?5,?6,?7,?8,?9)",params![d,id,parent,bp,input["reason"].as_str(),created,updated,string(input,"origin")?,not_before])?;
                        get(&tx, TASK, d, id)?
                    }
                    Err(e) => return Err(e),
                }
            }
            "task.list" => {
                let limit = p["limit"]
                    .as_i64()
                    .filter(|n| (1..=1000).contains(n))
                    .unwrap_or(100);
                let cursor = p["cursor"].as_str().unwrap_or("");
                let f = &p["filter"];
                let mut q=tx.prepare("SELECT task_id FROM tasks WHERE domain=?1 AND task_id>?2 AND (?3 IS NULL OR state=?3) AND (?4 IS NULL OR parent_task_id=?4) AND (?5 IS NULL OR blueprint=?5) AND (?6 IS NULL OR origin=?6) ORDER BY task_id LIMIT ?7")?;
                let mut ids = q
                    .query_map(
                        params![
                            d,
                            cursor,
                            f["state"].as_str(),
                            f["parent_task_id"].as_str(),
                            f["blueprint"].as_str(),
                            f["origin"].as_str(),
                            limit + 1
                        ],
                        |r| r.get::<_, String>(0),
                    )?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                let more = ids.len() > limit as usize;
                ids.truncate(limit as usize);
                let tasks = ids
                    .iter()
                    .map(|id| get(&tx, TASK, d, id))
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                json!({"tasks":tasks,"cursor":if more{ids.last()}else{None}})
            }
            "task.transition" => {
                let id = ident(p, "task_id")?;
                let from = string(p, "from")?;
                let to = string(p, "to")?;
                let trigger = PAIRS
                    .iter()
                    .find(|(a, b, _)| *a == from && *b == to)
                    .map(|x| x.2)
                    .ok_or(Error::new("invalid_transition"))?;
                let epoch = clock(p, "expected_epoch")?;
                let now = clock(p, "now")?;
                let before = get(&tx, TASK, d, id)?;
                if before["state"] != from
                    || before["epoch"] != epoch
                    || before["updated"].as_i64().is_none_or(|t| t > now)
                {
                    return Err(Error::new("conflict"));
                }
                let actor = string(p, "actor")?;
                if !matches!(actor, "plugness" | "operator") {
                    return Err(Error::new("invalid_argument"));
                }
                tx.execute("UPDATE tasks SET state=?3,reason=?4,updated=?5,lease_owner=CASE WHEN ?3 IN ('claimed','running','waiting') THEN lease_owner ELSE NULL END,lease_expires=CASE WHEN ?3 IN ('claimed','running','waiting') THEN lease_expires ELSE NULL END WHERE domain=?1 AND task_id=?2 AND state=?6 AND epoch=?7",params![d,id,to,p["reason"].as_str(),now,from,epoch])?;
                trail_store::append_in(&tx,domain,&plugness_ir::trail_record::Event{kind:"state_transition".into(),time:now,session:None,task:Some(id.into()),attempt:None,actor:actor.into(),live_revision:0,payload:json!({"task":id,"from":from,"to":to,"reason":p["reason"],"actor":actor,"trigger":trigger,"attempt":null})}).map_err(|_|Error::new("backend_unavailable"))?;
                get(&tx, TASK, d, id)?
            }
            "task.claim" => {
                let id = ident(p, "task_id")?;
                let owner = ident(p, "lease_owner")?;
                let now = clock(p, "now")?;
                let duration = integer(p, "lease_seconds")?
                    .checked_mul(1000)
                    .filter(|n| *n > 0)
                    .ok_or(Error::new("invalid_argument"))?;
                let expires = now
                    .checked_add(duration)
                    .filter(|n| session_store::time(*n))
                    .ok_or(Error::new("invalid_argument"))?;
                let max = integer(p, "max_running")?;
                if max < 1 {
                    return Err(Error::new("invalid_argument"));
                }
                let before = get(&tx, TASK, d, id)?;
                if before["state"] != "queued"
                    || before["not_before"].as_i64().is_none_or(|n| n > now)
                    || before["updated"].as_i64().is_none_or(|n| n > now)
                {
                    return Err(Error::new("conflict"));
                }
                let occupied:i64=tx.query_row("SELECT COUNT(*) FROM tasks WHERE domain=?1 AND state IN ('claimed','running','waiting','checking','reconcile','cancelling')",[d],|r|r.get(0))?;
                if occupied >= max {
                    return Err(Error::new("concurrency_limit"));
                }
                tx.execute("UPDATE tasks SET state='claimed',reason=NULL,lease_owner=?3,lease_expires=?4,attempt_count=attempt_count+1,updated=?5 WHERE domain=?1 AND task_id=?2",params![d,id,owner,expires,now])?;
                let lease = format!(
                    "bkd:{id}:{}",
                    before["attempt_count"].as_i64().unwrap_or(0) + 1
                );
                tx.execute("INSERT INTO leases(domain,lease_id,task_id,owner,granted,lease_ms,expires) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![d,lease,id,owner,now,duration,expires])?;
                session_store::record(&tx, domain, id, "queued", "claimed", None, "T01", now)
                    .map_err(session_error)?;
                get(&tx, TASK, d, id)?
            }
            "attempt.create" => {
                let a = &p["attempt"];
                let id = ident(a, "attempt_id")?;
                let task = ident(a, "task_id")?;
                let session = ident(a, "session_id")?;
                let host = string(a, "host")?;
                let started = clock(a, "started")?;
                let version = integer(a, "contract_version")?;
                let fingerprint = string(a, "fingerprint")?;
                fingerprint
                    .strip_prefix("sha256:")
                    .unwrap_or(fingerprint)
                    .parse::<plugness_types::Sha256>()
                    .map_err(|_| Error::new("invalid_argument"))?;
                if !matches!(host, "claude" | "codex")
                    || version < 1
                    || !a["ended"].is_null()
                    || !a["outcome"].is_null()
                {
                    return Err(Error::new("invalid_argument"));
                }
                let expected = json!({"attempt_id":id,"task_id":task,"contract_version":version,"session_id":session,"host":host,"fingerprint":fingerprint,"started":started,"ended":null,"outcome":null,"artifact_keys":a.get("artifact_keys").cloned().unwrap_or(json!([])),"check_failures":0,"last_heartbeat":null,"host_pid":a["host_pid"]});
                match get(&tx, ATTEMPT, d, id) {
                    Ok(old) => {
                        if old != expected {
                            return Err(Error::new("conflict"));
                        }
                        old
                    }
                    Err(e) if e.reason == "not_found" => {
                        let t = get(&tx, TASK, d, task)?;
                        if t["state"] != "claimed"
                            || t["contract_version"] != version
                            || t["attempt_count"].as_i64().is_none_or(|n| n < 1)
                        {
                            return Err(Error::new("conflict"));
                        }
                        let keys = &expected["artifact_keys"];
                        if !keys.is_array()
                            || keys.as_array().unwrap().iter().any(|v| !v.is_string())
                        {
                            return Err(Error::new("invalid_argument"));
                        }
                        tx.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,artifact_keys,host_pid) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![d,id,task,version,session,host,fingerprint,started,keys.to_string(),a["host_pid"].as_i64()])?;
                        get(&tx, ATTEMPT, d, id)?
                    }
                    Err(e) => return Err(e),
                }
            }
            "attempt.update" => {
                let id = ident(p, "attempt_id")?;
                let before = get(&tx, ATTEMPT, d, id)?;
                if !before["outcome"].is_null() {
                    return Err(Error::new("conflict"));
                }
                let patch = p["patch"]
                    .as_object()
                    .ok_or(Error::new("invalid_argument"))?;
                if patch.keys().any(|k| {
                    !matches!(
                        k.as_str(),
                        "ended" | "outcome" | "artifact_keys" | "fingerprint"
                    )
                }) {
                    return Err(Error::new("invalid_argument"));
                }
                let mut after = before;
                for (k, v) in patch {
                    after[k] = v.clone();
                }
                if after["ended"].is_null() != after["outcome"].is_null()
                    || (!after["outcome"].is_null()
                        && !matches!(
                            after["outcome"].as_str(),
                            Some("submitted" | "lost" | "aborted")
                        ))
                    || (!after["ended"].is_null()
                        && (clock(&after, "ended")? < clock(&after, "started")?))
                {
                    return Err(Error::new("invalid_argument"));
                }
                let keys = after["artifact_keys"]
                    .as_array()
                    .ok_or(Error::new("invalid_argument"))?;
                if keys.iter().any(|x| !x.is_string()) {
                    return Err(Error::new("invalid_argument"));
                }
                let hash = string(&after, "fingerprint")?;
                hash.strip_prefix("sha256:")
                    .unwrap_or(hash)
                    .parse::<plugness_types::Sha256>()
                    .map_err(|_| Error::new("invalid_argument"))?;
                tx.execute("UPDATE attempts SET ended=?3,outcome=?4,artifact_keys=?5,fingerprint=?6 WHERE domain=?1 AND attempt_id=?2 AND outcome IS NULL",params![d,id,after["ended"].as_i64(),after["outcome"].as_str(),after["artifact_keys"].to_string(),hash])?;
                get(&tx, ATTEMPT, d, id)?
            }
            "attempt.list" => {
                let id = ident(p, "task_id")?;
                let mut q=tx.prepare("SELECT attempt_id FROM attempts WHERE domain=?1 AND task_id=?2 ORDER BY started,attempt_id")?;
                let ids = q
                    .query_map(params![d, id], |r| r.get::<_, String>(0))?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                json!({"attempts":ids.iter().map(|id|get(&tx,ATTEMPT,d,id)).collect::<std::result::Result<Vec<_>,_>>()?})
            }
            "handle.get" | "handle.cas" => {
                let handle = string(p, "handle")?;
                handle
                    .parse::<plugness_types::Handle>()
                    .map_err(|_| Error::new("invalid_argument"))?;
                let old: Option<Option<String>> = tx
                    .query_row(
                        "SELECT session_id FROM handles WHERE domain=?1 AND handle=?2",
                        params![d, handle],
                        |r| r.get(0),
                    )
                    .optional()?;
                let old = old.flatten();
                if op == "handle.get" {
                    json!(old)
                } else {
                    for key in ["expected", "new"] {
                        if !p[key].is_null() {
                            ident(p, key)?;
                        }
                    }
                    if old.as_deref() != p["expected"].as_str() {
                        return Err(Error::new("conflict"));
                    }
                    let new = p["new"].as_str();
                    tx.execute("INSERT INTO handles(domain,handle,session_id,version,updated) VALUES(?1,?2,?3,1,0) ON CONFLICT(domain,handle) DO UPDATE SET session_id=excluded.session_id,version=handles.version+1",params![d,handle,new]).map_err(|e|if e.sqlite_error_code()==Some(rusqlite::ErrorCode::ConstraintViolation){Error::new("conflict")}else{e.into()})?;
                    json!({"ok":true})
                }
            }
            "contract.advance" => {
                let id = ident(p, "task_id")?;
                let expected = integer(p, "expected_version")?;
                let brief = string(p, "brief_ref")?;
                if !(1..plugness_ir::canonical::MAX_SAFE_INTEGER).contains(&expected)
                    || brief.is_empty()
                {
                    return Err(Error::new("invalid_argument"));
                }
                let before = get(&tx, TASK, d, id)?;
                if before["contract_version"] != expected {
                    return Err(Error::new("conflict"));
                }
                tx.execute("UPDATE tasks SET contract_version=contract_version+1 WHERE domain=?1 AND task_id=?2 AND contract_version=?3",params![d,id,expected])?;
                trail_store::append_in(&tx,domain,&plugness_ir::trail_record::Event{kind:"control".into(),time:before["updated"].as_i64().unwrap_or(0),session:None,task:Some(id.into()),attempt:None,actor:"plugness".into(),live_revision:0,payload:json!({"operation":"contract.advance","contract_version":expected+1,"brief_ref":brief})}).map_err(|_|Error::new("backend_unavailable"))?;
                json!({"contract_version":expected+1})
            }
            "epoch.bump" => {
                let id = ident(p, "root_task_id")?;
                let before = get(&tx, TASK, d, id)?;
                if !before["parent_task_id"].is_null() {
                    return Err(Error::new("invalid_argument"));
                }
                let n = before["epoch"]
                    .as_i64()
                    .filter(|n| *n < plugness_ir::canonical::MAX_SAFE_INTEGER)
                    .ok_or(Error::new("conflict"))?;
                tx.execute(
                    "UPDATE tasks SET epoch=epoch+1 WHERE domain=?1 AND task_id=?2",
                    params![d, id],
                )?;
                json!({"epoch":n+1})
            }
            _ => return Err(Error::new("unsupported")),
        };
        backend::checkpoint(deadline)?;
        tx.commit()?;
        Ok(result)
    }
}
