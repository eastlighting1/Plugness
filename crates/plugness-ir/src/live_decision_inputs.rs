//! Project prepared effective values into explicit decision inputs.
use crate::{decision::OnFlag, delegation, live_merge, schema};
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Context<'a> {
    pub blueprint_name: &'a str,
    /// Captured, normalized start spec, not a resource envelope.
    pub blueprint: &'a Value,
    /// Captured Shield resource envelopes.
    pub shields: &'a [Value],
    /// Already bound and merged outcomes; this adapter does not authorize them.
    pub effective: &'a BTreeMap<String, live_merge::Outcome>,
}

pub struct Resolved {
    pub web: bool,
    pub delegation: delegation::Rules,
    /// None means no Shield refs: preserve the caller's start on-flag behavior.
    pub on_flag: Option<OnFlag>,
}

pub fn resolve(context: &Context<'_>) -> Result<Resolved, &'static str> {
    let blueprint = candidate(
        "Blueprint",
        context.blueprint_name,
        context.blueprint,
        context.effective,
    )?;
    let web = match blueprint.get("web").and_then(Value::as_str) {
        Some("on") => true,
        Some("off") => false,
        _ => return Err("missing_explicit_web"),
    };
    let delegation = delegation::Rules::compile(context.blueprint_name, &blueprint)?;
    let mut inventory = BTreeMap::new();
    for shield in context.shields {
        if shield.get("kind").and_then(Value::as_str) != Some("Shield") {
            return Err("invalid_shield_resource");
        }
        let name = shield
            .get("name")
            .and_then(Value::as_str)
            .ok_or("invalid_shield_name")?;
        name.parse::<plugness_types::Name>()
            .map_err(|_| "invalid_shield_name")?;
        if inventory.insert(name, shield).is_some() {
            return Err("duplicate_shield");
        }
    }
    let mut on_flag = None;
    if let Some(refs) = blueprint.get("shield") {
        for reference in refs.as_array().ok_or("invalid_shield_refs")? {
            let name = reference.as_str().ok_or("invalid_shield_refs")?;
            let shield = inventory.get(name).ok_or("missing_shield")?;
            let spec = shield.get("spec").ok_or("invalid_shield_spec")?;
            let spec = candidate("Shield", name, spec, context.effective)?;
            let action = match spec.get("on_flag").and_then(Value::as_str) {
                Some("mark") => OnFlag::Mark,
                Some("ask") => OnFlag::Ask,
                Some("deny") => OnFlag::Deny,
                _ => return Err("missing_explicit_on_flag"),
            };
            on_flag = Some(on_flag.map_or(action, |prior: OnFlag| prior.max(action)));
        }
    }
    Ok(Resolved {
        web,
        delegation,
        on_flag,
    })
}

fn candidate(
    kind: &str,
    name: &str,
    start: &Value,
    effective: &BTreeMap<String, live_merge::Outcome>,
) -> Result<Value, &'static str> {
    name.parse::<plugness_types::Name>()
        .map_err(|_| "invalid_resource_name")?;
    if !schema::validate_spec(kind, name, start)
        .map_err(|_| "unknown_resource_kind")?
        .is_empty()
    {
        return Err("invalid_start_spec");
    }
    let prefix = format!("{kind}/{name}:");
    let values = effective
        .iter()
        .filter_map(|(key, outcome)| {
            key.strip_prefix(&prefix)
                .map(|path| (path.to_owned(), outcome.value.clone()))
        })
        .collect();
    let result = schema::resource_schema(kind)
        .ok_or("unknown_resource_kind")?
        .apply_live_values(start, &values)
        .map_err(|_| "invalid_effective_values")?;
    if !schema::validate_spec(kind, name, &result)
        .map_err(|_| "unknown_resource_kind")?
        .is_empty()
    {
        return Err("invalid_effective_spec");
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn outcome(value: Value) -> live_merge::Outcome {
        live_merge::Outcome {
            value,
            approval_pending: false,
        }
    }
    #[test]
    fn projects_web_delegation_and_strictest_selected_shield() {
        let blueprint = json!({"instructions":"Work","tools":[],"web":"on","shield":["a","b"],
            "delegate":[{"to":"child","tools":[]}],"links":{"allow":[{"to":"child"}],"max_depth":3}});
        let untouched = blueprint.clone();
        let shields = [
            json!({"kind":"Shield","name":"a","spec":{"on_flag":"mark"}}),
            json!({"kind":"Shield","name":"b","spec":{"on_flag":"ask"}}),
        ];
        let effective = BTreeMap::from([
            ("Blueprint/main:spec.web".into(), outcome(json!("off"))),
            ("Blueprint/main:spec.delegate".into(), outcome(json!([]))),
            ("Shield/a:spec.on_flag".into(), outcome(json!("deny"))),
        ]);
        let resolved = resolve(&Context {
            blueprint_name: "main",
            blueprint: &blueprint,
            shields: &shields,
            effective: &effective,
        })
        .unwrap();
        assert!(!resolved.web);
        assert_eq!(resolved.on_flag, Some(OnFlag::Deny));
        let start = delegation::Rules::compile("main", &blueprint).unwrap();
        assert!(start.evaluate_dispatch("child", None).allowed);
        assert!(
            !start
                .evaluate_dispatch("child", Some(&resolved.delegation))
                .allowed
        );
        // A link is its own permission: it does not depend on delegation.
        assert!(
            start
                .evaluate("child", &["main".into()], Some(&resolved.delegation))
                .allowed
        );
        assert_eq!(blueprint, untouched);
    }

    #[test]
    fn no_refs_preserve_caller_flag_and_missing_explicit_values_fail() {
        let mut blueprint = json!({"instructions":"Work","tools":[],"web":"off"});
        let effective = BTreeMap::new();
        let run = |blueprint: &Value, shields: &[Value]| {
            resolve(&Context {
                blueprint_name: "main",
                blueprint,
                shields,
                effective: &effective,
            })
        };
        assert_eq!(run(&blueprint, &[]).unwrap().on_flag, None);
        blueprint["shield"] = json!(["missing"]);
        assert!(matches!(run(&blueprint, &[]), Err("missing_shield")));
        let shields = [json!({"kind":"Shield","name":"missing","spec":{}})];
        assert!(matches!(
            run(&blueprint, &shields),
            Err("missing_explicit_on_flag")
        ));
        blueprint.as_object_mut().unwrap().remove("web");
        assert!(matches!(
            run(&blueprint, &shields),
            Err("missing_explicit_web")
        ));
    }
}
