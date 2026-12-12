//! Normative Annex B field-table export acceptance; not runtime behavior proof.
use plugness_ir::schema::{normalize_spec, schema_document, validate_spec};
use serde_json::{Value, json};

fn mutate_contract(kind: &str, root: &Value, schema: &Value) -> usize {
    fn walk(
        kind: &str,
        root: &Value,
        value: &Value,
        schema: &Value,
        path: &str,
        count: &mut usize,
    ) {
        let reject = |candidate: Value, count: &mut usize| {
            *count += 1;
            assert!(
                !validate_spec(kind, "sample", &candidate)
                    .unwrap()
                    .is_empty(),
                "{kind} accepted mutation at {path}: {candidate}"
            );
        };
        let set = |replacement: Value| {
            let mut c = root.clone();
            *c.pointer_mut(path).unwrap() = replacement;
            c
        };
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for key in required.iter().filter_map(Value::as_str) {
                if value.get(key).is_some() {
                    let mut c = root.clone();
                    c.pointer_mut(path)
                        .unwrap()
                        .as_object_mut()
                        .unwrap()
                        .remove(key);
                    reject(c, count);
                }
            }
        }
        if schema.get("enum").is_some() {
            reject(set(json!("__outside_declared_enum__")), count);
        }
        if schema["type"] == "integer" {
            if let Some(min) = schema["minimum"].as_i64().and_then(|v| v.checked_sub(1)) {
                reject(set(json!(min)), count);
            }
            if let Some(max) = schema["maximum"].as_i64().and_then(|v| v.checked_add(1)) {
                reject(set(json!(max)), count);
            }
            reject(set(json!(0.5)), count);
        }
        if schema["type"] == "string" {
            // Every exported scalar grammar excludes NUL, including free keys
            // and templates. This exercises actual parsing, not export equality.
            reject(set(json!("\u{0000}")), count);
            if schema["minLength"].as_u64().is_some_and(|v| v > 0) {
                reject(set(json!("")), count);
            }
            if let Some(max) = schema["maxLength"].as_u64().filter(|v| *v <= 1_048_576) {
                reject(set(json!("a".repeat(max as usize + 1))), count);
            }
        }
        if let Some(items) = value.as_array() {
            if schema["minItems"].as_u64().is_some_and(|v| v > 0) {
                reject(set(json!([])), count);
            }
            if schema["uniqueItems"] == true && !items.is_empty() {
                let mut a = items.clone();
                a.push(a[0].clone());
                reject(set(Value::Array(a)), count);
            }
            if let Some(item_schema) = schema.get("items") {
                for (i, v) in items.iter().enumerate() {
                    walk(kind, root, v, item_schema, &format!("{path}/{i}"), count);
                }
            }
        }
        if let Some(map) = value.as_object() {
            if schema["minProperties"].as_u64().is_some_and(|v| v > 0) {
                reject(set(json!({})), count);
            }
            if schema.get("propertyNames").is_some() {
                if let Some((key, item)) = map.iter().next() {
                    let mut replacement = map.clone();
                    replacement.remove(key);
                    replacement.insert("\u{0000}".into(), item.clone());
                    reject(set(Value::Object(replacement)), count);
                }
            }
            if schema["additionalProperties"] == false && schema.get("patternProperties").is_none()
            {
                let mut c = root.clone();
                c.pointer_mut(path).unwrap()["__unknown_field"] = json!(true);
                reject(c, count);
            }
            for (key, v) in map {
                let child = schema
                    .get("properties")
                    .and_then(|p| p.get(key))
                    .or_else(|| {
                        schema
                            .get("patternProperties")
                            .and_then(Value::as_object)
                            .and_then(|p| p.values().next())
                    });
                if let Some(child) = child {
                    walk(
                        kind,
                        root,
                        v,
                        child,
                        &format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                        count,
                    );
                }
            }
        }
        // Connector discriminated branches are selected by their actual type.
        if let Some(branches) = schema.get("oneOf").and_then(Value::as_array) {
            for branch in branches {
                if branch.pointer("/properties/type/const") == value.get("type")
                    && value.get("type").is_some()
                {
                    walk(kind, root, value, branch, path, count);
                }
            }
        }
    }
    let mut count = 0;
    walk(kind, root, root, schema, "", &mut count);
    count
}

fn candidates<'a>(node: &'a Value, parts: &[&str], out: &mut Vec<&'a Value>) {
    if parts.is_empty() {
        out.push(node);
        return;
    }
    if let Some(next) = node.get("properties").and_then(|p| p.get(parts[0])) {
        candidates(next, &parts[1..], out);
    }
    if parts[0] == "[]" {
        if let Some(next) = node.get("items") {
            candidates(next, &parts[1..], out);
        }
    }
    if parts[0] == "{}" {
        for map_kind in ["patternProperties", "properties"] {
            if let Some(map) = node.get(map_kind).and_then(Value::as_object) {
                for next in map.values() {
                    candidates(next, &parts[1..], out);
                }
            }
        }
    }
    for key in ["oneOf", "anyOf", "allOf"] {
        if let Some(branches) = node.get(key).and_then(Value::as_array) {
            for branch in branches {
                candidates(branch, parts, out);
            }
        }
    }
}

fn required_in(node: &Value, key: &str) -> bool {
    node.get("required")
        .and_then(Value::as_array)
        .is_some_and(|r| r.iter().any(|v| v == key))
        || ["oneOf", "anyOf", "allOf"].iter().any(|name| {
            node.get(name)
                .and_then(Value::as_array)
                .is_some_and(|branches| branches.iter().any(|b| required_in(b, key)))
        })
}

#[test]
fn normative_enum_members_match_exported_schema() {
    let corpus: Value = serde_json::from_str(include_str!(
        "../../../conformance/core/m0/resources/annex-b-fields.json"
    ))
    .unwrap();
    let mut checked = 0;
    for row in corpus["fields"].as_array().unwrap() {
        let kind = row["type"].as_str().unwrap();
        let Some((_, values)) = kind.split_once("enum {") else {
            continue;
        };
        let values = values.split_once('}').unwrap().0;
        let expected: std::collections::BTreeSet<_> = values.split(',').map(str::trim).collect();
        let schema = schema_document(row["kind"].as_str().unwrap()).unwrap();
        let path = row["path"]
            .as_str()
            .unwrap()
            .strip_prefix("spec.")
            .unwrap()
            .replace("[]", ".[]")
            .replace("{}", ".{}");
        let mut found = Vec::new();
        candidates(&schema, &path.split('.').collect::<Vec<_>>(), &mut found);
        let mut actual = std::collections::BTreeSet::new();
        fn collect<'a>(node: &'a Value, out: &mut std::collections::BTreeSet<&'a str>) {
            if let Some(values) = node["enum"].as_array() {
                for value in values {
                    if let Some(text) = value.as_str() {
                        out.insert(text);
                    }
                }
            }
            if let Some(value) = node["const"].as_str() {
                out.insert(value);
            }
            if let Some(items) = node.get("items") {
                collect(items, out);
            }
            if let Some(items) = node.get("additionalProperties") {
                collect(items, out);
            }
            if let Some(properties) = node["patternProperties"].as_object() {
                for child in properties.values() {
                    collect(child, out);
                }
            }
            for name in ["oneOf", "anyOf", "allOf"] {
                if let Some(branches) = node[name].as_array() {
                    for branch in branches {
                        collect(branch, out);
                    }
                }
            }
        }
        for node in found {
            collect(node, &mut actual);
        }
        assert_eq!(actual, expected, "{} enum", row["id"]);
        checked += 1;
    }
    assert!(checked > 20, "enum corpus unexpectedly shrank");
}

#[test]
fn annex_b_field_paths_and_live_grades_match_exported_contract() {
    let corpus: Value = serde_json::from_str(include_str!(
        "../../../conformance/core/m0/resources/annex-b-fields.json"
    ))
    .unwrap();
    let mut failures = Vec::new();
    for row in corpus["fields"].as_array().unwrap() {
        let id = row["id"].as_str().unwrap();
        if id == "RS-PROJECT-05" || id == "RS-BLUEPRINT-01" {
            continue;
        } // explicitly forbidden surface syntax
        let schema = schema_document(row["kind"].as_str().unwrap()).unwrap();
        let path = row["path"]
            .as_str()
            .unwrap()
            .strip_prefix("spec.")
            .unwrap()
            .replace("[]", ".[]")
            .replace("{}", ".{}");
        let parts = path.split('.').collect::<Vec<_>>();
        let mut found = Vec::new();
        candidates(&schema, &parts, &mut found);
        if found.is_empty() {
            failures.push(format!("{id} missing {}", row["path"]));
            continue;
        }
        if row["required"] == "Y" {
            let mut parents = Vec::new();
            candidates(&schema, &parts[..parts.len() - 1], &mut parents);
            let last = parts[parts.len() - 1];
            let required = parents.iter().any(|p| required_in(p, last));
            if !required {
                failures.push(format!(
                    "{id} required field {last} absent from parent required"
                ));
            }
        }
        let grade = row["grade"].as_str().unwrap();
        let apply = row["apply"].as_str().unwrap();
        if !found
            .iter()
            .any(|node| node["x-plugness-mutability"] == grade && node["x-plugness-apply"] == apply)
        {
            failures.push(format!(
                "{id} {} wanted {grade}/{apply}, got {:?}",
                row["path"],
                found
                    .iter()
                    .map(|v| (&v["x-plugness-mutability"], &v["x-plugness-apply"]))
                    .collect::<Vec<_>>()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn literal_field_defaults_and_integer_bounds_match_normative_rows() {
    let corpus: Value = serde_json::from_str(include_str!(
        "../../../conformance/core/m0/resources/annex-b-fields.json"
    ))
    .unwrap();
    let mut failures = Vec::new();
    let mut defaults_checked = 0;
    let mut ranges_checked = 0;
    for row in corpus["fields"].as_array().unwrap() {
        let schema = schema_document(row["kind"].as_str().unwrap()).unwrap();
        let path = row["path"]
            .as_str()
            .unwrap()
            .strip_prefix("spec.")
            .unwrap()
            .replace("[]", ".[]")
            .replace("{}", ".{}");
        let mut found = Vec::new();
        candidates(&schema, &path.split('.').collect::<Vec<_>>(), &mut found);
        let default = row["default"].as_str().unwrap();
        if default.starts_with('`') {
            let literal = default.split('`').nth(1).unwrap();
            if let Ok(expected) = serde_json::from_str::<Value>(literal) {
                // JSON-shaped literals are independent values; contextual and
                // prose/object-shorthand defaults are covered separately.
                defaults_checked += 1;
                if !found
                    .iter()
                    .any(|node| node.get("default") == Some(&expected))
                {
                    failures.push(format!("{} literal default {literal} absent", row["id"]));
                }
            }
        }
        if row["type"] == "integer" {
            let words = row["constraints"]
                .as_str()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>();
            if words.len() >= 3 && words[1] == "to" {
                if let (Ok(min), Ok(max)) = (
                    words[0].parse::<i64>(),
                    words[2]
                        .trim_end_matches([';', ':', ',', '.'])
                        .parse::<i64>(),
                ) {
                    ranges_checked += 1;
                    if !found
                        .iter()
                        .any(|node| node["minimum"] == min && node["maximum"] == max)
                    {
                        failures.push(format!("{} integer range {min}..{max} absent", row["id"]));
                    }
                }
            }
        }
    }
    assert!(
        defaults_checked > 40 && ranges_checked > 15,
        "coverage unexpectedly shrank"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn all_resource_kinds_normalize_idempotently_and_reject_unknown_root_fields() {
    fn scalar_paths(value: &Value, path: &str, paths: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, v) in map {
                    scalar_paths(
                        v,
                        &format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                        paths,
                    )
                }
            }
            Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    scalar_paths(v, &format!("{path}/{i}"), paths)
                }
            }
            _ => paths.push(path.into()),
        }
    }
    let project =
        json!({"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}});
    let normalized_project = normalize_spec("Project", "sample", &project, &json!({}))
        .unwrap()
        .value;
    let seeds = [
        ("Project", project),
        ("Blueprint", json!({"instructions":"Work","tools":[]})),
        ("Policy", json!({"rules":[]})),
        ("Shield", json!({})),
        ("Brief", json!({"template":"{{goal}}"})),
        ("Check", json!({"schema":{"type":"object"}})),
        (
            "Connector",
            json!({"type":"command","tools":[{"name":"run","description":"fixture","returns":["stdout"],"input":{"type":"object"},"argv":["echo"]}]}),
        ),
        ("Egress", json!({"allow":[]})),
        ("Routes", json!({})),
        (
            "Budget",
            json!({"limits":{"session_usd":"1"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"1"}}}}),
        ),
        ("Operations", json!({})),
        (
            "Knowledge",
            json!({"sources":[{"id":"files","paths":["**"]}]}),
        ),
        ("Cache", json!({"task_types":["review"]})),
        ("Watch", json!({})),
        (
            "Extension",
            json!({"type":"rule","run":["worker"],"timeout":"1s","protocol":1}),
        ),
    ];
    let mut mutations = 0;
    for (kind, seed) in seeds {
        let normalized = normalize_spec(kind, "sample", &seed, &normalized_project)
            .unwrap_or_else(|e| panic!("{kind}: {e:?}"))
            .value;
        assert_eq!(
            normalize_spec(kind, "sample", &normalized, &normalized_project)
                .unwrap()
                .value,
            normalized,
            "{kind}"
        );
        let mut paths = Vec::new();
        mutations += mutate_contract(kind, &normalized, &schema_document(kind).unwrap());
        scalar_paths(&normalized, "", &mut paths);
        for path in paths {
            let mut malformed = normalized.clone();
            *malformed.pointer_mut(&path).unwrap() = Value::Null;
            assert!(
                !validate_spec(kind, "sample", &malformed)
                    .unwrap()
                    .is_empty(),
                "{kind} accepted null at {path}"
            );
        }
        let mut invalid = normalized;
        invalid["__unknown_field"] = json!(true);
        assert!(
            validate_spec(kind, "sample", &invalid)
                .unwrap()
                .iter()
                .any(|e| e.code == "PLG-3104" && e.key_path == "spec.__unknown_field"),
            "{kind}"
        );
    }
    assert!(
        mutations > 100,
        "missing descriptor mutation coverage: {mutations}"
    );
}

#[test]
fn forbidden_frontend_fields_and_knowledge_dependent_default_boundaries() {
    for (kind, field) in [
        ("Project", "use"),
        ("Project", "include"),
        ("Project", "rules"),
        ("Blueprint", "use"),
    ] {
        let mut spec = json!({});
        spec[field] = json!([]);
        assert!(
            validate_spec(kind, "sample", &spec)
                .unwrap()
                .iter()
                .any(|e| e.code == "PLG-3104" && e.key_path == format!("spec.{field}"))
        );
    }
    let base = json!({"sources":[{"id":"files","paths":["**"]}]});
    let mut invalid = base.clone();
    invalid["chunking"] = json!({"max_lines":5});
    assert!(
        validate_spec("Knowledge", "sample", &invalid)
            .unwrap()
            .iter()
            .any(|e| e.code == "PLG-3107" && e.key_path == "spec.chunking.overlap_lines")
    );
    invalid["chunking"]["max_lines"] = json!(6);
    assert!(
        validate_spec("Knowledge", "sample", &invalid)
            .unwrap()
            .is_empty()
    );
    let mut invalid = base;
    invalid["chunking"] = json!({"overlap_lines":40});
    assert!(
        validate_spec("Knowledge", "sample", &invalid)
            .unwrap()
            .iter()
            .any(|e| e.code == "PLG-3107" && e.key_path == "spec.chunking.overlap_lines")
    );
}

#[test]
fn connector_branches_and_optional_object_contracts_reject_mutations() {
    let common =
        json!({"name":"run","description":"fixture","input":{"type":"object"},"returns":["value"]});
    let cases = [
        (
            json!({"type":"sql","driver":"sqlite","target":"secret://db"}),
            json!({"query":"SELECT 1"}),
        ),
        (
            json!({"type":"http","base_url":"https://example.com","auth":{"scheme":"header","header":"X-Token","secret":"secret://token"}}),
            json!({"path":"/items","params":{},"headers":{}}),
        ),
        (
            json!({"type":"file","root":"data"}),
            json!({"op":"read","path":"file.txt"}),
        ),
        (
            json!({"type":"mcp","server":{"run":["fixture"]}}),
            json!({}),
        ),
        (
            json!({"type":"mcp","server":{"extension":"fixture"}}),
            json!({}),
        ),
    ];
    let mut mutations = 0;
    for (mut spec, extra) in cases {
        let mut tool = common.clone();
        tool.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        spec["tools"] = json!([tool]);
        let normalized = normalize_spec("Connector", "sample", &spec, &json!({}))
            .unwrap()
            .value;
        mutations += mutate_contract(
            "Connector",
            &normalized,
            &schema_document("Connector").unwrap(),
        );
        assert_eq!(
            normalize_spec("Connector", "sample", &normalized, &json!({}))
                .unwrap()
                .value,
            normalized
        );
    }
    for (kind, spec) in [
        (
            "Brief",
            json!({"from":"template","values":{"goal":"Work","task_id":"task","done_criteria":["done"],"base_commit":"HEAD"}}),
        ),
        (
            "Check",
            json!({"commands":[{"id":"check","run":["fixture"],"ok_exit":[0,1]}]}),
        ),
        (
            "Extension",
            json!({"type":"rule","run":["fixture"],"timeout":"1s","protocol":1,"mode":"resident","startup_timeout":"2s"}),
        ),
        (
            "Watch",
            json!({"export":{"otlp":{"enabled":true,"endpoint":"https://example.com","headers":{"Authorization":"secret://token"}}}}),
        ),
    ] {
        let normalized = normalize_spec(kind, "sample", &spec, &json!({}))
            .unwrap()
            .value;
        mutations += mutate_contract(kind, &normalized, &schema_document(kind).unwrap());
    }
    assert!(mutations > 60, "insufficient branch mutations: {mutations}");
}
