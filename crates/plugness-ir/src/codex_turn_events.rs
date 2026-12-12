//! Codex 0.118 lifecycle envelopes. Raw params remain available for audit;
//! parsing alone neither authenticates a peer nor authorizes any action.
use crate::{
    codex_turn_state::{Event, TerminalStatus},
    codex_wire::{Id, Message, RpcError},
};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Envelope,
    Shape,
    Identity,
    Status,
    Correlation,
    Remote(RpcError),
}
pub struct Parsed {
    pub event: Event,
    /// Full original params/result, including server error categories and all
    /// unknown fields. Turn items in this value never replace item events.
    pub raw: Value,
}
fn identity(value: &Value, key: &str) -> Result<String, Error> {
    let text = value
        .get(key)
        .and_then(Value::as_str)
        .ok_or(Error::Identity)?;
    if text.is_empty() || text.len() > 4096 || text.chars().any(char::is_control) {
        return Err(Error::Identity);
    }
    Ok(text.to_owned())
}
fn turn(value: &Value) -> Result<(String, &str), Error> {
    let value = value
        .get("turn")
        .filter(|v| v.is_object())
        .ok_or(Error::Shape)?;
    let id = identity(value, "id")?;
    if !value.get("items").is_some_and(Value::is_array) {
        return Err(Error::Shape);
    }
    let status = value
        .get("status")
        .and_then(Value::as_str)
        .ok_or(Error::Status)?;
    if !matches!(
        status,
        "inProgress" | "completed" | "interrupted" | "failed"
    ) {
        return Err(Error::Status);
    }
    Ok((id, status))
}
/// Unknown notifications are preserved by the caller, not guessed into lifecycle
/// transitions. In particular diff/plan updates cannot erase observed items.
pub fn notification(message: &Message) -> Result<Option<Parsed>, Error> {
    message.encode_line().map_err(|_| Error::Envelope)?;
    let Message::Notification { method, params, .. } = message else {
        return Ok(None);
    };
    if !matches!(
        method.as_str(),
        "turn/started"
            | "turn/completed"
            | "item/started"
            | "item/completed"
            | "item/agentMessage/delta"
            | "item/commandExecution/outputDelta"
    ) {
        return Ok(None);
    }
    let params = params
        .as_ref()
        .filter(|v| v.is_object())
        .ok_or(Error::Shape)?;
    let thread_id = identity(params, "threadId")?;
    let event = match method.as_str() {
        "turn/started" | "turn/completed" => {
            let (turn_id, status) = turn(params)?;
            if method == "turn/started" {
                if status != "inProgress" {
                    return Err(Error::Status);
                }
                Event::TurnStarted { thread_id, turn_id }
            } else {
                let status = match status {
                    "completed" => TerminalStatus::Completed,
                    "interrupted" => TerminalStatus::Interrupted,
                    "failed" => TerminalStatus::Failed,
                    _ => return Err(Error::Status),
                };
                Event::TurnCompleted {
                    thread_id,
                    turn_id,
                    status,
                }
            }
        }
        "item/started" | "item/completed" => {
            let turn_id = identity(params, "turnId")?;
            let snapshot = params
                .get("item")
                .filter(|v| v.is_object())
                .ok_or(Error::Shape)?;
            let item_id = identity(snapshot, "id")?;
            identity(snapshot, "type")?;
            if method == "item/started" {
                Event::ItemStarted {
                    thread_id,
                    turn_id,
                    item_id,
                    snapshot: snapshot.clone(),
                }
            } else {
                Event::ItemCompleted {
                    thread_id,
                    turn_id,
                    item_id,
                    snapshot: snapshot.clone(),
                }
            }
        }
        _ => Event::ItemDelta {
            thread_id,
            turn_id: identity(params, "turnId")?,
            item_id: identity(params, "itemId")?,
            delta: params
                .get("delta")
                .and_then(Value::as_str)
                .ok_or(Error::Shape)?
                .to_owned(),
        },
    };
    Ok(Some(Parsed {
        event,
        raw: params.clone(),
    }))
}
fn result<'a>(message: &'a Message, expected_id: &Id) -> Result<&'a Value, Error> {
    message.encode_line().map_err(|_| Error::Envelope)?;
    let Message::Response { id, result, .. } = message else {
        return Err(Error::Correlation);
    };
    if id != expected_id {
        return Err(Error::Correlation);
    }
    result
        .as_ref()
        .map_err(|error| Error::Remote(error.clone()))
}
/// The driver must correlate this ID to its own outstanding turn/start request.
/// A reported terminal-looking status is still only request acceptance here.
pub fn start_response(
    message: &Message,
    expected_id: &Id,
    thread_id: &str,
) -> Result<Parsed, Error> {
    let raw = result(message, expected_id)?;
    let thread_id = identity(&serde_json::json!({"id":thread_id}), "id")?;
    let (turn_id, _) = turn(raw)?;
    Ok(Parsed {
        event: Event::StartAccepted { thread_id, turn_id },
        raw: raw.clone(),
    })
}
/// Successful interrupt response is acknowledgement, never terminal evidence.
pub fn interrupt_response(
    message: &Message,
    expected_id: &Id,
    thread_id: &str,
    turn_id: &str,
) -> Result<Parsed, Error> {
    let raw = result(message, expected_id)?;
    if !raw.is_object() {
        return Err(Error::Shape);
    }
    let ids = serde_json::json!({"thread":thread_id,"turn":turn_id});
    Ok(Parsed {
        event: Event::InterruptAcknowledged {
            thread_id: identity(&ids, "thread")?,
            turn_id: identity(&ids, "turn")?,
        },
        raw: raw.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn note(method: &str, params: Value) -> Message {
        Message::Notification {
            method: method.into(),
            params: Some(params),
            extra: Default::default(),
        }
    }
    #[test]
    fn terminal_status_and_errors_are_preserved_without_using_turn_items() {
        let raw = json!({"threadId":"t","turn":{"id":"u","items":[],"status":"failed","error":{"message":"original","codexErrorInfo":{"responseStreamDisconnected":{"httpStatusCode":503}},"future":"kept"}}});
        let parsed = notification(&note("turn/completed", raw.clone()))
            .unwrap()
            .unwrap();
        assert_eq!(parsed.raw, raw);
        assert!(matches!(
            parsed.event,
            Event::TurnCompleted {
                status: TerminalStatus::Failed,
                ..
            }
        ));
        for status in ["inProgress", "unknown"] {
            assert!(
                notification(&note(
                    "turn/completed",
                    json!({"threadId":"t","turn":{"id":"u","items":[],"status":status}})
                ))
                .is_err()
            );
        }
        assert!(
            notification(&note(
                "turn/diff/updated",
                json!({"threadId":"t","turnId":"u","items":[]})
            ))
            .unwrap()
            .is_none()
        );
    }
    #[test]
    fn item_final_is_whole_payload_and_bad_delta_is_rejected() {
        let snapshot = json!({"id":"i","type":"commandExecution","status":"completed","aggregatedOutput":"final","exitCode":0,"future":true});
        let parsed = notification(&note(
            "item/completed",
            json!({"threadId":"t","turnId":"u","item":snapshot}),
        ))
        .unwrap()
        .unwrap();
        assert!(
            matches!(parsed.event, Event::ItemCompleted { snapshot: item, .. } if item == snapshot)
        );
        assert!(
            notification(&note(
                "item/agentMessage/delta",
                json!({"threadId":"t","turnId":"u","itemId":"i","delta":42})
            ))
            .is_err()
        );
        assert!(
            notification(&note(
                "item/started",
                json!({"threadId":"t","turnId":"u","item":{"id":"i"}})
            ))
            .is_err()
        );
    }
    #[test]
    fn correlated_responses_never_prove_completion() {
        let response = Message::Response {
            id: Id::Integer(7),
            result: Ok(json!({"turn":{"id":"u","items":[],"status":"completed"}})),
            extra: Default::default(),
        };
        assert!(matches!(
            start_response(&response, &Id::Integer(7), "t")
                .unwrap()
                .event,
            Event::StartAccepted { .. }
        ));
        assert!(matches!(
            start_response(&response, &Id::String("7".into()), "t"),
            Err(Error::Correlation)
        ));
        let ack = Message::Response {
            id: Id::Integer(8),
            result: Ok(json!({})),
            extra: Default::default(),
        };
        assert!(matches!(
            interrupt_response(&ack, &Id::Integer(8), "t", "u")
                .unwrap()
                .event,
            Event::InterruptAcknowledged { .. }
        ));
        let error = RpcError {
            code: -1,
            message: "unchanged".into(),
            data: Some(json!({"codexErrorInfo":"unauthorized"})),
            extra: Default::default(),
        };
        let failed = Message::Response {
            id: Id::Integer(8),
            result: Err(error.clone()),
            extra: Default::default(),
        };
        assert!(
            matches!(interrupt_response(&failed, &Id::Integer(8), "t", "u"), Err(Error::Remote(actual)) if actual == error)
        );
    }
}
