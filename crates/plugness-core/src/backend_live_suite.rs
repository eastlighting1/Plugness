//! LiveStore runtime conformance over an isolated project directory.
use crate::backend_suite::{call, factory, row};
use serde_json::{Value, json};
use std::path::Path;
pub(crate) fn write(revision: u64, expected: u64) -> Value {
    let values = json!({"control.pause":revision%2==1});
    json!({"scope":"domain","id":"conformance","expected_revision":expected,"values":values,"history_entry":{"rev":revision,"time":revision,"scope":{"domain":"conformance","session":null},"actor":"operator","op":"set","keys":{"control.pause":{"before":null,"after":revision%2==1}},"approval_id":null,"file_sha256":plugness_ir::canonical::hash(&values).unwrap()}})
}
pub fn conformance(root: &Path) -> Vec<Value> {
    let execute = || -> Result<Vec<Value>, String> {
        let mut a = factory(root, "LiveStore").map_err(str::to_string)?;
        let target = json!({"scope":"domain","id":"conformance"});
        let first = call(a.as_mut(), "write", write(1, 0)).is_ok()
            && call(a.as_mut(), "read", target.clone())
                .is_ok_and(|v| v["revision"] == 1 && v["values"]["control.pause"] == true);
        let stale = call(a.as_mut(), "write", write(2, 0)).is_err_and(|e| e.reason == "conflict");
        drop(a);
        // Rendezvous before each write so a fast writer cannot finish the
        // entire run before the reader starts, or monopolize the file lock.
        let mut a = factory(root, "LiveStore").map_err(str::to_string)?;
        let (start, next) = std::sync::mpsc::sync_channel::<()>(0);
        let path = root.to_path_buf();
        let writer = std::thread::spawn(move || -> Result<(), String> {
            let mut a = factory(&path, "LiveStore").map_err(str::to_string)?;
            for revision in 2..=20 {
                next.recv().map_err(|_| "reader stopped".to_string())?;
                call(a.as_mut(), "write", write(revision, revision - 1))
                    .map_err(|e| e.reason.to_string())?;
            }
            Ok(())
        });
        let mut monotone = 0;
        let mut complete = true;
        for index in 0..1000 {
            // Launch revisions 2 through 20 at reads 0, 50, ..., 900.
            if index % 50 == 0 && index < 950 && start.send(()).is_err() {
                complete = false;
                break;
            }
            match call(a.as_mut(), "read", target.clone()) {
                Ok(v) => {
                    let rev = v["revision"].as_u64().unwrap_or(0);
                    complete &=
                        rev > 0 && rev >= monotone && v["values"]["control.pause"] == json!(rev % 2 == 1);
                    monotone = rev;
                }
                Err(_) => complete = false,
            }
        }
        let writes = writer.join().is_ok_and(|r| r.is_ok());
        let history = call(
            a.as_mut(),
            "history_read",
            json!({"from_revision":0,"limit":100}),
        )
        .map_err(|e| e.reason.to_string())?;
        let entries = history["entries"].as_array().ok_or("history")?;
        let gapfree = entries.len() == 20
            && entries
                .iter()
                .enumerate()
                .all(|(i, v)| v["rev"] == json!(i + 1));
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let jobs = (0..2)
            .map(|_| {
                let path = root.to_path_buf();
                let b = barrier.clone();
                std::thread::spawn(move || {
                    let mut a = factory(&path, "LiveStore").unwrap();
                    b.wait();
                    call(a.as_mut(), "write", write(21, 20)).is_ok()
                })
            })
            .collect::<Vec<_>>();
        let winners = jobs
            .into_iter()
            .filter_map(|h| h.join().ok())
            .filter(|v| *v)
            .count();
        let held = std::fs::File::open(root.join(".plugness/live/domain/conformance.yaml"))
            .map_err(|e| e.to_string())?;
        let sharing = call(a.as_mut(), "write", write(22, 21)).is_ok();
        drop(held);
        drop(a);
        let killed = crate::backend_fault::kill(root, "live-write");
        let mut a = factory(root, "LiveStore").map_err(str::to_string)?;
        let recovered = call(a.as_mut(), "recover", json!({})).is_ok()
            && call(a.as_mut(), "read", target.clone())
                .is_ok_and(|v| matches!(v["revision"].as_u64(), Some(22 | 23)));
        let directory =
            plugness_platform::PrivateDirectory::open(&root.join(".plugness/live/domain"))
                .map_err(|e| e.to_string())?;
        directory
            .replace_file("conformance.yaml", b"corrupt: [")
            .map_err(|e| e.to_string())?;
        let corrupt =
            call(a.as_mut(), "read", target).is_err_and(|e| e.reason == "integrity_error");
        Ok([
            first,
            stale,
            complete && writes,
            killed && recovered,
            gapfree,
            corrupt,
            winners == 1,
            sharing,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, v)| row(&format!("BT-LIV-{:02}", i + 1), v))
        .collect())
    };
    execute().unwrap_or_else(|message| {
        vec![json!({"id":"BT-LIV-setup","result":"fail","message":message})]
    })
}
