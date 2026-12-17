//! Inventory of model-visible endpoints in one actual outgoing Responses request.
//!
//! This does not certify all tools reachable inside an orchestrator, deferred
//! registry, MCP server, or `exec` description. Names are taken only from typed
//! wire definitions; a shell executor is never aliased to a narrower `Read` tool.
//! Callers must inspect every actual outbound request before forwarding it.
//! A capture made with a different provider/model is not session admission.
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const MAX_ENDPOINTS: usize = 4096;
const MAX_SCHEMA_BYTES: usize = 8 * 1024 * 1024;

/// Parse the actual transport bytes, retaining duplicate-key rejection at every
/// depth. Never deserialize to `Value` with serde_json before this boundary.
pub fn parse_bytes(bytes: &[u8]) -> Result<Inventory, &'static str> {
    if bytes.len() > MAX_SCHEMA_BYTES { return Err("inventory_request_limit"); }
    let request = plugness_ir::document::parse_unique_json(bytes)
        .map_err(|_| "inventory_request_json_invalid")?;
    parse(&request)
}

/// A per-session transport guard. Qualification remains a separate operation:
/// constructing this value does not grant host admission or any capability.
/// A mismatch permanently closes this guard, including subsequent retries.
pub struct RequestGuard {
    model: String,
    expected: Inventory,
    closed: bool,
}
impl RequestGuard {
    pub fn from_observed_bytes(bytes: &[u8]) -> Result<Self, &'static str> {
        let expected = parse_bytes(bytes)?;
        let request = plugness_ir::document::parse_unique_json(bytes)
            .map_err(|_| "inventory_request_json_invalid")?;
        let model = request["model"].as_str().filter(|s| !s.is_empty() && s.len() <= 256)
            .ok_or("inventory_model_invalid")?.to_owned();
        Ok(Self { model, expected, closed: false })
    }

    /// The session owner announces a model that its own Live decision selected.
    /// The tools stay the same: another schema still closes this guard.
    pub fn expect_model(&mut self, model: &str) {
        self.model = model.into();
    }
    /// Validate before forwarding the *same* bytes. This type never sends data
    /// and must not be used to authorize a reserialized or modified request.
    pub fn check(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        if self.closed { return Err("inventory_guard_closed"); }
        let result = (|| {
            let observed = parse_bytes(bytes)?;
            let request = plugness_ir::document::parse_unique_json(bytes)
                .map_err(|_| "inventory_request_json_invalid")?;
            if request["model"].as_str() != Some(self.model.as_str()) {
                return Err("inventory_model_changed");
            }
            if observed != self.expected { return Err("inventory_schema_changed"); }
            Ok(())
        })();
        if result.is_err() { self.closed = true; }
        result
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    pub endpoints: BTreeSet<String>,
    /// Canonical hash of sorted complete tool definitions, including namespace
    /// metadata and descriptions. Input item IDs and surrounding prompts are
    /// excluded; a change in any retained definition field changes this hash.
    pub schema_sha256: String,
    pub tool_hashes: BTreeMap<String, String>,
}

fn name(value: &Value) -> Result<&str, &'static str> {
    value.as_str().filter(|s| !s.is_empty() && s.len() <= 128 &&
        s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'_'|b'-')))
        .ok_or("inventory_tool_name_invalid")
}

fn fields(value: &Value, allowed: &[&str]) -> Result<(), &'static str> {
    let object = value.as_object().ok_or("inventory_tool_shape_invalid")?;
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err("inventory_tool_field_unsupported");
    }
    if object.get("description").is_some_and(|v| !v.is_string()) {
        return Err("inventory_tool_description_invalid");
    }
    Ok(())
}

fn leaf(value: &Value) -> Result<&str, &'static str> {
    match value["type"].as_str() {
        Some("function") => {
            fields(value, &["type","name","description","parameters","strict","defer_loading"])?;
            if !value["parameters"].is_object()
                || value.get("strict").is_some_and(|v| !v.is_boolean())
                || value.get("defer_loading").is_some_and(|v| !v.is_boolean()) {
                return Err("inventory_function_shape_invalid");
            }
        }
        Some("custom") => {
            fields(value, &["type","name","description","format","defer_loading"])?;
            if value.get("defer_loading").is_some_and(|v| !v.is_boolean()) {
                return Err("inventory_custom_shape_invalid");
            }
            if let Some(format) = value.get("format") {
                let format = format.as_object().ok_or("inventory_custom_format_invalid")?;
                match format.get("type").and_then(Value::as_str) {
                    Some("text") if format.len()==1 => (),
                    Some("grammar") if format.len()==3 &&
                        matches!(format.get("syntax").and_then(Value::as_str),Some("lark"|"regex")) &&
                        format.get("definition").and_then(Value::as_str).is_some_and(|s| !s.is_empty()) => (),
                    _ => return Err("inventory_custom_format_invalid"),
                }
            }
        }
        _ => return Err("inventory_tool_type_unsupported"),
    }
    name(&value["name"])
}

struct Collector {
    definitions: BTreeMap<String, Value>,
    tool_hashes: BTreeMap<String, String>,
}
impl Collector {
    fn endpoint(&mut self, key: String, definition: &Value) -> Result<(), &'static str> {
        if self.tool_hashes.len() >= MAX_ENDPOINTS {
            return Err("inventory_tool_limit");
        }
        let digest = plugness_ir::canonical::hash(definition).map_err(|_|"inventory_schema_invalid")?;
        if self.tool_hashes.insert(key,digest).is_some() {
            return Err("inventory_duplicate_tool");
        }
        Ok(())
    }
    fn collect(&mut self, tools: &Value) -> Result<(), &'static str> {
        let tools = tools.as_array().ok_or("inventory_tools_not_array")?;
        if tools.len() > MAX_ENDPOINTS {
            return Err("inventory_tool_limit");
        }
        for definition in tools {
            let key = name(&definition["name"])?.to_owned();
            // A function and a namespace with the same root name are ambiguous.
            // Split declarations of a namespace are likewise rejected.
            if self.definitions.contains_key(&key) {
                return Err("inventory_duplicate_tool");
            }
            let normalized = if definition["type"] == "namespace" {
                fields(definition,&["type","name","description","tools"])?;
                let children = definition["tools"].as_array()
                    .filter(|v| !v.is_empty() && v.len() <= MAX_ENDPOINTS)
                    .ok_or("inventory_namespace_empty_or_invalid")?;
                let mut metadata = definition.clone();
                metadata.as_object_mut().unwrap().remove("tools");
                let mut sorted = BTreeMap::new();
                for child in children {
                    let child_name = leaf(child)?;
                    let endpoint = format!("{key}.{child_name}");
                    self.endpoint(endpoint, &json!({"namespace":metadata,"tool":child}))?;
                    if sorted.insert(child_name.to_owned(),child.clone()).is_some() {
                        return Err("inventory_duplicate_tool");
                    }
                }
                let mut normalized = definition.clone();
                normalized["tools"] = Value::Array(sorted.into_values().collect());
                normalized
            } else {
                leaf(definition)?;
                self.endpoint(key.clone(), definition)?;
                definition.clone()
            };
            self.definitions.insert(key,normalized);
        }
        Ok(())
    }
}

/// Parse top-level tools plus typed additional-tools input items. Unknown tool
/// kinds or fields require an adapter update, never an optimistic empty list.
/// `request` must come from the actual outbound bytes parsed with duplicate-key
/// rejection; a `Value` alone cannot reveal duplicate JSON object keys.
pub fn parse(request: &Value) -> Result<Inventory, &'static str> {
    if !request.is_object() { return Err("inventory_request_invalid"); }
    let mut collector = Collector { definitions:BTreeMap::new(),tool_hashes:BTreeMap::new() };
    if let Some(tools) = request.get("tools") { collector.collect(tools)?; }
    match request.get("input") {
        None | Some(Value::String(_)) => (),
        Some(Value::Array(items)) => {
            for item in items {
                let object = item.as_object().ok_or("inventory_input_invalid")?;
                if object.get("type").and_then(Value::as_str)==Some("additional_tools") {
                    let tools = object.get("tools").ok_or("inventory_additional_tools_missing")?;
                    if tools.as_array().is_some_and(Vec::is_empty) {
                        return Err("inventory_additional_tools_empty");
                    }
                    collector.collect(tools)?;
                } else if object.contains_key("tools") {
                    return Err("inventory_tools_location_unsupported");
                }
            }
        }
        _ => return Err("inventory_input_invalid"),
    }
    if collector.tool_hashes.is_empty() { return Err("inventory_empty"); }
    let normalized = Value::Array(collector.definitions.into_values().collect());
    let bytes = plugness_ir::canonical::to_vec(&normalized).map_err(|_|"inventory_schema_invalid")?;
    if bytes.len() > MAX_SCHEMA_BYTES { return Err("inventory_schema_limit"); }
    Ok(Inventory {
        endpoints:collector.tool_hashes.keys().cloned().collect(),
        schema_sha256:plugness_ir::canonical::sha256_hex(&bytes),
        tool_hashes:collector.tool_hashes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_boundary_rejects_duplicate_keys_including_nested_schemas() {
        assert_eq!(parse_bytes(br#"{"tools":[],"tools":[]}"#), Err("inventory_request_json_invalid"));
        assert_eq!(parse_bytes(br#"{"tools":[{"type":"function","name":"read","parameters":{"type":"object","type":"string"}}]}"#), Err("inventory_request_json_invalid"));
    }
    #[test]
    fn guard_checks_each_request_and_cannot_recover_after_schema_drift() {
        let mut request = json!({"model":"observed-model","tools":[function("read")],"input":"first"});
        let original = serde_json::to_vec(&request).unwrap();
        let mut guard = RequestGuard::from_observed_bytes(&original).unwrap();
        request["input"] = json!("next turn");
        assert_eq!(guard.check(&serde_json::to_vec(&request).unwrap()), Ok(()));
        request["tools"][0]["parameters"]["additionalProperties"] = json!(true);
        assert_eq!(guard.check(&serde_json::to_vec(&request).unwrap()), Err("inventory_schema_changed"));
        assert_eq!(guard.check(&original), Err("inventory_guard_closed"));
        let mut guard = RequestGuard::from_observed_bytes(&original).unwrap();
        request = serde_json::from_slice(&original).unwrap();
        request["model"] = json!("different-model");
        assert_eq!(guard.check(&serde_json::to_vec(&request).unwrap()), Err("inventory_model_changed"));
    }
    fn function(name: &str) -> Value {
        json!({"type":"function","name":name,"description":"Synthetic endpoint",
            "parameters":{"type":"object","properties":{}},"strict":false})
    }
    fn custom(name: &str) -> Value {
        json!({"type":"custom","name":name,"description":"Synthetic custom input",
            "format":{"type":"grammar","syntax":"lark","definition":"start: /.+/"}})
    }
    #[test]
    fn legacy_flat_tools_are_explicit_names_without_capability_aliases() {
        let inventory = parse(&json!({"tools":[function("shell_command"),custom("apply_patch")]})).unwrap();
        assert_eq!(inventory.endpoints,BTreeSet::from(["shell_command".into(),"apply_patch".into()]));
        assert!(!inventory.endpoints.contains("Read"));
        let reordered = parse(&json!({"tools":[custom("apply_patch"),function("shell_command")]})).unwrap();
        assert_eq!(inventory,reordered);
    }
    #[test]
    fn namespace_schema_and_descriptions_are_hashed_without_parsing_prose() {
        let mut request = json!({"tools":[{"type":"namespace","name":"functions","description":"ns",
            "tools":[custom("exec"),function("wait")]}]});
        let first = parse(&request).unwrap();
        assert_eq!(first.endpoints,BTreeSet::from(["functions.exec".into(),"functions.wait".into()]));
        request["tools"][0]["tools"][0]["description"] = json!("Mentions tools.Read, but grants no such endpoint");
        let changed = parse(&request).unwrap();
        assert_eq!(changed.endpoints,first.endpoints);
        assert_ne!(changed.schema_sha256,first.schema_sha256);
        assert_ne!(changed.tool_hashes["functions.exec"],first.tool_hashes["functions.exec"]);
        request["tools"][0]["description"] = json!("new namespace description");
        assert_ne!(parse(&request).unwrap().schema_sha256,changed.schema_sha256);
    }
    #[test]
    fn additional_tools_join_top_level_and_ignore_only_envelopes() {
        let mut request = json!({"tools":[function("read")],"input":[
            {"type":"message","role":"user","content":"Synthetic prompt"},
            {"type":"additional_tools","id":"random-1","tools":[{"type":"namespace","name":"local",
                "description":"local tools","tools":[function("inspect")]}]}
        ]});
        let first = parse(&request).unwrap();
        assert_eq!(first.endpoints,BTreeSet::from(["read".into(),"local.inspect".into()]));
        request["input"][1]["id"] = json!("random-2");
        request["input"][0]["content"] = json!("Changed prompt");
        assert_eq!(parse(&request).unwrap(),first);
        request["input"][1]["tools"][0]["tools"][0]["parameters"]["required"] = json!(["key"]);
        assert_ne!(parse(&request).unwrap().schema_sha256,first.schema_sha256);
    }
    #[test]
    fn unknown_duplicate_ambiguous_and_malformed_definitions_fail_closed() {
        for request in [
            json!({}),json!({"tools":[]}),json!({"tools":null}),json!({"tools":{}}),
            json!({"tools":[{"type":"web_search","name":"web"}]}),
            json!({"tools":[{"type":"function","name":"x","parameters":null}]}),
            json!({"tools":[{"type":"function","name":"x","parameters":{},"strict":"false"}]}),
            json!({"tools":[{"type":"function","name":"x.y","parameters":{}}]}),
            json!({"tools":[{"type":"function","name":"","parameters":{}}]}),
            json!({"tools":[{"type":"custom","name":"x","format":{"type":"unknown"}}]}),
            json!({"tools":[{"type":"namespace","name":"ns","tools":[]}]}),
            json!({"tools":[function("x"),function("x")]}),
            json!({"tools":[function("x")],"input":[{"type":"additional_tools","tools":[function("x")]}]}),
            json!({"tools":[function("ns"),{"type":"namespace","name":"ns","tools":[function("x")]}]}),
            json!({"tools":[{"type":"namespace","name":"ns","tools":[function("x"),function("x")]}]}),
            json!({"tools":[{"type":"namespace","name":"ns","tools":[{"type":"namespace","name":"inner","tools":[function("x")]}]}]}),
            json!({"tools":[function("x")],"input":[{"type":"additional_tools","tools":[]}]}),
            json!({"tools":[function("x")],"input":[{"type":"additional_tools"}]}),
            json!({"tools":[function("x")],"input":[{"type":"message","tools":[function("y")]}]}),
        ] {
            assert!(parse(&request).is_err(),"accepted malformed inventory: {request}");
        }
        let mut unsupported = function("x");
        unsupported["unknown_capability"] = json!(true);
        assert!(parse(&json!({"tools":[unsupported]})).is_err());
    }
}
