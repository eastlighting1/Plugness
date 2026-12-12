use plugness_ir::schema::{normalize_spec, schema_document, validate_spec};
use serde_json::{Value, json};

fn normalize(kind: &str, value: &Value) -> Value {
    normalize_spec(kind, "sample", value, &json!({}))
        .unwrap()
        .value
}
fn has(kind: &str, value: &Value, code: &str, path: &str) -> bool {
    validate_spec(kind, "sample", value)
        .unwrap()
        .iter()
        .any(|e| e.code == code && e.key_path == path)
}

#[test]
fn shield_patterns_have_exact_defaults_and_no_disable_secret_scan_field() {
    let input = json!({"output":{"pii":{"patterns":[{"id":"private","regex":"secret"}]}},"input":{"patterns":[{"id":"instruction","regex":"[iI]gnore","action":"flag"}]}});
    let result = normalize_spec("Shield", "sample", &input, &json!({})).unwrap();
    assert_eq!(result.value["on_flag"], "mark");
    assert_eq!(
        result.value["input"]["patterns"][0]["applies_to"],
        json!(["agent_message", "retrieval", "tool_result", "user"])
    );
    assert_eq!(
        result.value["input"]["allowed_mime"],
        json!(["application/json", "text/markdown", "text/plain"])
    );
    assert_eq!(
        result.value["output"]["pii"]["patterns"][0]["label"],
        "private"
    );
    assert!(
        result
            .default_paths
            .contains(&"spec.output.pii.patterns[private].label".into())
    );
    assert!(
        !result.value["input"]
            .as_object()
            .unwrap()
            .contains_key("classifier")
    );
    assert_eq!(normalize("Shield", &result.value), result.value);
    assert!(has(
        "Shield",
        &json!({"output":{"secret_scan":false}}),
        "PLG-3104",
        "spec.output.secret_scan"
    ));
}

#[test]
fn shield_checks_threshold_order_regex_dialect_and_mime_grammar() {
    assert!(has(
        "Shield",
        &json!({"input":{"classifier":{"flag_threshold":500,"block_threshold":499}}}),
        "PLG-3115",
        "spec.input.classifier.block_threshold"
    ));
    assert!(!has(
        "Shield",
        &json!({"input":{"classifier":{"flag_threshold":500,"block_threshold":500}}}),
        "PLG-3115",
        "spec.input.classifier.block_threshold"
    ));
    assert!(has(
        "Shield",
        &json!({"input":{"patterns":[{"id":"a","regex":"(?i)bad","action":"flag"}]}}),
        "PLG-3107",
        "spec.input.patterns[a].regex"
    ));
    assert!(has(
        "Shield",
        &json!({"input":{"allowed_mime":["text/Plain"]}}),
        "PLG-3107",
        "spec.input.allowed_mime[text/Plain]"
    ));
    assert!(has(
        "Shield",
        &json!({"output":{"pii":{"patterns":[{"id":"a","regex":"x"},{"id":"a","regex":"y"}]}}}),
        "PLG-3110",
        "spec.output.pii.patterns[a]"
    ));
}

#[test]
fn operations_defaults_and_live_annotations_keep_lease_immutable() {
    let result = normalize("Operations", &json!({}));
    assert_eq!(
        result["dispatch"],
        json!({"max_concurrent":4,"lease":"10m","heartbeat":"1m","policies":[]})
    );
    assert_eq!(
        result["scale"]["retries"],
        json!({"max":3,"backoff_base":"5s","backoff_cap":"5m","jitter_permille":100})
    );
    let schema = schema_document("Operations").unwrap();
    assert_eq!(
        schema["properties"]["dispatch"]["x-plugness-mutability"],
        "free"
    );
    assert_eq!(
        schema["properties"]["dispatch"]["properties"]["lease"]["x-plugness-mutability"],
        "immutable"
    );
    assert_eq!(
        schema["properties"]["scale"]["properties"]["interval"]["x-plugness-apply"],
        "P3"
    );
    assert!(has(
        "Operations",
        &json!({"scale":{"k":0}}),
        "PLG-3107",
        "spec.scale.k"
    ));
    // Lease-to-heartbeat ratio is a semantic CHK-6019 check, not a schema rule.
    assert!(
        validate_spec(
            "Operations",
            "sample",
            &json!({"dispatch":{"lease":"1s","heartbeat":"1m"}})
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn watch_export_requires_opt_in_and_a_valid_url_and_secret_headers() {
    let result = normalize("Watch", &json!({}));
    assert_eq!(
        result["export"]["otlp"],
        json!({"enabled":false,"protocol":"http_protobuf","headers":{},"interval":"1m"})
    );
    for otlp in [
        json!({"enabled":true}),
        json!({"endpoint":"https://example.com"}),
    ] {
        assert!(has(
            "Watch",
            &json!({"export":{"otlp":otlp}}),
            "PLG-3114",
            "spec.export.otlp.endpoint"
        ));
    }
    let valid = json!({"export":{"otlp":{"enabled":true,"endpoint":"https://example.com/otlp","headers":{"Authorization":"secret://token"}}}});
    assert!(validate_spec("Watch", "sample", &valid).unwrap().is_empty());
    let mut invalid = valid;
    invalid["export"]["otlp"]["headers"]["Authorization"] = json!("plaintext");
    assert!(has(
        "Watch",
        &invalid,
        "PLG-3107",
        "spec.export.otlp.headers.Authorization"
    ));
    assert!(has(
        "Watch",
        &json!({"alarms":[{"id":"a","metric":"made_up_metric","op":"gt","threshold":1}]}),
        "PLG-3111",
        "spec.alarms[a].metric"
    ));
}

#[test]
fn extension_argv_keeps_duplicates_and_order_with_context_cwd() {
    let input = json!({"type":"rule","run":["worker","same","same"],"timeout":"120s","protocol":1});
    let result = normalize_spec("Extension", "sample", &input, &json!({})).unwrap();
    assert_eq!(result.value["run"], input["run"]);
    assert_eq!(result.value["timeout"], "2m");
    assert_eq!(result.value["cwd"], "plugness_ext/sample");
    assert!(result.value.get("code_sha256").is_none()); // CHK-6021 owns missing pin.
    assert!(result.value.get("startup_timeout").is_none());
    let mut resident = input.clone();
    resident["mode"] = json!("resident");
    assert_eq!(normalize("Extension", &resident)["startup_timeout"], "5s");
    resident = input.clone();
    resident["startup_timeout"] = json!("5s");
    assert!(has(
        "Extension",
        &resident,
        "PLG-3114",
        "spec.startup_timeout"
    ));
    assert!(normalize_spec("Extension", "../escape", &input, &json!({})).is_err());
}

#[test]
fn condition_export_has_independent_property_annotations_and_host_patterns() {
    let schema = schema_document("Policy").unwrap();
    let variants = schema["$defs"]["condition"]["oneOf"].as_array().unwrap();
    let url = variants
        .iter()
        .find_map(|v| v.pointer("/properties/url"))
        .unwrap();
    assert_eq!(url["x-plugness-mutability"], "immutable");
    let host = &url["properties"]["host"];
    let glob = host["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|v| v.pointer("/properties/glob"))
        .unwrap();
    assert_eq!(glob["x-plugness-type"], "HostPattern");
    assert_eq!(glob["x-plugness-apply"], "P4");
}
