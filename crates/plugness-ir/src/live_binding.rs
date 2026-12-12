//! Bind Live overrides to explicit start resources. This does not authenticate
//! a snapshot, authorize approvals, compute tightening, or schedule apply points.
use crate::schema::{self, Schema};
use plugness_types::Name;
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Resource<'a> {
    pub kind: &'a str,
    pub name: &'a str,
    /// Caller-captured normalized start spec; missing values are not defaulted.
    pub spec: &'a Value,
}
struct Start {
    schema: Schema,
    spec: Value,
}
pub struct Catalog {
    resources: BTreeMap<String, Start>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub key: String,
    pub start: Value,
    pub proposed: Value,
    pub grade: &'static str,
    pub apply: &'static str,
    pub merge: Option<&'static str>,
}
impl Binding {
    /// Resolve only declared directions. Generic `stricter` is not enough to
    /// infer an order from arbitrary enum strings or a resource's field name.
    pub fn merge_kind(&self) -> Result<crate::live_merge::MergeKind, &'static str> {
        use crate::live_merge::MergeKind;
        match (self.grade, self.merge) {
            ("free", None) => Ok(MergeKind::Free),
            ("approval", Some("min")) => {
                let (resource, path) = self.key.split_once(':').ok_or("invalid_live_key")?;
                let (kind, _) = resource.split_once('/').ok_or("invalid_live_key")?;
                match (kind, path) {
                    ("Budget", "spec.limits") => Ok(MergeKind::ApprovalMinUsdMap),
                    (
                        "Budget",
                        "spec.limits.session_usd"
                        | "spec.limits.task_usd"
                        | "spec.limits.domain_usd"
                        | "spec.limits.day_usd",
                    ) => Ok(MergeKind::ApprovalMinUsd),
                    _ => Err("undeclared_approval_direction"),
                }
            }
            ("approval", None) => Ok(MergeKind::Approval),
            ("tighten", Some("intersect")) => Ok(MergeKind::Intersect),
            ("tighten", Some("union")) => Ok(MergeKind::Union),
            ("tighten", Some("min")) => Ok(MergeKind::Min),
            ("tighten", Some("max")) => Ok(MergeKind::Max),
            ("tighten", Some("stricter")) => {
                let (resource, path) = self.key.split_once(':').ok_or("invalid_live_key")?;
                let (kind, _) = resource.split_once('/').ok_or("invalid_live_key")?;
                match (kind, path) {
                    ("Blueprint", "spec.web") => {
                        Ok(MergeKind::EnumOrder(vec!["on".into(), "off".into()]))
                    }
                    ("Shield", "spec.on_flag") => Ok(MergeKind::EnumOrder(vec![
                        "mark".into(),
                        "ask".into(),
                        "deny".into(),
                    ])),
                    ("Policy", "spec.rules") => Ok(MergeKind::StricterPolicy),
                    _ => Err("undeclared_strictness"),
                }
            }
            _ => Err("immutable_field"),
        }
    }
}
impl Catalog {
    /// Stable start-inventory identity, not authentication of that inventory.
    pub(crate) fn runtime_identity(&self) -> Result<String, &'static str> {
        let values = self
            .resources
            .iter()
            .map(|(key, start)| (key.clone(), start.spec.clone()))
            .collect::<serde_json::Map<_, _>>();
        crate::canonical::hash(&Value::Object(values)).map_err(|_| "invalid_catalog_identity")
    }
    /// Materialize canonical P2 ancestor paths from start-schema leaf paths.
    /// Parent and leaf override representations therefore yield equal state.
    pub(crate) fn runtime_p2_values(
        &self,
        values: &BTreeMap<String, Value>,
    ) -> Result<BTreeMap<String, Value>, &'static str> {
        self.bind(values)?;
        let mut result = BTreeMap::new();
        for (resource, start) in &self.resources {
            let prefix = format!("{resource}:");
            let overrides = values
                .iter()
                .filter_map(|(key, value)| {
                    key.strip_prefix(&prefix)
                        .map(|path| (path.to_owned(), value.clone()))
                })
                .collect();
            let candidate = start
                .schema
                .apply_live_values(&start.spec, &overrides)
                .map_err(|_| "invalid_effective_values")?;
            for leaf in start
                .schema
                .leaf_paths(&start.spec)
                .map_err(|_| "invalid_start_spec")?
            {
                let segments = crate::key_path::parse(&leaf).map_err(|_| "invalid_live_key")?;
                for length in 1..=segments.len() {
                    let path = crate::key_path::render(&segments[..length])
                        .map_err(|_| "invalid_live_key")?;
                    if start
                        .schema
                        .live_field_at_path(&start.spec, &path)
                        .is_ok_and(|field| field.apply == "P2")
                    {
                        let value = start
                            .schema
                            .value_at_path(&candidate, &path)
                            .ok_or("missing_effective_value")?;
                        result.insert(format!("{resource}:{path}"), value.clone());
                        break;
                    }
                }
            }
            if result.len() > 10_000 {
                return Err("p2_key_limit");
            }
        }
        Ok(result)
    }
    /// Compute supported scalar/set overrides after validating both scopes.
    /// Policy rules need the decision evaluator and cause an explicit error here.
    /// This result does not prove snapshot or approval authenticity.
    pub fn effective_values(
        &self,
        domain: &BTreeMap<String, Value>,
        session: &BTreeMap<String, Value>,
    ) -> Result<BTreeMap<String, crate::live_merge::Outcome>, &'static str> {
        let domain_bindings = self.bind(domain)?;
        let session_bindings = self.bind(session)?;
        let mut selected: BTreeMap<String, Binding> = domain_bindings
            .into_iter()
            .map(|binding| (binding.key.clone(), binding))
            .collect();
        selected.extend(
            session_bindings
                .into_iter()
                .map(|binding| (binding.key.clone(), binding)),
        );
        let outcomes: BTreeMap<String, crate::live_merge::Outcome> = selected
            .into_iter()
            .map(|(key, binding)| {
                let kind = binding.merge_kind()?;
                let outcome = crate::live_merge::effective(
                    &kind,
                    &binding.start,
                    domain.get(&key),
                    session.get(&key),
                )
                .map_err(|_| "live_merge_failed")?;
                Ok((key, outcome))
            })
            .collect::<Result<_, &'static str>>()?;
        let effective = outcomes
            .iter()
            .map(|(key, outcome)| (key.clone(), outcome.value.clone()))
            .collect();
        self.validate_combined(&effective)?;
        Ok(outcomes)
    }
    pub fn compile(resources: &[Resource<'_>]) -> Result<Self, &'static str> {
        if resources.len() > crate::document::MAX_RESOURCES {
            return Err("resource_limit");
        }
        let mut compiled = BTreeMap::new();
        for resource in resources {
            resource
                .name
                .parse::<Name>()
                .map_err(|_| "invalid_resource_name")?;
            let schema = schema::resource_schema(resource.kind).ok_or("unknown_resource_kind")?;
            if !schema::validate_spec(resource.kind, resource.name, resource.spec)
                .map_err(|_| "unknown_resource_kind")?
                .is_empty()
            {
                return Err("invalid_start_spec");
            }
            let key = format!("{}/{}", resource.kind, resource.name);
            if compiled
                .insert(
                    key,
                    Start {
                        schema,
                        spec: resource.spec.clone(),
                    },
                )
                .is_some()
            {
                return Err("duplicate_resource");
            }
        }
        Ok(Self {
            resources: compiled,
        })
    }

    /// Validates every proposal, including Domain values shadowed by sessions.
    /// Reserved controls require their separate control schema and are refused.
    pub fn bind(&self, values: &BTreeMap<String, Value>) -> Result<Vec<Binding>, &'static str> {
        if values.len() > 10_000 {
            return Err("live_key_limit");
        }
        let mut bindings = Vec::new();
        for (key, proposed) in values {
            if key.starts_with("control.") {
                return Err("control_schema_required");
            }
            let (resource, path) = key.split_once(':').ok_or("invalid_live_key")?;
            let start = self.resources.get(resource).ok_or("unknown_resource")?;
            let field = start
                .schema
                .validate_live_value(&start.spec, path, proposed)
                .map_err(|error| match error {
                    schema::LiveFieldError::InvalidPath => "invalid_live_key",
                    schema::LiveFieldError::UnknownPath => "schema_invalid",
                    schema::LiveFieldError::MissingStart => "no_start_value",
                    schema::LiveFieldError::Immutable => "immutable_field",
                    schema::LiveFieldError::AncestorConstraint => "ancestor_constraint",
                    schema::LiveFieldError::InvalidValue(_) => "schema_invalid",
                    schema::LiveFieldError::ConflictingPaths { .. } => "conflicting_live_paths",
                })?;
            let value = start
                .schema
                .value_at_path(&start.spec, path)
                .ok_or("no_start_value")?;
            bindings.push(Binding {
                key: key.clone(),
                start: value.clone(),
                proposed: proposed.clone(),
                grade: field.grade,
                apply: field.apply,
                merge: field.merge,
            });
        }
        self.validate_combined(values)?;
        Ok(bindings)
    }

    fn validate_combined(&self, values: &BTreeMap<String, Value>) -> Result<(), &'static str> {
        let mut grouped: BTreeMap<&str, BTreeMap<String, Value>> = BTreeMap::new();
        for (key, value) in values {
            let (resource, path) = key.split_once(':').ok_or("invalid_live_key")?;
            grouped
                .entry(resource)
                .or_default()
                .insert(path.to_owned(), value.clone());
        }
        for (resource, values) in grouped {
            let start = self.resources.get(resource).ok_or("unknown_resource")?;
            let candidate = start
                .schema
                .apply_live_values(&start.spec, &values)
                .map_err(|error| match error {
                    schema::LiveFieldError::ConflictingPaths { .. } => "conflicting_live_paths",
                    _ => "schema_invalid",
                })?;
            let (kind, name) = resource.split_once('/').ok_or("unknown_resource")?;
            if !schema::validate_spec(kind, name, &candidate)
                .map_err(|_| "unknown_resource_kind")?
                .is_empty()
            {
                return Err("schema_invalid");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn combined_shield_thresholds_enforce_cross_field_constraints() {
        let spec = json!({"input":{"classifier":{"flag_threshold":400,"block_threshold":800}}});
        let catalog = Catalog::compile(&[resource("Shield", "main", &spec)]).unwrap();
        let flag = "Shield/main:spec.input.classifier.flag_threshold";
        let block = "Shield/main:spec.input.classifier.block_threshold";
        assert_eq!(
            catalog.bind(&proposal(flag, json!(900))).unwrap_err(),
            "schema_invalid"
        );
        assert!(catalog.bind(&proposal(flag, json!(700))).is_ok());
        assert!(catalog.bind(&proposal(block, json!(600))).is_ok());
        let invalid = BTreeMap::from([(flag.into(), json!(700)), (block.into(), json!(600))]);
        assert_eq!(catalog.bind(&invalid).unwrap_err(), "schema_invalid");

        let valid = BTreeMap::from([(flag.into(), json!(300)), (block.into(), json!(500))]);
        assert_eq!(catalog.bind(&valid).unwrap().len(), 2);
        let effective = catalog.effective_values(&valid, &BTreeMap::new()).unwrap();
        assert_eq!(effective[flag].value, json!(300));
        assert_eq!(effective[block].value, json!(500));
    }

    #[test]
    fn effective_values_revalidate_combined_scopes_after_session_selection() {
        let spec = json!({"input":{"classifier":{"flag_threshold":400,"block_threshold":800}}});
        let catalog = Catalog::compile(&[resource("Shield", "main", &spec)]).unwrap();
        let flag = "Shield/main:spec.input.classifier.flag_threshold";
        let block = "Shield/main:spec.input.classifier.block_threshold";
        // Each scope is valid against start; session replacement of flag alone
        // breaks the relationship to the Domain's lower block threshold.
        let domain = BTreeMap::from([(flag.into(), json!(100)), (block.into(), json!(200))]);
        let session = proposal(flag, json!(300));
        assert!(catalog.bind(&domain).is_ok());
        assert!(catalog.bind(&session).is_ok());
        assert_eq!(
            catalog.effective_values(&domain, &session).unwrap_err(),
            "schema_invalid"
        );
        let valid_session = proposal(flag, json!(150));
        let effective = catalog.effective_values(&domain, &valid_session).unwrap();
        assert_eq!(effective[flag].value, json!(150));
        assert_eq!(effective[block].value, json!(200));
    }

    #[test]
    fn overlapping_parent_and_child_overrides_are_rejected_within_and_across_scopes() {
        let spec = json!({"instructions":"Work", "tools":["Read"], "delegate":[{"to":"child", "tools":["Read"]}]});
        let catalog = Catalog::compile(&[resource("Blueprint", "main", &spec)]).unwrap();
        let parent = "Blueprint/main:spec.delegate";
        let child = "Blueprint/main:spec.delegate[child].tools";
        let parent_values = proposal(parent, spec["delegate"].clone());
        let child_values = proposal(child, json!([]));
        assert!(catalog.bind(&parent_values).is_ok());
        assert!(catalog.bind(&child_values).is_ok());
        let mut overlapping = parent_values.clone();
        overlapping.extend(child_values.clone());
        assert_eq!(
            catalog.bind(&overlapping).unwrap_err(),
            "conflicting_live_paths"
        );
        assert_eq!(
            catalog
                .effective_values(&parent_values, &child_values)
                .unwrap_err(),
            "conflicting_live_paths"
        );
    }

    #[test]
    fn effective_scopes_use_session_precedence_after_both_validate() {
        let spec = json!({"allow":["docs.example.com"],"max_response_bytes":1024});
        let catalog = Catalog::compile(&[resource("Egress", "web", &spec)]).unwrap();
        let key = "Egress/web:spec.max_response_bytes";
        let domain = proposal(key, json!(100));
        let session = proposal(key, json!(500));
        assert_eq!(
            catalog.effective_values(&domain, &session).unwrap()[key].value,
            json!(500)
        );
        assert_eq!(
            catalog
                .effective_values(&domain, &proposal(key, json!(2048)))
                .unwrap()[key]
                .value,
            json!(1024)
        );
        assert_eq!(
            catalog
                .effective_values(&proposal(key, json!("invalid")), &session)
                .unwrap_err(),
            "schema_invalid"
        );
        assert!(
            catalog
                .effective_values(&BTreeMap::new(), &BTreeMap::new())
                .unwrap()
                .is_empty()
        );
    }

    fn resource<'a>(kind: &'a str, name: &'a str, spec: &'a Value) -> Resource<'a> {
        Resource { kind, name, spec }
    }

    fn proposal(key: &str, value: Value) -> BTreeMap<String, Value> {
        BTreeMap::from([(key.to_owned(), value)])
    }

    #[test]
    fn binds_explicit_start_values_with_field_annotations_without_merging() {
        let spec = json!({"allow": ["docs.example.com"], "max_response_bytes": 1024});
        let catalog = Catalog::compile(&[resource("Egress", "web", &spec)]).unwrap();
        let proposals = BTreeMap::from([
            ("Egress/web:spec.allow".into(), json!(["other.example.com"])),
            ("Egress/web:spec.max_response_bytes".into(), json!(2048)),
        ]);
        let bindings = catalog.bind(&proposals).unwrap();
        assert_eq!(bindings.len(), 2);
        assert_eq!(
            bindings[0],
            Binding {
                key: "Egress/web:spec.allow".into(),
                start: json!(["docs.example.com"]),
                proposed: json!(["other.example.com"]),
                grade: "tighten",
                apply: "P1",
                merge: Some("intersect"),
            }
        );
        assert_eq!(
            bindings[1],
            Binding {
                key: "Egress/web:spec.max_response_bytes".into(),
                start: json!(1024),
                proposed: json!(2048),
                grade: "tighten",
                apply: "P1",
                merge: Some("min"),
            }
        );
    }

    #[test]
    fn rejects_unknown_resources_fields_types_and_immutable_fields() {
        let spec =
            json!({"allow": ["docs.example.com"], "requires": "L1", "max_response_bytes": 1024});
        let catalog = Catalog::compile(&[resource("Egress", "web", &spec)]).unwrap();
        for (key, value, expected) in [
            ("Unknown/web:spec.allow", json!([]), "unknown_resource"),
            ("Egress/missing:spec.allow", json!([]), "unknown_resource"),
            ("Egress/web:spec.missing", json!(true), "schema_invalid"),
            (
                "Egress/web:spec.allow",
                json!("docs.example.com"),
                "schema_invalid",
            ),
            (
                "Egress/web:spec.max_response_bytes",
                json!(0),
                "schema_invalid",
            ),
            ("Egress/web:spec.requires", json!("L2"), "immutable_field"),
            ("control.pause", json!(true), "control_schema_required"),
        ] {
            assert_eq!(
                catalog.bind(&proposal(key, value)).unwrap_err(),
                expected,
                "{key}"
            );
        }
        assert!(matches!(
            Catalog::compile(&[resource("Unknown", "web", &spec)]),
            Err("unknown_resource_kind")
        ));
        assert!(matches!(
            Catalog::compile(&[resource("Egress", "../web", &spec)]),
            Err("invalid_resource_name")
        ));
    }

    #[test]
    fn policy_children_do_not_inherit_parent_live_permission() {
        let spec = json!({"rules": [{"id": "read", "tool": "Read", "decide": "allow"}]});
        let catalog = Catalog::compile(&[resource("Policy", "main", &spec)]).unwrap();
        let whole = catalog
            .bind(&proposal("Policy/main:spec.rules", spec["rules"].clone()))
            .unwrap();
        assert_eq!(whole[0].merge, Some("stricter"));
        assert_eq!(whole[0].grade, "tighten");
        assert_eq!(
            catalog
                .bind(&proposal("Policy/main:spec.rules[0].decide", json!("deny")))
                .unwrap_err(),
            "immutable_field"
        );
    }

    #[test]
    fn duplicate_resources_and_absent_optional_start_values_are_not_inferred() {
        let spec = json!({"allow": []});
        assert!(matches!(
            Catalog::compile(&[
                resource("Egress", "web", &spec),
                resource("Egress", "web", &spec),
            ]),
            Err("duplicate_resource")
        ));
        let catalog = Catalog::compile(&[resource("Egress", "web", &spec)]).unwrap();
        assert_eq!(
            catalog
                .bind(&proposal("Egress/web:spec.max_response_bytes", json!(1024)))
                .unwrap_err(),
            "no_start_value"
        );
        assert!(catalog.bind(&BTreeMap::new()).unwrap().is_empty());
    }

    #[test]
    fn strictness_resolution_uses_explicit_resource_field_orders() {
        use crate::live_merge::MergeKind;
        // Public bindings are structural proposals, not authorization tokens.
        let mut binding = Binding {
            key: "Blueprint/main:spec.web".into(),
            start: json!("on"),
            proposed: json!("off"),
            grade: "tighten",
            apply: "P1",
            merge: Some("stricter"),
        };
        assert_eq!(
            binding.merge_kind().unwrap(),
            MergeKind::EnumOrder(vec!["on".into(), "off".into()])
        );
        binding.key = "Shield/main:spec.on_flag".into();
        binding.start = json!("mark");
        binding.proposed = json!("deny");
        assert_eq!(
            binding.merge_kind().unwrap(),
            MergeKind::EnumOrder(vec!["mark".into(), "ask".into(), "deny".into()])
        );
        binding.key = "Policy/main:spec.rules".into();
        assert_eq!(binding.merge_kind().unwrap(), MergeKind::StricterPolicy);
        for key in [
            "Egress/main:spec.web",
            "Blueprint/main:spec.on_flag",
            "Shield/main:spec.unknown",
        ] {
            binding.key = key.into();
            assert_eq!(binding.merge_kind().unwrap_err(), "undeclared_strictness");
        }
    }
}
