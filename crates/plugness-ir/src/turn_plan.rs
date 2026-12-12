//! Pure composition of validated turn settings, progress gates, P2 differences
//! and input rendering. A plan is not proof of host application or permission.
use crate::{
    budget::{Balance, FourScopes},
    budget_configuration::OnExhausted,
    decision_configuration::Config,
    no_progress::Tracker,
    runtime_p2::{self, Change, ObservedP2, Strategy},
    turn_gates, turn_input,
};
use std::collections::BTreeMap;

/// Recorded costs supplied by the storage layer, in integer micro-USD.
#[derive(Clone, Copy)]
pub struct Costs {
    pub session: u64,
    pub task: u64,
    pub domain: u64,
    pub day: u64,
}
pub struct Inputs<'a> {
    pub snapshot: &'a Config,
    /// Caller must establish that this view was actually applied and audited.
    pub last_applied: &'a ObservedP2,
    pub current: &'a ObservedP2,
    pub strategies: &'a BTreeMap<String, Strategy>,
    pub user_input: &'a str,
    pub turns_started: u64,
    pub costs: Option<Costs>,
    pub no_progress: Option<&'a Tracker>,
}
#[derive(Debug)]
pub enum Error {
    P2(runtime_p2::Error),
    Configuration(&'static str),
    Gates(turn_gates::Error),
    Input(turn_input::Error),
    SnapshotMismatch,
    MissingUsage,
    MissingProgress,
}
pub struct TurnPlan {
    revision: u64,
    apply: Vec<Change>,
    rendered: Option<turn_input::Rendered>,
    gates: turn_gates::Evaluation,
    approval_pending: bool,
}
impl TurnPlan {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn apply(&self) -> &[Change] {
        &self.apply
    }
    pub fn directives(&self) -> &str {
        self.rendered.as_ref().map_or("", |r| r.directives())
    }
    pub fn input(&self) -> &str {
        self.rendered.as_ref().map_or("", |r| r.input())
    }
    pub fn gates(&self) -> &[turn_gates::GateResult] {
        &self.gates.gates
    }
    pub fn proceed(&self) -> bool {
        self.gates.proceed()
    }
    pub fn reason(&self) -> &'static str {
        self.gates.reason()
    }
    pub fn transition(&self) -> Option<&turn_gates::Transition> {
        self.gates.transition.as_ref()
    }
    pub fn approval_pending(&self) -> bool {
        self.approval_pending
    }
}
pub fn plan_turn(input: &Inputs<'_>) -> Result<TurnPlan, Error> {
    runtime_p2::validate_pair(input.last_applied, input.current).map_err(Error::P2)?;
    if !input
        .current
        .matches_catalog(input.snapshot.catalog())
        .map_err(Error::P2)?
    {
        return Err(Error::SnapshotMismatch);
    }
    let effective = input
        .snapshot
        .turn()
        .effective_authorized(input.current.outcomes(), input.current.approved_keys())
        .map_err(Error::Configuration)?;
    let start = input.snapshot.turn();
    let mut gates = turn_gates::Inputs {
        controls: input.current.controls(),
        turns_started: input.turns_started,
        start_max_turns: start.max_turns(),
        live_max_turns: Some(effective.max_turns()),
        budget: None,
        budget_exhaustion: OnExhausted::Waiting,
        no_progress: None,
    };
    // Early control/max gates do not require evidence for later gates.
    let mut evaluation = turn_gates::evaluate(&gates).map_err(Error::Gates)?;
    let mut balances = None;
    let mut budget_pending = false;
    if evaluation.proceed() {
        if let Some(budget) = input.snapshot.budget() {
            let limits = budget
                .effective_limits_authorized(
                    input.current.outcomes(),
                    input.snapshot.project_budget_limits(),
                    input.current.approved_keys(),
                )
                .map_err(Error::Configuration)?;
            let used = input.costs.ok_or(Error::MissingUsage)?;
            budget_pending = limits.approval_pending;
            balances = Some(FourScopes {
                session: Balance {
                    limit: limits.limits.session,
                    used: used.session,
                },
                task: Balance {
                    limit: limits.limits.task,
                    used: used.task,
                },
                domain: Balance {
                    limit: limits.limits.domain,
                    used: used.domain,
                },
                day: Balance {
                    limit: limits.limits.day,
                    used: used.day,
                },
            });
            gates.budget_exhaustion = budget.on_exhausted();
        }
        gates.budget = balances.as_ref();
        evaluation = turn_gates::evaluate(&gates).map_err(Error::Gates)?;
        if evaluation.proceed() {
            if let Some(limits) = effective.no_progress() {
                gates.no_progress =
                    Some((input.no_progress.ok_or(Error::MissingProgress)?, limits));
            }
            evaluation = turn_gates::evaluate(&gates).map_err(Error::Gates)?;
        }
    }
    let (apply, rendered) = if evaluation.proceed() {
        let class_prefix = format!(
            "Project/{}:spec.classes.{}.",
            input.snapshot.project_name(),
            start.class_name()
        );
        let blueprint_prefix = format!("Blueprint/{}:", input.snapshot.blueprint_name());
        let budget_prefix = input
            .snapshot
            .budget()
            .map(|b| format!("Budget/{}:", b.name()));
        (
            runtime_p2::diff_selected(input.last_applied, input.current, input.strategies, |key| {
                key == "control.pause"
                    || key == "control.steer"
                    || key.starts_with(&class_prefix)
                    || key.starts_with(&blueprint_prefix)
                    || budget_prefix
                        .as_ref()
                        .is_some_and(|prefix| key.starts_with(prefix))
            })
            .map_err(Error::P2)?,
            Some(
                turn_input::from_controls(
                    input.user_input,
                    input.current.revision(),
                    input.current.controls(),
                )
                .map_err(Error::Input)?,
            ),
        )
    } else {
        (Vec::new(), None)
    };
    Ok(TurnPlan {
        revision: input.current.revision(),
        apply,
        rendered,
        gates: evaluation,
        approval_pending: effective.approval_pending()
            || budget_pending
            || input.current.approval_pending(),
    })
}
