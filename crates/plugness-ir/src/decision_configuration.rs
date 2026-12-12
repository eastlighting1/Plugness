//! One owned decision configuration derived from an already normalized IR value.
//! Snapshot authentication and full semantic validation remain external.
use crate::{
    budget_configuration::{BudgetConfig, Limits},
    decision::OnFlag,
    delegation::Rules,
    document,
    live_binding::{Catalog, Resource},
    live_decision_inputs,
    policy_set::PolicySet,
    tool_exposure::Session,
    tool_fence::Fence,
    tool_port::Port,
    turn_configuration::TurnConfiguration,
};
use plugness_types::DomainId;
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Config {
    turn: TurnConfiguration,
    budget: Option<BudgetConfig>,
    project_budget_limits: Limits,
    name: String,
    project_name: String,
    project: Value,
    blueprint: Value,
    policies: Vec<Value>,
    shields: Vec<Value>,
    catalog: Catalog,
    policy: PolicySet,
    fence: Fence,
    port: Port,
    delegation: Rules,
    web: bool,
    on_flag: OnFlag,
}

impl Config {
    pub fn compile(
        document: &Value,
        blueprint_name: &str,
        session: Session,
    ) -> Result<Self, &'static str> {
        blueprint_name
            .parse::<plugness_types::Name>()
            .map_err(|_| "invalid_blueprint_name")?;
        if !document::schema_errors(document).is_empty() {
            return Err("invalid_ir_document");
        }
        let normalized = document::normalize(document).map_err(|_| "invalid_ir_document")?;
        if normalized.value != *document {
            return Err("ir_not_normalized");
        }
        if !crate::references::named_resource_errors(document).is_empty()
            || !crate::references::project_scope_errors(document).is_empty()
            || !crate::references::extension_type_errors(document).is_empty()
            || !crate::references::additional_wildcard_errors(document).is_empty()
        {
            return Err("invalid_configuration_references");
        }
        let resources = document["resources"]
            .as_array()
            .ok_or("invalid_ir_document")?;
        if !crate::semantic::budget_model_errors(document).is_empty() {
            return Err("invalid_budget_model_binding");
        }
        let projects: Vec<_> = resources
            .iter()
            .filter(|r| r["kind"] == "Project")
            .collect();
        if projects.len() != 1 {
            return Err("invalid_project_count");
        }
        let project = projects[0]["spec"].clone();
        let project_name = projects[0]["name"]
            .as_str()
            .ok_or("invalid_project_name")?
            .to_owned();
        let blueprint = resources
            .iter()
            .find(|r| r["kind"] == "Blueprint" && r["name"] == blueprint_name)
            .ok_or("missing_blueprint")?["spec"]
            .clone();
        let catalog_resources = resources
            .iter()
            .map(|r| {
                Ok(Resource {
                    kind: r["kind"].as_str().ok_or("invalid_ir_document")?,
                    name: r["name"].as_str().ok_or("invalid_ir_document")?,
                    spec: &r["spec"],
                })
            })
            .collect::<Result<Vec<_>, &'static str>>()?;
        let catalog = Catalog::compile(&catalog_resources)?;
        let policies: Vec<_> = resources
            .iter()
            .filter(|r| r["kind"] == "Policy")
            .cloned()
            .collect();
        let shields: Vec<_> = resources
            .iter()
            .filter(|r| r["kind"] == "Shield")
            .cloned()
            .collect();
        let policy = PolicySet::compile(&project, &blueprint, &policies)?;
        let selected_check = match blueprint.get("check") {
            None => None,
            Some(reference) => {
                let name = reference.as_str().ok_or("invalid_check_reference")?;
                let resource = resources
                    .iter()
                    .find(|r| r["kind"] == "Check" && r["name"] == name)
                    .ok_or("missing_check")?;
                Some((name, &resource["spec"]))
            }
        };
        let turn = TurnConfiguration::compile(
            &project_name,
            &project,
            blueprint_name,
            &blueprint,
            selected_check,
        )?;
        let budget = match blueprint.get("budget") {
            None => None,
            Some(reference) => {
                let name = reference.as_str().ok_or("invalid_budget_reference")?;
                let resource = resources
                    .iter()
                    .find(|r| r["kind"] == "Budget" && r["name"] == name)
                    .ok_or("missing_budget")?;
                Some(BudgetConfig::compile(name, &resource["spec"])?)
            }
        };
        let project_budget_limits = Limits::compile(project.pointer("/limits/budget"))?;
        // IR-47 treats absent bounds (including no Blueprint Budget) as
        // exceeding a configured Project ceiling, never as an implicit cap.
        for resource in resources.iter().filter(|r| r["kind"] == "Budget") {
            let configured = Limits::compile(resource["spec"].get("limits"))?;
            validate_budget_caps(project_budget_limits, configured)?;
        }
        for resource in resources
            .iter()
            .filter(|r| r["kind"] == "Blueprint" && r["spec"].get("budget").is_none())
        {
            let _ = resource;
            validate_budget_caps(project_budget_limits, Limits::default())?;
        }
        let fence = Fence::compile(&blueprint)?;
        let port = Port::compile(&project, &blueprint, session)?;
        let resolved = live_decision_inputs::resolve(&live_decision_inputs::Context {
            blueprint_name,
            blueprint: &blueprint,
            shields: &shields,
            effective: &BTreeMap::new(),
        })?;
        Ok(Self {
            turn,
            budget,
            project_budget_limits,
            name: blueprint_name.to_owned(),
            project_name,
            project,
            blueprint,
            policies,
            shields,
            catalog,
            policy,
            fence,
            port,
            delegation: resolved.delegation,
            web: resolved.web,
            on_flag: resolved.on_flag.unwrap_or(OnFlag::Mark),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn turn(&self) -> &TurnConfiguration {
        &self.turn
    }
    pub fn budget(&self) -> Option<&BudgetConfig> {
        self.budget.as_ref()
    }
    /// Configured Project caps only; not a merged or Live-effective budget.
    pub fn project_budget_limits(&self) -> Limits {
        self.project_budget_limits
    }
    pub fn blueprint_name(&self) -> &str {
        &self.name
    }
    pub fn project(&self) -> &Value {
        &self.project
    }
    pub fn project_name(&self) -> &str {
        &self.project_name
    }
    pub fn blueprint(&self) -> &Value {
        &self.blueprint
    }
    pub fn policies(&self) -> &[Value] {
        &self.policies
    }
    pub fn shields(&self) -> &[Value] {
        &self.shields
    }
    /// Select input Shields from this Blueprint and one captured Live view.
    /// This is configuration projection, not a delivered-input receipt.
    pub fn input_shields(
        &self,
        observed: &crate::runtime_p2::ObservedP2,
    ) -> Result<Vec<crate::input_shield::Shield>, &'static str> {
        if !observed
            .matches_catalog(&self.catalog)
            .map_err(|_| "invalid_shield_catalog")?
        {
            return Err("shield_snapshot_mismatch");
        }
        let references = self.blueprint["shield"]
            .as_array()
            .ok_or("invalid_shield_refs")?;
        let schema = crate::schema::resource_schema("Shield").ok_or("missing_shield_schema")?;
        let mut selected = Vec::new();
        for reference in references {
            let name = reference.as_str().ok_or("invalid_shield_refs")?;
            let resource = self
                .shields
                .iter()
                .find(|r| r["name"] == name)
                .ok_or("missing_shield")?;
            let prefix = format!("Shield/{name}:");
            let values = observed
                .outcomes()
                .iter()
                .filter_map(|(key, outcome)| {
                    key.strip_prefix(&prefix)
                        .map(|path| (path.to_owned(), outcome.value.clone()))
                })
                .collect();
            let effective = schema
                .apply_live_values(&resource["spec"], &values)
                .map_err(|_| "invalid_effective_shield")?;
            selected.push(
                crate::input_shield::Shield::compile(name, &effective)
                    .map_err(|_| "invalid_effective_shield")?,
            );
        }
        Ok(selected)
    }
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    pub fn policy(&self) -> &PolicySet {
        &self.policy
    }
    pub fn fence(&self) -> &Fence {
        &self.fence
    }
    pub fn port(&self) -> &Port {
        &self.port
    }
    pub fn delegation(&self) -> &Rules {
        &self.delegation
    }
    pub fn web(&self) -> bool {
        self.web
    }
    pub fn on_flag(&self) -> OnFlag {
        self.on_flag
    }

    /// Membership only; this does not authenticate the caller or session Domain.
    pub fn allows_domain(&self, domain: &DomainId) -> bool {
        self.project["domains"].as_array().is_some_and(|domains| {
            domains
                .iter()
                .any(|d| d["id"].as_str() == Some(domain.as_str()))
        }) && self.blueprint["domains"]
            .as_array()
            .is_some_and(|domains| domains.iter().any(|d| d.as_str() == Some(domain.as_str())))
    }
}

fn validate_budget_caps(caps: Limits, limits: Limits) -> Result<(), &'static str> {
    for (cap, bound) in [
        (caps.session, limits.session),
        (caps.task, limits.task),
        (caps.domain, limits.domain),
        (caps.day, limits.day),
    ] {
        if let Some(cap) = cap {
            match bound {
                None => return Err("missing_project_budget_bound"),
                Some(value) if value > cap => return Err("project_budget_bound_exceeded"),
                _ => {}
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool_exposure::Role;
    use serde_json::json;

    fn session() -> Session {
        Session {
            role: Role::Main,
            task_bound: false,
        }
    }
    fn input() -> Value {
        json!({"irVersion":"plugness.dev/ir/v1alpha1",
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},
        "inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"a"},{"id":"b"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["Read"],"domains":["a"],"policy":["allow"],"shield":["guard"]}},
            {"kind":"Policy","name":"allow","spec":{"rules":[{"id":"read","tool":"Read","decide":"allow"}]}},
            {"kind":"Shield","name":"guard","spec":{"on_flag":"ask"}}
        ]})
    }
    #[test]
    fn compiles_one_normalized_inventory_and_owns_its_state() {
        let mut document = document::normalize(&input()).unwrap().value;
        let config = Config::compile(&document, "main", session()).unwrap();
        assert_eq!(config.name(), "main");
        assert_eq!(config.on_flag(), OnFlag::Ask);
        assert!(!config.web());
        assert!(config.allows_domain(&"a".parse().unwrap()));
        assert!(!config.allows_domain(&"b".parse().unwrap()));
        assert!(!config.allows_domain(&"c".parse().unwrap()));
        assert_eq!(
            config
                .policy()
                .select("Read", &Value::Null, None, None)
                .unwrap()
                .matched
                .unwrap()
                .id,
            "allow/read"
        );
        document["resources"] = json!([]);
        assert_eq!(config.blueprint()["tools"], json!(["Read"]));
        assert_eq!(config.policies().len(), 1);
    }

    #[test]
    fn rejects_unnormalized_invalid_duplicate_and_missing_references() {
        assert!(matches!(
            Config::compile(&input(), "main", session()),
            Err("ir_not_normalized")
        ));
        let document = document::normalize(&input()).unwrap().value;
        assert!(matches!(
            Config::compile(&document, "missing", session()),
            Err("missing_blueprint")
        ));
        let mut duplicate = document.clone();
        let first = duplicate["resources"][0].clone();
        duplicate["resources"].as_array_mut().unwrap().push(first);
        assert!(Config::compile(&duplicate, "main", session()).is_err());
        let mut missing = input();
        missing["resources"]
            .as_array_mut()
            .unwrap()
            .retain(|r| r["kind"] != "Shield");
        let missing = document::normalize(&missing).unwrap().value;
        assert!(matches!(
            Config::compile(&missing, "main", session()),
            Err("invalid_configuration_references")
        ));
        let mut invalid = document;
        invalid["resources"][0]["spec"]["unknown"] = json!(true);
        assert!(matches!(
            Config::compile(&invalid, "main", session()),
            Err("invalid_ir_document")
        ));
    }

    #[test]
    fn explicit_empty_shields_use_mark_without_inventing_resource() {
        let mut source = input();
        source["resources"][1]["spec"]["shield"] = json!([]);
        let normalized = document::normalize(&source).unwrap().value;
        assert_eq!(
            Config::compile(&normalized, "main", session())
                .unwrap()
                .on_flag(),
            OnFlag::Mark
        );
    }
}
