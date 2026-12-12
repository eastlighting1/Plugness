//! Narrow M0 conformance additions, not complete Annex B acceptance.
use plugness_ir::{canonical, schema::normalize_spec};
use serde_json::{Value, json};

#[test]
fn shared_normalization_and_exact_diagnostic_vectors() {
    for raw in [
        include_str!("../../../conformance/core/m0/cache-normalize.json"),
        include_str!("../../../conformance/core/m0/egress-normalize.json"),
        include_str!("../../../conformance/core/m0/cache-diagnostics.json"),
        include_str!("../../../conformance/core/m0/cache-duplicate.json"),
    ] {
        let v: Value = serde_json::from_str(raw).unwrap();
        assert_eq!(v["schema"], json!(1));
        assert_eq!(v["operation"], json!("normalize_spec"));
        let kind = v["kind"].as_str().unwrap();
        let name = v["name"].as_str().unwrap();
        let result = normalize_spec(kind, name, &v["spec"], &v["project"]);
        if let Some(expected) = v["expected"].get("value") {
            let normalized = result.unwrap().value;
            assert_eq!(&normalized, expected, "{}", v["id"]);
            assert_eq!(
                normalize_spec(kind, name, &normalized, &v["project"])
                    .unwrap()
                    .value,
                normalized
            );
        } else {
            let Err(plugness_ir::schema::NormalizeError::Invalid(errors)) = result else {
                panic!("expected diagnostics for {}", v["id"])
            };
            let mut actual: Vec<_> = errors
                .iter()
                .map(|e| json!({"code":e.code,"key_path":e.key_path}))
                .collect();
            let mut expected = v["expected"]["diagnostics"].as_array().unwrap().clone();
            actual.sort_by_key(Value::to_string);
            expected.sort_by_key(Value::to_string);
            assert_eq!(actual, expected, "{}", v["id"]);
        }
    }
}

#[test]
fn ir23_ir26_composed_nested_utf16_golden_has_independent_digest() {
    // Literal order/escapes derived from IR-23; digest independently computed
    // using .NET SHA256.HashData(UTF8.GetBytes(literal)), not canonical::hash.
    const GOLDEN: &str = "{\"a\":[-9007199254740991,9007199254740991,{\"e\u{301}\":\"decomposed\",\"é\":\"composed\"}],\"z\":\"\\u0001\\n/\",\"😀\":true,\"\u{e000}\":false}";
    const HASH: &str = "f9a63205ca03bbc04049433037cd7f3e6fac04d592636462e2e1183cf7e232db";
    let vector: Value = serde_json::from_str(include_str!(
        "../../../conformance/core/m0/canonical-nested.json"
    ))
    .unwrap();
    assert_eq!(vector["schema"], json!(1));
    assert_eq!(vector["canonical"], json!(GOLDEN));
    assert_eq!(vector["sha256"], json!(HASH));
    assert_eq!(
        canonical::to_vec(&vector["input"]).unwrap(),
        GOLDEN.as_bytes()
    );
    assert_eq!(canonical::hash(&vector["input"]).unwrap(), HASH);
    // Escaped and literal Unicode spellings are equivalent JSON, but Unicode
    // normalization is forbidden: the two visually similar keys remain distinct.
    let escaped = GOLDEN
        .replace('😀', "\\ud83d\\ude00")
        .replace('é', "\\u00e9");
    assert_eq!(
        canonical::hash(&serde_json::from_str::<Value>(&escaped).unwrap()).unwrap(),
        HASH
    );
}

#[test]
fn rs_type20_nested_schema_required_sets_use_utf16_but_preserve_free_text() {
    let text = "  e\u{301}\r\nKeep  spacing\t";
    let spec = json!({"schema":{"type":"object","description":text,"required":["\u{e000}","😀","a"],"properties":{"a":{"type":"object","required":["z","b"],"properties":{"z":{"type":"string"},"b":{"type":"string"}}},"😀":{"type":"string"},"\u{e000}":{"type":"string"}}}});
    let normalized = normalize_spec("Check", "check", &spec, &json!({}))
        .unwrap()
        .value;
    assert_eq!(
        normalized["schema"]["required"],
        json!(["a", "😀", "\u{e000}"])
    );
    assert_eq!(
        normalized["schema"]["properties"]["a"]["required"],
        json!(["b", "z"])
    );
    assert_eq!(
        normalized["schema"]["description"]
            .as_str()
            .unwrap()
            .as_bytes(),
        text.as_bytes()
    );
    assert_eq!(
        normalize_spec("Check", "check", &normalized, &json!({}))
            .unwrap()
            .value,
        normalized
    );
    let mut duplicate = spec;
    duplicate["schema"]["properties"]["a"]["required"] = json!(["z", "b", "z"]);
    assert!(normalize_spec("Check", "check", &duplicate, &json!({})).is_err());
}

#[test]
fn ir24_rejects_surrogates_and_nul_before_nested_document_can_be_hashed() {
    // Existing primitive checks cover scalar errors. These are nested raw JSON
    // ingress cases, where permissive decoding must not erase bad evidence.
    for raw in [
        r#"{"outer":[{"x":"\ud800"}]}"#,
        r#"{"outer":[{"\udfff":1}]}"#,
        r#"{"outer":[{"x":"\u0000"}]}"#,
        r#"{"outer":[{"bad\u0000key":1}]}"#,
    ] {
        let rejected = match plugness_ir::document::parse(raw.as_bytes()) {
            Err(_) => true,
            Ok(value) => canonical::hash(&value).is_err(),
        };
        assert!(rejected, "hashed forbidden string in {raw}");
    }
    let valid = plugness_ir::document::parse(br#"{"outer":[{"x":"\ud83d\ude00"}]}"#).unwrap();
    assert_eq!(valid["outer"][0]["x"], json!("😀"));
}
