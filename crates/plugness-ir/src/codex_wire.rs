//! Bounded Codex App Server stdio JSONL envelopes, without a jsonrpc header.
//! Method payloads and connection initialization are separate protocol layers.
use serde_json::{Map, Value, json};

pub const MAX_LINE_BYTES: usize = 1024 * 1024;
pub const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Id {
    String(String),
    Integer(i64),
}
impl Id {
    pub fn to_value(&self) -> Value {
        match self {
            Self::String(s) => json!(s),
            Self::Integer(i) => json!(i),
        }
    }
    fn parse(value: Value) -> Result<Self, Error> {
        match value {
            Value::String(s) => Ok(Self::String(s)),
            Value::Number(n) => n.as_i64().map(Self::Integer).ok_or(Error::InvalidId),
            _ => Err(Error::InvalidId),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Request {
        id: Id,
        method: String,
        params: Option<Value>,
        extra: Map<String, Value>,
    },
    Response {
        id: Id,
        result: Result<Value, RpcError>,
        extra: Map<String, Value>,
    },
    Notification {
        method: String,
        params: Option<Value>,
        extra: Map<String, Value>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    LineTooLong,
    MultipleLines,
    TooDeep,
    InvalidJson,
    InvalidEnvelope,
    JsonrpcHeader,
    InvalidId,
    InvalidMethod,
    InvalidError,
    InvalidTrace,
    ReservedExtra,
}

/// Accept one frame, optionally terminated by LF or CRLF. No I/O or buffering.
pub fn parse_line(line: &[u8]) -> Result<Message, Error> {
    if line.len() > MAX_LINE_BYTES {
        return Err(Error::LineTooLong);
    }
    let line = line
        .strip_suffix(b"\n")
        .map(|frame| frame.strip_suffix(b"\r").unwrap_or(frame))
        .unwrap_or(line);
    if line.contains(&b'\n') || line.contains(&b'\r') {
        return Err(Error::MultipleLines);
    }
    let (mut quoted, mut escaped, mut depth) = (false, false, 0usize);
    for byte in line {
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
                b'[' | b'{' => {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return Err(Error::TooDeep);
                    }
                }
                b']' | b'}' => depth = depth.saturating_sub(1),
                _ => (),
            }
        }
    }
    let value = crate::document::parse_unique_json(line).map_err(|_| Error::InvalidJson)?;
    classify(value)
}

fn classify(value: Value) -> Result<Message, Error> {
    let Value::Object(mut object) = value else {
        return Err(Error::InvalidEnvelope);
    };
    if object.contains_key("jsonrpc") {
        return Err(Error::JsonrpcHeader);
    }
    let id = object.remove("id").map(Id::parse).transpose()?;
    let method = object
        .remove("method")
        .map(|v| match v {
            Value::String(s) => Ok(s),
            _ => Err(Error::InvalidMethod),
        })
        .transpose()?;
    let result = object.remove("result");
    let error = object.remove("error");
    match (id, method, result, error) {
        (id, Some(method), None, None) => {
            let params = object.remove("params");
            if id.is_some() {
                validate_trace(object.get("trace"))?;
            }
            Ok(match id {
                Some(id) => Message::Request {
                    id,
                    method,
                    params,
                    extra: object,
                },
                None => Message::Notification {
                    method,
                    params,
                    extra: object,
                },
            })
        }
        (Some(id), None, Some(result), None) => Ok(Message::Response {
            id,
            result: Ok(result),
            extra: object,
        }),
        (Some(id), None, None, Some(error)) => {
            let Value::Object(mut error) = error else {
                return Err(Error::InvalidError);
            };
            let code = error
                .remove("code")
                .and_then(|v| v.as_i64())
                .ok_or(Error::InvalidError)?;
            let message = match error.remove("message") {
                Some(Value::String(s)) => s,
                _ => return Err(Error::InvalidError),
            };
            let data = error.remove("data");
            Ok(Message::Response {
                id,
                result: Err(RpcError {
                    code,
                    message,
                    data,
                    extra: error,
                }),
                extra: object,
            })
        }
        _ => Err(Error::InvalidEnvelope),
    }
}

fn validate_trace(trace: Option<&Value>) -> Result<(), Error> {
    let Some(trace) = trace else {
        return Ok(());
    };
    if trace.is_null() {
        return Ok(());
    }
    let trace = trace.as_object().ok_or(Error::InvalidTrace)?;
    for key in ["traceparent", "tracestate"] {
        if trace
            .get(key)
            .is_some_and(|v| !v.is_null() && !v.is_string())
        {
            return Err(Error::InvalidTrace);
        }
    }
    Ok(())
}

impl Message {
    pub fn id(&self) -> Option<&Id> {
        match self {
            Self::Request { id, .. } | Self::Response { id, .. } => Some(id),
            Self::Notification { .. } => None,
        }
    }
    pub fn encode_line(&self) -> Result<Vec<u8>, Error> {
        let mut object = match self {
            Self::Request { extra, .. }
            | Self::Response { extra, .. }
            | Self::Notification { extra, .. } => extra.clone(),
        };
        if ["id", "method", "result", "error", "jsonrpc"]
            .iter()
            .any(|k| object.contains_key(*k))
            || (!matches!(self, Self::Response { .. }) && object.contains_key("params"))
        {
            return Err(Error::ReservedExtra);
        }
        match self {
            Self::Request {
                id, method, params, ..
            } => {
                object.insert("id".into(), id.to_value());
                object.insert("method".into(), json!(method));
                if let Some(params) = params {
                    object.insert("params".into(), params.clone());
                }
            }
            Self::Notification { method, params, .. } => {
                object.insert("method".into(), json!(method));
                if let Some(params) = params {
                    object.insert("params".into(), params.clone());
                }
            }
            Self::Response { id, result, .. } => {
                object.insert("id".into(), id.to_value());
                match result {
                    Ok(result) => {
                        object.insert("result".into(), result.clone());
                    }
                    Err(error) => {
                        let mut detail = error.extra.clone();
                        if ["code", "message", "data"]
                            .iter()
                            .any(|k| detail.contains_key(*k))
                        {
                            return Err(Error::ReservedExtra);
                        }
                        detail.insert("code".into(), json!(error.code));
                        detail.insert("message".into(), json!(error.message));
                        if let Some(data) = &error.data {
                            detail.insert("data".into(), data.clone());
                        }
                        object.insert("error".into(), Value::Object(detail));
                    }
                }
            }
        }
        let value = Value::Object(object);
        classify(value.clone())?;
        let mut line = serde_json::to_vec(&value).map_err(|_| Error::InvalidJson)?;
        line.push(b'\n');
        parse_line(&line)?;
        Ok(line)
    }
}

pub fn encode_request(id: Id, method: &str, params: Value) -> Result<Vec<u8>, Error> {
    Message::Request {
        id,
        method: method.into(),
        params: Some(params),
        extra: Map::new(),
    }
    .encode_line()
}
pub fn encode_result(id: Id, result: Value) -> Result<Vec<u8>, Error> {
    Message::Response {
        id,
        result: Ok(result),
        extra: Map::new(),
    }
    .encode_line()
}
pub fn encode_error(id: Id, error: RpcError) -> Result<Vec<u8>, Error> {
    Message::Response {
        id,
        result: Err(error),
        extra: Map::new(),
    }
    .encode_line()
}
pub fn encode_notification(method: &str, params: Value) -> Result<Vec<u8>, Error> {
    Message::Notification {
        method: method.into(),
        params: Some(params),
        extra: Map::new(),
    }
    .encode_line()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn categories_preserve_signed_string_ids_and_optional_payloads() {
        for id in [
            Id::Integer(i64::MIN),
            Id::Integer(i64::MAX),
            Id::String(String::new()),
            Id::String("call-1".into()),
        ] {
            let request =
                parse_line(&encode_request(id.clone(), "initialize", json!({})).unwrap()).unwrap();
            assert_eq!(request.id(), Some(&id));
            assert_eq!(
                parse_line(&encode_result(id.clone(), Value::Null).unwrap())
                    .unwrap()
                    .id(),
                Some(&id)
            );
            let error = RpcError {
                code: -32601,
                message: "unknown".into(),
                data: Some(Value::Null),
                extra: Map::new(),
            };
            assert_eq!(
                parse_line(&encode_error(id.clone(), error).unwrap())
                    .unwrap()
                    .id(),
                Some(&id)
            );
        }
        assert!(matches!(
            parse_line(br#"{"id":1,"method":"x"}"#).unwrap(),
            Message::Request { params: None, .. }
        ));
        let notification =
            parse_line(&encode_notification("initialized", json!({})).unwrap()).unwrap();
        assert_eq!(notification.id(), None);
    }
    #[test]
    fn malformed_ambiguous_duplicate_and_headers_fail() {
        for line in [
            r#"{"jsonrpc":"2.0","id":1,"result":null}"#,
            r#"{"id":null,"result":null}"#,
            r#"{"id":1.5,"result":null}"#,
            r#"{"id":9223372036854775808,"result":null}"#,
            r#"{"id":1,"result":null,"error":{}}"#,
            r#"{"id":1,"method":"x","result":null}"#,
            r#"{"id":1,"id":2,"result":null}"#,
            r#"{"method":"x","params":{"a":1,"a":2}}"#,
            r#"{"id":1,"error":{"code":1,"message":2}}"#,
            r#"[]"#,
            r#"{}"#,
        ] {
            assert!(parse_line(line.as_bytes()).is_err(), "{line}");
        }
        assert_eq!(parse_line(b"{}\n{}\n"), Err(Error::MultipleLines));
        assert_eq!(
            parse_line(&vec![b' '; MAX_LINE_BYTES + 1]),
            Err(Error::LineTooLong)
        );
        let nested = format!(
            "{}0{}",
            "[".repeat(MAX_DEPTH + 1),
            "]".repeat(MAX_DEPTH + 1)
        );
        assert_eq!(parse_line(nested.as_bytes()), Err(Error::TooDeep));
    }
    #[test]
    fn schema_open_fields_and_trace_round_trip() {
        for line in [
            r#"{"id":-3,"method":"x","trace":{"traceparent":null,"extra":true},"future":1}"#,
            r#"{"id":"x","error":{"code":-1,"message":"","future":true},"future":{}}"#,
        ] {
            let message = parse_line(line.as_bytes()).unwrap();
            assert_eq!(
                parse_line(&message.encode_line().unwrap()).unwrap(),
                message
            );
        }
        assert_eq!(
            parse_line(br#"{"id":1,"method":"x","trace":{"traceparent":3}}"#),
            Err(Error::InvalidTrace)
        );
    }
}
