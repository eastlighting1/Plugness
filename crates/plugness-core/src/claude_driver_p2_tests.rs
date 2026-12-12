//! Transport boundary tests; these deliberately do not claim vendor acceptance.
use super::*;
fn transport(replies: Vec<Value>) -> (ClaudeDriver, mpsc::Receiver<Value>) {
    let executable = std::env::current_exe().unwrap();
    let host = Prepared {
        executable_sha256: crate::host_launcher::executable_digest(&executable).unwrap(),
        executable,
        version: "fixture".into(),
        arguments: vec![],
    };
    let mut driver = ClaudeDriver::new(host, std::env::current_dir().unwrap()).unwrap();
    driver.host_session = Some("host-session".into());
    driver.model = Some("old-model".into());
    let (incoming, receive) = mpsc::channel();
    let (outgoing, send) = mpsc::sync_channel::<(Vec<u8>, mpsc::Sender<bool>)>(4);
    let (observed, observations) = mpsc::channel();
    driver.inbound = Some(receive);
    driver.outbound = Some(outgoing);
    driver.workers.push(std::thread::spawn(move || {
        let mut replies = Some(replies);
        while let Ok((bytes, ack)) = send.recv() {
            observed
                .send(serde_json::from_slice(&bytes).unwrap())
                .unwrap();
            ack.send(true).unwrap();
            if let Some(replies) = replies.take() {
                for reply in replies {
                    if incoming.send(Ok(reply)).is_err() {
                        return;
                    }
                }
            }
        }
    }));
    (driver, observations)
}
#[test]
fn model_changes_only_after_matching_success_ack() {
    let (mut driver, observed) = transport(vec![
        json!({"type":"user","isReplay":true,"session_id":"host-session","message":{"content":"<local-command-stdout>Set model</local-command-stdout>"}}),
        json!({"type":"control_response","response":{"subtype":"success","request_id":"plugness-model-1"}}),
    ]);
    driver
        .set_model("new-model", Duration::from_millis(200))
        .unwrap();
    assert_eq!(driver.observed_model(), Some("new-model"));
    let request = observed.recv().unwrap();
    assert_eq!(request["request"]["subtype"], "set_model");
    assert_eq!(request["request"]["model"], "new-model");
    assert!(observed.try_recv().is_err());
}
#[test]
fn stale_error_malformed_and_early_turn_never_acknowledge_model() {
    for response in [
        json!({"type":"control_response","response":{"subtype":"success","request_id":"stale"}}),
        json!({"type":"control_response","response":{"subtype":"error","request_id":"plugness-model-1"}}),
        json!({"type":"control_response","response":{"request_id":"plugness-model-1"}}),
        json!({"type":"assistant"}),
        json!({"type":"user","isReplay":true,"session_id":"other-session","message":{"content":"<local-command-stdout>Set model</local-command-stdout>"}}),
    ] {
        let (mut driver, observed) = transport(vec![response]);
        assert!(
            driver
                .set_model("new-model", Duration::from_millis(200))
                .is_err()
        );
        assert_eq!(driver.observed_model(), Some("old-model"));
        assert_eq!(observed.recv().unwrap()["type"], "control_request");
        assert!(observed.try_recv().is_err());
    }
}
#[test]
fn missing_model_ack_is_bounded_and_does_not_send_user_input() {
    let (mut driver, observed) = transport(vec![]);
    let start = Instant::now();
    assert_eq!(
        driver
            .set_model("new-model", Duration::from_millis(10))
            .unwrap_err()
            .reason,
        "claude_model_ack_timeout"
    );
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(driver.observed_model(), Some("old-model"));
    assert_eq!(observed.recv().unwrap()["type"], "control_request");
    assert!(observed.try_recv().is_err());
}
#[test]
fn unadmitted_injection_closes_transport_without_input() {
    let (mut driver, observed) = transport(vec![]);
    assert!(driver.inject("never send").is_err());
    assert!(driver.outbound.is_none());
    assert!(observed.try_recv().is_err());
}
