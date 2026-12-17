//! Authenticated approval.decide operation. Domain and clock come from the
//! trusted service context, never request params. No socket or token publisher.
use crate::{
    approval_lifecycle::{OperatorDecision, OperatorRequest},
    approval_store::Error,
    ipc_handshake::{self, Action},
    ipc_hello::Gate,
    sqlite_store::Store,
};
use plugness_ir::{
    approval::{ApprovalId, Status},
    diagnostic::Diagnostic,
    ipc_wire::{Message, RpcError},
    trail_mask::Secret,
};
use plugness_types::{DomainId, Name};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One selected Domain per service instance. Cross-Domain request lookup is a
/// future router responsibility; accepting a Domain from params is forbidden.
pub struct Service<'a> {
    pub store: &'a mut Store,
    pub domain: &'a DomainId,
    pub clock: i64,
    pub secrets: &'a [Secret],
}
fn protocol(code: i64, reason: &'static str) -> RpcError {
    RpcError {
        code,
        message: reason.into(),
        data: Some(json!({"reason":reason})),
    }
}
fn operation_error(code: &'static str, id: &ApprovalId) -> Result<Value, RpcError> {
    let args = BTreeMap::from([("id", id.as_str())]);
    let diagnostic = Diagnostic::from_catalog(code, "core", &args)
        .map_err(|_| protocol(-32603, "internal_error"))?;
    Ok(json!({"schema":1,"status":"error","data":{},"diagnostics":[diagnostic.to_json()]}))
}
impl Service<'_> {
    pub fn receive(&mut self, gate: &mut Gate<'_>, message: Message) -> Action {
        let message = match ipc_handshake::receive(gate, message) {
            Action::Dispatch(message) => message,
            other => return other,
        };
        let (id, method, params) = match message {
            Message::Request { id, method, params } => (Some(id), method, params),
            Message::Notification { method, params } => (None, method, params),
            Message::Response { .. } => unreachable!("handshake rejects responses"),
        };
        let mut result = if method == "approval.decide" {
            self.decide(gate, params.as_ref())
        } else if method == "approval.list" {
            self.list(gate, params.as_ref())
        } else if method == "serve.start" {
            self.serve_start(gate, params.as_ref())
        } else {
            Err(protocol(-32601, "method_not_found"))
        };
        if method == "approval.list" && result.is_ok() {
            if let Some(id) = &id {
                let response = Message::Response {
                    id: id.clone(),
                    result: result.clone(),
                };
                if plugness_ir::ipc_wire::encode_line(&response).is_err() {
                    result = Err(protocol(-32015, "ipc_busy"));
                }
            }
        }
        if let Err(error) = &result {
            if error.code == -32012 {
                gate.close();
            }
        }
        match id {
            Some(id) => Action::Reply {
                message: Message::Response { id, result },
                close: gate.is_closed(),
            },
            None => Action::Silent {
                close: gate.is_closed(),
            },
        }
    }
    pub(crate) fn serve_start(
        &self,
        gate: &Gate<'_>,
        params: Option<&Value>,
    ) -> Result<Value, RpcError> {
        if params.is_some_and(|value| !value.as_object().is_some_and(|object| object.is_empty())) {
            return Err(protocol(-32602, "invalid_params"));
        }
        let operator = gate
            .operator()
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        let daemon = gate
            .daemon()
            .ok_or_else(|| protocol(-32603, "internal_error"))?;
        daemon
            .already_running(&operator)
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))
    }
    pub(crate) fn list(
        &mut self,
        gate: &Gate<'_>,
        params: Option<&Value>,
    ) -> Result<Value, RpcError> {
        let invalid = || protocol(-32602, "invalid_params");
        let empty = serde_json::Map::new();
        let params = match params {
            None => &empty,
            Some(value) => value.as_object().ok_or_else(invalid)?,
        };
        if params
            .keys()
            .any(|key| !matches!(key.as_str(), "status" | "session"))
        {
            return Err(invalid());
        }
        let status = match params.get("status") {
            None => Status::Pending,
            Some(Value::String(value)) => match value.as_str() {
                "pending" => Status::Pending,
                "approved" => Status::Approved,
                "denied" => Status::Denied,
                "timed_out" => Status::Timeout,
                _ => return Err(invalid()),
            },
            _ => return Err(invalid()),
        };
        let session: Option<Name> = params
            .get("session")
            .map(|value| {
                value
                    .as_str()
                    .ok_or_else(invalid)?
                    .parse()
                    .map_err(|_| invalid())
            })
            .transpose()?;
        let operator = gate
            .operator()
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        match self
            .store
            .list_approvals(self.domain, &operator, status, session.as_ref())
        {
            Ok(rows) => Ok(
                json!({"schema":1,"status":"ok","data":{"requests":rows.iter().map(|row|row.to_value()).collect::<Vec<_>>()},"diagnostics":[]}),
            ),
            Err(Error::Unauthorized(_)) => Err(protocol(-32012, "ipc_unauthorized")),
            Err(Error::Invalid("approval_list_busy")) => Err(protocol(-32015, "ipc_busy")),
            Err(Error::Invalid("approval_kind_unsupported")) => {
                Err(protocol(-32603, "approval_kind_unsupported"))
            }
            Err(_) => Err(protocol(-32603, "internal_error")),
        }
    }
    pub(crate) fn decide(
        &mut self,
        gate: &Gate<'_>,
        params: Option<&Value>,
    ) -> Result<Value, RpcError> {
        let invalid = || protocol(-32602, "invalid_params");
        let params = params.and_then(Value::as_object).ok_or_else(invalid)?;
        if params
            .keys()
            .any(|key| !matches!(key.as_str(), "request_id" | "decision" | "reason" | "blueprint"))
        {
            return Err(invalid());
        }
        let id: ApprovalId = params
            .get("request_id")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?
            .parse()
            .map_err(|_| invalid())?;
        let decision = match params.get("decision").and_then(Value::as_str) {
            Some("approve") => OperatorDecision::Approve,
            Some("deny") => OperatorDecision::Deny,
            _ => return Err(invalid()),
        };
        let reason = params
            .get("reason")
            .map(|value| value.as_str().ok_or_else(invalid))
            .transpose()?;
        let operator = gate
            .operator()
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        if let Some(blueprint) = params.get("blueprint") {
            let blueprint = blueprint.as_str().ok_or_else(invalid)?;
            if !matches!(decision, OperatorDecision::Approve) || reason.is_some() {
                return Err(invalid());
            }
            use crate::session_store::Error as Refused;
            let chosen =
                self.store
                    .resolve_route(self.domain, id.as_str(), blueprint, &operator, self.clock);
            return match chosen {
                Ok(mut data) => {
                    data["request_id"] = json!(id.as_str());
                    Ok(json!({"schema":1,"status":"ok","data":data,"diagnostics":[]}))
                }
                Err(Refused::Rejected("not_authorized")) => {
                    Err(protocol(-32012, "ipc_unauthorized"))
                }
                Err(Refused::Rejected("approval_invalid")) => operation_error("PLG-9042", &id),
                Err(Refused::Rejected(reason)) => Ok(
                    json!({"schema":1,"status":"error","data":{"reason":reason,
                        "candidates":self.store.route_candidates(self.domain, id.as_str())},"diagnostics":[]}),
                ),
                Err(_) => operation_error("PLG-9041", &id),
            };
        }
        if matches!(decision, OperatorDecision::Approve) {
            // Only a Blueprint answers a routing request.
            if let Some(candidates) = self.store.route_candidates(self.domain, id.as_str()) {
                return Ok(json!({"schema":1,"status":"error","data":{"reason":"blueprint_required",
                    "candidates":candidates},"diagnostics":[]}));
            }
        }
        let result = self.store.decide_approval_request(
            self.domain,
            &id,
            &operator,
            &OperatorRequest {
                decision,
                clock: self.clock,
                reason,
                secrets: self.secrets,
            },
        );
        match result {
            Ok(outcome) => Ok(json!({"schema":1,"status":"ok","data":{
                "request_id":outcome.approval_id,
                "status":if outcome.status == Status::Timeout {"timed_out"} else {outcome.status.as_str()},
                "trail_seq":outcome.audit_seq},"diagnostics":[]})),
            Err(Error::Unauthorized(_)) => Err(protocol(-32012, "ipc_unauthorized")),
            Err(Error::Invalid("approval_not_found")) => operation_error("PLG-9041", &id),
            Err(Error::Invalid("approval_already_decided")) => operation_error("PLG-9042", &id),
            // Internal storage/evidence failures must not leak SQLite/path or
            // operator note text. No state success is reported.
            Err(_) => Err(protocol(-32603, "internal_error")),
        }
    }
}
