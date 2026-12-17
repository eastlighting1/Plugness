//! `plugness backend test <extension>`: the Annex C 9 contract against the real
//! adapter process. Only its operations are used, so an adapter over any
//! storage can pass. Every run works in new Domains and gives the adapter a
//! scratch directory; `handshake.scratch` is true for the whole run.
use crate::{
    backend::{Error, Result as Reply},
    backend_process::Process,
    external_backend as external,
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
type Case = (String, Result<bool, String>);
/// Cases that need something the adapter may not have. They may be skipped.
pub const OPTIONAL: [&str; 2] = ["BT-SEC-01", "BT-MET-02"];
const CLIENTS: usize = 16;

struct Bench<'a> {
    root: &'a Path,
    document: &'a Value,
    kind: &'static str,
    interface: &'static str,
    name: &'a str,
    scratch: PathBuf,
    domain: String,
    other: String,
    process: Option<Process>,
    output: String,
}
impl Bench<'_> {
    fn spawn(&self) -> Result<Process, String> {
        external::spawn(self.root, self.document, self.kind, self.name, Some(&self.scratch))
            .map_err(|reason| format!("the adapter did not start: {reason}"))
    }
    fn process(&mut self) -> Result<&mut Process, String> {
        if self.process.as_ref().is_none_or(Process::is_closed) {
            self.restart()?;
        }
        self.process.as_mut().ok_or_else(|| "no process".into())
    }
    fn restart(&mut self) -> Result<(), String> {
        if let Some(old) = self.process.take() {
            self.output.push_str(&old.errors());
        }
        self.process = Some(self.spawn()?);
        Ok(())
    }
    fn at(&mut self, domain: &str, operation: &str, mut params: Value) -> Result<Reply, String> {
        params["domain"] = json!(domain);
        let method = format!("{}.{operation}", self.interface);
        Ok(crate::backend::dispatch(self.process()?, &method, &params))
    }
    fn try_call(&mut self, operation: &str, params: Value) -> Result<Reply, String> {
        let domain = self.domain.clone();
        self.at(&domain, operation, params)
    }
    /// A call that has to succeed for the case to make sense.
    fn call(&mut self, operation: &str, params: Value) -> Result<Value, String> {
        self.try_call(operation, params)?
            .map_err(|error| format!("{operation} failed: {}", error.reason))
    }
    fn refused(&mut self, operation: &str, params: Value, reason: &str) -> Result<bool, String> {
        match self.try_call(operation, params)? {
            Err(error) if error.reason == reason => Ok(true),
            Err(error) => Err(format!("{operation} answered {} instead of {reason}", error.reason)),
            Ok(_) => Err(format!("{operation} was accepted instead of {reason}")),
        }
    }
    fn interrupt(&mut self, operation: &str, mut params: Value, after: u64) -> Result<(), String> {
        params["domain"] = json!(self.domain);
        let method = format!("{}.{operation}", self.interface);
        self.process()?
            .interrupt(&method, params, Duration::from_millis(after));
        self.restart()
    }
    /// Independent processes of the adapter run `work` at the same moment.
    fn concurrent<T: Send>(
        &self,
        count: usize,
        work: impl Fn(usize, &mut Process, &str) -> T + Sync,
    ) -> Result<Vec<T>, String> {
        let clients = (0..count)
            .map(|_| self.spawn())
            .collect::<Result<Vec<_>, _>>()?;
        let barrier = std::sync::Barrier::new(count);
        std::thread::scope(|scope| {
            let handles: Vec<_> = clients
                .into_iter()
                .enumerate()
                .map(|(index, mut client)| {
                    let (barrier, work, domain) = (&barrier, &work, self.domain.as_str());
                    scope.spawn(move || {
                        barrier.wait();
                        work(index, &mut client, domain)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().map_err(|_| "a client ended".to_string()))
                .collect()
        })
    }
}
fn dispatch(process: &mut Process, interface: &str, domain: &str, operation: &str, mut params: Value) -> Reply {
    params["domain"] = json!(domain);
    crate::backend::dispatch(process, &format!("{interface}.{operation}"), &params)
}
struct Cases {
    prefix: &'static str,
    rows: Vec<Case>,
}
impl Cases {
    fn add(&mut self, number: u32, result: Result<bool, String>) {
        self.rows
            .push((format!("BT-{}-{number:02}", self.prefix), result));
    }
}

pub fn run(root: &Path, document: &Value, name: &str, requested: Option<&str>) -> Result<Value, &'static str> {
    let interface = match requested {
        Some(interface) => interface,
        None => {
            let mut used = external::KINDS
                .iter()
                .filter(|k| external::configured(document, k.0) == Some(name));
            let found = used.next().ok_or("interface_required")?.1;
            if used.next().is_some() {
                return Err("interface_required");
            }
            found
        }
    };
    let kind = external::kind_of(interface).ok_or("backend_not_available")?;
    let interface = external::KINDS.iter().find(|k| k.0 == kind).map(|k| k.1).ok_or("backend_not_available")?;
    let hash = external::code_hash(root, document, name)?;
    let mut entropy = [0u8; 16];
    getrandom::fill(&mut entropy).map_err(|_| "scratch_entropy")?;
    let id = plugness_ir::canonical::sha256_hex(&entropy);
    let parent = crate::private_state::directory(root, ".plugness/state/backend-scratch")
        .map_err(|_| "scratch_directory")?;
    let scratch = crate::agent_auth::native_path(&parent).join(&id[..24]);
    plugness_platform::create_owned_directory(&scratch).map_err(|_| "scratch_directory")?;
    let domain = format!("conformance-{}", &id[..12]);
    let mut bench = Bench {
        root,
        document,
        kind,
        interface,
        name,
        scratch: scratch.clone(),
        other: format!("{domain}-b"),
        domain,
        process: None,
        output: String::new(),
    };
    let result = cases(&mut bench);
    drop(bench);
    let _ = std::fs::remove_dir_all(&scratch);
    let rows: Vec<Value> = result
        .into_iter()
        .map(|(id, result)| {
            let (result, message) = match result {
                Ok(true) => ("pass", "observed".to_string()),
                Ok(false) => ("fail", "the contract does not hold".to_string()),
                Err(reason) if reason.starts_with("skip: ") && OPTIONAL.contains(&id.as_str()) => {
                    ("skip", reason[6..].to_string())
                }
                Err(reason) => ("fail", reason),
            };
            json!({"id":id,"result":result,"message":message})
        })
        .collect();
    let mut report = json!({
        "interface":interface,"adapter":name,"suite_version":crate::backend_conformance::SUITE_VERSION,
        "passed":rows.iter().all(|r| r["result"] != "fail"),"tests":rows});
    crate::backend_admission::record(root, name, &hash, &report)?;
    report["code_sha256"] = json!(hash);
    Ok(report)
}
fn cases(bench: &mut Bench<'_>) -> Vec<Case> {
    let mut all = Cases {
        prefix: "ALL",
        rows: Vec::new(),
    };
    if let Err(reason) = bench.restart() {
        all.add(1, Err(reason));
        return all.rows;
    }
    let mut own = Cases {
        prefix: match bench.kind {
            "ledger" => "LDG",
            "queue" => "QUE",
            "trail" => "TRL",
            "artifact" => "ART",
            "cache" => "CCH",
            "secret" => "SEC",
            "index" => "IDX",
            "metrics" => "MET",
            "notifier" => "NTF",
            _ => "LIV",
        },
        rows: Vec::new(),
    };
    let run = match bench.kind {
        "ledger" => ledger(bench, &mut own),
        "queue" => queue(bench, &mut own),
        "trail" => trail(bench, &mut own),
        "artifact" => artifact(bench, &mut own),
        "cache" => cache(bench, &mut own),
        "secret" => secret(bench, &mut own),
        "index" => index(bench, &mut own),
        "metrics" => metrics(bench, &mut own),
        "notifier" => notifier(bench, &mut own),
        _ => live(bench, &mut own),
    };
    if let Err(reason) = run {
        own.rows.push((format!("BT-{}-setup", own.prefix), Err(reason)));
    }
    common(bench, &mut all, &own);
    all.rows.append(&mut own.rows);
    all.rows
}
fn common(bench: &mut Bench<'_>, all: &mut Cases, own: &Cases) {
    use crate::backend::Adapter;
    let first = external::KINDS
        .iter()
        .find(|k| k.0 == bench.kind)
        .map_or("", |k| k.2[0]);
    all.add(1, other_protocol(bench));
    // The core refuses a call without a Domain; the adapter must do so too.
    let method = format!("{}.{first}", bench.interface);
    let missing = bench.process().map(|p| {
        p.raw(&method, json!({}))
            .is_err_and(|e| matches!(e.reason, "invalid_argument"))
    });
    all.add(2, missing);
    let unknown = bench.process().and_then(|p| {
        match p.raw("Unknown.operation", json!({"domain":"conformance"})) {
            Err(error) if error.code == -32601 => Ok(true),
            other => Err(format!("an unknown method answered {other:?} instead of code -32601")),
        }
    });
    all.add(3, unknown);
    let start = Instant::now();
    let stalled = bench.process().map(|p| {
        let error = p.stalled(Instant::now() + Duration::from_millis(50));
        error.reason == "timeout" && p.is_closed() && start.elapsed() < Duration::from_secs(5)
    });
    all.add(4, stalled);
    all.add(
        5,
        Ok(Error::new("unknown-sentinel-value").reason == "backend_unavailable"),
    );
    let sentinel = "PLUGNESS-CONFORMANCE-SENTINEL-79ce41";
    let domain = bench.domain.clone();
    let quiet = bench.at(&domain, first, json!({"sentinel":sentinel})).and_then(|reply| {
        let told = match reply {
            Ok(value) => value.to_string(),
            Err(error) => error.wire().to_string(),
        };
        let process = bench.process()?;
        std::thread::sleep(Duration::from_millis(50));
        let errors = process.errors();
        Ok(!told.contains(sentinel) && !errors.contains(sentinel))
    });
    all.add(6, quiet);
    // Every suite restarts the adapter and reads back what it wrote.
    let durable = match bench.kind {
        "ledger" => 11,
        "queue" => 8,
        "trail" => 8,
        "artifact" => 1,
        "cache" => 6,
        "live" => 4,
        "notifier" => 2,
        "metrics" => 1,
        "index" => 3,
        _ => 2,
    };
    let id = format!("BT-{}-{durable:02}", own.prefix);
    let kept = own
        .rows
        .iter()
        .any(|(row, result)| *row == id && *result == Ok(true));
    all.add(
        7,
        if kept {
            bench
                .restart()
                .and_then(|()| bench.process().map(|p| p.interface() == bench_interface(p)))
        } else {
            Err(format!("{id} shows the state after a restart and did not pass"))
        },
    );
}
fn bench_interface(process: &Process) -> &str {
    process.handshake()["interface"].as_str().unwrap_or("")
}
fn other_protocol(bench: &mut Bench<'_>) -> Result<bool, String> {
    match external::spawn_protocol(bench.root, bench.document, bench.kind, bench.name, &bench.scratch, 2) {
        Err(_) => Ok(true),
        Ok(_) => Err("the adapter accepted protocol 2".into()),
    }
}

fn task(id: &str) -> Value {
    json!({"task_id":id,"parent_task_id":null,"blueprint":"worker","contract_version":1,"state":"queued","reason":null,"epoch":0,"lease_owner":null,"lease_expires":null,"attempt_count":0,"created":0,"updated":0,"origin":"plugness","not_before":0,"waiting_deadline":null})
}
fn ledger(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    use crate::backend_ledger::PAIRS;
    let first = b.call("task.create", json!({"task":task("roundtrip")}))?;
    let read = b.call("task.get", json!({"task_id":"roundtrip"}))?;
    let listed = b.call("task.list", json!({"filter":{"state":"queued"},"limit":10}))?;
    c.add(1, Ok(read == first
        && task("roundtrip").as_object().is_some_and(|t| t.iter().all(|(k, v)| read[k] == *v))
        && listed["tasks"].as_array().is_some_and(|t| t.len() == 1)));
    let other = b.other.clone();
    let foreign = b.at(&other, "task.get", json!({"task_id":"roundtrip"}))?;
    c.add(2, Ok(foreign.is_err_and(|e| e.reason == "not_found")));
    // Reach every state through legal steps, then try every pair from it.
    let states = ["queued", "claimed", "running", "waiting", "checking", "reconcile", "cancelling", "done", "failed", "cancelled"];
    let mut pairs = Ok(true);
    'pairs: for from in states {
        for to in states {
            let id = format!("pair-{from}-{to}");
            b.call("task.create", json!({"task":task(&id)}))?;
            let mut at = "queued";
            for step in crate::external_sync::steps("queued", from) {
                step_to(b, &id, at, step)?;
                at = step;
            }
            let legal = PAIRS.iter().any(|p| p.0 == from && p.1 == to);
            let reply = b.try_call("task.transition", json!({"task_id":id,"from":from,"to":to,"reason":null,"actor":"plugness","expected_epoch":0,"now":1}))?;
            let right = match reply {
                Ok(task) => legal && task["state"] == to,
                Err(error) => !legal && error.reason == "invalid_transition",
            };
            if !right {
                pairs = Err(format!("{from} to {to} must be {}", if legal { "accepted" } else { "invalid_transition" }));
                break 'pairs;
            }
        }
    }
    c.add(3, pairs);
    b.call("task.create", json!({"task":task("claim")}))?;
    let claims = b.concurrent(CLIENTS, |index, client, domain| {
        dispatch(client, "LedgerStore", domain, "task.claim", json!({"task_id":"claim","lease_owner":format!("worker-{index}"),"lease_seconds":1,"max_running":1000,"now":2}))
    })?;
    let won = claims.iter().filter(|r| r.is_ok()).count();
    let lost = claims.iter().all(|r| r.is_ok() || r.as_ref().is_err_and(|e| e.reason == "conflict"));
    c.add(4, if won == 1 && lost { Ok(true) } else { Err(format!("{won} of {CLIENTS} concurrent claims won")) });
    b.call("task.create", json!({"task":task("later")}))?;
    b.call("task.claim", json!({"task_id":"later","lease_owner":"worker","lease_seconds":10,"max_running":1000,"now":2}))?;
    let extended = b.call("lease.extend", json!({"task_id":"later","lease_owner":"worker","lease_seconds":20,"now":3}))?;
    let stranger = b.refused("lease.extend", json!({"task_id":"later","lease_owner":"other","lease_seconds":20,"now":3}), "conflict")?;
    let expired = b.call("lease.expire", json!({"now":1002}))?;
    let returned = b.call("task.get", json!({"task_id":"claim"}))?;
    c.add(5, Ok(stranger && extended["lease_expires"] == 20003 && expired["task_ids"] == json!(["claim"]) && returned["state"] == "queued"));
    let handles = b.concurrent(CLIENTS, |index, client, domain| {
        dispatch(client, "LedgerStore", domain, "handle.cas", json!({"handle":format!("worker@{domain}"),"expected":null,"new":format!("session-{index}"),"now":3}))
    })?;
    let won = handles.iter().filter(|r| r.is_ok()).count();
    c.add(6, if won == 1 { Ok(true) } else { Err(format!("{won} of {CLIENTS} concurrent handle changes won")) });
    let epochs = b.concurrent(CLIENTS, |_, client, domain| {
        dispatch(client, "LedgerStore", domain, "epoch.bump", json!({"root_task_id":"roundtrip"})).ok().and_then(|v| v["epoch"].as_u64())
    })?;
    let mut epochs: Vec<_> = epochs.into_iter().flatten().collect();
    epochs.sort_unstable();
    c.add(7, Ok(epochs == (1..=CLIENTS as u64).collect::<Vec<_>>()));
    b.call("task.create", json!({"task":task("crash")}))?;
    b.interrupt("task.transition", json!({"task_id":"crash","from":"queued","to":"cancelling","reason":"probe","actor":"plugness","expected_epoch":0,"now":1}), 1)?;
    let after = b.call("task.get", json!({"task_id":"crash"}))?;
    c.add(8, Ok((after["state"] == "queued" && after["reason"].is_null()) || (after["state"] == "cancelling" && after["reason"] == "probe")));
    let again = b.call("task.create", json!({"task":task("later-again")}))?;
    let same = b.call("task.create", json!({"task":task("later-again")}))?;
    let mut changed = task("later-again");
    changed["blueprint"] = json!("other");
    c.add(9, Ok(again == same && b.refused("task.create", json!({"task":changed}), "conflict")?));
    let attempt = json!({"attempt_id":"attempt","task_id":"later","session_id":"session","host":"codex","contract_version":1,"fingerprint":"a".repeat(64),"started":3,"ended":null,"outcome":null,"artifact_keys":[]});
    b.call("attempt.create", json!({"attempt":attempt}))?;
    b.call("attempt.create", json!({"attempt":attempt}))?;
    b.call("attempt.update", json!({"attempt_id":"attempt","patch":{"ended":4,"outcome":"submitted","artifact_keys":["k"]}}))?;
    let once = b.refused("attempt.update", json!({"attempt_id":"attempt","patch":{"ended":5,"outcome":"lost"}}), "conflict")?;
    let attempts = b.call("attempt.list", json!({"task_id":"later"}))?;
    c.add(10, Ok(once && attempts["attempts"].as_array().is_some_and(|a| a.len() == 1 && a[0]["outcome"] == "submitted" && a[0]["artifact_keys"] == json!(["k"]))));
    b.restart()?;
    let kept = b.call("task.get", json!({"task_id":"roundtrip"}))?;
    c.add(11, Ok(kept["epoch"] == CLIENTS));
    let advanced = b.call("contract.advance", json!({"task_id":"roundtrip","expected_version":1,"brief_ref":"brief"}))?;
    c.add(12, Ok(advanced["contract_version"] == 2
        && b.refused("contract.advance", json!({"task_id":"roundtrip","expected_version":1,"brief_ref":"brief"}), "conflict")?));
    Ok(())
}
fn step_to(b: &mut Bench<'_>, id: &str, from: &str, to: &str) -> Result<Value, String> {
    if to == "claimed" {
        b.call("task.claim", json!({"task_id":id,"lease_owner":"worker","lease_seconds":100,"max_running":100000,"now":1}))
    } else {
        b.call("task.transition", json!({"task_id":id,"from":from,"to":to,"reason":null,"actor":"plugness","expected_epoch":0,"now":1}))
    }
}

fn queue(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    let worker = format!("worker@{}", b.domain);
    let main = format!("main@{}", b.domain);
    let message = |id: &str| json!({"message_id":id,"from":main,"to":worker,"task_id":"task","type":"question","payload":{"text":id},"chain":[]});
    let ids = |v: &Value| -> Vec<String> {
        v["messages"].as_array().into_iter().flatten().filter_map(|m| m["message_id"].as_str().map(str::to_owned)).collect()
    };
    for id in ["first", "second"] {
        b.call("enqueue", json!({"message":message(id),"max_length":2,"now":0}))?;
    }
    let got = b.call("receive", json!({"to":worker,"max":2,"visibility_seconds":1,"now":0}))?;
    c.add(1, Ok(ids(&got) == ["first", "second"] && got["messages"][0]["payload"]["text"] == "first"));
    let hidden = b.call("receive", json!({"to":worker,"max":2,"visibility_seconds":1,"now":999}))?;
    let back = b.call("receive", json!({"to":worker,"max":2,"visibility_seconds":1,"now":1000}))?;
    c.add(2, Ok(ids(&hidden).is_empty() && ids(&back) == ["first", "second"]));
    b.call("ack", json!({"message_id":"first","now":1001}))?;
    let left = b.call("receive", json!({"to":worker,"max":2,"visibility_seconds":1,"now":5000}))?;
    c.add(3, Ok(ids(&left) == ["second"]));
    b.call("enqueue", json!({"message":message("second"),"max_length":10,"now":5001}))?;
    let count = b.call("length", json!({}))?;
    let number = |v: &Value| v.as_u64().or(v["length"].as_u64());
    c.add(4, Ok(number(&count) == Some(1)));
    c.add(5, b.refused("enqueue", json!({"message":message("third"),"max_length":1,"now":5002}), "queue_full"));
    b.call("dead_letter", json!({"message":message("bad"),"reason":"conformance","now":5003}))?;
    let dead = b.call("dead_list", json!({"limit":10}))?;
    c.add(6, Ok(dead["messages"].as_array().is_some_and(|m| m.iter().any(|m| m["reason"] == "conformance"))));
    let other = b.other.clone();
    let foreign = b.at(&other, "receive", json!({"to":worker,"max":10,"visibility_seconds":1,"now":9000}))?;
    c.add(7, Ok(foreign.map_or(true, |v| ids(&v).is_empty())));
    b.call("enqueue", json!({"message":message("kept"),"max_length":100,"now":9001}))?;
    b.restart()?;
    let kept = b.call("receive", json!({"to":worker,"max":10,"visibility_seconds":1,"now":20000}))?;
    c.add(8, Ok(ids(&kept) == ["second", "kept"]));
    let seen = b.concurrent(2, |_, client, domain| {
        dispatch(client, "QueueStore", domain, "receive", json!({"to":format!("worker@{domain}"),"max":1,"visibility_seconds":60,"now":40000})).unwrap_or_default()
    })?;
    let seen: Vec<_> = seen.iter().flat_map(&ids).collect();
    c.add(9, Ok(seen.len() == seen.iter().collect::<std::collections::BTreeSet<_>>().len() && !seen.is_empty()));
    Ok(())
}

fn record(domain: &str, seq: u64, previous: &str, label: &str) -> Result<Value, String> {
    plugness_ir::trail_record::build(
        &domain.parse().map_err(|_| "domain")?,
        seq,
        &previous.parse().map_err(|_| "the adapter returned an invalid hash")?,
        &plugness_ir::trail_record::Event {
            kind: "decision".into(),
            time: seq as i64,
            session: None,
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: json!({"label":label}),
        },
    )
    .map_err(str::to_owned)
}
fn append(client: &mut Process, domain: &str, label: &str) -> Result<Value, String> {
    for _ in 0..200 {
        let head = dispatch(client, "TrailStore", domain, "head", json!({})).map_err(|e| format!("head failed: {}", e.reason))?;
        let hash = head["hash"].as_str().ok_or("head has no hash")?;
        let next = record(domain, head["seq"].as_u64().ok_or("head has no seq")? + 1, hash, label)?;
        match dispatch(client, "TrailStore", domain, "append", json!({"record":next,"expected_prev_hash":hash})) {
            Ok(value) => return Ok(value),
            Err(error) if error.reason == "conflict" => (),
            Err(error) => return Err(format!("append failed: {}", error.reason)),
        }
    }
    Err("append never succeeded under concurrency".into())
}
fn trail(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    let domain = b.domain.clone();
    let one = append(b.process()?, &domain, "one")?;
    let two = append(b.process()?, &domain, "two")?;
    let read = b.call("read", json!({"from_seq":1,"limit":100}))?;
    let records = read["records"].as_array().ok_or("read has no records")?.clone();
    c.add(1, Ok(records.len() == 2 && one["seq"] == 1 && two["seq"] == 2 && records[0]["payload"]["label"] == "one"));
    c.add(2, Ok(records.len() == 2 && records[1]["prev_hash"] == records[0]["hash"] && records[1]["hash"] == two["hash"]));
    let zero = "0".repeat(64);
    let stale = record(&domain, 3, &zero, "stale")?;
    c.add(3, b.refused("append", json!({"record":stale,"expected_prev_hash":zero}), "conflict"));
    let hash = two["hash"].as_str().ok_or("append has no hash")?.to_owned();
    let cut = record(&domain, 3, &hash, "cut")?;
    b.interrupt("append", json!({"record":cut,"expected_prev_hash":hash}), 1)?;
    let head = b.call("head", json!({}))?;
    let whole = head == two || (head["seq"] == 3 && head["hash"] == cut["hash"]);
    c.add(4, Ok(whole && chain(b)?.is_some()));
    let other = b.other.clone();
    let foreign = b.at(&other, "head", json!({}))?;
    c.add(5, Ok(foreign.is_ok_and(|h| h["seq"] == 0 && h["hash"] == zero)));
    let head = b.call("head", json!({}))?;
    let previous = head["hash"].as_str().ok_or("head has no hash")?;
    let redaction = plugness_ir::trail_record::build(
        &domain.parse().map_err(|_| "domain")?,
        head["seq"].as_u64().ok_or("head has no seq")? + 1,
        &previous.parse().map_err(|_| "hash")?,
        &plugness_ir::trail_record::Event {
            kind: "redaction".into(),
            time: 4,
            session: None,
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: json!({"target_seq":1,"deleted_digest":records[0]["payload_digest"]}),
        },
    )
    .map_err(str::to_owned)?;
    let redacted = match b.try_call("redact", json!({"seq":1,"payload_digest":records[0]["payload_digest"],"redaction_record":redaction}))? {
        Ok(_) => b.call("read", json!({"from_seq":1,"limit":1}))?["records"][0]["payload"].is_null(),
        // A write-once store keeps the body and only records the request.
        Err(error) if error.reason == "unsupported" => {
            b.call("append", json!({"record":redaction,"expected_prev_hash":previous})).is_ok()
        }
        Err(error) => return Err(format!("redact failed: {}", error.reason)),
    };
    c.add(6, Ok(redacted && chain(b)?.is_some()));
    let before = chain(b)?.ok_or("the chain is broken")?;
    let appended = b.concurrent(8, |index, client, domain| append(client, domain, &format!("parallel-{index}")))?;
    for result in &appended {
        if let Err(reason) = result {
            c.add(7, Err(reason.clone()));
            return Ok(());
        }
    }
    c.add(7, Ok(chain(b)? == Some(before + 8)));
    let head = b.call("head", json!({}))?;
    b.restart()?;
    c.add(8, Ok(b.call("head", json!({}))? == head));
    let last = append(b.process()?, &domain, "committed")?;
    b.interrupt("head", json!({}), 1)?;
    c.add(9, Ok(b.call("head", json!({}))? == last));
    Ok(())
}
/// The number of records when their chain is complete and unbroken.
fn chain(b: &mut Bench<'_>) -> Result<Option<usize>, String> {
    let all = b.call("read", json!({"from_seq":1,"limit":1000}))?;
    let all = all["records"].as_array().ok_or("read has no records")?;
    let domain = b.domain.parse().map_err(|_| "domain")?;
    Ok(plugness_ir::trail_record::verify_chain(&domain, all, None)
        .is_ok()
        .then_some(all.len()))
}

fn artifact(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    let sha = |bytes: &[u8]| plugness_ir::canonical::sha256_hex(bytes);
    let key = format!("{}/task/report.txt", b.domain);
    let put = json!({"key":key,"content":"report","sha256":sha(b"report"),"media_type":"text/plain","now":1});
    let first = b.call("put", put.clone())?;
    b.restart()?;
    let got = b.call("get", json!({"key":key}))?;
    let stat = b.call("stat", json!({"key":key}))?;
    c.add(1, Ok(external::content(&got).as_deref() == Some(b"report") && got["sha256"] == sha(b"report") && stat["size"] == 6 && first["key"] == key));
    let mut changed = put.clone();
    changed["content"] = json!("changed");
    changed["sha256"] = json!(sha(b"changed"));
    c.add(2, b.refused("put", changed, "conflict"));
    c.add(3, Ok(b.call("put", put.clone())? == first));
    let mut wrong = put.clone();
    wrong["key"] = json!(format!("{}/task/wrong.txt", b.domain));
    wrong["sha256"] = json!(sha(b"something else"));
    c.add(4, b.refused("put", wrong, "integrity_error"));
    let mut invalid = Ok(true);
    for bad in ["/absolute", "a/../b", "other/task/x.txt"].into_iter().map(str::to_owned).chain([format!("{}/../x/y", b.domain), format!("{}//x", b.domain)]) {
        let mut p = put.clone();
        p["key"] = json!(bad);
        invalid = b.refused("put", p, "invalid_argument");
        if invalid.is_err() {
            break;
        }
    }
    c.add(5, invalid);
    // Larger content arrives as a file that the adapter reads.
    let large = vec![b'x'; 8 * 1024 * 1024];
    let file = b.scratch.join("upload.bin");
    std::fs::write(&file, &large).map_err(|_| "scratch file")?;
    let big = json!({"key":format!("{}/task/large.bin", b.domain),"content_ref":file,"sha256":sha(&large),"media_type":"application/octet-stream","now":1});
    b.interrupt("put", big.clone(), 5)?;
    let partial = match b.try_call("stat", json!({"key":big["key"]}))? {
        Ok(stat) => stat["size"] == large.len(),
        Err(error) => error.reason == "not_found",
    };
    c.add(6, Ok(partial && b.call("put", big)?["size"] == large.len()));
    let other = b.other.clone();
    let foreign = b.at(&other, "get", json!({"key":key}))?;
    c.add(7, Ok(foreign.is_err()));
    let mut second = put.clone();
    second["key"] = json!(format!("{key}@v2"));
    second["content"] = json!("version two");
    second["sha256"] = json!(sha(b"version two"));
    b.call("put", second)?;
    c.add(8, Ok(external::content(&b.call("get", json!({"key":key}))?).as_deref() == Some(b"report")));
    let listed = b.call("list", json!({"prefix":format!("{}/task/report", b.domain),"limit":100}))?;
    c.add(9, Ok(listed["keys"].as_array().is_some_and(|keys| keys.len() == 2)));
    Ok(())
}

fn cache(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    let key = "c".repeat(64);
    let hash = "d".repeat(64);
    let put = |key: &str, hash: &str, ttl: i64, now: i64| json!({"key":key,"value":{"message":"value"},"ttl_seconds":ttl,"now":now,"meta":{"blueprint_hash":hash}});
    b.call("put", put(&key, &hash, 1, 1000))?;
    let hit = b.call("get", json!({"key":key,"now":1999}))?;
    c.add(1, Ok(hit["value"]["message"] == "value" && hit["stored"] == 1000 && hit["expires"] == 2000));
    c.add(2, Ok(b.call("get", json!({"key":key,"now":2000}))?.is_null()));
    b.call("put", put(&key, &hash, 100, 3000))?;
    b.call("put", put(&"e".repeat(64), &"f".repeat(64), 100, 3000))?;
    let purged = b.call("purge", json!({"filter":{"blueprint_hash":hash}}))?;
    c.add(3, Ok(purged["purged"] == 1
        && b.call("get", json!({"key":key,"now":3001}))?.is_null()
        && !b.call("get", json!({"key":"e".repeat(64),"now":3001}))?.is_null()));
    let other = b.other.clone();
    let foreign = b.at(&other, "get", json!({"key":"e".repeat(64),"now":3001}))?;
    c.add(4, Ok(foreign.map_or(true, |v| v.is_null())));
    let mut huge = put(&key, &hash, 1, 1);
    huge["value"] = json!("x".repeat(16 * 1024 * 1024 + 1));
    c.add(5, b.refused("put", huge, "invalid_argument"));
    b.restart()?;
    c.add(6, Ok(b.call("get", json!({"key":"e".repeat(64),"now":3001}))?["value"]["message"] == "value"));
    Ok(())
}

fn secret(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    // Read only: the real Domain of the project is asked, nothing is written.
    let domain = external::project(b.document)
        .and_then(|p| p["domains"][0]["id"].as_str())
        .unwrap_or("default")
        .to_owned();
    let listed = b.at(&domain, "list", json!({}))?.map_err(|e| format!("list failed: {}", e.reason))?;
    let names: Vec<String> = listed["names"]
        .as_array()
        .ok_or("list has no names")?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    let mut value = None;
    match names.first() {
        Some(name) => {
            let one = b.at(&domain, "get", json!({"name":name}))?.map_err(|e| format!("get failed: {}", e.reason))?;
            let two = b.at(&domain, "get", json!({"name":name}))?.map_err(|e| format!("get failed: {}", e.reason))?;
            let exists = b.at(&domain, "exists", json!({"name":name}))?.is_ok_and(|v| v == true || v["exists"] == true);
            c.add(1, Ok(exists && one == two && one["value"].as_str().is_some_and(|v| !v.is_empty()) && !one["version"].is_null()));
            value = one["value"].as_str().map(str::to_owned);
        }
        None => c.add(1, Err("skip: the store lists no secret for this Domain".into())),
    }
    let missing = b.at(&domain, "get", json!({"name":"plugness-conformance-absent"}))?;
    c.add(2, Ok(missing.as_ref().is_err_and(|e| e.reason == "not_found")));
    c.add(3, Ok(listed.as_object().is_some_and(|o| o.len() == 1)
        && value.as_deref().is_none_or(|v| !listed.to_string().contains(v))));
    std::thread::sleep(Duration::from_millis(50));
    let errors = b.process()?.errors();
    c.add(4, Ok(value.as_deref().is_none_or(|v| !errors.contains(v))));
    let foreign = names.first().cloned().unwrap_or_else(|| "plugness-conformance-absent".into());
    let other = b.other.clone();
    let reply = b.at(&other, "get", json!({"name":foreign}))?;
    c.add(5, if reply.is_err_and(|e| e.reason == "not_found") {
        Ok(true)
    } else {
        Err("a secret was returned to a Domain that the store does not know".into())
    });
    let start = Instant::now();
    let error = b.process()?.stalled(Instant::now() + Duration::from_millis(50));
    c.add(6, Ok(error.reason == "timeout" && start.elapsed() < Duration::from_secs(5)));
    Ok(())
}

fn index(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    let source = json!({"file":"docs/a.txt","content_ref":"alpha beta\nalpha gamma\nlast","doc_version":"v1"});
    let built = b.call("build", json!({"index_version":1,"sources":[source],"params":{"max_lines":2,"overlap_lines":1}}))?;
    let query = |text: &str, k: u64| json!({"index_version":1,"query":text,"k":k,"params":{}});
    let first = b.call("search", query("alpha", 5))?;
    let hits = first["hits"].as_array().ok_or("search has no hits")?.clone();
    let shaped = |h: &Value| {
        ["doc_id", "doc_version", "chunk_id", "file", "snippet"].iter().all(|k| h[*k].is_string()) && h["score"].is_i64()
    };
    c.add(1, Ok(built["documents"] == 1 && built["chunks"].as_u64().is_some_and(|n| n >= 1) && !hits.is_empty() && hits.iter().all(shaped)));
    c.add(2, Ok(b.call("search", query("alpha", 5))? == first));
    b.call("build", json!({"index_version":2,"sources":[{"file":"docs/a.txt","content_ref":"changed","doc_version":"v2"}],"params":{}}))?;
    let twice = b.refused("build", json!({"index_version":2,"sources":[],"params":{}}), "conflict")?;
    b.restart()?;
    let versions = b.call("versions", json!({}))?;
    c.add(3, Ok(twice && b.call("search", query("alpha", 5))? == first && versions["index_versions"].as_array().is_some_and(|v| v.len() == 2)));
    c.add(4, Ok(hits.iter().all(|h| {
        let (from, to) = (h["line_start"].as_i64().unwrap_or(0), h["line_end"].as_i64().unwrap_or(99));
        from >= 1 && from <= to && to <= 3
    })));
    c.add(5, Ok(b.call("search", query("zzqqxxunknownword", 5))?["hits"].is_array()));
    c.add(6, Ok(b.call("search", query("alpha", 1))?["hits"].as_array().is_some_and(|h| h.len() == 1)));
    let other = b.other.clone();
    let foreign = b.at(&other, "search", query("alpha", 5))?;
    c.add(7, Ok(foreign.is_err_and(|e| e.reason == "not_found")));
    c.add(8, Ok(b.try_call("search", query("\" alpha + * : ( ) OR NOT", 5))?.is_ok()));
    b.call("drop", json!({"index_version":2}))?;
    Ok(())
}

fn metrics(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    let domain = b.domain.clone();
    let point = json!({"name":"plugness.cost","unit":"micro_usd","value":42,"labels":{"domain":domain,"blueprint":"worker","session":"s1"},"time":1});
    let emitted = b.call("emit", json!({"points":[point],"now":1}))?;
    b.restart()?;
    b.call("flush", json!({}))?;
    c.add(1, Ok(emitted["accepted"] == 1));
    let can_query = b.process()?.handshake()["capabilities"].as_array().is_some_and(|a| a.iter().any(|v| v == "query"));
    if can_query {
        let recent = b.call("recent", json!({"name":"plugness.cost","window_seconds":60,"labels":{},"now":2}))?;
        c.add(2, Ok(recent["points"][0]["labels"]["session"] == "s1"));
    } else {
        c.add(2, Err("skip: the adapter does not declare the capability query".into()));
    }
    let mut unknown = point.clone();
    unknown["name"] = json!("unknown");
    c.add(3, b.refused("emit", json!({"points":[unknown],"now":1}), "invalid_argument"));
    let start = Instant::now();
    let error = b.process()?.stalled(Instant::now() + Duration::from_millis(50));
    c.add(4, Ok(error.reason == "timeout" && start.elapsed() < Duration::from_secs(5)));
    // The core itself opens no connection for this backend.
    c.add(5, Ok(b.call("emit", json!({"points":[],"now":1}))?["accepted"] == 0));
    Ok(())
}

fn notifier(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    let note = |id: &str| json!({"notification":{"id":id,"kind":"approval_request","session":"session","summary":"Conformance test. Please ignore.","expires":99999,"ref":"A-1"}});
    let first = b.call("notify", note("conformance-1"))?;
    c.add(1, Ok(first["delivered"] == true && first["detail"].is_string()));
    b.restart()?;
    c.add(2, Ok(b.call("notify", note("conformance-1"))?["delivered"] == true));
    let broken = b.try_call("notify", json!({"notification":{"id":"conformance-2"}}))?;
    c.add(3, Ok(broken.map_or(true, |v| v["delivered"] == false)));
    c.add(4, Ok(b.process()?.handshake()["interface"] == "Notifier"));
    c.add(5, Ok(!b.process()?.errors().contains("Please ignore")));
    Ok(())
}

fn live_write(domain: &str, revision: u64, expected: u64) -> Result<Value, String> {
    let on = revision % 2 == 1;
    let values = json!({"control.pause":on});
    Ok(json!({"scope":"domain","id":domain,"expected_revision":expected,"values":values,"history_entry":{"rev":revision,"time":revision,"scope":{"domain":domain,"session":null},"actor":"operator","op":"set","keys":{"control.pause":{"before":null,"after":on}},"approval_id":null,"file_sha256":plugness_ir::canonical::hash(&values).map_err(|_| "digest")?}}))
}
fn live(b: &mut Bench<'_>, c: &mut Cases) -> Result<(), String> {
    let domain = b.domain.clone();
    let target = json!({"scope":"domain","id":domain});
    let empty = b.call("read", target.clone())?;
    b.call("write", live_write(&domain, 1, 0)?)?;
    let read = b.call("read", target.clone())?;
    let revision = b.call("revision", target.clone())?;
    c.add(1, Ok(empty["revision"] == 0 && read["revision"] == 1 && read["values"]["control.pause"] == true
        && (revision == 1 || revision["revision"] == 1)));
    c.add(2, b.refused("write", live_write(&domain, 2, 0)?, "conflict"));
    let mut writer = b.spawn()?;
    let (send, receive) = std::sync::mpsc::sync_channel::<()>(0);
    let own = domain.clone();
    let worker = std::thread::spawn(move || -> Result<(), String> {
        for revision in 2..=20 {
            receive.recv().map_err(|_| "reader ended")?;
            dispatch(&mut writer, "LiveStore", &own, "write", live_write(&own, revision, revision - 1)?)
                .map_err(|e| format!("write failed: {}", e.reason))?;
        }
        Ok(())
    });
    let mut whole = true;
    let mut last = 0;
    for step in 0..190 {
        if step % 10 == 0 {
            whole &= send.send(()).is_ok();
        }
        let value = b.call("read", target.clone())?;
        let revision = value["revision"].as_u64().unwrap_or(0);
        whole &= revision >= last.max(1) && value["values"]["control.pause"] == json!(revision % 2 == 1);
        last = revision;
    }
    let written = worker.join().map_err(|_| "writer ended")?;
    c.add(3, written.map(|()| whole));
    b.interrupt("write", live_write(&domain, 21, 20)?, 1)?;
    b.call("recover", json!({}))?;
    let after = b.call("read", target.clone())?;
    let rev = after["revision"].as_u64().unwrap_or(0);
    c.add(4, Ok(matches!(rev, 20 | 21) && after["values"]["control.pause"] == json!(rev % 2 == 1)));
    if rev == 20 {
        b.call("write", live_write(&domain, 21, 20)?)?;
    }
    let history = b.call("history_read", json!({"from_revision":1,"limit":100}))?;
    let entries = history["entries"].as_array().ok_or("history_read has no entries")?;
    c.add(5, Ok(entries.len() == 21 && entries.iter().enumerate().all(|(i, e)| e["rev"] == i as u64 + 1)));
    // Damage to the adapter's own storage cannot be staged from outside; a
    // document that does not match its history must be refused instead.
    let mut wrong = live_write(&domain, 22, 21)?;
    wrong["history_entry"]["rev"] = json!(5);
    let refused = b.try_call("write", wrong)?;
    c.add(6, Ok(refused.is_err() && b.call("read", target.clone())?["revision"] == 21));
    let won = b.concurrent(2, |_, client, domain| {
        live_write(domain, 22, 21).is_ok_and(|p| dispatch(client, "LiveStore", domain, "write", p).is_ok())
    })?;
    c.add(7, Ok(won.iter().filter(|w| **w).count() == 1));
    let other = b.other.clone();
    let foreign = b.at(&other, "read", json!({"scope":"domain","id":other}))?;
    c.add(8, Ok(foreign.is_ok_and(|v| v["revision"] == 0)));
    Ok(())
}
