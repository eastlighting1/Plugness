//! IPC JSON-RPC 2.0 JSONL, C IF-IPC-04/05. No authentication or dispatch.
//! Limits include the LF delimiter. Depth 64 and batch 1024 are defensive
//! implementation limits. Numeric IDs must be signed/unsigned 64-bit integers
//! (no fractional or exponent syntax), so correlation never rounds identifiers.
//! Payload-bearing types intentionally omit Debug.
use serde_json::{Map, Number, Value, json};

pub const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DEPTH: usize = 64;
pub const MAX_BATCH: usize = 1024;

#[derive(Clone, PartialEq)]
pub enum Id {
    String(String),
    Number(Number),
    Null,
}
impl Id {
    pub fn to_value(&self) -> Value {
        match self {
            Self::String(v) => json!(v),
            Self::Number(v) => Value::Number(v.clone()),
            Self::Null => Value::Null,
        }
    }
    fn parse(value: Value) -> Result<Self, Error> {
        match value {
            Value::String(v) => Ok(Self::String(v)),
            Value::Number(v) if v.is_i64() || v.is_u64() => Ok(Self::Number(v)),
            Value::Null => Ok(Self::Null),
            _ => Err(Error::InvalidEnvelope),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}
#[derive(Clone, PartialEq)]
pub enum Message {
    Request {
        id: Id,
        method: String,
        params: Option<Value>,
    },
    Notification {
        method: String,
        params: Option<Value>,
    },
    Response {
        id: Id,
        result: Result<Value, RpcError>,
    },
}
/// Invalid batch entries remain individual errors; they do not erase valid
/// siblings. A dispatcher must never answer valid Notification entries.
#[derive(Clone, PartialEq)]
pub enum Frame {
    Single(Message),
    Batch(Vec<Result<Message, Error>>),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    LineTooLong,
    MissingLf,
    MultipleLines,
    TooDeep,
    InvalidJson,
    InvalidEnvelope,
    BatchTooLarge,
}
impl Error {
    pub fn rpc_code(self) -> i64 {
        if self == Self::InvalidJson {
            -32700
        } else {
            -32600
        }
    }
    pub fn requires_close(self) -> bool {
        self == Self::LineTooLong
    }
}

pub fn parse_line(line: &[u8]) -> Result<Frame, Error> {
    if line.len() > MAX_LINE_BYTES {
        return Err(Error::LineTooLong);
    }
    let body = line.strip_suffix(b"\n").ok_or(Error::MissingLf)?;
    if body.contains(&b'\n') || body.contains(&b'\r') {
        return Err(Error::MultipleLines);
    }
    let (mut quoted, mut escaped, mut depth) = (false, false, 0usize);
    for byte in body {
        if quoted {
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                quoted = false;
            }
        } else {
            match byte {
                b'"' => quoted = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return Err(Error::TooDeep);
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => (),
            }
        }
    }
    let value = crate::document::parse_unique_json(body).map_err(|_| Error::InvalidJson)?;
    match value {
        Value::Array(entries) if entries.is_empty() => Err(Error::InvalidEnvelope),
        Value::Array(entries) if entries.len() > MAX_BATCH => Err(Error::BatchTooLarge),
        Value::Array(entries) => Ok(Frame::Batch(entries.into_iter().map(classify).collect())),
        value => classify(value).map(Frame::Single),
    }
}
fn classify(value: Value) -> Result<Message, Error> {
    let Value::Object(mut object) = value else {
        return Err(Error::InvalidEnvelope);
    };
    if object.remove("jsonrpc") != Some(json!("2.0")) {
        return Err(Error::InvalidEnvelope);
    }
    let id = object.remove("id").map(Id::parse).transpose()?;
    let method = object.remove("method");
    let result = object.remove("result");
    let error = object.remove("error");
    match (id, method, result, error) {
        (id, Some(Value::String(method)), None, None) => {
            let params = object.remove("params");
            if params
                .as_ref()
                .is_some_and(|p| !p.is_object() && !p.is_array())
            {
                return Err(Error::InvalidEnvelope);
            }
            Ok(match id {
                Some(id) => Message::Request { id, method, params },
                None => Message::Notification { method, params },
            })
        }
        (Some(id), None, Some(result), None) if !object.contains_key("params") => {
            Ok(Message::Response {
                id,
                result: Ok(result),
            })
        }
        (Some(id), None, None, Some(Value::Object(mut error)))
            if !object.contains_key("params") =>
        {
            let code = error
                .remove("code")
                .and_then(|v| v.as_i64())
                .ok_or(Error::InvalidEnvelope)?;
            let Some(Value::String(message)) = error.remove("message") else {
                return Err(Error::InvalidEnvelope);
            };
            Ok(Message::Response {
                id,
                result: Err(RpcError {
                    code,
                    message,
                    data: error.remove("data"),
                }),
            })
        }
        _ => Err(Error::InvalidEnvelope),
    }
}
impl Message {
    pub fn to_value(&self) -> Value {
        let mut object = Map::new();
        object.insert("jsonrpc".into(), json!("2.0"));
        match self {
            Self::Request { id, method, params } => {
                object.insert("id".into(), id.to_value());
                object.insert("method".into(), json!(method));
                if let Some(params) = params {
                    object.insert("params".into(), params.clone());
                }
            }
            Self::Notification { method, params } => {
                object.insert("method".into(), json!(method));
                if let Some(params) = params {
                    object.insert("params".into(), params.clone());
                }
            }
            Self::Response { id, result } => {
                object.insert("id".into(), id.to_value());
                match result {
                    Ok(value) => {
                        object.insert("result".into(), value.clone());
                    }
                    Err(error) => {
                        let mut value = json!({"code":error.code,"message":error.message});
                        if let Some(data) = &error.data {
                            value["data"] = data.clone();
                        }
                        object.insert("error".into(), value);
                    }
                }
            }
        }
        Value::Object(object)
    }
}
/// Encodes one validated message. Returned bytes can contain credentials and
/// must only be sent to the authorized IPC peer, never logged.
pub fn encode_line(message: &Message) -> Result<Vec<u8>, Error> {
    let mut bytes = serde_json::to_vec(&message.to_value()).map_err(|_| Error::InvalidJson)?;
    bytes.push(b'\n');
    parse_line(&bytes)?;
    Ok(bytes)
}

/// Encodes a batch's responses as one JSONL array. An empty slice returns no
/// bytes: notification-only batches must not produce even an empty array.
/// Scheduling and selecting which requests require replies belong to dispatch.
pub fn encode_batch_responses(responses: &[Message]) -> Result<Vec<u8>, Error> {
    if responses.is_empty() {
        return Ok(Vec::new());
    }
    if responses.len() > MAX_BATCH {
        return Err(Error::BatchTooLarge);
    }
    if responses
        .iter()
        .any(|message| !matches!(message, Message::Response { .. }))
    {
        return Err(Error::InvalidEnvelope);
    }
    let values: Vec<_> = responses.iter().map(Message::to_value).collect();
    let mut bytes = serde_json::to_vec(&values).map_err(|_| Error::InvalidJson)?;
    bytes.push(b'\n');
    let Frame::Batch(entries) = parse_line(&bytes)? else {
        return Err(Error::InvalidEnvelope);
    };
    // Parsing a batch succeeds even if an individual entry is invalid. Do not
    // accidentally bless those failures when validating outgoing messages.
    for entry in entries {
        if !matches!(entry?, Message::Response { .. }) {
            return Err(Error::InvalidEnvelope);
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(s: &str) -> Result<Frame, Error> {
        parse_line(format!("{s}\n").as_bytes())
    }
    #[test]
    fn response_batch_preserves_ids_and_omits_notification_only_output() {
        assert!(encode_batch_responses(&[]).unwrap().is_empty());
        let ids = [
            Id::Null,
            Id::String("001".into()),
            Id::Number(i64::MIN.into()),
            Id::Number(u64::MAX.into()),
        ];
        let responses: Vec<_> = ids
            .into_iter()
            .enumerate()
            .map(|(index, id)| Message::Response {
                id,
                result: if index == 0 {
                    Err(RpcError {
                        code: -32600,
                        message: "invalid_request".into(),
                        data: Some(json!({"reason":"invalid_request"})),
                    })
                } else {
                    Ok(json!({"value":index}))
                },
            })
            .collect();
        let bytes = encode_batch_responses(&responses).unwrap();
        assert_eq!(bytes.iter().filter(|b| **b == b'\n').count(), 1);
        assert!(
            parse_line(&bytes).unwrap() == Frame::Batch(responses.into_iter().map(Ok).collect())
        );
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("18446744073709551615"));
        assert!(text.contains("-9223372036854775808"));
        assert!(text.contains("\"001\""));
    }

    #[test]
    fn response_batch_rejects_nonresponses_and_per_entry_validation_errors() {
        let valid = Message::Response {
            id: Id::Null,
            result: Ok(Value::Null),
        };
        for invalid in [
            Message::Notification {
                method: "ping".into(),
                params: None,
            },
            Message::Request {
                id: Id::Null,
                method: "ping".into(),
                params: None,
            },
            Message::Response {
                id: Id::Number(Number::from_f64(1.5).unwrap()),
                result: Ok(Value::Null),
            },
        ] {
            assert_eq!(
                encode_batch_responses(&[valid.clone(), invalid]),
                Err(Error::InvalidEnvelope)
            );
        }
        // A single response remains an array, not a single-object frame.
        assert!(matches!(
            parse_line(&encode_batch_responses(&[valid]).unwrap()),
            Ok(Frame::Batch(_))
        ));
    }

    #[test]
    fn response_batch_enforces_count_total_line_and_array_depth() {
        let response = Message::Response {
            id: Id::Null,
            result: Ok(Value::Null),
        };
        assert!(encode_batch_responses(&vec![response.clone(); MAX_BATCH]).is_ok());
        assert_eq!(
            encode_batch_responses(&vec![response; MAX_BATCH + 1]),
            Err(Error::BatchTooLarge)
        );
        let mut response = Message::Response {
            id: Id::Null,
            result: Ok(json!("")),
        };
        let overhead = encode_batch_responses(&[response.clone()]).unwrap().len();
        if let Message::Response { result, .. } = &mut response {
            *result = Ok(json!("x".repeat(MAX_LINE_BYTES - overhead)));
        }
        assert_eq!(
            encode_batch_responses(&[response.clone()]).unwrap().len(),
            MAX_LINE_BYTES
        );
        if let Message::Response {
            result: Ok(Value::String(text)),
            ..
        } = &mut response
        {
            text.push('x');
        }
        assert_eq!(encode_batch_responses(&[response]), Err(Error::LineTooLong));
        let mut nested = Value::Null;
        for _ in 0..MAX_DEPTH - 1 {
            nested = json!([nested]);
        }
        let response = Message::Response {
            id: Id::Null,
            result: Ok(nested),
        };
        assert!(encode_line(&response).is_ok());
        assert_eq!(encode_batch_responses(&[response]), Err(Error::TooDeep));
    }
    #[test]
    fn request_notification_and_null_id_are_distinct() {
        for id in ["null", "1", "\"1\""] {
            assert!(matches!(
                parse(&format!(
                    r#"{{"jsonrpc":"2.0","id":{id},"method":"ipc.hello","params":{{"token":"secret"}}}}"#
                )),
                Ok(Frame::Single(Message::Request { .. }))
            ));
        }
        assert!(matches!(
            parse(r#"{"jsonrpc":"2.0","method":"ping"}"#),
            Ok(Frame::Single(Message::Notification { .. }))
        ));
    }
    #[test]
    fn invalid_envelopes_and_duplicate_keys_are_rejected() {
        for id in ["1.5", "1e0", "-9223372036854775809", "18446744073709551616"] {
            assert!(parse(&format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#)).is_err());
        }
        for s in [
            r#"{"method":"ping","id":1}"#,
            r#"{"jsonrpc":"1.0","method":"ping"}"#,
            r#"{"jsonrpc":"2.0","method":"ping","id":true}"#,
            r#"{"jsonrpc":"2.0","id":1,"result":null,"error":{}}"#,
            r#"{"jsonrpc":"2.0","method":"ping","params":null}"#,
            "[]",
        ] {
            assert!(parse(s).is_err());
        }
        assert!(
            parse(r#"{"jsonrpc":"2.0","method":"ping","params":{"token":1,"token":2}}"#).is_err()
        );
    }
    #[test]
    fn batches_preserve_invalid_entries_and_notifications() {
        let Ok(Frame::Batch(entries)) = parse(
            r#"[{"jsonrpc":"2.0","method":"ping"},7,{"jsonrpc":"2.0","id":null,"result":null}]"#,
        ) else {
            panic!("batch");
        };
        assert!(matches!(&entries[0], Ok(Message::Notification { .. })));
        assert!(entries[1].is_err());
        assert!(matches!(&entries[2], Ok(Message::Response { .. })));
    }
    #[test]
    fn framing_limits_and_roundtrip() {
        for id in [
            "-9223372036854775808",
            "9007199254740993",
            "18446744073709551615",
        ] {
            let Ok(Frame::Single(message)) =
                parse(&format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#))
            else {
                panic!("integer boundary");
            };
            let encoded = encode_line(&message).unwrap();
            assert!(String::from_utf8(encoded.clone()).unwrap().contains(id));
            assert!(parse_line(&encoded).unwrap() == Frame::Single(message));
        }
        assert!(matches!(parse_line(b"{}"), Err(Error::MissingLf)));
        assert!(matches!(parse_line(b"{}\n{}\n"), Err(Error::MultipleLines)));
        assert!(matches!(
            parse_line(&vec![b' '; MAX_LINE_BYTES + 1]),
            Err(Error::LineTooLong)
        ));
        assert!(matches!(
            parse(&format!("{}{}", "[".repeat(65), "]".repeat(65))),
            Err(Error::TooDeep)
        ));
        assert!(parse_line(b"\xff\n").is_err());
        let Ok(Frame::Single(message)) = parse(
            r#"{"jsonrpc":"2.0","id":"x","error":{"code":-32012,"message":"ipc_unauthorized","data":{"reason":"ipc_unauthorized"}}}"#,
        ) else {
            panic!("response");
        };
        assert!(parse_line(&encode_line(&message).unwrap()).unwrap() == Frame::Single(message));
    }
}
