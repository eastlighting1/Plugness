//! Typed host observations only: no commands, permission, authentication or I/O.
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_ITEMS: usize = 256;
pub const MAX_DELTAS: usize = 256;
pub const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_TURNS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalStatus {
    Completed,
    Interrupted,
    Failed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnStatus {
    Accepted,
    Running,
    Stopping,
    Completed,
    Interrupted,
    Failed,
}
impl TurnStatus {
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Interrupted | Self::Failed)
    }
}
impl From<TerminalStatus> for TurnStatus {
    fn from(status: TerminalStatus) -> Self {
        match status {
            TerminalStatus::Completed => Self::Completed,
            TerminalStatus::Interrupted => Self::Interrupted,
            TerminalStatus::Failed => Self::Failed,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnSnapshot {
    pub id: String,
    pub status: TurnStatus,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ItemSnapshot {
    pub id: String,
    pub value: Value,
    pub completed: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub thread_id: String,
    pub turn: Option<TurnSnapshot>,
    pub items: Vec<ItemSnapshot>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub provisional: Option<Value>,
    pub deltas: Vec<String>,
    pub final_value: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    StartAccepted {
        thread_id: String,
        turn_id: String,
    },
    TurnStarted {
        thread_id: String,
        turn_id: String,
    },
    InterruptAcknowledged {
        thread_id: String,
        turn_id: String,
    },
    TurnCompleted {
        thread_id: String,
        turn_id: String,
        status: TerminalStatus,
    },
    ItemStarted {
        thread_id: String,
        turn_id: String,
        item_id: String,
        snapshot: Value,
    },
    ItemDelta {
        thread_id: String,
        turn_id: String,
        item_id: String,
        delta: String,
    },
    ItemCompleted {
        thread_id: String,
        turn_id: String,
        item_id: String,
        snapshot: Value,
    },
}
impl Event {
    fn identity(&self) -> (&str, &str) {
        match self {
            Self::StartAccepted { thread_id, turn_id }
            | Self::TurnStarted { thread_id, turn_id }
            | Self::InterruptAcknowledged { thread_id, turn_id }
            | Self::TurnCompleted {
                thread_id, turn_id, ..
            }
            | Self::ItemStarted {
                thread_id, turn_id, ..
            }
            | Self::ItemDelta {
                thread_id, turn_id, ..
            }
            | Self::ItemCompleted {
                thread_id, turn_id, ..
            } => (thread_id, turn_id),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidIdentity,
    WrongThread,
    WrongTurn,
    WrongState,
    ReconciliationRequired,
    BoundExceeded,
    FinalItemConflict,
}

#[derive(Debug)]
pub struct Tracker {
    thread: String,
    turn: Option<TurnSnapshot>,
    items: BTreeMap<String, Item>,
    seen_turns: BTreeSet<String>,
    awaiting_start: bool,
    reconciliation: bool,
    stop_unconfirmed: bool,
    bytes: usize,
}
impl Tracker {
    /// Caller has already established/authenticated the thread connection.
    pub fn new(thread_id: &str) -> Result<Self, Error> {
        identity(thread_id)?;
        Ok(Self {
            thread: thread_id.into(),
            turn: None,
            items: BTreeMap::new(),
            seen_turns: BTreeSet::new(),
            awaiting_start: false,
            reconciliation: false,
            stop_unconfirmed: false,
            bytes: 0,
        })
    }
    pub fn thread_id(&self) -> &str {
        &self.thread
    }
    pub fn turn(&self) -> Option<&TurnSnapshot> {
        self.turn.as_ref()
    }
    pub fn items(&self) -> &BTreeMap<String, Item> {
        &self.items
    }
    pub fn needs_reconciliation(&self) -> bool {
        self.reconciliation
    }
    /// Preserve stopping presentation until an interrupted terminal observation.
    pub fn stop_unconfirmed(&self) -> bool {
        self.stop_unconfirmed
    }
    pub fn can_start(&self) -> bool {
        !self.reconciliation
            && !self.stop_unconfirmed
            && !self.awaiting_start
            && self
                .turn
                .as_ref()
                .is_none_or(|turn| turn.status.is_terminal())
    }
    pub fn can_steer(&self) -> bool {
        !self.reconciliation
            && !self.stop_unconfirmed
            && self
                .turn
                .as_ref()
                .is_some_and(|turn| turn.status == TurnStatus::Running)
    }
    /// State reservation only; caller must pass Shield/budget/other gates first.
    pub fn request_start(&mut self) -> Result<(), Error> {
        self.online()?;
        if !self.can_start() {
            return Err(Error::WrongState);
        }
        self.turn = None;
        self.items.clear();
        self.bytes = 0;
        self.awaiting_start = true;
        Ok(())
    }
    pub fn request_interrupt(&mut self) -> Result<(), Error> {
        self.online()?;
        let turn = self.turn.as_mut().ok_or(Error::WrongState)?;
        if turn.status.is_terminal() {
            return Err(Error::WrongState);
        }
        turn.status = TurnStatus::Stopping;
        self.stop_unconfirmed = true;
        Ok(())
    }
    /// Does not clear a stop request or claim external actions were reverted.
    pub fn disconnect(&mut self) {
        self.reconciliation = true;
    }
    fn online(&self) -> Result<(), Error> {
        if self.reconciliation {
            Err(Error::ReconciliationRequired)
        } else {
            Ok(())
        }
    }
    pub fn apply(&mut self, event: Event) -> Result<(), Error> {
        self.online()?;
        let (thread, turn) = event.identity();
        identity(thread)?;
        identity(turn)?;
        if thread != self.thread {
            return Err(Error::WrongThread);
        }
        if self.turn.as_ref().is_none_or(|current| current.id != turn) {
            if self.turn.is_some()
                || !self.awaiting_start
                || !matches!(
                    event,
                    Event::StartAccepted { .. } | Event::TurnStarted { .. }
                )
            {
                return Err(Error::WrongTurn);
            }
            if self.seen_turns.contains(turn) {
                return Err(Error::WrongTurn);
            }
            if self.seen_turns.len() >= MAX_TURNS {
                return Err(Error::BoundExceeded);
            }
            self.seen_turns.insert(turn.into());
            self.turn = Some(TurnSnapshot {
                id: turn.into(),
                status: TurnStatus::Accepted,
            });
        }
        let status = self.turn.as_ref().expect("bound turn").status;
        match event {
            Event::StartAccepted { .. } => {
                if !self.awaiting_start {
                    return Err(Error::WrongState);
                }
                self.awaiting_start = false;
            }
            Event::TurnStarted { .. } => {
                if status.is_terminal() {
                    return Err(Error::WrongState);
                }
                if status != TurnStatus::Stopping {
                    self.turn.as_mut().unwrap().status = TurnStatus::Running;
                }
            }
            Event::InterruptAcknowledged { .. } => {
                if status != TurnStatus::Stopping {
                    return Err(Error::WrongState);
                }
            }
            Event::TurnCompleted {
                status: terminal, ..
            } => {
                let terminal = TurnStatus::from(terminal);
                if status.is_terminal() && status != terminal {
                    return Err(Error::WrongState);
                }
                self.turn.as_mut().unwrap().status = terminal;
                if terminal == TurnStatus::Interrupted {
                    self.stop_unconfirmed = false;
                }
            }
            Event::ItemStarted {
                item_id, snapshot, ..
            } => self.item(item_id, Some(snapshot), None, false)?,
            Event::ItemDelta { item_id, delta, .. } => {
                self.item(item_id, None, Some(delta), false)?
            }
            Event::ItemCompleted {
                item_id, snapshot, ..
            } => self.item(item_id, Some(snapshot), None, true)?,
        }
        Ok(())
    }
    fn item(
        &mut self,
        id: String,
        snapshot: Option<Value>,
        delta: Option<String>,
        completed: bool,
    ) -> Result<(), Error> {
        identity(&id)?;
        if !self.items.contains_key(&id) && self.items.len() >= MAX_ITEMS {
            return Err(Error::BoundExceeded);
        }
        if self
            .items
            .get(&id)
            .is_some_and(|item| item.final_value.is_some())
        {
            return if completed && self.items[&id].final_value == snapshot {
                Ok(())
            } else {
                Err(Error::FinalItemConflict)
            };
        }
        if self
            .turn
            .as_ref()
            .is_some_and(|turn| turn.status.is_terminal())
            && !completed
        {
            return Err(Error::WrongState);
        }
        if let Some(value) = &snapshot {
            payload_bytes(value)?;
        }
        if delta
            .as_ref()
            .is_some_and(|value| value.len() > MAX_PAYLOAD_BYTES)
        {
            return Err(Error::BoundExceeded);
        }
        let old = self.items.get(&id);
        let old_bytes = old.map_or(Ok(0), item_bytes)?;
        let mut item = old.cloned().unwrap_or(Item {
            provisional: None,
            deltas: vec![],
            final_value: None,
        });
        if completed {
            item.final_value = snapshot;
            item.provisional = None;
            item.deltas.clear();
        } else {
            if snapshot.is_some() {
                item.provisional = snapshot;
            }
            if let Some(delta) = delta {
                // The host chooses how many pieces a message has. Only the
                // retained bytes are bounded, so a long answer is not an error.
                match item.deltas.last_mut() {
                    Some(last) if old.is_some_and(|item| item.deltas.len() >= MAX_DELTAS) => {
                        last.push_str(&delta)
                    }
                    _ => item.deltas.push(delta),
                }
            }
        }
        let bytes = self.bytes - old_bytes + item_bytes(&item)?;
        if bytes > MAX_TOTAL_BYTES {
            return Err(Error::BoundExceeded);
        }
        self.items.insert(id, item);
        self.bytes = bytes;
        Ok(())
    }
    /// Caller must read/resume and reconcile Ledger/Trail intent records before
    /// supplying this observation. It is not an authentication receipt.
    pub fn reconcile(&mut self, observation: Observation) -> Result<(), Error> {
        if !self.reconciliation {
            return Err(Error::WrongState);
        }
        if observation.thread_id != self.thread {
            return Err(Error::WrongThread);
        }
        if observation.items.len() > MAX_ITEMS {
            return Err(Error::BoundExceeded);
        }
        let mut turn = observation.turn;
        if let Some(old) = &self.turn {
            if old.status.is_terminal()
                && turn
                    .as_ref()
                    .is_some_and(|value| value.id == old.id && !value.status.is_terminal())
            {
                return Err(Error::WrongState);
            }
            if !old.status.is_terminal() && turn.as_ref().is_none_or(|value| value.id != old.id) {
                return Err(Error::WrongTurn);
            }
            if old.status == TurnStatus::Stopping {
                if let Some(value) = turn.as_mut().filter(|value| !value.status.is_terminal()) {
                    value.status = TurnStatus::Stopping;
                }
            }
        }
        if turn.is_none() && !observation.items.is_empty() {
            return Err(Error::WrongState);
        }
        if let Some(turn) = &turn {
            identity(&turn.id)?;
            if !self.seen_turns.contains(&turn.id) && self.seen_turns.len() >= MAX_TURNS {
                return Err(Error::BoundExceeded);
            }
        }
        let mut items = BTreeMap::new();
        let mut bytes = 0usize;
        for snapshot in observation.items {
            identity(&snapshot.id)?;
            bytes += payload_bytes(&snapshot.value)?;
            if bytes > MAX_TOTAL_BYTES {
                return Err(Error::BoundExceeded);
            }
            let item = if snapshot.completed {
                Item {
                    provisional: None,
                    deltas: vec![],
                    final_value: Some(snapshot.value),
                }
            } else {
                Item {
                    provisional: Some(snapshot.value),
                    deltas: vec![],
                    final_value: None,
                }
            };
            if items.insert(snapshot.id, item).is_some() {
                return Err(Error::InvalidIdentity);
            }
        }
        // A sparse turn/read items array is not evidence that completed work
        // disappeared. Preserve authoritative finals for this same turn.
        if turn
            .as_ref()
            .zip(self.turn.as_ref())
            .is_some_and(|(new, old)| new.id == old.id)
        {
            for (id, old) in &self.items {
                if old.final_value.is_none() {
                    continue;
                }
                match items.get(id) {
                    Some(observed) if observed.final_value != old.final_value => {
                        return Err(Error::FinalItemConflict);
                    }
                    Some(_) => (),
                    None => {
                        bytes += item_bytes(old)?;
                        if bytes > MAX_TOTAL_BYTES {
                            return Err(Error::BoundExceeded);
                        }
                        items.insert(id.clone(), old.clone());
                    }
                }
            }
            if items.len() > MAX_ITEMS {
                return Err(Error::BoundExceeded);
            }
        }
        if let Some(turn) = &turn {
            self.seen_turns.insert(turn.id.clone());
        }
        if turn
            .as_ref()
            .is_some_and(|turn| turn.status == TurnStatus::Interrupted)
        {
            self.stop_unconfirmed = false;
        }
        self.turn = turn;
        self.items = items;
        self.bytes = bytes;
        self.awaiting_start = false;
        self.reconciliation = false;
        Ok(())
    }
}
fn identity(value: &str) -> Result<(), Error> {
    if value.is_empty() || value.len() > 4096 || value.chars().any(char::is_control) {
        Err(Error::InvalidIdentity)
    } else {
        Ok(())
    }
}
fn payload_bytes(value: &Value) -> Result<usize, Error> {
    fn visit(
        value: &Value,
        depth: usize,
        nodes: &mut usize,
        bytes: &mut usize,
    ) -> Result<(), Error> {
        *nodes += 1;
        if depth > 32 || *nodes > 65_536 {
            return Err(Error::BoundExceeded);
        }
        match value {
            Value::String(s) => *bytes += s.len(),
            Value::Array(a) => {
                for v in a {
                    visit(v, depth + 1, nodes, bytes)?;
                }
            }
            Value::Object(o) => {
                for (k, v) in o {
                    *bytes += k.len();
                    if *bytes > MAX_PAYLOAD_BYTES {
                        return Err(Error::BoundExceeded);
                    }
                    visit(v, depth + 1, nodes, bytes)?;
                }
            }
            _ => {}
        }
        if *bytes > MAX_PAYLOAD_BYTES {
            return Err(Error::BoundExceeded);
        }
        Ok(())
    }
    visit(value, 0, &mut 0, &mut 0)?;
    let bytes = serde_json::to_vec(value)
        .map_err(|_| Error::BoundExceeded)?
        .len();
    if bytes > MAX_PAYLOAD_BYTES {
        Err(Error::BoundExceeded)
    } else {
        Ok(bytes)
    }
}
fn item_bytes(item: &Item) -> Result<usize, Error> {
    Ok(item.provisional.as_ref().map_or(Ok(0), payload_bytes)?
        + item.final_value.as_ref().map_or(Ok(0), payload_bytes)?
        + item.deltas.iter().map(String::len).sum::<usize>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn accepted() -> Tracker {
        let mut t = Tracker::new("thread").unwrap();
        t.request_start().unwrap();
        t.apply(Event::StartAccepted {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
        })
        .unwrap();
        t
    }
    fn running() -> Tracker {
        let mut t = accepted();
        t.apply(Event::TurnStarted {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
        })
        .unwrap();
        t
    }
    #[test]
    fn acceptance_does_not_complete_and_started_before_response_is_supported() {
        let mut t = accepted();
        assert_eq!(t.turn().unwrap().status, TurnStatus::Accepted);
        assert!(!t.can_start());
        assert!(!t.can_steer());
        t.apply(Event::TurnCompleted {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
            status: TerminalStatus::Completed,
        })
        .unwrap();
        assert!(t.can_start());
        let mut t = Tracker::new("thread").unwrap();
        t.request_start().unwrap();
        t.apply(Event::TurnStarted {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
        })
        .unwrap();
        t.apply(Event::StartAccepted {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
        })
        .unwrap();
        assert_eq!(t.turn().unwrap().status, TurnStatus::Running);
    }
    #[test]
    fn stop_ack_and_disconnect_never_claim_termination() {
        let mut t = running();
        t.request_interrupt().unwrap();
        t.apply(Event::InterruptAcknowledged {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
        })
        .unwrap();
        assert_eq!(t.turn().unwrap().status, TurnStatus::Stopping);
        t.disconnect();
        assert!(!t.can_start());
        assert!(!t.can_steer());
        assert_eq!(t.request_start(), Err(Error::ReconciliationRequired));
        t.reconcile(Observation {
            thread_id: "thread".into(),
            turn: Some(TurnSnapshot {
                id: "turn".into(),
                status: TurnStatus::Running,
            }),
            items: vec![],
        })
        .unwrap();
        assert_eq!(t.turn().unwrap().status, TurnStatus::Stopping);
        t.apply(Event::TurnCompleted {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
            status: TerminalStatus::Interrupted,
        })
        .unwrap();
        assert_eq!(t.turn().unwrap().status, TurnStatus::Interrupted);
    }
    #[test]
    fn final_item_replaces_provisional_and_delta_data() {
        let mut t = running();
        t.apply(Event::ItemStarted {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
            item_id: "i".into(),
            snapshot: json!({"text":"draft"}),
        })
        .unwrap();
        t.apply(Event::ItemDelta {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
            item_id: "i".into(),
            delta: "provisional".into(),
        })
        .unwrap();
        let done = Event::ItemCompleted {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
            item_id: "i".into(),
            snapshot: json!({"text":"actual"}),
        };
        t.apply(done.clone()).unwrap();
        t.apply(done).unwrap();
        assert_eq!(t.items()["i"].final_value, Some(json!({"text":"actual"})));
        assert!(t.items()["i"].deltas.is_empty());
        assert!(t.items()["i"].provisional.is_none());
        assert_eq!(t.turn().unwrap().status, TurnStatus::Running);
        assert_eq!(
            t.apply(Event::ItemDelta {
                thread_id: "thread".into(),
                turn_id: "turn".into(),
                item_id: "i".into(),
                delta: "late".into()
            }),
            Err(Error::FinalItemConflict)
        );
    }
    #[test]
    fn wrong_identity_and_conflicting_terminal_are_rejected() {
        let mut t = running();
        assert_eq!(
            t.apply(Event::TurnStarted {
                thread_id: "wrong".into(),
                turn_id: "turn".into()
            }),
            Err(Error::WrongThread)
        );
        assert_eq!(
            t.apply(Event::TurnStarted {
                thread_id: "thread".into(),
                turn_id: "other".into()
            }),
            Err(Error::WrongTurn)
        );
        t.apply(Event::TurnCompleted {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
            status: TerminalStatus::Failed,
        })
        .unwrap();
        assert_eq!(
            t.apply(Event::TurnCompleted {
                thread_id: "thread".into(),
                turn_id: "turn".into(),
                status: TerminalStatus::Completed
            }),
            Err(Error::WrongState)
        );
    }
    #[test]
    fn payload_and_delta_bounds_are_atomic() {
        let mut t = running();
        for _ in 0..MAX_DELTAS {
            t.apply(Event::ItemDelta {
                thread_id: "thread".into(),
                turn_id: "turn".into(),
                item_id: "i".into(),
                delta: "x".into(),
            })
            .unwrap();
        }
        // One more piece joins the last one: no text is lost, no entry is added.
        t.apply(Event::ItemDelta {
            thread_id: "thread".into(),
            turn_id: "turn".into(),
            item_id: "i".into(),
            delta: "y".into(),
        })
        .unwrap();
        assert_eq!(t.items()["i"].deltas.len(), MAX_DELTAS);
        assert_eq!(t.items()["i"].deltas[MAX_DELTAS - 1], "xy");
        assert_eq!(
            t.apply(Event::ItemDelta {
                thread_id: "thread".into(),
                turn_id: "turn".into(),
                item_id: "i".into(),
                delta: "x".repeat(MAX_PAYLOAD_BYTES + 1),
            }),
            Err(Error::BoundExceeded)
        );
        assert_eq!(t.items()["i"].deltas[MAX_DELTAS - 1], "xy");
        assert_eq!(
            t.apply(Event::ItemCompleted {
                thread_id: "thread".into(),
                turn_id: "turn".into(),
                item_id: "i".into(),
                snapshot: json!("x".repeat(MAX_PAYLOAD_BYTES + 1))
            }),
            Err(Error::BoundExceeded)
        );
        assert!(t.items()["i"].final_value.is_none());
    }

    #[test]
    fn completed_or_failed_does_not_confirm_requested_interrupt() {
        for status in [TerminalStatus::Completed, TerminalStatus::Failed] {
            let mut tracker = running();
            tracker.request_interrupt().unwrap();
            tracker
                .apply(Event::TurnCompleted {
                    thread_id: "thread".into(),
                    turn_id: "turn".into(),
                    status,
                })
                .unwrap();
            assert!(tracker.turn().unwrap().status.is_terminal());
            assert!(tracker.stop_unconfirmed());
            assert!(!tracker.can_start());
            tracker.disconnect();
            assert_eq!(
                tracker.reconcile(Observation {
                    thread_id: "thread".into(),
                    turn: Some(TurnSnapshot {
                        id: "turn".into(),
                        status: TurnStatus::Running
                    }),
                    items: vec![]
                }),
                Err(Error::WrongState)
            );
            assert!(tracker.needs_reconciliation());
        }
    }

    #[test]
    fn sparse_reconciliation_preserves_final_items_and_rejects_downgrade() {
        let mut tracker = running();
        tracker
            .apply(Event::ItemCompleted {
                thread_id: "thread".into(),
                turn_id: "turn".into(),
                item_id: "done".into(),
                snapshot: json!({"effect":"written"}),
            })
            .unwrap();
        let observed = |items| Observation {
            thread_id: "thread".into(),
            turn: Some(TurnSnapshot {
                id: "turn".into(),
                status: TurnStatus::Running,
            }),
            items,
        };
        tracker.disconnect();
        tracker.reconcile(observed(vec![])).unwrap();
        assert_eq!(
            tracker.items()["done"].final_value,
            Some(json!({"effect":"written"}))
        );
        for completed in [false, true] {
            tracker.disconnect();
            assert_eq!(
                tracker.reconcile(observed(vec![ItemSnapshot {
                    id: "done".into(),
                    value: json!({"effect":"none"}),
                    completed
                }])),
                Err(Error::FinalItemConflict)
            );
            assert_eq!(
                tracker.items()["done"].final_value,
                Some(json!({"effect":"written"}))
            );
            assert!(tracker.needs_reconciliation());
        }
    }
}
