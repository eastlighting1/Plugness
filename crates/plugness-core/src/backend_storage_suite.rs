//! Executable Trail/Artifact interface cases, including real killed writers.
use crate::backend_suite::{call, factory, row, store};
use serde_json::{Value, json};
use std::path::Path;
fn append(a: &mut dyn crate::backend::Adapter, label: &str) -> Result<Value, String> {
    for _ in 0..100 {
        let h = call(a, "head", json!({})).map_err(|e| e.reason.to_string())?;
        let p = h["hash"].as_str().ok_or("head")?;
        let r = crate::backend_fault::record(h["seq"].as_u64().ok_or("head")? + 1, p, label)
            .map_err(str::to_string)?;
        match call(a, "append", json!({"record":r,"expected_prev_hash":p})) {
            Ok(v) => return Ok(v),
            Err(e) if e.reason == "conflict" => continue,
            Err(e) => return Err(e.reason.into()),
        }
    }
    Err("retry_exhausted".into())
}
pub fn trail(root: &Path) -> Vec<Value> {
    let run = || -> Result<Vec<Value>, String> {
        let mut a = factory(root, "TrailStore").map_err(str::to_string)?;
        let one = append(a.as_mut(), "one")?;
        let two = append(a.as_mut(), "two")?;
        let read = call(a.as_mut(), "read", json!({"from_seq":1,"limit":100}))
            .map_err(|e| e.reason.to_string())?;
        let records = read["records"].as_array().ok_or("records")?;
        let ordered = records.len() == 2 && one["seq"] == 1 && two["seq"] == 2;
        let continuity = records[1]["prev_hash"] == records[0]["hash"];
        let old = crate::backend_fault::record(
            3,
            "0000000000000000000000000000000000000000000000000000000000000000",
            "stale",
        )
        .map_err(str::to_string)?;
        let stale = call(
            a.as_mut(),
            "append",
            json!({"record":old,"expected_prev_hash":"0".repeat(64)}),
        )
        .is_err_and(|e| e.reason == "conflict");
        drop(a);
        let killed = crate::backend_fault::kill(root, "trail-hold");
        let mut a = factory(root, "TrailStore").map_err(str::to_string)?;
        let atomic = killed && call(a.as_mut(), "head", json!({})).is_ok_and(|v| v == two);
        let mut other = crate::backend_trail::Trail {
            store: crate::sqlite_store::Store::open(
                root,
                &"other".parse().unwrap(),
                Default::default(),
            )
            .map_err(|_| "other store")?,
        };
        let isolation =
            crate::backend::dispatch(&mut other, "TrailStore.head", &json!({"domain":"other"}))
                .is_ok_and(|v| v["seq"] == 0);
        let previous = two["hash"].as_str().ok_or("hash")?;
        let redaction = plugness_ir::trail_record::build(
            &"conformance".parse().unwrap(),
            3,
            &previous.parse().map_err(|_| "hash")?,
            &plugness_ir::trail_record::Event {
                kind: "redaction".into(),
                time: 3,
                session: None,
                task: None,
                attempt: None,
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"target_seq":1,"deleted_digest":records[0]["payload_digest"]}),
            },
        )
        .map_err(str::to_string)?;
        let redacted=call(a.as_mut(),"redact",json!({"seq":1,"payload_digest":records[0]["payload_digest"],"redaction_record":redaction})).is_ok();
        drop(a);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        let handles = (0..8)
            .map(|i| {
                let root = root.to_owned();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let mut a = factory(&root, "TrailStore").map_err(str::to_string)?;
                    barrier.wait();
                    append(a.as_mut(), &format!("parallel-{i}"))
                })
            })
            .collect::<Vec<_>>();
        let concurrent = handles
            .into_iter()
            .all(|h| h.join().is_ok_and(|r| r.is_ok()));
        let mut a = factory(root, "TrailStore").map_err(str::to_string)?;
        let before = call(a.as_mut(), "head", json!({})).map_err(|e| e.reason.to_string())?;
        drop(a);
        let committed = crate::backend_fault::kill(root, "trail-committed");
        let mut a = factory(root, "TrailStore").map_err(str::to_string)?;
        let after = call(a.as_mut(), "head", json!({})).map_err(|e| e.reason.to_string())?;
        let all = call(a.as_mut(), "read", json!({"from_seq":1,"limit":100}))
            .map_err(|e| e.reason.to_string())?;
        let all = all["records"].as_array().ok_or("records")?;
        let chain =
            plugness_ir::trail_record::verify_chain(&"conformance".parse().unwrap(), all, None)
                .is_ok();
        Ok([
            ordered,
            continuity,
            stale,
            atomic && chain,
            isolation,
            redacted && chain,
            concurrent && all.len() == 12,
            after["seq"].as_u64() == before["seq"].as_u64().map(|n| n + 1),
            committed && chain,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, v)| row(&format!("BT-TRL-{:02}", i + 1), v))
        .collect())
    };
    run().unwrap_or_else(|reason| {
        vec![json!({"id":"BT-TRL-setup","result":"fail","message":reason})]
    })
}
pub(crate) fn artifact_seed(root: &Path) -> Result<(), &'static str> {
    let s = store(root)?;
    s.connection.execute("INSERT OR IGNORE INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('conformance','artifact-fixture','worker','checking',0,0,'plugness')",[]).map_err(|_|"fixture_task")?;
    s.connection.execute("INSERT OR IGNORE INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started) VALUES('conformance','artifact-attempt','artifact-fixture',1,'artifact-session','codex','fixture',0)",[]).map_err(|_|"fixture_attempt")?;
    Ok(())
}
pub fn artifact(root: &Path) -> Vec<Value> {
    let run = || -> Result<Vec<Value>, String> {
        artifact_seed(root).map_err(str::to_string)?;
        let mut a = factory(root, "ArtifactStore").map_err(str::to_string)?;
        let key = "conformance/artifact-fixture/report.txt";
        let hash = plugness_ir::canonical::sha256_hex(b"report");
        let p =
            json!({"key":key,"content":"report","sha256":hash,"media_type":"text/plain","now":1});
        let first = call(a.as_mut(), "put", p.clone()).map_err(|e| e.reason.to_string())?;
        let round = call(a.as_mut(), "get", json!({"key":key}))
            .is_ok_and(|v| v["sha256"] == hash && v["content"] == json!(b"report"));
        let duplicate = call(a.as_mut(), "put", p.clone()).is_ok_and(|v| v == first);
        let mut changed = p.clone();
        changed["content"] = json!("changed");
        changed["sha256"] = json!(plugness_ir::canonical::sha256_hex(b"changed"));
        let conflict = call(a.as_mut(), "put", changed).is_err_and(|e| e.reason == "conflict");
        let invalid = [
            "/absolute",
            "conformance/../escape",
            "other/artifact-fixture/report.txt",
            "conformance/artifact-fixture/CON",
        ]
        .into_iter()
        .all(|key| {
            let mut p = p.clone();
            p["key"] = json!(key);
            call(a.as_mut(), "put", p).is_err()
        });
        let isolation = crate::backend::dispatch(
            a.as_mut(),
            "ArtifactStore.get",
            &json!({"domain":"other","key":key}),
        )
        .is_err();
        let mut second = p.clone();
        second["key"] = json!(format!("{key}@v2"));
        let version = call(a.as_mut(), "put", second).is_ok();
        let listed = call(
            a.as_mut(),
            "list",
            json!({"prefix":"conformance/artifact-fixture/","limit":100}),
        )
        .is_ok_and(|v| v["keys"].as_array().is_some_and(|keys| keys.len() == 2));
        drop(a);
        let killed = crate::backend_fault::kill(root, "artifact-put");
        let mut a = factory(root, "ArtifactStore").map_err(str::to_string)?;
        let atomic = killed
            && match call(
                a.as_mut(),
                "get",
                json!({"key":"conformance/artifact-fixture/fault.txt"}),
            ) {
                Ok(v) => v["size"] == 8 * 1024 * 1024,
                Err(e) => e.reason == "not_found",
            };
        let location = first["location"].as_str().ok_or("artifact_location")?;
        // Only the exact object produced inside this isolated scratch store is corrupted.
        let file = root.join(location);
        plugness_platform::restrict_owned_path(&file, false).map_err(|_| "fixture_permissions")?;
        let mut permissions = std::fs::metadata(&file)
            .map_err(|_| "fixture_file")?
            .permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(&file, permissions).map_err(|_| "fixture_permissions")?;
        std::fs::write(file, b"corrupt").map_err(|_| "fixture_write")?;
        let corrupt = call(a.as_mut(), "get", json!({"key":key}))
            .is_err_and(|e| e.reason == "integrity_error");
        Ok([
            round, conflict, duplicate, corrupt, invalid, atomic, isolation, version, listed,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, v)| row(&format!("BT-ART-{:02}", i + 1), v))
        .collect())
    };
    run().unwrap_or_else(|reason| {
        vec![json!({"id":"BT-ART-setup","result":"fail","message":reason})]
    })
}
