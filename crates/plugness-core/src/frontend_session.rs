//! Sequential FEP sessions over caller-owned streams. A process supervisor must
//! enforce deadlines and kill on transport/protocol failure; these methods block.
use crate::{
    frontend_handshake::{self, Negotiated},
    frontend_wire::{self, Response},
};
use serde_json::Value;
use std::io::{BufRead, Write};

#[derive(Debug)]
pub enum Error {
    NotInitialized,
    AlreadyInitialized,
    FailedSession,
    Negotiation(frontend_handshake::Error),
    Wire(frontend_wire::Error),
    HandshakeRejected(Response),
}
enum State {
    New,
    Ready(Negotiated),
    Failed,
}

pub struct Session<R, W> {
    reader: R,
    writer: W,
    state: State,
    next_id: u64,
    max_line: usize,
    max_output: usize,
}
impl<R: BufRead, W: Write> Session<R, W> {
    pub fn frontend_version(&self) -> Option<&str> {
        match &self.state {
            State::Ready(negotiated) => Some(negotiated.version()),
            _ => None,
        }
    }
    pub fn new(reader: R, writer: W, max_line: usize, max_output: usize) -> Self {
        Self {
            reader,
            writer,
            state: State::New,
            next_id: 1,
            max_line,
            max_output,
        }
    }
    pub fn handshake(&mut self, expected_name: &str, core_version: &str) -> Result<(), Error> {
        match self.state {
            State::New => (),
            State::Ready(_) => return Err(Error::AlreadyInitialized),
            State::Failed => return Err(Error::FailedSession),
        }
        let params = frontend_handshake::params(core_version).map_err(Error::Negotiation)?;
        let response = self.exchange("handshake", params)?;
        self.state = State::Failed;
        let Response::Result(result) = response else {
            return Err(Error::HandshakeRejected(response));
        };
        let negotiated =
            Negotiated::from_result(expected_name, &result).map_err(Error::Negotiation)?;
        self.state = State::Ready(negotiated);
        Ok(())
    }
    pub fn call(&mut self, method: &str, params: Value) -> Result<Response, Error> {
        match &self.state {
            State::New => return Err(Error::NotInitialized),
            State::Failed => return Err(Error::FailedSession),
            State::Ready(negotiated) => negotiated
                .require_method(method)
                .map_err(Error::Negotiation)?,
        }
        let response = self.exchange(method, params)?;
        if matches!(&response, Response::Error { code: -32601, .. }) {
            self.state = State::Failed;
            return Err(Error::Wire(frontend_wire::Error::Protocol(
                "negotiated method not implemented",
            )));
        }
        Ok(response)
    }
    fn exchange(&mut self, method: &str, params: Value) -> Result<Response, Error> {
        let id = self.next_id;
        let Some(next) = id.checked_add(1) else {
            self.state = State::Failed;
            return Err(Error::FailedSession);
        };
        self.next_id = next;
        let bytes = frontend_wire::request(id, method, params);
        if let Err(error) = self
            .writer
            .write_all(&bytes)
            .and_then(|()| self.writer.flush())
        {
            self.state = State::Failed;
            return Err(Error::Wire(frontend_wire::Error::Io(error)));
        }
        match frontend_wire::read_response(&mut self.reader, id, self.max_line, self.max_output) {
            Ok(response) => Ok(response),
            Err(error) => {
                self.state = State::Failed;
                Err(Error::Wire(error))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;
    fn input(second: Value) -> Cursor<Vec<u8>> {
        let handshake = json!({"jsonrpc":"2.0","id":1,"result":{"name":"yaml","version":"0.1.0","protocol":1,"irVersion":plugness_types::IR_VERSION,"irVersions":[plugness_types::IR_VERSION],"capabilities":["fmt"]}});
        let mut bytes = Vec::new();
        for response in [handshake, second] {
            bytes.extend(serde_json::to_vec(&response).unwrap());
            bytes.push(b'\n');
        }
        Cursor::new(bytes)
    }
    #[test]
    fn enforces_handshake_and_does_not_send_unsupported_requests() {
        let mut output = Vec::new();
        let mut session = Session::new(
            input(json!({"jsonrpc":"2.0","id":2,"result":{}})),
            &mut output,
            4096,
            4096,
        );
        assert!(matches!(
            session.call("compile", json!({})),
            Err(Error::NotInitialized)
        ));
        session.handshake("yaml", "0.1.0").unwrap();
        assert!(matches!(
            session.handshake("yaml", "0.1.0"),
            Err(Error::AlreadyInitialized)
        ));
        assert!(matches!(
            session.call("query", json!({})),
            Err(Error::Negotiation(
                frontend_handshake::Error::UnsupportedMethod
            ))
        ));
        assert_eq!(
            session.call("compile", json!({})).unwrap(),
            Response::Result(json!({}))
        );
        drop(session);
        let requests: Vec<Value> = output
            .split(|b| *b == b'\n')
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice(line).unwrap())
            .collect();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0]["method"], "handshake");
        assert_eq!(requests[1]["method"], "compile");
        assert_eq!(requests[1]["id"], 2);
    }
    #[test]
    fn protocol_failure_poisoning_prevents_reuse() {
        for second in [
            json!({"jsonrpc":"2.0","id":99,"result":{}}),
            json!({"jsonrpc":"2.0","id":2,"error":{"code":-32601,"message":"not found","data":{"reason":"method_not_found"}}}),
        ] {
            let mut output = Vec::new();
            let mut session = Session::new(input(second), &mut output, 4096, 4096);
            session.handshake("yaml", "0.1.0").unwrap();
            assert!(matches!(
                session.call("fmt", json!({})),
                Err(Error::Wire(_))
            ));
            assert!(matches!(
                session.call("compile", json!({})),
                Err(Error::FailedSession)
            ));
        }
    }
}
