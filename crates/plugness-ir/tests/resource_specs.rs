use plugness_ir::schema::{NormalizeError, normalize_spec, validate_spec};
use serde_json::{Value, json};

fn normalized(kind: &str, spec: &Value) -> Value {
    normalize_spec(kind, "test", spec, &json!({}))
        .unwrap()
        .value
}
fn has_error(kind: &str, spec: &Value, code: &str, key_path: &str) -> bool {
    validate_spec(kind, "test", spec)
        .unwrap()
        .iter()
        .any(|e| e.code == code && e.key_path == key_path)
}

#[test]
fn egress_defaults_are_closed_and_collection_order_is_semantic() {
    let value = normalized("Egress", &json!({"allow":[]}));
    assert_eq!(
        value,
        json!({"allow":[],"allow_ip":[],"ports":[80,443],"max_response_bytes":10485760,"max_request_bytes":1048576,"requires":"L1"})
    );
    let a = normalized(
        "Egress",
        &json!({"allow":["example.org","*.example.com"],"ports":[443,80]}),
    );
    let b = normalized(
        "Egress",
        &json!({"allow":["*.example.com","example.org"],"ports":[80,443]}),
    );
    assert_eq!(a, b);
    assert!(has_error(
        "Egress",
        &json!({"allow":[],"tls_intercept":true}),
        "PLG-3104",
        "spec.tls_intercept"
    ));
    for port in [0, 65536] {
        assert!(has_error(
            "Egress",
            &json!({"allow":[],"ports":[port]}),
            "PLG-3107",
            &format!("spec.ports[{port}]")
        ));
    }
    for bytes in [0, 2147483648_i64] {
        assert!(has_error(
            "Egress",
            &json!({"allow":[],"max_request_bytes":bytes}),
            "PLG-3107",
            "spec.max_request_bytes"
        ));
    }
}

#[test]
fn egress_hosts_and_ips_have_distinct_syntax_rules() {
    for host in [
        "EXAMPLE.org",
        "-example.org",
        "example-.org",
        "a..b",
        "a.*.com",
        "éxample.com",
        "example.com.",
    ] {
        let errors = validate_spec("Egress", "test", &json!({"allow":[host]})).unwrap();
        assert!(
            errors.iter().any(|e| e.code == "PLG-3107"),
            "accepted {host}"
        );
    }
    // IP literals pass shape validation; CHK-6018 rejects them at stage 6.
    assert!(
        validate_spec("Egress", "test", &json!({"allow":["127.0.0.1","::1"]}))
            .unwrap()
            .is_empty()
    );
    for ip in [
        "192.168.0.0/16",
        "127.0.0.1",
        "2001:db8::/32",
        "::1/128",
        "0.0.0.0/0",
    ] {
        assert!(
            validate_spec("Egress", "test", &json!({"allow":[],"allow_ip":[ip]}))
                .unwrap()
                .is_empty(),
            "rejected {ip}"
        );
    }
    for ip in [
        "192.168.0.1/33",
        "::1/129",
        "2001:DB8::1",
        "2001:0db8::1",
        "127.01.0.1",
        "::1/-1",
        "::1/",
    ] {
        assert!(
            !validate_spec("Egress", "test", &json!({"allow":[],"allow_ip":[ip]}))
                .unwrap()
                .is_empty(),
            "accepted {ip}"
        );
    }
}

fn budget() -> Value {
    json!({"limits":{"session_usd":"2.00"},"pricing":{"version":"v1","models":{"model.v1":{"input_per_mtok":"0.50","output_per_mtok":"1.00"}}}})
}

#[test]
fn budget_prices_copy_exact_defaults_without_inventing_token_limits() {
    let input = budget();
    let result = normalize_spec("Budget", "test", &input, &json!({})).unwrap();
    assert_eq!(result.value["limits"]["session_usd"], "2");
    assert_eq!(
        result.value["pricing"]["models"]["model.v1"],
        json!({"input_per_mtok":"0.5","output_per_mtok":"1","cache_read_per_mtok":"0.5","cache_write_per_mtok":"0.5"})
    );
    assert_eq!(result.value["waiting_timeout"], "1h");
    assert_eq!(result.value["on_exhausted"], "waiting");
    assert!(
        result
            .default_paths
            .contains(&"spec.pricing.models.model\\.v1.cache_read_per_mtok".into())
    );
    let repeated = normalize_spec("Budget", "test", &result.value, &json!({})).unwrap();
    assert_eq!(repeated.value, result.value);
    assert!(repeated.default_paths.is_empty());
    let mut explicit = input;
    explicit["pricing"]["models"]["model.v1"]["cache_read_per_mtok"] = json!("0.10");
    assert_eq!(
        normalized("Budget", &explicit)["pricing"]["models"]["model.v1"]["cache_read_per_mtok"],
        "0.1"
    );
}

#[test]
fn budget_rejects_missing_limits_and_incomplete_price_rows() {
    let mut value = budget();
    value["limits"] = json!({});
    assert!(has_error("Budget", &value, "PLG-3115", "spec.limits"));
    value = budget();
    value["pricing"]["models"] = json!({});
    assert!(has_error(
        "Budget",
        &value,
        "PLG-3107",
        "spec.pricing.models"
    ));
    value = budget();
    value["pricing"]["models"]["model.v1"]
        .as_object_mut()
        .unwrap()
        .remove("output_per_mtok");
    assert!(has_error(
        "Budget",
        &value,
        "PLG-3105",
        "spec.pricing.models.model\\.v1.output_per_mtok"
    ));
    value = budget();
    value["limits"]["session_usd"] = json!(2.5);
    assert!(has_error(
        "Budget",
        &value,
        "PLG-3106",
        "spec.limits.session_usd"
    ));
}

#[test]
fn knowledge_defaults_preserve_globs_and_validate_overlap_after_defaults() {
    let input = json!({"sources":[{"id":"docs","paths":["docs/**","*.md"]}]});
    let value = normalized("Knowledge", &input);
    assert_eq!(value["sources"][0]["paths"], json!(["*.md", "docs/**"]));
    assert_eq!(value["sources"][0]["exclude"], json!([]));
    assert_eq!(
        value["chunking"],
        json!({"strategy":"lines","max_lines":40,"overlap_lines":5})
    );
    assert_eq!(
        value["search"],
        json!({"mode":"keyword","top_k":5,"min_score":0,"snippet_max_chars":800})
    );
    assert!(value.get("pin").is_none());
    let mut invalid = input.clone();
    invalid["chunking"] = json!({"max_lines":5});
    assert!(has_error(
        "Knowledge",
        &invalid,
        "PLG-3107",
        "spec.chunking.overlap_lines"
    ));
    invalid["chunking"] = json!({"max_lines":5,"overlap_lines":4});
    assert!(
        validate_spec("Knowledge", "test", &invalid)
            .unwrap()
            .is_empty()
    );
    for glob in ["[a-z]", "{one,two}", "docs\\*", "abc**def"] {
        invalid = input.clone();
        invalid["sources"][0]["paths"] = json!([glob]);
        assert!(
            !validate_spec("Knowledge", "test", &invalid)
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn cache_duration_and_task_sets_are_normalized_without_changing_free_text() {
    let value = normalized(
        "Cache",
        &json!({"task_types":["z","a"],"ttl":"3600s","data_version":" e\u{301} \r\n"}),
    );
    assert_eq!(value["ttl"], "1h");
    assert_eq!(value["task_types"], json!(["a", "z"]));
    assert_eq!(value["data_version"], " e\u{301} \r\n");
    assert_eq!(value["max_entries"], 10000);
    assert!(has_error(
        "Cache",
        &json!({"task_types":[]}),
        "PLG-3107",
        "spec.task_types"
    ));
    assert!(has_error(
        "Cache",
        &json!({"task_types":["a","a"]}),
        "PLG-3110",
        "spec.task_types[a]"
    ));
    assert!(matches!(
        normalize_spec("NotAResource", "test", &json!({}), &json!({})),
        Err(NormalizeError::Unsupported(_))
    ));
}
