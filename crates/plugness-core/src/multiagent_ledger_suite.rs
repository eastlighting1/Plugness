//! Actual LedgerStore conformance, including concurrent native SQLite clients
//! and an optional shipped-executable process-kill probe.
use super::*;
use crate::{backend, backend_ledger::Ledger};
use std::{
    io::{BufRead, Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};
fn open(root: &Path) -> Result<Ledger, String> {
    Ok(Ledger {
        store: Store::open(root, &"conformance".parse().unwrap(), Default::default())
            .map_err(|e| format!("{e:?}"))?,
    })
}
fn call(l: &mut Ledger, op: &str, mut p: Value) -> Result<Value, String> {
    p["domain"] = json!("conformance");
    backend::dispatch(l, &format!("LedgerStore.{op}"), &p).map_err(|e| format!("{e:?}"))
}
fn input(id: &str) -> Value {
    json!({"task_id":id,"parent_task_id":null,"blueprint":"worker","contract_version":1,"state":"queued","reason":null,"epoch":0,"lease_owner":null,"lease_expires":null,"attempt_count":0,"created":0,"updated":0,"origin":"plugness","not_before":0,"waiting_deadline":null})
}
fn check(v: bool, why: &str) -> Result<(), String> {
    if v { Ok(()) } else { Err(why.into()) }
}
fn concurrent(root: &Path, op: &str, params: Value) -> Result<Vec<Result<Value, String>>, String> {
    let handles = (0..16)
        .map(|index| {
            let root = root.to_path_buf();
            let op = op.to_owned();
            let mut params = params.clone();
            if op == "task.claim" {
                params["lease_owner"] = json!(format!("worker{index}"));
            }
            if op == "handle.cas" {
                params["new"] = json!(format!("session{index}"));
            }
            std::thread::spawn(move || {
                let mut l = open(&root)?;
                call(&mut l, &op, params)
            })
        })
        .collect::<Vec<_>>();
    handles
        .into_iter()
        .map(|h| h.join().map_err(|_| "worker panic".into()))
        .collect()
}
/// Internal binary entry. A random marker is created only by the scratch suite;
/// the worker cannot operate on arbitrary projects merely by passing a path.
pub fn crash_worker(root: &Path, nonce: &str) -> Result<(), String> {
    let dir = plugness_platform::DirectoryBinding::open(root).map_err(|e| e.to_string())?;
    let mut marker = dir
        .open_source_file(".ledger-conformance")
        .map_err(|e| e.to_string())?;
    let mut text = String::new();
    std::io::Read::take(&mut marker, 129)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if nonce.len() != 36 || text != nonce {
        return Err("invalid conformance marker".into());
    }
    let mut l = open(root)?;
    let tx = l
        .store
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    tx.execute("UPDATE tasks SET state='cancelling',updated=1 WHERE domain='conformance' AND task_id='crash-probe' AND state='queued'",[]).map_err(|e|e.to_string())?;
    println!("ledger-transaction-ready");
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    let mut input = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut input)
        .map_err(|e| e.to_string())?;
    // The parent kills this process while the writer transaction is open. EOF is
    // an abort, never an instruction to commit.
    drop(tx);
    Ok(())
}
pub fn ledger_conformance(root: &Path, executable: Option<&Path>) -> Value {
    let mut passed = Vec::new();
    let result = (|| -> Result<(), String> {
        let mut l = open(root)?;
        let first = call(&mut l, "task.create", json!({"task":input("roundtrip")}))?;
        check(
            call(&mut l, "task.get", json!({"task_id":"roundtrip"}))? == first,
            "create/get",
        )?;
        passed.push("BT-LDG-01");
        check(
            backend::dispatch(
                &mut l,
                "LedgerStore.task.get",
                &json!({"domain":"other","task_id":"roundtrip"}),
            )
            .is_err(),
            "domain",
        )?;
        passed.push("BT-LDG-02");
        check(
            call(&mut l, "task.create", json!({"task":input("roundtrip")}))? == first,
            "idempotency",
        )?;
        let mut changed = input("roundtrip");
        changed["blueprint"] = json!("other");
        check(
            call(&mut l, "task.create", json!({"task":changed})).is_err(),
            "create conflict",
        )?;
        passed.push("BT-LDG-09");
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
        for from in states {
            for to in states {
                let id = format!("pair-{from}-{to}");
                call(&mut l, "task.create", json!({"task":input(&id)}))?;
                l.store
                    .connection
                    .execute(
                        "UPDATE tasks SET state=?1 WHERE domain='conformance' AND task_id=?2",
                        params![from, id],
                    )
                    .map_err(|e| e.to_string())?;
                let valid = crate::backend_ledger::PAIRS
                    .iter()
                    .any(|(a, b, _)| *a == from && *b == to);
                let actual = call(
                    &mut l,
                    "task.transition",
                    json!({"task_id":id,"from":from,"to":to,"reason":null,"actor":"plugness","expected_epoch":0,"now":1}),
                );
                check(actual.is_ok() == valid, &format!("pair {from}->{to}"))?;
            }
        }
        passed.push("BT-LDG-03");
        call(&mut l, "task.create", json!({"task":input("claim")}))?;
        let claims = concurrent(
            root,
            "task.claim",
            json!({"task_id":"claim","lease_owner":"worker","lease_seconds":1,"max_running":1000,"now":2}),
        )?;
        check(
            claims.iter().filter(|r| r.is_ok()).count() == 1,
            "single claim winner",
        )?;
        passed.push("BT-LDG-04");
        call(&mut l, "task.create", json!({"task":input("later")}))?;
        call(
            &mut l,
            "task.claim",
            json!({"task_id":"later","lease_owner":"worker","lease_seconds":10,"max_running":1000,"now":2}),
        )?;
        let expired = call(&mut l, "lease.expire", json!({"now":1002}))?;
        check(expired["task_ids"] == json!(["claim"]), "lease boundary")?;
        passed.push("BT-LDG-05");
        let handles = concurrent(
            root,
            "handle.cas",
            json!({"handle":"worker@conformance","expected":null,"new":"session","now":3}),
        )?;
        check(
            handles.iter().filter(|r| r.is_ok()).count() == 1,
            "single handle winner",
        )?;
        passed.push("BT-LDG-06");
        let epochs = concurrent(root, "epoch.bump", json!({"root_task_id":"roundtrip"}))?;
        let mut values = epochs
            .into_iter()
            .map(|v| v.map(|v| v["epoch"].as_u64().unwrap_or(0)))
            .collect::<Result<Vec<_>, _>>()?;
        values.sort();
        check(values == (1..=16).collect::<Vec<_>>(), "monotonic epoch")?;
        passed.push("BT-LDG-07");
        let advanced = call(
            &mut l,
            "contract.advance",
            json!({"task_id":"roundtrip","expected_version":1,"brief_ref":"brief"}),
        )?;
        check(advanced["contract_version"] == 2, "contract increment")?;
        check(
            call(
                &mut l,
                "contract.advance",
                json!({"task_id":"roundtrip","expected_version":1,"brief_ref":"brief"}),
            )
            .is_err(),
            "contract CAS",
        )?;
        passed.push("BT-LDG-12");
        call(
            &mut l,
            "attempt.create",
            json!({"attempt":{"attempt_id":"attempt","task_id":"later","session_id":"session","host":"codex","contract_version":1,"fingerprint":"a".repeat(64),"started":3,"ended":null,"outcome":null}}),
        )?;
        call(
            &mut l,
            "attempt.update",
            json!({"attempt_id":"attempt","patch":{"ended":4,"outcome":"submitted"}}),
        )?;
        check(
            call(
                &mut l,
                "attempt.update",
                json!({"attempt_id":"attempt","patch":{"ended":5,"outcome":"lost"}}),
            )
            .is_err(),
            "write once",
        )?;
        passed.push("BT-LDG-10");
        drop(l);
        let mut l = open(root)?;
        check(
            call(&mut l, "task.get", json!({"task_id":"roundtrip"}))?["epoch"] == 16,
            "restart",
        )?;
        passed.push("BT-LDG-11");
        let executable = executable.ok_or("BT-LDG-08 requires the built product executable")?;
        call(&mut l, "task.create", json!({"task":input("crash-probe")}))?;
        let nonce = uuid().map_err(|e| format!("{e:?}"))?;
        std::fs::write(root.join(".ledger-conformance"), &nonce).map_err(|e| e.to_string())?;
        let mut child = Command::new(executable)
            .arg("--internal-ledger-conformance-hold")
            .arg(root)
            .arg(&nonce)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let out = child.stdout.take().ok_or("missing worker pipe")?;
        let (send, recv) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut line = String::new();
            let result = std::io::BufReader::new(out)
                .read_line(&mut line)
                .map(|_| line);
            let _ = send.send(result);
        });
        let ready = recv
            .recv_timeout(Duration::from_secs(10))
            .ok()
            .and_then(Result::ok)
            .is_some_and(|line| line.trim() == "ledger-transaction-ready");
        let _ = child.kill();
        let status = child.wait().map_err(|e| e.to_string())?;
        let _ = reader.join();
        check(
            ready && !status.success(),
            "worker was killed inside transaction",
        )?;
        check(
            call(&mut l, "task.get", json!({"task_id":"crash-probe"}))?["state"] == "queued",
            "kill rollback",
        )?;
        passed.push("BT-LDG-08");
        Ok(())
    })();
    passed.sort();
    match result {
        Ok(()) => json!({"ok":true,"interface":"LedgerStore","cases":passed}),
        Err(reason) => json!({"ok":false,"interface":"LedgerStore","cases":passed,"reason":reason}),
    }
}
