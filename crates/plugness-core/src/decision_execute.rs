//! Live evaluation and durable recording precede the one-shot execution callback.
//! No constructor accepts a caller-manufactured RecordedDecision as permission.
use crate::{
    decision_entry::Recorded,
    decision_record::{Context, RecordedDecision},
    decision_runtime::{Call, RecordedOutcome},
    pinned_decision::{Admitted, HostEnvironment},
    sqlite_store::Store,
    trail_store::PayloadStorage,
};
use plugness_ir::{decision::Level, trail_mask::Secret};
pub enum Execution<T> {
    RecordedOnly(Recorded),
    Executed {
        record: RecordedDecision,
        value: Result<T, ExecutionFault>,
    },
}
#[derive(Debug, PartialEq, Eq)]
pub enum ExecutionFault {
    CallbackPanic,
}
/// Caller authenticates the host observation and supplies the exact immutable
/// request consumed by its execution adapter. Ask is never implicitly approved;
/// extensions, recovery and failed Trail writes never call `execute`.
#[allow(clippy::too_many_arguments)]
pub fn execute<T>(
    admitted: &Admitted,
    store: &mut Store,
    environment: &HostEnvironment<'_>,
    call: &Call<'_>,
    secrets: &[Secret],
    mode: PayloadStorage,
    execute: impl FnOnce(&Context) -> T,
) -> Result<Execution<T>, &'static str> {
    let recorded = admitted.record(store, environment, call, secrets, mode)?;
    Ok(dispatch(recorded, call.context, execute))
}
fn dispatch<T>(
    recorded: Recorded,
    context: &Context,
    execute: impl FnOnce(&Context) -> T,
) -> Execution<T> {
    match recorded {
        Recorded::Decision(RecordedOutcome::Final(record))
            if record.decision.decision == Level::Allow
                && record.seq.is_some()
                && record.diagnostic.is_none() =>
        {
            let value = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| execute(context)))
                .map_err(|_| ExecutionFault::CallbackPanic);
            Execution::Executed { record, value }
        }
        other => Execution::RecordedOnly(other),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn context() -> Context {
        Context {
            domain: "default".parse().unwrap(),
            session: "session".into(),
            task: None,
            attempt: None,
            role: "main".into(),
            host: "claude".into(),
            phase: "pre_tool".into(),
            tool: "Read".into(),
            tool_input: json!({"file":"exact"}),
            snapshot_id: "a".repeat(64).parse().unwrap(),
            extension_results: json!([]),
        }
    }
    fn record(level: Level, seq: Option<u64>, diagnostic: Option<&'static str>) -> Recorded {
        Recorded::Decision(RecordedOutcome::Final(RecordedDecision {
            decision: plugness_ir::decision::Decision {
                decision: level,
                reason: "fixture".into(),
                rule_id: None,
                live_revision: 0,
                stages: vec![],
                time: 0,
            },
            seq,
            diagnostic,
        }))
    }
    #[test]
    fn only_committed_allow_can_execute() {
        for outcome in [
            record(Level::Deny, Some(1), None),
            record(Level::Ask, Some(1), None),
            record(Level::Allow, None, None),
            record(Level::Allow, Some(1), Some("PLG-9005")),
            Recorded::RecoveryRequired,
        ] {
            let mut called = false;
            assert!(matches!(
                dispatch(outcome, &context(), |_| called = true),
                Execution::RecordedOnly(_)
            ));
            assert!(!called);
        }
        let mut calls = 0;
        let result = dispatch(record(Level::Allow, Some(1), None), &context(), |c| {
            calls += 1;
            c.tool_input.clone()
        });
        assert!(matches!(result,Execution::Executed{value:Ok(v),..} if v==json!({"file":"exact"})));
        assert_eq!(calls, 1);
    }
    #[test]
    fn callback_panic_does_not_grant_a_retry() {
        let result: Execution<()> =
            dispatch(record(Level::Allow, Some(1), None), &context(), |_| {
                panic!("fixture")
            });
        assert!(matches!(
            result,
            Execution::Executed {
                value: Err(ExecutionFault::CallbackPanic),
                ..
            }
        ));
    }
}
