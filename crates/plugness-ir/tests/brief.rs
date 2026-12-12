use plugness_ir::schema::{normalize_spec, validate_spec};
use serde_json::json;

#[test]
fn brief_frontend_grammar_parity_escape_depth_and_reserved_constructs() {
    for text in [
        r"\{{unknown}}",
        "{{#ifgoal}}yes{{/if}}",
        "{{#each done_criteria}}{{#if this}}{{this}}{{/if}}{{/each}}",
    ] {
        assert!(
            validate_spec("Brief", "tpl", &json!({"template":text}))
                .unwrap()
                .is_empty(),
            "{text}"
        );
    }
    for text in [
        "{{else}}",
        "{{\ngoal}}",
        "{{ #if goal}}x{{/if}}",
        "{{#if goal}}x{{ /if}}",
        "{{#if this}}x{{/if}}",
    ] {
        assert!(
            !validate_spec("Brief", "tpl", &json!({"template":text}))
                .unwrap()
                .is_empty(),
            "{text}"
        );
    }
    for depth in [8, 9] {
        let text = format!(
            "{}x{}",
            "{{#if goal}}".repeat(depth),
            "{{/if}}".repeat(depth)
        );
        assert_eq!(
            validate_spec("Brief", "tpl", &json!({"template":text}))
                .unwrap()
                .is_empty(),
            depth == 8
        );
    }
    assert_eq!(
        plugness_ir::schema::brief_variables(r"\{{unknown}} {{goal}}").unwrap(),
        ["goal".to_string()].into_iter().collect()
    );
}

#[test]
fn brief_defaults_are_template_only_and_partial_types_merge() {
    let input = json!({"template":"{{goal}}", "types":{"goal":"boolean"}});
    let result = normalize_spec("Brief", "tpl", &input, &json!({})).unwrap();
    assert_eq!(
        result.value["required"],
        json!(["base_commit", "done_criteria", "goal", "task_id"])
    );
    assert_eq!(
        result.value["types"],
        json!({"base_commit":"string","done_criteria":"list","goal":"boolean","task_id":"string"})
    );
    assert_eq!(result.value["references"], json!([]));
    assert!(
        result
            .default_paths
            .contains(&"spec.types.done_criteria".into())
    );
    assert!(!result.default_paths.contains(&"spec.types.goal".into()));
    assert_eq!(
        normalize_spec("Brief", "tpl", &result.value, &json!({}))
            .unwrap()
            .value,
        result.value
    );
    let instance = json!({"from":"tpl","values":{"goal":"Fix","done_criteria":["a","a"],"attempts":3,"flag":true}});
    let normalized = normalize_spec("Brief", "job", &instance, &json!({})).unwrap();
    assert_eq!(normalized.value, instance);
    assert!(normalized.default_paths.is_empty());
}

#[test]
fn brief_forms_and_values_reject_invalid_input() {
    for input in [
        json!({}),
        json!({"template":"hello","from":"tpl","values":{}}),
    ] {
        assert!(
            validate_spec("Brief", "job", &input)
                .unwrap()
                .iter()
                .any(|e| e.code == "PLG-3114" && e.key_path == "spec")
        );
    }
    for (input, code, path) in [
        (json!({"from":"tpl"}), "PLG-3105", "spec.values"),
        (
            json!({"template":"x","optional":["goal"]}),
            "PLG-3115",
            "spec.optional[goal]",
        ),
        (
            json!({"template":"x","required":["goal"]}),
            "PLG-3115",
            "spec.required",
        ),
        (
            json!({"template":"{{eval goal}}"}),
            "PLG-3107",
            "spec.template",
        ),
        (
            json!({"from":"tpl","values":{"done_criteria":[false]}}),
            "PLG-3106",
            "spec.values.done_criteria[0]",
        ),
        (
            json!({"from":"tpl","values":{"goal":{}}}),
            "PLG-3106",
            "spec.values.goal",
        ),
    ] {
        assert!(
            validate_spec("Brief", "job", &input)
                .unwrap()
                .iter()
                .any(|e| e.code == code && e.key_path == path),
            "{input}"
        );
    }
}

#[test]
fn brief_template_bytes_and_file_references_are_bounded() {
    for (size, valid) in [(65536, true), (65537, false)] {
        assert_eq!(
            validate_spec("Brief", "tpl", &json!({"template":"x".repeat(size)}))
                .unwrap()
                .is_empty(),
            valid
        );
    }
    for path in ["file://docs/spec.md", "file://."] {
        assert!(
            validate_spec("Brief", "tpl", &json!({"template":"x","references":[path]}))
                .unwrap()
                .is_empty()
        );
    }
    for path in [
        "file:///etc/passwd",
        "file://../x",
        "file://C:/x",
        "file://a//b",
        "file://",
        "http://x",
    ] {
        assert!(
            !validate_spec("Brief", "tpl", &json!({"template":"x","references":[path]}))
                .unwrap()
                .is_empty()
        );
    }
}
