//! Per-connection IPC hello gate. Endpoint security and physical I/O are separate.
use crate::operator_auth::{Authority, Connection, Operator, OperatorSession};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use std::{ops::Deref, sync::Arc};

enum AuthorityRef<'a> {
    Borrowed(&'a Authority),
    Shared(Arc<Authority>),
}
impl Deref for AuthorityRef<'_> {
    type Target = Authority;
    fn deref(&self) -> &Authority {
        match self {
            Self::Borrowed(a) => a,
            Self::Shared(a) => a,
        }
    }
}

pub const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failure {
    pub code: i64,
    pub reason: &'static str,
    pub close: bool,
    pub respond: bool,
}
impl Failure {
    pub fn data(&self) -> Value {
        if self.code == -32011 {
            json!({"reason":self.reason,"daemon_protocol":1})
        } else {
            json!({"reason":self.reason})
        }
    }
}
/// Dispatch is routing information, not an authorization capability. Actual
/// mutations must use operator(), whose guard revalidates at commit time.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Initialized(Value),
    Dispatch,
}
pub struct Gate<'a> {
    pub(crate) subscriptions: std::sync::Mutex<crate::service_api::events::Subscriptions>,
    daemon: Option<Arc<crate::serve_operation::RunningDaemon>>,
    agents: Option<Arc<crate::agent_auth::Registry>>,
    agent: Option<crate::agent_auth::Grant>,
    authority: AuthorityRef<'a>,
    connection: Connection,
    session: Option<OperatorSession>,
    started: Instant,
    closed: bool,
    id: String,
    callback_owner: String,
}
impl<'a> Gate<'a> {
    /// The transport owner allocates one gate per accepted socket/pipe. The
    /// identifier is descriptive only and must be assigned by that owner.
    pub fn new(authority: &'a Authority, connection_id: String) -> Self {
        Self::new_at(authority, connection_id, Instant::now())
    }
    pub(crate) fn new_at(
        authority: &'a Authority,
        connection_id: String,
        started: Instant,
    ) -> Self {
        Self::with_authority(AuthorityRef::Borrowed(authority), connection_id, started)
    }
    pub(crate) fn new_shared(
        authority: Arc<Authority>,
        connection_id: String,
        started: Instant,
    ) -> Gate<'static> {
        Gate::with_authority(AuthorityRef::Shared(authority), connection_id, started)
    }
    fn with_authority(
        authority: AuthorityRef<'a>,
        connection_id: String,
        started: Instant,
    ) -> Self {
        Self {
            subscriptions: Default::default(),
            daemon: None,
            agents: None,
            agent: None,
            authority,
            connection: Connection::new(),
            session: None,
            started,
            closed: false,
            id: connection_id,
            callback_owner: {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                format!(
                    "gate-{}",
                    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                )
            },
        }
    }
    pub(crate) fn local(authority: &'a Authority) -> Self {
        let mut gate = Self::new(authority, "local-operator".into());
        gate.session = Some(authority.local_authenticate(&gate.connection));
        gate
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    pub(crate) fn set_daemon(&mut self, daemon: Arc<crate::serve_operation::RunningDaemon>) {
        self.daemon = Some(daemon);
    }
    pub(crate) fn daemon(&self) -> Option<&crate::serve_operation::RunningDaemon> {
        self.daemon.as_deref()
    }
    pub(crate) fn hello_remaining(&self) -> Option<Duration> {
        (self.session.is_none() && self.agent.is_none())
            .then(|| HELLO_TIMEOUT.saturating_sub(self.started.elapsed()))
    }
    pub fn close(&mut self) {
        crate::callback_registry::remove_owner(&self.callback_owner);
        self.closed = true;
        self.session = None;
        self.agent = None;
        let _ = self.connection.close();
    }
    /// Call from the I/O deadline loop even when no complete frame arrives.
    pub fn check_deadline(&mut self) -> Result<(), Failure> {
        if self.closed {
            return Err(self.failure(-32012, "ipc_unauthorized", true, false));
        }
        if self.session.is_none() && self.agent.is_none() && self.started.elapsed() >= HELLO_TIMEOUT
        {
            return Err(self.failure(-32010, "ipc_not_initialized", true, false));
        }
        Ok(())
    }
    fn failure(&mut self, code: i64, reason: &'static str, close: bool, respond: bool) -> Failure {
        if close {
            self.close();
        }
        Failure {
            code,
            reason,
            close,
            respond,
        }
    }
    /// The wire layer must already have validated the JSON-RPC envelope.
    /// Borrowed params (including token) must never be logged by the caller.
    pub fn receive(
        &mut self,
        method: &str,
        params: Option<&Value>,
        notification: bool,
    ) -> Result<Outcome, Failure> {
        self.check_deadline()?;
        let respond = !notification;
        if self.agent.is_some() {
            if method == "ipc.hello" {
                return Err(self.failure(-32600, "invalid_request", true, respond));
            }
            if self.agent_identity().is_err() {
                return Err(self.failure(-32012, "ipc_unauthorized", true, respond));
            }
            return Ok(Outcome::Dispatch);
        }
        if self.session.is_some() {
            if method == "ipc.hello" {
                return Err(self.failure(-32600, "invalid_request", true, respond));
            }
            let session = self.session.as_ref().expect("initialized");
            if self
                .authority
                .with_operator(&self.connection, session, || ())
                .is_err()
            {
                return Err(self.failure(-32012, "ipc_unauthorized", true, respond));
            }
            return Ok(Outcome::Dispatch);
        }
        if method != "ipc.hello" || notification {
            return Err(self.failure(-32010, "ipc_not_initialized", false, respond));
        }
        let Some(params) = params.and_then(Value::as_object) else {
            return Err(self.failure(-32602, "invalid_params", false, respond));
        };
        let valid_keys = params.keys().all(|key| {
            matches!(
                key.as_str(),
                "protocol" | "role" | "token" | "session" | "client"
            )
        });
        let protocol = params
            .get("protocol")
            .filter(|value| value.as_i64().is_some() || value.as_u64().is_some());
        let role = params.get("role").and_then(Value::as_str);
        let client = params.get("client").and_then(Value::as_object);
        let client_valid = client.is_some_and(|client| {
            client.len() == 3
                && client.get("name").is_some_and(Value::is_string)
                && client.get("version").is_some_and(Value::is_string)
                && matches!(
                    client.get("language").and_then(Value::as_str),
                    Some("rust" | "node" | "python" | "other")
                )
        });
        if !valid_keys
            || protocol.is_none()
            || !matches!(role, Some("operator" | "agent"))
            || !client_valid
            || (role == Some("operator") && params.contains_key("session"))
        {
            return Err(self.failure(-32602, "invalid_params", false, respond));
        }
        if protocol.and_then(Value::as_u64) != Some(1) {
            return Err(self.failure(-32011, "ipc_version_mismatch", true, respond));
        }
        if role == Some("agent") {
            let grant = self.agents.as_ref().and_then(|a| {
                a.authenticate(
                    params.get("session")?.as_str()?,
                    params.get("token")?.as_str()?,
                )
                .ok()
            });
            let Some(grant) = grant else {
                return Err(self.failure(-32012, "ipc_unauthorized", true, respond));
            };
            let domain = grant.identity().domain.clone();
            self.agent = Some(grant);
            return Ok(Outcome::Initialized(
                json!({"protocol":1,"daemon_version":env!("CARGO_PKG_VERSION"),"role":"agent","connection_id":self.id,"domain":domain}),
            ));
        }
        let token = params.get("token").and_then(Value::as_str).unwrap_or("");
        let session = self
            .authority
            .authenticate(&self.connection, token)
            .map_err(|_| self.failure(-32012, "ipc_unauthorized", true, respond))?;
        self.session = Some(session);
        Ok(Outcome::Initialized(
            json!({"protocol":1,"daemon_version":env!("CARGO_PKG_VERSION"),"role":"operator","connection_id":self.id,"domain":null}),
        ))
    }
    pub fn set_agents(&mut self, agents: Arc<crate::agent_auth::Registry>) {
        self.agents = Some(agents);
    }
    pub fn with_agents(mut self, agents: Arc<crate::agent_auth::Registry>) -> Self {
        self.agents = Some(agents);
        self
    }
    pub(crate) fn callback_owner(&self) -> &str {
        &self.callback_owner
    }
    pub fn agent_identity(&self) -> Result<crate::agent_auth::Identity, Failure> {
        let failure = Failure {
            code: -32012,
            reason: "ipc_unauthorized",
            close: true,
            respond: true,
        };
        if self.closed {
            return Err(failure);
        }
        self.agents
            .as_ref()
            .ok_or(failure)?
            .authorize(self.agent.as_ref().ok_or(failure)?, Clone::clone)
            .map_err(|_| failure)
    }
    pub fn is_agent(&self) -> bool {
        self.agent.is_some()
    }
    pub fn operator(&self) -> Result<Operator<'_>, Failure> {
        let failure = Failure {
            code: -32012,
            reason: "ipc_unauthorized",
            close: true,
            respond: true,
        };
        let session = self.session.as_ref().ok_or(failure)?;
        if self.closed {
            return Err(failure);
        }
        // The returned context retains no cached grant; Store rechecks it.
        Ok(self.authority.operator(&self.connection, session))
    }
}
impl Drop for Gate<'_> {
    fn drop(&mut self) {
        crate::callback_registry::remove_owner(&self.callback_owner);
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(token: &str) -> Value {
        json!({"protocol":1,"role":"operator","token":token,
            "client":{"name":"fixture","version":"test","language":"rust"}})
    }
    fn initialize(gate: &mut Gate<'_>, authority: &Authority) {
        authority.test_with_token(|token| {
            let result = gate
                .receive("ipc.hello", Some(&params(token)), false)
                .unwrap();
            assert_eq!(
                result,
                Outcome::Initialized(json!({"protocol":1,
                "daemon_version":env!("CARGO_PKG_VERSION"),"role":"operator",
                "connection_id":"fixture","domain":null}))
            );
        });
    }

    #[test]
    fn valid_hello_grants_guard_and_dispatch_without_extending_deadline() {
        let authority = Authority::generate().unwrap();
        let mut gate = Gate::new(&authority, "fixture".into());
        initialize(&mut gate, &authority);
        assert_eq!(gate.operator().unwrap().run(|| 42), Ok(42));
        gate.started = Instant::now() - HELLO_TIMEOUT;
        assert!(gate.check_deadline().is_ok());
        assert_eq!(
            gate.receive("approval.decide", None, false),
            Ok(Outcome::Dispatch)
        );
        assert_eq!(
            gate.receive("ipc.cancel", None, true),
            Ok(Outcome::Dispatch)
        );
    }

    #[test]
    fn notifications_and_prehello_calls_never_authenticate() {
        let authority = Authority::generate().unwrap();
        let mut gate = Gate::new(&authority, "fixture".into());
        let original_deadline = gate.started;
        authority.test_with_token(|token| {
            let error = gate
                .receive("ipc.hello", Some(&params(token)), true)
                .unwrap_err();
            assert_eq!(
                (error.code, error.respond, error.close),
                (-32010, false, false)
            );
        });
        assert!(gate.operator().is_err());
        for notification in [false, true] {
            let error = gate
                .receive("approval.decide", None, notification)
                .unwrap_err();
            assert_eq!((error.code, error.respond), (-32010, !notification));
        }
        assert_eq!(gate.started, original_deadline);
        initialize(&mut gate, &authority);
    }

    #[test]
    fn strict_fields_reject_before_authentication_or_version_mismatch() {
        let authority = Authority::generate().unwrap();
        authority.test_with_token(|token| {
            for mutation in [
                "extra", "nested", "session", "language", "role", "protocol", "client",
            ] {
                let mut value = params(token);
                match mutation {
                    "extra" => value["extra"] = json!(true),
                    "nested" => value["client"]["extra"] = json!(true),
                    "session" => value["session"] = Value::Null,
                    "language" => value["client"]["language"] = json!("shell"),
                    "role" => value["role"] = json!("main"),
                    "protocol" => value["protocol"] = json!("1"),
                    _ => {
                        value["client"].as_object_mut().unwrap().remove("name");
                    }
                }
                let mut gate = Gate::new(&authority, "fixture".into());
                let error = gate.receive("ipc.hello", Some(&value), false).unwrap_err();
                assert_eq!(
                    (error.code, error.close, error.respond),
                    (-32602, false, true),
                    "{mutation}"
                );
                assert_eq!(error.data(), json!({"reason":"invalid_params"}));
                assert!(gate.operator().is_err());
                initialize(&mut gate, &authority);
            }
            let mut gate = Gate::new(&authority, "fixture".into());
            let mut value = params(token);
            value["protocol"] = json!(2);
            value["client"]["extra"] = json!(true);
            assert_eq!(
                gate.receive("ipc.hello", Some(&value), false)
                    .unwrap_err()
                    .code,
                -32602
            );
        });
    }

    #[test]
    fn missing_wrong_and_malformed_tokens_close_without_disclosing_input() {
        let authority = Authority::generate().unwrap();
        for token in [
            None,
            Some(Value::Null),
            Some(json!(7)),
            Some(json!("sentinel-secret")),
            Some(json!("F".repeat(64))),
            Some(json!("0".repeat(64))),
        ] {
            let mut gate = Gate::new(&authority, "fixture".into());
            let mut value = params("");
            match token {
                Some(token) => value["token"] = token,
                None => {
                    value.as_object_mut().unwrap().remove("token");
                }
            }
            let error = gate.receive("ipc.hello", Some(&value), false).unwrap_err();
            assert_eq!(
                (error.code, error.close, error.respond),
                (-32012, true, true)
            );
            assert_eq!(error.data(), json!({"reason":"ipc_unauthorized"}));
            assert!(gate.is_closed());
            assert!(gate.operator().is_err());
            assert!(
                !gate
                    .receive("ipc.hello", Some(&params("")), false)
                    .unwrap_err()
                    .respond
            );
        }
    }

    #[test]
    fn version_mismatch_precedes_bad_token_and_agent_is_fail_closed() {
        let authority = Authority::generate().unwrap();
        let mut gate = Gate::new(&authority, "fixture".into());
        let mut value = params("wrong");
        value["protocol"] = json!(2);
        let error = gate.receive("ipc.hello", Some(&value), false).unwrap_err();
        assert_eq!((error.code, error.close), (-32011, true));
        assert_eq!(
            error.data(),
            json!({"reason":"ipc_version_mismatch","daemon_protocol":1})
        );
        authority.test_with_token(|token| {
            let mut gate = Gate::new(&authority, "fixture".into());
            let mut value = params(token);
            value["role"] = json!("agent");
            value["session"] = json!("session");
            assert_eq!(
                gate.receive("ipc.hello", Some(&value), false)
                    .unwrap_err()
                    .code,
                -32012
            );
            assert!(gate.is_closed());
            assert!(gate.operator().is_err());
        });
    }

    #[test]
    fn repeated_hello_rotation_drop_and_expiry_revoke_access() {
        let authority = Authority::generate().unwrap();
        for notification in [false, true] {
            let mut gate = Gate::new(&authority, "fixture".into());
            initialize(&mut gate, &authority);
            let issued = gate.session.as_ref().unwrap().clone();
            let error = gate.receive("ipc.hello", None, notification).unwrap_err();
            assert_eq!(
                (error.code, error.close, error.respond),
                (-32600, true, !notification)
            );
            assert!(
                authority
                    .with_operator(&gate.connection, &issued, || panic!("revoked"))
                    .is_err()
            );
        }
        let mut gate = Gate::new(&authority, "fixture".into());
        initialize(&mut gate, &authority);
        authority.rotate().unwrap();
        assert!(gate.operator().unwrap().run(|| panic!("rotated")).is_err());
        assert_eq!(
            gate.receive("approval.decide", None, false)
                .unwrap_err()
                .code,
            -32012
        );
        assert!(gate.is_closed());
        let mut gate = Gate::new(&authority, "fixture".into());
        initialize(&mut gate, &authority);
        let issued = gate.session.as_ref().unwrap().clone();
        drop(gate);
        assert!(
            authority
                .with_operator(&Connection::new(), &issued, || panic!("dropped"))
                .is_err()
        );
        let mut gate = Gate::new(&authority, "fixture".into());
        gate.started = Instant::now() - HELLO_TIMEOUT;
        let error = gate.check_deadline().unwrap_err();
        assert_eq!(
            (error.code, error.close, error.respond),
            (-32010, true, false)
        );
        assert!(gate.is_closed());
    }
}
