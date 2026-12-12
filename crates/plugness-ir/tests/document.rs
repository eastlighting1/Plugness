use plugness_ir::document::{MAX_IR_BYTES, parse, schema_errors, structural_errors};
use serde_json::{Value, json};

fn document() -> Value {
    json!({"irVersion":"plugness.dev/ir/v1alpha1", "frontend": {"name":"ir", "version":"0.1.0", "binarySha256":"a".repeat(64)}, "inputs":[], "resources":[{"kind":"Project", "name":"demo", "spec":{}}]})
}

#[test]
fn unpaired_utf16_escapes_keep_the_canonical_error_class() {
    for raw in [r#"{"x":"\ud800"}"#,r#"{"x":"\udfff"}"#,r#"{"x":"\ud800\u0061"}"#,r#"{"\ud800":1}"#] {
        assert_eq!(parse(raw.as_bytes()).unwrap_err().code,"PLG-8001", "{raw}");
    }
    assert_eq!(parse(br#"{"x":"\ud83d\ude00"}"#).unwrap()["x"],"😀");
    assert_eq!(parse(br#"{"x":"\\ud800"}"#).unwrap()["x"],r"\ud800");
    assert_eq!(parse(br#"{"x":"\uZZZZ"}"#).unwrap_err().code,"PLG-3002");
}

#[test]
fn frontend_normalization_preserves_source_and_adds_valid_default_origins() {
    let mut input = document();
    input["frontend"]["name"] = json!("yaml");
    input["inputs"] = json!([{"path":"plugness.yaml","sha256":"b".repeat(64)}]);
    input["resources"][0]["spec"] =
        json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}});
    input["resources"][0]["origin"] =
        json!({"spec":{"layer":"project","source":"plugness.yaml","line":1,"column":1}});
    let output = plugness_ir::document::normalize(&input).unwrap();
    assert!(schema_errors(&output.value).is_empty());
    assert_eq!(
        output.value["resources"][0]["origin"]["spec"]["source"],
        "plugness.yaml"
    );
    assert_eq!(
        output.value["resources"][0]["origin"]["spec.domains[default].paths"]["layer"],
        "default"
    );
    assert_eq!(
        plugness_ir::document::normalize(&output.value)
            .unwrap()
            .value,
        output.value
    );
}

#[test]
fn provided_origin_records_are_checked_even_for_direct_ir() {
    let mut input = document();
    input["resources"][0]["origin"] = json!({"spec":{"layer":"project","source":"config.json"}});
    assert!(!schema_errors(&input).iter().any(|e| e.code == "PLG-3112"));
    input["resources"][0]["origin"] = json!({"spec..tools":{"layer":"project","source":"../outside","line":0},"metadata":{"layer":"default","source":"wrong"}});
    let errors = schema_errors(&input);
    for suffix in [
        "origin[\"spec..tools\"]",
        "origin[\"spec..tools\"].source",
        "origin[\"spec..tools\"].line",
        "origin[\"metadata\"]",
        "origin[\"metadata\"].source",
    ] {
        assert!(
            errors
                .iter()
                .any(|e| e.code == "PLG-3112" && e.path.ends_with(suffix)),
            "{suffix}"
        );
    }
}

#[test]
fn document_normalization_orders_resources_and_is_idempotent() {
    let mut input = document();
    input["resources"][0]["spec"] = json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"model-1","max_turns":20}}});
    input["resources"].as_array_mut().unwrap().extend([
        json!({"kind":"Cache","name":"z","spec":{"task_types":["review"],"ttl":"60s"}}),
        json!({"kind":"Cache","name":"a","spec":{"task_types":["review"]}}),
    ]);
    let output = plugness_ir::document::normalize(&input).unwrap();
    assert_eq!(output.value["resources"][0]["name"], "a");
    assert_eq!(output.value["resources"][1]["spec"]["ttl"], "1m");
    assert_eq!(output.value["resources"][2]["kind"], "Project");
    assert_eq!(input["resources"][0]["kind"], "Project");
    assert_eq!(
        output.value["resources"][0]["origin"]["spec.ttl"],
        json!({"layer":"default","source":"plugness:default"})
    );
    let direct =
        plugness_ir::document::normalize_direct_ir(&input, &"config.json".parse().unwrap())
            .unwrap();
    assert_eq!(
        direct.value["resources"][0]["origin"]["spec"],
        json!({"layer":"project","source":"config.json"})
    );
    assert_eq!(
        direct.value["resources"][0]["origin"]["spec.ttl"]["layer"],
        "default"
    );
    assert_eq!(
        plugness_ir::document::normalize_direct_ir(&direct.value, &"other.json".parse().unwrap())
            .unwrap()
            .value,
        direct.value
    );
    assert!(
        output
            .defaults
            .iter()
            .any(|r| r.name == "a" && r.paths.contains(&"spec.ttl".into()))
    );
    assert_eq!(
        plugness_ir::document::normalize(&output.value)
            .unwrap()
            .value,
        output.value
    );
    input["resources"][1]["spec"]["ttl"] = json!("0s");
    assert!(plugness_ir::document::normalize(&input).is_err());
}

#[test]
fn direct_ir_partial_origin_map_cannot_hide_unattributed_values() {
    let mut input = document();
    input["resources"][0]["spec"] = json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"model-1","max_turns":20}}});
    input["resources"][0]["origin"] =
        json!({"spec.domains":{"layer":"project","source":"config.json"}});
    let source = "config.json".parse().unwrap();
    let errors = plugness_ir::document::normalize_direct_ir(&input, &source).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.code == "PLG-3112" && e.path == "resources[0].spec.classes.standard.model")
    );
    input["resources"][0]["origin"]["spec.classes"] =
        json!({"layer":"project","source":"config.json"});
    assert!(plugness_ir::document::normalize_direct_ir(&input, &source).is_ok());
    input["resources"][0]["origin"] = json!({});
    assert!(plugness_ir::document::normalize_direct_ir(&input, &source).is_err());
}
fn codes(value: &Value) -> Vec<&'static str> {
    structural_errors(value)
        .into_iter()
        .map(|e| e.code)
        .collect()
}

#[test]
fn document_schema_checks_each_resource_without_stopping_at_first_error() {
    let mut value = document();
    value["resources"].as_array_mut().unwrap().extend([
        json!({"kind":"Check","name":"check","spec":{}}),
        json!({"kind":"Cache","name":"cache","spec":{"task_types":["review"],"ttl":"0s"}}),
        json!({"kind":"Connector","name":"db","spec":{"type":"unknown"}}),
    ]);
    assert!(structural_errors(&value).is_empty());
    let errors = schema_errors(&value);
    assert!(errors.iter().any(|e| e.path == "resources[1].spec"));
    assert!(
        errors
            .iter()
            .any(|e| e.path == "resources[2].spec.ttl" && e.code == "PLG-3107")
    );
    assert!(
        errors
            .iter()
            .any(|e| e.path == "resources[3].spec.type" && e.code == "PLG-3111")
    );
    value["resources"][1]["kind"] = json!("Unknown");
    assert!(schema_errors(&value).iter().any(|e| e.code == "PLG-3103"));
}

#[test]
fn direct_ir_structure_is_only_a_preliminary_check() {
    let value = document();
    assert!(structural_errors(&value).is_empty());
    assert_eq!(parse(&serde_json::to_vec(&value).unwrap()).unwrap(), value);
}
#[test]
fn duplicate_json_keys_are_not_overwritten() {
    for text in [
        r#"{"spec":{"allow":false,"allow":true}}"#,
        r#"{"x":1,"\u0078":2}"#,
    ] {
        assert_eq!(parse(text.as_bytes()).unwrap_err().code, "PLG-3002");
    }
    assert!(parse(br#"{"first":{"x":1},"second":{"x":2}}"#).is_ok());
}
#[test]
fn parsing_checks_bytes_depth_encoding_and_trailing_content() {
    let nested = |n| format!("{}0{}", "[".repeat(n), "]".repeat(n));
    assert!(parse(nested(32).as_bytes()).is_ok());
    assert_eq!(parse(nested(33).as_bytes()).unwrap_err().code, "PLG-3003");
    assert!(parse(format!("\"{}\"", "[".repeat(100)).as_bytes()).is_ok());
    let mut exact = vec![b' '; MAX_IR_BYTES];
    exact[0] = b'0';
    assert!(parse(&exact).is_ok());
    exact.push(b' ');
    assert_eq!(parse(&exact).unwrap_err().code, "PLG-3003");
    for bytes in [&b"\xff"[..], &b"{} {}"[..], &br#""\ud800""#[..]] {
        assert!(parse(bytes).is_err());
    }
}
#[test]
fn schema_stage_collects_independent_structural_failures() {
    let mut value = document();
    value["irVersion"] = json!("plugness.dev/ir/v9");
    value["extra"] = json!(true);
    value["resources"][0]["name"] = json!("-bad");
    value["resources"][0]["spec"] = json!({"a": null, "b": 1.25});
    let result = codes(&value);
    for expected in ["PLG-3001", "PLG-3002", "PLG-3108", "PLG-3005", "PLG-3004"] {
        assert!(result.contains(&expected));
    }
}
#[test]
fn kinds_have_separate_names_but_project_is_unique() {
    let mut value = document();
    value["resources"].as_array_mut().unwrap().extend([
        json!({"kind":"Policy", "name":"same", "spec":{}}),
        json!({"kind":"Check", "name":"same", "spec":{}}),
    ]);
    assert!(structural_errors(&value).is_empty());
    value["resources"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"Policy", "name":"same", "spec":{}}));
    assert!(codes(&value).contains(&"PLG-3109"));
    value["resources"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"Project", "name":"other", "spec":{}}));
    assert!(codes(&value).contains(&"PLG-3113"));
    value["resources"] = json!([]);
    assert!(codes(&value).contains(&"PLG-3113"));
}
#[test]
fn frontend_requires_inputs_origins_and_exact_metadata() {
    let mut value = document();
    value["frontend"]["name"] = json!("yaml");
    assert!(codes(&value).contains(&"PLG-3112"));
    assert!(codes(&value).contains(&"PLG-3107"));
    value["resources"][0]["origin"] =
        json!({"spec": {"layer":"project", "source":"plugness.yaml"}});
    value["inputs"] = json!([{"path":"plugness.yaml", "sha256":"b".repeat(64)}]);
    assert!(structural_errors(&value).is_empty());
    value["frontend"]["extra"] = json!(true);
    assert!(codes(&value).contains(&"PLG-3101"));
}
#[test]
fn input_paths_must_be_unique_ordered_and_local() {
    let mut value = document();
    for path in [
        "../secret",
        "C:/secret",
        "https://example.org/file",
        "plugness:pack/test@0",
        "plugness:pack/Test@1",
    ] {
        value["inputs"] = json!([{"path":path, "sha256":"b".repeat(64)}]);
        assert!(codes(&value).contains(&"PLG-3107"), "accepted {path}");
    }
    value["inputs"] = json!([{"path":"plugness:pack/test@1", "sha256":"b".repeat(64)}]);
    assert!(structural_errors(&value).is_empty());
    value["inputs"] =
        json!([{"path":"z", "sha256":"b".repeat(64)}, {"path":"a", "sha256":"b".repeat(64)}]);
    assert!(codes(&value).contains(&"PLG-3107"));
    value["inputs"][1]["path"] = json!("z");
    assert!(codes(&value).contains(&"PLG-3110"));
}
