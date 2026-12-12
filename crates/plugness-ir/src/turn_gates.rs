//! Ordered pure progress checks (RT-TRN-03). Not a full TurnPlan or permission
//! to dispatch: configuration application, Shield and persistence are external.
use crate::{
    budget,
    budget_configuration::OnExhausted,
    canonical::MAX_SAFE_INTEGER,
    live_control::EffectiveControls,
    no_progress::{Limits, Tracker},
};

pub struct Inputs<'a> {
    pub controls: &'a EffectiveControls,
    pub turns_started: u64,
    pub start_max_turns: u64,
    pub live_max_turns: Option<u64>,
    pub budget: Option<&'a budget::FourScopes>,
    pub budget_exhaustion: OnExhausted,
    pub no_progress: Option<(&'a Tracker, &'a Limits)>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Stop,
    Pause,
    MaxTurns,
    Budget,
    NoProgress,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Cancelling,
    Waiting,
    Failed,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateResult {
    pub gate: Gate,
    pub passed: bool,
    pub reason: &'static str,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    pub target: Target,
    pub reason: &'static str,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    /// Only gates reached before the first failure are evaluated.
    pub gates: Vec<GateResult>,
    pub transition: Option<Transition>,
    pub budget: Option<budget::Check>,
}
impl Evaluation {
    pub fn proceed(&self) -> bool {
        self.transition.is_none()
    }
    pub fn reason(&self) -> &'static str {
        self.transition.as_ref().map_or("ok", |t| t.reason)
    }
    fn record(&mut self, gate: Gate, failed: bool, reason: &'static str, target: Target) -> bool {
        self.gates.push(GateResult {
            gate,
            passed: !failed,
            reason: if failed { reason } else { "ok" },
        });
        if failed {
            self.transition = Some(Transition { target, reason });
        }
        failed
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidTurns,
    Budget(budget::Error),
}

pub fn evaluate(input: &Inputs<'_>) -> Result<Evaluation, Error> {
    let mut result = Evaluation {
        gates: Vec::new(),
        transition: None,
        budget: None,
    };
    if result.record(
        Gate::Stop,
        input.controls.stop,
        "stopped",
        Target::Cancelling,
    ) || result.record(Gate::Pause, input.controls.pause, "paused", Target::Waiting)
    {
        return Ok(result);
    }
    if input.turns_started > MAX_SAFE_INTEGER as u64
        || !(1..=10_000).contains(&input.start_max_turns)
        || input
            .live_max_turns
            .is_some_and(|n| !(1..=10_000).contains(&n))
    {
        return Err(Error::InvalidTurns);
    }
    let maximum = input
        .live_max_turns
        .map_or(input.start_max_turns, |n| n.min(input.start_max_turns));
    if result.record(
        Gate::MaxTurns,
        input.turns_started >= maximum,
        "max_turns",
        Target::Failed,
    ) {
        return Ok(result);
    }
    result.budget = input
        .budget
        .map(budget::check)
        .transpose()
        .map_err(Error::Budget)?;
    let exhausted = result.budget.as_ref().is_some_and(|b| !b.proceed);
    let target = match input.budget_exhaustion {
        OnExhausted::Waiting => Target::Waiting,
        OnExhausted::Failed => Target::Failed,
    };
    if result.record(Gate::Budget, exhausted, "budget_exhausted", target) {
        return Ok(result);
    }
    let stalled = input
        .no_progress
        .is_some_and(|(tracker, limits)| tracker.check(limits).exhausted());
    result.record(Gate::NoProgress, stalled, "no_progress", Target::Failed);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn first_failed_gate_wins_without_evaluating_later_inputs() {
        let mut controls = EffectiveControls {
            stop: true,
            pause: true,
            steer: vec![],
            class_pending: false,
        };
        let limits = Limits::compile(&json!({"same_call":2,"idle_turns":1})).unwrap();
        let mut tracker = Tracker::new("a".repeat(64).parse().unwrap());
        tracker
            .complete_turn("a".repeat(64).parse().unwrap())
            .unwrap();
        let costs = budget::FourScopes {
            session: budget::Balance {
                limit: Some(0),
                used: 0,
            },
            ..Default::default()
        };
        for (stop, pause, turns, budget_enabled, reason, length) in [
            (true, true, 10, true, "stopped", 1),
            (false, true, 10, true, "paused", 2),
            (false, false, 10, true, "max_turns", 3),
            (false, false, 0, true, "budget_exhausted", 4),
            (false, false, 0, false, "no_progress", 5),
        ] {
            controls.stop = stop;
            controls.pause = pause;
            let result = evaluate(&Inputs {
                controls: &controls,
                turns_started: turns,
                start_max_turns: 10,
                live_max_turns: None,
                budget: budget_enabled.then_some(&costs),
                budget_exhaustion: OnExhausted::Waiting,
                no_progress: Some((&tracker, &limits)),
            })
            .unwrap();
            assert!(!result.proceed());
            assert_eq!(result.reason(), reason);
            assert_eq!(result.gates.len(), length);
        }
    }
    #[test]
    fn live_maximum_is_tightened_and_absent_optional_checks_pass() {
        let controls = EffectiveControls {
            stop: false,
            pause: false,
            steer: vec![],
            class_pending: false,
        };
        let mut input = Inputs {
            controls: &controls,
            turns_started: 3,
            start_max_turns: 5,
            live_max_turns: Some(10),
            budget: None,
            budget_exhaustion: OnExhausted::Waiting,
            no_progress: None,
        };
        assert!(evaluate(&input).unwrap().proceed());
        input.live_max_turns = Some(3);
        assert_eq!(evaluate(&input).unwrap().reason(), "max_turns");
        input.live_max_turns = Some(0);
        assert_eq!(evaluate(&input), Err(Error::InvalidTurns));
        input.live_max_turns = None;
        let costs = budget::FourScopes {
            session: budget::Balance {
                limit: Some(1),
                used: u64::MAX,
            },
            ..Default::default()
        };
        input.budget = Some(&costs);
        assert!(matches!(evaluate(&input), Err(Error::Budget(_))));
        input.turns_started = 5;
        assert_eq!(evaluate(&input).unwrap().reason(), "max_turns");
        input.turns_started = 0;
        let stopped = EffectiveControls {
            stop: true,
            ..controls.clone()
        };
        input.controls = &stopped;
        input.start_max_turns = 0;
        assert_eq!(
            evaluate(&input).unwrap().transition.unwrap().target,
            Target::Cancelling
        );
        input.controls = &controls;
        input.start_max_turns = 5;
        let zero = budget::FourScopes {
            session: budget::Balance {
                limit: Some(0),
                used: 0,
            },
            ..Default::default()
        };
        input.budget = Some(&zero);
        input.budget_exhaustion = OnExhausted::Failed;
        assert_eq!(
            evaluate(&input).unwrap().transition.unwrap().target,
            Target::Failed
        );
    }
}
