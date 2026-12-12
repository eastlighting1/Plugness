#![cfg(feature = "test-fixtures")]
//! Child-process framing test with a synthetic peer, not Codex host evidence.
use plugness_core::codex_stdio;
use plugness_ir::{
    codex_connection::{Connection, Event, State},
    codex_wire::{Id, MAX_LINE_BYTES, Message},
};
use serde_json::{Map, json};
use std::{
    io::BufReader,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::Duration,
};

struct Peer {
    child: Child,
    input: ChildStdin,
    frames: Receiver<Result<Option<Message>, codex_stdio::Error>>,
    reader: Option<JoinHandle<()>>,
}
impl Peer {
    fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_plugness-test-codex"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let (send, frames) = mpsc::channel();
        let reader = thread::spawn(move || {
            let mut output = BufReader::with_capacity(7, output);
            loop {
                let frame = codex_stdio::read(&mut output, MAX_LINE_BYTES);
                let done = !matches!(&frame, Ok(Some(_)));
                if send.send(frame).is_err() || done {
                    break;
                }
            }
        });
        Self {
            child,
            input,
            frames,
            reader: Some(reader),
        }
    }
    fn receive(&self) -> Option<Message> {
        self.frames
            .recv_timeout(Duration::from_secs(5))
            .expect("synthetic peer response deadline")
            .unwrap()
    }
    fn write(&mut self, message: &Message) {
        codex_stdio::write(&mut self.input, message).unwrap();
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

#[test]
fn synthetic_child_handshake_correlates_requests_and_surfaces_server_messages() {
    let mut peer = Peer::spawn();
    let mut connection = Connection::new();
    assert_eq!(connection.state(), State::New);
    peer.write(
        &connection
            .begin_initialize("fixture-client", "1.0")
            .unwrap(),
    );
    assert_eq!(connection.state(), State::AwaitInitialize);
    let Event::SendInitialized {
        message, result, ..
    } = connection.receive(peer.receive().unwrap()).unwrap()
    else {
        panic!("initialized frame expected")
    };
    assert_eq!(result["userAgent"], "synthetic-codex-test");
    assert_eq!(connection.state(), State::AwaitInitializedWrite);
    assert!(connection.request("model/list", Some(json!({}))).is_err());
    peer.write(&message);
    connection.mark_initialized_sent().unwrap();
    assert_eq!(connection.state(), State::Ready);
    let request = connection.request("model/list", Some(json!({}))).unwrap();
    let original_id = request.id().unwrap().clone();
    peer.write(&request);
    assert_eq!(connection.pending_count(), 1);
    let Event::Response { id, result, .. } = connection.receive(peer.receive().unwrap()).unwrap()
    else {
        panic!("model response expected")
    };
    assert_eq!(id, original_id);
    assert_eq!(result.unwrap(), json!({"data":[],"nextCursor":null}));
    assert_eq!(connection.pending_count(), 0);
    let Event::Notification { method, params, .. } =
        connection.receive(peer.receive().unwrap()).unwrap()
    else {
        panic!("notification expected")
    };
    assert_eq!(method, "fixture/notification");
    assert_eq!(params, Some(json!({"synthetic":true})));
    let Event::ServerRequest { id, method, .. } =
        connection.receive(peer.receive().unwrap()).unwrap()
    else {
        panic!("server request expected")
    };
    assert_eq!(id, Id::String("fixture-server-01".into()));
    assert_eq!(method, "item/commandExecution/requestApproval");
    // Classification never authorizes a command; this test always declines.
    peer.write(&Message::Response {
        id,
        result: Ok(json!({"decision":"decline"})),
        extra: Map::new(),
    });
    assert!(
        matches!(connection.receive(peer.receive().unwrap()).unwrap(), Event::Notification { method, .. } if method == "fixture/complete")
    );
    assert!(peer.receive().is_none());
    assert!(peer.child.wait().unwrap().success());
    connection.close();
    assert_eq!(connection.state(), State::Closed);
}
