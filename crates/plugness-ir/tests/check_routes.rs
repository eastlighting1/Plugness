use plugness_ir::schema::{normalize_spec, validate_spec};
use serde_json::{Value, json};

#[test]
fn origin_selector_normalization_follows_declared_paths_only() {
    let project = plugness_ir::schema::resource_schema("Project").unwrap();
    assert_eq!(
        project
            .normalize_origin_path(&json!({}), "spec.domains[default].paths[src/]")
            .unwrap(),
        "spec.domains[default].paths[src]"
    );
    let check = plugness_ir::schema::resource_schema("Check").unwrap();
    assert_eq!(
        check
            .normalize_origin_path(&json!({}), "spec.commands[0].run[1]")
            .unwrap(),
        "spec.commands[0].run[1]"
    );
    assert_eq!(
        check
            .normalize_origin_path(&json!({}), "spec.schema.const.required[0]")
            .unwrap(),
        "spec.schema.const.required[0]"
    );
    assert!(
        project
            .normalize_origin_path(&json!({}), "spec.unknown[x]")
            .is_err()
    );
}

#[test]
fn origin_leaf_paths_distinguish_ordered_commands_and_keyed_sets() {
    let check = plugness_ir::schema::resource_schema("Check").unwrap();
    let paths = check
        .leaf_paths(&json!({"commands":[{"id":"build","run":["echo","ok"],"ok_exit":[0,2]}]}))
        .unwrap();
    assert!(paths.contains(&"spec.commands[0].id".into()));
    assert!(paths.contains(&"spec.commands[0].run[1]".into()));
    assert!(paths.contains(&"spec.commands[0].ok_exit[2]".into()));
    assert!(!paths.contains(&"spec.commands[build].id".into()));
    let knowledge = plugness_ir::schema::resource_schema("Knowledge").unwrap();
    let paths = knowledge
        .leaf_paths(&json!({"sources":[{"id":"docs","paths":["docs/**"]}]}))
        .unwrap();
    assert!(paths.contains(&"spec.sources[docs].id".into()));
    let routes = plugness_ir::schema::resource_schema("Routes").unwrap();
    assert_eq!(routes.leaf_paths(&json!({})).unwrap(), ["spec"]);
}

#[test]
fn schema_origin_paths_treat_required_as_set_only_in_schema_nodes() {
    let schema = plugness_ir::schema::resource_schema("Check").unwrap();
    let paths = schema.leaf_paths(&json!({"schema":{"required":["my field","a"],"properties":{"nested":{"required":["z"]}},"const":{"required":["z","a"]},"anyOf":[{"required":["b"]}]}})).unwrap();
    for path in [
        "spec.schema.required[\"my field\"]",
        "spec.schema.required[a]",
        "spec.schema.properties.nested.required[z]",
        "spec.schema.const.required[0]",
        "spec.schema.const.required[1]",
        "spec.schema.anyOf[0].required[b]",
    ] {
        assert!(paths.contains(&path.to_owned()), "{path}");
    }
}

#[test]
fn provenance_coverage_uses_path_segments_and_includes_empty_values() {
    let schema = plugness_ir::schema::resource_schema("Policy").unwrap();
    let value = json!({"rules":[{"id":"r","tool":"Read","decide":"allow","match":{"path":{"glob":["src/**","docs/**"]}}}],"extensions":[]});
    let leaves = schema.leaf_paths(&value).unwrap();
    assert!(leaves.contains(&"spec.rules[0].match.path.glob[1]".into()));
    let missing = plugness_ir::origin::uncovered_paths(
        &leaves,
        &json!({"spec.rules":{},"spec.extension":{}}),
    );
    assert_eq!(missing, ["spec.extensions"]);
    assert!(plugness_ir::origin::uncovered_paths(&leaves, &json!({"spec":{}})).is_empty());
    assert_eq!(
        plugness_ir::origin::uncovered_paths(&leaves, &json!({})).len(),
        leaves.len()
    );
}

#[test]
fn provenance_rejects_nonexistent_indices_and_set_members() {
    let schema = plugness_ir::schema::resource_schema("Check").unwrap();
    let leaves = schema
        .leaf_paths(&json!({"commands":[{"id":"build","run":["echo"],"ok_exit":[0,2]}]}))
        .unwrap();
    let origins = json!({"spec.commands[0]":{},"spec.commands[1]":{},"spec.commands[0].ok_exit[1]":{},"spec.commands[0].ok_exit[2]":{},"spec.commands[00]":{}});
    let invalid = plugness_ir::origin::nonexistent_paths(&leaves, &origins);
    assert_eq!(invalid.len(), 3);
    assert!(invalid.contains(&"spec.commands[1]".into()));
    assert!(invalid.contains(&"spec.commands[00]".into()));
    assert!(invalid.contains(&"spec.commands[0].ok_exit[1]".into()));
}

fn errors(kind: &str, value: &Value) -> Vec<plugness_ir::schema::SchemaError> {
    validate_spec(kind, "sample", value).unwrap()
}

#[test]
fn check_schema_vocabulary_and_data_normalization() {
    let input = json!({"schema":{"type":"object","required":["z","a"],"properties":{"a":true},"const":{"required":["z","a"]}}});
    let output = normalize_spec("Check", "sample", &input, &json!({})).unwrap();
    assert_eq!(output.value["schema"]["required"], json!(["a", "z"]));
    assert_eq!(
        output.value["schema"]["const"]["required"],
        json!(["z", "a"])
    );
    assert_eq!(output.value["commands"], json!([]));
    assert_eq!(
        output.value["no_progress"],
        json!({"same_call":3,"idle_turns":4})
    );
    assert_eq!(
        normalize_spec("Check", "sample", &output.value, &json!({}))
            .unwrap()
            .value,
        output.value
    );
    for keyword in ["$ref", "$defs", "$schema", "format"] {
        assert!(
            errors("Check", &json!({"schema":{keyword:"x"}}))
                .iter()
                .any(|e| e.code == "PLG-3107" && e.key_path == format!("spec.schema.{keyword}"))
        );
    }
    assert!(
        errors("Check", &json!({"schema":{"minimum":0.5}}))
            .iter()
            .any(|e| e.code == "PLG-3004")
    );
    assert!(
        errors("Check", &json!({"schema":{"required":["a","a"]}}))
            .iter()
            .any(|e| e.code == "PLG-3110" && e.key_path == "spec.schema.required[a]")
    );
}

#[test]
fn check_schema_byte_and_depth_boundaries() {
    let overhead = serde_json::to_vec(&json!({"description":""}))
        .unwrap()
        .len();
    for (size, valid) in [(65536, true), (65537, false)] {
        let schema = json!({"description":"x".repeat(size - overhead)});
        assert_eq!(errors("Check", &json!({"schema":schema})).is_empty(), valid);
    }
    for (depth, valid) in [(16, true), (17, false)] {
        let mut schema = json!({});
        for _ in 1..depth {
            schema = json!({"not":schema});
        }
        assert_eq!(errors("Check", &json!({"schema":schema})).is_empty(), valid);
    }
}

#[test]
fn check_command_order_and_duplicate_diagnostics() {
    assert!(!errors("Check", &json!({})).is_empty());
    let input = json!({"commands":[{"id":"z","run":["echo","x","x"]},{"id":"a","run":["true"]}]});
    let output = normalize_spec("Check", "sample", &input, &json!({}))
        .unwrap()
        .value;
    assert_eq!(output["commands"][0]["id"], "z");
    assert_eq!(output["commands"][0]["run"], json!(["echo", "x", "x"]));
    assert_eq!(output["commands"][0]["timeout"], "5m");
    assert!(
        errors(
            "Check",
            &json!({"commands":[{"id":"x","run":["a"]},{"id":"x","run":["b"]}]})
        )
        .iter()
        .any(|e| e.code == "PLG-3107" && e.key_path == "spec.commands[1].id")
    );
}

#[test]
fn routes_preserve_optional_parents_and_enforce_conditions() {
    assert_eq!(
        normalize_spec("Routes", "sample", &json!({}), &json!({}))
            .unwrap()
            .value,
        json!({})
    );
    assert!(!errors("Routes", &json!({"intent":{"classify":{"enabled":true}}})).is_empty());
    assert!(
        errors(
            "Routes",
            &json!({"intent":{"classify":{"enabled":true,"choices":["worker"]}}})
        )
        .is_empty()
    );
    for (from, cross, valid) in [
        ("*@*", false, true),
        ("worker@one", false, false),
        ("worker@one", true, true),
        ("worker@two", false, true),
    ] {
        let input = json!({"hub":{"routes":[{"id":"r","from":from,"to":"worker@two","cross_domain":cross}]}});
        assert_eq!(errors("Routes", &input).is_empty(), valid);
        if valid {
            let output = normalize_spec("Routes", "sample", &input, &json!({}))
                .unwrap()
                .value;
            assert_eq!(output["hub"]["queue_limit"], 1000);
            assert_eq!(
                output["hub"]["routes"][0]["types"],
                json!([
                    "amend", "assign", "cancel", "progress", "question", "submit"
                ])
            );
        }
    }
}
