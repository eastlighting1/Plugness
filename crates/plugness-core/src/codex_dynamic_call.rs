//! Current Codex `item/tool/call` boundary. Parsing supplies no tool authority.
//! The owner must separately check Policy/Fence, commit its decision, execute
//! the selected tool and return a result on the same authenticated connection.
use plugness_ir::codex_wire::{Id, Message};
use serde_json::Value;
use std::{collections::BTreeSet, io};

pub const MAX_CALLS: usize = 4096;
pub const MAX_ARGUMENT_BYTES: usize = 1024 * 1024;
const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 16_384;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultFormat {
    ContentItems,
    StructuredContent,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub rpc_id: Id,
    pub thread_id: String,
    pub turn_id: String,
    pub call_id: String,
    pub tool: String,
    pub namespace: Option<String>,
    pub arguments: Value,
    pub result_format: ResultFormat,
}
impl Call {
    pub fn endpoint(&self) -> String {
        match &self.namespace {
            Some(namespace) => format!("{namespace}.{}", self.tool),
            None => self.tool.clone(),
        }
    }
}

fn identity(value: &str) -> bool {
    !value.is_empty() && value.len() <= 4096 && !value.chars().any(char::is_control)
}
fn tool_name(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && value.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

struct Counter(usize);
impl io::Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.checked_add(bytes.len())
            .filter(|size| *size <= MAX_ARGUMENT_BYTES)
            .ok_or_else(|| io::Error::other("dynamic argument limit"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
fn bounded_arguments(value: &Value) -> Result<(), &'static str> {
    // Message normally comes from bounded codex_wire::parse_line. Keep the
    // same guarantees when trusted Rust code constructs a Message directly.
    let mut stack = vec![(value, 0)];
    let mut nodes = 0;
    while let Some((value, depth)) = stack.pop() {
        nodes += 1;
        if nodes > MAX_NODES || depth > MAX_DEPTH {
            return Err("codex_dynamic_arguments_limit");
        }
        match value {
            Value::Array(values) => {
                if values.len() > MAX_NODES.saturating_sub(nodes + stack.len()) {
                    return Err("codex_dynamic_arguments_limit");
                }
                stack.extend(values.iter().map(|value| (value, depth + 1)));
            }
            Value::Object(values) => {
                if values.len() > MAX_NODES.saturating_sub(nodes + stack.len())
                    || values.keys().any(|key| key.len() > MAX_ARGUMENT_BYTES) {
                    return Err("codex_dynamic_arguments_limit");
                }
                stack.extend(values.values().map(|value| (value, depth + 1)));
            }
            Value::String(value) if value.len() > MAX_ARGUMENT_BYTES => {
                return Err("codex_dynamic_arguments_limit");
            }
            _ => (),
        }
    }
    serde_json::to_writer(Counter(0), value)
        .map_err(|_| "codex_dynamic_arguments_limit")
}

/// One live thread's replay guard. Retain it across turns; do not reconstruct
/// it per request. A resumed process needs separately reconciled call history.
pub struct Guard {
    thread: String,
    turn: Option<String>,
    seen: BTreeSet<String>,
}
impl Guard {
    pub fn new(thread: &str) -> Result<Self, &'static str> {
        if !identity(thread) { return Err("codex_dynamic_thread_invalid"); }
        Ok(Self { thread: thread.into(), turn: None, seen: BTreeSet::new() })
    }
    /// Call only after the owner has accepted the host's turn identity.
    pub fn begin_turn(&mut self, turn: &str) -> Result<(), &'static str> {
        if self.turn.is_some() || !identity(turn) {
            return Err("codex_dynamic_turn_invalid");
        }
        self.turn = Some(turn.into());
        Ok(())
    }
    pub fn finish_turn(&mut self, turn: &str) -> Result<(), &'static str> {
        if self.turn.as_deref() != Some(turn) {
            return Err("codex_dynamic_turn_mismatch");
        }
        self.turn = None;
        Ok(())
    }
    /// Reserve the call ID before any effect. Denied or failed executions must
    /// not remove it: a retry is a replay, not a second authorization attempt.
    pub fn accept(&mut self, message: &Message) -> Result<Call, &'static str> {
        let turn = self.turn.as_deref().ok_or("codex_dynamic_turn_inactive")?;
        let Message::Request { id, method, params: Some(params), extra } = message else {
            return Err("codex_dynamic_envelope_invalid");
        };
        if method != "item/tool/call" || !extra.is_empty()
            || matches!(id, Id::String(value) if !identity(value)) {
            return Err("codex_dynamic_envelope_invalid");
        }
        let object = params.as_object().ok_or("codex_dynamic_params_invalid")?;
        if object.keys().any(|key| !["arguments", "callId", "namespace", "supportedResultFormat", "threadId", "tool", "turnId"].contains(&key.as_str())) {
            return Err("codex_dynamic_field_unsupported");
        }
        let string = |key: &str| object.get(key).and_then(Value::as_str)
            .ok_or("codex_dynamic_params_invalid");
        if string("threadId")? != self.thread || string("turnId")? != turn {
            return Err("codex_dynamic_identity_mismatch");
        }
        let call_id = string("callId")?;
        let tool = string("tool")?;
        if !identity(call_id) || !tool_name(tool) {
            return Err("codex_dynamic_name_invalid");
        }
        let namespace = match object.get("namespace") {
            None | Some(Value::Null) => None,
            Some(Value::String(value)) if tool_name(value) => Some(value.clone()),
            _ => return Err("codex_dynamic_namespace_invalid"),
        };
        let result_format = match object.get("supportedResultFormat") {
            None | Some(Value::Null) => ResultFormat::ContentItems,
            Some(Value::String(value)) if value == "structuredContent" => ResultFormat::StructuredContent,
            _ => return Err("codex_dynamic_result_format_unsupported"),
        };
        let arguments = object.get("arguments").ok_or("codex_dynamic_arguments_missing")?;
        bounded_arguments(arguments)?;
        if self.seen.contains(call_id) { return Err("codex_dynamic_call_replayed"); }
        if self.seen.len() >= MAX_CALLS { return Err("codex_dynamic_call_limit"); }
        self.seen.insert(call_id.into());
        Ok(Call {
            rpc_id: id.clone(), thread_id: self.thread.clone(), turn_id: turn.into(),
            call_id: call_id.into(), tool: tool.into(), namespace,
            arguments: arguments.clone(), result_format,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn message(params: Value) -> Message {
        Message::Request { id: Id::Integer(1), method: "item/tool/call".into(),
            params: Some(params), extra: Default::default() }
    }
    fn params() -> Value {
        json!({"threadId":"thread-1","turnId":"turn-1","callId":"call-1", "tool":"Read","arguments":{"path":"src/main.rs"}})
    }
    fn guard() -> Guard {
        let mut guard = Guard::new("thread-1").unwrap();
        guard.begin_turn("turn-1").unwrap();
        guard
    }
    #[test]
    fn binds_identity_and_retains_replay_history_across_turns() {
        let mut guard = guard();
        let mut value = params();
        value["threadId"] = json!("foreign");
        assert_eq!(guard.accept(&message(value)).unwrap_err(), "codex_dynamic_identity_mismatch");
        let call = guard.accept(&message(params())).unwrap();
        assert_eq!(call.endpoint(), "Read");
        assert_eq!(call.result_format, ResultFormat::ContentItems);
        assert_eq!(guard.accept(&message(params())).unwrap_err(), "codex_dynamic_call_replayed");
        guard.finish_turn("turn-1").unwrap();
        assert_eq!(guard.accept(&message(params())).unwrap_err(), "codex_dynamic_turn_inactive");
        guard.begin_turn("turn-2").unwrap();
        let mut value = params(); value["turnId"] = json!("turn-2");
        assert_eq!(guard.accept(&message(value)).unwrap_err(), "codex_dynamic_call_replayed");
    }
    #[test]
    fn handles_current_optional_fields_without_ambiguous_endpoint_names() {
        let mut value = params();
        value["namespace"] = json!("project");
        value["supportedResultFormat"] = json!("structuredContent");
        let call = guard().accept(&message(value)).unwrap();
        assert_eq!(call.endpoint(), "project.Read");
        assert_eq!(call.result_format, ResultFormat::StructuredContent);
        for (field, invalid) in [("namespace", json!("project.nested")), ("tool", json!("project.Read")), ("supportedResultFormat", json!("future")), ("future", json!(true))] {
            let mut value = params(); value[field] = invalid;
            assert!(guard().accept(&message(value)).is_err());
        }
    }
    #[test]
    fn rejects_missing_oversized_and_deep_arguments_before_reserving_call() {
        let mut value = params(); value.as_object_mut().unwrap().remove("arguments");
        assert_eq!(guard().accept(&message(value)).unwrap_err(), "codex_dynamic_arguments_missing");
        let mut value = params(); value["arguments"] = json!("x".repeat(MAX_ARGUMENT_BYTES));
        assert_eq!(guard().accept(&message(value)).unwrap_err(), "codex_dynamic_arguments_limit");
        let mut nested = Value::Null;
        for _ in 0..=MAX_DEPTH { nested = Value::Array(vec![nested]); }
        let mut value = params(); value["arguments"] = nested;
        let mut guard = guard();
        assert_eq!(guard.accept(&message(value)).unwrap_err(), "codex_dynamic_arguments_limit");
        assert!(guard.accept(&message(params())).is_ok());
    }
}
