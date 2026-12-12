use super::*;

pub(super) fn scan(schema: &Schema, value: &Value) -> Vec<(String, &'static str)> {
    let mut findings = Vec::new();
    walk(Some(schema), value, "spec", false, &mut findings);
    findings
}

fn walk(
    schema: Option<&Schema>,
    value: &Value,
    path: &str,
    entropy: bool,
    out: &mut Vec<(String, &'static str)>,
) {
    if matches!(schema.map(|s| &s.shape), Some(Shape::Condition)) {
        condition(value, path, out);
        return;
    }
    if matches!(schema.map(|s| &s.shape), Some(Shape::Connector)) {
        if let Some(branch) = connector::branch(value["type"].as_str().unwrap_or("")) {
            walk(Some(&branch), value, path, entropy, out);
        }
        return;
    }
    match value {
        Value::String(text) => {
            // Free-form backend options and similar fields can carry SecretRef
            // values without having a dedicated scalar descriptor. Valid
            // references name secrets; they are never plaintext credentials.
            if Scalar::Secret.valid(text) {
                return;
            }
            let exempt = match schema.map(|s| &s.shape) {
                Some(Shape::Scalar(
                    Scalar::Secret
                    | Scalar::Hash
                    | Scalar::Regex
                    | Scalar::Glob
                    | Scalar::FileUri
                    | Scalar::Path,
                )) => true,
                Some(Shape::Scalar(Scalar::Url)) => url::Url::parse(text)
                    .is_ok_and(|url| url.username().is_empty() && url.password().is_none()),
                _ => false,
            };
            if exempt {
                return;
            }
            if let Some(reason) = crate::secret_scan::known_form(text).or_else(|| {
                (entropy && crate::secret_scan::high_entropy(text)).then_some("high_entropy")
            }) {
                out.push((path.into(), reason));
            }
        }
        Value::Object(items) => {
            for (key, item) in items {
                let nested = match schema.map(|s| &s.shape) {
                    Some(Shape::Object(fields)) => {
                        fields.iter().find(|f| f.name == key).map(|f| &f.schema)
                    }
                    Some(Shape::Map { value, .. }) => Some(value.as_ref()),
                    _ => None,
                };
                // Field semantics come from the schema, not arbitrary user
                // keys. For example options.description is still a secret-
                // scanned option value, whereas Blueprint.instructions is
                // a declared free-text field. Nested JSON called `headers`
                // outside these schema fields must not enable entropy scans.
                let declared_field =
                    matches!(schema.map(|s| &s.shape), Some(Shape::Object(_))) && nested.is_some();
                let free_text = declared_field
                    && matches!(
                        key.as_str(),
                        "instructions" | "template" | "reason" | "description"
                    );
                let entropy = !free_text
                    && (entropy
                        || (declared_field
                            && matches!(
                                key.as_str(),
                                "options" | "env" | "headers" | "params" | "values"
                            )));
                walk(
                    nested,
                    item,
                    &format!("{path}.{}", engine::escape(key)),
                    entropy,
                    out,
                );
            }
        }
        Value::Array(items) => {
            let (nested, unique, sorted) = match schema.map(|s| &s.shape) {
                Some(Shape::Array {
                    item,
                    unique,
                    sorted,
                    ..
                }) => (Some(item.as_ref()), *unique, *sorted),
                _ => (None, Unique::None, false),
            };
            for (i, item) in items.iter().enumerate() {
                walk(
                    nested,
                    item,
                    &engine::index(path, i, item, unique, sorted),
                    entropy,
                    out,
                );
            }
        }
        _ => {}
    }
}

fn condition(value: &Value, path: &str, out: &mut Vec<(String, &'static str)>) {
    match value {
        Value::Object(items) => {
            for (key, value) in items {
                // Only the enumerated CHK-6005 typed exemptions apply.
                // `within` is RS-POLICY-14 vocabulary, not ProjectPath, so
                // known forms still apply there (entropy does not).
                if matches!(key.as_str(), "matches" | "glob") {
                    continue;
                }
                condition(value, &format!("{path}.{}", engine::escape(key)), out);
            }
        }
        Value::Array(items) => {
            for (i, value) in items.iter().enumerate() {
                condition(value, &format!("{path}[{i}]"), out);
            }
        }
        _ => walk(None, value, path, false, out),
    }
}

#[test]
fn condition_patterns_are_exempt_but_literal_secrets_are_not() {
    let secret = format!("sk-{}", "x".repeat(24));
    let schema = Schema::new(Shape::Condition);
    let value = serde_json::json!({"all":[
        {"arg":{"pointer":"/text","matches":secret}},
        {"path":{"glob":[secret]}},
        {"arg":{"pointer":"/text","equals":secret}},
        {"path":{"within":format!("./{secret}")}}
    ]});
    assert_eq!(
        scan(&schema, &value),
        vec![
            ("spec.all[2].arg.equals".into(), "api_key"),
            ("spec.all[3].path.within".into(), "api_key")
        ]
    );
}

#[test]
fn typed_exemptions_and_free_text_have_distinct_rules() {
    let secret = format!("sk-{}", "x".repeat(24));
    let schema = object(vec![
        field("path", scalar(Scalar::Path)),
        field("instructions", string(0, 1000)),
        field("options", Schema::new(Shape::JsonObject)),
    ]);
    let value = serde_json::json!({"path":secret,"instructions":secret,"options":{"token":"aAbBcCdDeEfFgGhH0123456789!@#$"}});
    let found = scan(&schema, &value);
    assert_eq!(
        found,
        vec![
            ("spec.instructions".into(), "api_key"),
            ("spec.options.token".into(), "high_entropy")
        ]
    );
}

#[test]
fn all_enumerated_type_exemptions_and_entropy_scopes_are_applied() {
    let secret = format!("sk-{}", "x".repeat(24));
    let schema = object(vec![
        field("reference", scalar(Scalar::Secret)),
        field("hash", scalar(Scalar::Hash)),
        field("regex", scalar(Scalar::Regex)),
        field("glob", scalar(Scalar::Glob)),
        field("file", scalar(Scalar::FileUri)),
        field("url", scalar(Scalar::Url)),
        field("path", scalar(Scalar::Path)),
    ]);
    let value = serde_json::json!({"reference":format!("secret://{secret}"),"hash":"a".repeat(64),"regex":secret,"glob":secret,"file":format!("file://docs/{secret}"),"url":format!("https://example.com/{secret}"),"path":secret});
    assert!(schema.validate(&value).is_empty());
    assert!(scan(&schema, &value).is_empty());

    let high = "aB3$xY9!kLm2#Qp7ZrTu";
    for field_name in ["options", "env", "headers", "params", "values"] {
        let schema = object(vec![field(field_name, Schema::new(Shape::JsonObject))]);
        let value = serde_json::json!({field_name:{"nested":[high]}});
        assert_eq!(
            scan(&schema, &value),
            vec![(format!("spec.{field_name}.nested[0]"), "high_entropy")]
        );
    }
    for field_name in ["instructions", "template", "reason", "description"] {
        let schema = object(vec![field(field_name, string(0, 1000))]);
        assert!(scan(&schema, &serde_json::json!({field_name:high})).is_empty());
        assert_eq!(
            scan(&schema, &serde_json::json!({field_name:secret})),
            vec![(format!("spec.{field_name}"), "api_key")]
        );
    }
}

#[test]
fn catalogue_secret_vectors_report_each_spec_leaf_without_retaining_values() {
    // TC-CFG-058's seven forms, through the real Project schema rather than a
    // synthetic scalar schema. Findings carry paths/reasons only.
    let values = [
        "AKIATESTCFG000000000",
        "ghp_0123456789abcdefghijklmnopqrstuvwxyz",
        "sk-TESTSCENARIO000000000000",
        "xoxb-1234567890-abcdef",
        "-----BEGIN PRIVATE KEY-----\nMIIBTESTCFG\n-----END PRIVATE KEY-----",
        "eyJhbGciOiJub25lIn0.eyJzdWIiOiJ0ZXN0In0.c2lnbmF0dXJl",
        "postgres://app:TESTSECRET-cfg-1@db.internal/app",
    ];
    let options: serde_json::Map<String, Value> = values
        .iter()
        .enumerate()
        .map(|(i, value)| (format!("k{}", i + 1), Value::String((*value).into())))
        .collect();
    let value = serde_json::json!({"backends":{"ledger":{"options":options}}});
    let found = resource_schema("Project").unwrap().secret_findings(&value);
    assert_eq!(found.len(), 7);
    for (index, (path, _)) in found.iter().enumerate() {
        assert_eq!(
            path,
            &format!("spec.backends.ledger.options.k{}", index + 1)
        );
    }
    let printable = format!("{found:?}");
    for value in values {
        assert!(!printable.contains(value));
    }
}

#[test]
fn entropy_scope_follows_declared_fields_not_user_key_spelling() {
    let high = "aB3$xY9!kLm2#Qp7ZrTu";
    let value = serde_json::json!({"backends":{"ledger":{"options":{
        "description":high,"instructions":high,"template":high,"reason":high,
        "ref":"secret://sk-abcdefghijklmnopqrstuvwx"
    }}}});
    let found = resource_schema("Project").unwrap().secret_findings(&value);
    assert_eq!(found.len(), 4);
    assert!(found.iter().all(|(_, reason)| *reason == "high_entropy"));
    assert!(found.iter().all(|(path, _)| !path.ends_with(".ref")));
    let connector = serde_json::json!({"type":"http","tools":[{
        "name":"send","description":high,
        "headers":{"description":high},
        "body":{"options":{"token":high}},
        "input":{"type":"object","properties":{"headers":{"type":"string","const":high}}}
    }]});
    let found = resource_schema("Connector")
        .unwrap()
        .secret_findings(&connector);
    assert_eq!(
        found,
        vec![(
            "spec.tools[send].headers.description".into(),
            "high_entropy"
        )]
    );
}

#[test]
fn entropy_catalogue_boundary_vectors_use_actual_free_form_and_free_text_fields() {
    let schema = resource_schema("Project").unwrap();
    let alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!$";
    let full = alphabet.repeat(4);
    assert_eq!(full.chars().count(), 256);
    for (value, expected) in [
        ("aB3$xY9!kLm2#Qp7ZrTu".to_owned(), true),
        ("aB3$xY9!kLm2#Qp7ZrT".to_owned(), false),
        (full.clone(), true),
        (format!("{full}a"), false),
        ("Aa1!Aa1!Aa1!Aa1!Aa1!".to_owned(), false),
        ("abcdefghij0123456789".to_owned(), false),
        ("abcdefghijKLMNOP0123".to_owned(), true),
        ("aB3$xY9!kLm2 Qp7ZrTu".to_owned(), false),
        ("secret://api-key".to_owned(), false),
    ] {
        let value = serde_json::json!({"backends":{"ledger":{"options":{"token":value}}}});
        assert_eq!(!schema.secret_findings(&value).is_empty(), expected);
    }
    let free_text = serde_json::json!({"instructions":"aB3$xY9!kLm2#Qp7ZrTu"});
    assert!(
        resource_schema("Blueprint")
            .unwrap()
            .secret_findings(&free_text)
            .is_empty()
    );
    let known = serde_json::json!({"instructions":"Use sk-TESTSCENARIO000000000000 to log in."});
    assert_eq!(
        resource_schema("Blueprint")
            .unwrap()
            .secret_findings(&known),
        vec![("spec.instructions".into(), "api_key")]
    );
}
