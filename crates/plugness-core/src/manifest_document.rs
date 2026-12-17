//! Versioned internal host-manifest contract after bounded YAML decoding.
//! Declarations describe adapter configuration, never verified host behavior.
use crate::host_manifest::ProfileFields;
use plugness_ir::input_extractors::{Binding, Format, Matcher, Table};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub struct Manifest {
    framework_connectors: BTreeSet<String>,
    /// Connector tools that the files of another Domain define.
    owners: std::collections::BTreeMap<String, plugness_types::DomainId>,
    replay_source: Value,
    pub profile: ProfileFields,
    pub extractors: Table,
    pub payload_fields: BTreeMap<String, BTreeMap<String, String>>,
    pub controlled_options: BTreeSet<String>,
    pub argument_options: Option<BTreeMap<String, plugness_ir::launcher_arguments::Arity>>,
    pub tool_metadata: BTreeMap<String, ToolMetadata>,
}
#[derive(Debug, Clone, Copy)]
pub struct ToolMetadata {
    pub kind: plugness_ir::tool_fence::Kind,
    pub effect: plugness_ir::decision::Effect,
}
/// Core-owned RPC operations have implementation metadata, independent of a
/// vendor's native tool inventory. This does not declare host enforcement.
pub(crate) fn core_tool_metadata(tool: &str) -> Option<ToolMetadata> {
    use plugness_ir::decision::Effect;
    let effect = match tool {
        "plugness_status" | "plugness_collect" | "plugness_read" | "plugness_knowledge_search" => {
            Effect::Read
        }
        "plugness_delegate"
        | "plugness_accept"
        | "plugness_request_changes"
        | "plugness_cancel"
        | "plugness_control"
        | "plugness_report_done"
        | "plugness_hub_send"
        | "plugness_link"
        | "plugness_note_append" => Effect::Write,
        _ => return None,
    };
    Some(ToolMetadata {
        kind: plugness_ir::tool_fence::Kind::Other,
        effect,
    })
}
impl Manifest {
    pub(crate) fn mark_framework_connector(&mut self, tool: &str) {
        self.framework_connectors.insert(tool.to_owned());
    }
    pub(crate) fn mark_owner(&mut self, tool: &str, owner: plugness_types::DomainId) {
        self.owners.insert(tool.to_owned(), owner);
    }
    pub(crate) fn owner(&self, tool: &str) -> Option<&plugness_types::DomainId> {
        self.owners.get(tool)
    }
    pub(crate) fn framework_connector(&self, tool: &str) -> bool {
        self.framework_connectors.contains(tool)
    }
    pub(crate) fn replay_source(&self) -> &Value {
        &self.replay_source
    }
    /// None means the manifest has no argument grammar; do not infer acceptance.
    pub fn inspect_parsed_launcher_arguments(
        &self,
        args: &[std::ffi::OsString],
    ) -> Result<Option<plugness_ir::launcher_arguments::GrammarReport>, &'static str> {
        let Some(grammar) = &self.argument_options else {
            return Ok(None);
        };
        let raw = args
            .iter()
            .map(|arg| arg.as_encoded_bytes())
            .collect::<Vec<_>>();
        plugness_ir::launcher_arguments::inspect_with_grammar(
            &raw,
            &self.controlled_options,
            grammar,
        )
        .map(Some)
    }
    /// Lexical inspection only: callers must resolve host grammar and all
    /// session gates before forwarding the original, unmodified argv.
    pub fn inspect_launcher_arguments(
        &self,
        args: &[std::ffi::OsString],
    ) -> Result<plugness_ir::launcher_arguments::Report, &'static str> {
        let raw = args
            .iter()
            .map(|arg| arg.as_encoded_bytes())
            .collect::<Vec<_>>();
        plugness_ir::launcher_arguments::inspect(&raw, &self.controlled_options)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    /// Structural location only. Arbitrary manifest keys/values never appear.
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
    if object.keys().any(|key| !fields.contains(&key.as_str())) {
        return Err(error(path, "unknown field"));
    }
    if fields.iter().any(|key| !object.contains_key(*key)) {
        return Err(error(path, "required field missing"));
    }
    Ok(object)
}
fn label(value: &str) -> bool {
    !value.trim().is_empty() && !value.chars().any(char::is_control)
}
fn string<'a>(value: &'a Value, path: &str) -> Result<&'a str, Error> {
    value
        .as_str()
        .filter(|text| label(text))
        .ok_or_else(|| error(path, "expected nonempty string"))
}
fn valid_pointer(pointer: &str) -> bool {
    // Reuse the actual extractor's RFC 6901 validation; the dummy binding is
    // only a syntax check and is never retained or represented as host support.
    Table::new([Binding {
        tool: "pointer-validation".into(),
        matcher: Matcher::Path,
        pointer: pointer.into(),
    }])
    .is_ok()
}

impl Manifest {
    /// Input must come from a duplicate-rejecting decoder. serde_json::Value
    /// itself cannot retain duplicate mapping members for this layer to detect.
    pub fn from_value(value: &Value) -> Result<Self, Error> {
        let mut required = value.clone();
        if let Some(object) = required.as_object_mut() {
            object.remove("argument_options");
            object.remove("tool_metadata");
        }
        closed(
            &required,
            "$",
            &[
                "formatVersion",
                "profile",
                "input_extractors",
                "payload_fields",
                "controlled_options",
            ],
        )?;
        if value["formatVersion"].as_u64() != Some(1) {
            return Err(error("formatVersion", "unsupported manifest format"));
        }
        // The profile adapter can include an unknown user key in its path.
        // Keep its static reason but expose only this fixed parent location.
        let profile = ProfileFields::from_value(&value["profile"])
            .map_err(|failure| error("profile", failure.reason))?;
        let mut tool_metadata = BTreeMap::new();
        if let Some(metadata) = value.get("tool_metadata") {
            for (tool, entry) in metadata
                .as_object()
                .ok_or_else(|| error("tool_metadata", "expected tool map"))?
            {
                if !profile.tools.contains(tool) {
                    return Err(error(
                        "tool_metadata",
                        "metadata tool absent from profile tools",
                    ));
                }
                closed(entry, "tool_metadata", &["kind", "effect"])?;
                let kind = match entry["kind"].as_str() {
                    Some("shell") => plugness_ir::tool_fence::Kind::Shell,
                    Some("web") => plugness_ir::tool_fence::Kind::Web,
                    Some("other") => plugness_ir::tool_fence::Kind::Other,
                    _ => return Err(error("tool_metadata", "invalid tool kind")),
                };
                let effect = match entry["effect"].as_str() {
                    Some("read") => plugness_ir::decision::Effect::Read,
                    Some("write") => plugness_ir::decision::Effect::Write,
                    Some("exec") => plugness_ir::decision::Effect::Exec,
                    Some("other") => plugness_ir::decision::Effect::Other,
                    _ => return Err(error("tool_metadata", "invalid tool effect")),
                };
                tool_metadata.insert(tool.clone(), ToolMetadata { kind, effect });
            }
        }
        let entries = value["input_extractors"]
            .as_array()
            .ok_or_else(|| error("input_extractors", "expected array"))?;
        let mut bindings = Vec::with_capacity(entries.len());
        let mut formats = BTreeMap::new();
        for (index, entry) in entries.iter().enumerate() {
            let path = format!("input_extractors[{index}]");
            let mut required = entry.clone();
            if let Some(object) = required.as_object_mut() {
                object.remove("format");
            }
            closed(&required, &path, &["tool", "matcher", "pointer"])?;
            let tool = string(&entry["tool"], &path)?;
            if !profile.tools.contains(tool) {
                return Err(error(&path, "extractor tool absent from profile tools"));
            }
            let matcher = match entry["matcher"].as_str() {
                Some("argv") => Matcher::Argv,
                Some("path") => Matcher::Path,
                Some("url") => Matcher::Url,
                _ => return Err(error(&path, "unsupported matcher")),
            };
            let pointer = entry["pointer"]
                .as_str()
                .ok_or_else(|| error(&path, "expected JSON pointer string"))?;
            if !valid_pointer(pointer) {
                return Err(error(&path, "invalid JSON pointer"));
            }
            if let Some(format) = entry.get("format") {
                let format = match format.as_str() {
                    Some("argv") => Format::Argv,
                    Some("posix_command") => Format::PosixCommand,
                    Some("powershell_command") => Format::PowerShellCommand,
                    Some("cmd_command") => Format::CmdCommand,
                    Some("path") => Format::Path,
                    Some("paths") => Format::Paths,
                    Some("url") => Format::Url,
                    _ => return Err(error(&path, "unsupported extractor format")),
                };
                formats.insert((tool.to_owned(), matcher), format);
            }
            bindings.push(Binding {
                tool: tool.into(),
                matcher,
                pointer: pointer.into(),
            });
        }
        let extractors = Table::with_formats(bindings, formats)
            .map_err(|reason| error("input_extractors", reason))?;
        if let Some(declared) = profile.plan_extractors() {
            if declared != extractors.inventory() {
                return Err(error(
                    "profile.extractors",
                    "declared extractors differ from configured bindings",
                ));
            }
        }
        let events = value["payload_fields"]
            .as_object()
            .ok_or_else(|| error("payload_fields", "expected event map"))?;
        let mut payload_fields = BTreeMap::new();
        for (event, fields) in events {
            if !label(event) {
                return Err(error("payload_fields", "invalid event name"));
            }
            let fields = fields
                .as_object()
                .ok_or_else(|| error("payload_fields", "expected field map"))?;
            let mut pointers = BTreeMap::new();
            for (field, pointer) in fields {
                if !label(field) {
                    return Err(error("payload_fields", "invalid semantic field name"));
                }
                let pointer = pointer
                    .as_str()
                    .ok_or_else(|| error("payload_fields", "expected JSON pointer string"))?;
                if !valid_pointer(pointer) {
                    return Err(error("payload_fields", "invalid JSON pointer"));
                }
                pointers.insert(field.clone(), pointer.into());
            }
            payload_fields.insert(event.clone(), pointers);
        }
        let options = value["controlled_options"]
            .as_array()
            .ok_or_else(|| error("controlled_options", "expected array"))?;
        let mut controlled_options = BTreeSet::new();
        for option in options {
            let option = string(option, "controlled_options")?;
            if !plugness_ir::launcher_arguments::valid_option(option) {
                return Err(error("controlled_options", "invalid option spelling"));
            }
            if !controlled_options.insert(option.into()) {
                return Err(error("controlled_options", "duplicate controlled option"));
            }
        }
        let argument_options = value
            .get("argument_options")
            .map(|value| {
                let object = value
                    .as_object()
                    .ok_or_else(|| error("argument_options", "expected option arity map"))?;
                let mut grammar = BTreeMap::new();
                for (name, arity) in object {
                    if !plugness_ir::launcher_arguments::valid_option(name) {
                        return Err(error("argument_options", "invalid option spelling"));
                    }
                    let arity = match arity.as_str() {
                        Some("flag") => plugness_ir::launcher_arguments::Arity::Flag,
                        Some("value") => plugness_ir::launcher_arguments::Arity::Value,
                        _ => return Err(error("argument_options", "invalid option arity")),
                    };
                    grammar.insert(name.clone(), arity);
                }
                if controlled_options
                    .iter()
                    .any(|name| !grammar.contains_key(name))
                {
                    return Err(error(
                        "argument_options",
                        "controlled option missing from grammar",
                    ));
                }
                Ok(grammar)
            })
            .transpose()?;
        Ok(Self {
            framework_connectors: BTreeSet::new(),
            owners: Default::default(),
            replay_source: value.clone(),
            profile,
            extractors,
            payload_fields,
            controlled_options,
            argument_options,
            tool_metadata,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::input_extractors::{Extracted, Extraction};
    use serde_json::json;
    fn manifest() -> Value {
        json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"synthetic-v1",
            "version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},
            "hook_timeout":"none","tools":["SyntheticTool"],"instruction_limit":100,
            "mechanisms":{"POL":["synthetic-declaration"]}},
            "input_extractors":[{"tool":"SyntheticTool","matcher":"argv","pointer":"/synthetic/args"}],
            "payload_fields":{"SyntheticEvent":{"tool":"/synthetic/tool"}},"controlled_options":["--synthetic"]})
    }
    #[test]
    fn tool_metadata_is_optional_explicit_and_closed() {
        assert!(
            Manifest::from_value(&manifest())
                .unwrap()
                .tool_metadata
                .is_empty()
        );
        let mut value = manifest();
        value["tool_metadata"] = json!({"SyntheticTool":{"kind":"shell","effect":"exec"}});
        let metadata = Manifest::from_value(&value).unwrap().tool_metadata["SyntheticTool"];
        assert_eq!(metadata.kind, plugness_ir::tool_fence::Kind::Shell);
        assert_eq!(metadata.effect, plugness_ir::decision::Effect::Exec);
        for invalid in [
            json!(null),
            json!({"Other":{"kind":"other","effect":"read"}}),
            json!({"SyntheticTool":{"kind":"other"}}),
            json!({"SyntheticTool":{"kind":"shell","effect":"exec","measured":true}}),
            json!({"SyntheticTool":{"kind":"unknown","effect":"read"}}),
        ] {
            value["tool_metadata"] = invalid;
            assert!(Manifest::from_value(&value).is_err());
        }
    }
    #[test]
    fn extractor_formats_are_explicit_and_matcher_compatible() {
        let mut value = manifest();
        value["input_extractors"][0]["format"] = json!("posix_command");
        let parsed = Manifest::from_value(&value).unwrap();
        assert_eq!(
            parsed.extractors.extract(
                "SyntheticTool",
                Matcher::Argv,
                &json!({"synthetic":{"args":"git 'status'"}})
            ),
            Extraction::Known(Extracted::Argv(vec!["git".into(), "status".into()]))
        );
        for invalid in [json!("paths"), json!("powershell"), json!(null)] {
            value["input_extractors"][0]["format"] = invalid;
            assert!(Manifest::from_value(&value).is_err());
        }
    }
    #[test]
    fn explicit_argument_grammar_distinguishes_values_bundles_and_unknown_options() {
        let mut value = manifest();
        assert!(
            Manifest::from_value(&value)
                .unwrap()
                .inspect_parsed_launcher_arguments(&[])
                .unwrap()
                .is_none()
        );
        value["controlled_options"] = json!(["--synthetic", "-s"]);
        value["argument_options"] =
            json!({"--synthetic":"value","-s":"flag","-v":"flag","--prompt":"value"});
        let parsed = Manifest::from_value(&value).unwrap();
        let args = ["--prompt", "--synthetic", "-vs"].map(std::ffi::OsString::from);
        let report = parsed
            .inspect_parsed_launcher_arguments(&args)
            .unwrap()
            .unwrap();
        assert_eq!(report.overrides.len(), 1);
        assert_eq!(report.overrides[0].option, "-s");
        assert_eq!(report.overrides[0].argument, 2);
        assert!(report.unknown.is_empty());
        let args = ["--unknown", "--synthetic"].map(std::ffi::OsString::from);
        let report = parsed
            .inspect_parsed_launcher_arguments(&args)
            .unwrap()
            .unwrap();
        assert_eq!(report.unknown, vec![0]);
        assert!(report.overrides.is_empty());
    }
    #[test]
    fn rejects_incomplete_or_malformed_explicit_argument_grammar() {
        for grammar in [
            json!({}),
            json!({"--synthetic":"optional"}),
            json!({"--synthetic":true}),
            json!({"--synthetic":"flag","bad":"value"}),
            json!(null),
        ] {
            let mut value = manifest();
            value["argument_options"] = grammar;
            assert_eq!(
                Manifest::from_value(&value).unwrap_err().path,
                "argument_options"
            );
        }
    }
    #[test]
    fn decoded_manifest_binds_actual_extractors_and_preserves_unmeasured_declarations() {
        let result = Manifest::from_value(&manifest()).unwrap();
        assert_eq!(
            result.profile.hook_timeout,
            crate::host_manifest::HookTimeout::None
        );
        assert_eq!(
            result.profile.mechanisms.unwrap()["POL"],
            ["synthetic-declaration"]
        );
        assert_eq!(
            result.payload_fields["SyntheticEvent"]["tool"],
            "/synthetic/tool"
        );
        assert!(result.controlled_options.contains("--synthetic"));
        assert_eq!(
            result.extractors.extract(
                "SyntheticTool",
                Matcher::Argv,
                &json!({"synthetic":{"args":["echo","x y"]}})
            ),
            Extraction::Known(Extracted::Argv(vec!["echo".into(), "x y".into()]))
        );
        let mut value = manifest();
        value["profile"]["extractors"] = json!({"argv":["SyntheticTool"],"path":[],"url":[]});
        assert!(Manifest::from_value(&value).is_ok());
        value["profile"]["extractors"]["argv"] = json!([]);
        assert_eq!(
            Manifest::from_value(&value).unwrap_err().path,
            "profile.extractors"
        );
        value["profile"]
            .as_object_mut()
            .unwrap()
            .remove("extractors");
        value["input_extractors"] = json!([]);
        value["payload_fields"] = json!({});
        value["controlled_options"] = json!([]);
        assert!(Manifest::from_value(&value).is_ok());
    }
    #[test]
    fn malformed_and_contradictory_manifest_data_never_becomes_support() {
        for (pointer, replacement) in [
            ("/formatVersion", json!(2)),
            ("/input_extractors/0/tool", json!("UnknownTool")),
            ("/input_extractors/0/pointer", json!("/~2")),
            ("/input_extractors/0/matcher", json!("command")),
            ("/payload_fields/SyntheticEvent/tool", json!("relative")),
            ("/controlled_options", json!(["--x", "--x"])),
        ] {
            let mut value = manifest();
            *value.pointer_mut(pointer).unwrap() = replacement;
            assert!(Manifest::from_value(&value).is_err(), "{pointer}");
        }
        let mut value = manifest();
        let duplicate = value["input_extractors"][0].clone();
        value["input_extractors"]
            .as_array_mut()
            .unwrap()
            .push(duplicate);
        assert_eq!(
            Manifest::from_value(&value).unwrap_err().reason,
            "duplicate tool matcher extractor"
        );
        let mut value = manifest();
        value.as_object_mut().unwrap().remove("controlled_options");
        assert_eq!(
            Manifest::from_value(&value).unwrap_err().reason,
            "required field missing"
        );
        let secret = "arbitrary-sensitive-key";
        for parent in ["", "/profile", "/input_extractors/0"] {
            let mut value = manifest();
            value
                .pointer_mut(parent)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .insert(secret.into(), json!(true));
            let failure = Manifest::from_value(&value).unwrap_err();
            assert!(!format!("{failure:?}").contains(secret));
        }
    }
}
