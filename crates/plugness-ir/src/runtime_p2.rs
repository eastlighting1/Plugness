//! Observed effective P2 state and deterministic differences, not an applied
//! host receipt. Explicit strategies are declarations, never capability proof.
use crate::{
    canonical::MAX_SAFE_INTEGER,
    live_binding::Catalog,
    live_control::{self, Controls, EffectiveControls},
    live_merge::{self, Outcome},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidRevision,
    InvalidValues(&'static str),
    UnsupportedExpansion,
    InvalidControls,
    CatalogMismatch,
    RevisionRegression,
    RevisionConflict,
    Unsupported,
    InvalidStrategy,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Core,
    Host,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    RuntimeChange,
    Resume,
    NewThread,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strategy {
    pub target: Target,
    pub method: Method,
}
pub struct Change {
    key: String,
    before: Value,
    after: Value,
    strategy: Strategy,
}
impl Change {
    pub fn key(&self) -> &str {
        &self.key
    }
    pub fn before(&self) -> &Value {
        &self.before
    }
    pub fn after(&self) -> &Value {
        &self.after
    }
    pub fn strategy(&self) -> Strategy {
        self.strategy
    }
}
/// Deliberately named Observed: construction and caller retention do not prove
/// that a driver acknowledged or actually applied any prior configuration.
pub struct ObservedP2 {
    identity: String,
    revision: u64,
    values: BTreeMap<String, Value>,
    outcomes: BTreeMap<String, Outcome>,
    controls: EffectiveControls,
    pending: bool,
    approved: std::collections::BTreeSet<String>,
}
impl ObservedP2 {
    pub fn capture(
        catalog: &Catalog,
        revision: u64,
        outcomes: &BTreeMap<String, Outcome>,
        controls: &EffectiveControls,
    ) -> Result<Self, Error> {
        Self::capture_authorized(catalog, revision, outcomes, controls, &Default::default())
    }
    /// Pure projection only: the effectful caller must verify consumed approval proofs.
    pub fn capture_authorized(
        catalog: &Catalog,
        revision: u64,
        outcomes: &BTreeMap<String, Outcome>,
        controls: &EffectiveControls,
        approved: &std::collections::BTreeSet<String>,
    ) -> Result<Self, Error> {
        if revision > MAX_SAFE_INTEGER as u64 {
            return Err(Error::InvalidRevision);
        }
        let raw = outcomes
            .iter()
            .map(|(key, outcome)| (key.clone(), outcome.value.clone()))
            .collect::<BTreeMap<_, _>>();
        let bindings = catalog.bind(&raw).map_err(Error::InvalidValues)?;
        for binding in bindings {
            let kind = binding.merge_kind().map_err(Error::InvalidValues)?;
            let merged =
                live_merge::effective(&kind, &binding.start, None, Some(&binding.proposed))
                    .map_err(|_| Error::InvalidValues("effective_merge_failed"))?;
            if merged.value != binding.proposed
                && !(binding.grade == "approval" && approved.contains(&binding.key))
            {
                return Err(Error::UnsupportedExpansion);
            }
        }
        if controls.steer.len() > live_control::MAX_DIRECTIVES
            || controls.steer.iter().any(|d| {
                d.id.len() > 22 || d.text.len() > live_control::STEER_MAX_BYTES || d.rev > revision
            })
        {
            return Err(Error::InvalidControls);
        }
        let mut steer = controls.steer.clone();
        steer.sort_by(|a, b| a.id.as_bytes().cmp(b.id.as_bytes()));
        let directives = steer
            .iter()
            .map(|d| json!({"id":d.id,"text":d.text,"rev":d.rev}))
            .collect::<Vec<_>>();
        let directive_value = json!(directives);
        Controls::decode(&BTreeMap::from([
            ("control.steer".into(), directive_value.clone()),
            ("control.pause".into(), json!(controls.pause)),
        ]))
        .map_err(|_| Error::InvalidControls)?;
        let mut values = catalog
            .runtime_p2_values(&raw)
            .map_err(Error::InvalidValues)?;
        values.insert("control.pause".into(), json!(controls.pause));
        values.insert("control.steer".into(), directive_value);
        let mut controls = controls.clone();
        controls.steer = steer;
        Ok(Self {
            identity: catalog.runtime_identity().map_err(Error::InvalidValues)?,
            revision,
            values,
            outcomes: outcomes.clone(),
            approved: approved.clone(),
            pending: controls.class_pending || outcomes.values().any(|o| o.approval_pending),
            controls,
        })
    }
    pub fn approved_keys(&self) -> &std::collections::BTreeSet<String> {
        &self.approved
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn values(&self) -> &BTreeMap<String, Value> {
        &self.values
    }
    pub fn approval_pending(&self) -> bool {
        self.pending
    }
    pub fn outcomes(&self) -> &BTreeMap<String, Outcome> {
        &self.outcomes
    }
    pub fn controls(&self) -> &EffectiveControls {
        &self.controls
    }
    pub fn matches_catalog(&self, catalog: &Catalog) -> Result<bool, Error> {
        Ok(self.identity == catalog.runtime_identity().map_err(Error::InvalidValues)?)
    }
}
pub fn validate_pair(previous: &ObservedP2, current: &ObservedP2) -> Result<(), Error> {
    if previous.identity != current.identity {
        return Err(Error::CatalogMismatch);
    }
    if current.revision < previous.revision {
        return Err(Error::RevisionRegression);
    }
    if current.revision == previous.revision && current.values != previous.values {
        return Err(Error::RevisionConflict);
    }
    if current.values.keys().ne(previous.values.keys()) {
        return Err(Error::CatalogMismatch);
    }
    Ok(())
}
pub fn diff(
    previous: &ObservedP2,
    current: &ObservedP2,
    strategies: &BTreeMap<String, Strategy>,
) -> Result<Vec<Change>, Error> {
    diff_selected(previous, current, strategies, |_| true)
}
pub(crate) fn diff_selected(
    previous: &ObservedP2,
    current: &ObservedP2,
    strategies: &BTreeMap<String, Strategy>,
    selected: impl Fn(&str) -> bool,
) -> Result<Vec<Change>, Error> {
    validate_pair(previous, current)?;
    let mut changes = Vec::new();
    for (key, after) in &current.values {
        if !selected(key) {
            continue;
        }
        let before = &previous.values[key];
        if before == after {
            continue;
        }
        let strategy = *strategies.get(key).ok_or(Error::Unsupported)?;
        let core = key == "control.pause"
            || key == "control.steer"
            || key.starts_with("Budget/")
            || (key.starts_with("Project/") && key.ends_with(".max_turns"));
        if (core
            && strategy
                != Strategy {
                    target: Target::Core,
                    method: Method::RuntimeChange,
                })
            || (!core && strategy.target != Target::Host)
        {
            return Err(Error::InvalidStrategy);
        }
        changes.push(Change {
            key: key.clone(),
            before: before.clone(),
            after: after.clone(),
            strategy,
        });
    }
    Ok(changes)
}
