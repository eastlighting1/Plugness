//! Actual Codex 0.118 approval envelopes; replies are not approval authority.
use crate::{
    codex_wire::{Id, Message},
    decision::Level,
};
use serde_json::{Map, Value, json};

pub const COMMAND_METHOD: &str = "item/commandExecution/requestApproval";
pub const FILE_METHOD: &str = "item/fileChange/requestApproval";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Command,
    ManagedNetwork,
    FileChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Evidence {
    pub command: bool,
    pub file_paths: bool,
    pub network: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    id: Id,
    thread: String,
    turn: String,
    item: String,
    params: Value,
    kind: Kind,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Response(Message),
    AwaitApproval,
}

impl Parsed {
    pub fn parse(message: &Message) -> Result<Self, &'static str> {
        // Validate the complete programmatically constructed envelope too.
        message
            .encode_line()
            .map_err(|_| "invalid_approval_envelope")?;
        let Message::Request {
            id,
            method,
            params: Some(params),
            ..
        } = message
        else {
            return Err("not_approval_request");
        };
        let mut kind = match method.as_str() {
            COMMAND_METHOD => Kind::Command,
            FILE_METHOD => Kind::FileChange,
            _ => return Err("unsupported_approval_method"),
        };
        let object = params.as_object().ok_or("invalid_approval_params")?;
        let thread = identity(object, "threadId")?;
        let turn = identity(object, "turnId")?;
        let item = identity(object, "itemId")?;
        nullable_string(object, "reason")?;
        if kind == Kind::FileChange {
            nullable_string(object, "grantRoot")?;
        } else {
            for key in ["approvalId", "command", "cwd"] {
                nullable_string(object, key)?;
            }
            if let Some(network) = object
                .get("networkApprovalContext")
                .filter(|v| !v.is_null())
            {
                let network = network.as_object().ok_or("invalid_network_context")?;
                required_string(network, "host")?;
                if !matches!(
                    required_string(network, "protocol")?,
                    "http" | "https" | "socks5Tcp" | "socks5Udp"
                ) {
                    return Err("invalid_network_context");
                }
                kind = Kind::ManagedNetwork;
            }
            if let Some(actions) = nullable_array(object, "commandActions")? {
                for action in actions {
                    validate_action(action)?;
                }
            }
            if let Some(amendment) = nullable_array(object, "proposedExecpolicyAmendment")? {
                if amendment.iter().any(|v| !v.is_string()) {
                    return Err("invalid_execpolicy_amendment");
                }
            }
            if let Some(amendments) = nullable_array(object, "proposedNetworkPolicyAmendments")? {
                for amendment in amendments {
                    let amendment = amendment.as_object().ok_or("invalid_network_amendment")?;
                    required_string(amendment, "host")?;
                    if !matches!(required_string(amendment, "action")?, "allow" | "deny") {
                        return Err("invalid_network_amendment");
                    }
                }
            }
        }
        Ok(Self {
            id: id.clone(),
            thread: thread.into(),
            turn: turn.into(),
            item: item.into(),
            params: params.clone(),
            kind,
        })
    }
    pub fn id(&self) -> &Id {
        &self.id
    }
    pub fn thread_id(&self) -> &str {
        &self.thread
    }
    pub fn turn_id(&self) -> &str {
        &self.turn
    }
    pub fn item_id(&self) -> &str {
        &self.item
    }
    pub fn params(&self) -> &Value {
        &self.params
    }
    /// Stable host-adapter input for decision hashing and Trail recording.
    /// Manifest extractors must address the explicit /params subtree.
    pub fn decision_input(&self) -> Value {
        let method = if self.kind == Kind::FileChange {
            FILE_METHOD
        } else {
            COMMAND_METHOD
        };
        // JSON canonicalization in IR allows safe integers only, while this
        // transport permits all i64 IDs. A typed decimal string preserves both.
        let request_id = match &self.id {
            Id::Integer(value) => json!({"type":"integer","value":value.to_string()}),
            Id::String(value) => json!({"type":"string","value":value}),
        };
        json!({"request_id":request_id,"method":method,"params":self.params})
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn command(&self) -> Option<&str> {
        (self.kind != Kind::FileChange)
            .then(|| self.params.get("command").and_then(Value::as_str))
            .flatten()
    }
    pub fn cwd(&self) -> Option<&str> {
        (self.kind != Kind::FileChange)
            .then(|| self.params.get("cwd").and_then(Value::as_str))
            .flatten()
    }
    pub fn approval_id(&self) -> Option<&str> {
        (self.kind != Kind::FileChange)
            .then(|| self.params.get("approvalId").and_then(Value::as_str))
            .flatten()
    }
    pub fn evidence(&self) -> Evidence {
        Evidence {
            command: self.command().is_some_and(|s| !s.trim().is_empty()),
            file_paths: false,
            network: self.kind == Kind::ManagedNetwork,
        }
    }
    /// Mechanical reply construction only: the caller must commit its decision
    /// before sending. Ask does not manufacture an operator approval or response.
    pub fn answer(&self, decision: Level) -> Reply {
        let decision = match decision {
            Level::Allow => "accept",
            Level::Deny => "decline",
            Level::Ask => return Reply::AwaitApproval,
        };
        Reply::Response(Message::Response {
            id: self.id.clone(),
            result: Ok(json!({"decision":decision})),
            extra: Map::new(),
        })
    }
}

fn required_string<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a str, &'static str> {
    object
        .get(key)
        .and_then(Value::as_str)
        .ok_or("invalid_approval_field")
}
fn identity<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a str, &'static str> {
    let value = required_string(object, key)?;
    if value.is_empty() || value.len() > 4096 || value.chars().any(char::is_control) {
        return Err("invalid_approval_identity");
    }
    Ok(value)
}
fn nullable_string(object: &Map<String, Value>, key: &str) -> Result<(), &'static str> {
    if object
        .get(key)
        .is_some_and(|v| !v.is_null() && !v.is_string())
    {
        return Err("invalid_approval_field");
    }
    Ok(())
}
fn nullable_array<'a>(
    object: &'a Map<String, Value>,
    key: &str,
) -> Result<Option<&'a Vec<Value>>, &'static str> {
    object
        .get(key)
        .filter(|v| !v.is_null())
        .map(|v| v.as_array().ok_or("invalid_approval_field"))
        .transpose()
}
fn validate_action(value: &Value) -> Result<(), &'static str> {
    let action = value.as_object().ok_or("invalid_command_action")?;
    required_string(action, "command")?;
    match required_string(action, "type")? {
        "read" => {
            required_string(action, "name")?;
            required_string(action, "path")?;
        }
        "listFiles" => nullable_string(action, "path")?,
        "search" => {
            nullable_string(action, "path")?;
            nullable_string(action, "query")?;
        }
        "unknown" => (),
        _ => return Err("invalid_command_action"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(id: Id, method: &str, params: Value) -> Message {
        Message::Request {
            id,
            method: method.into(),
            params: Some(params),
            extra: Map::new(),
        }
    }
    fn params() -> Value {
        json!({"threadId":"thread","turnId":"turn","itemId":"item"})
    }
    #[test]
    fn responses_preserve_id_and_never_grant_session_or_policy() {
        for id in [Id::Integer(-17), Id::String("server-id".into())] {
            for method in [COMMAND_METHOD, FILE_METHOD] {
                let parsed = Parsed::parse(&request(id.clone(), method, params())).unwrap();
                assert_eq!(parsed.answer(Level::Ask), Reply::AwaitApproval);
                for (level, expected) in [(Level::Allow, "accept"), (Level::Deny, "decline")] {
                    let Reply::Response(Message::Response {
                        id: actual,
                        result: Ok(result),
                        ..
                    }) = parsed.answer(level)
                    else {
                        panic!("response expected");
                    };
                    assert_eq!(actual, id);
                    assert_eq!(result, json!({"decision":expected}));
                }
            }
        }
    }
    #[test]
    fn network_context_is_distinct_and_friendly_actions_are_not_evidence() {
        let mut payload = params();
        payload["command"] = Value::Null;
        payload["cwd"] = Value::Null;
        payload["commandActions"] =
            json!([{"type":"read","command":"cat secret","name":"cat","path":"secret"}]);
        payload["networkApprovalContext"] = Value::Null;
        let command =
            Parsed::parse(&request(Id::Integer(1), COMMAND_METHOD, payload.clone())).unwrap();
        assert_eq!(command.kind(), Kind::Command);
        assert!(!command.evidence().command);
        assert_eq!(command.cwd(), None);
        payload["networkApprovalContext"] = json!({"host":"example.com","protocol":"https"});
        let network =
            Parsed::parse(&request(Id::Integer(1), COMMAND_METHOD, payload.clone())).unwrap();
        assert_eq!(network.kind(), Kind::ManagedNetwork);
        assert!(network.evidence().network);
        assert_eq!(network.params(), &payload);
        let mut file = params();
        file["grantRoot"] = json!("/workspace");
        file["paths"] = json!(["/invented"]);
        assert!(
            !Parsed::parse(&request(Id::Integer(2), FILE_METHOD, file))
                .unwrap()
                .evidence()
                .file_paths
        );
    }
    #[test]
    fn malformed_known_fields_and_wrong_envelopes_fail() {
        assert!(
            Parsed::parse(&Message::Notification {
                method: COMMAND_METHOD.into(),
                params: Some(params()),
                extra: Map::new()
            })
            .is_err()
        );
        assert!(Parsed::parse(&request(Id::Integer(1), "unknown", params())).is_err());
        for (key, value) in [
            ("threadId", json!("")),
            ("itemId", json!(7)),
            ("command", json!([])),
            ("cwd", json!(false)),
            (
                "networkApprovalContext",
                json!({"host":"x","protocol":"ftp"}),
            ),
        ] {
            let mut p = params();
            p[key] = value;
            assert!(Parsed::parse(&request(Id::Integer(1), COMMAND_METHOD, p)).is_err());
        }
    }

    #[test]
    fn decision_input_binds_callback_identity_and_original_parameters() {
        let mut payload = params();
        payload["approvalId"] = json!("callback-1");
        payload["command"] = json!("echo hello");
        let first = Parsed::parse(&request(
            Id::String("rpc-1".into()),
            COMMAND_METHOD,
            payload.clone(),
        ))
        .unwrap();
        let second =
            Parsed::parse(&request(Id::Integer(1), COMMAND_METHOD, payload.clone())).unwrap();
        assert_eq!(
            first.decision_input(),
            json!({"request_id":{"type":"string","value":"rpc-1"},"method":COMMAND_METHOD,"params":payload})
        );
        assert_ne!(
            crate::canonical::hash(&first.decision_input()).unwrap(),
            crate::canonical::hash(&second.decision_input()).unwrap()
        );
        for id in [i64::MIN, i64::MAX] {
            let parsed =
                Parsed::parse(&request(Id::Integer(id), COMMAND_METHOD, params())).unwrap();
            assert!(crate::canonical::hash(&parsed.decision_input()).is_ok());
            assert_eq!(
                parsed.decision_input()["request_id"]["value"],
                id.to_string()
            );
        }
    }
}
