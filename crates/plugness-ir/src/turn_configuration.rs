//! Snapshot-selected Class and Check projection; no caller-selected limits,
//! approved class changes, host application, or execution authorization.
use crate::{live_merge::Outcome, no_progress::Limits, schema};
use serde_json::Value;
use std::collections::BTreeMap;

pub struct TurnConfiguration {
    project_name: String,
    project: Value,
    blueprint_name: String,
    blueprint: Value,
    check: Option<(String, Value)>,
    start: EffectiveTurn,
}
pub struct EffectiveTurn {
    class: String,
    model: String,
    effort: Option<String>,
    max_turns: u64,
    no_progress: Option<Limits>,
    approval_pending: bool,
}
impl EffectiveTurn {
    pub fn class_name(&self) -> &str {
        &self.class
    }
    pub fn model(&self) -> &str {
        &self.model
    }
    pub fn effort(&self) -> Option<&str> {
        self.effort.as_deref()
    }
    pub fn max_turns(&self) -> u64 {
        self.max_turns
    }
    pub fn no_progress(&self) -> Option<&Limits> {
        self.no_progress.as_ref()
    }
    pub fn approval_pending(&self) -> bool {
        self.approval_pending
    }
}
fn normalized(kind: &str, name: &str, value: &Value, project: &Value) -> Result<(), &'static str> {
    let result = schema::normalize_spec(kind, name, value, project)
        .map_err(|_| "invalid_turn_configuration")?;
    if result.value != *value {
        return Err("turn_configuration_not_normalized");
    }
    Ok(())
}
fn max_cap(project: &Value) -> Result<(), &'static str> {
    if let Some(cap) = project.pointer("/limits/max_turns").and_then(Value::as_u64) {
        for class in project["classes"]
            .as_object()
            .ok_or("invalid_classes")?
            .values()
        {
            if class["max_turns"].as_u64().is_none_or(|n| n > cap) {
                return Err("project_max_turns_exceeded");
            }
        }
    }
    Ok(())
}
impl TurnConfiguration {
    pub fn compile(
        project_name: &str,
        project: &Value,
        blueprint_name: &str,
        blueprint: &Value,
        check: Option<(&str, &Value)>,
    ) -> Result<Self, &'static str> {
        normalized("Project", project_name, project, project)?;
        normalized("Blueprint", blueprint_name, blueprint, project)?;
        max_cap(project)?;
        let class = blueprint["class"].as_str().ok_or("missing_class")?;
        let selected = project["classes"].get(class).ok_or("missing_class")?;
        let no_progress = match (blueprint.get("check"), check) {
            (None, None) => None,
            (Some(reference), Some((name, spec))) if reference.as_str() == Some(name) => {
                Some(Limits::from_check(name, spec).map_err(|_| "invalid_turn_check")?)
            }
            _ => return Err("turn_check_binding_mismatch"),
        };
        let start = EffectiveTurn {
            class: class.into(),
            model: selected["model"].as_str().ok_or("missing_model")?.into(),
            effort: selected
                .get("effort")
                .and_then(Value::as_str)
                .map(str::to_owned),
            max_turns: selected["max_turns"].as_u64().ok_or("missing_max_turns")?,
            no_progress,
            approval_pending: false,
        };
        Ok(Self {
            project_name: project_name.into(),
            project: project.clone(),
            blueprint_name: blueprint_name.into(),
            blueprint: blueprint.clone(),
            check: check.map(|(name, spec)| (name.into(), spec.clone())),
            start,
        })
    }
    pub fn class_name(&self) -> &str {
        self.start.class_name()
    }
    pub fn model(&self) -> &str {
        self.start.model()
    }
    pub fn effort(&self) -> Option<&str> {
        self.start.effort()
    }
    pub fn max_turns(&self) -> u64 {
        self.start.max_turns()
    }
    pub fn no_progress(&self) -> Option<&Limits> {
        self.start.no_progress()
    }
    pub fn check_name(&self) -> Option<&str> {
        self.check.as_ref().map(|(name, _)| name.as_str())
    }
    /// Exact immutable output contract selected by this Blueprint.
    pub fn output_schema(&self) -> Option<&Value> {
        self.check.as_ref().and_then(|(_,spec)|spec.get("schema")).filter(|v|!v.is_null())
    }
    pub fn effective(
        &self,
        values: &BTreeMap<String, Outcome>,
    ) -> Result<EffectiveTurn, &'static str> {
        self.effective_authorized(values, &Default::default())
    }
    /// Pure projection; authorization of these exact keys belongs to the caller.
    pub fn effective_authorized(
        &self,
        values: &BTreeMap<String, Outcome>,
        approved: &std::collections::BTreeSet<String>,
    ) -> Result<EffectiveTurn, &'static str> {
        let (project, project_pending) =
            project_values("Project", &self.project_name, &self.project, values)?;
        normalized("Project", &self.project_name, &project, &project)?;
        let (blueprint, blueprint_pending) =
            project_values("Blueprint", &self.blueprint_name, &self.blueprint, values)?;
        normalized("Blueprint", &self.blueprint_name, &blueprint, &project)?;
        // Prepared outcomes do not authenticate an approval. Preserve the
        // selected class and its model/effort until consumption is integrated.
        if blueprint["class"].as_str() != Some(self.class_name())
            && !approved.contains(&format!("Blueprint/{}:spec.class", self.blueprint_name))
        {
            return Err("unsupported_class_approval");
        }
        let class = blueprint["class"].as_str().ok_or("missing_class")?;
        let selected = &project["classes"][class];
        if class == self.class_name()
            && ((selected["model"].as_str() != Some(self.model())
                && !approved.contains(&format!(
                    "Project/{}:spec.classes.{class}.model",
                    self.project_name
                )))
                || (selected.get("effort").and_then(Value::as_str) != self.effort()
                    && !approved.contains(&format!(
                        "Project/{}:spec.classes.{class}.effort",
                        self.project_name
                    ))))
        {
            return Err("unsupported_class_approval");
        }
        max_cap(&project)?;
        let max_turns = self
            .max_turns()
            .min(selected["max_turns"].as_u64().ok_or("missing_max_turns")?);
        let (no_progress, check_pending) = match &self.check {
            None => (None, false),
            Some((name, spec)) => {
                let (value, pending) = project_values("Check", name, spec, values)?;
                let live =
                    Limits::from_check(name, &value).map_err(|_| "invalid_effective_check")?;
                let start = self.no_progress().ok_or("missing_check_limits")?;
                (Some(start.tighten(live)), pending)
            }
        };
        Ok(EffectiveTurn {
            class: class.into(),
            model: selected["model"].as_str().ok_or("missing_model")?.into(),
            effort: selected
                .get("effort")
                .and_then(Value::as_str)
                .map(str::to_owned),
            max_turns,
            no_progress,
            approval_pending: project_pending || blueprint_pending || check_pending,
        })
    }
}
fn project_values(
    kind: &str,
    name: &str,
    start: &Value,
    outcomes: &BTreeMap<String, Outcome>,
) -> Result<(Value, bool), &'static str> {
    let prefix = format!("{kind}/{name}:");
    let mut values = BTreeMap::new();
    let mut pending = false;
    for (key, outcome) in outcomes {
        if let Some(path) = key.strip_prefix(&prefix) {
            values.insert(path.to_owned(), outcome.value.clone());
            pending |= outcome.approval_pending;
        }
    }
    let value = schema::resource_schema(kind)
        .ok_or("invalid_turn_resource")?
        .apply_live_values(start, &values)
        .map_err(|_| "invalid_turn_live_values")?;
    Ok((value, pending))
}
