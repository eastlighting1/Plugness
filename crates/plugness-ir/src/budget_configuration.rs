//! Pinned, normalized configuration only. Live caps and usage enforcement are external.
use crate::{
    budget::{self, ModelPrice, Prices},
    live_merge, schema,
};
use plugness_types::{Duration, UsdAmount};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    pub session: Option<u64>,
    pub task: Option<u64>,
    pub domain: Option<u64>,
    pub day: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn exact_prices_defaults_and_overflow() {
        let raw = json!({"limits":{"session_usd":"1.000001"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"0.000001","output_per_mtok":"2"}}}});
        assert!(BudgetConfig::compile("b", &raw).is_err());
        let normalized = schema::normalize_spec("Budget", "b", &raw, &Value::Null)
            .unwrap()
            .value;
        let budget = BudgetConfig::compile("b", &normalized).unwrap();
        assert_eq!(budget.limits().session, Some(1_000_001));
        assert_eq!(
            budget.pricing()["m"].prices,
            Prices {
                input: 1,
                output: 2_000_000,
                cache_read: 1,
                cache_write: 1
            }
        );
        let mut oversized = normalized;
        oversized["limits"]["session_usd"] = json!("18446744073710");
        let oversized = schema::normalize_spec("Budget", "b", &oversized, &Value::Null)
            .unwrap()
            .value;
        assert!(matches!(
            BudgetConfig::compile("b", &oversized),
            Err("budget_overflow")
        ));
    }
    #[test]
    fn effective_limits_are_only_tightened_with_exact_resource_binding() {
        let raw = json!({"limits":{"session_usd":"2","task_usd":"4"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"2"}}}});
        let spec = schema::normalize_spec("Budget", "b", &raw, &Value::Null)
            .unwrap()
            .value;
        let budget = BudgetConfig::compile("b", &spec).unwrap();
        let outcome = |value, pending| live_merge::Outcome {
            value,
            approval_pending: pending,
        };
        let caps = Limits {
            session: Some(2_000_000),
            ..Limits::default()
        };
        let mut values = BTreeMap::from([
            (
                "Budget/b:spec.limits.session_usd".into(),
                outcome(json!("1"), false),
            ),
            (
                "Budget/other:spec.limits.session_usd".into(),
                outcome(json!("100"), true),
            ),
        ]);
        let result = budget.effective_limits(&values, caps).unwrap();
        assert_eq!(result.limits.session, Some(1_000_000));
        assert!(!result.approval_pending);
        values.insert(
            "Budget/b:spec.limits.session_usd".into(),
            outcome(json!("2"), true),
        );
        assert!(
            budget
                .effective_limits(&values, caps)
                .unwrap()
                .approval_pending
        );
        values.insert(
            "Budget/b:spec.limits.session_usd".into(),
            outcome(json!("3"), true),
        );
        assert!(budget.effective_limits(&values, Limits::default()).is_err());
        values.clear();
        values.insert(
            "Budget/b:spec.limits".into(),
            outcome(json!({"session_usd":"1","task_usd":"3"}), false),
        );
        assert_eq!(
            budget.effective_limits(&values, caps).unwrap().limits.task,
            Some(3_000_000)
        );
        values.insert(
            "Budget/b:spec.limits.session_usd".into(),
            outcome(json!("0.5"), false),
        );
        assert!(budget.effective_limits(&values, caps).is_err());
        values.clear();
        values.insert(
            "Budget/b:spec.limits".into(),
            outcome(json!({"session_usd":"1"}), false),
        );
        assert!(budget.effective_limits(&values, caps).is_err());
        values.clear();
        values.insert(
            "Budget/b:spec.pricing.version".into(),
            outcome(json!("v2"), false),
        );
        assert!(budget.effective_limits(&values, caps).is_err());
        assert!(
            budget
                .effective_limits(
                    &BTreeMap::new(),
                    Limits {
                        session: Some(1),
                        ..Limits::default()
                    }
                )
                .is_err()
        );
        assert!(
            budget
                .effective_limits(
                    &BTreeMap::new(),
                    Limits {
                        day: Some(1),
                        ..Limits::default()
                    }
                )
                .is_err()
        );
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnExhausted {
    Waiting,
    Failed,
}
pub struct BudgetConfig {
    start_spec: Value,
    name: String,
    version: String,
    pricing: BTreeMap<String, ModelPrice>,
    limits: Limits,
    waiting_timeout_ms: u64,
    on_exhausted: OnExhausted,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveLimits {
    pub limits: Limits,
    pub approval_pending: bool,
}
fn money(value: &Value) -> Result<u64, &'static str> {
    let parsed = value
        .as_str()
        .ok_or("invalid_budget_money")?
        .parse::<UsdAmount>()
        .map_err(|_| "invalid_budget_money")?;
    budget::usd_micro(&parsed).map_err(|_| "budget_overflow")
}
impl Limits {
    /// Absent caps remain absent. This does not apply Project or Live precedence.
    pub fn compile(value: Option<&Value>) -> Result<Self, &'static str> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let fields = value.as_object().ok_or("invalid_budget_limits")?;
        if fields
            .keys()
            .any(|k| !["session_usd", "task_usd", "domain_usd", "day_usd"].contains(&k.as_str()))
        {
            return Err("invalid_budget_limits");
        }
        let get = |key| fields.get(key).map(money).transpose();
        Ok(Self {
            session: get("session_usd")?,
            task: get("task_usd")?,
            domain: get("domain_usd")?,
            day: get("day_usd")?,
        })
    }
}
impl BudgetConfig {
    pub fn compile(name: &str, spec: &Value) -> Result<Self, &'static str> {
        let normalized = schema::normalize_spec("Budget", name, spec, &Value::Null)
            .map_err(|_| "invalid_budget_configuration")?;
        if normalized.value != *spec {
            return Err("budget_not_normalized");
        }
        let mut pricing = BTreeMap::new();
        for (model, row) in spec["pricing"]["models"]
            .as_object()
            .ok_or("invalid_budget_pricing")?
        {
            pricing.insert(
                model.clone(),
                ModelPrice {
                    prices: Prices {
                        input: money(&row["input_per_mtok"])?,
                        output: money(&row["output_per_mtok"])?,
                        cache_read: money(&row["cache_read_per_mtok"])?,
                        cache_write: money(&row["cache_write_per_mtok"])?,
                    },
                    max_output_tokens: row
                        .get("max_output_tokens")
                        .map(|v| v.as_u64().ok_or("invalid_budget_pricing"))
                        .transpose()?,
                },
            );
        }
        let waiting_timeout_ms = spec["waiting_timeout"]
            .as_str()
            .ok_or("invalid_budget_timeout")?
            .parse::<Duration>()
            .map_err(|_| "invalid_budget_timeout")?
            .as_millis();
        let on_exhausted = match spec["on_exhausted"].as_str() {
            Some("waiting") => OnExhausted::Waiting,
            Some("failed") => OnExhausted::Failed,
            _ => return Err("invalid_budget_exhaustion"),
        };
        Ok(Self {
            start_spec: spec.clone(),
            name: name.into(),
            version: spec["pricing"]["version"]
                .as_str()
                .ok_or("invalid_budget_pricing")?
                .into(),
            pricing,
            limits: Limits::compile(Some(&spec["limits"]))?,
            waiting_timeout_ms,
            on_exhausted,
        })
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Prepared outcomes are not approval receipts. Raises/removal of an
    /// existing cap remain forbidden even if a caller forges an outcome.
    pub fn effective_limits(
        &self,
        effective: &BTreeMap<String, live_merge::Outcome>,
        project_caps: Limits,
    ) -> Result<EffectiveLimits, &'static str> {
        self.effective_limits_authorized(effective, project_caps, &Default::default())
    }
    /// Pure projection; caller verifies consumed approvals for exactly these keys.
    pub fn effective_limits_authorized(
        &self,
        effective: &BTreeMap<String, live_merge::Outcome>,
        project_caps: Limits,
        approved: &std::collections::BTreeSet<String>,
    ) -> Result<EffectiveLimits, &'static str> {
        let prefix = format!("Budget/{}:", self.name);
        let mut values = BTreeMap::new();
        let mut approval_pending = false;
        for (key, outcome) in effective {
            if let Some(path) = key.strip_prefix(&prefix) {
                values.insert(path.to_owned(), outcome.value.clone());
                approval_pending |= outcome.approval_pending;
            }
        }
        let projected = schema::resource_schema("Budget")
            .ok_or("invalid_budget_schema")?
            .apply_live_values(&self.start_spec, &values)
            .map_err(|_| "invalid_effective_budget")?;
        let candidate = Self::compile(&self.name, &projected)?;
        for field in ["pricing", "waiting_timeout", "on_exhausted"] {
            if projected[field] != self.start_spec[field] {
                return Err("immutable_budget_basis");
            }
        }
        let limits = candidate.limits;
        for (field, start, current, cap) in [
            (
                "session_usd",
                self.limits.session,
                limits.session,
                project_caps.session,
            ),
            ("task_usd", self.limits.task, limits.task, project_caps.task),
            (
                "domain_usd",
                self.limits.domain,
                limits.domain,
                project_caps.domain,
            ),
            ("day_usd", self.limits.day, limits.day, project_caps.day),
        ] {
            if start.is_some_and(|start| current.is_none_or(|value| value > start))
                && !approved.contains(&format!("{prefix}spec.limits"))
                && !approved.contains(&format!("{prefix}spec.limits.{field}"))
            {
                return Err("unapproved_budget_expansion");
            }
            if cap.is_some_and(|cap| current.is_none_or(|value| value > cap)) {
                return Err("project_budget_bound_exceeded");
            }
        }
        Ok(EffectiveLimits {
            limits,
            approval_pending,
        })
    }
    pub fn pricing_version(&self) -> &str {
        &self.version
    }
    pub fn pricing(&self) -> &BTreeMap<String, ModelPrice> {
        &self.pricing
    }
    pub fn limits(&self) -> Limits {
        self.limits
    }
    pub fn waiting_timeout_ms(&self) -> u64 {
        self.waiting_timeout_ms
    }
    pub fn on_exhausted(&self) -> OnExhausted {
        self.on_exhausted
    }
}
