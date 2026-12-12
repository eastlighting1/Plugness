use super::*;
use plugness_types::parameters::defaults;
use serde_json::json;

pub(super) fn schema() -> Schema {
    object(vec![
        field("purpose", string(1, 512)),
        field("handle", scalar(Scalar::Handle)),
        required(
            "instructions",
            bytes(1, defaults::BLUEPRINT_INSTRUCTIONS_MAX_BYTES),
        ),
        field(
            "class",
            scalar(Scalar::Name)
                .default(json!(defaults::BLUEPRINT_CLASS))
                .live("approval", "P2", None),
        ),
        required("tools", set(scalar(Scalar::Tool), 256)),
        field(
            "fence",
            object(vec![
                field(
                    "fs",
                    enumeration(&["read_only", "workcell", "paths"])
                        .default(json!(defaults::BLUEPRINT_FENCE_FS)),
                ),
                field(
                    "paths",
                    array(scalar(Scalar::Path), 1, usize::MAX, Unique::Value, true),
                ),
                field(
                    "net",
                    enumeration(&["off", "egress"]).default(json!(defaults::BLUEPRINT_FENCE_NET)),
                ),
                field(
                    "shell",
                    enumeration(&["on", "off"]).default(json!(defaults::BLUEPRINT_FENCE_SHELL)),
                ),
            ])
            .default(json!({})),
        ),
        field(
            "policy",
            array(scalar(Scalar::Name), 0, usize::MAX, Unique::Value, false),
        ),
        field(
            "shield",
            set(scalar(Scalar::Name), usize::MAX).default(json!(defaults::BLUEPRINT_SHIELDS)),
        ),
        field("check", scalar(Scalar::Name)),
        field("budget", scalar(Scalar::Name)),
        field("egress", scalar(Scalar::Name)),
        field(
            "web",
            enumeration(&["on", "off"])
                .default(json!(defaults::BLUEPRINT_WEB))
                .live("tighten", "P1", Some("stricter")),
        ),
        field(
            "delegate",
            array(
                object(vec![
                    required("to", scalar(Scalar::Name)),
                    required(
                        "tools",
                        set(scalar(Scalar::Tool), usize::MAX).live(
                            "tighten",
                            "P1",
                            Some("intersect"),
                        ),
                    ),
                    field(
                        "task_types",
                        set(scalar(Scalar::TaskType), usize::MAX).default(json!([])),
                    ),
                ]),
                0,
                usize::MAX,
                Unique::Key("to"),
                true,
            )
            .default(json!([]))
            .live("tighten", "P1", Some("intersect")),
        ),
        field(
            "links",
            object(vec![
                field(
                    "allow",
                    array(
                        object(vec![required("to", scalar(Scalar::Name))]),
                        0,
                        usize::MAX,
                        Unique::Key("to"),
                        true,
                    )
                    .default(json!([]))
                    .live("tighten", "P1", Some("intersect")),
                ),
                field(
                    "max_depth",
                    integer(1, 16)
                        .default(json!(defaults::BLUEPRINT_LINK_DEPTH))
                        .live("tighten", "P1", Some("min")),
                ),
            ])
            .default(json!({})),
        ),
        field(
            "secrets",
            map(Scalar::Name, set(scalar(Scalar::Secret), usize::MAX)).default(json!({})),
        ),
        field(
            "shared",
            object(vec![
                required("path", scalar(Scalar::Path)),
                field("write_subdir", scalar(Scalar::Segment)),
                field("notes", scalar(Scalar::Segment)),
            ]),
        ),
        field("knowledge", scalar(Scalar::Name)),
        field("cache", scalar(Scalar::Name)),
        field(
            "requires",
            object(vec![
                field("egress", scalar(Scalar::Level)),
                field("fence", scalar(Scalar::Level)),
                field("policy", scalar(Scalar::Level)),
            ])
            .default(json!({})),
        ),
        field("domains", set(scalar(Scalar::Domain), usize::MAX)),
        field(
            "on_unavailable",
            enumeration(&["reject_assignment", "warn"])
                .default(json!(defaults::BLUEPRINT_ON_UNAVAILABLE)),
        ),
    ])
}

pub(super) fn conditions(name: &str, spec: &Value, errors: &mut Vec<SchemaError>) {
    if let Some(fence) = spec.get("fence").and_then(Value::as_object) {
        let paths = fence
            .get("fs")
            .and_then(Value::as_str)
            .unwrap_or("workcell")
            == "paths";
        if paths != fence.contains_key("paths") {
            errors.push(SchemaError::new("PLG-3114", "spec.fence.paths"));
        }
    }
    if spec.get("shared").is_some_and(Value::is_object) && spec["shared"].get("path").is_none() {
        // The conditional parent governs presence, not a globally required field.
        errors.retain(|e| !(e.code == "PLG-3105" && e.key_path == "spec.shared.path"));
        errors.push(SchemaError::new("PLG-3114", "spec.shared.path"));
    }
    if let Some(entries) = spec.get("delegate").and_then(Value::as_array) {
        for entry in entries {
            if entry.get("to").and_then(Value::as_str) == Some(name) {
                errors.push(SchemaError::new(
                    "PLG-3107",
                    format!("spec.delegate[{name}].to"),
                ));
            }
        }
    }
    // Required egress references are CHK-6010, intentionally deferred to stage 6.
}

pub(super) fn normalize(
    name: &str,
    spec: &Value,
    project: &Value,
) -> Result<NormalizedSpec, Vec<SchemaError>> {
    if name.parse::<plugness_types::Name>().is_err() {
        return Err(vec![SchemaError::new("PLG-3108", "name")]);
    }
    let mut result = schema().normalize(spec)?;
    if result.value.get("domains").is_none() {
        let Some(domains) = project.get("domains").and_then(Value::as_array) else {
            return Err(vec![SchemaError::new("PLG-3105", "Project.spec.domains")]);
        };
        if domains.is_empty()
            || domains.iter().any(|d| {
                !d.get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| Scalar::Domain.valid(id))
            })
        {
            return Err(vec![SchemaError::new("PLG-3107", "Project.spec.domains")]);
        }
        result.value["domains"] = domains.iter().map(|d| d["id"].clone()).collect();
        result.default_paths.push("spec.domains".into());
    }
    for key in ["egress", "fence", "policy"] {
        if result.value["requires"].get(key).is_none() {
            if let Some(value) = project.get("requires").and_then(|r| r.get(key)) {
                if !value.as_str().is_some_and(|v| Scalar::Level.valid(v)) {
                    return Err(vec![SchemaError::new(
                        "PLG-3107",
                        format!("Project.spec.requires.{key}"),
                    )]);
                }
                result.value["requires"][key] = value.clone();
                result.default_paths.push(format!("spec.requires.{key}"));
            }
        }
    }
    if let Some(shared) = result
        .value
        .get_mut("shared")
        .and_then(Value::as_object_mut)
    {
        if !shared.contains_key("write_subdir") {
            shared.insert("write_subdir".into(), json!(name));
            result.default_paths.push("spec.shared.write_subdir".into());
        }
    }
    // Normalize the context-derived sets as well. No policy default is invented:
    // a pack-provided policy must already be present in the IR.
    let normalized = schema().normalize(&result.value)?;
    result.value = normalized.value;
    result.default_paths.extend(normalized.default_paths);
    result.default_paths.sort();
    result.default_paths.dedup();
    Ok(result)
}
