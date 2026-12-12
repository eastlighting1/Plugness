//! Claude observation/Stop bridge. Event fields come exclusively from a pinned
//! versioned manifest; this does not certify the vendor's blocking behavior.
use crate::{
    claude_hook_runtime::{MAX_PAYLOAD, Reply},
    decision_record::Context,
    manifest_document::Manifest,
    session_delivery::Outcome,
    sqlite_store::Store,
    trail_store::PayloadStorage,
};
use serde_json::{Value, json};
pub(crate) fn field<'a>(
    manifest: &Manifest,
    event: &str,
    payload: &'a Value,
    name: &str,
) -> Result<&'a Value, &'static str> {
    let pointer = manifest
        .payload_fields
        .get(event)
        .and_then(|fields| fields.get(name))
        .ok_or("manifest_event_field_unverified")?;
    payload.pointer(pointer).ok_or("hook_event_field_missing")
}
pub(crate) fn payload(
    manifest: &Manifest,
    event: &str,
    session: &str,
    bytes: &[u8],
) -> Result<Value, &'static str> {
    if bytes.len() > MAX_PAYLOAD {
        return Err("hook_payload_too_large");
    }
    let value = crate::claude_hook_runtime::parse_payload(bytes)?;
    if field(manifest, event, &value, "session_id")?.as_str() != Some(session) {
        return Err("hook_session_mismatch");
    }
    Ok(value)
}
/// Writes the observed result before acknowledging the observation. Raw tool
/// bodies follow pinned Project retention and are never echoed as trusted context.
pub fn post_tool(
    manifest: &Manifest,
    store: &mut Store,
    context: &Context,
    bytes: &[u8],
    revision: u64,
    clock: i64,
    mode: PayloadStorage,
) -> Result<Reply, &'static str> {
    if context.host != "claude" || context.phase != "post_tool" {
        return Err("hook_context_mismatch");
    }
    let value = payload(manifest, "PostToolUse", &context.session, bytes)?;
    let tool = field(manifest, "PostToolUse", &value, "tool_name")?
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("invalid_tool_name")?;
    let result = field(manifest, "PostToolUse", &value, "tool_response")?;
    let (payload, mode) = crate::trail_store::host_payload(json!({"event":"PostToolUse","tool":tool}), "result", result, mode)?;
    store
        .append_event_with_secrets(
            &context.domain,
            plugness_ir::trail_record::Event {
                kind: "host_event".into(),
                time: clock,
                session: Some(context.session.clone()),
                task: context.task.clone(),
                attempt: context.attempt.clone(),
                actor: "host".into(),
                live_revision: revision,
                payload,
            },
            &[],
            mode,
        )
        .map_err(|_| "post_tool_audit_failed")?;
    Ok(Reply {
        value: json!({}),
        exit_code: 0,
    })
}
/// `finish` must be the launcher's session_finish/delivery path, using protected
/// session state and a captured diff, never a host-supplied check verdict.
/// Missing mappings and panics cannot authorize stopping.
pub fn stop(
    manifest: &Manifest,
    session: &str,
    bytes: &[u8],
    finish: impl FnOnce() -> Result<Outcome, &'static str>,
) -> Reply {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        payload(manifest, "Stop", session, bytes)?;
        finish()
    }));
    match result {
        Ok(Ok(
            Outcome::Done { .. }
            | Outcome::AwaitingAcceptance { .. }
            | Outcome::Failed
            | Outcome::OutputBlocked,
        )) => Reply {
            value: json!({}),
            exit_code: 0,
        },
        Ok(Ok(Outcome::Repair)) => block("output_check_failed_repair_required"),
        Ok(Ok(Outcome::CheckError)) => block("output_check_error"),
        Ok(Err(reason)) => block(reason),
        Err(_) => block("stop_internal_failure"),
    }
}
pub fn block(reason: &str) -> Reply {
    Reply {
        value: json!({"decision":"block","reason":format!("PLG-9001 {reason}")}),
        exit_code: 2,
    }
}
