//! Bound approval evaluation and commit. This does not send host responses.
use crate::{
    codex_approval_evidence,
    decision_entry::Recorded,
    decision_runtime::Call,
    pinned_decision::{Admitted, HostEnvironment},
    sqlite_store::Store,
    trail_store::PayloadStorage,
};
use plugness_ir::{codex_approval::Parsed, trail_mask::Secret};

/// Authenticated driver scope, selected before reading the callback. The
/// caller must not derive expected identities/tool mapping from that callback.
pub struct Scope<'a> {
    pub admitted: &'a Admitted,
    pub thread: &'a str,
    pub turn: &'a str,
    pub tool: &'a str,
}
impl Scope<'_> {
    /// Always evaluates through the pinned admission and writes the final
    /// decision before returning it. Public forged RecordedDecision values are
    /// never accepted as input. Transport consumption belongs to its owner.
    pub fn record(
        &self,
        request: &Parsed,
        store: &mut Store,
        environment: &HostEnvironment<'_>,
        call: &Call<'_>,
        secrets: &[Secret],
        mode: PayloadStorage,
    ) -> Result<Recorded, &'static str> {
        if request.thread_id() != self.thread || request.turn_id() != self.turn {
            return Err("approval_scope_mismatch");
        }
        if call.context.host != "codex"
            || call.context.phase != "approval_request"
            || call.context.tool != self.tool
            || call.context.tool_input != request.decision_input()
        {
            return Err("approval_input_mismatch");
        }
        if codex_approval_evidence::assess(
            self.admitted.manifest(),
            request,
            self.tool,
            environment.cwd,
        )
        .is_err()
        {
            return self
                .admitted
                .record_rejection(store, environment, call, secrets, mode);
        }
        self.admitted
            .record(store, environment, call, secrets, mode)
    }
}
