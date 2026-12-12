//! Live-reading decision boundary. Session/snapshot and host evidence still
//! require authentication by the launcher/driver; this module executes no tool.
use crate::{
    decision_runtime::{self, Call, Live, Session},
    live_preparation,
    sqlite_store::Store,
    trail_store::PayloadStorage,
};
use plugness_ir::{
    decision::{Decision, Level, Outcome},
    live_decision_inputs,
    trail_mask::Secret,
};
use plugness_types::Name;
use serde_json::Value;

pub struct Context<'a> {
    pub session_id: &'a Name,
    pub blueprint_name: &'a str,
    pub live: live_preparation::Context<'a>,
    pub shields: &'a [Value],
    /// Caller-measured Shield result, not a value read from configuration.
    pub shield_flag: bool,
}
pub enum Evaluation {
    Decision(Outcome),
    /// No decision or permission is returned; recovery must run before retry.
    RecoveryRequired,
}
pub enum Recorded {
    Decision(decision_runtime::RecordedOutcome),
    RecoveryRequired,
}
fn denied(reason: &str, revision: u64, clock: i64) -> Evaluation {
    Evaluation::Decision(Outcome::Final(Decision {
        decision: Level::Deny,
        reason: reason.into(),
        rule_id: None,
        live_revision: revision,
        stages: vec![],
        time: clock,
    }))
}
pub fn evaluate(session: &Session<'_>, context: &Context<'_>, call: &Call<'_>) -> Evaluation {
    if call.context.session != context.session_id.as_str() {
        return denied("malformed_request", 0, call.clock);
    }
    let prepared = match live_preparation::read(
        session.roots.project,
        session.domain,
        context.session_id,
        &context.live,
    ) {
        Ok(prepared) => prepared,
        Err(live_preparation::ReadError::ReadFailed) => {
            return denied("live_read_failed", 0, call.clock);
        }
        Err(live_preparation::ReadError::Corrupt(_)) => {
            return denied("live_corrupt", 0, call.clock);
        }
        Err(live_preparation::ReadError::RecoveryRequired) => return Evaluation::RecoveryRequired,
    };
    let resolved = match live_decision_inputs::resolve(&live_decision_inputs::Context {
        blueprint_name: context.blueprint_name,
        blueprint: context.live.blueprint,
        shields: context.shields,
        effective: &prepared.values,
    }) {
        Ok(resolved) => resolved,
        Err(_) => return denied("live_corrupt", prepared.revision, call.clock),
    };
    let live = Live {
        revision: prepared.revision,
        stop: prepared.controls.stop,
        shield_flag: context.shield_flag,
        web: Some(resolved.web),
        on_flag: resolved.on_flag,
        policy: Some(&prepared.policy),
        delegation: Some(&resolved.delegation),
    };
    let egress_available=context.live.blueprint["egress"].is_null()
        || crate::session_network::available(session.roots.project,context.session_id);
    Evaluation::Decision(decision_runtime::evaluate_with_egress(session, &live, call,egress_available))
}
pub fn record(
    store: &mut Store,
    session: &Session<'_>,
    context: &Context<'_>,
    call: &Call<'_>,
    secrets: &[Secret],
    mode: PayloadStorage,
) -> Recorded {
    match evaluate(session, context, call) {
        Evaluation::Decision(outcome) => {
            Recorded::Decision(decision_runtime::record_outcome_captured(
                store,
                session,
                call,
                outcome,
                secrets,
                mode,
                Some(context.session_id.as_str()),
                Some(decision_runtime::replay_context(
                    session,
                    call,
                    context.shield_flag,
                )),
            ))
        }
        Evaluation::RecoveryRequired => Recorded::RecoveryRequired,
    }
}
