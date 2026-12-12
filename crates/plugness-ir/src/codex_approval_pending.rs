//! Connection-local callback lifecycle, without approval or execution authority.
use crate::{
    codex_approval::Parsed,
    codex_wire::{Id, Message},
};
use std::collections::BTreeMap;

pub const MAX_PENDING: usize = 256;
pub const MAX_SEEN: usize = 4096;
pub const MAX_PENDING_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ID_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Closed,
    DuplicateId,
    Limit,
    NotPending,
    IdentityMismatch,
    InvalidNotification,
}

#[derive(Debug, Default)]
pub struct Ledger {
    closed: bool,
    // Retain bounded thread identity after payload removal for late resolution.
    seen: BTreeMap<Id, String>,
    pending: BTreeMap<Id, (Parsed, usize)>,
    pending_bytes: usize,
}

impl Ledger {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
    pub fn close(&mut self) {
        self.closed = true;
        self.pending.clear();
        self.pending_bytes = 0;
    }
    fn open(&self) -> Result<(), Error> {
        if self.closed {
            Err(Error::Closed)
        } else {
            Ok(())
        }
    }

    /// A new connection gets a new ledger. No tombstone eviction or ID reuse.
    pub fn register(&mut self, request: Parsed) -> Result<(), Error> {
        self.open()?;
        if self.seen.contains_key(request.id()) {
            return Err(Error::DuplicateId);
        }
        if self.pending.len() >= MAX_PENDING
            || self.seen.len() >= MAX_SEEN
            || matches!(request.id(), Id::String(value) if value.len() > MAX_ID_BYTES)
        {
            return Err(Error::Limit);
        }
        // Parsed already bounds its original wire envelope. Its decision input
        // also retains typed IDs and callback params for identity comparison.
        let bytes = serde_json::to_vec(&request.decision_input())
            .map_err(|_| Error::Limit)?
            .len();
        let total = self.pending_bytes.checked_add(bytes).ok_or(Error::Limit)?;
        if total > MAX_PENDING_BYTES {
            return Err(Error::Limit);
        }
        let id = request.id().clone();
        self.seen.insert(id.clone(), request.thread_id().to_owned());
        self.pending.insert(id, (request, bytes));
        self.pending_bytes = total;
        Ok(())
    }

    pub fn get(&self, id: &Id) -> Result<&Parsed, Error> {
        self.open()?;
        self.pending
            .get(id)
            .map(|(request, _)| request)
            .ok_or(Error::NotPending)
    }

    /// Consume before sending a final response; this does not approve anything.
    /// Full payload equality prevents substitution under a still-pending ID.
    pub fn complete(&mut self, expected: &Parsed) -> Result<Parsed, Error> {
        let stored = self.get(expected.id())?;
        if stored != expected {
            return Err(Error::IdentityMismatch);
        }
        self.remove(expected.id())
    }

    /// Validate a resolved notification and cancel only its exact thread/ID pair.
    /// A matching late/repeated resolution returns None. This generates no
    /// response and does not mark a host Item complete.
    pub fn resolve_notification(&mut self, message: &Message) -> Result<Option<Parsed>, Error> {
        self.open()?;
        message
            .encode_line()
            .map_err(|_| Error::InvalidNotification)?;
        let Message::Notification {
            method,
            params: Some(params),
            ..
        } = message
        else {
            return Err(Error::InvalidNotification);
        };
        if method != "serverRequest/resolved" {
            return Err(Error::InvalidNotification);
        }
        let object = params.as_object().ok_or(Error::InvalidNotification)?;
        let thread = object
            .get("threadId")
            .and_then(serde_json::Value::as_str)
            .ok_or(Error::InvalidNotification)?;
        let id = match object.get("requestId") {
            Some(serde_json::Value::String(value)) if value.len() <= MAX_ID_BYTES => {
                Id::String(value.clone())
            }
            Some(serde_json::Value::Number(value)) => {
                Id::Integer(value.as_i64().ok_or(Error::InvalidNotification)?)
            }
            _ => return Err(Error::InvalidNotification),
        };
        let expected_thread = self.seen.get(&id).ok_or(Error::NotPending)?;
        if expected_thread != thread {
            return Err(Error::IdentityMismatch);
        }
        if self.pending.contains_key(&id) {
            self.remove(&id).map(Some)
        } else {
            Ok(None)
        }
    }

    fn remove(&mut self, id: &Id) -> Result<Parsed, Error> {
        let (request, bytes) = self.pending.remove(id).ok_or(Error::NotPending)?;
        self.pending_bytes -= bytes;
        Ok(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codex_approval::COMMAND_METHOD;
    use serde_json::{Map, Value, json};
    fn request(id: Id, thread: &str, turn: &str, item: &str, command: &str) -> Parsed {
        Parsed::parse(&Message::Request {id,method:COMMAND_METHOD.into(),params:Some(json!({"threadId":thread,"turnId":turn,"itemId":item,"command":command,"cwd":"/work"})),extra:Map::new()}).unwrap()
    }
    fn resolved(id: Value, thread: &str) -> Message {
        Message::Notification {
            method: "serverRequest/resolved".into(),
            params: Some(json!({"requestId":id,"threadId":thread})),
            extra: Map::new(),
        }
    }
    #[test]
    fn duplicate_ids_stay_used_after_completion_or_cancellation() {
        let mut ledger = Ledger::new();
        let first = request(Id::Integer(1), "t", "u", "i", "pwd");
        ledger.register(first.clone()).unwrap();
        assert_eq!(ledger.register(first.clone()), Err(Error::DuplicateId));
        assert_eq!(ledger.complete(&first).unwrap(), first);
        assert_eq!(ledger.complete(&first), Err(Error::NotPending));
        assert_eq!(ledger.register(first), Err(Error::DuplicateId));
        let next = request(Id::Integer(2), "t", "u", "i", "pwd");
        ledger.register(next.clone()).unwrap();
        ledger
            .resolve_notification(&resolved(json!(2), "t"))
            .unwrap();
        assert_eq!(ledger.register(next), Err(Error::DuplicateId));
    }
    #[test]
    fn completion_checks_entire_callback_identity_and_payload() {
        let mut ledger = Ledger::new();
        let original = request(Id::Integer(7), "t", "u", "i", "pwd");
        ledger.register(original.clone()).unwrap();
        for altered in [
            request(Id::Integer(7), "x", "u", "i", "pwd"),
            request(Id::Integer(7), "t", "x", "i", "pwd"),
            request(Id::Integer(7), "t", "u", "x", "pwd"),
            request(Id::Integer(7), "t", "u", "i", "other"),
        ] {
            assert_eq!(ledger.complete(&altered), Err(Error::IdentityMismatch));
            assert_eq!(ledger.pending_count(), 1);
        }
        assert_eq!(ledger.get(&Id::Integer(7)).unwrap(), &original);
    }
    #[test]
    fn resolved_requires_exact_thread_and_typed_id_and_notification() {
        let mut ledger = Ledger::new();
        let numeric = request(Id::Integer(1), "t", "u", "i", "pwd");
        let text = request(Id::String("1".into()), "t", "u", "i", "pwd");
        ledger.register(numeric.clone()).unwrap();
        ledger.register(text.clone()).unwrap();
        assert_eq!(
            ledger.resolve_notification(&resolved(json!(1), "wrong")),
            Err(Error::IdentityMismatch)
        );
        assert_eq!(
            ledger.resolve_notification(&resolved(json!(null), "t")),
            Err(Error::InvalidNotification)
        );
        assert_eq!(
            ledger
                .resolve_notification(&resolved(json!("1"), "t"))
                .unwrap(),
            Some(text)
        );
        assert_eq!(ledger.get(&Id::Integer(1)).unwrap(), &numeric);
        assert_eq!(
            ledger.resolve_notification(&resolved(json!("1"), "t")),
            Ok(None)
        );
        let invalid = Message::Request {
            id: Id::Integer(5),
            method: "serverRequest/resolved".into(),
            params: Some(json!({"requestId":1,"threadId":"t"})),
            extra: Map::new(),
        };
        assert_eq!(
            ledger.resolve_notification(&invalid),
            Err(Error::InvalidNotification)
        );
    }
    #[test]
    fn close_is_terminal_and_new_connection_is_independent() {
        let mut ledger = Ledger::new();
        let original = request(Id::Integer(i64::MAX), "t", "u", "i", "pwd");
        ledger.register(original.clone()).unwrap();
        ledger.close();
        ledger.close();
        assert_eq!(ledger.pending_count(), 0);
        assert_eq!(ledger.register(original.clone()), Err(Error::Closed));
        assert_eq!(ledger.get(original.id()), Err(Error::Closed));
        assert_eq!(ledger.complete(&original), Err(Error::Closed));
        assert_eq!(
            ledger.resolve_notification(&resolved(json!(i64::MAX), "t")),
            Err(Error::Closed)
        );
        assert!(Ledger::new().register(original).is_ok());
    }
    #[test]
    fn late_resolution_after_response_matches_tombstone_without_reopening() {
        let mut ledger = Ledger::new();
        let original = request(Id::Integer(3), "thread", "turn", "item", "pwd");
        ledger.register(original.clone()).unwrap();
        ledger.complete(&original).unwrap();
        for _ in 0..2 {
            assert_eq!(
                ledger.resolve_notification(&resolved(json!(3), "thread")),
                Ok(None)
            );
            assert_eq!(ledger.pending_count(), 0);
        }
        assert_eq!(
            ledger.resolve_notification(&resolved(json!(3), "other")),
            Err(Error::IdentityMismatch)
        );
        assert_eq!(
            ledger.resolve_notification(&resolved(json!("3"), "thread")),
            Err(Error::NotPending)
        );
        assert_eq!(
            ledger.resolve_notification(&resolved(json!(4), "thread")),
            Err(Error::NotPending)
        );
        assert_eq!(ledger.register(original), Err(Error::DuplicateId));
    }

    #[test]
    fn repeated_resolution_after_cancel_checks_retained_thread() {
        let mut ledger = Ledger::new();
        let original = request(
            Id::String("callback".into()),
            "thread",
            "turn",
            "item",
            "pwd",
        );
        ledger.register(original.clone()).unwrap();
        assert_eq!(
            ledger.resolve_notification(&resolved(json!("callback"), "thread")),
            Ok(Some(original.clone()))
        );
        assert_eq!(
            ledger.resolve_notification(&resolved(json!("callback"), "thread")),
            Ok(None)
        );
        assert_eq!(
            ledger.resolve_notification(&resolved(json!("callback"), "other")),
            Err(Error::IdentityMismatch)
        );
        assert_eq!(ledger.complete(&original), Err(Error::NotPending));
    }
    #[test]
    fn pending_and_lifetime_limits_do_not_evict_ids() {
        let mut ledger = Ledger::new();
        for id in 0..MAX_PENDING {
            ledger
                .register(request(Id::Integer(id as i64), "t", "u", "i", "pwd"))
                .unwrap();
        }
        assert_eq!(
            ledger.register(request(Id::Integer(9999), "t", "u", "i", "pwd")),
            Err(Error::Limit)
        );
        let mut ledger = Ledger::new();
        for id in 0..MAX_SEEN {
            let parsed = request(Id::Integer(id as i64), "t", "u", "i", "pwd");
            ledger.register(parsed.clone()).unwrap();
            ledger.complete(&parsed).unwrap();
        }
        assert_eq!(
            ledger.register(request(Id::Integer(0), "t", "u", "i", "pwd")),
            Err(Error::DuplicateId)
        );
        assert_eq!(
            ledger.register(request(Id::Integer(MAX_SEEN as i64), "t", "u", "i", "pwd")),
            Err(Error::Limit)
        );
    }
}
