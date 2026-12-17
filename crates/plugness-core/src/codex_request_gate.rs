//! Session-local admission boundary for actual Codex Responses request bytes.
//! Observation never forwards inference. Activation requires an independently
//! admitted inventory; observing a request is not permission to execute it.
use crate::codex_inventory_wire::{Inventory, RequestGuard, parse_bytes};
use std::collections::BTreeSet;

pub struct Gate {
    observed: Option<Inventory>,
    guard: Option<RequestGuard>,
    active: bool,
    closed: bool,
}
impl Default for Gate {
    fn default() -> Self {
        Self { observed: None, guard: None, active: false, closed: false }
    }
}
impl Gate {
    /// Called only on the actual outgoing request. The request is deliberately
    /// not returned as dispatchable bytes during observation.
    pub fn observe(&mut self, bytes: &[u8]) -> Result<&Inventory, &'static str> {
        if self.closed || self.active || self.observed.is_some() {
            return Err("codex_gate_observation_state");
        }
        let result = (|| Ok((parse_bytes(bytes)?, RequestGuard::from_observed_bytes(bytes)?)))();
        match result {
            Ok((inventory, guard)) => {
                self.observed = Some(inventory);
                self.guard = Some(guard);
                Ok(self.observed.as_ref().unwrap())
            }
            Err(reason) => { self.closed = true; Err(reason) }
        }
    }

    /// The factory must supply its admitted endpoint set and complete schema
    /// hash, not a manifest's declared names or the observation alone.
    pub fn activate(&mut self, endpoints: &BTreeSet<String>, schema: &str) -> Result<(), &'static str> {
        if self.closed || self.active { return Err("codex_gate_activation_state"); }
        let inventory = self.observed.as_ref().ok_or("codex_gate_not_observed")?;
        if &inventory.endpoints != endpoints || inventory.schema_sha256 != schema {
            self.closed = true;
            return Err("codex_gate_admission_mismatch");
        }
        self.active = true;
        Ok(())
    }

    pub fn expect_model(&mut self, model: &str) {
        if let Some(guard) = &mut self.guard { guard.expect_model(model); }
    }
    /// Execute the transport callback only after checking the same bytes.
    /// Failures close the gate. The callback owns origin, TLS, credential, and
    /// response limits; this boundary never rewrites or logs request contents.
    pub fn dispatch<T>(&mut self, method: &str, path: &str, content_encoding: Option<&str>,
        bytes: &[u8], forward: impl FnOnce(&[u8]) -> Result<T, &'static str>) -> Result<T, &'static str> {
        if self.closed || !self.active { return Err("codex_gate_not_active"); }
        if method != "POST" || path != "/v1/responses" ||
            content_encoding.is_some_and(|s| !s.eq_ignore_ascii_case("identity")) {
            self.closed = true;
            return Err("codex_gate_route_rejected");
        }
        let result = self.guard.as_mut().ok_or("codex_gate_not_observed")?
            .check(bytes).and_then(|()| forward(bytes));
        if result.is_err() { self.closed = true; }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const REQUEST: &[u8] = br#"{"model":"test","tools":[{"type":"function","name":"read","parameters":{"type":"object"}}]}"#;
    fn active() -> Gate {
        let mut gate = Gate::default();
        let inventory = gate.observe(REQUEST).unwrap().clone();
        gate.activate(&inventory.endpoints, &inventory.schema_sha256).unwrap();
        gate
    }
    #[test]
    fn observation_cannot_dispatch_and_admission_cannot_substitute_names() {
        let mut gate = Gate::default();
        let observed = gate.observe(REQUEST).unwrap().clone();
        assert_eq!(gate.dispatch("POST", "/v1/responses", None, REQUEST, |_| panic!("forwarded before admission")), Err::<(), _>("codex_gate_not_active"));
        assert_eq!(gate.activate(&BTreeSet::from(["Read".into()]), &observed.schema_sha256), Err("codex_gate_admission_mismatch"));
        assert_eq!(gate.activate(&observed.endpoints, &observed.schema_sha256), Err("codex_gate_activation_state"));
    }
    #[test]
    fn forwards_exact_bytes_once_but_never_changed_schema_or_other_route() {
        let mut gate = active();
        assert_eq!(gate.dispatch("POST", "/v1/responses", None, REQUEST, |bytes| { assert_eq!(bytes, REQUEST); Ok(42) }), Ok(42));
        let changed = String::from_utf8(REQUEST.to_vec()).unwrap().replace("read", "exec");
        assert!(gate.dispatch::<()>("POST", "/v1/responses", None, changed.as_bytes(), |_| panic!("schema drift forwarded")).is_err());
        assert!(gate.dispatch::<()>("POST", "/v1/responses", None, REQUEST, |_| panic!("closed gate forwarded")).is_err());
        for (method, path, encoding) in [("CONNECT", "/v1/responses", None), ("POST", "https://example.com/v1/responses", None), ("POST", "/v1/responses?x=1", None), ("POST", "/v1/responses", Some("gzip"))] {
            assert!(active().dispatch::<()>(method, path, encoding, REQUEST, |_| panic!("invalid route forwarded")).is_err());
        }
    }
}
