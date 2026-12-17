//! IF-MCP-03/04 exposure projection over a Blueprint and explicit session facts.
//! This does not authenticate a session or execute the decision pipeline. The
//! runtime must obtain role/task binding from trusted session state, and enforce
//! the resulting grants again at call time (including calls by tool name).
use serde_json::Value;
use std::collections::BTreeSet;

/// The MCP tools of Annex C 5.1, never operator operations. `plugness_control`
/// exists only where `Project.spec.control.issuers` names `main_agent`.
pub const MCP_TOOLS: [&str; 13] = [
    "plugness_accept",
    "plugness_cancel",
    "plugness_collect",
    "plugness_control",
    "plugness_delegate",
    "plugness_hub_send",
    "plugness_knowledge_search",
    "plugness_link",
    "plugness_note_append",
    "plugness_read",
    "plugness_report_done",
    "plugness_request_changes",
    "plugness_status",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Main,
    Sub,
}

#[derive(Debug, Clone, Copy)]
pub struct Session {
    pub role: Role,
    pub task_bound: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    Always,
    Main,
    /// Annex C lists task binding and the Sub-agent caller role together.
    /// A task-run executor uses this role even without delegated ancestry.
    /// Binding a Main coordinator to a task alone does not grant report_done.
    TaskBoundSub,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub tool: &'static str,
    pub condition: Condition,
}

/// A plan has no session identity. Keep role/task-dependent grants separate;
/// do not present the union as the tools of a fabricated current session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    pub grants: Vec<Grant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exposure {
    pub plugness_tools: Vec<String>,
    pub effective_tools: Vec<String>,
}

pub struct BlueprintExposure {
    declared_tools: BTreeSet<String>,
    knowledge: bool,
    delegation: bool,
    shared: bool,
    links: bool,
    control: bool,
}

impl BlueprintExposure {
    /// Validate the Blueprint spec's shape before deriving presence conditions.
    /// Referenced resource existence and other semantic checks remain the
    /// configuration validator's responsibility.
    pub fn from_spec(spec: &Value) -> Result<Self, &'static str> {
        let schema =
            crate::schema::resource_schema("Blueprint").ok_or("Blueprint schema unavailable")?;
        if !schema.validate(spec).is_empty() {
            return Err("invalid Blueprint spec");
        }
        let declared_tools: BTreeSet<String> = spec["tools"]
            .as_array()
            .ok_or("Blueprint tools missing")?
            .iter()
            .map(|value| value.as_str().map(str::to_owned).ok_or("invalid tool"))
            .collect::<Result<_, _>>()?;
        if declared_tools
            .iter()
            .any(|tool| tool.contains(['*', '?', '[', ']', '{', '}']))
        {
            return Err("Blueprint tools must be explicit names");
        }
        Ok(Self {
            declared_tools,
            knowledge: spec.get("knowledge").is_some(),
            delegation: spec["delegate"]
                .as_array()
                .is_some_and(|items| !items.is_empty()),
            shared: spec.get("shared").is_some(),
            links: spec["links"]["allow"]
                .as_array()
                .is_some_and(|items| !items.is_empty()),
            control: false,
        })
    }
    /// A Main may send control commands to its own Sub-agents when the Project
    /// names `main_agent` as an issuer.
    pub fn with_project(mut self, project: &Value) -> Self {
        self.control = project["control"]["issuers"]
            .as_array()
            .is_some_and(|issuers| issuers.iter().any(|issuer| issuer == "main_agent"));
        self
    }
    /// The same, for a compiled document that holds the Project resource.
    pub fn with_document(self, document: &Value) -> Self {
        let project = document["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|resource| resource["kind"] == "Project")
            .map(|resource| resource["spec"].clone())
            .unwrap_or(Value::Null);
        self.with_project(&project)
    }

    pub fn plan_inventory(&self) -> Inventory {
        let mut grants = vec![
            Grant {
                tool: "plugness_read",
                condition: Condition::Always,
            },
            Grant {
                tool: "plugness_status",
                condition: Condition::Always,
            },
            Grant {
                tool: "plugness_hub_send",
                condition: Condition::Always,
            },
            Grant {
                tool: "plugness_report_done",
                condition: Condition::TaskBoundSub,
            },
        ];
        if self.knowledge {
            grants.push(Grant {
                tool: "plugness_knowledge_search",
                condition: Condition::Always,
            });
        }
        if self.shared {
            grants.push(Grant {
                tool: "plugness_note_append",
                condition: Condition::Always,
            });
        }
        if self.links {
            grants.push(Grant {
                tool: "plugness_link",
                condition: Condition::Always,
            });
        }
        if self.delegation {
            grants.extend(
                [
                    "plugness_delegate",
                    "plugness_collect",
                    "plugness_accept",
                    "plugness_request_changes",
                    "plugness_cancel",
                ]
                .map(|tool| Grant {
                    tool,
                    condition: Condition::Main,
                }),
            );
        }
        if self.delegation && self.control {
            grants.push(Grant {
                tool: "plugness_control",
                condition: Condition::Main,
            });
        }
        grants.sort_by_key(|grant| grant.tool);
        Inventory { grants }
    }

    pub fn for_session(&self, session: Session) -> Exposure {
        let plugness_tools: Vec<String> = self
            .plan_inventory()
            .grants
            .into_iter()
            .filter(|grant| match grant.condition {
                Condition::Always => true,
                Condition::Main => session.role == Role::Main,
                Condition::TaskBoundSub => session.role == Role::Sub && session.task_bound,
            })
            .map(|grant| grant.tool.to_owned())
            .collect();
        // An author-written MCP name is not an exposure grant. Preserve all
        // ordinary tools, but derive these names only from the table.
        let mut effective_tools: BTreeSet<String> = self
            .declared_tools
            .iter()
            .filter(|tool| !MCP_TOOLS.contains(&tool.as_str()))
            .cloned()
            .collect();
        effective_tools.extend(plugness_tools.iter().cloned());
        Exposure {
            plugness_tools,
            effective_tools: effective_tools.into_iter().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec(knowledge: bool, delegation: bool, shared: bool) -> Value {
        let mut spec = json!({"instructions":"Review","tools":["Read","db.lookup"],"shield":[]});
        if knowledge {
            spec["knowledge"] = json!("docs");
        }
        if delegation {
            spec["delegate"] = json!([{"to":"worker","tools":["Read"]}]);
        }
        if shared {
            spec["shared"] = json!({"path":"shared"});
        }
        spec
    }

    #[test]
    fn every_exposure_condition_requires_its_blueprint_and_session_evidence() {
        for knowledge in [false, true] {
            for delegation in [false, true] {
                for shared in [false, true] {
                    let input = spec(knowledge, delegation, shared);
                    let before = input.clone();
                    let blueprint = BlueprintExposure::from_spec(&input).unwrap();
                    for role in [Role::Main, Role::Sub] {
                        for task_bound in [false, true] {
                            let exposure = blueprint.for_session(Session { role, task_bound });
                            let has =
                                |name| exposure.plugness_tools.iter().any(|tool| tool == name);
                            for name in ["plugness_read", "plugness_status", "plugness_hub_send"] {
                                assert!(has(name));
                            }
                            assert_eq!(has("plugness_knowledge_search"), knowledge);
                            assert_eq!(has("plugness_note_append"), shared);
                            for name in [
                                "plugness_delegate",
                                "plugness_collect",
                                "plugness_accept",
                                "plugness_request_changes",
                                "plugness_cancel",
                            ] {
                                assert_eq!(has(name), delegation && role == Role::Main);
                            }
                            assert_eq!(
                                has("plugness_report_done"),
                                task_bound && role == Role::Sub
                            );
                            assert!(
                                exposure
                                    .plugness_tools
                                    .windows(2)
                                    .all(|pair| pair[0] < pair[1])
                            );
                            assert!(
                                exposure
                                    .effective_tools
                                    .windows(2)
                                    .all(|pair| pair[0] < pair[1])
                            );
                            assert!(exposure.effective_tools.iter().any(|tool| tool == "Read"));
                            assert!(
                                exposure
                                    .effective_tools
                                    .iter()
                                    .any(|tool| tool == "db.lookup")
                            );
                            assert!(
                                exposure
                                    .plugness_tools
                                    .iter()
                                    .all(|tool| MCP_TOOLS.contains(&tool.as_str()))
                            );
                        }
                    }
                    assert_eq!(input, before);
                }
            }
        }
    }

    #[test]
    fn authored_names_cannot_grant_unlisted_mcp_tools_and_plan_retains_conditions() {
        let mut input = spec(false, false, false);
        input["tools"] = json!(MCP_TOOLS);
        let blueprint = BlueprintExposure::from_spec(&input).unwrap();
        let exposure = blueprint.for_session(Session {
            role: Role::Sub,
            task_bound: false,
        });
        assert_eq!(exposure.effective_tools, exposure.plugness_tools);
        assert_eq!(
            exposure.plugness_tools,
            ["plugness_hub_send", "plugness_read", "plugness_status"]
        );
        let inventory = BlueprintExposure::from_spec(&spec(true, true, true))
            .unwrap()
            .plan_inventory();
        assert_eq!(inventory.grants.len(), 11);
        assert_eq!(
            inventory
                .grants
                .iter()
                .filter(|grant| grant.condition == Condition::Always)
                .count(),
            5
        );
        assert_eq!(
            inventory
                .grants
                .iter()
                .filter(|grant| grant.condition == Condition::Main)
                .count(),
            5
        );
        assert_eq!(
            inventory
                .grants
                .iter()
                .filter(|grant| grant.condition == Condition::TaskBoundSub)
                .count(),
            1
        );
    }

    #[test]
    fn absent_and_empty_delegate_are_equivalent_but_invalid_presence_is_rejected() {
        let baseline = spec(false, false, false);
        let mut empty = baseline.clone();
        empty["delegate"] = json!([]);
        assert_eq!(
            BlueprintExposure::from_spec(&baseline)
                .unwrap()
                .plan_inventory(),
            BlueprintExposure::from_spec(&empty)
                .unwrap()
                .plan_inventory()
        );
        for (field, value) in [
            ("knowledge", Value::Null),
            ("delegate", json!({})),
            ("shared", json!({})),
            ("tools", json!(["*"])),
        ] {
            let mut invalid = baseline.clone();
            invalid[field] = value;
            assert!(BlueprintExposure::from_spec(&invalid).is_err(), "{field}");
        }
    }
}
