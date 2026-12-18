//! Start a session in a process of its own, for a library caller of the daemon.
//! The caller gets the session as soon as it runs, so that it can answer
//! approvals, send commands and wait for the result.
use crate::sqlite_store::Store;
use plugness_platform::ContainedChild;
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, Instant},
};

/// A host start has its own limits. This one only ends a start that hangs.
const START: Duration = Duration::from_secs(600);
static REPORT: OnceLock<PathBuf> = OnceLock::new();

/// The process of one session. Standard input names the command and the file
/// that says when the session runs.
pub fn child(input: &[u8]) -> crate::cli_output::Output {
    let refused = || crate::cli_output::Output {
        exit_code: 2,
        stdout: json!({"schema":1,"status":"error","data":{"reason":"invalid_params"},"diagnostics":[]})
            .to_string(),
        stderr: String::new(),
    };
    let Ok(request) = serde_json::from_slice::<Value>(input) else {
        return refused();
    };
    let (Some(args), Some(report)) = (request["args"].as_array(), request["report"].as_str()) else {
        return refused();
    };
    let _ = REPORT.set(report.into());
    crate::cli_operation::run(
        args.iter()
            .filter_map(Value::as_str)
            .map(OsString::from)
            .collect::<Vec<_>>(),
    )
}
/// Called once when the first input is on its way to the host.
pub(crate) fn started(session: &str, task: &str, attempt: &str, fingerprint: &str) {
    let Some(path) = REPORT.get() else { return };
    if path.exists() {
        return;
    }
    let data =
        json!({"session_id":session,"task_id":task,"attempt_id":attempt,"fingerprint":fingerprint});
    let partial = path.with_extension("partial");
    if std::fs::write(&partial, data.to_string()).is_ok() {
        let _ = std::fs::rename(&partial, path);
    }
}
fn drain(mut source: std::fs::File) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buffer = [0u8; 8192];
        while let Ok(read) = source.read(&mut buffer) {
            if read == 0 {
                break;
            }
            let room = (1024 * 1024usize).saturating_sub(kept.len());
            kept.extend_from_slice(&buffer[..read.min(room)]);
        }
        kept
    })
}
/// Runs `plugness <args>` and answers when its session runs, or with its output
/// when it ended before that. The daemon keeps the process until it ends.
pub(crate) fn launch(root: &Path, args: &[String]) -> Result<Value, &'static str> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| "random_unavailable")?;
    let report = crate::private_state::directory(root, ".plugness/state/requests")
        .map_err(|_| "request_store_failed")?
        .join(format!("session-{}.json", plugness_ir::canonical::sha256_hex(&random)));
    let environment: Vec<_> = ContainedChild::inherited_environment()
        .into_iter()
        .filter(|(key, _)| key != "PLUGNESS_PROCESS_GROUP_TOKEN" && key != "PLUGNESS_SESSION")
        .collect();
    let mut child = ContainedChild::spawn_with_args(
        &std::env::current_exe().map_err(|_| "installation_unavailable")?,
        &["--internal-session".into()],
        &std::env::current_dir().map_err(|_| "working_directory_unavailable")?,
        &environment,
    )
    .map_err(|_| "session_start_failed")?;
    child
        .stdin
        .take()
        .ok_or("session_start_failed")?
        .write_all(json!({"args":args,"report":report}).to_string().as_bytes())
        .map_err(|_| "session_start_failed")?;
    let output = drain(child.stdout.take().ok_or("session_start_failed")?);
    let errors = drain(child.stderr.take().ok_or("session_start_failed")?);
    let begun = Instant::now();
    loop {
        if let Some(data) = std::fs::read(&report)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        {
            let _ = std::fs::remove_file(&report);
            std::thread::spawn(move || {
                while child.try_wait().ok().flatten().is_none() {
                    std::thread::sleep(Duration::from_millis(250));
                }
                let _ = (output.join(), errors.join());
                drop(child);
            });
            return Ok(json!({"schema":1,"status":"ok","data":data,"diagnostics":[]}));
        }
        if child.try_wait().map_err(|_| "session_start_failed")?.is_some() {
            let _ = std::fs::remove_file(&report);
            let text = output.join().unwrap_or_default();
            return serde_json::from_slice(&text).map_err(|_| "operation_output_invalid");
        }
        if begun.elapsed() > START {
            let _ = child.kill();
            return Err("session_start_timeout");
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}
/// The session that works on a task now, if one does.
pub(crate) fn current(store: &Store, root: &Path, domain: &DomainId, task: &str) -> Option<Value> {
    let (session, attempt, state): (String, String, String) = store
        .connection
        .query_row(
            "SELECT a.session_id,a.attempt_id,t.state FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.task_id=?2 AND a.ended IS NULL AND a.session_id IS NOT NULL AND t.state IN ('running','waiting','checking') ORDER BY a.started DESC LIMIT 1",
            rusqlite::params![domain.as_str(), task],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok()?;
    let record = crate::session_record::read(root, domain, &session.parse().ok()?).ok()?;
    Some(json!({"session_id":session,"task_id":task,"attempt_id":attempt,
        "fingerprint":record["fingerprint_sha256"],"state":state}))
}
