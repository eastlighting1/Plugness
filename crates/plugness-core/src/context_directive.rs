//! Session-scoped MCP fallback. Publication requires a committed injection token;
//! a successful resource read is audited before advancing delivery progress.
use crate::{session_record, sqlite_store::Store, working_context::Injection};
use plugness_types::{DomainId, Name};
use serde_json::{Value, json};
use std::path::Path;
fn path(session: &Name, file: &str) -> String {
    format!(".plugness/state/sessions/{}/{file}", session.as_str())
}
fn load(root: &Path, session: &Name, file: &str) -> Result<Option<Value>, &'static str> {
    let relative = path(session, file).parse().map_err(|_| "directive_invalid")?;
    crate::apply_backup::observe(root, &relative, 32768)
        .map_err(|_| "directive_unavailable")?
        .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| "directive_invalid"))
        .transpose()
}
fn save(root: &Path, session: &Name, file: &str, value: &Value) -> Result<(), &'static str> {
    let bytes = plugness_ir::canonical::to_vec(value).map_err(|_| "directive_invalid")?;
    crate::private_state::write(&root.join(path(session, file)), &bytes, true)
        .map_err(|_| "directive_unavailable")
}
pub fn publish(root: &Path, domain: &DomainId, session: &Name, injection: &Injection, required: bool) -> Result<(), &'static str> {
    if injection.domain != domain.as_str() || injection.session.as_deref() != Some(session.as_str()) {
        return Err("directive_scope_mismatch");
    }
    session_record::read(root, domain, session).map_err(|_| "directive_scope_mismatch")?;
    save(root, session, "directive.json", &json!({"domain":domain.as_str(),"session":session.as_str(),
        "text":injection.block(),"revision":injection.revision,"trail_seq":injection.trail_seq,"required":required}))
}
/// Guard the next prompt, not the resource-fetch tool that satisfies the guard.
pub fn require_read(root: &Path, domain: &DomainId, session: &Name) -> Result<(), &'static str> {
    let Some(value) = load(root, session, "directive.json")? else { return Ok(()); };
    if value["domain"] != domain.as_str() || value["session"] != session.as_str() { return Err("directive_scope_mismatch"); }
    if value["required"] == false { return Ok(()); }
    let receipt = load(root, session, "directive-read.json")?.ok_or("directive_read_required")?;
    if receipt["trail_seq"] != value["trail_seq"] || receipt["revision"] != value["revision"] {
        return Err("directive_read_required");
    }
    Ok(())
}
pub fn read(root: &Path, domain: &DomainId, session: &Name, store: &mut Store, clock: i64) -> Result<Value, &'static str> {
    let record = session_record::read(root, domain, session).map_err(|_| "directive_scope_mismatch")?;
    let task = record["task_id"].as_str().ok_or("directive_invalid")?;
    let attempt = record["attempt_id"].as_str().ok_or("directive_invalid")?;
    store.session_context(domain, task, attempt, session.as_str()).map_err(|_| "attempt_inactive")?;
    let value = load(root, session, "directive.json")?.ok_or("directive_unavailable")?;
    if value["domain"] != domain.as_str() || value["session"] != session.as_str() { return Err("directive_scope_mismatch"); }
    let block = value["text"].as_str().ok_or("directive_invalid")?;
    let revision = value["revision"].as_u64().ok_or("directive_invalid")?;
    let seq = value["trail_seq"].as_u64().ok_or("directive_invalid")?;
    let payload: String = store.connection.query_row(
        "SELECT payload FROM trail WHERE domain=?1 AND session=?2 AND seq=?3 AND type='host_event'",
        rusqlite::params![domain.as_str(), session.as_str(), seq], |row| row.get(0))
        .map_err(|_| "directive_audit_missing")?;
    let event: Value = serde_json::from_str(&payload).map_err(|_| "directive_audit_missing")?;
    if event["event"] != "reinject" || event["rev"] != revision || event["digest"] != format!("sha256:{}", plugness_ir::canonical::sha256_hex(block.as_bytes())) {
        return Err("directive_audit_mismatch");
    }
    store.append_event_with_secrets(domain, plugness_ir::trail_record::Event {
        kind:"host_event".into(),time:clock,session:Some(session.as_str().into()),task:Some(task.into()),attempt:Some(attempt.into()),
        actor:"plugness".into(),live_revision:revision,payload:json!({"event":"directive_resource_read","injection_seq":seq,"rev":revision}),
    }, &[], crate::trail_store::PayloadStorage::Full).map_err(|_| "directive_audit_failed")?;
    if value["required"] == true {
        let old = load(root, session, "injection.json")?;
        // A crash after progress persisted but before the receipt must be
        // retryable; do not attempt to advance the same monotonic sequence twice.
        if old.as_ref().is_none_or(|v| v["trail_seq"] != seq) {
            let injection = Injection { block:block.into(),domain:domain.as_str().into(),session:Some(session.as_str().into()),revision,trail_seq:seq };
            session_record::record_injected(root, domain, session, &injection).map_err(|_| "directive_progress_failed")?;
        }
        save(root, session, "directive-read.json", &json!({"trail_seq":seq,"revision":revision}))?;
    }
    Ok(json!({"text":block,"revision":revision,"trail_seq":seq}))
}
