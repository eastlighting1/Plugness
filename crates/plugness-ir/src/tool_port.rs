//! Immutable expected session Tool Port. Declarations are not loaded-host proof.
use crate::tool_exposure::{BlueprintExposure, MCP_TOOLS, Session};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    tools: BTreeSet<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub ok: bool,
    pub expected: Vec<String>,
    pub loaded: Vec<String>,
    pub missing: Vec<String>,
    pub unexpected: Vec<String>,
}
impl Comparison {
    pub fn to_value(&self) -> Value {
        json!({"ok":self.ok,"expected":self.expected,"loaded":self.loaded,
            "missing":self.missing,"unexpected":self.unexpected})
    }
}
fn valid_name(name: &str) -> bool {
    (1..=128).contains(&name.chars().count())
        && !name.chars().any(|ch| ch.is_whitespace() || ch.is_control())
        && !name.contains(['*', '?', '[', ']', '{', '}'])
}
fn names(values: &[Value]) -> Result<BTreeSet<String>, &'static str> {
    let mut result = BTreeSet::new();
    for value in values {
        let name = value.as_str().ok_or("invalid_tool_name")?;
        if !valid_name(name) {
            return Err("invalid_tool_name");
        }
        if !result.insert(name.to_owned()) {
            return Err("duplicate_tool_name");
        }
    }
    Ok(result)
}
impl Port {
    /// Project limits apply to authored Blueprint/delegation tool declarations.
    /// Role-derived MCP grants come from the common exposure table, not a Live
    /// mutable tool list. This does not authenticate the supplied session role.
    pub fn compile(
        project: &Value,
        blueprint: &Value,
        session: Session,
    ) -> Result<Self, &'static str> {
        if !project.is_object() {
            return Err("invalid_project_spec");
        }
        let exposure = BlueprintExposure::from_spec(blueprint)?.with_project(project);
        let declared = names(
            blueprint["tools"]
                .as_array()
                .ok_or("invalid_blueprint_tools")?,
        )?;
        let effective = exposure.for_session(session);
        let grants: BTreeSet<_> = effective
            .plugness_tools
            .iter()
            .map(String::as_str)
            .collect();
        for tool in &declared {
            if tool.starts_with("plugness_") {
                if !MCP_TOOLS.contains(&tool.as_str()) {
                    return Err("reserved_plugness_tool");
                }
                if !grants.contains(tool.as_str()) {
                    return Err("tool_not_granted_to_session");
                }
            }
        }
        let ceiling = match project.get("limits") {
            None => None,
            Some(limits) => match limits
                .as_object()
                .ok_or("invalid_project_limits")?
                .get("tools")
            {
                None => None,
                Some(tools) => Some(names(tools.as_array().ok_or("invalid_tool_ceiling")?)?),
            },
        };
        if let Some(ceiling) = ceiling {
            if !declared.is_subset(&ceiling) {
                return Err("tool_limit_exceeded");
            }
            if let Some(entries) = blueprint.get("delegate").and_then(Value::as_array) {
                for entry in entries {
                    let tools = names(
                        entry["tools"]
                            .as_array()
                            .ok_or("invalid_delegation_tools")?,
                    )?;
                    if !tools.is_subset(&ceiling) {
                        return Err("tool_limit_exceeded");
                    }
                }
            }
        }
        Ok(Self {
            tools: effective.effective_tools.into_iter().collect(),
        })
    }
    pub fn contains(&self, tool: &str) -> bool {
        self.tools.contains(tool)
    }
    pub fn tools(&self) -> &BTreeSet<String> {
        &self.tools
    }
    /// Compare a host's actual supplied inventory, ignoring order only. A
    /// duplicate or malformed report is not accepted as a successful set match.
    pub fn compare_loaded(&self, loaded: &[String]) -> Result<Comparison, &'static str> {
        let mut actual = BTreeSet::new();
        for name in loaded {
            if !valid_name(name) {
                return Err("invalid_loaded_tool");
            }
            if !actual.insert(name.clone()) {
                return Err("duplicate_loaded_tool");
            }
        }
        let missing: Vec<_> = self.tools.difference(&actual).cloned().collect();
        let unexpected: Vec<_> = actual.difference(&self.tools).cloned().collect();
        Ok(Comparison {
            ok: missing.is_empty() && unexpected.is_empty(),
            expected: self.tools.iter().cloned().collect(),
            loaded: actual.into_iter().collect(),
            missing,
            unexpected,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool_exposure::Role;
    fn spec() -> Value {
        json!({"instructions":"Review","tools":["Read","db.lookup"],"shield":[]})
    }
    fn session(role: Role, task_bound: bool) -> Session {
        Session { role, task_bound }
    }
    #[test]
    fn role_and_task_grants_follow_shared_exposure_without_authored_bypass() {
        let mut blueprint = spec();
        blueprint["delegate"] = json!([{"to":"worker","tools":["Read"]}]);
        for role in [Role::Main, Role::Sub] {
            for task_bound in [false, true] {
                let port =
                    Port::compile(&json!({}), &blueprint, session(role, task_bound)).unwrap();
                assert!(port.contains("Read"));
                assert!(!port.contains("read"));
                assert!(port.contains("plugness_read"));
                assert_eq!(port.contains("plugness_delegate"), role == Role::Main);
                assert_eq!(
                    port.contains("plugness_report_done"),
                    role == Role::Sub && task_bound
                );
                assert!(!port.contains("plugness_live_set"));
            }
        }
        for forbidden in [
            "plugness_live_set",
            "plugness_delegate",
            "plugness_report_done",
        ] {
            let mut blueprint = spec();
            blueprint["tools"] = json!([forbidden]);
            assert!(Port::compile(&json!({}), &blueprint, session(Role::Main, false)).is_err());
        }
    }
    #[test]
    fn ceilings_reject_excess_without_truncating_and_do_not_remove_derived_grants() {
        let project = json!({"limits":{"tools":["Read","db.lookup"]}});
        let port = Port::compile(&project, &spec(), session(Role::Sub, false)).unwrap();
        assert!(port.contains("plugness_status"));
        assert_eq!(
            Port::compile(
                &json!({"limits":{"tools":["Read"]}}),
                &spec(),
                session(Role::Sub, false)
            ),
            Err("tool_limit_exceeded")
        );
        let mut blueprint = spec();
        blueprint["delegate"] = json!([{"to":"worker","tools":["Write"]}]);
        assert_eq!(
            Port::compile(&project, &blueprint, session(Role::Main, false)),
            Err("tool_limit_exceeded")
        );
        for tools in [json!(["Read", "Read"]), json!(["Read*"]), json!(null)] {
            assert!(
                Port::compile(
                    &json!({"limits":{"tools":tools}}),
                    &spec(),
                    session(Role::Main, false)
                )
                .is_err()
            );
        }
    }
    #[test]
    fn loaded_comparison_is_exact_deterministic_and_rejects_malformed_reports() {
        let port = Port::compile(&json!({}), &spec(), session(Role::Main, false)).unwrap();
        let mut loaded: Vec<_> = port.tools().iter().rev().cloned().collect();
        assert!(port.compare_loaded(&loaded).unwrap().ok);
        loaded.retain(|name| name != "Read");
        loaded.push("read".into());
        loaded.push("Write".into());
        let report = port.compare_loaded(&loaded).unwrap();
        assert!(!report.ok);
        assert_eq!(report.missing, ["Read"]);
        assert_eq!(report.unexpected, ["Write", "read"]);
        assert_eq!(report.to_value()["ok"], false);
        loaded.push("Write".into());
        assert_eq!(port.compare_loaded(&loaded), Err("duplicate_loaded_tool"));
        assert_eq!(
            port.compare_loaded(&["*".into()]),
            Err("invalid_loaded_tool")
        );
        assert!(!port.compare_loaded(&[]).unwrap().ok);
    }
}
