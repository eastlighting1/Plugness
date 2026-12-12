//! Connector type dispatch, field validation and normalization.
use super::*;
use plugness_types::parameters::defaults;
use serde_json::json;

pub(super) fn validate(spec: &Value) -> Vec<SchemaError> {
    if !spec.is_object() {
        return vec![SchemaError::new("PLG-3106", "spec")];
    }
    let Some(kind) = spec.get("type") else {
        return vec![SchemaError::new("PLG-3105", "spec.type")];
    };
    let Some(kind) = kind.as_str() else {
        return vec![SchemaError::new("PLG-3106", "spec.type")];
    };
    let Some(schema) = branch(kind) else {
        return vec![SchemaError::new("PLG-3111", "spec.type")];
    };
    let mut errors = schema.validate(spec);
    for error in &mut errors {
        if error.code == "PLG-3104"
            && defaults::CONNECTOR_TYPES.iter().any(|other| {
                let schema = branch(other).unwrap().json_schema();
                let mut current = &schema;
                for part in error.key_path.split('.').skip(1) {
                    let name = part.split('[').next().unwrap();
                    let Some(property) = current["properties"].get(name) else {
                        return false;
                    };
                    current = if part.contains('[') {
                        &property["items"]
                    } else {
                        property
                    };
                }
                true
            })
        {
            error.code = "PLG-3114";
        }
    }
    errors.extend(conditions(spec));
    errors
}

pub(super) fn normalize(spec: &Value) -> Result<NormalizedSpec, Vec<SchemaError>> {
    let errors = validate(spec);
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut result = branch(spec["type"].as_str().unwrap())
        .unwrap()
        .normalize(spec)?;
    for tool in result.value["tools"].as_array_mut().unwrap() {
        let name = tool["name"].as_str().unwrap().to_owned();
        let input = tool["input"].as_object_mut().unwrap();
        if !input.contains_key("additionalProperties") {
            input.insert("additionalProperties".into(), json!(false));
            result
                .default_paths
                .push(format!("spec.tools[{name}].input.additionalProperties"));
        }
    }
    let errors = validate(&result.value);
    if errors.is_empty() {
        Ok(result)
    } else {
        Err(errors)
    }
}

pub(super) fn export() -> Value {
    let branches: Vec<Value> = defaults::CONNECTOR_TYPES
        .iter()
        .map(|kind| {
            let mut schema = branch(kind).unwrap().json_schema();
            schema["properties"]["type"]["const"] = json!(kind);
            schema["properties"]["tools"]["items"]["properties"]["input"]["properties"] =
                json!({"type":{"const":"object"},"additionalProperties":{"default":false}});
            schema["properties"]["tools"]["items"]["properties"]["input"]["required"] =
                json!(["type"]);
            if *kind == "mcp" {
                schema["properties"]["server"]["oneOf"] = json!([
                    {"required":["run"],"not":{"required":["extension"]}},
                    {"required":["extension"],"not":{"required":["run"]}}
                ]);
            }
            if *kind == "http" {
                schema["properties"]["auth"]["allOf"] = json!([
                    {"if":{"properties":{"scheme":{"const":"header"}},"required":["scheme"]},"then":{"required":["header"]}}
                ]);
            }
            let tool = &mut schema["properties"]["tools"]["items"];
            if matches!(*kind, "sql" | "http") {
                tool["allOf"] = json!([
                    {"if":{"required":["idempotency"]},"then":{"properties":{"write":{"const":true}},"required":["write"]}},
                    {"if":{"required":["status"]},"then":{"required":["idempotency"]}}
                ]);
            }
            if *kind == "http" {
                tool["allOf"].as_array_mut().unwrap().push(json!({
                    "if":{"required":["body"]},
                    "then":{"required":["method"],"properties":{"method":{"not":{"const":"GET"}}}}
                }));
                tool["properties"]["path"]["pattern"] = json!("^/");
                tool["properties"]["status"]["properties"]["path"]["pattern"] = json!("^/");
            }
            if *kind == "file" { tool["properties"]["write"]["const"] = json!(false); }
            if *kind == "command" {
                tool["allOf"] = json!([
                    {"if":{"properties":{"output":{"enum":["text","lines"]}},"required":["output"]},"then":{"properties":{"returns":{"items":{"const":"output"}}}}}
                ]);
            }
            schema
        })
        .collect();
    json!({"oneOf":branches,"x-plugness-conditional-validation":"Connector"})
}

pub(super) fn branch(kind: &str) -> Option<Schema> {
    let mut fields = vec![
        required("type", enumeration(defaults::CONNECTOR_TYPES)),
        field(
            "timeout",
            scalar(Scalar::Duration).default(json!(defaults::CONNECTOR_TIMEOUT)),
        ),
        field("code_sha256", scalar(Scalar::Hash)),
    ];
    let mut tool = vec![
        required("name", scalar(Scalar::VarName)),
        required("description", string(1, 512)),
        required("input", Schema::new(Shape::JsonSchema)),
        required(
            "returns",
            array(scalar(Scalar::ReturnField), 1, 128, Unique::Value, true).live(
                "tighten",
                "P1",
                Some("intersect"),
            ),
        ),
        field(
            "max_bytes",
            integer(1, 134217728)
                .default(json!(defaults::CONNECTOR_MAX_BYTES))
                .live("tighten", "P1", Some("min")),
        ),
        field("write", Schema::new(Shape::Boolean).default(json!(false))),
    ];
    if matches!(kind, "sql" | "http") {
        tool.push(field(
            "idempotency",
            object(vec![required("key", string(1, usize::MAX))]),
        ));
    }
    let strings = || map(Scalar::FreeKey, scalar(Scalar::ConnectorWholeValue)).default(json!({}));
    let env = || map(Scalar::EnvName, scalar(Scalar::Secret)).default(json!({}));
    let argv = || array(string(1, usize::MAX), 1, 64, Unique::None, false);
    match kind {
        "sql" => {
            fields.extend([
                required("driver", enumeration(&["sqlite"])),
                required("target", scalar(Scalar::Secret)),
            ]);
            tool.extend([
                required("query", string(1, usize::MAX)),
                field(
                    "max_rows",
                    integer(1, 100000)
                        .default(json!(defaults::CONNECTOR_MAX_ROWS))
                        .live("tighten", "P1", Some("min")),
                ),
                field(
                    "status",
                    object(vec![required("query", string(1, usize::MAX))]),
                ),
            ]);
        }
        "http" => {
            fields.extend([
                required("base_url", scalar(Scalar::Url)),
                field(
                    "auth",
                    object(vec![
                        field(
                            "scheme",
                            enumeration(&["bearer", "header"]).default(json!("bearer")),
                        ),
                        field("header", scalar(Scalar::HeaderName)),
                        required("secret", scalar(Scalar::Secret)),
                    ]),
                ),
            ]);
            tool.extend([
                field(
                    "method",
                    enumeration(&["GET", "POST", "PUT", "PATCH", "DELETE"]).default(json!("GET")),
                ),
                required("path", scalar(Scalar::ConnectorTemplate)),
                field("params", strings()),
                field(
                    "headers",
                    map(Scalar::HeaderName, string(0, usize::MAX)).default(json!({})),
                ),
                field("body", Schema::new(Shape::JsonObject)),
                field(
                    "status",
                    object(vec![
                        required("path", scalar(Scalar::ConnectorTemplate)),
                        field("params", strings()),
                    ]),
                ),
            ]);
        }
        "command" => {
            fields.extend([
                field("cwd", scalar(Scalar::Path).default(json!("."))),
                field("env", env()),
            ]);
            tool.extend([
                required(
                    "argv",
                    array(
                        scalar(Scalar::ConnectorWholeValue),
                        1,
                        64,
                        Unique::None,
                        false,
                    ),
                ),
                field(
                    "output",
                    enumeration(&["json", "text", "lines"]).default(json!("json")),
                ),
                field(
                    "ok_exit",
                    set(
                        integer(
                            -crate::canonical::MAX_SAFE_INTEGER,
                            crate::canonical::MAX_SAFE_INTEGER,
                        ),
                        usize::MAX,
                    )
                    .default(json!([0])),
                ),
            ]);
        }
        "file" => {
            fields.push(required("root", scalar(Scalar::Path)));
            tool.extend([
                required("op", enumeration(&["read", "list"])),
                required("path", scalar(Scalar::ConnectorTemplate)),
            ]);
        }
        "mcp" => {
            fields.extend([
                required(
                    "server",
                    object(vec![
                        field("run", argv()),
                        field("extension", scalar(Scalar::Name)),
                        field("env", env()),
                    ]),
                ),
                field("transport", enumeration(&["stdio"]).default(json!("stdio"))),
            ]);
        }
        _ => return None,
    }
    fields.push(required(
        "tools",
        array(
            object(tool),
            1,
            plugness_types::parameters::defaults::CONNECTOR_MAX_TOOLS,
            Unique::Key("name"),
            true,
        ),
    ));
    Some(object(fields))
}

pub(super) fn conditions(spec: &Value) -> Vec<SchemaError> {
    let mut errors = Vec::new();
    let mut push = |code, path: String| errors.push(SchemaError::new(code, path));
    let kind = spec["type"].as_str().unwrap_or("");
    if kind == "mcp" {
        if let Some(server) = spec.get("server").and_then(Value::as_object) {
            if server.contains_key("run") == server.contains_key("extension") {
                push("PLG-3114", "spec.server".into());
            }
        }
    }
    if kind == "http" {
        if let Some(auth) = spec.get("auth").and_then(Value::as_object) {
            if auth.get("scheme").and_then(Value::as_str) == Some("header")
                && !auth.contains_key("header")
            {
                push("PLG-3105", "spec.auth.header".into());
            }
            if auth.get("header").and_then(Value::as_str).is_some_and(|s| {
                ["host", "content-length", "cookie"].contains(&s.to_ascii_lowercase().as_str())
            }) {
                push("PLG-3107", "spec.auth.header".into());
            }
        }
        if spec["base_url"]
            .as_str()
            .is_some_and(|s| s.contains(['{', '}']))
        {
            push("PLG-3107", "spec.base_url".into());
        }
    }
    if let Some(tools) = spec.get("tools").and_then(Value::as_array) {
        for (i, tool) in tools.iter().enumerate() {
            let identity = tool["name"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| i.to_string());
            let path = format!("spec.tools[{identity}]");
            if let Some(input) = tool.get("input").and_then(Value::as_object) {
                if input.get("type") != Some(&json!("object")) {
                    push("PLG-3107", format!("{path}.input.type"));
                }
                if let Some(properties) = input.get("properties").and_then(Value::as_object) {
                    for (name, property) in properties {
                        if property.get("type").is_none() {
                            push(
                                "PLG-3105",
                                format!("{path}.input.properties.{}.type", engine::escape(name)),
                            );
                        }
                    }
                }
            }
            if let Some(idempotency) = tool.get("idempotency") {
                if tool.get("write") != Some(&json!(true)) {
                    push("PLG-3114", format!("{path}.idempotency"));
                }
                if let Some(key) = idempotency.get("key").and_then(Value::as_str) {
                    if tool["input"]["properties"]
                        .get(key)
                        .and_then(|v| v.get("type"))
                        != Some(&json!("string"))
                    {
                        push("PLG-3107", format!("{path}.idempotency.key"));
                    }
                }
            }
            if tool.get("status").is_some() && tool.get("idempotency").is_none() {
                push("PLG-3114", format!("{path}.status"));
            }
            if kind == "file" && tool.get("write") == Some(&json!(true)) {
                push("PLG-3114", format!("{path}.write"));
            }
            if kind == "command" && matches!(tool["output"].as_str(), Some("text" | "lines")) {
                if let Some(returns) = tool["returns"].as_array() {
                    if returns.iter().any(|v| v != "output") {
                        push("PLG-3107", format!("{path}.returns"));
                    }
                }
            }
            if kind == "http" {
                if tool.get("body").is_some() && tool["method"].as_str().unwrap_or("GET") == "GET" {
                    push("PLG-3114", format!("{path}.body"));
                }
                if let Some(headers) = tool["headers"].as_object() {
                    for (name, value) in headers {
                        if ["authorization", "cookie", "host", "content-length"]
                            .contains(&name.to_ascii_lowercase().as_str())
                        {
                            push(
                                "PLG-3107",
                                format!("{path}.headers.{}", engine::escape(name)),
                            );
                        }
                        if value.as_str().is_some_and(|s| {
                            super::connector_template::parse(s).is_ok_and(|parts| {
                                parts.iter().any(|p| {
                                    matches!(p, super::connector_template::Part::Parameter(_))
                                })
                                // Reserved URL inputs are owned by CHK-6007;
                                // other header placeholders remain a schema
                                // violation of RS-CONNECTOR-27.
                                && !parts.iter().any(|p| {
                                    matches!(p, super::connector_template::Part::Parameter(name)
                                        if tool["input"]["properties"].get(*name).is_some()
                                            && free_url_property(name))
                                })
                            })
                        }) {
                            push(
                                "PLG-3107",
                                format!("{path}.headers.{}", engine::escape(name)),
                            );
                        }
                    }
                }
            }
        }
    }
    template_conditions(spec, &mut errors);
    errors
}

fn free_url_property(name: &str) -> bool {
    ["url", "uri", "endpoint", "host", "base_url"]
        .iter()
        .any(|reserved| name.eq_ignore_ascii_case(reserved))
}

pub(crate) fn free_argument_conditions(spec: &Value, errors: &mut Vec<SchemaError>) {
    errors.extend(
        free_argument_findings(spec)
            .into_iter()
            .map(|finding| SchemaError::new("PLG-6007", finding.path)),
    );
}

#[derive(Debug)]
pub(crate) struct FreeArgumentFinding {
    pub path: String,
    pub tool: String,
    pub argument_kind: &'static str,
    pub reasons: Vec<&'static str>,
}

/// One detector feeds both semantic issues and diagnostic explanations, so
/// rendering cannot guess a cause from the path or diverge from validation.
pub(crate) fn free_argument_findings(spec: &Value) -> Vec<FreeArgumentFinding> {
    fn parameters(value: &Value, names: &mut Vec<String>) {
        match value {
            Value::String(text) => {
                if let Ok(parts) = connector_template::parse(text) {
                    names.extend(parts.into_iter().filter_map(|part| match part {
                        connector_template::Part::Parameter(name) => Some(name.to_owned()),
                        _ => None,
                    }));
                }
            }
            Value::Array(items) => items.iter().for_each(|item| parameters(item, names)),
            Value::Object(items) => items.values().for_each(|item| parameters(item, names)),
            _ => {}
        }
    }
    let Some(tools) = spec["tools"].as_array() else {
        return Vec::new();
    };
    let mut findings = Vec::new();
    for (index, tool) in tools.iter().enumerate() {
        let identity = tool["name"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| index.to_string());
        let path = format!("spec.tools[{identity}]");
        let mut push = |suffix: &str, argument_kind, reasons| {
            findings.push(FreeArgumentFinding {
                path: format!("{path}.{suffix}"),
                tool: identity.clone(),
                argument_kind,
                reasons,
            })
        };
        match spec["type"].as_str() {
            Some("sql") => {
                if let Some(properties) = tool["input"]["properties"].as_object() {
                    for name in properties.keys() {
                        if ["sql", "query", "statement", "raw_query"]
                            .iter()
                            .any(|reserved| name.eq_ignore_ascii_case(reserved))
                        {
                            push(
                                &format!("input.properties.{}", engine::escape(name)),
                                "sql",
                                vec!["reserved_input_property"],
                            );
                        }
                    }
                }
                for (query, suffix) in [
                    (&tool["query"], "query"),
                    (&tool["status"]["query"], "status.query"),
                ] {
                    if let Some(sql) = query
                        .as_str()
                        .and_then(|text| crate::sql::inspect(text).ok())
                        .filter(|sql| !sql.free_argument_reasons.is_empty())
                    {
                        push(suffix, "sql", sql.free_argument_reasons);
                    }
                }
            }
            Some("http") => {
                for field in ["path", "params", "headers", "body"] {
                    let mut names = Vec::new();
                    parameters(&tool[field], &mut names);
                    if names.iter().any(|name| {
                        tool["input"]["properties"].get(name).is_some() && free_url_property(name)
                    }) {
                        push(field, "url", vec!["reserved_url_placeholder"]);
                    }
                }
            }
            Some("command") => {
                let mut names = Vec::new();
                parameters(&tool["argv"][0], &mut names);
                if !names.is_empty() {
                    push("argv[0]", "command", vec!["parameter_as_program"]);
                }
            }
            Some("file") => {
                if let Some(first) = tool["path"]
                    .as_str()
                    .and_then(|path| path.split('/').next())
                {
                    if connector_template::parse(first).is_ok_and(|parts| {
                        matches!(parts.as_slice(), [connector_template::Part::Parameter(_)])
                    }) {
                        push("path", "path", vec!["parameter_as_path_root"]);
                    }
                }
            }
            _ => {}
        }
    }
    findings
}

fn template_conditions(spec: &Value, errors: &mut Vec<SchemaError>) {
    let kind = spec["type"].as_str().unwrap_or("");
    let Some(tools) = spec["tools"].as_array() else {
        return;
    };
    for (i, tool) in tools.iter().enumerate() {
        let identity = tool["name"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| i.to_string());
        let path = format!("spec.tools[{identity}]");
        let properties = &tool["input"]["properties"];
        if kind == "sql" {
            for (query, suffix) in [
                (&tool["query"], "query"),
                (&tool["status"]["query"], "status.query"),
            ] {
                let Some(query) = query.as_str() else {
                    continue;
                };
                let valid = crate::sql::inspect(query).is_ok_and(|sql| {
                    !sql.schema_binding_error
                        && sql
                            .parameters
                            .iter()
                            .all(|key| properties.get(*key).is_some())
                        // TC-CFG-061 assigns CHK-6007(b-e) to semantic stage,
                        // including overlapping single-statement/first-keyword
                        // failures. Structural parse/binding failures above
                        // still stop at schema stage. No free SQL is accepted:
                        // free_argument_conditions rejects it in stage 6.
                        && (!sql.free_argument_reasons.is_empty()
                            || (sql.statements == 1
                                && !sql.brace_template
                                && !sql.unsupported_binding
                                && (tool["write"] == true
                                    || sql.first_keyword.is_some_and(|word| {
                                        word.eq_ignore_ascii_case("select")
                                            || word.eq_ignore_ascii_case("with")
                                    }))))
                });
                if !valid {
                    errors.push(SchemaError::new("PLG-3107", format!("{path}.{suffix}")));
                }
            }
        } else if matches!(kind, "http" | "file" | "command") {
            for field in ["path", "params", "body", "argv", "status"] {
                if let Some(value) = tool.get(field) {
                    check_template_tree(value, properties, &format!("{path}.{field}"), errors);
                }
            }
            if kind == "http" {
                for (value, suffix) in [
                    (&tool["path"], "path"),
                    (&tool["status"]["path"], "status.path"),
                ] {
                    if let Some(value) = value.as_str() {
                        if !value.starts_with('/')
                            || value
                                .split('/')
                                .any(|segment| !super::connector_template::whole_value(segment))
                        {
                            errors.push(SchemaError::new("PLG-3107", format!("{path}.{suffix}")));
                        }
                    }
                }
            }
        }
    }
}

fn check_template_tree(
    value: &Value,
    properties: &Value,
    path: &str,
    errors: &mut Vec<SchemaError>,
) {
    match value {
        Value::String(source) => {
            let valid = super::connector_template::parse(source).is_ok_and(|parts| {
                parts.iter().all(|part| match part {
                    super::connector_template::Part::Parameter(name) => {
                        properties.get(*name).is_some()
                    }
                    _ => true,
                })
            });
            if !valid {
                errors.push(SchemaError::new("PLG-3107", path));
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                check_template_tree(item, properties, &format!("{path}[{i}]"), errors);
            }
        }
        Value::Object(object) => {
            for (key, item) in object {
                check_template_tree(
                    item,
                    properties,
                    &format!("{path}.{}", engine::escape(key)),
                    errors,
                );
            }
        }
        _ => (),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_argument_checks_cover_connector_branches_and_escaped_literals() {
        for (kind, tool, rejected) in [
            (
                "sql",
                json!({"query":"SELECT :id", "input":{"properties":{"id":{}}}}),
                false,
            ),
            (
                "sql",
                json!({"query":"SELECT 1", "input":{"properties":{"Raw_Query":{}}}}),
                true,
            ),
            ("sql", json!({"query":"SELECT * FROM :table"}), true),
            ("sql", json!({"query":"SELECT 1; DELETE FROM fixed"}), true),
            (
                "http",
                json!({"path":"/{HOST}","input":{"properties":{"HOST":{}}}}),
                true,
            ),
            (
                "http",
                json!({"body":{"nested":["{url}"]},"input":{"properties":{"url":{}}}}),
                true,
            ),
            (
                "http",
                json!({"path":"/{{url}}","input":{"properties":{"url":{}}}}),
                false,
            ),
            (
                "http",
                json!({"path":"/{id}","input":{"properties":{"id":{},"url":{}}}}),
                false,
            ),
            ("command", json!({"argv":["{program}","literal"]}), true),
            ("command", json!({"argv":["echo","{program}"]}), false),
            ("file", json!({"path":"{directory}/file.txt"}), true),
            ("file", json!({"path":"fixed/{file}"}), false),
            ("file", json!({"path":"{{directory}}/file.txt"}), false),
        ] {
            let spec = json!({"type":kind,"tools":[tool]});
            let mut errors = Vec::new();
            free_argument_conditions(&spec, &mut errors);
            assert_eq!(
                errors.iter().any(|error| error.code == "PLG-6007"),
                rejected,
                "{spec}"
            );
        }
    }

    #[test]
    fn exported_branches_include_conditional_constraints() {
        let schema = schema_document("Connector").unwrap();
        let branches = schema["oneOf"].as_array().unwrap();
        assert_eq!(branches.len(), 5);
        let http = &branches[1];
        assert_eq!(
            http["properties"]["tools"]["items"]["allOf"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            http["properties"]["auth"]["allOf"][0]["then"]["required"],
            json!(["header"])
        );
        assert_eq!(
            branches[4]["properties"]["server"]["oneOf"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            branches[3]["properties"]["tools"]["items"]["properties"]["write"]["const"],
            false
        );
        assert!(schema["$defs"].get("jsonSchemaSubset").is_some());
    }

    #[test]
    fn integrated_normalization_and_foreign_field_diagnostics() {
        let mut spec = json!({"type":"sql","driver":"sqlite","target":"secret://db","tools":[{"name":"lookup","description":"Lookup","input":{"type":"object"},"returns":["output"],"query":"SELECT 1"}]});
        let output = normalize_spec("Connector", "db", &spec, &json!({})).unwrap();
        assert_eq!(
            output.value["tools"][0]["input"]["additionalProperties"],
            false
        );
        assert!(
            output
                .default_paths
                .contains(&"spec.tools[lookup].input.additionalProperties".into())
        );
        assert_eq!(
            normalize_spec("Connector", "db", &output.value, &json!({}))
                .unwrap()
                .value,
            output.value
        );
        spec["tools"][0]["path"] = json!("/items");
        spec["tools"][0]["mystery"] = json!(true);
        let errors = validate_spec("Connector", "db", &spec).unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "PLG-3114" && e.key_path.ends_with(".path"))
        );
        assert!(
            errors
                .iter()
                .any(|e| e.code == "PLG-3104" && e.key_path.ends_with(".mystery"))
        );
    }

    #[test]
    fn templates_resolve_declared_properties_and_keep_sql_quotes_literal() {
        let mut spec = json!({"type":"sql","tools":[{"name":"lookup","input":{"type":"object","properties":{"id":{"type":"string"}}},"query":"SELECT ':ignored' WHERE id=:id"}]});
        assert!(conditions(&spec).is_empty());
        for query in [
            "SELECT :missing",
            "SELECT {id}",
            "DELETE FROM t WHERE id=:id",
        ] {
            spec["tools"][0]["query"] = json!(query);
            assert!(
                conditions(&spec)
                    .iter()
                    .any(|e| e.key_path == "spec.tools[lookup].query")
            );
        }
        spec["type"] = json!("http");
        spec["tools"][0]["path"] = json!("/items/{id}");
        assert!(conditions(&spec).is_empty());
        spec["tools"][0]["body"] = json!({"nested":["{missing}"]});
        spec["tools"][0]["method"] = json!("POST");
        assert!(
            conditions(&spec)
                .iter()
                .any(|e| e.key_path == "spec.tools[lookup].body.nested[0]")
        );
        spec["tools"][0].as_object_mut().unwrap().remove("body");
        spec["tools"][0]["path"] = json!("/prefix-{id}");
        assert!(
            conditions(&spec)
                .iter()
                .any(|e| e.key_path == "spec.tools[lookup].path")
        );
    }

    #[test]
    fn binding_contract_rejects_unsupported_markers_and_checks_header_properties() {
        let mut sql = json!({"type":"sql","tools":[{"name":"lookup","input":{"type":"object","properties":{"id":{"type":"string"},"caf":{"type":"string"},"café":{"type":"string"},"a$b":{"type":"string"}}},"query":"SELECT :id"}]});
        for query in [
            "SELECT :id",
            "SELECT :café",
            "SELECT :a$b",
            "SELECT '@id $id :bad ?' WHERE x=:id; -- ignored @id",
        ] {
            sql["tools"][0]["query"] = json!(query);
            assert!(conditions(&sql).is_empty(), "{query}");
        }
        for query in [
            "SELECT @id",
            "SELECT $id",
            "SELECT :",
            "SELECT :id::other",
            "SELECT :id(suffix)",
        ] {
            sql["tools"][0]["query"] = json!(query);
            assert!(
                conditions(&sql)
                    .iter()
                    .any(|e| e.code == "PLG-3107" && e.key_path == "spec.tools[lookup].query"),
                "{query}"
            );
        }
        sql["tools"][0]["query"] = json!("SELECT :café");
        sql["tools"][0]["input"]["properties"]
            .as_object_mut()
            .unwrap()
            .remove("café");
        assert!(
            conditions(&sql)
                .iter()
                .any(|e| e.key_path == "spec.tools[lookup].query")
        );
        let mut http = json!({"type":"http","tools":[{"name":"get","path":"/items/{id}","headers":{"X-Trace":"{missing}"},"input":{"type":"object","properties":{"id":{"type":"string"}}}}]});
        assert!(
            conditions(&http)
                .iter()
                .any(|e| e.code == "PLG-3107" && e.key_path == "spec.tools[get].headers.X-Trace")
        );
        http["tools"][0]["headers"]["X-Trace"] = json!("{id}");
        assert!(
            conditions(&http)
                .iter()
                .any(|e| e.key_path == "spec.tools[get].headers.X-Trace")
        );
        http["tools"][0]["headers"]["X-Trace"] = json!("literal trace");
        assert!(conditions(&http).is_empty());
    }

    #[test]
    fn sql_free_argument_catalogue_reaches_semantic_stage_with_schema_errors_preserved() {
        use crate::{semantic, validation};
        use std::collections::BTreeSet;
        let run = |query: &str, property: &str| {
            let mut properties = serde_json::Map::new();
            properties.insert("id".into(), json!({"type":"string"}));
            properties.insert(property.into(), json!({"type":"string"}));
            let document = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
                {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
                {"kind":"Connector","name":"db","spec":{"type":"sql","driver":"sqlite","target":"secret://db","tools":[{"name":"lookup","description":"Lookup","input":{"type":"object","properties":properties},"returns":["output"],"query":query}]}}
            ]});
            validation::inspect(
                &serde_json::to_vec(&document).unwrap(),
                Some(&"config.json".parse().unwrap()),
                &BTreeSet::new(),
                &semantic::ToolClasses::default(),
            )
            .unwrap()
        };
        // TC-CFG-061(a): each case-insensitive forbidden property has its own
        // semantic diagnostic, after successful schema normalization.
        for property in ["sql", "Query", "statement", "raw_query"] {
            let validation::Outcome::SemanticErrors { report, .. } = run("SELECT :id", property)
            else {
                panic!("{property} must reach semantic validation");
            };
            assert_eq!(
                report
                    .issues
                    .iter()
                    .filter(|e| e.code == "PLG-6007")
                    .count(),
                1
            );
        }
        // TC-CFG-061(b-e), each independently and with all inputs declared.
        for query in [
            "SELECT {{t}} FROM x",
            "SELECT }} FROM x",
            "SELECT ${x}",
            "SELECT %s",
            "SELECT %(n)s",
            "SELECT * FROM x WHERE a = ?",
            ":id",
            "SELECT * FROM :id",
            "SELECT * FROM x JOIN :id",
            "INSERT INTO :id VALUES (1)",
            "UPDATE :id SET a = 1",
            "CREATE TABLE :id (n)",
            "SELECT 1; DROP TABLE x",
        ] {
            let outcome = run(query, "id");
            let validation::Outcome::SemanticErrors { report, .. } = outcome else {
                panic!("{query}: {outcome:?}");
            };
            assert_eq!(
                report
                    .issues
                    .iter()
                    .filter(|e| e.code == "PLG-6007")
                    .count(),
                1,
                "{query}"
            );
        }
        for query in [
            "SELECT '{{x}}' FROM x WHERE n = '?'",
            "SELECT name FROM users WHERE id = :id",
            "SELECT 1;",
            "SELECT 'a;b' FROM x WHERE id = :id",
            "SELECT :id; -- ignored ? :query",
            "WITH x AS (SELECT :id) SELECT * FROM x",
        ] {
            let outcome = run(query, "id");
            assert!(
                matches!(outcome, validation::Outcome::Incomplete { .. }),
                "{query}: {outcome:?}"
            );
        }
        // Independent schema failures still take priority even alongside a
        // semantic hazard: missing parameter, unsupported binding, bad quote.
        for query in [
            "SELECT :missing; SELECT 2",
            "SELECT @id, ?",
            "SELECT $id, {{x}}",
            "SELECT 'unterminated ?",
            "DELETE FROM t WHERE id=:id",
            "SELECT {id}",
        ] {
            let outcome = run(query, "id");
            assert!(
                matches!(outcome,validation::Outcome::SchemaErrors(ref errors) if errors.iter().any(|e| e.code == "PLG-3107")),
                "{query}: {outcome:?}"
            );
        }
    }

    #[test]
    fn reserved_url_header_is_semantic_but_other_header_parameters_remain_schema_errors() {
        use crate::{semantic, validation};
        use std::collections::BTreeSet;
        for (header, semantic_error) in
            [("{endpoint}", true), ("{id}", false), ("{missing}", false)]
        {
            let document = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
                {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
                {"kind":"Connector","name":"api","spec":{"type":"http","base_url":"https://api.example.com","tools":[{"name":"get","description":"Get","input":{"type":"object","properties":{"id":{"type":"string"},"endpoint":{"type":"string"}}},"returns":["output"],"path":"/items/{id}","headers":{"X-Target":header}}]}}
            ]});
            let outcome = validation::inspect(
                &serde_json::to_vec(&document).unwrap(),
                Some(&"config.json".parse().unwrap()),
                &BTreeSet::new(),
                &semantic::ToolClasses::default(),
            )
            .unwrap();
            if semantic_error {
                assert!(
                    matches!(outcome,validation::Outcome::SemanticErrors { ref report, .. } if report.issues.iter().any(|e| e.code == "PLG-6007")),
                    "{outcome:?}"
                );
            } else {
                assert!(
                    matches!(outcome,validation::Outcome::SchemaErrors(ref errors) if errors.iter().any(|e| e.code == "PLG-3107")),
                    "{outcome:?}"
                );
            }
        }
    }

    #[test]
    fn non_sql_free_argument_catalogue_runs_through_ordered_validation() {
        use crate::{semantic, validation};
        use std::collections::BTreeSet;
        for (kind, extra, fields, rejected) in [
            (
                "http",
                json!({"base_url":"https://api.example.com"}),
                json!({"path":"/{url}"}),
                true,
            ),
            (
                "http",
                json!({"base_url":"https://api.example.com"}),
                json!({"path":"/items/{id}","params":{"target":"{host}"}}),
                true,
            ),
            (
                "http",
                json!({"base_url":"https://api.example.com"}),
                json!({"path":"/items/{id}","headers":{"X-Target":"{endpoint}"}}),
                true,
            ),
            (
                "http",
                json!({"base_url":"https://api.example.com"}),
                json!({"path":"/items/{id}","method":"POST","body":{"nested":[{"target":"{base_url}"}]}}),
                true,
            ),
            (
                "http",
                json!({"base_url":"https://api.example.com"}),
                json!({"path":"/items/{id}"}),
                false,
            ),
            ("command", json!({}), json!({"argv":["{prog}","--x"]}), true),
            ("command", json!({}), json!({"argv":["git","{id}"]}), false),
            (
                "file",
                json!({"root":"docs"}),
                json!({"op":"read","path":"{dir}/a.txt"}),
                true,
            ),
            (
                "file",
                json!({"root":"docs"}),
                json!({"op":"read","path":"docs/{id}.md"}),
                false,
            ),
        ] {
            let mut spec = extra;
            spec["type"] = json!(kind);
            let mut tool = fields;
            tool["name"] = json!("lookup");
            tool["description"] = json!("Lookup");
            tool["returns"] = json!(["output"]);
            tool["input"] = json!({"type":"object","properties":{"id":{"type":"string"},"url":{"type":"string"},"host":{"type":"string"},"endpoint":{"type":"string"},"base_url":{"type":"string"},"prog":{"type":"string"},"dir":{"type":"string"}}});
            spec["tools"] = json!([tool]);
            let document = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
                {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
                {"kind":"Connector","name":"service","spec":spec}
            ]});
            let outcome = validation::inspect(
                &serde_json::to_vec(&document).unwrap(),
                Some(&"config.json".parse().unwrap()),
                &BTreeSet::new(),
                &semantic::ToolClasses::default(),
            )
            .unwrap();
            if rejected {
                assert!(
                    matches!(outcome,validation::Outcome::SemanticErrors { ref report, .. } if report.issues.iter().filter(|e| e.code == "PLG-6007").count() == 1),
                    "{kind}: {outcome:?}"
                );
            } else {
                assert!(
                    matches!(outcome, validation::Outcome::Incomplete { .. }),
                    "{kind}: {outcome:?}"
                );
            }
        }
    }

    #[test]
    fn cross_field_checks_report_precise_paths() {
        let input = json!({"type":"http","auth":{"scheme":"header","secret":"secret://token"},"tools":[{"name":"send","input":{"type":"array","properties":{"id":{}}},"idempotency":{"key":"id"},"body":{},"headers":{"hOsT":"x"}}]});
        let errors = conditions(&input);
        for path in [
            "spec.auth.header",
            "spec.tools[send].input.type",
            "spec.tools[send].input.properties.id.type",
            "spec.tools[send].idempotency",
            "spec.tools[send].idempotency.key",
            "spec.tools[send].body",
            "spec.tools[send].headers.hOsT",
        ] {
            assert!(errors.iter().any(|e| e.key_path == path), "{path}");
        }
        assert!(
            conditions(&json!({"type":"mcp","server":{}}))
                .iter()
                .any(|e| e.code == "PLG-3114")
        );
        assert!(conditions(&json!({"type":"mcp","server":{"run":["server"]}})).is_empty());
    }

    #[test]
    fn branches_apply_only_their_own_defaults() {
        for (kind, extra, tool_extra) in [
            (
                "sql",
                json!({"driver":"sqlite","target":"secret://db"}),
                json!({"query":"SELECT 1"}),
            ),
            (
                "http",
                json!({"base_url":"https://example.com"}),
                json!({"path":"/items"}),
            ),
            ("command", json!({}), json!({"argv":["echo","hello"]})),
            (
                "file",
                json!({"root":"data"}),
                json!({"op":"read","path":"item.txt"}),
            ),
            ("mcp", json!({"server":{"extension":"server"}}), json!({})),
        ] {
            let mut input = extra;
            input["type"] = json!(kind);
            let mut tool = tool_extra;
            tool["name"] = json!("lookup");
            tool["description"] = json!("Lookup");
            tool["input"] = json!({"type":"object"});
            tool["returns"] = json!(["output"]);
            input["tools"] = json!([tool]);
            let schema = branch(kind).unwrap();
            let output = schema.normalize(&input).unwrap().value;
            assert_eq!(output["timeout"], "30s");
            assert_eq!(output["tools"][0]["max_bytes"], 1048576);
            assert_eq!(output["tools"][0]["write"], false);
            assert_eq!(output["tools"][0].get("max_rows").is_some(), kind == "sql");
            assert_eq!(output["tools"][0].get("method").is_some(), kind == "http");
            assert_eq!(output.get("cwd").is_some(), kind == "command");
            assert_eq!(output.get("transport").is_some(), kind == "mcp");
        }
    }
}
