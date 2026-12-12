//! Session event bridge over the single-owner approval transport. This exposes
//! no raw send or turn-start escape hatch around the existing runtime gates.
use crate::{
    codex_approval_transport::{Owner, Status},
    codex_process::Poll,
    decision_record::Context,
    decision_runtime::Call,
    pinned_decision::HostEnvironment,
    session_driver::HostEvent,
    sqlite_store::Store,
};
use plugness_ir::{codex_wire::Message, decision::ExtensionRound, trail_mask::Secret};
use serde_json::{Value, json};
use std::time::Duration;
pub enum Event {
    Host(HostEvent),
    Approval(Status),
    Progress,
}
pub struct Session<'a> {
    owner: Owner<'a>,
    context: Context,
    output: Option<Value>,
}
impl<'a> Session<'a> {
    pub fn new(owner: Owner<'a>, context: Context) -> Result<Self, &'static str> {
        if context.host != "codex"
            || context.session.is_empty()
            || !owner.matches_event_context(&context)
        {
            return Err("session_identity_mismatch");
        }
        Ok(Self {
            owner,
            context,
            output: None,
        })
    }
    pub fn close(&mut self, store: &mut Store) -> Result<(), &'static str> {
        self.owner
            .close_with_store(store)
            .map_err(|_| "host_close_failed")
    }
    #[allow(clippy::too_many_arguments)]
    pub fn poll(
        &mut self,
        store: &mut Store,
        environment: &HostEnvironment<'_>,
        runtime: crate::fence_host_inputs::Runtime,
        clock: i64,
        revision: u64,
        timeout: Duration,
        secrets: &[Secret],
    ) -> Result<Event, &'static str> {
        let result = self.poll_inner(
            store,
            environment,
            runtime,
            clock,
            revision,
            timeout,
            secrets,
        );
        if result.is_err() {
            let _ = self.owner.close_with_store(store);
        }
        result
    }
    #[allow(clippy::too_many_arguments)]
    fn poll_inner(
        &mut self,
        store: &mut Store,
        environment: &HostEnvironment<'_>,
        runtime: crate::fence_host_inputs::Runtime,
        clock: i64,
        revision: u64,
        timeout: Duration,
        secrets: &[Secret],
    ) -> Result<Event, &'static str> {
        let message = match self
            .owner
            .poll(store, timeout)
            .map_err(|_| "host_poll_failed")?
        {
            Poll::Idle => return Ok(Event::Host(HostEvent::Idle)),
            Poll::Closed => return Ok(Event::Host(HostEvent::Exited)),
            Poll::Message(message) => message,
        };
        match message.as_ref() {
            Message::Request { id, .. } => {
                let parsed = plugness_ir::codex_approval::Parsed::parse(&message)
                    .map_err(|_| "approval_envelope")?;
                self.context.phase = "approval_request".into();
                self.context.tool_input = parsed.decision_input();
                let call = Call {
                    context: &self.context,
                    target: None,
                    chain: &[],
                    runtime,
                    extensions: &[],
                    round: ExtensionRound::First,
                    clock,
                };
                let mode = self.owner.decision_payload_storage()?;
                self.owner
                    .decide(
                        id,
                        store,
                        environment,
                        &call,
                        secrets,
                        mode,
                    )
                    .map(Event::Approval)
                    .map_err(|_| "approval_failed")
            }
            Message::Notification { method, params, .. } => {
                let value = params.as_ref().unwrap_or(&Value::Null);
                let (payload, mode) = crate::trail_store::host_payload(json!({"method":method}), "params", value, self.owner.decision_payload_storage()?)?;
                store
                    .append_event_with_secrets(
                        &self.context.domain,
                        plugness_ir::trail_record::Event {
                            kind: "host_event".into(),
                            time: clock,
                            session: Some(self.context.session.clone()),
                            task: self.context.task.clone(),
                            attempt: self.context.attempt.clone(),
                            actor: "host".into(),
                            live_revision: revision,
                            payload,
                        },
                        secrets,
                        mode,
                    )
                    .map_err(|_| "host_event_audit_failed")?;
                match method.as_str() {
                    "thread/compacted" => Ok(Event::Host(HostEvent::Compacted)),
                    "item/completed" if value["item"]["type"] == "agentMessage" => {
                        let text = value["item"]["text"]
                            .as_str()
                            .ok_or("invalid_final_output")?;
                        if text.len() > 1024 * 1024 {
                            return Err("final_output_limit");
                        }
                        self.output = Some(
                            plugness_ir::document::parse_unique_json(text.as_bytes())
                                .unwrap_or_else(|_| json!({"text":text})),
                        );
                        Ok(Event::Progress)
                    }
                    "turn/completed" => {
                        if value["turn"]["status"] != "completed" {
                            return Err("turn_not_completed");
                        }
                        let output = self.output.take().ok_or("missing_final_output")?;
                        Ok(Event::Host(HostEvent::Submitted {
                            summary: output.to_string(),
                            output,
                        }))
                    }
                    "error" => Err("host_reported_error"),
                    _ => Ok(Event::Progress),
                }
            }
            _ => Ok(Event::Progress),
        }
    }
}
