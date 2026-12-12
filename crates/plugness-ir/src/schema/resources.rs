//! Additional resource types from Annex B field tables. Runtime behavior lives elsewhere.
use super::*;
use plugness_types::parameters::defaults;
use serde_json::json;

pub(super) fn egress() -> Schema {
    object(vec![
        required(
            "allow",
            set(scalar(Scalar::HostPattern), 1024).live("tighten", "P1", Some("intersect")),
        ),
        field(
            "allow_ip",
            set(scalar(Scalar::IpOrCidr), usize::MAX)
                .default(json!([]))
                .live("tighten", "P1", Some("intersect")),
        ),
        field(
            "ports",
            set(integer(1, 65535), usize::MAX)
                .default(json!(defaults::EGRESS_PORTS))
                .live("tighten", "P1", Some("intersect")),
        ),
        field(
            "max_response_bytes",
            integer(1, 2147483647)
                .default(json!(defaults::EGRESS_MAX_RESPONSE_BYTES))
                .live("tighten", "P1", Some("min")),
        ),
        field(
            "max_request_bytes",
            integer(1, 2147483647)
                .default(json!(defaults::EGRESS_MAX_REQUEST_BYTES))
                .live("tighten", "P1", Some("min")),
        ),
        field("requires", scalar(Scalar::Level).default(json!("L1"))),
    ])
}

pub(super) fn budget() -> Schema {
    object(vec![
        required(
            "limits",
            object(
                ["session_usd", "task_usd", "domain_usd", "day_usd"]
                    .into_iter()
                    .map(|name| {
                        field(
                            name,
                            scalar(Scalar::Money).live("approval", "P2", Some("min")),
                        )
                    })
                    .collect(),
            )
            .live("approval", "P2", Some("min")),
        ),
        required(
            "pricing",
            object(vec![
                required("version", string(1, 64)),
                required(
                    "models",
                    Schema::new(Shape::Map {
                        key: Scalar::FreeKey,
                        min: 1,
                        max: 256,
                        value: Box::new(object(vec![
                            required("input_per_mtok", scalar(Scalar::Money)),
                            required("output_per_mtok", scalar(Scalar::Money)),
                            field("cache_read_per_mtok", scalar(Scalar::Money)),
                            field("cache_write_per_mtok", scalar(Scalar::Money)),
                            field("max_output_tokens", integer(1, 10000000)),
                        ])),
                    }),
                ),
            ]),
        ),
        field(
            "on_exhausted",
            enumeration(&["waiting", "failed"]).default(json!(defaults::BUDGET_ON_EXHAUSTED)),
        ),
        field(
            "waiting_timeout",
            scalar(Scalar::Duration).default(json!(defaults::BUDGET_WAITING_TIMEOUT)),
        ),
    ])
}

pub(super) fn knowledge() -> Schema {
    object(vec![
        required(
            "sources",
            array(
                object(vec![
                    required("id", scalar(Scalar::RuleId)),
                    required(
                        "paths",
                        array(scalar(Scalar::Glob), 1, 256, Unique::Value, true),
                    ),
                    field(
                        "exclude",
                        set(scalar(Scalar::Glob), usize::MAX).default(json!([])),
                    ),
                ]),
                1,
                64,
                Unique::Key("id"),
                true,
            ),
        ),
        field(
            "chunking",
            object(vec![
                field(
                    "strategy",
                    enumeration(&["lines", "paragraphs", "headings"])
                        .default(json!(defaults::KNOWLEDGE_CHUNK_STRATEGY)),
                ),
                field(
                    "max_lines",
                    integer(1, 2000).default(json!(defaults::KNOWLEDGE_MAX_LINES)),
                ),
                field(
                    "overlap_lines",
                    integer(0, 100).default(json!(defaults::KNOWLEDGE_OVERLAP_LINES)),
                ),
            ])
            .default(json!({})),
        ),
        field(
            "search",
            object(vec![
                field(
                    "mode",
                    enumeration(&["keyword", "vector", "hybrid"])
                        .default(json!(defaults::KNOWLEDGE_SEARCH_MODE)),
                ),
                field(
                    "top_k",
                    integer(1, 50).default(json!(defaults::KNOWLEDGE_TOP_K)),
                ),
                field(
                    "min_score",
                    integer(0, i64::from(defaults::PERMILLE_MAX))
                        .default(json!(defaults::KNOWLEDGE_MIN_SCORE)),
                ),
                field(
                    "snippet_max_chars",
                    integer(1, 10000).default(json!(defaults::KNOWLEDGE_SNIPPET_MAX_CHARS)),
                ),
            ])
            .default(json!({})),
        ),
        field(
            "pin",
            object(vec![field(
                "index_version",
                integer(1, crate::canonical::MAX_SAFE_INTEGER),
            )]),
        ),
        field(
            "max_file_bytes",
            integer(1, 134217728).default(json!(defaults::KNOWLEDGE_MAX_FILE_BYTES)),
        ),
    ])
}

pub(super) fn cache() -> Schema {
    object(vec![
        required(
            "task_types",
            array(scalar(Scalar::TaskType), 1, 64, Unique::Value, true),
        ),
        field(
            "ttl",
            scalar(Scalar::Duration)
                .default(json!(defaults::CACHE_TTL))
                .live("free", "P3", None),
        ),
        field("data_version", string(0, 64).default(json!(""))),
        field(
            "max_entries",
            integer(1, 10000000).default(json!(defaults::CACHE_MAX_ENTRIES)),
        ),
    ])
}

pub(super) fn conditions(kind: &str, spec: &Value, errors: &mut Vec<SchemaError>) {
    if kind == "Check" && spec.get("schema").is_none() && spec.get("commands").is_none() {
        errors.push(SchemaError::new("PLG-3115", "spec"));
    }
    if kind == "Routes" {
        if let Some(classify) = spec.pointer("/intent/classify").and_then(Value::as_object) {
            let enabled = classify
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if enabled != classify.contains_key("choices") {
                errors.push(SchemaError::new("PLG-3114", "spec.intent.classify.choices"));
            }
        }
        if let Some(routes) = spec.pointer("/hub/routes").and_then(Value::as_array) {
            for (i, route) in routes.iter().enumerate() {
                if route
                    .get("cross_domain")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    continue;
                }
                if let (Some(from), Some(to)) = (
                    route
                        .get("from")
                        .and_then(Value::as_str)
                        .and_then(|s| s.split_once('@')),
                    route
                        .get("to")
                        .and_then(Value::as_str)
                        .and_then(|s| s.split_once('@')),
                ) {
                    if from.1 != "*" && from.1 != to.1 {
                        errors.push(SchemaError::new(
                            "PLG-3115",
                            format!("spec.hub.routes[{i}]"),
                        ));
                    }
                }
            }
        }
    }
    if kind == "Shield" {
        if let (Some(flag), Some(block)) = (
            spec.pointer("/input/classifier/flag_threshold")
                .and_then(Value::as_i64),
            spec.pointer("/input/classifier/block_threshold")
                .and_then(Value::as_i64),
        ) {
            if block < flag {
                errors.push(SchemaError::new(
                    "PLG-3115",
                    "spec.input.classifier.block_threshold",
                ));
            }
        }
    }
    if kind == "Watch" {
        let enabled = spec
            .pointer("/export/otlp/enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if enabled != spec.pointer("/export/otlp/endpoint").is_some() {
            errors.push(SchemaError::new("PLG-3114", "spec.export.otlp.endpoint"));
        }
    }
    if kind == "Extension"
        && spec
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or(defaults::EXTENSION_MODE)
            != "resident"
        && spec.get("startup_timeout").is_some()
    {
        errors.push(SchemaError::new("PLG-3114", "spec.startup_timeout"));
    }
    if kind == "Budget"
        && spec
            .get("limits")
            .and_then(Value::as_object)
            .is_some_and(|limits| limits.is_empty())
    {
        errors.push(SchemaError::new("PLG-3115", "spec.limits"));
    }
    if kind == "Knowledge" {
        let max = spec
            .pointer("/chunking/max_lines")
            .and_then(Value::as_i64)
            .unwrap_or(
                i64::try_from(defaults::KNOWLEDGE_MAX_LINES).expect("catalog maximum fits i64"),
            );
        let overlap = spec
            .pointer("/chunking/overlap_lines")
            .and_then(Value::as_i64)
            .unwrap_or(
                i64::try_from(defaults::KNOWLEDGE_OVERLAP_LINES).expect("catalog overlap fits i64"),
            );
        if overlap >= max {
            errors.push(SchemaError::new("PLG-3107", "spec.chunking.overlap_lines"));
        }
    }
}

pub(super) fn shield() -> Schema {
    object(vec![
        field(
            "on_flag",
            enumeration(&["mark", "ask", "deny"])
                .default(json!(defaults::SHIELD_ON_FLAG))
                .live("tighten", "P1", Some("stricter")),
        ),
        field(
            "input",
            object(vec![
                field(
                    "patterns",
                    array(
                        object(vec![
                            required("id", scalar(Scalar::RuleId)),
                            required("regex", scalar(Scalar::Regex)),
                            required("action", enumeration(&["flag", "block"])),
                            field(
                                "applies_to",
                                set(
                                    enumeration(&[
                                        "user",
                                        "tool_result",
                                        "retrieval",
                                        "agent_message",
                                    ]),
                                    usize::MAX,
                                )
                                .default(json!([
                                    "user",
                                    "tool_result",
                                    "retrieval",
                                    "agent_message"
                                ])),
                            ),
                        ]),
                        0,
                        256,
                        Unique::Key("id"),
                        true,
                    )
                    .default(json!([]))
                    .live("tighten", "P1", Some("union")),
                ),
                field(
                    "max_bytes",
                    integer(1, 134217728)
                        .default(json!(defaults::SHIELD_INPUT_MAX_BYTES))
                        .live("tighten", "P1", Some("min")),
                ),
                field(
                    "allowed_mime",
                    set(scalar(Scalar::MimeType), usize::MAX)
                        .default(json!(defaults::SHIELD_INPUT_ALLOWED_MIME))
                        .live("tighten", "P1", Some("intersect")),
                ),
                field(
                    "classifier",
                    object(vec![
                        required(
                            "flag_threshold",
                            integer(0, i64::from(defaults::PERMILLE_MAX)).live(
                                "tighten",
                                "P1",
                                Some("min"),
                            ),
                        ),
                        required(
                            "block_threshold",
                            integer(0, i64::from(defaults::PERMILLE_MAX)).live(
                                "tighten",
                                "P1",
                                Some("min"),
                            ),
                        ),
                    ]),
                ),
            ])
            .default(json!({})),
        ),
        field(
            "output",
            object(vec![
                field(
                    "pii",
                    object(vec![field(
                        "patterns",
                        array(
                            object(vec![
                                required("id", scalar(Scalar::RuleId)),
                                required("regex", scalar(Scalar::Regex)),
                                field("label", string(1, 64)),
                            ]),
                            0,
                            256,
                            Unique::Key("id"),
                            true,
                        )
                        .default(json!([]))
                        .live("tighten", "P1", Some("union")),
                    )])
                    .default(json!({})),
                ),
                field(
                    "external",
                    Schema::new(Shape::Boolean).default(json!(false)),
                ),
                field(
                    "allowed_paths",
                    set(scalar(Scalar::Glob), usize::MAX)
                        .default(json!(defaults::SHIELD_OUTPUT_ALLOWED_PATHS))
                        .live("tighten", "P1", Some("intersect")),
                ),
            ])
            .default(json!({})),
        ),
    ])
}

pub(super) fn operations() -> Schema {
    let free = |s: Schema| s.live("free", "P3", None);
    let duration = |s| scalar(Scalar::Duration).default(json!(s));
    object(vec![
        field(
            "dispatch",
            free(
                object(vec![
                    field(
                        "max_concurrent",
                        free(integer(1, 1024).default(json!(defaults::DISPATCH_MAX_CONCURRENT))),
                    ),
                    field("lease", duration(defaults::DISPATCH_LEASE)),
                    field("heartbeat", duration(defaults::DISPATCH_HEARTBEAT)),
                    field(
                        "policies",
                        array(
                            object(vec![
                                required("id", scalar(Scalar::RuleId)),
                                required("blueprint", scalar(Scalar::Name)),
                                field("min_queue", integer(1, 100000).default(json!(1))),
                            ]),
                            0,
                            usize::MAX,
                            Unique::Key("id"),
                            true,
                        )
                        .default(json!([])),
                    ),
                ])
                .default(json!({})),
            ),
        ),
        field(
            "scale",
            free(
                object(vec![
                    field(
                        "max",
                        free(integer(1, 1024).default(json!(defaults::SCALE_MAX))),
                    ),
                    field(
                        "k",
                        free(integer(1, 1000).default(json!(defaults::SCALE_K))),
                    ),
                    field("interval", free(duration(defaults::SCALE_INTERVAL))),
                    field("idle_timeout", free(duration(defaults::SCALE_IDLE_TIMEOUT))),
                    field(
                        "retries",
                        free(
                            object(vec![
                                field(
                                    "max",
                                    free(
                                        integer(0, 100).default(json!(defaults::SCALE_RETRIES_MAX)),
                                    ),
                                ),
                                field("backoff_base", free(duration(defaults::SCALE_BACKOFF_BASE))),
                                field("backoff_cap", free(duration(defaults::SCALE_BACKOFF_CAP))),
                                field(
                                    "jitter_permille",
                                    free(
                                        integer(0, i64::from(defaults::PERMILLE_MAX))
                                            .default(json!(defaults::SCALE_JITTER_PERMILLE)),
                                    ),
                                ),
                            ])
                            .default(json!({})),
                        ),
                    ),
                ])
                .default(json!({})),
            ),
        ),
    ])
}

pub(super) fn watch() -> Schema {
    object(vec![
        field(
            "export",
            object(vec![field(
                "otlp",
                object(vec![
                    field(
                        "enabled",
                        Schema::new(Shape::Boolean).default(json!(defaults::WATCH_OTLP_ENABLED)),
                    ),
                    field("endpoint", scalar(Scalar::Url)),
                    field(
                        "protocol",
                        enumeration(&["grpc", "http_protobuf"]).default(json!("http_protobuf")),
                    ),
                    field(
                        "headers",
                        map(Scalar::FreeKey, scalar(Scalar::Secret)).default(json!({})),
                    ),
                    field(
                        "interval",
                        scalar(Scalar::Duration).default(json!(defaults::WATCH_INTERVAL)),
                    ),
                ])
                .default(json!({})),
            )])
            .default(json!({})),
        ),
        field(
            "alarms",
            array(
                object(vec![
                    required("id", scalar(Scalar::RuleId)),
                    required(
                        "metric",
                        enumeration(&[
                            "decision_latency_ms",
                            "tokens_input",
                            "tokens_output",
                            "cost_micro_usd",
                            "task_success_permille",
                            "decisions_allow",
                            "decisions_ask",
                            "decisions_deny",
                        ]),
                    ),
                    required("op", enumeration(&["gt", "gte", "lt", "lte"])),
                    required(
                        "threshold",
                        integer(
                            -crate::canonical::MAX_SAFE_INTEGER,
                            crate::canonical::MAX_SAFE_INTEGER,
                        )
                        .live("free", "P3", None),
                    ),
                    field(
                        "window",
                        scalar(Scalar::Duration).default(json!(defaults::WATCH_WINDOW)),
                    ),
                    field("domain", scalar(Scalar::Domain)),
                    field("blueprint", scalar(Scalar::Name)),
                ]),
                0,
                256,
                Unique::Key("id"),
                true,
            )
            .default(json!([])),
        ),
    ])
}

pub(super) fn extension() -> Schema {
    object(vec![
        required(
            "type",
            enumeration(&[
                "rule",
                "connector",
                "check",
                "scanner",
                "classifier",
                "backend",
            ]),
        ),
        required("run", array(string(1, 1024), 1, 64, Unique::None, false)),
        required("timeout", scalar(Scalar::Duration)),
        required(
            "protocol",
            integer(defaults::EXTENSION_PROTOCOL, defaults::EXTENSION_PROTOCOL),
        ),
        field(
            "mode",
            enumeration(&["command", "resident"]).default(json!(defaults::EXTENSION_MODE)),
        ),
        field(
            "env",
            set(string(0, usize::MAX), usize::MAX).default(json!([])),
        ),
        field("cwd", scalar(Scalar::Path)),
        field("code_sha256", scalar(Scalar::Hash)),
        field("startup_timeout", scalar(Scalar::Duration)),
    ])
}

pub(super) fn export_conditions(kind: &str, value: &mut Value) {
    if kind == "Check" {
        value["anyOf"] = json!([{"required":["schema"]},{"required":["commands"]}]);
    }
    if kind == "Routes" {
        value["properties"]["intent"]["properties"]["classify"]["allOf"] = json!([{"if":{"required":["enabled"],"properties":{"enabled":{"const":true}}},"then":{"required":["choices"]},"else":{"not":{"required":["choices"]}}}]);
    }
    if kind == "Watch" {
        value["properties"]["export"]["properties"]["otlp"]["allOf"] = json!([{
            "if":{"required":["enabled"],"properties":{"enabled":{"const":true}}},"then":{"required":["endpoint"]},"else":{"not":{"required":["endpoint"]}}
        }]);
    }
    if kind == "Extension" {
        value["allOf"] = json!([{
            "if":{"required":["mode"],"properties":{"mode":{"const":"resident"}}},"then":{"properties":{"startup_timeout":{"default":defaults::EXTENSION_STARTUP_TIMEOUT}}},"else":{"not":{"required":["startup_timeout"]}}
        }]);
    }
}

pub(super) fn check() -> Schema {
    object(vec![
        field("schema", Schema::new(Shape::JsonSchema)),
        field(
            "commands",
            array(
                object(vec![
                    required("id", scalar(Scalar::RuleId)),
                    required("run", array(string(1, 1024), 1, 64, Unique::None, false)),
                    field(
                        "timeout",
                        scalar(Scalar::Duration).default(json!(defaults::CHECK_COMMAND_TIMEOUT)),
                    ),
                    field("cwd", scalar(Scalar::Path).default(json!("."))),
                    field(
                        "ok_exit",
                        set(integer(0, 255), usize::MAX).default(json!(defaults::CHECK_OK_EXIT)),
                    ),
                ]),
                0,
                16,
                Unique::Key("id"),
                false,
            )
            .default(json!([])),
        ),
        field(
            "no_progress",
            object(vec![
                field(
                    "same_call",
                    integer(2, 1000)
                        .default(json!(defaults::CHECK_SAME_CALL))
                        .live("tighten", "P1", Some("min")),
                ),
                field(
                    "idle_turns",
                    integer(1, 1000)
                        .default(json!(defaults::CHECK_IDLE_TURNS))
                        .live("tighten", "P1", Some("min")),
                ),
            ])
            .default(json!({})),
        ),
        field(
            "retries",
            integer(0, 100)
                .default(json!(defaults::CHECK_RETRIES))
                .live("tighten", "P1", Some("min")),
        ),
        field(
            "auto_accept",
            Schema::new(Shape::Boolean).default(json!(false)),
        ),
        field(
            "extensions",
            set(scalar(Scalar::Name), usize::MAX).default(json!([])),
        ),
    ])
}

pub(super) fn routes() -> Schema {
    let free = |schema: Schema| schema.live("free", "P3", None);
    object(vec![
        field(
            "intent",
            free(object(vec![
                field(
                    "task_types",
                    free(map(Scalar::TaskType, free(scalar(Scalar::Name))).default(json!({}))),
                ),
                field(
                    "keywords",
                    free(
                        array(
                            object(vec![
                                required("id", free(scalar(Scalar::RuleId))),
                                required(
                                    "any",
                                    free(array(string(1, 128), 1, 64, Unique::Value, true)),
                                ),
                                required("blueprint", free(scalar(Scalar::Name))),
                            ]),
                            0,
                            512,
                            Unique::Key("id"),
                            false,
                        )
                        .default(json!([])),
                    ),
                ),
                field(
                    "classify",
                    free(object(vec![
                        field(
                            "enabled",
                            free(Schema::new(Shape::Boolean).default(json!(false))),
                        ),
                        field(
                            "choices",
                            free(array(
                                scalar(Scalar::Name),
                                1,
                                usize::MAX,
                                Unique::Value,
                                true,
                            )),
                        ),
                        field(
                            "class",
                            free(scalar(Scalar::Name).default(json!("standard"))),
                        ),
                    ])),
                ),
                field(
                    "on_no_match",
                    free(
                        enumeration(&["human_review", "reject"])
                            .default(json!(defaults::ROUTES_ON_NO_MATCH)),
                    ),
                ),
            ])),
        ),
        field(
            "hub",
            free(object(vec![
                field(
                    "routes",
                    free(
                        array(
                            object(vec![
                                required("id", free(scalar(Scalar::RuleId))),
                                required("from", free(scalar(Scalar::HandlePattern))),
                                required("to", free(scalar(Scalar::Handle))),
                                field(
                                    "types",
                                    free(
                                        set(
                                            enumeration(&[
                                                "assign", "amend", "question", "progress",
                                                "submit", "cancel",
                                            ]),
                                            usize::MAX,
                                        )
                                        .default(json!([
                                            "assign", "amend", "question", "progress", "submit",
                                            "cancel"
                                        ])),
                                    ),
                                ),
                                field(
                                    "cross_domain",
                                    free(Schema::new(Shape::Boolean).default(json!(false))),
                                ),
                            ]),
                            0,
                            1024,
                            Unique::Key("id"),
                            false,
                        )
                        .default(json!([])),
                    ),
                ),
                field(
                    "queue_limit",
                    free(integer(1, 1000000).default(json!(defaults::HUB_QUEUE_LIMIT))),
                ),
                field(
                    "max_payload_bytes",
                    free(integer(1, 16777216).default(json!(defaults::HUB_MAX_PAYLOAD_BYTES))),
                ),
            ])),
        ),
    ])
}

pub(super) fn dependent_defaults(kind: &str, name: &str, result: &mut NormalizedSpec) {
    if kind == "Extension" {
        if result.value.get("cwd").is_none() {
            result.value["cwd"] = json!(format!("plugness_ext/{name}"));
            result.default_paths.push("spec.cwd".into());
        }
        if result.value["mode"] == "resident" && result.value.get("startup_timeout").is_none() {
            result.value["startup_timeout"] = json!(defaults::EXTENSION_STARTUP_TIMEOUT);
            result.default_paths.push("spec.startup_timeout".into());
        }
    }
    if kind == "Shield" {
        for entry in result.value["output"]["pii"]["patterns"]
            .as_array_mut()
            .expect("validated PII array")
        {
            if entry.get("label").is_none() {
                entry["label"] = entry["id"].clone();
                result.default_paths.push(format!(
                    "spec.output.pii.patterns[{}].label",
                    entry["id"].as_str().expect("validated ID")
                ));
            }
        }
    }
    if kind == "Project"
        && result
            .value
            .pointer("/approvals/notify")
            .and_then(Value::as_str)
            == Some("file")
    {
        if let Some(target) = result.value.pointer_mut("/approvals/notify_target") {
            *target = json!(Scalar::Path.normalize(target.as_str().expect("validated target")));
        }
    }
    if kind == "Budget" {
        for (model, price) in result.value["pricing"]["models"]
            .as_object_mut()
            .expect("validated price table")
        {
            for key in ["cache_read_per_mtok", "cache_write_per_mtok"] {
                if price.get(key).is_none() {
                    price[key] = price["input_per_mtok"].clone();
                    result.default_paths.push(format!(
                        "spec.pricing.models.{}.{key}",
                        engine::escape(model)
                    ));
                }
            }
        }
    }
}
