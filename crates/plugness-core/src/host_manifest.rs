//! Host-profile field adapter used by the versioned manifest document loader.
//!
//! FR-HST-08 requires bundled YAML manifests. The SRS does not specify their
//! complete serialization; TC-CFG's MAN-A/MAN-X describe the profile facts used
//! here. manifest_yaml and manifest_document decode and validate the internal
//! v1 YAML contract before supplying these fields. These names describe that adapter
//! boundary, not a replacement manifest standard. Payload maps, controlled CLI
//! options, generated-file recipes and real-host gate evidence remain pending.
use plugness_ir::{
    capability::HostProfile, class_support::Inventory, semantic::Extractors, version::Range,
};
use plugness_types::{Duration, Level};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookTimeout {
    Supported(Duration),
    /// MAN-X says `none`; this is not a zero-duration hook or a measurement.
    None,
}

#[derive(Debug)]
pub struct DeclaredExtractors {
    pub argv: BTreeSet<String>,
    pub path: BTreeSet<String>,
    pub url: BTreeSet<String>,
}

#[derive(Debug)]
pub struct ProfileFields {
    pub host: String,
    pub manifest_version: String,
    pub version_range: Range,
    pub achievable: BTreeMap<String, Level>,
    pub hook_timeout: HookTimeout,
    pub tools: BTreeSet<String>,
    pub instruction_limit: u64,
    /// Declared mechanism names are not probe results. None is unknown;
    /// Some(empty) is an explicitly empty declared inventory.
    pub mechanisms: Option<BTreeMap<String, Vec<String>>>,
    pub extractors: Option<DeclaredExtractors>,
    /// Declared model/effort vocabularies. Absence is unknown, not support.
    pub class_support: Option<Inventory>,
    /// Explicit file-generation recipe; absent is unknown, not an empty recipe.
    pub hook_bindings: Option<Vec<crate::claude_hook_edit::Hook>>,
    /// Exact permission recipe; absent is unknown, not a default policy.
    pub permission_bindings: Option<Vec<crate::claude_permission_edit::Rule>>,
    /// Explicit Codex configuration recipe; absence cannot supply defaults.
    pub codex_settings: Option<crate::codex_config_file::Recipe>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    pub path: String,
    pub reason: &'static str,
}
fn error(path: &str, reason: &'static str) -> Error {
    Error {
        path: path.into(),
        reason,
    }
}
fn closed<'a>(
    value: &'a Value,
    path: &str,
    fields: &[&str],
) -> Result<&'a Map<String, Value>, Error> {
    let object = value
        .as_object()
        .ok_or_else(|| error(path, "expected object"))?;
    if let Some(key) = object.keys().find(|key| !fields.contains(&key.as_str())) {
        return Err(error(&format!("{path}.{key}"), "unsupported profile field"));
    }
    Ok(object)
}
fn string<'a>(value: &'a Value, path: &str) -> Result<&'a str, Error> {
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| error(path, "expected nonempty string"))
}
fn strings(value: &Value, path: &str) -> Result<BTreeSet<String>, Error> {
    let values = value
        .as_array()
        .ok_or_else(|| error(path, "expected string array"))?;
    let mut result = BTreeSet::new();
    for value in values {
        let text = string(value, path)?;
        if !result.insert(text.into()) {
            return Err(error(path, "duplicate entry"));
        }
    }
    Ok(result)
}

impl ProfileFields {
    /// Adapt explicitly extracted profile fields. Reject unsupported fields
    /// rather than silently treating a whole manifest as a complete profile.
    /// Neither measured host versions nor measured levels are accepted here.
    pub fn from_value(value: &Value) -> Result<Self, Error> {
        closed(
            value,
            "profile",
            &[
                "host",
                "manifest_version",
                "version_range",
                "achievable",
                "hook_timeout",
                "tools",
                "instruction_limit",
                "mechanisms",
                "extractors",
                "class_support",
                "hook_bindings",
                "permission_bindings",
                "codex_settings",
            ],
        )?;
        let host = string(&value["host"], "host")?;
        if !["claude", "codex"].contains(&host) {
            return Err(error("host", "unsupported host"));
        }
        let manifest_version = string(&value["manifest_version"], "manifest_version")?;
        closed(&value["version_range"], "version_range", &["min", "max"])?;
        let bound = |key| -> Result<Option<&str>, Error> {
            match value["version_range"].get(key) {
                Some(Value::Null) => Ok(None),
                Some(value) => string(value, &format!("version_range.{key}")).map(Some),
                None => Err(error(
                    &format!("version_range.{key}"),
                    "version bound missing; use explicit null for unbounded",
                )),
            }
        };
        let version_range = Range::new(bound("min")?, bound("max")?)
            .map_err(|_| error("version_range", "invalid version range"))?;
        let levels = value["achievable"]
            .as_object()
            .ok_or_else(|| error("achievable", "expected component map"))?;
        let mut achievable = BTreeMap::new();
        for (component, level) in levels {
            if component.len() != 3 || !component.bytes().all(|b| b.is_ascii_uppercase()) {
                return Err(error("achievable", "invalid component code"));
            }
            achievable.insert(
                component.clone(),
                string(level, "achievable")?
                    .parse()
                    .map_err(|_| error("achievable", "invalid enforcement level"))?,
            );
        }
        // assess() always compares these three controls, even when no level
        // is explicitly required. Missing declarations cannot default to L0.
        if ["EGR", "FNC", "POL"]
            .iter()
            .any(|name| !achievable.contains_key(*name))
        {
            return Err(error("achievable", "required control declaration missing"));
        }
        let hook_timeout = match string(&value["hook_timeout"], "hook_timeout")? {
            "none" => HookTimeout::None,
            text => HookTimeout::Supported(
                text.parse()
                    .map_err(|_| error("hook_timeout", "invalid duration"))?,
            ),
        };
        let tools = strings(&value["tools"], "tools")?;
        let instruction_limit = value["instruction_limit"]
            .as_u64()
            .filter(|n| *n > 0 && *n <= 9_007_199_254_740_991)
            .ok_or_else(|| error("instruction_limit", "expected positive safe integer"))?;
        let mechanisms = value
            .get("mechanisms")
            .map(|value| {
                let object = value
                    .as_object()
                    .ok_or_else(|| error("mechanisms", "expected component map"))?;
                let mut result = BTreeMap::new();
                for (component, names) in object {
                    if !achievable.contains_key(component) {
                        return Err(error("mechanisms", "component has no declared level"));
                    }
                    result.insert(
                        component.clone(),
                        strings(names, "mechanisms")?.into_iter().collect(),
                    );
                }
                Ok(result)
            })
            .transpose()?;
        let extractors = value
            .get("extractors")
            .map(|value| {
                closed(value, "extractors", &["argv", "path", "url"])?;
                let argv = strings(&value["argv"], "extractors.argv")?;
                let path = strings(&value["path"], "extractors.path")?;
                let url = strings(&value["url"], "extractors.url")?;
                if argv
                    .iter()
                    .chain(&path)
                    .chain(&url)
                    .any(|name| !tools.contains(name))
                {
                    return Err(error(
                        "extractors",
                        "extractor tool absent from declared tool list",
                    ));
                }
                Ok(DeclaredExtractors { argv, path, url })
            })
            .transpose()?;
        let class_support = value
            .get("class_support")
            .map(|value| {
                // Keep errors on fixed field paths rather than echoing an
                // arbitrary unsupported key from the declaration.
                let object = value
                    .as_object()
                    .ok_or_else(|| error("class_support", "expected object"))?;
                if object
                    .keys()
                    .any(|key| !["models", "efforts"].contains(&key.as_str()))
                {
                    return Err(error("class_support", "unsupported inventory field"));
                }
                let models = strings(&value["models"], "class_support.models")?;
                let efforts = strings(&value["efforts"], "class_support.efforts")?;
                if models.iter().any(|model| model.chars().count() > 128) {
                    return Err(error(
                        "class_support.models",
                        "model exceeds Class string limit",
                    ));
                }
                if efforts.iter().any(|effort| effort.chars().count() > 32) {
                    return Err(error(
                        "class_support.efforts",
                        "effort exceeds Class string limit",
                    ));
                }
                Ok(Inventory { models, efforts })
            })
            .transpose()?;
        let hook_bindings = value
            .get("hook_bindings")
            .map(|value| {
                if host != "claude" {
                    return Err(error("hook_bindings", "hook recipe requires Claude host"));
                }
                let values = value
                    .as_array()
                    .ok_or_else(|| error("hook_bindings", "expected array"))?;
                let mut events = BTreeSet::new();
                let mut bindings = Vec::with_capacity(values.len());
                for value in values {
                    let object = value
                        .as_object()
                        .ok_or_else(|| error("hook_bindings", "expected binding object"))?;
                    if object
                        .keys()
                        .any(|key| !["event", "matcher", "timeout_seconds"].contains(&key.as_str()))
                    {
                        return Err(error("hook_bindings", "unsupported binding field"));
                    }
                    let event = string(&value["event"], "hook_bindings.event")?;
                    if !event.as_bytes()[0].is_ascii_alphabetic()
                        || !event.bytes().all(|byte| byte.is_ascii_alphanumeric())
                    {
                        return Err(error("hook_bindings.event", "invalid hook event token"));
                    }
                    if !events.insert(event) {
                        return Err(error("hook_bindings.event", "duplicate hook event"));
                    }
                    let matcher = value
                        .get("matcher")
                        .map(|value| {
                            let matcher = string(value, "hook_bindings.matcher")?;
                            if matcher.chars().any(char::is_control) {
                                return Err(error(
                                    "hook_bindings.matcher",
                                    "control character in matcher",
                                ));
                            }
                            Ok(matcher.to_owned())
                        })
                        .transpose()?;
                    let timeout_seconds = value["timeout_seconds"]
                        .as_u64()
                        .filter(|value| {
                            *value > 0 && *value <= plugness_ir::canonical::MAX_SAFE_INTEGER as u64
                        })
                        .ok_or_else(|| {
                            error(
                                "hook_bindings.timeout_seconds",
                                "expected positive safe integer",
                            )
                        })?;
                    bindings.push(crate::claude_hook_edit::Hook {
                        event: event.into(),
                        matcher,
                        timeout_seconds,
                    });
                }
                Ok(bindings)
            })
            .transpose()?;
        let permission_bindings = value
            .get("permission_bindings")
            .map(|value| {
                if host != "claude" {
                    return Err(error(
                        "permission_bindings",
                        "permission recipe requires Claude host",
                    ));
                }
                let values = value
                    .as_array()
                    .ok_or_else(|| error("permission_bindings", "expected array"))?;
                let mut seen = BTreeSet::new();
                let mut bindings = Vec::with_capacity(values.len());
                for value in values {
                    let object = value
                        .as_object()
                        .ok_or_else(|| error("permission_bindings", "expected binding object"))?;
                    if object
                        .keys()
                        .any(|key| !["category", "rule"].contains(&key.as_str()))
                    {
                        return Err(error("permission_bindings", "unsupported binding field"));
                    }
                    let category = string(&value["category"], "permission_bindings.category")?;
                    if !["allow", "ask", "deny"].contains(&category) {
                        return Err(error(
                            "permission_bindings.category",
                            "unsupported permission category",
                        ));
                    }
                    let rule = string(&value["rule"], "permission_bindings.rule")?;
                    if rule.len() > 4096 || rule.chars().any(char::is_control) {
                        return Err(error(
                            "permission_bindings.rule",
                            "invalid permission rule string",
                        ));
                    }
                    if !seen.insert((category, rule)) {
                        return Err(error("permission_bindings", "duplicate permission binding"));
                    }
                    bindings.push(crate::claude_permission_edit::Rule {
                        category: category.into(),
                        rule: rule.into(),
                    });
                }
                Ok(bindings)
            })
            .transpose()?;
        let codex_settings = value
            .get("codex_settings")
            .map(|value| {
                if host != "codex" {
                    return Err(error(
                        "codex_settings",
                        "configuration recipe requires Codex host",
                    ));
                }
                let object = value
                    .as_object()
                    .ok_or_else(|| error("codex_settings", "expected object"))?;
                if object
                    .keys()
                    .any(|key| !["sandbox_mode", "approval_policy"].contains(&key.as_str()))
                {
                    return Err(error("codex_settings", "unsupported configuration field"));
                }
                let sandbox_mode = string(&value["sandbox_mode"], "codex_settings.sandbox_mode")?;
                let approval_policy =
                    string(&value["approval_policy"], "codex_settings.approval_policy")?;
                let recipe = crate::codex_config_file::Recipe {
                    sandbox_mode: sandbox_mode.into(),
                    approval_policy: approval_policy.into(),
                };
                if !recipe.valid() {
                    return Err(error("codex_settings", "unsupported configuration value"));
                }
                Ok(recipe)
            })
            .transpose()?;
        Ok(Self {
            host: host.into(),
            manifest_version: manifest_version.into(),
            version_range,
            achievable,
            hook_timeout,
            tools,
            instruction_limit,
            mechanisms,
            extractors,
            class_support,
            hook_bindings,
            permission_bindings,
            codex_settings,
        })
    }

    /// Caller retains this complete field record, including manifest version,
    /// extractor declarations and mechanism names, alongside the assessment.
    pub fn to_host_profile(&self) -> HostProfile {
        let hook_timeout = match self.hook_timeout {
            HookTimeout::Supported(value) => Some(value),
            HookTimeout::None => None,
        };
        HostProfile {
            host: self.host.clone(),
            version_range: self.version_range.clone(),
            achievable: self.achievable.clone(),
            hook_timeout,
            tools: self.tools.clone(),
            instruction_limit: self.instruction_limit,
        }
    }

    /// Stage-6 compatibility adapter for path/url checks. Plan must use
    /// plan_extractors to retain argv declarations.
    pub fn semantic_extractors(&self) -> Option<Extractors> {
        self.extractors.as_ref().map(|value| Extractors {
            path_tools: value.path.clone(),
            url_tools: value.url.clone(),
        })
    }

    /// Preserve all declared matcher families for plan reassessment. The caller
    /// must still merge independently known core/connector extractor evidence.
    pub fn plan_extractors(&self) -> Option<plugness_ir::semantic_extractors::ExtractorTable> {
        self.extractors.as_ref().map(
            |declared| plugness_ir::semantic_extractors::ExtractorTable {
                argv_tools: declared.argv.clone(),
                path_tools: declared.path.clone(),
                url_tools: declared.url.clone(),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fields() -> Value {
        json!({"host":"claude","manifest_version":"2026-10-01","version_range":{"min":"2.0.0","max":"2.99.99"},"achievable":{"EGR":"L2","FNC":"L2","POL":"L2"},"hook_timeout":"5s","tools":["Bash","Read","Write"],"instruction_limit":8192,"mechanisms":{"EGR":["proxy-env"],"FNC":["host-permissions"],"POL":["hook:PreToolUse"]},"extractors":{"argv":["Bash"],"path":["Read","Write"],"url":[]}})
    }
    #[test]
    fn declared_profiles_preserve_unknown_and_unsupported_facts() {
        let profile = ProfileFields::from_value(&fields()).unwrap();
        let adapted = profile.to_host_profile();
        assert_eq!(adapted.hook_timeout.unwrap().as_millis(), 5000);
        assert_eq!(adapted.achievable["EGR"], Level::L2);
        assert!(adapted.version_range.contains(&"2.4.0".parse().unwrap()));
        assert!(!adapted.version_range.contains(&"3.0.0".parse().unwrap()));
        assert_eq!(profile.manifest_version, "2026-10-01");
        assert_eq!(profile.mechanisms.as_ref().unwrap()["EGR"], ["proxy-env"]);
        assert_eq!(profile.semantic_extractors().unwrap().path_tools.len(), 2);
        assert!(
            profile
                .plan_extractors()
                .unwrap()
                .argv_tools
                .contains("Bash")
        );
        let mut codex = fields();
        codex["host"] = json!("codex");
        codex["hook_timeout"] = json!("none");
        codex.as_object_mut().unwrap().remove("mechanisms");
        codex.as_object_mut().unwrap().remove("extractors");
        let profile = ProfileFields::from_value(&codex).unwrap();
        assert_eq!(profile.hook_timeout, HookTimeout::None);
        assert!(profile.mechanisms.is_none());
        assert!(profile.semantic_extractors().is_none());
        assert!(profile.plan_extractors().is_none());
        assert!(profile.to_host_profile().hook_timeout.is_none());
    }
    #[test]
    fn invalid_or_unsupported_profile_fields_are_not_silently_dropped() {
        for (key, value) in [
            ("host", json!("gemini")),
            ("hook_timeout", json!("0s")),
            ("instruction_limit", json!(0)),
            ("tools", json!(["Read", "Read"])),
            ("measured_levels", json!({"FNC":"L3"})),
            ("field_map", json!({})),
        ] {
            let mut bad = fields();
            bad[key] = value;
            assert!(ProfileFields::from_value(&bad).is_err(), "{key}");
        }
        let mut bad = fields();
        bad["version_range"]["max"] = json!("1.0.0");
        assert!(ProfileFields::from_value(&bad).is_err());
        let mut bad = fields();
        bad["extractors"]["path"] = json!(["Unknown"]);
        assert!(ProfileFields::from_value(&bad).is_err());
        let mut bad = fields();
        bad["achievable"].as_object_mut().unwrap().remove("POL");
        assert!(ProfileFields::from_value(&bad).is_err());
        let mut explicit_empty = fields();
        explicit_empty["mechanisms"] = json!({});
        assert!(
            ProfileFields::from_value(&explicit_empty)
                .unwrap()
                .mechanisms
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn hook_bindings_preserve_unknown_empty_and_explicit_recipes() {
        assert!(
            ProfileFields::from_value(&fields())
                .unwrap()
                .hook_bindings
                .is_none()
        );
        let mut value = fields();
        value["hook_bindings"] = json!([]);
        assert!(
            ProfileFields::from_value(&value)
                .unwrap()
                .hook_bindings
                .unwrap()
                .is_empty()
        );
        value["hook_bindings"] = json!([
            {"event":"PreToolUse","matcher":"Bash|Read","timeout_seconds":2},
            {"event":"Stop","timeout_seconds":9_007_199_254_740_991u64}
        ]);
        let bindings = ProfileFields::from_value(&value)
            .unwrap()
            .hook_bindings
            .unwrap();
        assert_eq!(bindings.len(), 2);
        assert_eq!(bindings[0].event, "PreToolUse");
        assert_eq!(bindings[0].matcher.as_deref(), Some("Bash|Read"));
        assert_eq!(bindings[0].timeout_seconds, 2);
        assert_eq!(bindings[1].event, "Stop");
        assert!(bindings[1].matcher.is_none());
        assert_eq!(bindings[1].timeout_seconds, 9_007_199_254_740_991);
    }

    #[test]
    fn malformed_hook_bindings_cannot_become_a_recipe() {
        for binding in [
            Value::Null,
            json!({}),
            json!([null]),
            json!([{}]),
            json!([{"event":"Stop","timeout_seconds":2,"unknown":true}]),
            json!([{"event":"","timeout_seconds":2}]),
            json!([{"event":"1Stop","timeout_seconds":2}]),
            json!([{"event":"Stop;exit","timeout_seconds":2}]),
            json!([{"event":"Stop\n","timeout_seconds":2}]),
            json!([{"event":"한글","timeout_seconds":2}]),
            json!([{"event":"Stop","matcher":null,"timeout_seconds":2}]),
            json!([{"event":"Stop","matcher":"","timeout_seconds":2}]),
            json!([{"event":"Stop","matcher":"a\nb","timeout_seconds":2}]),
            json!([{"event":"Stop","timeout_seconds":0}]),
            json!([{"event":"Stop","timeout_seconds":-1}]),
            json!([{"event":"Stop","timeout_seconds":1.5}]),
            json!([{"event":"Stop","timeout_seconds":9_007_199_254_740_992u64}]),
            json!([{"event":"Stop","timeout_seconds":2},{"event":"Stop","timeout_seconds":3}]),
        ] {
            let mut value = fields();
            value["hook_bindings"] = binding;
            assert!(ProfileFields::from_value(&value).is_err(), "{value}");
        }
        let mut codex = fields();
        codex["host"] = json!("codex");
        codex["hook_bindings"] = json!([]);
        assert!(ProfileFields::from_value(&codex).is_err());
    }

    #[test]
    fn permission_bindings_preserve_unknown_empty_and_exact_recipes() {
        assert!(
            ProfileFields::from_value(&fields())
                .unwrap()
                .permission_bindings
                .is_none()
        );
        let mut value = fields();
        value["permission_bindings"] = json!([]);
        assert!(
            ProfileFields::from_value(&value)
                .unwrap()
                .permission_bindings
                .unwrap()
                .is_empty()
        );
        value["permission_bindings"] = json!([
            {"category":"deny","rule":" Bash(git push:*) "},
            {"category":"ask","rule":"Read"},
            {"category":"allow","rule":"Read"},
            {"category":"allow","rule":"a".repeat(4096)}
        ]);
        let bindings = ProfileFields::from_value(&value)
            .unwrap()
            .permission_bindings
            .unwrap();
        assert_eq!(bindings.len(), 4);
        assert_eq!(bindings[0].category, "deny");
        assert_eq!(bindings[0].rule, " Bash(git push:*) ");
        assert_eq!(bindings[1].category, "ask");
        assert_eq!(bindings[2].category, "allow");
        assert_eq!(bindings[3].rule.len(), 4096);
    }

    #[test]
    fn malformed_permission_bindings_cannot_become_a_recipe() {
        for binding in [
            Value::Null,
            json!({}),
            json!([null]),
            json!([{}]),
            json!([{"category":"allow"}]),
            json!([{"rule":"Read"}]),
            json!([{"category":"allow","rule":"Read","extra":true}]),
            json!([{"category":"Allow","rule":"Read"}]),
            json!([{"category":"","rule":"Read"}]),
            json!([{"category":null,"rule":"Read"}]),
            json!([{"category":"allow","rule":null}]),
            json!([{"category":"allow","rule":1}]),
            json!([{"category":"allow","rule":""}]),
            json!([{"category":"allow","rule":"Read\n"}]),
            json!([{"category":"allow","rule":"Read\u{0085}"}]),
            json!([{"category":"allow","rule":"a".repeat(4097)}]),
            json!([{"category":"allow","rule":"한".repeat(1366)}]),
            json!([{"category":"allow","rule":"Read"},{"category":"allow","rule":"Read"}]),
        ] {
            let mut value = fields();
            value["permission_bindings"] = binding;
            let failure = ProfileFields::from_value(&value).unwrap_err();
            assert!(
                failure.path.starts_with("permission_bindings"),
                "{failure:?}"
            );
        }
        let mut value = fields();
        value["host"] = json!("codex");
        value["permission_bindings"] = json!([]);
        assert!(ProfileFields::from_value(&value).is_err());
    }

    #[test]
    fn codex_settings_preserve_unknown_and_explicit_configuration() {
        assert!(
            ProfileFields::from_value(&fields())
                .unwrap()
                .codex_settings
                .is_none()
        );
        let mut value = fields();
        value["host"] = json!("codex");
        assert!(
            ProfileFields::from_value(&value)
                .unwrap()
                .codex_settings
                .is_none()
        );
        for sandbox_mode in ["read-only", "workspace-write", "danger-full-access"] {
            for approval_policy in ["untrusted", "on-failure", "on-request", "never"] {
                value["codex_settings"] =
                    json!({"sandbox_mode":sandbox_mode,"approval_policy":approval_policy});
                let recipe = ProfileFields::from_value(&value)
                    .unwrap()
                    .codex_settings
                    .unwrap();
                assert_eq!(recipe.sandbox_mode, sandbox_mode);
                assert_eq!(recipe.approval_policy, approval_policy);
            }
        }
    }

    #[test]
    fn malformed_codex_settings_cannot_become_a_recipe() {
        for settings in [
            Value::Null,
            json!([]),
            json!({}),
            json!({"sandbox_mode":"read-only"}),
            json!({"approval_policy":"never"}),
            json!({"sandbox_mode":"read-only","approval_policy":"never","extra":true}),
            json!({"sandbox_mode":null,"approval_policy":"never"}),
            json!({"sandbox_mode":true,"approval_policy":"never"}),
            json!({"sandbox_mode":"","approval_policy":"never"}),
            json!({"sandbox_mode":"Read-Only","approval_policy":"never"}),
            json!({"sandbox_mode":" read-only","approval_policy":"never"}),
            json!({"sandbox_mode":"read-only","approval_policy":null}),
            json!({"sandbox_mode":"read-only","approval_policy":1}),
            json!({"sandbox_mode":"read-only","approval_policy":""}),
            json!({"sandbox_mode":"read-only","approval_policy":"Never"}),
            json!({"sandbox_mode":"read-only","approval_policy":"never\n"}),
        ] {
            let mut value = fields();
            value["host"] = json!("codex");
            value["codex_settings"] = settings;
            let failure = ProfileFields::from_value(&value).unwrap_err();
            assert!(failure.path.starts_with("codex_settings"), "{failure:?}");
        }
        let mut value = fields();
        value["codex_settings"] = json!({"sandbox_mode":"read-only","approval_policy":"never"});
        assert!(ProfileFields::from_value(&value).is_err());
    }

    #[test]
    fn class_inventory_preserves_unknown_empty_and_exact_declared_values() {
        assert!(
            ProfileFields::from_value(&fields())
                .unwrap()
                .class_support
                .is_none()
        );
        let mut declared = fields();
        declared["class_support"] = json!({"models":[],"efforts":[]});
        let empty = ProfileFields::from_value(&declared)
            .unwrap()
            .class_support
            .unwrap();
        assert!(empty.models.is_empty());
        assert!(empty.efforts.is_empty());
        declared["class_support"] = json!({"models":["provider/Model-X", " model with spaces "],"efforts":["High", "medium"]});
        let inventory = ProfileFields::from_value(&declared)
            .unwrap()
            .class_support
            .unwrap();
        assert_eq!(
            inventory.models,
            BTreeSet::from(["provider/Model-X".into(), " model with spaces ".into()])
        );
        assert_eq!(
            inventory.efforts,
            BTreeSet::from(["High".into(), "medium".into()])
        );
        let mut reencoded = fields();
        reencoded["class_support"] = json!({"models":inventory.models,"efforts":inventory.efforts});
        let restored = ProfileFields::from_value(&reencoded)
            .unwrap()
            .class_support
            .unwrap();
        assert_eq!(restored.models, inventory.models);
        assert_eq!(restored.efforts, inventory.efforts);
    }

    #[test]
    fn malformed_class_inventory_is_not_unknown_or_silently_accepted() {
        for inventory in [
            Value::Null,
            json!([]),
            json!({}),
            json!({"models":[]}),
            json!({"efforts":[]}),
            json!({"models":[],"efforts":[],"model_aliases":{}}),
            json!({"models":null,"efforts":[]}),
            json!({"models":[""],"efforts":[]}),
            json!({"models":["m", "m"],"efforts":[]}),
            json!({"models":[1],"efforts":[]}),
            json!({"models":["a".repeat(129)],"efforts":[]}),
            json!({"models":[],"efforts":[""]}),
            json!({"models":[],"efforts":["high","high"]}),
            json!({"models":[],"efforts":[true]}),
            json!({"models":[],"efforts":["a".repeat(33)]}),
        ] {
            let mut value = fields();
            value["class_support"] = inventory;
            let error = ProfileFields::from_value(&value).unwrap_err();
            assert!(error.path.starts_with("class_support"), "{error:?}");
        }
        let mut value = fields();
        value["class_support"] = json!({"models":["한".repeat(128)],"efforts":["한".repeat(32)]});
        assert!(ProfileFields::from_value(&value).is_ok());
    }
}
