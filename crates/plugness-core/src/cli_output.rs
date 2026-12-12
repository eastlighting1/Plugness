//! CLI operation envelopes and stream separation (IF-CLI-04 / Annex C 1.6).
//! The command owns exit-code classification and contextual secret scanning.
use serde_json::{Value, json};

#[derive(Debug, PartialEq, Eq)]
pub struct Output {
    pub exit_code: u8,
    pub stdout: String,
    pub stderr: String,
}

fn validate_diagnostic(value: &Value) -> Result<(), &'static str> {
    let object = value.as_object().ok_or("diagnostic must be an object")?;
    let code = value["code"].as_str().ok_or("diagnostic code missing")?;
    if code.len() != 8
        || !code.starts_with("PLG-")
        || !code.as_bytes()[4..].iter().all(u8::is_ascii_digit)
    {
        return Err("invalid diagnostic code");
    }
    if !matches!(
        value["severity"].as_str(),
        Some("error" | "warning" | "info")
    ) {
        return Err("invalid diagnostic severity");
    }
    if !value["message"].is_string() || value["frontend"].as_str().is_none_or(str::is_empty) {
        return Err("diagnostic message or frontend missing");
    }
    if value["more"].as_str() != Some(format!("plugness explain {code}").as_str()) {
        return Err("invalid diagnostic more reference");
    }
    match object.get("file") {
        Some(Value::Null) => (),
        Some(Value::String(path)) if path.parse::<plugness_types::ProjectPath>().is_ok() => (),
        _ => return Err("invalid diagnostic file"),
    }
    for key in ["line", "column"] {
        match object.get(key) {
            Some(Value::Null) => (),
            Some(value)
                if value.as_u64().is_some_and(|number| {
                    number > 0 && number <= plugness_ir::canonical::MAX_SAFE_INTEGER as u64
                }) => {}
            _ => return Err("invalid diagnostic coordinate"),
        }
    }
    for key in ["subject", "keyPath", "hint"] {
        if object
            .get(key)
            .is_some_and(|value| !value.is_null() && !value.is_string())
        {
            return Err("invalid diagnostic optional string");
        }
    }
    if let Some(resource) = object.get("resource").filter(|value| !value.is_null()) {
        let resource = resource.as_object().ok_or("invalid diagnostic resource")?;
        if resource.len() != 2
            || !resource.get("kind").is_some_and(Value::is_string)
            || !resource.get("name").is_some_and(Value::is_string)
        {
            return Err("invalid diagnostic resource");
        }
    }
    if object
        .get("origin")
        .is_some_and(|value| !value.is_null() && !value.is_object())
    {
        return Err("invalid diagnostic origin");
    }
    Ok(())
}

fn redact(value: &mut Value) {
    match value {
        Value::String(text) => *text = plugness_ir::secret_scan::redact(text, &[]),
        Value::Array(items) => items.iter_mut().for_each(redact),
        Value::Object(items) => items.values_mut().for_each(redact),
        _ => (),
    }
}
fn line(text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!("{}\n", text.trim_end_matches(['\r', '\n']))
    }
}
fn diagnostic_text(value: &Value) -> String {
    let file = value["file"].as_str().unwrap_or("<unknown>");
    let row = value["line"]
        .as_u64()
        .map_or_else(|| "?".into(), |n| n.to_string());
    let column = value["column"]
        .as_u64()
        .map_or_else(|| "?".into(), |n| n.to_string());
    let mut output = format!(
        "{file}:{row}:{column}  {}  {}\n{}\n",
        value["severity"].as_str().unwrap(),
        value["code"].as_str().unwrap(),
        value["message"].as_str().unwrap()
    );
    if let Some(hint) = value["hint"].as_str() {
        output.push_str(&format!("hint: {hint}\n"));
    }
    output.push_str(&format!("more: {}\n", value["more"].as_str().unwrap()));
    output
}

/// Produce complete streams without writing them. Contextual high-entropy
/// secrets must already be redacted by the operation; this boundary additionally
/// removes known secret forms. Hashes/IDs are not reformatted or recomputed.
/// An error diagnostic changes envelope status even when the supplied exit code
/// is zero; commands remain responsible for the command-specific exit mapping.
pub fn render(
    json: bool,
    exit_code: u8,
    mut data: Value,
    mut diagnostics: Vec<Value>,
    text: &str,
) -> Result<Output, &'static str> {
    if !matches!(exit_code, 0..=7 | 10) {
        return Err("unassigned CLI exit code");
    }
    if !data.is_object() {
        return Err("operation data must be an object");
    }
    for diagnostic in &diagnostics {
        validate_diagnostic(diagnostic)?;
    }
    let failed = exit_code != 0 || diagnostics.iter().any(|value| value["severity"] == "error");
    redact(&mut data);
    diagnostics.iter_mut().for_each(redact);
    if json {
        let envelope = json!({"schema":1,"status":if failed {"error"} else {"ok"},"data":data,"diagnostics":diagnostics});
        let stdout =
            serde_json::to_string(&envelope).map_err(|_| "cannot serialize CLI envelope")? + "\n";
        Ok(Output {
            exit_code,
            stdout,
            stderr: String::new(),
        })
    } else {
        Ok(Output {
            exit_code,
            stdout: line(&plugness_ir::secret_scan::redact(text, &[])),
            stderr: diagnostics.iter().map(diagnostic_text).collect(),
        })
    }
}

/// Usage errors always retain the synopsis on stderr, including JSON mode.
pub fn usage(json: bool, synopsis: &str) -> Output {
    let mut output = render(json, 2, json!({}), Vec::new(), "").expect("fixed usage envelope");
    output.stderr = line(&plugness_ir::secret_scan::redact(synopsis, &[]));
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    fn diagnostic(severity: &str) -> Value {
        json!({"code":"PLG-3104","severity":severity,"message":"unknown field","file":"config.json",
            "line":3,"column":7,"frontend":"ir","hint":"remove the field","more":"plugness explain PLG-3104"})
    }
    #[test]
    fn json_is_one_complete_envelope_and_human_streams_are_separate() {
        let data = json!({"snapshot_id":format!("sha256:{}","a".repeat(64))});
        let output = render(
            true,
            0,
            data.clone(),
            vec![diagnostic("warning")],
            "ignored human text",
        )
        .unwrap();
        assert!(output.stderr.is_empty());
        assert_eq!(output.stdout.lines().count(), 1);
        assert!(output.stdout.ends_with('\n'));
        let envelope: Value = serde_json::from_str(&output.stdout).unwrap();
        assert_eq!(envelope["schema"], 1);
        assert_eq!(envelope["status"], "ok");
        assert_eq!(envelope["data"], data);
        let human = render(
            false,
            3,
            json!({}),
            vec![diagnostic("error")],
            "Snapshot candidate\n",
        )
        .unwrap();
        assert_eq!(human.stdout, "Snapshot candidate\n");
        assert_eq!(
            human.stderr,
            "config.json:3:7  error  PLG-3104\nunknown field\nhint: remove the field\nmore: plugness explain PLG-3104\n"
        );
        for (exit, diagnostics) in [(0, vec![diagnostic("error")]), (1, vec![])] {
            let output = render(true, exit, json!({}), diagnostics, "").unwrap();
            let envelope: Value = serde_json::from_str(&output.stdout).unwrap();
            assert_eq!(envelope["status"], "error");
        }
    }
    #[test]
    fn known_secrets_are_redacted_and_usage_stays_machine_readable() {
        let secret = format!("sk-{}", "x".repeat(24));
        let mut item = diagnostic("info");
        item["message"] = json!(secret);
        item["hint"] = json!(secret);
        for json in [false, true] {
            let output = render(
                json,
                0,
                json!({"notes":[secret.clone()]}),
                vec![item.clone()],
                &secret,
            )
            .unwrap();
            assert!(!output.stdout.contains(&secret));
            assert!(!output.stderr.contains(&secret));
        }
        let output = usage(true, "Usage: plugness validate\n");
        assert_eq!(output.exit_code, 2);
        assert_eq!(output.stderr, "Usage: plugness validate\n");
        let value: Value = serde_json::from_str(&output.stdout).unwrap();
        assert_eq!(value["status"], "error");
    }
    #[test]
    fn malformed_diagnostic_fields_are_not_silently_dropped() {
        for (key, value) in [
            ("line", json!(0)),
            ("column", json!("3")),
            ("severity", json!("fatal")),
            ("more", json!("wrong")),
            ("file", json!("../escape")),
        ] {
            let mut item = diagnostic("error");
            item[key] = value;
            assert!(render(true, 3, json!({}), vec![item], "").is_err());
        }
        let mut item = diagnostic("error");
        item.as_object_mut().unwrap().remove("column");
        assert!(render(true, 3, json!({}), vec![item], "").is_err());
        assert!(render(true, 8, json!({}), vec![], "").is_err());
        assert!(render(true, 0, json!([]), vec![], "").is_err());
    }

    #[test]
    fn core_diagnostic_without_source_has_a_complete_interface_envelope() {
        let item = plugness_ir::diagnostic::Diagnostic::new(
            "PLG-3001",
            plugness_ir::diagnostic::Severity::Error,
            "Unsupported IR version".into(),
            "core".into(),
        )
        .to_json();
        let output = render(true, 3, json!({}), vec![item], "").unwrap();
        let value: Value = serde_json::from_str(&output.stdout).unwrap();
        assert!(value["diagnostics"][0]["file"].is_null());
        assert_eq!(value["diagnostics"][0]["more"], "plugness explain PLG-3001");
    }
}
