//! Marker-bound subprocess fault injection for the shipped backend test command.
use serde_json::{Value, json};
use std::{
    io::{BufRead, Write},
    path::Path,
    time::{Duration, Instant},
};
pub(crate) fn marker(root: &Path) -> Result<(), &'static str> {
    let bytes = crate::backend_suite::executable_hash()?;
    crate::private_state::write(&root.join("backend-fault.marker"), bytes.as_bytes(), true)
        .map_err(|_| "fault_marker")
}
pub fn worker(root: &Path, operation: &str) -> Result<(), &'static str> {
    let root = plugness_platform::DirectoryBinding::open(root).map_err(|_| "fault_root")?;
    let root = root.path();
    if root
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        != Some("backend-scratch")
        || root
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| s.parse::<plugness_types::Sha256>().is_err())
    {
        return Err("fault_root");
    }
    let marker =
        std::fs::read_to_string(root.join("backend-fault.marker")).map_err(|_| "fault_marker")?;
    if marker != crate::backend_suite::executable_hash()? {
        return Err("fault_marker");
    }
    let domain = "conformance".parse().unwrap();
    if operation == "trail-hold" {
        let mut store = crate::backend_suite::store(root)?;
        let tx = store
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| "fault_transaction")?;
        let (seq, previous): (u64, String) = tx
            .query_row(
                "SELECT seq,hash FROM trail WHERE domain='conformance' ORDER BY seq DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or((0, "0".repeat(64)));
        let record = record(seq + 1, &previous, "fault")?;
        crate::backend_trail::append(&tx, &domain, &record, &previous)
            .map_err(|_| "fault_append")?;
        ready("READY");
        park();
    } else if operation == "trail-committed" {
        let mut adapter = crate::backend_suite::factory(root, "TrailStore")?;
        let h = crate::backend_suite::call(adapter.as_mut(), "head", json!({}))
            .map_err(|_| "fault_head")?;
        let previous = h["hash"].as_str().ok_or("fault_head")?;
        let record = record(
            h["seq"].as_u64().ok_or("fault_head")? + 1,
            previous,
            "committed",
        )?;
        crate::backend_suite::call(
            adapter.as_mut(),
            "append",
            json!({"record":record,"expected_prev_hash":previous}),
        )
        .map_err(|_| "fault_append")?;
        ready("READY");
        park();
    } else if operation == "live-write" {
        let mut adapter = crate::backend_suite::factory(root, "LiveStore")?;
        ready("READY");
        let _ = crate::backend_suite::call(
            adapter.as_mut(),
            "write",
            crate::backend_live_suite::write(23, 22),
        );
        park();
    } else if operation == "artifact-put" {
        let mut adapter = crate::backend_suite::factory(root, "ArtifactStore")?;
        let content = "x".repeat(8 * 1024 * 1024);
        let hash = plugness_ir::canonical::sha256_hex(content.as_bytes());
        ready("READY");
        let _ = crate::backend_suite::call(
            adapter.as_mut(),
            "put",
            json!({"key":"conformance/artifact-fixture/fault.txt","content":content,"sha256":hash,"media_type":"text/plain","now":1}),
        );
        park();
    } else {
        return Err("fault_operation");
    }
    Ok(())
}
fn ready(text: &str) {
    println!("{text}");
    let _ = std::io::stdout().flush();
}
fn park() {
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}
pub(crate) fn record(seq: u64, previous: &str, label: &str) -> Result<Value, &'static str> {
    plugness_ir::trail_record::build(
        &"conformance".parse().unwrap(),
        seq,
        &previous.parse().map_err(|_| "fault_hash")?,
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
}
pub(crate) fn kill(root: &Path, operation: &str) -> bool {
    let execute = || -> Result<(), &'static str> {
        marker(root)?;
        let executable = std::env::current_exe().map_err(|_| "fault_executable")?;
        let env = ["SystemRoot", "WINDIR", "TEMP", "TMP"]
            .into_iter()
            .filter_map(|k| std::env::var_os(k).map(|v| (k.into(), v)))
            .collect::<Vec<_>>();
        let mut child = plugness_platform::ContainedChild::spawn_with_args(
            &executable,
            &[
                "--internal-backend-conformance".into(),
                root.as_os_str().to_owned(),
                operation.into(),
            ],
            // The worker addresses the validated scratch directory by its
            // absolute argument. Do not make a deeply nested fixture its cwd:
            // Windows process creation limits cwd even when file APIs support
            // the same long absolute paths.
            executable.parent().ok_or("fault_executable")?,
            &env,
        )
        .map_err(|_| "fault_spawn")?;
        drop(child.stdin.take());
        let output = child.stdout.take().ok_or("fault_stdout")?;
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut line = String::new();
            let _ = std::io::BufReader::new(output).read_line(&mut line);
            let _ = send.send(line);
        });
        let ready = receive
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "fault_timeout")?;
        if ready.trim() != "READY" {
            return Err("fault_worker_not_ready");
        }
        if matches!(operation, "artifact-put" | "live-write") {
            std::thread::sleep(Duration::from_millis(5));
        }
        child.kill().map_err(|_| "fault_kill")?;
        let deadline = Instant::now() + Duration::from_secs(2);
        while child.try_wait().map_err(|_| "fault_wait")?.is_none() {
            if Instant::now() >= deadline {
                return Err("fault_wait");
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    };
    execute().is_ok()
}
