//! FEP line framing and JSON-RPC response validation (IF-FEP-01/02/04/07/13).
//! Process deadlines, initialization and capability negotiation are separate.
use serde_json::{Value, json};
use std::io::{self, BufRead};

pub const MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_LINE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    OutputTooLarge,
    Protocol(&'static str),
}
#[derive(Debug, PartialEq)]
pub enum Response {
    Result(Value),
    Error {
        code: i64,
        message: String,
        data: Value,
    },
}

pub fn request(id: u64, method: &str, params: Value) -> Vec<u8> {
    let mut bytes =
        serde_json::to_vec(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .expect("JSON values serialize");
    bytes.push(b'\n');
    bytes
}

/// Consume exactly one LF-terminated frame, preserving any buffered next frame.
/// Limits count the wire bytes including LF; allocation never exceeds the cap.
pub fn read_response<R: BufRead>(
    reader: &mut R,
    expected_id: u64,
    max_line: usize,
    max_output: usize,
) -> Result<Response, Error> {
    let cap = max_line.min(max_output);
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().map_err(Error::Io)?;
        if available.is_empty() {
            return Err(Error::Protocol("response ended before newline"));
        }
        let newline = available.iter().position(|byte| *byte == b'\n');
        let take = newline.map_or(available.len(), |index| index + 1);
        if take > cap.saturating_sub(line.len()) {
            return Err(Error::OutputTooLarge);
        }
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        if newline.is_some() {
            break;
        }
    }
    let value: Value = plugness_ir::document::parse_unique_json(&line)
        .map_err(|_| Error::Protocol("response is not unambiguous UTF-8 JSON"))?;
    let object = value
        .as_object()
        .ok_or(Error::Protocol("response must be an object"))?;
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(Error::Protocol("invalid JSON-RPC version"));
    }
    if object.get("id").and_then(Value::as_u64) != Some(expected_id) {
        return Err(Error::Protocol("response id does not match request"));
    }
    match (object.get("result"), object.get("error")) {
        (Some(result), None) => Ok(Response::Result(result.clone())),
        (None, Some(error)) => {
            let code = error
                .get("code")
                .and_then(Value::as_i64)
                .ok_or(Error::Protocol("error code missing"))?;
            if ![
                -32700, -32600, -32601, -32602, -32603, -32001, -32002, -32003, -32004,
            ]
            .contains(&code)
            {
                return Err(Error::Protocol("unsupported FEP error code"));
            }
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .ok_or(Error::Protocol("error message missing"))?;
            let data = error
                .get("data")
                .filter(|data| data.get("reason").and_then(Value::as_str).is_some())
                .ok_or(Error::Protocol("error reason missing"))?;
            Ok(Response::Error {
                code,
                message: message.into(),
                data: data.clone(),
            })
        }
        _ => Err(Error::Protocol(
            "response requires exactly one result or error",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor};

    #[test]
    fn rejects_duplicate_members_without_imposing_ir_byte_limit_on_transport() {
        for text in [
            r#"{"jsonrpc":"2.0","id":2,"id":1,"result":null}"#,
            r#"{"jsonrpc":"2.0","id":1,"result":{"key":1,"\u006bey":2}}"#,
            r#"{"jsonrpc":"2.0","id":1,"result":[{"x":1,"x":2}]}"#,
        ] {
            let bytes = format!("{text}\n");
            assert!(matches!(
                read_response(&mut Cursor::new(bytes), 1, 4096, 4096),
                Err(Error::Protocol(_))
            ));
        }
        let payload = "x".repeat(plugness_types::parameters::defaults::IR_MAX_BYTES + 1);
        let mut bytes =
            serde_json::to_vec(&json!({"jsonrpc":"2.0","id":1,"result":payload})).unwrap();
        bytes.push(b'\n');
        let Response::Result(result) = read_response(
            &mut Cursor::new(bytes),
            1,
            MAX_LINE_BYTES,
            MAX_RESPONSE_BYTES,
        )
        .unwrap() else {
            panic!("result");
        };
        assert_eq!(result.as_str().unwrap().len(), payload.len());
    }

    #[test]
    fn fragmented_frames_preserve_boundaries_and_escape_request_newlines() {
        let bytes = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":null}\n";
        let stream = [bytes.as_slice(), bytes.as_slice()].concat();
        let mut reader = BufReader::with_capacity(3, Cursor::new(stream));
        for _ in 0..2 {
            assert_eq!(
                read_response(&mut reader, 1, bytes.len(), bytes.len()).unwrap(),
                Response::Result(Value::Null)
            );
        }
        let encoded = request(1, "compile", json!({"text":"first\nsecond"}));
        assert_eq!(encoded.iter().filter(|byte| **byte == b'\n').count(), 1);
        assert_eq!(
            serde_json::from_slice::<Value>(&encoded).unwrap()["params"]["text"],
            "first\nsecond"
        );
    }

    #[test]
    fn rejects_banners_wrong_ids_malformed_errors_and_oversized_frames() {
        for bytes in [
            b"banner\n".as_slice(),
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":0}\n",
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":0,\"error\":null}\n",
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"error\":{\"code\":-32601,\"message\":\"missing reason\"}}\n",
            b"{\"id\":1,\"result\":0}\n",
            b"{}",
            b"\xff\n",
        ] {
            assert!(matches!(read_response(&mut Cursor::new(bytes), 1, 1024, 1024), Err(Error::Protocol(_))));
        }
        for (line, output) in [(4, 100), (100, 4)] {
            assert!(matches!(
                read_response(
                    &mut BufReader::with_capacity(2, Cursor::new(b"12345")),
                    1,
                    line,
                    output
                ),
                Err(Error::OutputTooLarge)
            ));
        }
        let error = json!({"jsonrpc":"2.0","id":1,"error":{"code":-32004,"message":"failed","data":{"reason":"frontend_failure"}}});
        let mut bytes = serde_json::to_vec(&error).unwrap();
        bytes.push(b'\n');
        assert!(matches!(
            read_response(&mut Cursor::new(bytes), 1, 1024, 1024).unwrap(),
            Response::Error { code: -32004, .. }
        ));
    }
}
