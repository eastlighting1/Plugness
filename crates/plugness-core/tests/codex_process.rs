#![cfg(feature = "test-fixtures")]
//! Process lifecycle checks against a synthetic peer, not a real Codex host.
use plugness_core::codex_handshake;
use plugness_core::codex_process::{Failure, Limits, Poll, Process};
use plugness_ir::{
    codex_connection::{Connection, Event, State},
    codex_wire::Message,
};
use serde_json::{Map, json};
use std::{
    process::Command,
    time::{Duration, Instant},
};

fn spawn(mode: Option<&str>) -> Process {
    let mut command = Command::new(env!("CARGO_BIN_EXE_plugness-test-codex"));
    if let Some(mode) = mode {
        command.arg(mode);
    }
    Process::spawn(
        &mut command,
        Limits {
            io_timeout: Duration::from_secs(5),
            shutdown_timeout: Duration::from_secs(2),
            ..Limits::default()
        },
    )
    .unwrap()
}

#[test]
fn connection_identity_distinguishes_processes_and_survives_close_and_drop() {
    let mut first = spawn(Some("silent"));
    let mut second = spawn(Some("silent"));
    let first_id = first.connection_id();
    let second_id = second.connection_id();
    assert_eq!(first_id, first.connection_id());
    assert_eq!(first_id.clone(), first_id);
    assert_ne!(first_id, second_id);
    first.close().unwrap();
    assert!(first.reaped());
    assert_eq!(first_id, first.connection_id());
    drop(first);
    let mut replacement = spawn(Some("silent"));
    assert_ne!(first_id, replacement.connection_id());
    assert_ne!(second_id, replacement.connection_id());
    second.close().unwrap();
    replacement.close().unwrap();
    assert_eq!(second_id, second.connection_id());
}

#[test]
fn idle_poll_keeps_child_usable_until_explicit_close() {
    let mut process = spawn(Some("silent"));
    let identity = process.connection_id();
    for interval in [Duration::ZERO, Duration::from_millis(30)] {
        assert!(matches!(process.poll(interval).unwrap(), Poll::Idle));
        assert!(!process.is_closed());
        assert!(!process.reaped());
        assert_eq!(process.connection_id(), identity);
    }
    // The silent peer does not read; this tiny frame still fits the pipe and
    // demonstrates that an idle poll did not close the writer.
    process
        .send(
            &Connection::new()
                .begin_initialize("fixture-client", "1.0")
                .unwrap(),
        )
        .unwrap();
    process.close().unwrap();
    assert!(process.reaped());
    assert!(matches!(
        process.poll(Duration::ZERO).unwrap(),
        Poll::Closed
    ));
}

#[test]
fn poll_protocol_errors_remain_fatal() {
    for mode in ["malformed", "partial"] {
        let mut process = spawn(Some(mode));
        let error = process.poll(Duration::from_secs(5)).unwrap_err();
        assert!(matches!(error.cause, Failure::Io(_)));
        assert!(process.is_closed());
        assert!(process.reaped());
    }
}
fn message(process: &mut Process) -> Message {
    process
        .receive(Duration::from_secs(5))
        .unwrap()
        .expect("frame expected")
}
fn exercise(mode: Option<&str>) -> Vec<u8> {
    let mut process = spawn(mode);
    let mut connection = Connection::new();
    let initialized = codex_handshake::initialize(
        &mut process,
        &mut connection,
        "fixture-client",
        "1.0",
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(initialized.server["userAgent"], "synthetic-codex-test");
    assert!(initialized.notifications.is_empty());
    assert_eq!(connection.state(), State::Ready);
    let request = connection.request("model/list", Some(json!({}))).unwrap();
    let expected_id = request.id().unwrap().clone();
    process.send(&request).unwrap();
    let Event::Response { id, result, .. } = connection.receive(message(&mut process)).unwrap()
    else {
        panic!("model response expected")
    };
    assert_eq!(id, expected_id);
    assert_eq!(result.unwrap(), json!({"data":[],"nextCursor":null}));
    assert!(
        matches!(connection.receive(message(&mut process)).unwrap(), Event::Notification { method, .. } if method == "fixture/notification")
    );
    let Event::ServerRequest { id, .. } = connection.receive(message(&mut process)).unwrap() else {
        panic!("server request expected")
    };
    process
        .send(&Message::Response {
            id,
            result: Ok(json!({"decision":"decline"})),
            extra: Map::new(),
        })
        .unwrap();
    assert!(
        matches!(connection.receive(message(&mut process)).unwrap(), Event::Notification { method, .. } if method == "fixture/complete")
    );
    assert!(matches!(
        process.poll(Duration::from_secs(5)).unwrap(),
        Poll::Closed
    ));
    assert!(process.is_closed());
    assert!(process.reaped());
    assert!(matches!(
        process.send(&request).unwrap_err().cause,
        Failure::Closed
    ));
    assert!(matches!(
        process
            .receive(Duration::from_millis(100))
            .unwrap_err()
            .cause,
        Failure::Closed
    ));
    process.close().unwrap();
    process.stderr_bytes()
}

#[test]
fn healthy_child_and_stderr_flood_complete_without_blocking() {
    assert!(exercise(None).is_empty());
    let stderr = exercise(Some("floodstderr"));
    assert!(!stderr.is_empty());
    assert!(stderr.len() <= 4096);
    assert!(stderr.iter().all(|byte| *byte == b'x'));
}

#[test]
fn receive_timeout_closes_child_and_subsequent_io_fails() {
    let mut process = spawn(Some("silent"));
    let started = Instant::now();
    let error = process.receive(Duration::from_millis(100)).unwrap_err();
    assert!(matches!(error.cause, Failure::Timeout));
    assert!(
        error.cleanup.is_empty(),
        "cleanup errors: {:?}",
        error.cleanup
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(process.is_closed());
    assert!(process.reaped());
    let initialize = Connection::new()
        .begin_initialize("fixture-client", "1.0")
        .unwrap();
    assert!(matches!(
        process.send(&initialize).unwrap_err().cause,
        Failure::Closed
    ));
    assert!(matches!(
        process
            .receive(Duration::from_millis(100))
            .unwrap_err()
            .cause,
        Failure::Closed
    ));
    process.close().unwrap();
}

#[test]
fn handshake_timeout_closes_connection_and_reaps_silent_child() {
    let mut process = spawn(Some("silent"));
    let mut connection = Connection::new();
    let started = Instant::now();
    let Err(error) = codex_handshake::initialize(
        &mut process,
        &mut connection,
        "fixture-client",
        "1.0",
        Duration::from_millis(100),
    ) else {
        panic!("deadline must fail")
    };
    assert!(
        error.cause == "handshake_timeout"
            || (error.cause == "transport"
                && error
                    .transport
                    .as_ref()
                    .is_some_and(|transport| matches!(transport.cause, Failure::Timeout)))
    );
    assert!(error.cleanup.is_none());
    assert_eq!(connection.state(), State::Closed);
    assert!(process.is_closed());
    assert!(process.reaped());
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(matches!(
        process
            .receive(Duration::from_millis(100))
            .unwrap_err()
            .cause,
        Failure::Closed
    ));
}

#[test]
fn malformed_and_truncated_output_are_fatal_not_eof() {
    for mode in ["malformed", "partial"] {
        let mut process = spawn(Some(mode));
        let error = process.receive(Duration::from_secs(5)).unwrap_err();
        assert!(
            matches!(error.cause, Failure::Io(_)),
            "{mode}: {:?}",
            error.cause
        );
        assert!(error.cleanup.is_empty());
        assert!(process.is_closed());
        assert!(process.reaped());
        assert!(matches!(
            process
                .receive(Duration::from_millis(100))
                .unwrap_err()
                .cause,
            Failure::Closed
        ));
        process.close().unwrap();
    }
}

#[test]
fn intermediate_notifications_do_not_extend_handshake_deadline() {
    let mut process = spawn(Some("notification-drip"));
    let mut connection = Connection::new();
    let result = plugness_core::codex_handshake::initialize(
        &mut process,
        &mut connection,
        "fixture-client",
        "1",
        Duration::from_millis(100),
    );
    assert!(result.is_err());
    assert_eq!(connection.state(), State::Closed);
    assert!(process.is_closed());
    assert!(process.reaped());
}

#[test]
fn repeated_close_preserves_unconfirmed_descendant_pipe_cleanup() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_plugness-test-codex"));
    command.arg("descendant-pipes");
    let mut process = Process::spawn(
        &mut command,
        Limits {
            shutdown_timeout: Duration::from_millis(20),
            ..Limits::default()
        },
    )
    .unwrap();
    assert!(
        matches!(message(&mut process), Message::Notification { method, .. } if method == "fixture/descendant_started")
    );
    let first = process.close().unwrap_err();
    assert!(matches!(first.cause, Failure::Cleanup));
    assert!(
        first
            .cleanup
            .iter()
            .any(|cause| cause.ends_with("shutdown_unconfirmed"))
    );
    let again = process.close().unwrap_err();
    assert_eq!(first.cleanup, again.cleanup);
    assert_eq!(
        process.poll(Duration::ZERO).unwrap_err().cleanup,
        first.cleanup
    );
    assert!(process.is_closed());
    // The synthetic descendant exits on its own; no tree-kill claim is made.
    std::thread::sleep(Duration::from_millis(550));
    assert_eq!(process.close().unwrap_err().cleanup, first.cleanup);
}
