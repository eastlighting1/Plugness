//! Wire-to-authentication adapter. The transport must honor `close` after
//! flushing a reply and must bound that flush; this module performs no I/O.
use crate::ipc_hello::{Gate, Outcome};
use plugness_ir::ipc_wire::{Message, RpcError};

// Dispatch may carry sensitive params: deliberately no Debug implementation.
pub enum Action {
    Reply { message: Message, close: bool },
    Dispatch(Message),
    Silent { close: bool },
}
pub fn receive(gate: &mut Gate<'_>, message: Message) -> Action {
    let (id, method, params) = match &message {
        Message::Request { id, method, params } => (Some(id), method, params),
        Message::Notification { method, params } => (None, method, params),
        Message::Response { .. } => {
            // No server-initiated requests exist in this handshake layer.
            gate.close();
            return Action::Silent { close: true };
        }
    };
    match gate.receive(method, params.as_ref(), id.is_none()) {
        Ok(Outcome::Dispatch) => Action::Dispatch(message),
        Ok(Outcome::Initialized(result)) => Action::Reply {
            message: Message::Response {
                id: id.expect("hello requires request").clone(),
                result: Ok(result),
            },
            close: false,
        },
        Err(failure) => {
            if let Some(id) = id.filter(|_| failure.respond) {
                Action::Reply {
                    message: Message::Response {
                        id: id.clone(),
                        result: Err(RpcError {
                            code: failure.code,
                            message: failure.reason.into(),
                            data: Some(failure.data()),
                        }),
                    },
                    close: failure.close,
                }
            } else {
                Action::Silent {
                    close: failure.close,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operator_auth::Authority;
    use plugness_ir::ipc_wire::{self, Frame};
    use serde_json::json;

    fn request(value: serde_json::Value) -> Message {
        let mut bytes = serde_json::to_vec(&value).unwrap();
        bytes.push(b'\n');
        let Frame::Single(message) = ipc_wire::parse_line(&bytes).ok().unwrap() else {
            panic!("single")
        };
        message
    }
    #[test]
    fn wire_errors_correlate_without_echoing_credentials() {
        for id in [json!("hello-id"), json!(17), json!(null)] {
            let authority = Authority::generate().unwrap();
            let mut gate = Gate::new(&authority, "c-1".into());
            let message = request(
                json!({"jsonrpc":"2.0","id":id,"method":"ipc.hello","params":{
                "protocol":1,"role":"operator","token":"secret-not-to-echo",
                "client":{"name":"test","version":"1","language":"rust"}}}),
            );
            let Action::Reply { message, close } = receive(&mut gate, message) else {
                panic!("reply")
            };
            assert!(close);
            let value = message.to_value();
            assert_eq!(value["id"], id);
            assert_eq!(value["error"]["code"], -32012);
            assert_eq!(value["error"]["data"]["reason"], "ipc_unauthorized");
            let bytes = ipc_wire::encode_line(&message).unwrap();
            assert!(
                !String::from_utf8(bytes)
                    .unwrap()
                    .contains("secret-not-to-echo")
            );
            assert!(gate.operator().is_err());
        }
    }
    #[test]
    fn notifications_never_reply_or_initialize_and_early_requests_are_refused() {
        let authority = Authority::generate().unwrap();
        let mut gate = Gate::new(&authority, "c-2".into());
        for method in ["ipc.hello", "approval.decide"] {
            assert!(matches!(
                receive(&mut gate, request(json!({"jsonrpc":"2.0","method":method}))),
                Action::Silent { close: false }
            ));
            assert!(gate.operator().is_err());
        }
        let Action::Reply { message, close } = receive(
            &mut gate,
            request(json!({"jsonrpc":"2.0","id":1,"method":"approval.decide"})),
        ) else {
            panic!("reply")
        };
        assert!(!close);
        assert_eq!(message.to_value()["error"]["code"], -32010);
        let response = request(json!({"jsonrpc":"2.0","id":1,"result":{}}));
        assert!(matches!(
            receive(&mut gate, response),
            Action::Silent { close: true }
        ));
        assert!(gate.is_closed());
    }
}
