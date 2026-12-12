use super::*;
use plugness_types::parameters::defaults;
use serde_json::json;

pub(super) fn schema() -> Schema {
    let backend = || {
        object(vec![
            field("extension", scalar(Scalar::Name)),
            field(
                "options",
                Schema::new(Shape::Map {
                    key: Scalar::FreeKey,
                    value: Box::new(Schema::new(Shape::Primitive)),
                    min: 0,
                    max: 32,
                })
                .default(json!({})),
            ),
        ])
    };
    let levels = || {
        object(vec![
            field("egress", scalar(Scalar::Level)),
            field("fence", scalar(Scalar::Level)),
            field("policy", scalar(Scalar::Level)),
        ])
    };
    let onoff = || enumeration(&["on", "off"]);
    object(vec![
        required(
            "domains",
            array(
                object(vec![
                    required("id", scalar(Scalar::Domain)),
                    field(
                        "paths",
                        set(scalar(Scalar::Path), usize::MAX).default(json!(["."])),
                    ),
                ]),
                1,
                256,
                Unique::Key("id"),
                true,
            ),
        ),
        field("default_domain", scalar(Scalar::Domain)),
        field(
            "workcell",
            object(vec![
                field(
                    "root",
                    scalar(Scalar::Path).default(json!(defaults::WORKCELL_ROOT)),
                ),
                field(
                    "mode",
                    enumeration(&["worktree", "copy", "auto"])
                        .default(json!(defaults::WORKCELL_MODE)),
                ),
            ])
            .default(json!({})),
        ),
        required(
            "classes",
            Schema::new(Shape::Map {
                key: Scalar::Name,
                min: 1,
                max: usize::MAX,
                value: Box::new(object(vec![
                    required("model", string(1, 128).live("approval", "P2", None)),
                    field("effort", string(1, 32).live("approval", "P2", None)),
                    required(
                        "max_turns",
                        integer(1, 10000).live("tighten", "P2", Some("min")),
                    ),
                ])),
            }),
        ),
        field(
            "backends",
            object(
                [
                    "ledger",
                    "queue",
                    "trail",
                    "artifact",
                    "cache",
                    "secret",
                    "index",
                    "metrics",
                    "notifier",
                    "scanner",
                    "classifier",
                    "live",
                ]
                .into_iter()
                .map(|key| field(key, backend()))
                .collect(),
            )
            .default(json!({})),
        ),
        field(
            "requires",
            object(vec![
                field(
                    "egress",
                    scalar(Scalar::Level).default(json!(defaults::PROJECT_EGRESS_LEVEL)),
                ),
                field("fence", scalar(Scalar::Level)),
                field("policy", scalar(Scalar::Level)),
                field(
                    "hosts",
                    object(
                        defaults::HOST_IDENTIFIERS
                            .iter()
                            .copied()
                            .map(|key| {
                                field(
                                    key,
                                    object(vec![
                                        field("min", scalar(Scalar::Semver)),
                                        field("max", scalar(Scalar::Semver)),
                                    ]),
                                )
                            })
                            .collect(),
                    )
                    .default(json!({})),
                ),
            ])
            .default(json!({})),
        ),
        field(
            "limits",
            object(vec![
                field("tools", set(scalar(Scalar::Tool), usize::MAX)),
                field(
                    "fence",
                    object(vec![
                        field("fs", enumeration(&["read_only", "workcell", "paths"])),
                        field("shell", onoff()),
                    ]),
                ),
                field(
                    "net",
                    object(vec![
                        field("web", onoff()),
                        field("allow", set(scalar(Scalar::HostPattern), usize::MAX)),
                        field("max_response_bytes", integer(1, 2147483647)),
                    ]),
                ),
                field("requires", levels()),
                field(
                    "budget",
                    object(
                        ["session_usd", "task_usd", "domain_usd", "day_usd"]
                            .into_iter()
                            .map(|key| field(key, scalar(Scalar::Money)))
                            .collect(),
                    ),
                ),
                field("max_turns", integer(1, 10000)),
                field("link_depth", integer(1, 16)),
                field(
                    "deny_rules",
                    array(policy::rule(), 0, usize::MAX, Unique::Key("id"), false)
                        .default(json!([])),
                ),
            ])
            .default(json!({})),
        ),
        field(
            "approvals",
            object(vec![
                field(
                    "timeout",
                    scalar(Scalar::Duration)
                        .default(json!(defaults::APPROVAL_TIMEOUT))
                        .live("free", "P1", None),
                ),
                field(
                    "grant_ttl",
                    scalar(Scalar::Duration)
                        .default(json!("10m"))
                        .live("free", "P1", None),
                ),
                field(
                    "notify",
                    enumeration(&["stdout", "file", "webhook"])
                        .default(json!(defaults::APPROVAL_NOTIFY)),
                ),
                field("notify_target", string(1, usize::MAX)),
            ])
            .default(json!({})),
        ),
        field(
            "control",
            object(vec![
                field(
                    "allow",
                    set(
                        enumeration(&["stop", "pause", "resume", "steer", "change-class"]),
                        usize::MAX,
                    )
                    .default(json!(defaults::CONTROL_ALLOW)),
                ),
                field(
                    "issuers",
                    set(
                        enumeration(&["operator", "main_agent", "library"]),
                        usize::MAX,
                    )
                    .default(json!([defaults::CONTROL_DEFAULT_ISSUER])),
                ),
                field("stop_grace", scalar(Scalar::Duration).default(json!("10s"))),
            ])
            .default(json!({})),
        ),
        field(
            "retention",
            object(vec![
                field(
                    "trail",
                    scalar(Scalar::Duration).default(json!(defaults::RETENTION_TRAIL)),
                ),
                field(
                    "ledger",
                    scalar(Scalar::Duration).default(json!(defaults::RETENTION_LEDGER)),
                ),
                field(
                    "sessions",
                    scalar(Scalar::Duration).default(json!(defaults::RETENTION_SESSIONS)),
                ),
                field(
                    "payload",
                    enumeration(&["full", "redacted", "hash_only"])
                        .default(json!(defaults::RETENTION_PAYLOAD)),
                ),
            ])
            .default(json!({})),
        ),
        field(
            "hooks",
            object(vec![
                field(
                    "timeout",
                    scalar(Scalar::Duration).default(json!(defaults::HOOK_TIMEOUT)),
                ),
                field(
                    "observe_fail_open",
                    Schema::new(Shape::Boolean).default(json!(defaults::HOOK_OBSERVE_FAIL_OPEN)),
                ),
            ])
            .default(json!({})),
        ),
    ])
}

pub(super) fn conditions(spec: &Value, errors: &mut Vec<SchemaError>) {
    if spec
        .pointer("/workcell/root")
        .and_then(Value::as_str)
        .is_some_and(|p| {
            p.parse::<plugness_types::ProjectPath>()
                .is_ok_and(|p| p.as_str() == ".")
        })
    {
        errors.push(SchemaError::new("PLG-3107", "spec.workcell.root"));
    }
    if let Some(approvals) = spec.get("approvals").and_then(Value::as_object) {
        let notify = approvals
            .get("notify")
            .and_then(Value::as_str)
            .unwrap_or(defaults::APPROVAL_NOTIFY);
        let target = approvals.get("notify_target");
        if (matches!(notify, "file" | "webhook") && target.is_none())
            || (notify == "stdout" && target.is_some())
        {
            errors.push(SchemaError::new("PLG-3114", "spec.approvals.notify_target"));
        } else if let Some(target) = target.and_then(Value::as_str) {
            let valid = match notify {
                "file" => Scalar::Path.valid(target),
                "webhook" => Scalar::Url.valid(target),
                _ => true,
            };
            if !valid {
                errors.push(SchemaError::new("PLG-3107", "spec.approvals.notify_target"));
            }
        }
    }
    let duration = |key: &str| {
        spec.pointer(&format!("/retention/{key}"))
            .and_then(Value::as_str)
            .unwrap_or(if key == "trail" {
                defaults::RETENTION_TRAIL
            } else {
                defaults::RETENTION_LEDGER
            })
            .parse::<plugness_types::Duration>()
            .ok()
    };
    if let (Some(trail), Some(ledger)) = (duration("trail"), duration("ledger")) {
        if trail < ledger {
            errors.push(SchemaError::new("PLG-3115", "spec.retention.trail"));
        }
    }
    if let Some(rules) = spec.pointer("/limits/deny_rules").and_then(Value::as_array) {
        for (i, rule) in rules.iter().enumerate() {
            if rule
                .get("decide")
                .and_then(Value::as_str)
                .is_some_and(|d| matches!(d, "allow" | "ask"))
            {
                errors.push(SchemaError::new(
                    "PLG-3107",
                    format!("spec.limits.deny_rules[{i}].decide"),
                ));
            }
        }
    }
}

pub(super) fn export_conditions(value: &mut Value) {
    value["properties"]["workcell"]["properties"]["root"]["not"] = json!({"enum":[".","./"]});
    value["properties"]["limits"]["properties"]["deny_rules"]["items"]["properties"]["decide"]["enum"] =
        json!(["deny"]);
    value["properties"]["approvals"]["allOf"] = json!([
        {"if":{"required":["notify"],"properties":{"notify":{"enum":["file","webhook"]}}},"then":{"required":["notify_target"]},"else":{"not":{"required":["notify_target"]}}},
        {"if":{"required":["notify"],"properties":{"notify":{"const":"file"}}},"then":{"properties":{"notify_target":export::export(&scalar(Scalar::Path))}}},
        {"if":{"required":["notify"],"properties":{"notify":{"const":"webhook"}}},"then":{"properties":{"notify_target":export::export(&scalar(Scalar::Url))}}}
    ]);
}
