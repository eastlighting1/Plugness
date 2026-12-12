use plugness_ir::schema::{normalize_blueprint, resource_schema, schema_document, validate_spec};
use serde_json::{Value, json};

fn minimal() -> Value {
    json!({"instructions":"Keep exact text.\n", "tools":[]})
}
fn project() -> Value {
    json!({"domains":[{"id":"z"},{"id":"a"}], "requires":{"egress":"L1", "fence":"L2"}})
}
fn errors(value: &Value) -> Vec<(&'static str, String)> {
    validate_spec("Blueprint", "worker", value)
        .unwrap()
        .into_iter()
        .map(|e| (e.code, e.key_path))
        .collect()
}

#[test]
fn minimal_blueprint_gets_declared_and_context_defaults_only() {
    let result = normalize_blueprint("worker", &minimal(), &project()).unwrap();
    assert_eq!(
        result.value,
        json!({
            "instructions":"Keep exact text.\n", "tools":[], "class":"standard", "fence":{"fs":"workcell","net":"off","shell":"off"},
            "shield":["shield-basic"], "web":"off", "delegate":[], "links":{"allow":[],"max_depth":2}, "secrets":{},
            "requires":{"egress":"L1","fence":"L2"}, "domains":["a","z"], "on_unavailable":"reject_assignment"
        })
    );
    assert!(result.default_paths.contains(&"spec.class".into()));
    assert!(result.default_paths.contains(&"spec.domains".into()));
    assert!(result.value.get("policy").is_none()); // Pack-provided means no invented default.
    let repeated = normalize_blueprint("worker", &result.value, &project()).unwrap();
    assert_eq!(repeated.value, result.value);
    assert!(repeated.default_paths.is_empty());
}

#[test]
fn unknown_fields_are_rejected_at_every_object_depth() {
    for (parent, unknown) in [
        ("", "use"),
        ("fence", "network"),
        ("links", "from"),
        ("shared", "write_root"),
        ("requires", "host"),
    ] {
        let mut value = minimal();
        if parent.is_empty() {
            value[unknown] = json!(true);
        } else {
            value[parent] = json!({unknown:true});
        }
        assert!(
            errors(&value)
                .iter()
                .any(|(code, path)| *code == "PLG-3104" && path.ends_with(unknown))
        );
    }
    let mut value = minimal();
    value["delegate"] = json!([{"to":"child","tools":[],"unknown":true}]);
    assert!(errors(&value).contains(&("PLG-3104", "spec.delegate[child].unknown".into())));
}

#[test]
fn required_type_enum_and_boundary_errors_are_distinct() {
    assert!(errors(&json!({})).contains(&("PLG-3105", "spec.instructions".into())));
    let mut value = minimal();
    value["tools"] = json!("Read");
    value["web"] = json!("sometimes");
    value["purpose"] = json!("");
    let result = errors(&value);
    for (code, path) in [
        ("PLG-3106", "spec.tools"),
        ("PLG-3111", "spec.web"),
        ("PLG-3107", "spec.purpose"),
    ] {
        assert!(result.contains(&(code, path.into())));
    }
    let mut value = minimal();
    for length in [1, 65536] {
        value["instructions"] = json!("a".repeat(length));
        assert!(errors(&value).is_empty());
    }
    value["instructions"] = json!("가".repeat(21846)); // 65538 UTF-8 bytes, fewer characters.
    assert!(errors(&value).contains(&("PLG-3107", "spec.instructions".into())));
    value["instructions"] = json!("a");
    value["tools"] = (0..256).map(|i| json!(format!("tool{i}"))).collect();
    assert!(errors(&value).is_empty());
    value["tools"].as_array_mut().unwrap().push(json!("extra"));
    assert!(errors(&value).contains(&("PLG-3107", "spec.tools".into())));
}

#[test]
fn fence_paths_and_shared_path_follow_conditional_presence() {
    let mut value = minimal();
    for fence in [
        json!({"fs":"paths"}),
        json!({"fs":"workcell","paths":["src"]}),
        json!({"paths":["src"]}),
    ] {
        value["fence"] = fence;
        assert!(errors(&value).contains(&("PLG-3114", "spec.fence.paths".into())));
    }
    value["fence"] = json!({"fs":"paths","paths":[]});
    assert!(errors(&value).contains(&("PLG-3107", "spec.fence.paths".into())));
    value["fence"] = json!({"fs":"paths","paths":["src/"]});
    value["shared"] = json!({});
    assert!(errors(&value).contains(&("PLG-3114", "spec.shared.path".into())));
    value["shared"] = json!({"path":"shared/"});
    let normalized = normalize_blueprint("worker", &value, &project()).unwrap();
    assert_eq!(normalized.value["fence"]["paths"], json!(["src"]));
    assert_eq!(
        normalized.value["shared"],
        json!({"path":"shared","write_subdir":"worker"})
    );
    for segment in [".", "..", "sub/path", "NUL.txt", "trailing."] {
        value["shared"]["notes"] = json!(segment);
        assert!(errors(&value).contains(&("PLG-3107", "spec.shared.notes".into())));
    }
}

#[test]
fn sets_sort_but_policy_order_is_preserved() {
    let mut value = minimal();
    value["tools"] = json!(["Write", "Read"]);
    value["policy"] = json!(["z", "a"]);
    value["delegate"] = json!([{"to":"z","tools":["Write","Read"]},{"to":"a","tools":[]}]);
    let normalized = normalize_blueprint("worker", &value, &project()).unwrap();
    assert_eq!(normalized.value["tools"], json!(["Read", "Write"]));
    assert_eq!(normalized.value["policy"], json!(["z", "a"]));
    assert_eq!(normalized.value["delegate"][0]["to"], "a");
    assert!(
        normalized
            .default_paths
            .contains(&"spec.delegate[a].task_types".into())
    );
    value["policy"] = json!(["a", "a"]);
    assert!(errors(&value).contains(&("PLG-3107", "spec.policy[1]".into())));
    value["policy"] = json!([]);
    value["delegate"] = json!([{"to":"z","tools":[]},{"to":"z","tools":["Read"]}]);
    assert!(errors(&value).contains(&("PLG-3110", "spec.delegate[z]".into())));
    value["delegate"] = json!([{"to":"worker","tools":[]}]);
    assert!(errors(&value).contains(&("PLG-3107", "spec.delegate[worker].to".into())));
}

#[test]
fn duplicate_paths_are_checked_after_normalization() {
    let mut value = minimal();
    value["fence"] = json!({"fs":"paths", "paths":["src","src/"]});
    assert!(errors(&value).is_empty());
    let errors = normalize_blueprint("worker", &value, &project()).unwrap_err();
    assert!(errors.iter().any(|e| e.code == "PLG-3110"));
}

#[test]
fn schema_export_uses_the_same_defaults_and_live_annotations() {
    let schema = schema_document("Blueprint").unwrap();
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["properties"]["fence"]["additionalProperties"], false);
    assert_eq!(schema["properties"]["class"]["default"], "standard");
    assert_eq!(schema["properties"]["web"]["x-plugness-merge"], "stricter");
    assert_eq!(
        schema["properties"]["links"]["properties"]["max_depth"]["x-plugness-apply"],
        "P1"
    );
    assert_eq!(
        schema["properties"]["secrets"]["additionalProperties"],
        false
    );
    assert!(resource_schema("NotAResource").is_none());
    assert!(validate_spec("NotAResource", "x", &json!({})).is_err());
    assert!(schema_document("NotAResource").is_err());
}
