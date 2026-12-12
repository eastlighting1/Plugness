//! RT-DEC-07 stage-4 checks over compiled Blueprint relations and supplied chain.
//! Identity authentication, cross-Domain checks and task creation are external.
use plugness_types::{Name, parameters::defaults};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct Rules {
    caller: String,
    dispatch: BTreeSet<String>,
    links: BTreeSet<String>,
    max_depth: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assessment {
    pub allowed: bool,
    /// Detail only; the decision pipeline's public reason is delegate_denied.
    pub cause: Option<&'static str>,
}
fn deny(cause: &'static str) -> Assessment {
    Assessment {
        allowed: false,
        cause: Some(cause),
    }
}
impl Rules {
    pub fn compile(blueprint_name: &str, spec: &Value) -> Result<Self, &'static str> {
        blueprint_name
            .parse::<Name>()
            .map_err(|_| "invalid_blueprint_name")?;
        if !crate::schema::resource_schema("Blueprint")
            .unwrap()
            .validate(spec)
            .is_empty()
        {
            return Err("invalid_blueprint_spec");
        }
        let targets = |entries: Option<&Value>| -> Result<BTreeSet<String>, &'static str> {
            let mut targets = BTreeSet::new();
            if let Some(entries) = entries {
                for entry in entries.as_array().ok_or("invalid_relation_list")? {
                    let target = entry["to"].as_str().ok_or("invalid_relation_target")?;
                    if target == blueprint_name {
                        return Err("self_relation");
                    }
                    if !targets.insert(target.to_owned()) {
                        return Err("duplicate_relation_target");
                    }
                }
            }
            Ok(targets)
        };
        let dispatch = targets(spec.get("delegate"))?;
        let links = targets(spec.get("links").and_then(|links| links.get("allow")))?;
        let max_depth = spec
            .get("links")
            .and_then(|links| links.get("max_depth"))
            .and_then(Value::as_u64)
            .unwrap_or(defaults::BLUEPRINT_LINK_DEPTH);
        Ok(Self {
            caller: blueprint_name.into(),
            dispatch,
            links,
            max_depth,
        })
    }

    /// Main-to-child task creation uses Dispatch authority, not synchronous
    /// Agent Link authority. The authenticated service enforces Main-only depth.
    pub fn evaluate_dispatch(&self, target: &str, live: Option<&Rules>) -> Assessment {
        if target.parse::<Name>().is_err() { return deny("invalid_target"); }
        if target == self.caller { return deny("link_cycle"); }
        if live.is_some_and(|rules| rules.caller != self.caller) {
            return deny("live_caller_mismatch");
        }
        if !self.dispatch.contains(target)
            || live.is_some_and(|rules| !rules.dispatch.contains(target))
        { return deny("not_in_dispatch"); }
        Assessment { allowed: true, cause: None }
    }

    /// Chain is ordered from origin to current caller and already includes the
    /// current caller as its last entry. Its length is the proposed hop depth:
    /// [caller] -> callee has depth 1. The callee is not inserted by this function.
    pub fn evaluate(&self, target: &str, chain: &[String], live: Option<&Rules>) -> Assessment {
        if chain.len() > 16 {
            return deny("link_chain_limit");
        }
        if target.parse::<Name>().is_err() {
            return deny("invalid_target");
        }
        if chain.is_empty()
            || chain.last().map(String::as_str) != Some(self.caller.as_str())
            || chain.iter().any(|name| name.parse::<Name>().is_err())
        {
            return deny("invalid_chain");
        }
        let unique: BTreeSet<_> = chain.iter().collect();
        if unique.len() != chain.len() || chain.iter().any(|name| name == target) {
            return deny("link_cycle");
        }
        if live.is_some_and(|live| live.caller != self.caller) {
            return deny("live_caller_mismatch");
        }
        if !self.dispatch.contains(target)
            || live.is_some_and(|live| !live.dispatch.contains(target))
        {
            return deny("not_in_dispatch");
        }
        if !self.links.contains(target) || live.is_some_and(|live| !live.links.contains(target)) {
            return deny("link_not_allowed");
        }
        let depth = live.map_or(self.max_depth, |live| self.max_depth.min(live.max_depth));
        if chain.len() as u64 > depth {
            return deny("link_depth");
        }
        Assessment {
            allowed: true,
            cause: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn spec(dispatch: &[&str], links: &[&str], depth: u64) -> Value {
        json!({"instructions":"test","tools":[],"delegate":dispatch.iter().map(|to|json!({"to":to,"tools":[]})).collect::<Vec<_>>(),
            "links":{"allow":links.iter().map(|to|json!({"to":to})).collect::<Vec<_>>(),"max_depth":depth}})
    }
    fn chain(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).into()).collect()
    }
    #[test]
    fn both_directed_relations_are_required_and_empty_defaults_deny() {
        let rules = Rules::compile("caller", &spec(&["worker"], &["worker"], 2)).unwrap();
        assert!(rules.evaluate("worker", &chain(&["caller"]), None).allowed);
        assert_eq!(
            rules.evaluate("Worker", &chain(&["caller"]), None).cause,
            Some("invalid_target")
        );
        let dispatch_only = Rules::compile("caller", &spec(&["worker"], &[], 2)).unwrap();
        assert_eq!(
            dispatch_only
                .evaluate("worker", &chain(&["caller"]), None)
                .cause,
            Some("link_not_allowed")
        );
        let link_only = Rules::compile("caller", &spec(&[], &["worker"], 2)).unwrap();
        assert_eq!(
            link_only
                .evaluate("worker", &chain(&["caller"]), None)
                .cause,
            Some("not_in_dispatch")
        );
        let empty = Rules::compile("caller", &json!({"instructions":"test","tools":[]})).unwrap();
        assert!(!empty.evaluate("worker", &chain(&["caller"]), None).allowed);
        let reverse = Rules::compile("worker", &spec(&[], &[], 2)).unwrap();
        assert!(
            !reverse
                .evaluate("caller", &chain(&["worker"]), None)
                .allowed
        );
    }
    #[test]
    fn live_intersection_and_minimum_depth_cannot_widen_start() {
        let start = Rules::compile("caller", &spec(&["worker"], &["worker"], 2)).unwrap();
        let wider = Rules::compile(
            "caller",
            &spec(&["worker", "extra"], &["worker", "extra"], 16),
        )
        .unwrap();
        assert!(
            start
                .evaluate("worker", &chain(&["origin", "caller"]), Some(&wider))
                .allowed
        );
        assert!(
            !start
                .evaluate("extra", &chain(&["caller"]), Some(&wider))
                .allowed
        );
        assert_eq!(
            start
                .evaluate(
                    "worker",
                    &chain(&["origin", "middle", "caller"]),
                    Some(&wider)
                )
                .cause,
            Some("link_depth")
        );
        let narrow = Rules::compile("caller", &spec(&["worker"], &["worker"], 1)).unwrap();
        assert_eq!(
            start
                .evaluate("worker", &chain(&["origin", "caller"]), Some(&narrow))
                .cause,
            Some("link_depth")
        );
        let removed = Rules::compile("caller", &spec(&["worker"], &[], 2)).unwrap();
        assert!(
            !start
                .evaluate("worker", &chain(&["caller"]), Some(&removed))
                .allowed
        );
        let wrong = Rules::compile("different", &spec(&["worker"], &["worker"], 2)).unwrap();
        assert_eq!(
            start
                .evaluate("worker", &chain(&["caller"]), Some(&wrong))
                .cause,
            Some("live_caller_mismatch")
        );
    }
    #[test]
    fn cycles_malformed_chains_and_hard_limit_fail_without_mutation() {
        let rules = Rules::compile("caller", &spec(&["worker"], &["worker"], 16)).unwrap();
        for (names, cause) in [
            (vec![], "invalid_chain"),
            (chain(&["other"]), "invalid_chain"),
            (chain(&["worker", "caller"]), "link_cycle"),
            (chain(&["origin", "origin", "caller"]), "link_cycle"),
        ] {
            let before = names.clone();
            assert_eq!(rules.evaluate("worker", &names, None).cause, Some(cause));
            assert_eq!(names, before);
        }
        let mut longest: Vec<_> = (0..15).map(|index| format!("node{index}")).collect();
        longest.push("caller".into());
        assert!(rules.evaluate("worker", &longest, None).allowed);
        longest.insert(0, "extra".into());
        assert_eq!(
            rules.evaluate("worker", &longest, None).cause,
            Some("link_chain_limit")
        );
    }
    #[test]
    fn invalid_specs_and_self_relations_are_rejected() {
        assert!(Rules::compile("caller", &spec(&["caller"], &[], 2)).is_err());
        assert!(Rules::compile("caller", &spec(&[], &["caller"], 2)).is_err());
        assert!(Rules::compile("caller", &spec(&["worker", "worker"], &[], 2)).is_err());
        assert!(Rules::compile("caller", &spec(&[], &[], 0)).is_err());
        assert!(Rules::compile("caller", &spec(&[], &[], 17)).is_err());
        assert!(Rules::compile("Bad", &json!({"instructions":"test","tools":[]})).is_err());
    }
}
