//! Compile a Live Policy candidate for parallel evaluation with the start set.
//! This never replaces the start policy or authorizes a runtime decision.
use crate::{
    live_binding::{Catalog, Resource},
    policy_set::PolicySet,
};
use serde_json::Value;
use std::collections::BTreeMap;

pub fn compile(
    project: &Value,
    blueprint: &Value,
    policies: &[Value],
    domain: &BTreeMap<String, Value>,
    session: &BTreeMap<String, Value>,
) -> Result<PolicySet, &'static str> {
    let resources = policies
        .iter()
        .map(|policy| {
            if policy.get("kind").and_then(Value::as_str) != Some("Policy") {
                return Err("invalid_policy_resource");
            }
            Ok(Resource {
                kind: "Policy",
                name: policy
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or("invalid_policy_name")?,
                spec: policy.get("spec").ok_or("invalid_policy_spec")?,
            })
        })
        .collect::<Result<Vec<_>, &'static str>>()?;
    // Validate the complete inventory, even resources outside Blueprint.policy.
    let catalog = Catalog::compile(&resources)?;
    let domain = policy_values(domain)?;
    let session = policy_values(session)?;
    catalog.bind(&domain)?;
    catalog.bind(&session)?;
    let mut selected = domain;
    selected.extend(session);
    let mut candidate = policies.to_vec();
    for policy in &mut candidate {
        let key = format!(
            "Policy/{}:spec.rules",
            policy["name"].as_str().ok_or("invalid_policy_name")?
        );
        if let Some(rules) = selected.get(&key) {
            policy["spec"]["rules"] = rules.clone();
        }
    }
    // Existing compiler preserves Project limits and Blueprint reference order.
    PolicySet::compile(project, blueprint, &candidate)
}

fn policy_values(
    values: &BTreeMap<String, Value>,
) -> Result<BTreeMap<String, Value>, &'static str> {
    let mut result = BTreeMap::new();
    for (key, value) in values {
        if !(key == "Policy" || key.starts_with("Policy/") || key.starts_with("Policy:")) {
            continue;
        }
        let (resource, path) = key.split_once(':').ok_or("invalid_live_policy_key")?;
        let name = resource
            .strip_prefix("Policy/")
            .ok_or("invalid_live_policy_key")?;
        name.parse::<plugness_types::Name>()
            .map_err(|_| "invalid_live_policy_key")?;
        if path != "spec.rules" {
            return Err("invalid_live_policy_key");
        }
        result.insert(key.clone(), value.clone());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision::{self, Effect, Evidence, ExtensionRound, Level, OnFlag, Outcome};
    use serde_json::json;

    fn policy(name: &str, decision: &str) -> Value {
        json!({"kind":"Policy","name":name,"spec":{"rules":[{"id":"read","tool":"Read","decide":decision}]}})
    }
    fn rules(decision: &str) -> Value {
        policy("p", decision)["spec"]["rules"].clone()
    }
    fn values(name: &str, rules: Value) -> BTreeMap<String, Value> {
        BTreeMap::from([(format!("Policy/{name}:spec.rules"), rules)])
    }

    #[test]
    fn scope_replacement_preserves_blueprint_order_and_start() {
        let original = vec![policy("a", "allow"), policy("b", "deny")];
        let snapshot = original.clone();
        let set = compile(
            &json!({}),
            &json!({"policy":["a","b"]}),
            &original,
            &values("a", rules("deny")),
            &values("a", rules("ask")),
        )
        .unwrap();
        let matched = set
            .select("Read", &Value::Null, None, None)
            .unwrap()
            .matched
            .unwrap();
        assert_eq!(matched.id, "a/read");
        assert_eq!(matched.decision, Level::Ask);
        assert_eq!(snapshot, original);
        let limits = json!({"limits":{"deny_rules":[{"id":"cap","tool":"Read","decide":"deny"}]}});
        let limited = compile(
            &limits,
            &json!({"policy":["a"]}),
            &original,
            &BTreeMap::new(),
            &values("a", rules("allow")),
        )
        .unwrap();
        assert_eq!(
            limited
                .select("Read", &Value::Null, None, None)
                .unwrap()
                .matched
                .unwrap()
                .id,
            "limits/cap"
        );
    }

    #[test]
    fn shadowed_and_unselected_bad_values_are_rejected() {
        let policies = [policy("a", "allow"), policy("unused", "allow")];
        let blueprint = json!({"policy":["a"]});
        assert!(
            compile(
                &json!({}),
                &blueprint,
                &policies,
                &values("a", json!({})),
                &values("a", rules("allow"))
            )
            .is_err()
        );
        assert!(
            compile(
                &json!({}),
                &blueprint,
                &policies,
                &values("unused", json!([{"id":"bad"}])),
                &BTreeMap::new()
            )
            .is_err()
        );
        assert!(
            compile(
                &json!({}),
                &blueprint,
                &policies,
                &values("missing", rules("deny")),
                &BTreeMap::new()
            )
            .is_err()
        );
        for key in [
            "Policy",
            "Policy/a",
            "Policy/a:spec.rules[0].decide",
            "Policy/a:spec.extensions",
        ] {
            assert!(
                compile(
                    &json!({}),
                    &blueprint,
                    &policies,
                    &BTreeMap::from([(key.into(), json!([]))]),
                    &BTreeMap::new()
                )
                .is_err()
            );
        }
        let mut invalid_inventory = policies.to_vec();
        invalid_inventory[1]["spec"]["rules"] = json!({});
        assert!(
            compile(
                &json!({}),
                &blueprint,
                &invalid_inventory,
                &BTreeMap::new(),
                &BTreeMap::new()
            )
            .is_err()
        );
        assert!(
            compile(
                &json!({}),
                &blueprint,
                &policies,
                &BTreeMap::from([("Blueprint/main:spec.web".into(), json!("off"))]),
                &BTreeMap::new()
            )
            .is_ok()
        );
    }

    #[test]
    fn candidate_no_match_is_neutral_and_allow_cannot_relax_start() {
        for (start_level, live_rules, expected) in [
            ("allow", json!([]), Level::Allow),
            ("deny", rules("allow"), Level::Deny),
            ("allow", rules("deny"), Level::Deny),
        ] {
            let policies = [policy("a", start_level)];
            let blueprint = json!({"policy":["a"]});
            let start = PolicySet::compile(&json!({}), &blueprint, &policies).unwrap();
            let live = compile(
                &json!({}),
                &blueprint,
                &policies,
                &values("a", live_rules),
                &BTreeMap::new(),
            )
            .unwrap();
            let evidence = Evidence {
                target_domain: "a".parse().unwrap(),
                request_domain: "a".parse().unwrap(),
                phase: "pre_tool".into(),
                stop_flag: false,
                in_port: true,
                fence_allows: true,
                is_web: false,
                start_web: true,
                live_web: None,
                delegation_allows: true,
                start_rule: start
                    .select("Read", &Value::Null, None, None)
                    .unwrap()
                    .matched,
                live_rule: live
                    .select("Read", &Value::Null, None, None)
                    .unwrap()
                    .matched,
                unsupported_construct: None,
                extensions: vec![],
                shield_flag: false,
                effect: Effect::Read,
                start_on_flag: OnFlag::Mark,
                live_on_flag: None,
                live_revision: 1,
            };
            let Outcome::Final(result) = decision::decide(&evidence, &[], 0, ExtensionRound::Final)
            else {
                panic!("unexpected extensions");
            };
            assert_eq!(result.decision, expected);
        }
    }
}
