//! Pure connection handshake/correlation; transport and authorization are external.
use crate::codex_wire::{Id, Message, RpcError};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

pub const MAX_PENDING: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    New,
    AwaitInitialize,
    AwaitInitializedWrite,
    Ready,
    Closed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    WrongState,
    InvalidClientInfo,
    InvalidMethod,
    PendingLimit,
    IdExhausted,
    UnexpectedResponse,
    InvalidInitializeResult,
    Remote(RpcError),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Caller must successfully write this frame, then mark_initialized_sent.
    SendInitialized {
        message: Message,
        result: Value,
        extra: Map<String, Value>,
    },
    Response {
        id: Id,
        result: Result<Value, RpcError>,
        extra: Map<String, Value>,
    },
    /// Surface only: caller must authorize or reject and answer the same ID.
    ServerRequest {
        id: Id,
        method: String,
        params: Option<Value>,
        extra: Map<String, Value>,
    },
    /// No response must be sent for this event.
    Notification {
        method: String,
        params: Option<Value>,
        extra: Map<String, Value>,
    },
}

#[derive(Debug)]
pub struct Connection {
    state: State,
    next_id: i64,
    pending: BTreeSet<Id>,
}

impl Default for Connection {
    fn default() -> Self {
        Self::new()
    }
}

impl Connection {
    pub fn new() -> Self {
        Self {
            state: State::New,
            next_id: 2,
            pending: BTreeSet::new(),
        }
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
    pub fn close(&mut self) {
        self.state = State::Closed;
        self.pending.clear();
    }

    pub fn begin_initialize(&mut self, name: &str, version: &str) -> Result<Message, Error> {
        self.begin_initialize_with_experimental(name, version, false)
    }
    pub fn begin_initialize_with_experimental(&mut self, name: &str, version: &str, experimental: bool) -> Result<Message, Error> {
        if self.state != State::New {
            return Err(Error::WrongState);
        }
        // Local bounds, not claims about the server's schema restrictions.
        if name.is_empty() || version.is_empty() || name.len() > 256 || version.len() > 256 {
            return Err(Error::InvalidClientInfo);
        }
        self.state = State::AwaitInitialize;
        Ok(Message::Request {
            id: Id::Integer(1),
            method: "initialize".into(),
            params: Some(
                json!({"clientInfo":{"name":name,"version":version},"capabilities":{"experimentalApi":experimental}}),
            ),
            extra: Map::new(),
        })
    }

    pub fn mark_initialized_sent(&mut self) -> Result<(), Error> {
        if self.state != State::AwaitInitializedWrite {
            return Err(Error::WrongState);
        }
        self.state = State::Ready;
        Ok(())
    }

    /// Queues a request for the caller to write. Write failure must close the connection.
    pub fn request(&mut self, method: &str, params: Option<Value>) -> Result<Message, Error> {
        if self.state != State::Ready {
            return Err(Error::WrongState);
        }
        if method.is_empty()
            || method.len() > 256
            || method.chars().any(char::is_control)
            || matches!(method, "initialize" | "initialized")
        {
            return Err(Error::InvalidMethod);
        }
        if self.pending.len() >= MAX_PENDING {
            return Err(Error::PendingLimit);
        }
        let next = self.next_id.checked_add(1).ok_or(Error::IdExhausted)?;
        let id = Id::Integer(self.next_id);
        self.next_id = next;
        self.pending.insert(id.clone());
        Ok(Message::Request {
            id,
            method: method.into(),
            params,
            extra: Map::new(),
        })
    }

    /// Input must already pass codex_wire envelope and bounded frame validation.
    pub fn receive(&mut self, message: Message) -> Result<Event, Error> {
        if matches!(self.state, State::New | State::Closed) {
            return Err(Error::WrongState);
        }
        match message {
            Message::Request {
                id,
                method,
                params,
                extra,
            } => Ok(Event::ServerRequest {
                id,
                method,
                params,
                extra,
            }),
            Message::Notification {
                method,
                params,
                extra,
            } => Ok(Event::Notification {
                method,
                params,
                extra,
            }),
            Message::Response { id, result, extra } => {
                if self.state == State::AwaitInitialize {
                    if id != Id::Integer(1) {
                        self.close();
                        return Err(Error::UnexpectedResponse);
                    }
                    let result = match result {
                        Ok(value) => value,
                        Err(error) => {
                            self.close();
                            return Err(Error::Remote(error));
                        }
                    };
                    if !valid_initialize(&result) {
                        self.close();
                        return Err(Error::InvalidInitializeResult);
                    }
                    self.state = State::AwaitInitializedWrite;
                    Ok(Event::SendInitialized {
                        message: Message::Notification {
                            method: "initialized".into(),
                            params: Some(json!({})),
                            extra: Map::new(),
                        },
                        result,
                        extra,
                    })
                } else if self.state == State::Ready && self.pending.remove(&id) {
                    Ok(Event::Response { id, result, extra })
                } else {
                    self.close();
                    Err(Error::UnexpectedResponse)
                }
            }
        }
    }
}

fn valid_initialize(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    ["codexHome", "platformFamily", "platformOs", "userAgent"]
        .iter()
        .all(|key| object.get(*key).is_some_and(Value::is_string))
        && object["codexHome"].as_str().is_some_and(absolute_path)
}

fn absolute_path(path: &str) -> bool {
    if path.contains('\0') {
        return false;
    }
    // Accept either server-platform family independently of the client OS.
    path.starts_with('/')
        || path.starts_with("\\\\")
        || (path.len() >= 3
            && path.as_bytes()[0].is_ascii_alphabetic()
            && path.as_bytes()[1] == b':'
            && matches!(path.as_bytes()[2], b'/' | b'\\'))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn response(id: Id, result: Result<Value, RpcError>) -> Message {
        Message::Response {
            id,
            result,
            extra: Map::new(),
        }
    }
    fn initialized() -> Value {
        json!({"codexHome":"C:\\project\\home","platformFamily":"windows","platformOs":"windows","userAgent":"codex/0.118.0"})
    }
    fn ready() -> Connection {
        let mut connection = Connection::new();
        connection.begin_initialize("plugness", "0.1").unwrap();
        connection
            .receive(response(Id::Integer(1), Ok(initialized())))
            .unwrap();
        connection.mark_initialized_sent().unwrap();
        connection
    }
    #[test]
    fn handshake_requires_notification_write_and_disables_experiments() {
        let mut connection = Connection::new();
        assert_eq!(
            connection.request("thread/start", None),
            Err(Error::WrongState)
        );
        let Message::Request { params, .. } =
            connection.begin_initialize("plugness", "0.1").unwrap()
        else {
            panic!()
        };
        assert_eq!(params.unwrap()["capabilities"]["experimentalApi"], false);
        assert_eq!(
            connection.begin_initialize("plugness", "0.1"),
            Err(Error::WrongState)
        );
        let Event::SendInitialized { message, .. } = connection
            .receive(response(Id::Integer(1), Ok(initialized())))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(
            message,
            Message::Notification {
                method: "initialized".into(),
                params: Some(json!({})),
                extra: Map::new()
            }
        );
        assert_eq!(
            connection.request("thread/start", None),
            Err(Error::WrongState)
        );
        connection.mark_initialized_sent().unwrap();
        assert!(connection.request("thread/start", Some(json!({}))).is_ok());
        assert_eq!(
            connection.request("initialize", None),
            Err(Error::InvalidMethod)
        );
    }
    #[test]
    fn experimental_handshake_requires_explicit_opt_in() {
        let mut connection = Connection::new();
        let Message::Request { params, .. } = connection.begin_initialize_with_experimental("plugness", "0.1", true).unwrap() else { panic!() };
        assert_eq!(params.unwrap()["capabilities"]["experimentalApi"], true);
        assert_eq!(connection.begin_initialize_with_experimental("plugness", "0.1", true), Err(Error::WrongState));
    }
    #[test]
    fn bad_initialize_id_shape_and_remote_error_close() {
        for (id, result, error) in [
            (
                Id::String("1".into()),
                initialized(),
                Error::UnexpectedResponse,
            ),
            (Id::Integer(1), json!({}), Error::InvalidInitializeResult),
        ] {
            let mut connection = Connection::new();
            connection.begin_initialize("p", "1").unwrap();
            assert_eq!(connection.receive(response(id, Ok(result))), Err(error));
            assert_eq!(connection.state(), State::Closed);
        }
        let mut connection = Connection::new();
        connection.begin_initialize("p", "1").unwrap();
        let error = RpcError {
            code: -1,
            message: "raw failure".into(),
            data: Some(json!({"why":"x"})),
            extra: Map::from_iter([("trace".into(), json!(2))]),
        };
        assert_eq!(
            connection.receive(response(Id::Integer(1), Err(error.clone()))),
            Err(Error::Remote(error))
        );
        assert_eq!(connection.state(), State::Closed);
    }
    #[test]
    fn responses_correlate_and_pending_is_bounded() {
        let mut connection = ready();
        for _ in 0..MAX_PENDING {
            connection.request("thread/read", None).unwrap();
        }
        assert_eq!(
            connection.request("thread/read", None),
            Err(Error::PendingLimit)
        );
        connection
            .receive(response(Id::Integer(2), Ok(json!({}))))
            .unwrap();
        assert_eq!(connection.pending_count(), MAX_PENDING - 1);
        assert!(connection.request("thread/read", None).is_ok());
        assert_eq!(
            connection.receive(response(Id::Integer(2), Ok(json!({})))),
            Err(Error::UnexpectedResponse)
        );
        assert_eq!(connection.pending_count(), 0);
    }
    #[test]
    fn server_requests_and_notifications_are_surfaced_without_replies() {
        let mut connection = ready();
        assert!(matches!(
            connection
                .receive(Message::Request {
                    id: Id::String("server-1".into()),
                    method: "item/commandExecution/requestApproval".into(),
                    params: Some(json!({})),
                    extra: Map::new()
                })
                .unwrap(),
            Event::ServerRequest { .. }
        ));
        assert!(matches!(
            connection
                .receive(Message::Notification {
                    method: "serverRequest/resolved".into(),
                    params: Some(json!({"requestId":"server-1","threadId":"t"})),
                    extra: Map::new()
                })
                .unwrap(),
            Event::Notification { .. }
        ));
        assert_eq!(connection.pending_count(), 0);
        connection.close();
        assert_eq!(
            connection.begin_initialize("p", "1"),
            Err(Error::WrongState)
        );
        assert!(Connection::new().begin_initialize("p", "1").is_ok());
    }
}
