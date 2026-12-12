use plugness_ir::schema::{normalize_spec, validate_spec};
use serde_json::{Value, json};

fn project() -> Value {
    json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"model-1","max_turns":20}}})
}
fn policy(condition: Value) -> Value {
    json!({"rules":[{"id":"rule1","tool":"Read","decide":"allow","match":condition}]})
}
fn errors(kind: &str, value: &Value) -> Vec<(&'static str, String)> {
    validate_spec(kind, "test", value)
        .unwrap()
        .into_iter()
        .map(|e| (e.code, e.key_path))
        .collect()
}

#[test]
fn project_defaults_provide_a_complete_root_for_blueprint_defaults() {
    let result = normalize_spec("Project", "test", &project(), &json!({})).unwrap();
    assert_eq!(
        result.value["domains"],
        json!([{"id":"default","paths":["."]}])
    );
    assert_eq!(result.value["requires"], json!({"egress":"L1","hosts":{}}));
    assert_eq!(result.value["limits"], json!({"deny_rules":[]}));
    assert_eq!(
        result.value["hooks"],
        json!({"timeout":"2s","observe_fail_open":false})
    );
    assert_eq!(
        result.value["approvals"],
        json!({"timeout":"15m","grant_ttl":"10m","notify":"stdout"})
    );
    assert_eq!(
        result.value["control"]["allow"],
        json!(["change-class", "pause", "resume", "steer", "stop"])
    );
    assert!(result.value.get("default_domain").is_none());
    assert!(result.value["classes"]["standard"].get("effort").is_none());
    let repeated = normalize_spec("Project", "test", &result.value, &json!({})).unwrap();
    assert_eq!(repeated.value, result.value);
    assert!(repeated.default_paths.is_empty());
    let blueprint = normalize_spec(
        "Blueprint",
        "worker",
        &json!({"instructions":"Work","tools":[]}),
        &result.value,
    )
    .unwrap();
    assert_eq!(blueprint.value["domains"], json!(["default"]));
    assert_eq!(blueprint.value["requires"]["egress"], "L1");
}

#[test]
fn project_rejects_unknown_backend_keys_and_non_scalar_options() {
    let mut value = project();
    value["backends"] = json!({"cloud":{}});
    assert!(errors("Project", &value).contains(&("PLG-3104", "spec.backends.cloud".into())));
    value["backends"] = json!({"ledger":{"extension":"custom","options":{"database":"local","read_only":false,"count":1}}});
    assert!(errors("Project", &value).is_empty());
    value["backends"]["ledger"]["options"]["count"] = json!([]);
    assert!(
        errors("Project", &value)
            .contains(&("PLG-3106", "spec.backends.ledger.options.count".into()))
    );
    value["backends"]["ledger"]["options"] =
        Value::Object((0..33).map(|n| (format!("k{n}"), json!(1))).collect());
    assert!(
        errors("Project", &value).contains(&("PLG-3107", "spec.backends.ledger.options".into()))
    );
    value = project();
    value["classes"] = json!({});
    assert!(errors("Project", &value).contains(&("PLG-3107", "spec.classes".into())));
    value = project();
    value["classes"]["standard"]["max_turns"] = json!(10001);
    assert!(
        errors("Project", &value).contains(&("PLG-3107", "spec.classes.standard.max_turns".into()))
    );
}

#[test]
fn project_conditional_notifier_rejects_missing_targets_and_embedded_credentials() {
    for approvals in [
        json!({"notify":"file"}),
        json!({"notify":"webhook"}),
        json!({"notify_target":"notifications.log"}),
    ] {
        let mut value = project();
        value["approvals"] = approvals;
        assert!(
            errors("Project", &value)
                .contains(&("PLG-3114", "spec.approvals.notify_target".into()))
        );
    }
    for url in [
        "http://user:password@example.com",
        "https://@example.com",
        "file:///tmp/log",
        "https:///",
        "https://example.com:99999",
        "http://[not-ip]/",
        "https://example.com\n/path",
    ] {
        let mut value = project();
        value["approvals"] = json!({"notify":"webhook","notify_target":url});
        assert!(
            errors("Project", &value)
                .contains(&("PLG-3107", "spec.approvals.notify_target".into())),
            "accepted {url}"
        );
    }
    for url in ["https://example.com/hook", "http://[::1]:8080/hook"] {
        let mut value = project();
        value["approvals"] = json!({"notify":"webhook","notify_target":url});
        assert!(errors("Project", &value).is_empty());
    }
    let mut value = project();
    value["approvals"] = json!({"notify":"file","notify_target":"logs/"});
    assert_eq!(
        normalize_spec("Project", "test", &value, &json!({}))
            .unwrap()
            .value["approvals"]["notify_target"],
        "logs"
    );
}

#[test]
fn project_protected_rules_and_retention_are_checked_before_normalizing() {
    let mut value = project();
    value["limits"] = json!({"deny_rules":[{"id":"guard","tool":"Bash","decide":"allow"}]});
    assert!(
        errors("Project", &value)
            .contains(&("PLG-3107", "spec.limits.deny_rules[0].decide".into()))
    );
    value["limits"]["deny_rules"][0]["decide"] = json!("deny");
    assert!(errors("Project", &value).is_empty());
    value["retention"] = json!({"trail":"30d"});
    assert!(errors("Project", &value).contains(&("PLG-3115", "spec.retention.trail".into())));
    value["retention"] = json!({"trail":"24h","ledger":"1d"});
    assert!(errors("Project", &value).is_empty());
    value["workcell"] = json!({"root":"./"});
    assert!(errors("Project", &value).contains(&("PLG-3107", "spec.workcell.root".into())));
}

#[test]
fn policy_accepts_all_structured_matcher_forms_and_preserves_rule_order() {
    for condition in [
        json!({"argv":["git",{"any":["status","*"]},"**"]}),
        json!({"path":{"within":"./src"}}),
        json!({"path":{"glob":["src/**"]}}),
        json!({"url":{"scheme":{"in":["http","https"]},"host":{"glob":"*.example.com"},"port":{"equals":443}}}),
        json!({"arg":{"pointer":"/a~1b/~0key","equals":false}}),
        json!({"arg":{"pointer":"","matches":"(?:foo|bar){1,3}"}}),
        json!({"all":[{"argv":["git"]},{"not":{"any":[{"path":{"within":"workcell"}}]}}]}),
    ] {
        assert!(
            errors("Policy", &policy(condition.clone())).is_empty(),
            "rejected {condition}"
        );
    }
    let input = json!({"rules":[{"id":"z","tool":"Read","decide":"allow"},{"id":"a","tool":"Read","decide":"deny"}]});
    let result = normalize_spec("Policy", "test", &input, &json!({})).unwrap();
    assert_eq!(result.value["rules"], input["rules"]);
    assert_eq!(result.value["extensions"], json!([]));
    let empty = json!({"rules":[]});
    assert!(errors("Policy", &empty).is_empty());
}

#[test]
fn policy_rejects_ambiguous_shapes_operands_and_dialect_extensions() {
    for condition in [
        json!("tool == Read"),
        json!({}),
        json!({"argv":["git"],"path":{"within":"workcell"}}),
        json!({"argv":["**","status"]}),
        json!({"argv":[{"any":[]}]}),
        json!({"url":{}}),
        json!({"all":[]}),
        json!({"arg":{"pointer":"a","equals":1}}),
        json!({"arg":{"pointer":"/~2","equals":1}}),
        json!({"arg":{"pointer":"","equals":null}}),
        json!({"arg":{"pointer":"","equals":1.5}}),
        json!({"arg":{"pointer":"","in":[]}}),
        json!({"arg":{"pointer":"","matches":"(?i)test"}}),
        json!({"path":{"within":"../outside"}}),
        json!({"url":{"host":{"glob":"UPPER.example"}}}),
    ] {
        assert!(
            !errors("Policy", &policy(condition.clone())).is_empty(),
            "accepted {condition}"
        );
    }
    assert!(
        errors("Policy", &policy(json!({"path":{"glob":"src/**"}})))
            .contains(&("PLG-3106", "spec.rules[0].match.path.glob".into()))
    );
    let duplicate = json!({"rules":[{"id":"same","tool":"Read","decide":"allow"},{"id":"same","tool":"Write","decide":"deny"}]});
    assert!(errors("Policy", &duplicate).contains(&("PLG-3107", "spec.rules[1].id".into())));
}

#[test]
fn policy_condition_depth_and_node_count_have_inclusive_boundaries() {
    // This is a policy path expression, not a portable configuration-file path.
    // RS-POLICY-16 resolves dot segments at decision time.
    assert!(
        errors(
            "Policy",
            &policy(json!({"path":{"within":"./src/../docs"}}))
        )
        .is_empty()
    );
    let mut nested = json!({"argv":["git"]});
    for _ in 0..7 {
        nested = json!({"not":nested});
    }
    assert!(errors("Policy", &policy(nested.clone())).is_empty());
    assert!(!errors("Policy", &policy(json!({"not":nested}))).is_empty());
    let leaf = json!({"argv":["git"]});
    let children: Vec<Value> = (0..4)
        .map(|i| json!({"all":vec![leaf.clone();if i==3 {59} else {64}]}))
        .collect();
    let root = json!({"all":children}); // root + 4 intermediate + 251 leaves = 256.
    assert!(errors("Policy", &policy(root.clone())).is_empty());
    let mut too_many = root;
    too_many["all"][3]["all"].as_array_mut().unwrap().push(leaf);
    assert!(!errors("Policy", &policy(too_many)).is_empty());
}
