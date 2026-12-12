//! Synthetic wire streams only; no production host I/O or authorization claim.
use plugness_ir::{
    codex_turn_events,
    codex_turn_state::{Error, Observation, Tracker, TurnSnapshot, TurnStatus},
    codex_wire::{self, Id, Message},
};
use serde_json::{Value, json};

fn wire(value: Value) -> Message {
    let mut bytes = serde_json::to_vec(&value).unwrap();
    bytes.push(b'\n');
    codex_wire::parse_line(&bytes).unwrap()
}
fn note(tracker: &mut Tracker, method: &str, params: Value) -> Value {
    let parsed = codex_turn_events::notification(&wire(json!({"method":method,"params":params})))
        .unwrap()
        .unwrap();
    tracker.apply(parsed.event).unwrap();
    parsed.raw
}
fn start_response(tracker: &mut Tracker) {
    let parsed = codex_turn_events::start_response(
        &wire(json!({"id":7,"result":{"turn":{"id":"turn","status":"inProgress","items":[]}}})),
        &Id::Integer(7),
        "thread",
    )
    .unwrap();
    tracker.apply(parsed.event).unwrap();
}

#[test]
fn early_started_notification_and_item_stream_keep_authoritative_final_payload() {
    let mut tracker = Tracker::new("thread").unwrap();
    tracker.request_start().unwrap();
    note(
        &mut tracker,
        "turn/started",
        json!({"threadId":"thread","turn":{"id":"turn","status":"inProgress","items":[]}}),
    );
    assert_eq!(tracker.turn().unwrap().status, TurnStatus::Running);
    start_response(&mut tracker);
    assert_eq!(tracker.turn().unwrap().status, TurnStatus::Running);
    note(
        &mut tracker,
        "item/started",
        json!({"threadId":"thread","turnId":"turn","item":{"id":"item","type":"commandExecution","status":"inProgress","aggregatedOutput":""}}),
    );
    note(
        &mut tracker,
        "item/commandExecution/outputDelta",
        json!({"threadId":"thread","turnId":"turn","itemId":"item","delta":"provisional"}),
    );
    assert_eq!(tracker.items()["item"].deltas, vec!["provisional"]);
    assert!(tracker.items()["item"].final_value.is_none());
    let final_item = json!({"id":"item","type":"commandExecution","status":"completed","aggregatedOutput":"authoritative output","exitCode":0,"future":{"kept":true}});
    note(
        &mut tracker,
        "item/completed",
        json!({"threadId":"thread","turnId":"turn","item":final_item}),
    );
    assert_eq!(
        tracker.items()["item"].final_value,
        Some(final_item.clone())
    );
    assert!(tracker.items()["item"].provisional.is_none());
    assert!(tracker.items()["item"].deltas.is_empty());
    let empty_diff = wire(
        json!({"method":"turn/diff/updated","params":{"threadId":"thread","turnId":"turn","diff":"","items":[]}}),
    );
    assert!(
        codex_turn_events::notification(&empty_diff)
            .unwrap()
            .is_none()
    );
    note(
        &mut tracker,
        "turn/completed",
        json!({"threadId":"thread","turn":{"id":"turn","status":"completed","items":[]}}),
    );
    assert_eq!(tracker.turn().unwrap().status, TurnStatus::Completed);
    assert_eq!(tracker.items()["item"].final_value, Some(final_item));
    assert!(tracker.can_start());
}

#[test]
fn interrupt_ack_and_disconnect_do_not_substitute_for_terminal_evidence() {
    let mut tracker = Tracker::new("thread").unwrap();
    tracker.request_start().unwrap();
    start_response(&mut tracker);
    note(
        &mut tracker,
        "turn/started",
        json!({"threadId":"thread","turn":{"id":"turn","status":"inProgress","items":[]}}),
    );
    tracker.request_interrupt().unwrap();
    let ack = codex_turn_events::interrupt_response(
        &wire(json!({"id":"interrupt-1","result":{}})),
        &Id::String("interrupt-1".into()),
        "thread",
        "turn",
    )
    .unwrap();
    tracker.apply(ack.event).unwrap();
    assert_eq!(tracker.turn().unwrap().status, TurnStatus::Stopping);
    assert!(!tracker.can_start());
    tracker.disconnect();
    assert!(tracker.needs_reconciliation());
    assert!(!tracker.can_start());
    assert!(!tracker.can_steer());
    assert_eq!(tracker.request_start(), Err(Error::ReconciliationRequired));
    let failure = json!({"threadId":"thread","turn":{"id":"turn","items":[],"status":"failed","error":{"message":"server detail","codexErrorInfo":{"responseStreamDisconnected":{"httpStatusCode":503}},"future":{"preserve":true}}}});
    let parsed =
        codex_turn_events::notification(&wire(json!({"method":"turn/completed","params":failure})))
            .unwrap()
            .unwrap();
    assert_eq!(
        tracker.apply(parsed.event.clone()),
        Err(Error::ReconciliationRequired)
    );
    tracker
        .reconcile(Observation {
            thread_id: "thread".into(),
            turn: Some(TurnSnapshot {
                id: "turn".into(),
                status: TurnStatus::Running,
            }),
            items: vec![],
        })
        .unwrap();
    assert_eq!(tracker.turn().unwrap().status, TurnStatus::Stopping);
    tracker.apply(parsed.event).unwrap();
    assert_eq!(tracker.turn().unwrap().status, TurnStatus::Failed);
    // Raw error evidence belongs to the parsed envelope retained by the caller;
    // the tracker carries state, not an invented normalized server error.
    assert_eq!(parsed.raw, failure);
    assert_eq!(
        parsed.raw["turn"]["error"]["codexErrorInfo"]["responseStreamDisconnected"]["httpStatusCode"],
        503
    );
    // Failed is not confirmation that the requested interruption completed.
    assert!(!tracker.can_start());
}
