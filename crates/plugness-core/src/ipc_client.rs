//! Daemon-first operator client. Only an unavailable endpoint before any bytes
//! are sent permits local fallback; uncertain writes are never replayed.
use plugness_ir::ipc_wire::{self, Frame, Id, Message, RpcError};
use plugness_platform::{LocalPipe, MAX_IO_BYTES};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};
fn error(reason: &str) -> RpcError {
    RpcError {
        code: -32603,
        message: reason.into(),
        data: None,
    }
}
fn unavailable(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
    )
}
pub fn call_if_running(
    root: &Path,
    domain: &plugness_types::DomainId,
    method: &str,
    params: &Value,
) -> Result<Option<Value>, RpcError> {
    let home = match std::env::var_os("PLUGNESS_HOME") {
        Some(path) => crate::operator_home::Home::open(Path::new(&path), root, &[]),
        None => crate::operator_home::Home::project_default(root),
    };
    let home = match home {
        Ok(home) => home,
        Err(crate::operator_home::Error::Io(e)) if unavailable(&e) => return Ok(None),
        Err(_) => return Err(error("operator_home_unavailable")),
    };
    call(&home, root, domain, method, params, Duration::from_secs(60))
}
fn call(
    home: &crate::operator_home::Home,
    root: &Path,
    domain: &plugness_types::DomainId,
    method: &str,
    params: &Value,
    timeout: Duration,
) -> Result<Option<Value>, RpcError> {
    let endpoint = home
        .endpoint_name()
        .map_err(|_| error("operator_endpoint_unavailable"))?;
    let mut pipe = match LocalPipe::connect(&endpoint, Duration::from_secs(2).min(timeout)) {
        Ok(pipe) => pipe,
        Err(e) if unavailable(&e) => return Ok(None),
        Err(_) => return Err(error("daemon_connect_failed")),
    };
    // From this point no error can authorize local fallback.
    let token = home
        .read_token()
        .map_err(|_| error("operator_token_unavailable"))?;
    let hello=token.with_value(|token|Message::Request{id:Id::String("hello".into()),method:"ipc.hello".into(),params:Some(json!({"protocol":1,"role":"operator","token":token,"client":{"name":"plugness-cli","version":env!("CARGO_PKG_VERSION"),"language":"rust"}}))});
    let acknowledgement = exchange(
        &mut pipe,
        &hello,
        "hello",
        Duration::from_secs(5).min(timeout),
    )?;
    if acknowledgement["protocol"] != 1 || acknowledgement["role"] != "operator" {
        return Err(error("daemon_hello_mismatch"));
    }
    let mut params = params.clone();
    let object = params
        .as_object_mut()
        .ok_or_else(|| error("invalid_params"))?;
    object.insert("root".into(), json!(root));
    object.insert("domain".into(), json!(domain.as_str()));
    let request = Message::Request {
        id: Id::String("operation".into()),
        method: method.into(),
        params: Some(params),
    };
    exchange(&mut pipe, &request, "operation", timeout).map(Some)
}
pub(crate) fn exchange(
    pipe: &mut LocalPipe,
    message: &Message,
    id: &str,
    timeout: Duration,
) -> Result<Value, RpcError> {
    if timeout.is_zero() {
        return Err(error("daemon_timeout"));
    }
    let deadline = Instant::now() + timeout;
    let bytes = zeroize::Zeroizing::new(
        ipc_wire::encode_line(message).map_err(|_| error("daemon_request_invalid"))?,
    );
    let mut offset = 0;
    while offset < bytes.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(error("daemon_timeout"));
        }
        let count = pipe
            .write(
                &bytes[offset..bytes.len().min(offset + MAX_IO_BYTES)],
                remaining,
            )
            .map_err(|_| error("daemon_write_uncertain"))?;
        if count == 0 {
            return Err(error("daemon_write_uncertain"));
        }
        offset += count;
    }
    let mut decoder = crate::ipc_framing::Decoder::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(error("daemon_response_timeout"));
        }
        let bytes = pipe
            .read(MAX_IO_BYTES, remaining)
            .map_err(|_| error("daemon_response_unavailable"))?;
        if bytes.is_empty() {
            return Err(error("daemon_response_eof"));
        }
        let step = decoder
            .feed(&bytes)
            .map_err(|_| error("daemon_response_invalid"))?;
        if step.consumed != bytes.len() {
            return Err(error("daemon_unsolicited_response"));
        }
        if let Some(frame) = step.frame {
            let Frame::Single(Message::Response {
                id: response_id,
                result,
            }) = ipc_wire::parse_line(&frame).map_err(|_| error("daemon_response_invalid"))?
            else {
                return Err(error("daemon_response_invalid"));
            };
            if response_id != Id::String(id.into()) {
                return Err(error("daemon_response_id"));
            }
            return result;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "ipc-client-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    #[cfg_attr(
        windows,
        ignore = "requires unrestricted current-user named-pipe client access"
    )]
    fn native_authenticated_client_routes_to_daemon_and_absence_alone_allows_fallback() {
        let f = Fixture::new();
        let domain: plugness_types::DomainId = "d".parse().unwrap();
        let home = crate::operator_home::Home::project_default(&f.0).unwrap();
        assert!(
            call(
                &home,
                &f.0,
                &domain,
                "ledger.list",
                &json!({}),
                Duration::from_secs(2)
            )
            .unwrap_or_else(|e| panic!("{}", e.message))
            .is_none()
        );
        let mut server = crate::ipc_daemon::Server::bind(
            crate::operator_home::Home::project_default(&f.0).unwrap(),
        )
        .unwrap();
        let root = f.0.clone();
        let d = domain.clone();
        let worker = std::thread::spawn(move || {
            let mut store =
                crate::sqlite_store::Store::open(&root, &d, Default::default()).unwrap();
            let mut service = crate::service_api::Service {
                root: &root,
                store: &mut store,
                domain: &d,
                clock: 0,
                secrets: &[],
            };
            for _ in 0..2 {
                let mut session = server.accept(Duration::from_secs(3)).unwrap();
                session.step(&mut service, Duration::from_secs(3)).unwrap();
                session.step(&mut service, Duration::from_secs(3)).unwrap();
            }
        });
        let response = call(
            &home,
            &f.0,
            &domain,
            "ledger.list",
            &json!({}),
            Duration::from_secs(3),
        )
        .unwrap_or_else(|e| panic!("{}", e.message))
        .unwrap();
        assert_eq!(response["status"], "ok");
        let wrong = call(
            &home,
            &f.0,
            &"other".parse().unwrap(),
            "ledger.list",
            &json!({}),
            Duration::from_secs(3),
        )
        .unwrap_or_else(|e| panic!("{}", e.message))
        .unwrap();
        assert_eq!(wrong["data"]["reason"], "domain_mismatch");
        worker.join().unwrap();
    }
    struct LoseReply(Arc<AtomicU64>);
    impl crate::ipc_connection::MessageService for LoseReply {
        fn clock(&self) -> i64 {
            0
        }
        fn set_clock(&mut self, _clock: i64) {}
        fn receive(
            &mut self,
            gate: &mut crate::ipc_hello::Gate<'_>,
            message: Message,
        ) -> crate::ipc_handshake::Action {
            let message = match crate::ipc_handshake::receive(gate, message) {
                crate::ipc_handshake::Action::Dispatch(message) => message,
                other => return other,
            };
            assert!(matches!(message,Message::Request{method,..}if method=="mutate"));
            self.0.fetch_add(1, Ordering::SeqCst);
            crate::ipc_handshake::Action::Silent { close: true }
        }
    }
    #[test]
    #[cfg_attr(
        windows,
        ignore = "requires unrestricted current-user named-pipe client access"
    )]
    fn committed_request_lost_reply_is_error_never_local_fallback() {
        let f = Fixture::new();
        let domain = "d".parse().unwrap();
        let home = crate::operator_home::Home::project_default(&f.0).unwrap();
        let mut server = crate::ipc_daemon::Server::bind(
            crate::operator_home::Home::project_default(&f.0).unwrap(),
        )
        .unwrap();
        let calls = Arc::new(AtomicU64::new(0));
        let count = calls.clone();
        let worker = std::thread::spawn(move || {
            let mut session = server.accept(Duration::from_secs(3)).unwrap();
            let mut service = LoseReply(count);
            session.step(&mut service, Duration::from_secs(3)).unwrap();
            session.step(&mut service, Duration::from_secs(3)).unwrap();
        });
        assert!(
            call(
                &home,
                &f.0,
                &domain,
                "mutate",
                &json!({}),
                Duration::from_secs(2)
            )
            .is_err()
        );
        worker.join().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
