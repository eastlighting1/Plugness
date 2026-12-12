//! Sequential connection driver over caller-owned transport bytes. Socket/pipe
//! permissions and interruptible timed I/O remain the physical owner's duty.
use crate::{
    ipc_approval::Service, ipc_framing::Decoder, ipc_handshake::Action, ipc_hello::Gate,
    operator_auth::Authority,
};
use plugness_ir::ipc_wire::{self, Frame, Id, Message, RpcError};
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Closed,
    WritePending,
    NoWritePending,
    EncodeFailed,
}
// No Debug: output may contain privileged operation results.
pub struct Step {
    pub consumed: usize,
    pub output: Option<Vec<u8>>,
    pub close: bool,
}
pub trait MessageService {
    fn receive(&mut self, gate: &mut Gate<'_>, message: Message) -> Action;
    fn set_clock(&mut self, clock: i64);
    fn clock(&self) -> i64;
    fn poll_events(&mut self, _gate: &Gate<'_>) -> Result<Vec<Message>, RpcError> {
        Ok(Vec::new())
    }
}
impl MessageService for Service<'_> {
    fn receive(&mut self, gate: &mut Gate<'_>, message: Message) -> Action {
        Service::receive(self, gate, message)
    }
    fn set_clock(&mut self, clock: i64) {
        self.clock = clock;
    }
    fn clock(&self) -> i64 {
        self.clock
    }
}
pub struct Connection<'a> {
    gate: Gate<'a>,
    decoder: Decoder,
    write_pending: bool,
    closed: bool,
}
fn wire_error(error: ipc_wire::Error) -> Message {
    let reason = if error.rpc_code() == -32700 {
        "parse_error"
    } else {
        "invalid_request"
    };
    Message::Response {
        id: Id::Null,
        result: Err(RpcError {
            code: error.rpc_code(),
            message: reason.into(),
            data: Some(json!({"reason":reason})),
        }),
    }
}
impl<'a> Connection<'a> {
    pub(crate) fn with_daemon(
        mut self,
        daemon: std::sync::Arc<crate::serve_operation::RunningDaemon>,
    ) -> Self {
        self.gate.set_daemon(daemon);
        self
    }
    pub fn with_agents(mut self, agents: std::sync::Arc<crate::agent_auth::Registry>) -> Self {
        self.gate.set_agents(agents);
        self
    }
    pub fn new(authority: &'a Authority, id: String) -> Self {
        Self::new_at(authority, id, std::time::Instant::now())
    }
    pub(crate) fn new_at(
        authority: &'a Authority,
        id: String,
        started: std::time::Instant,
    ) -> Self {
        Self {
            gate: Gate::new_at(authority, id, started),
            decoder: Decoder::new(),
            write_pending: false,
            closed: false,
        }
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    pub(crate) fn new_shared(
        authority: std::sync::Arc<Authority>,
        id: String,
        started: std::time::Instant,
    ) -> Connection<'static> {
        Connection {
            gate: Gate::new_shared(authority, id, started),
            decoder: Decoder::new(),
            write_pending: false,
            closed: false,
        }
    }
    pub(crate) fn read_budget(
        &mut self,
        requested: std::time::Duration,
    ) -> Result<std::time::Duration, Error> {
        self.check_deadline()?;
        Ok(self
            .gate
            .hello_remaining()
            .map_or(requested, |remaining| remaining.min(requested)))
    }
    pub fn close(&mut self) {
        self.closed = true;
        self.gate.close();
        let _ = self.decoder.finish();
    }
    /// Physical I/O must call this on its timer even without incoming bytes.
    pub fn check_deadline(&mut self) -> Result<(), Error> {
        if self.closed {
            return Err(Error::Closed);
        }
        if self.gate.check_deadline().is_err() {
            self.close();
            return Err(Error::Closed);
        }
        Ok(())
    }
    /// A failed or ambiguous flush permanently closes; committed operations
    /// are never replayed. A successful acknowledgement allows the next frame.
    pub fn acknowledge_write(&mut self, success: bool) -> Result<(), Error> {
        if !self.write_pending {
            return Err(Error::NoWritePending);
        }
        self.write_pending = false;
        if !success {
            self.close();
        }
        Ok(())
    }
    pub fn events(&mut self, service: &mut impl MessageService) -> Result<Option<Vec<u8>>, Error> {
        if self.closed || self.write_pending {
            return Ok(None);
        }
        let messages = service
            .poll_events(&self.gate)
            .map_err(|_| self.encoding_failed())?;
        let mut bytes = Vec::new();
        for message in messages {
            let line = ipc_wire::encode_line(&message).map_err(|_| self.encoding_failed())?;
            if bytes.len() + line.len() > ipc_wire::MAX_LINE_BYTES {
                return Err(self.encoding_failed());
            }
            bytes.extend(line);
        }
        if bytes.is_empty() {
            Ok(None)
        } else {
            self.write_pending = true;
            Ok(Some(bytes))
        }
    }
    /// Idle transports need a dispatch clock only when a subscribed stream can
    /// emit events. Hello expiry uses its original monotonic deadline instead.
    pub(crate) fn has_event_subscriptions(&self) -> Result<bool, Error> {
        self.gate
            .subscriptions
            .lock()
            .map(|subscriptions| !subscriptions.is_empty())
            .map_err(|_| Error::EncodeFailed)
    }
    pub fn finish(&mut self) {
        self.close();
    }
    fn output(&mut self, consumed: usize, bytes: Vec<u8>, close: bool) -> Step {
        if close {
            self.close();
        }
        self.write_pending = !bytes.is_empty();
        Step {
            consumed,
            output: (!bytes.is_empty()).then_some(bytes),
            close,
        }
    }
    fn encoding_failed(&mut self) -> Error {
        self.close();
        Error::EncodeFailed
    }
    /// Processes at most one complete line. The caller retains the unconsumed
    /// suffix and must acknowledge bounded flushing before feeding it again.
    pub fn feed(&mut self, service: &mut impl MessageService, bytes: &[u8]) -> Result<Step, Error> {
        self.check_deadline()?;
        if self.write_pending {
            return Err(Error::WritePending);
        }
        let step = match self.decoder.feed(bytes) {
            Ok(step) => step,
            Err(_) => {
                let output = ipc_wire::encode_line(&wire_error(ipc_wire::Error::LineTooLong))
                    .map_err(|_| self.encoding_failed())?;
                return Ok(self.output(0, output, true));
            }
        };
        let Some(frame) = step.frame else {
            return Ok(Step {
                consumed: step.consumed,
                output: None,
                close: false,
            });
        };
        let parsed = match ipc_wire::parse_line(&frame) {
            Ok(parsed) => parsed,
            Err(error) => {
                let output = ipc_wire::encode_line(&wire_error(error))
                    .map_err(|_| self.encoding_failed())?;
                return Ok(self.output(step.consumed, output, error.requires_close()));
            }
        };
        let batch = matches!(&parsed, Frame::Batch(_));
        let entries = match parsed {
            Frame::Single(message) => vec![Ok(message)],
            Frame::Batch(entries) => entries,
        };
        let mut replies = Vec::new();
        let mut reply_bytes = if batch { 3usize } else { 0 };
        for entry in entries {
            let action = match entry {
                Ok(message) => service.receive(&mut self.gate, message),
                Err(error) => Action::Reply {
                    message: wire_error(error),
                    close: error.requires_close(),
                },
            };
            let close = match action {
                Action::Reply { message, close } => {
                    let encoded =
                        ipc_wire::encode_line(&message).map_err(|_| self.encoding_failed())?;
                    let size = if batch {
                        encoded.len() - 1 + usize::from(!replies.is_empty())
                    } else {
                        encoded.len()
                    };
                    reply_bytes = reply_bytes
                        .checked_add(size)
                        .ok_or_else(|| self.encoding_failed())?;
                    if reply_bytes > ipc_wire::MAX_LINE_BYTES {
                        return Err(self.encoding_failed());
                    }
                    replies.push(message);
                    close
                }
                Action::Silent { close } => close,
                Action::Dispatch(_) => unreachable!("approval service completes dispatch"),
            };
            if close || self.gate.is_closed() {
                self.close();
                break;
            }
        }
        let output = if batch {
            ipc_wire::encode_batch_responses(&replies)
        } else if let Some(reply) = replies.first() {
            ipc_wire::encode_line(reply)
        } else {
            Ok(Vec::new())
        }
        .map_err(|_| self.encoding_failed())?;
        Ok(self.output(step.consumed, output, self.closed))
    }
}
impl Drop for Connection<'_> {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite_store::{Options, Store};
    use plugness_types::DomainId;
    use serde_json::Value;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "plugness-ipc-connection-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn line(value: Value) -> Vec<u8> {
        let mut bytes = serde_json::to_vec(&value).unwrap();
        bytes.push(b'\n');
        bytes
    }
    fn hello(token: &str) -> Value {
        json!({"jsonrpc":"2.0","id":"hello","method":"ipc.hello","params":{
        "protocol":1,"role":"operator","token":token,"client":{"name":"fixture","version":"1","language":"rust"}}})
    }
    #[test]
    fn chunked_connection_requires_flush_before_next_frame() {
        let fixture = Fixture::new();
        let domain: DomainId = "default".parse().unwrap();
        let mut store = Store::open(&fixture.0, &domain, Options::default()).unwrap();
        let mut service = Service {
            store: &mut store,
            domain: &domain,
            clock: 1,
            secrets: &[],
        };
        let authority = Authority::generate().unwrap();
        let mut connection = Connection::new(&authority, "c-1".into());
        authority.test_with_token(|token| {
            let first = line(hello(token));
            let second = line(json!({"jsonrpc":"2.0","id":2,"method":"unknown"}));
            assert!(
                connection
                    .feed(&mut service, &first[..3])
                    .unwrap()
                    .output
                    .is_none()
            );
            let joined = [&first[3..], &second].concat();
            let step = connection.feed(&mut service, &joined).unwrap();
            assert_eq!(step.consumed, first.len() - 3);
            let response: Value = serde_json::from_slice(&step.output.unwrap()).unwrap();
            assert_eq!(response["result"]["role"], "operator");
            assert!(matches!(
                connection.feed(&mut service, &second),
                Err(Error::WritePending)
            ));
            connection.acknowledge_write(true).unwrap();
            let step = connection
                .feed(&mut service, &joined[step.consumed..])
                .unwrap();
            let response: Value = serde_json::from_slice(&step.output.unwrap()).unwrap();
            assert_eq!(response["id"], 2);
            assert_eq!(response["error"]["code"], -32601);
            connection.acknowledge_write(false).unwrap();
            assert!(connection.is_closed());
            assert!(matches!(
                connection.feed(&mut service, &second),
                Err(Error::Closed)
            ));
        });
    }
    #[test]
    fn mixed_batch_preserves_ids_and_suppresses_notifications() {
        let fixture = Fixture::new();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&fixture.0, &domain, Options::default()).unwrap();
        let mut service = Service {
            store: &mut store,
            domain: &domain,
            clock: 1,
            secrets: &[],
        };
        let authority = Authority::generate().unwrap();
        let mut connection = Connection::new(&authority, "c-2".into());
        authority.test_with_token(|token| {
            let step = connection.feed(&mut service,&line(json!([hello(token),
                {"jsonrpc":"2.0","method":"unknown"},7,
                {"jsonrpc":"2.0","id":9,"method":"approval.decide","params":{"request_id":"apr-999","decision":"approve"}}
            ]))).unwrap();
            let response: Value = serde_json::from_slice(&step.output.unwrap()).unwrap();
            assert_eq!(response.as_array().unwrap().len(),3);
            assert_eq!(response[0]["id"],"hello");
            assert_eq!(response[1]["id"],Value::Null);
            assert_eq!(response[1]["error"]["code"],-32600);
            assert_eq!(response[2]["id"],9);
            assert_eq!(response[2]["result"]["diagnostics"][0]["code"],"PLG-9041");
            connection.acknowledge_write(true).unwrap();
            let silent = connection.feed(&mut service,&line(json!([{"jsonrpc":"2.0","method":"unknown"}]))).unwrap();
            assert!(silent.output.is_none());
            assert!(!silent.close);
            assert_eq!(connection.acknowledge_write(true),Err(Error::NoWritePending));
        });
    }
    #[test]
    fn failed_auth_stops_batch_and_oversize_or_eof_closes() {
        let fixture = Fixture::new();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&fixture.0, &domain, Options::default()).unwrap();
        let mut service = Service {
            store: &mut store,
            domain: &domain,
            clock: 1,
            secrets: &[],
        };
        let authority = Authority::generate().unwrap();
        let mut connection = Connection::new(&authority, "c-3".into());
        authority.test_with_token(|token| {
            let step = connection
                .feed(&mut service, &line(json!([hello("wrong"), hello(token)])))
                .unwrap();
            assert!(step.close);
            let response: Value = serde_json::from_slice(&step.output.unwrap()).unwrap();
            assert_eq!(response.as_array().unwrap().len(), 1);
            assert_eq!(response[0]["error"]["code"], -32012);
        });
        let mut connection = Connection::new(&authority, "c-4".into());
        let step = connection
            .feed(&mut service, &vec![b'x'; ipc_wire::MAX_LINE_BYTES])
            .unwrap();
        assert!(step.close);
        let response: Value = serde_json::from_slice(&step.output.unwrap()).unwrap();
        assert_eq!(response["error"]["code"], -32600);
        let mut connection = Connection::new(&authority, "c-5".into());
        assert!(
            connection
                .feed(&mut service, b"{\"token\":")
                .unwrap()
                .output
                .is_none()
        );
        connection.finish();
        assert!(connection.is_closed());
        assert!(matches!(
            connection.feed(&mut service, b"1}\n"),
            Err(Error::Closed)
        ));
    }
}
