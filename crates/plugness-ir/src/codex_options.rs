//! Pure requests extracted from normalized Blueprints, not host guarantees.
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Options {
    pub blueprint: String,
    pub fence: Value,
    pub tools: Vec<String>,
    /// Referenced Egress spec is retained so different network policies cannot
    /// silently share one generated configuration.
    pub egress: Option<Value>,
    pub sandbox_mode: Option<&'static str>,
    pub pending: Vec<&'static str>,
}
#[derive(Debug, Clone)]
pub struct Report {
    pub blueprints: Vec<Options>,
    /// Equality only of the extracted Fence/tool/Egress requests, not proof
    /// that all Blueprint or session settings can share a configuration.
    pub shared: bool,
}

/// Input must already have passed normalization and semantic validation.
/// This boundary rechecks the selected resource shapes and references that it
/// consumes; it neither supplies new defaults nor authorizes host execution.
pub fn assess(document: &Value, selection: Option<&str>) -> Result<Report, &'static str> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let mut selected = BTreeMap::new();
    let mut egresses = BTreeMap::new();
    for resource in resources {
        if resource["kind"] == "Egress" {
            let name = resource["name"].as_str().ok_or("Egress name missing")?;
            if egresses.insert(name, &resource["spec"]).is_some() {
                return Err("duplicate Egress identity");
            }
        }
        if resource["kind"] != "Blueprint" {
            continue;
        }
        let name = resource["name"].as_str().ok_or("Blueprint name missing")?;
        if name.parse::<plugness_types::Name>().is_err() {
            return Err("invalid Blueprint name");
        }
        if selection.is_some_and(|selected| selected != name) {
            continue;
        }
        if selected.insert(name, &resource["spec"]).is_some() {
            return Err("duplicate Blueprint identity");
        }
    }
    if selected.is_empty() {
        return Err("Blueprint missing");
    }
    let mut blueprints = Vec::new();
    for (name, spec) in selected {
        if !crate::schema::validate_spec("Blueprint", name, spec)
            .map_err(|_| "Blueprint schema unavailable")?
            .is_empty()
        {
            return Err("invalid Blueprint spec");
        }
        let fence = spec
            .get("fence")
            .filter(|value| value.is_object())
            .ok_or("normalized Fence missing")?;
        let fs = fence["fs"].as_str().ok_or("normalized Fence fs missing")?;
        let net = fence["net"]
            .as_str()
            .ok_or("normalized Fence net missing")?;
        let shell = fence["shell"]
            .as_str()
            .ok_or("normalized Fence shell missing")?;
        let tools = spec["tools"]
            .as_array()
            .ok_or("tools missing")?
            .iter()
            .map(|tool| tool.as_str().map(str::to_owned).ok_or("invalid tool"))
            .collect::<Result<Vec<_>, _>>()?;
        let mut tools = tools;
        tools.sort();
        let mut pending = vec![
            "codex_blueprint_tool_mapping_unavailable",
            "codex_shell_enforcement_unverified",
            "codex_filesystem_enforcement_unverified",
        ];
        let sandbox_mode = match fs {
            "read_only" => Some("read-only"),
            "workcell" => {
                pending.push("codex_workcell_root_binding_unavailable");
                Some("workspace-write")
            }
            "paths" => {
                pending.push("codex_fence_paths_mapping_unavailable");
                None
            }
            _ => return Err("invalid Fence fs"),
        };
        if !["off", "on"].contains(&shell) {
            return Err("invalid Fence shell");
        }
        match net {
            "off" => pending.push("codex_network_off_enforcement_unverified"),
            "egress" => pending.push("codex_egress_mapping_unavailable"),
            _ => return Err("invalid Fence net"),
        }
        let egress = if let Some(reference) = spec.get("egress") {
            let reference = reference.as_str().ok_or("invalid Egress reference")?;
            let value = *egresses
                .get(reference)
                .ok_or("Egress reference unresolved")?;
            if !crate::schema::validate_spec("Egress", reference, value)
                .map_err(|_| "Egress schema unavailable")?
                .is_empty()
            {
                return Err("invalid Egress spec");
            }
            Some(value.clone())
        } else if net == "egress" {
            return Err("Egress reference missing");
        } else {
            None
        };
        pending.sort();
        blueprints.push(Options {
            blueprint: name.into(),
            fence: fence.clone(),
            tools,
            egress,
            sandbox_mode,
            pending,
        });
    }
    let first = &blueprints[0];
    let shared = blueprints.iter().all(|row| {
        row.fence == first.fence && row.tools == first.tools && row.egress == first.egress
    });
    Ok(Report { blueprints, shared })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn blueprint(name: &str, fs: &str) -> Value {
        json!({"kind":"Blueprint","name":name,"spec":{"instructions":"work","tools":["Read"],"fence":{"fs":fs,"net":"off","shell":"off"}}})
    }
    #[test]
    fn readonly_mapping_is_deterministic_and_retains_unproven_controls() {
        let document = json!({"resources":[blueprint("worker", "read_only")]});
        let report = assess(&document, None).unwrap();
        assert!(report.shared);
        let row = &report.blueprints[0];
        assert_eq!(row.sandbox_mode, Some("read-only"));
        assert_eq!(row.fence, document["resources"][0]["spec"]["fence"]);
        assert_eq!(row.tools, ["Read"]);
        assert!(
            row.pending
                .contains(&"codex_network_off_enforcement_unverified")
        );
        assert!(row.pending.contains(&"codex_shell_enforcement_unverified"));
    }
    #[test]
    fn consumes_core_defaults_without_inventing_project_fence_inheritance() {
        let raw = json!({"instructions":"work","tools":[]});
        let spec = crate::schema::normalize_blueprint(
            "worker",
            &raw,
            &json!({"domains":[{"id":"default"}]}),
        )
        .unwrap()
        .value;
        let document = json!({"resources":[{"kind":"Blueprint","name":"worker","spec":spec}]});
        let report = assess(&document, None).unwrap();
        assert_eq!(
            report.blueprints[0].fence,
            json!({"fs":"workcell","net":"off","shell":"off"})
        );
        assert_eq!(report.blueprints[0].sandbox_mode, Some("workspace-write"));
        assert!(
            report.blueprints[0]
                .pending
                .contains(&"codex_workcell_root_binding_unavailable")
        );
        assert!(
            assess(
                &json!({"resources":[{"kind":"Blueprint","name":"worker","spec":raw}]}),
                None
            )
            .is_err()
        );
    }
    #[test]
    fn heterogeneous_requests_are_not_silently_combined_and_selection_is_exact() {
        let document =
            json!({"resources":[blueprint("z", "workcell"),blueprint("a", "read_only")]});
        let report = assess(&document, None).unwrap();
        assert!(!report.shared);
        assert_eq!(
            report
                .blueprints
                .iter()
                .map(|row| row.blueprint.as_str())
                .collect::<Vec<_>>(),
            ["a", "z"]
        );
        assert_eq!(
            assess(&document, Some("z")).unwrap().blueprints[0].sandbox_mode,
            Some("workspace-write")
        );
        assert!(assess(&document, Some("missing")).is_err());
        let mut same_fs = document.clone();
        same_fs["resources"][0]["spec"]["fence"]["fs"] = json!("read_only");
        same_fs["resources"][0]["spec"]["tools"] = json!([]);
        assert!(!assess(&same_fs, None).unwrap().shared);
    }
    #[test]
    fn paths_are_preserved_without_inventing_a_wider_sandbox() {
        let mut bp = blueprint("worker", "paths");
        bp["spec"]["fence"]["paths"] = json!(["src"]);
        let report = assess(&json!({"resources":[bp]}), None).unwrap();
        assert_eq!(report.blueprints[0].sandbox_mode, None);
        assert_eq!(report.blueprints[0].fence["paths"], json!(["src"]));
    }
    #[test]
    fn egress_reference_is_resolved_and_missing_or_bad_input_is_rejected() {
        let mut bp = blueprint("worker", "read_only");
        bp["spec"]["fence"]["net"] = json!("egress");
        bp["spec"]["egress"] = json!("network");
        let mut document =
            json!({"resources":[bp,{"kind":"Egress","name":"network","spec":{"allow":[]}}]});
        let report = assess(&document, None).unwrap();
        assert_eq!(report.blueprints[0].egress, Some(json!({"allow":[]})));
        document["resources"].as_array_mut().unwrap().pop();
        assert!(assess(&document, None).is_err());
        document["resources"][0]["spec"]["fence"]["fs"] = json!("workspace");
        assert!(assess(&document, None).is_err());
        assert!(assess(&json!({"resources":[]}), None).is_err());
    }
}
