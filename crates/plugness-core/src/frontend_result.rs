//! FEP result validation; protocol failures must not become configuration data.
use plugness_types::ProjectPath;
use serde_json::Value;

#[derive(Debug)]
pub struct CompileResult {
    /// Schema-checked transport IR only; semantic/capability gates still follow.
    pub ir: Option<Value>,
    /// Rejected input for diagnostic evidence only. Never activation input.
    pub rejected_document: Option<Value>,
    pub diagnostics: Vec<Value>,
    pub schema_errors: Vec<plugness_ir::document::StructuralError>,
    pub frontend: String,
}

pub fn compile(
    result: &Value,
    frontend: &str,
    version: &str,
    locked_hash: &plugness_types::Sha256,
) -> Result<CompileResult, &'static str> {
    let object = result
        .as_object()
        .ok_or("compile result must be an object")?;
    let diagnostics = diagnostics(
        object
            .get("diagnostics")
            .ok_or("compile diagnostics missing")?,
        frontend,
    )?;
    let ir = object.get("ir").ok_or("compile IR missing")?;
    let has_errors = diagnostics.iter().any(|item| item["severity"] == "error");
    if ir.is_null() {
        if !has_errors {
            return Err("null compile IR requires an error diagnostic");
        }
        return Ok(CompileResult {
            ir: None,
            rejected_document: None,
            diagnostics,
            schema_errors: Vec::new(),
            frontend: frontend.into(),
        });
    }
    if !ir.is_object() || has_errors {
        return Err("compile IR must be an object without error diagnostics");
    }
    if ir["frontend"]["name"] != frontend || ir["frontend"]["version"] != version {
        return Err("compile IR producer differs from verified frontend");
    }
    let mut ir = ir.clone();
    // ADR-044: a frontend cannot attest to its own executable identity.
    ir["frontend"]["binarySha256"] = Value::String(locked_hash.as_str().into());
    let bytes = serde_json::to_vec(&ir).map_err(|_| "cannot serialize compile IR")?;
    let schema_errors = match plugness_ir::document::parse(&bytes) {
        Ok(parsed) => plugness_ir::document::schema_errors(&parsed),
        Err(error) => vec![error],
    };
    let (ir, rejected_document) = if schema_errors.is_empty() {
        (Some(ir), None)
    } else {
        (None, Some(ir))
    };
    Ok(CompileResult {
        ir,
        rejected_document,
        diagnostics,
        schema_errors,
        frontend: frontend.into(),
    })
}

pub fn detect(result: &Value) -> Result<Option<ProjectPath>, &'static str> {
    match result.as_object().and_then(|object| object.get("entry")) {
        Some(Value::Null) => Ok(None),
        Some(Value::String(path)) => path
            .parse()
            .map(Some)
            .map_err(|_| "invalid detect entry path"),
        _ => Err("detect result requires entry string or null"),
    }
}

/// Validate raw ownership/interface identity before creating redacted display
/// records. Only declared diagnostic fields are returned. For contextually
/// flagged values (for example entropy findings), use diagnostics_redacted.
pub fn diagnostics(value: &Value, frontend: &str) -> Result<Vec<Value>, &'static str> {
    diagnostics_redacted(value, frontend, &[])
}

/// IR-50/NFR-SEC-04: redact known secret forms and supplied contextual findings.
/// Structural locations containing secrets become null rather than fabricated
/// paths/identities. A sensitive producer is displayed as `redacted`; all raw
/// producer identity checks happen first, never against that display value.
pub fn diagnostics_redacted(
    value: &Value,
    frontend: &str,
    flagged: &[&str],
) -> Result<Vec<Value>, &'static str> {
    value
        .as_array()
        .ok_or("diagnostics must be an array")?
        .iter()
        .map(|item| {
            let object = item.as_object().ok_or("diagnostic must be an object")?;
            let code = object
                .get("code")
                .and_then(Value::as_str)
                .ok_or("diagnostic code missing")?;
            let bytes = code.as_bytes();
            if bytes.len() != 8
                || !code.starts_with("PLG-")
                || !(b'1'..=b'5').contains(&bytes[4])
                || !bytes[5..].iter().all(u8::is_ascii_digit)
            {
                return Err("diagnostic code outside frontend ownership");
            }
            if !matches!(item["severity"].as_str(), Some("error" | "warning")) {
                return Err("invalid diagnostic severity");
            }
            if item["message"].as_str().is_none() {
                return Err("diagnostic message missing");
            }
            match object.get("file") {
                Some(Value::Null) => (),
                Some(Value::String(path)) if path.parse::<ProjectPath>().is_ok() => (),
                _ => return Err("invalid diagnostic file"),
            }
            for key in ["line", "column"] {
                match object.get(key) {
                    Some(Value::Null) => (),
                    Some(value)
                        if value.as_u64().is_some_and(|n| {
                            n > 0 && n <= plugness_ir::canonical::MAX_SAFE_INTEGER as u64
                        }) => {}
                    _ => return Err("invalid diagnostic coordinate"),
                }
            }
            for key in ["subject", "keyPath", "hint"] {
                if object
                    .get(key)
                    .is_some_and(|value| !value.is_null() && !value.is_string())
                {
                    return Err("invalid optional diagnostic string");
                }
            }
            if item["keyPath"]
                .as_str()
                .is_some_and(|path| plugness_ir::key_path::parse(path).is_err())
            {
                return Err("invalid diagnostic key path");
            }
            if let Some(resource) = object.get("resource").filter(|value| !value.is_null()) {
                if !resource.is_object()
                    || resource["kind"]
                        .as_str()
                        .is_none_or(|kind| !plugness_ir::document::KINDS.contains(&kind))
                    || resource["name"]
                        .as_str()
                        .is_none_or(|name| name.parse::<plugness_types::Name>().is_err())
                {
                    return Err("invalid diagnostic resource");
                }
            }
            if let Some(origin) = object.get("origin").filter(|value| !value.is_null()) {
                if !plugness_ir::origin::invalid_members(origin, frontend).is_empty() {
                    return Err("invalid diagnostic origin");
                }
            }
            if object
                .get("frontend")
                .is_some_and(|value| value.as_str() != Some(frontend))
            {
                return Err("diagnostic frontend differs from producer");
            }
            if item["more"].as_str() != Some(format!("plugness explain {code}").as_str()) {
                return Err("invalid diagnostic explain command");
            }
            // Project into the interface envelope rather than forwarding
            // arbitrary extension fields (including nested resource extras).
            let mut output = Value::Object(
                object
                    .iter()
                    .filter(|(key, _)| {
                        [
                            "code", "severity", "message", "file", "line", "column", "subject",
                            "keyPath", "resource", "origin", "hint", "more",
                        ]
                        .contains(&key.as_str())
                    })
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect(),
            );
            output["frontend"] = Value::String(
                if sensitive_text(frontend, flagged) {
                    "redacted"
                } else {
                    frontend
                }
                .into(),
            );
            if let Some(resource) = output.get_mut("resource").and_then(Value::as_object_mut) {
                resource.retain(|key, _| ["kind", "name"].contains(&key.as_str()));
            }
            if let Some(derivation) = output
                .pointer_mut("/origin/derivation")
                .and_then(Value::as_object_mut)
            {
                derivation.retain(|key, _| ["rule", "premises"].contains(&key.as_str()));
            }
            for key in ["file", "subject", "keyPath", "resource", "origin"] {
                if output
                    .get(key)
                    .is_some_and(|value| sensitive_value(value, flagged))
                {
                    output[key] = Value::Null;
                    if key == "file" {
                        output["line"] = Value::Null;
                        output["column"] = Value::Null;
                    }
                }
            }
            for key in ["message", "hint"] {
                if let Some(text) = output[key].as_str() {
                    output[key] = Value::String(plugness_ir::secret_scan::redact(text, flagged));
                }
            }
            Ok(output)
        })
        .collect()
}

fn sensitive_text(text: &str, flagged: &[&str]) -> bool {
    plugness_ir::secret_scan::known_form(text).is_some()
        || flagged
            .iter()
            .any(|value| !value.is_empty() && text.contains(value))
}

fn sensitive_value(value: &Value, flagged: &[&str]) -> bool {
    match value {
        Value::String(text) => sensitive_text(text, flagged),
        Value::Array(values) => values.iter().any(|value| sensitive_value(value, flagged)),
        Value::Object(object) => object
            .iter()
            .any(|(key, value)| sensitive_text(key, flagged) || sensitive_value(value, flagged)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn accepted_diagnostics_redact_structural_secrets_after_identity_validation() {
        let secret = format!("sk-{}", "x".repeat(24));
        let original = json!({
            "code":"PLG-3104","severity":"error","message":format!("bad {secret}"),
            "hint":format!("replace {secret}"),"file":format!("src/{secret}.ttl"),
            "line":1,"column":2,"subject":format!("urn:{secret}"),
            "keyPath":format!("spec.tools[{secret}]"),
            "resource":{"kind":"Blueprint","name":secret},
            "origin":{"layer":"inferred","source":"config.ttl","subject":format!("urn:{secret}"),"derivation":{"rule":"rule-1","premises":[format!("urn:{secret}")]}},
            "frontend":"onto","more":"plugness explain PLG-3104",
            "debug":{"raw":secret},"unexpectedSecret":secret
        });
        let output = diagnostics(&json!([original.clone()]), "onto").unwrap();
        let result = &output[0];
        assert!(!result.to_string().contains(&secret));
        for key in [
            "file", "line", "column", "subject", "keyPath", "resource", "origin",
        ] {
            assert_eq!(result.get(key), Some(&Value::Null), "{key}");
        }
        assert!(result.get("debug").is_none());
        assert!(result.get("unexpectedSecret").is_none());
        assert_eq!(result["frontend"], "onto");
        assert!(result["message"].as_str().unwrap().contains("[redacted]"));
        assert!(result["hint"].as_str().unwrap().contains("[redacted]"));
        // Sanitization is a display copy; invalid raw locations/identity still
        // fail rather than being made valid by removing their contents.
        let mut invalid = original.clone();
        invalid["frontend"] = json!("yaml");
        assert!(diagnostics(&json!([invalid]), "onto").is_err());
        let mut invalid = original.clone();
        invalid["file"] = json!(format!("../{secret}"));
        assert!(diagnostics(&json!([invalid]), "onto").is_err());
        assert!(original.to_string().contains(&secret));
        // The required frontend display field cannot be null, but producer
        // equality is checked before replacing a sensitive identity.
        let producer = json!({"code":"PLG-3104","severity":"error","message":"bad","file":null,"line":null,"column":null,"frontend":secret,"more":"plugness explain PLG-3104"});
        assert_eq!(
            diagnostics(&json!([producer]), &secret).unwrap()[0]["frontend"],
            "redacted"
        );
    }

    #[test]
    fn diagnostic_projection_removes_unknown_data_and_supports_contextual_redaction() {
        let token = "aB3$xY9!kLm2#Qp7ZrTu";
        let original = json!({
            "code":"PLG-3104","severity":"error","message":format!("bad {token}"),
            "hint":token,"file":"config.ttl","line":1,"column":2,
            "subject":format!("urn:{token}"),"keyPath":"spec.instructions",
            "resource":{"kind":"Blueprint","name":"agent","raw":token},
            "origin":{"layer":"inferred","source":"config.ttl","subject":"urn:agent","derivation":{"rule":"rule-1","premises":[]}},
            "extra":token,"frontend":"onto","more":"plugness explain PLG-3104"
        });
        let projected = diagnostics(&json!([original.clone()]), "onto").unwrap();
        assert_eq!(
            projected[0]["resource"],
            json!({"kind":"Blueprint","name":"agent"})
        );
        assert!(projected[0]["origin"]["derivation"].get("debug").is_none());
        assert!(projected[0].get("extra").is_none());
        let redacted = diagnostics_redacted(&json!([original]), "onto", &[token]).unwrap();
        assert!(!redacted[0].to_string().contains(token));
        assert_eq!(redacted[0]["file"], "config.ttl");
        assert_eq!(redacted[0]["keyPath"], "spec.instructions");
        assert_eq!(redacted[0]["subject"], Value::Null);
        assert_eq!(redacted[0]["resource"]["name"], "agent");
        assert!(diagnostics(&Value::Array(redacted), "onto").is_ok());
    }
    #[test]
    fn compile_failure_requires_error_diagnostics_and_never_returns_ir() {
        let hash = "a".repeat(64).parse().unwrap();
        let diagnostic = json!({"code":"PLG-1001","severity":"error","message":"invalid source","file":null,"line":null,"column":null,"more":"plugness explain PLG-1001"});
        let failure = json!({"ir":null,"diagnostics":[diagnostic.clone()]});
        let result = compile(&failure, "yaml", "0.1.0", &hash).unwrap();
        assert!(result.ir.is_none());
        assert_eq!(result.diagnostics[0]["frontend"], "yaml");
        for invalid in [
            json!({"ir":null,"diagnostics":[]}),
            json!({"ir":{},"diagnostics":[diagnostic]}),
            json!({"ir":{},"diagnostics":[]}),
        ] {
            assert!(compile(&invalid, "yaml", "0.1.0", &hash).is_err());
        }
    }

    #[test]
    fn detects_only_relative_entries_and_preserves_none() {
        assert!(detect(&json!({"entry":null})).unwrap().is_none());
        assert_eq!(
            detect(&json!({"entry":"plugness.yaml"}))
                .unwrap()
                .unwrap()
                .as_str(),
            "plugness.yaml"
        );
        for value in [
            json!({}),
            json!({"entry":1}),
            json!({"entry":"../outside"}),
            json!({"entry":"C:/file"}),
        ] {
            assert!(detect(&value).is_err());
        }
    }
    #[test]
    fn diagnostic_contract_rejects_wrong_ownership_and_adds_producer() {
        let original = json!({"code":"PLG-3104","severity":"error","message":"unknown key","file":"plugness.yaml","line":1,"column":2,"more":"plugness explain PLG-3104"});
        let output = diagnostics(&json!([original.clone()]), "yaml").unwrap();
        assert_eq!(output[0]["frontend"], "yaml");
        for (key, value) in [
            ("code", json!("PLG-6001")),
            ("severity", json!("info")),
            ("file", json!("../outside")),
            ("line", json!(0)),
            ("column", json!(-1)),
            ("frontend", json!("core")),
            ("more", json!("wrong")),
            ("keyPath", json!("spec[")),
            ("resource", json!({"kind":"Unknown","name":"x"})),
        ] {
            let mut bad = original.clone();
            bad[key] = value;
            assert!(diagnostics(&json!([bad]), "yaml").is_err(), "{key}");
        }
        let mut secret = original;
        secret["message"] = json!(format!("token sk-{}", "x".repeat(24)));
        assert!(
            !diagnostics(&json!([secret]), "yaml").unwrap()[0]["message"]
                .as_str()
                .unwrap()
                .contains("sk-")
        );
    }
}
