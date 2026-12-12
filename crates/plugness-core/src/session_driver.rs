//! Effectful host adapter boundary. Implementations must fail when the
//! versioned manifest cannot provide a verified mechanism for an operation.
use serde_json::Value;
use std::{collections::BTreeSet, path::Path, time::Duration};
pub struct StartContext<'a> {
    pub session_id: &'a str,
    pub workcell: &'a Path,
    pub host_directory: &'a Path,
    pub brief: &'a str,
    /// Stored host session ID only; never "most recent".
    pub resume_session: Option<&'a str>,
}
#[derive(Debug)]
pub struct Error {
    pub reason: &'static str,
}
#[derive(Debug)]
pub enum HostEvent {
    Submitted { output: Value, summary: String },
    Compacted,
    Exited,
    Idle,
}
/// Trusted executable adapter, not an interface deserialized from agent input.
/// Inventory must be observed from this launched host after startup; a copy of
/// the expected tool list does not satisfy loaded_tools.
pub trait Driver {
    /// Trusted evaluation transport override. Tokens stay in child environment.
    fn configure_inference_transport(&mut self, _provider: &str, _base_url: &str, _token: &str) -> Result<(), Error> {
        Err(Error { reason: "inference_transport_unsupported" })
    }
    /// Trusted native adapters bind the durable spawn intent before creating a child.
    fn configure_recovery(&mut self,_token:&str)->Result<bool,Error>{Ok(false)}
    /// Native ownership proof for restart; synthetic adapters return no OS authority.
    fn recovery_identity(
        &self,
    ) -> Result<Option<plugness_platform::process_identity::Identity>, Error> {
        Ok(None)
    }
    /// Only the session owner supplies proxy credentials. Unsupported adapters
    /// refuse startup rather than silently permit direct egress.
    fn configure_network(&mut self, environment: &[(String, String)]) -> Result<(), Error> {
        if environment.is_empty() {
            Ok(())
        } else {
            Err(Error {
                reason: "host_proxy_environment_unsupported",
            })
        }
    }
    fn start(&mut self, context: &StartContext<'_>) -> Result<u32, Error>;
    fn loaded_tools(&mut self, timeout: Duration) -> Result<BTreeSet<String>, Error>;
    /// Install the admitted immutable session and ledger ownership after startup
    /// inventory verification, before any model turn is sent.
    fn bind_runtime(
        &mut self,
        _prepared: &crate::session_preflight::Prepared,
        _session: &str,
        _attempt: &str,
        _lease_owner: &str,
        _store: &mut crate::sqlite_store::Store,
        _clock: i64,
    ) -> Result<(), Error> {
        Ok(())
    }
    /// Trusted adapter selection; native delivery remains the default.
    fn context_via_mcp(&self) -> bool { false }
    fn inject(&mut self, block: &str) -> Result<(), Error>;
    /// Request compaction through an observed native protocol. The completion
    /// event is still delivered by next(); requesting it is not an observation.
    fn compact(&mut self) -> Result<(), Error> {
        Err(Error { reason: "host_compaction_request_unsupported" })
    }
    fn next(&mut self, timeout: Duration) -> Result<HostEvent, Error>;
    /// Kill/reap the owned process tree and confirm shutdown, or return failure.
    fn stop(&mut self) -> Result<(), Error>;
}

/// Explicit Plan C adapter selected by trusted host integration after capability
/// qualification. This is never enabled by an agent RPC or an environment value.
pub struct McpContext<D>(pub D);
impl<D: Driver> Driver for McpContext<D> {
    fn configure_inference_transport(&mut self, provider: &str, base_url: &str, token: &str) -> Result<(), Error> { self.0.configure_inference_transport(provider, base_url, token) }
    fn context_via_mcp(&self) -> bool { true }
    fn compact(&mut self) -> Result<(), Error> { self.0.compact() }
    fn configure_recovery(&mut self, token: &str) -> Result<bool, Error> { self.0.configure_recovery(token) }
    fn recovery_identity(&self) -> Result<Option<plugness_platform::process_identity::Identity>, Error> { self.0.recovery_identity() }
    fn configure_network(&mut self, environment: &[(String, String)]) -> Result<(), Error> { self.0.configure_network(environment) }
    fn start(&mut self, context: &StartContext<'_>) -> Result<u32, Error> { self.0.start(context) }
    fn loaded_tools(&mut self, timeout: Duration) -> Result<BTreeSet<String>, Error> { self.0.loaded_tools(timeout) }
    fn bind_runtime(&mut self, prepared: &crate::session_preflight::Prepared, session: &str, attempt: &str,
        lease_owner: &str, store: &mut crate::sqlite_store::Store, clock: i64) -> Result<(), Error> {
        self.0.bind_runtime(prepared, session, attempt, lease_owner, store, clock)
    }
    fn inject(&mut self, block: &str) -> Result<(), Error> { self.0.inject(block) }
    fn next(&mut self, timeout: Duration) -> Result<HostEvent, Error> { self.0.next(timeout) }
    fn stop(&mut self) -> Result<(), Error> { self.0.stop() }
}
