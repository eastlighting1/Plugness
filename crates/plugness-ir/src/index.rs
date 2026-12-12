//! Snapshot-local identity/rule indexes. Positions always refer to the owned
//! snapshot, never to a frontend document or another snapshot generation.
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct SnapshotIndex {
    snapshot: Value,
    resources: BTreeMap<(String, String), usize>,
    rules: BTreeMap<(String, String, String), (usize, usize)>,
    policy_sequences: BTreeMap<String, Vec<(usize, usize)>>,
}

#[derive(Debug)]
pub struct IndexedRule<'a> {
    pub owner_kind: &'a str,
    pub owner_name: &'a str,
    pub rule: &'a Value,
}

impl SnapshotIndex {
    /// IR-39: effective Blueprint identity over its transitive named resources.
    /// Requires a semantically validated snapshot; this method grants no access.
    pub fn blueprint_hash(&self, name: &str) -> Result<String, &'static str> {
        use serde_json::json;
        let blueprint = self
            .resource("Blueprint", name)
            .ok_or("Blueprint missing")?;
        let project = self.snapshot["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["kind"] == "Project")
            .ok_or("Project missing")?;
        let root = ("Blueprint".to_owned(), name.to_owned());
        let mut seen = std::collections::BTreeSet::from([root.clone()]);
        let mut queue = vec![root.clone()];
        while let Some((kind, name)) = queue.pop() {
            let resource = self
                .resource(&kind, &name)
                .ok_or("referenced resource missing")?;
            let spec = &resource["spec"];
            let mut edges = Vec::new();
            let mut add = |kind: &str, value: &Value| -> Result<(), &'static str> {
                if !value.is_null() {
                    edges.push((
                        kind.to_owned(),
                        value.as_str().ok_or("invalid reference")?.to_owned(),
                    ));
                }
                Ok(())
            };
            match kind.as_str() {
                "Blueprint" => {
                    for (field, target) in [
                        ("check", "Check"),
                        ("budget", "Budget"),
                        ("egress", "Egress"),
                        ("knowledge", "Knowledge"),
                        ("cache", "Cache"),
                    ] {
                        add(target, &spec[field])?;
                    }
                    for (field, target) in [("policy", "Policy"), ("shield", "Shield")] {
                        if let Some(items) = spec[field].as_array() {
                            for item in items {
                                add(target, item)?;
                            }
                        }
                    }
                    for items in [&spec["delegate"], &spec["links"]["allow"]] {
                        if let Some(items) = items.as_array() {
                            for item in items {
                                add("Blueprint", &item["to"])?;
                            }
                        }
                    }
                    if let Some(secrets) = spec["secrets"].as_object() {
                        for name in secrets.keys() {
                            add("Connector", &json!(name))?;
                        }
                    }
                    if let Some(tools) = spec["tools"].as_array() {
                        for tool in tools.iter().filter_map(Value::as_str) {
                            if let Some((connector, _)) = tool.split_once('.') {
                                if self.resource("Connector", connector).is_some() {
                                    add("Connector", &json!(connector))?;
                                }
                            }
                        }
                    }
                }
                "Policy" | "Check" => {
                    if let Some(items) = spec["extensions"].as_array() {
                        for item in items {
                            add("Extension", item)?;
                        }
                    }
                }
                "Connector" => add("Extension", &spec["server"]["extension"])?,
                _ => {}
            }
            for edge in edges {
                if seen.insert(edge.clone()) {
                    queue.push(edge);
                }
            }
        }
        seen.remove(&root);
        let closure: Vec<_> = seen
            .iter()
            .map(|(kind, name)| {
                self.resource(kind, name)
                    .ok_or("referenced resource missing")
            })
            .collect::<Result<_, _>>()?;
        let mut context = serde_json::Map::new();
        if let Some(class) = blueprint["spec"]["class"].as_str() {
            context.insert(
                "class".into(),
                project["spec"]["classes"]
                    .get(class)
                    .ok_or("Class missing")?
                    .clone(),
            );
        }
        for key in ["limits", "requires"] {
            if let Some(value) = project["spec"].get(key) {
                context.insert(key.into(), value.clone());
            }
        }
        let payload = json!({"blueprint":blueprint,"closure":closure,"project":context});
        Ok(format!(
            "sha256:{}",
            crate::canonical::hash(&payload).map_err(|_| "canonical hash failed")?
        ))
    }

    /// Rebuild in memory from hash-verified canonical snapshot bytes.
    /// Integrity checks do not replace semantic validation before publication.
    pub fn from_bytes(bytes: &[u8], digest: &str) -> Result<Self, crate::snapshot::ReadError> {
        let snapshot = crate::snapshot::verify_bytes(bytes, digest)?;
        Self::build(snapshot).map_err(|_| crate::snapshot::ReadError::InvalidStructure)
    }

    fn build(snapshot: Value) -> Result<Self, &'static str> {
        let values = snapshot["resources"]
            .as_array()
            .ok_or("resources missing")?;
        let mut resources = BTreeMap::new();
        let mut rules = BTreeMap::new();
        for (resource_index, resource) in values.iter().enumerate() {
            let kind = resource["kind"].as_str().ok_or("kind missing")?;
            let name = resource["name"].as_str().ok_or("name missing")?;
            if resources
                .insert((kind.into(), name.into()), resource_index)
                .is_some()
            {
                return Err("duplicate resource identity");
            }
            let list = match kind {
                "Policy" => Some(&resource["spec"]["rules"]),
                "Project" => resource["spec"]["limits"].get("deny_rules"),
                _ => None,
            };
            if let Some(list) = list {
                for (rule_index, rule) in list
                    .as_array()
                    .ok_or("rules must be an array")?
                    .iter()
                    .enumerate()
                {
                    let id = rule["id"].as_str().ok_or("rule id missing")?;
                    if rules
                        .insert(
                            (kind.into(), name.into(), id.into()),
                            (resource_index, rule_index),
                        )
                        .is_some()
                    {
                        return Err("duplicate rule identity");
                    }
                }
            }
        }
        let project_index = values
            .iter()
            .position(|r| r["kind"] == "Project")
            .ok_or("Project missing")?;
        let protected_count = values[project_index]["spec"]["limits"]["deny_rules"]
            .as_array()
            .map_or(0, Vec::len);
        let mut policy_sequences = BTreeMap::new();
        for blueprint in values.iter().filter(|r| r["kind"] == "Blueprint") {
            let mut sequence: Vec<_> = (0..protected_count).map(|i| (project_index, i)).collect();
            if let Some(policies) = blueprint["spec"].get("policy") {
                for policy in policies.as_array().ok_or("policy must be a list")? {
                    let name = policy.as_str().ok_or("policy reference must be a string")?;
                    let index = *resources
                        .get(&("Policy".into(), name.into()))
                        .ok_or("Policy reference missing")?;
                    let count = values[index]["spec"]["rules"]
                        .as_array()
                        .ok_or("rules missing")?
                        .len();
                    sequence.extend((0..count).map(|rule| (index, rule)));
                }
            }
            policy_sequences.insert(
                blueprint["name"]
                    .as_str()
                    .ok_or("Blueprint name missing")?
                    .into(),
                sequence,
            );
        }
        Ok(Self {
            snapshot,
            resources,
            rules,
            policy_sequences,
        })
    }

    pub fn resource(&self, kind: &str, name: &str) -> Option<&Value> {
        let index = self.resources.get(&(kind.into(), name.into()))?;
        self.snapshot["resources"].get(*index)
    }

    /// RS-POLICY-29 evaluation order. This selects candidates, not decisions:
    /// condition evaluation and default-deny belong to the decision pipeline.
    pub fn policy_rules(
        &self,
        blueprint: &str,
        tool: Option<&str>,
    ) -> Option<Vec<IndexedRule<'_>>> {
        let sequence = self.policy_sequences.get(blueprint)?;
        Some(
            sequence
                .iter()
                .filter_map(|(resource, rule)| {
                    let resource = &self.snapshot["resources"][*resource];
                    let kind = resource["kind"].as_str()?;
                    let rule = if kind == "Project" {
                        &resource["spec"]["limits"]["deny_rules"][*rule]
                    } else {
                        &resource["spec"]["rules"][*rule]
                    };
                    if tool.is_some_and(|tool| rule["tool"] != tool) {
                        return None;
                    }
                    Some(IndexedRule {
                        owner_kind: kind,
                        owner_name: resource["name"].as_str()?,
                        rule,
                    })
                })
                .collect(),
        )
    }

    /// Project protected rules and Policy rules have separate namespaces.
    pub fn rule(&self, kind: &str, name: &str, id: &str) -> Option<&Value> {
        let (resource, rule) = self.rules.get(&(kind.into(), name.into(), id.into()))?;
        let resource = &self.snapshot["resources"][*resource];
        match kind {
            "Policy" => resource["spec"]["rules"].get(*rule),
            "Project" => resource["spec"]["limits"]["deny_rules"].get(*rule),
            _ => None,
        }
    }
}

#[test]
fn blueprint_hash_tracks_transitive_dependencies_and_selected_project_context() {
    use serde_json::json;
    let snapshot = json!({"resources":[
        {"kind":"Blueprint","name":"worker","spec":{"class":"small","policy":["p"]}},
        {"kind":"Policy","name":"p","spec":{"rules":[],"extensions":["guard"]}},
        {"kind":"Extension","name":"guard","spec":{"code_sha256":"a".repeat(64)}},
        {"kind":"Project","name":"main","spec":{"classes":{"small":{"model":"m"},"other":{"model":"x"}},"limits":{}}}
    ]});
    let hash = |value: Value| {
        SnapshotIndex::build(value)
            .unwrap()
            .blueprint_hash("worker")
            .unwrap()
    };
    let original = hash(snapshot.clone());
    let mut changed = snapshot.clone();
    changed["resources"][3]["spec"]["classes"]["other"]["model"] = json!("unrelated");
    assert_eq!(hash(changed), original);
    let mut changed = snapshot.clone();
    changed["resources"][2]["spec"]["code_sha256"] = json!("b".repeat(64));
    assert_ne!(hash(changed), original);
    let mut changed = snapshot;
    changed["resources"][3]["spec"]["limits"] = json!({"max_turns":4});
    assert_ne!(hash(changed), original);
}

#[test]
fn blueprint_policy_index_keeps_protected_and_declared_order() {
    use serde_json::json;
    let snapshot = json!({"irVersion":plugness_types::IR_VERSION,"resources":[
        {"kind":"Blueprint","name":"worker","spec":{"policy":["z","a"]}},
        {"kind":"Policy","name":"a","spec":{"rules":[{"id":"a","tool":"Read"}]}},
        {"kind":"Policy","name":"z","spec":{"rules":[{"id":"first","tool":"Read"},{"id":"other","tool":"Write"},{"id":"second","tool":"Read"}]}},
        {"kind":"Project","name":"main","spec":{"limits":{"deny_rules":[{"id":"protected","tool":"Read"}]}}}
    ]});
    let index = SnapshotIndex::build(snapshot.clone()).unwrap();
    let rules = index.policy_rules("worker", Some("Read")).unwrap();
    assert_eq!(
        rules
            .iter()
            .map(|r| r.rule["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["protected", "first", "second", "a"]
    );
    assert_eq!(rules[0].owner_kind, "Project");
    assert_eq!(rules[1].owner_name, "z");
    assert_eq!(index.policy_rules("worker", None).unwrap().len(), 5);
    assert!(
        index
            .policy_rules("worker", Some("Unknown"))
            .unwrap()
            .is_empty()
    );
    assert!(index.policy_rules("missing", None).is_none());
    let mut broken = snapshot;
    broken["resources"][0]["spec"]["policy"] = json!(["missing"]);
    assert!(SnapshotIndex::build(broken).is_err());
}

#[test]
fn snapshot_indexes_rebuild_without_aliasing_rule_names_or_reordering() {
    use serde_json::json;
    let snapshot = json!({"irVersion":plugness_types::IR_VERSION,"resources":[
        {"kind":"Policy","name":"main","spec":{"rules":[{"id":"z","decide":"allow"},{"id":"same","decide":"ask"}]}},
        {"kind":"Project","name":"main","spec":{"limits":{"deny_rules":[{"id":"same","decide":"deny"}]}}}
    ]});
    let read = |value: &Value| {
        SnapshotIndex::from_bytes(
            &crate::canonical::to_vec(value).unwrap(),
            &crate::canonical::hash(&value["resources"]).unwrap(),
        )
    };
    let index = read(&snapshot).unwrap();
    assert_eq!(
        index.rule("Policy", "main", "same").unwrap()["decide"],
        "ask"
    );
    assert_eq!(
        index.rule("Project", "main", "same").unwrap()["decide"],
        "deny"
    );
    assert_eq!(
        index.resource("Policy", "main").unwrap()["spec"]["rules"][0]["id"],
        "z"
    );
    assert!(index.rule("Policy", "other", "same").is_none());
    let mut duplicate = snapshot.clone();
    duplicate["resources"][0]["spec"]["rules"][0]["id"] = json!("same");
    assert!(read(&duplicate).is_err());
    let mut changed = snapshot.clone();
    changed["resources"][0]["spec"]["rules"][1]["decide"] = json!("deny");
    let next = read(&changed).unwrap();
    assert_eq!(
        next.rule("Policy", "main", "same").unwrap()["decide"],
        "deny"
    );
    assert_eq!(
        index.rule("Policy", "main", "same").unwrap()["decide"],
        "ask"
    );
}
