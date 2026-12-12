//! IR-49 diagnostic envelope. Message producers must enforce IR-50 redaction.
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
}
impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

#[derive(Debug)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub hint: Option<String>,
    pub frontend: String,
    pub resource: Option<Value>,
    pub key_path: Option<String>,
    pub origin: Option<Value>,
}

impl Diagnostic {
    /// Apply values flagged by the contextual scan before either output format.
    pub fn redact_values(&mut self, flagged: &[&str]) {
        self.message = crate::secret_scan::redact(&self.message, flagged);
        self.hint = self
            .hint
            .as_ref()
            .map(|hint| crate::secret_scan::redact(hint, flagged));
        if sensitive_text(&self.frontend, flagged) {
            self.frontend = "redacted".into();
        }
        if self
            .resource
            .as_ref()
            .is_some_and(|value| sensitive_value(value, flagged))
        {
            self.resource = None;
        }
        if self
            .key_path
            .as_ref()
            .is_some_and(|value| sensitive_text(value, flagged))
        {
            self.key_path = None;
        }
        if self
            .origin
            .as_ref()
            .is_some_and(|value| sensitive_value(value, flagged))
        {
            self.origin = None;
        }
    }
    /// Render catalog templates with caller-supplied, already redacted arguments.
    /// Missing arguments fail explicitly rather than leaking template markers.
    pub fn from_catalog(
        code: &str,
        frontend: &str,
        arguments: &std::collections::BTreeMap<&str, &str>,
    ) -> Result<Self, String> {
        let definition = plugness_types::errors::lookup(code)
            .ok_or_else(|| format!("unknown diagnostic code: {code}"))?;
        let severity = match definition.severity {
            plugness_types::errors::Severity::Error => Severity::Error,
            plugness_types::errors::Severity::Warning => Severity::Warning,
            plugness_types::errors::Severity::Info => Severity::Info,
        };
        let mut diagnostic = Self::new(
            definition.code,
            severity,
            render_template(definition.message, arguments)?,
            frontend.into(),
        );
        diagnostic.hint = definition
            .hint
            .map(|hint| render_template(hint, arguments))
            .transpose()?;
        Ok(diagnostic)
    }
    pub fn to_text(&self) -> String {
        let value = self.to_json();
        let file = value["file"].as_str().unwrap_or("<unknown>");
        let line = value["line"]
            .as_u64()
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into());
        let column = value["column"]
            .as_u64()
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into());
        let mut text = format!(
            "{file}:{line}:{column}  {}  {}\n{}\n",
            self.severity.as_str(),
            self.code,
            value["message"].as_str().unwrap_or("")
        );
        if let Some(hint) = value["hint"].as_str() {
            text.push_str(&format!("hint: {hint}\n"));
        }
        text.push_str(&format!("more: plugness explain {}", self.code));
        text
    }

    pub fn new(code: &'static str, severity: Severity, message: String, frontend: String) -> Self {
        Self {
            code,
            severity,
            message,
            frontend,
            hint: None,
            resource: None,
            key_path: None,
            origin: None,
        }
    }

    /// Attach the nearest covering provenance record, comparing parsed segments.
    pub fn at_resource(mut self, resource: &Value, path: &str) -> Self {
        self.resource = Some(json!({"kind":resource["kind"], "name":resource["name"]}));
        self.key_path = Some(path.into());
        if let (Ok(target), Some(origins)) =
            (crate::key_path::parse(path), resource["origin"].as_object())
        {
            self.origin = origins
                .iter()
                .filter_map(|(key, origin)| {
                    let key = crate::key_path::parse(key).ok()?;
                    crate::key_path::is_ancestor(&key, &target).then_some((key.len(), origin))
                })
                .max_by_key(|(depth, _)| *depth)
                .map(|(_, origin)| origin.clone());
        }
        self
    }

    pub fn to_json(&self) -> Value {
        let frontend = if sensitive_text(&self.frontend, &[]) {
            "redacted"
        } else {
            &self.frontend
        };
        let mut result = json!({"code":self.code,"severity":self.severity.as_str(),"message":crate::secret_scan::redact(&self.message, &[]),"frontend":frontend,
            "file":null,"line":null,"column":null,"more":format!("plugness explain {}",self.code)});
        let object = result.as_object_mut().unwrap();
        if let Some(hint) = &self.hint {
            object.insert("hint".into(), json!(crate::secret_scan::redact(hint, &[])));
        }
        if let Some(resource) = &self.resource {
            object.insert(
                "resource".into(),
                if sensitive_value(resource, &[]) {
                    Value::Null
                } else {
                    resource.clone()
                },
            );
        }
        if let Some(path) = &self.key_path {
            object.insert(
                "keyPath".into(),
                if sensitive_text(path, &[]) {
                    Value::Null
                } else {
                    json!(path)
                },
            );
        }
        if let Some(origin) = &self.origin {
            if sensitive_value(origin, &[]) {
                for key in ["origin", "file", "line", "column", "subject"] {
                    object.insert(key.into(), Value::Null);
                }
                return result;
            }
            object.insert("origin".into(), origin.clone());
            for (source, target) in [
                ("source", "file"),
                ("line", "line"),
                ("column", "column"),
                ("subject", "subject"),
            ] {
                if let Some(value) = origin.get(source) {
                    // Provenance can name a default or pack URI. Annex C's file
                    // field is only a project-relative path; preserve other
                    // source identities in origin instead of inventing a file.
                    if target == "file"
                        && value
                            .as_str()
                            .is_none_or(|path| path.parse::<plugness_types::ProjectPath>().is_err())
                    {
                        continue;
                    }
                    object.insert(target.into(), value.clone());
                }
            }
        }
        result
    }
}

#[test]
fn nonfile_provenance_stays_in_origin_without_becoming_a_file() {
    for (layer, source) in [
        ("default", "plugness:default"),
        ("pack", "plugness:pack/starter@1"),
        ("run", "run:--set"),
    ] {
        let resource = json!({"kind":"Blueprint","name":"worker",
            "origin":{"spec":{"layer":layer,"source":source}}});
        assert!(crate::origin::invalid_members(&resource["origin"]["spec"], "ir").is_empty());
        let diagnostic = Diagnostic::new(
            "PLG-4005",
            Severity::Error,
            "Missing secret grant".into(),
            "ir".into(),
        )
        .at_resource(&resource, "spec.secrets");
        let value = diagnostic.to_json();
        assert!(value["file"].is_null());
        assert_eq!(value["origin"]["source"], source);
    }
}

fn sensitive_text(text: &str, flagged: &[&str]) -> bool {
    crate::secret_scan::known_form(text).is_some()
        || flagged
            .iter()
            .any(|value| !value.is_empty() && text.contains(value))
}
fn sensitive_value(value: &Value, flagged: &[&str]) -> bool {
    match value {
        Value::String(text) => sensitive_text(text, flagged),
        Value::Array(items) => items.iter().any(|value| sensitive_value(value, flagged)),
        Value::Object(items) => items
            .iter()
            .any(|(key, value)| sensitive_text(key, flagged) || sensitive_value(value, flagged)),
        _ => false,
    }
}

#[test]
fn rendered_diagnostics_never_leak_sensitive_metadata() {
    let known = format!("sk-{}", "x".repeat(24));
    let flagged = "aB3$xY9!kLm2#Qp7ZrTu";
    for secret in [known.as_str(), flagged] {
        let mut diagnostic = Diagnostic::new(
            "PLG-6005",
            Severity::Error,
            format!("unsafe {secret}"),
            secret.into(),
        );
        diagnostic.hint = Some(format!("remove {secret}"));
        diagnostic.resource = Some(json!({"kind":"Blueprint","name":secret}));
        diagnostic.key_path = Some(format!("spec.values[{secret}]"));
        diagnostic.origin = Some(
            json!({"layer":"project","source":format!("src/{secret}.json"),"line":1,"column":2,"subject":format!("urn:{secret}"),"derivation":{"rule":"rule","premises":[secret]}}),
        );
        if secret == flagged {
            diagnostic.redact_values(&[flagged]);
        }
        let json = diagnostic.to_json();
        assert!(!json.to_string().contains(secret));
        assert!(!diagnostic.to_text().contains(secret));
        assert_eq!(json["frontend"], "redacted");
        assert_eq!(json["code"], "PLG-6005");
        if secret == known {
            assert!(
                diagnostic
                    .origin
                    .as_ref()
                    .unwrap()
                    .to_string()
                    .contains(secret)
            );
        }
    }
    let mut ordinary = Diagnostic::new(
        "PLG-3104",
        Severity::Error,
        "unknown key".into(),
        "yaml".into(),
    );
    ordinary.origin = Some(json!({"layer":"project","source":"config.yaml","line":5,"column":2}));
    assert_eq!(ordinary.to_json()["file"], "config.yaml");
    assert!(ordinary.to_text().starts_with("config.yaml:5:2"));
}

/// Render every Project ceiling failure with both sides' provenance (IR-45).
/// Inputs must have passed schema validation and normalization.
pub fn limit_diagnostics(document: &Value, frontend: &str) -> Result<Vec<Diagnostic>, String> {
    let violations = crate::limits::check(document)?;
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    violations
        .iter()
        .map(|violation| {
            let resource = &resources[violation.resource_index];
            let project = &resources[violation.project_index];
            let kind = resource["kind"].as_str().ok_or("resource kind missing")?;
            let name = resource["name"].as_str().ok_or("resource name missing")?;
            let schema = crate::schema::resource_schema(kind).ok_or("unsupported resource kind")?;
            let project_schema = crate::schema::resource_schema("Project").unwrap();
            let limit = project_schema
                .value_at_path(&project["spec"], &violation.limit_path)
                .ok_or("limit path does not resolve")?
                .to_string();
            let location = Diagnostic::new(
                violation.code,
                Severity::Error,
                String::new(),
                frontend.into(),
            )
            .at_resource(project, &violation.limit_path);
            let limit_origin = location
                .origin
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_else(|| "<unknown>".into());
            let value = schema.value_at_path(&resource["spec"], &violation.path);
            let mut arguments = std::collections::BTreeMap::from([
                ("Kind", kind),
                ("name", name),
                ("keyPath", violation.path.as_str()),
                ("bound", violation.path.as_str()),
                ("limitPath", violation.limit_path.as_str()),
                ("limit", limit.as_str()),
                ("limitOrigin", limit_origin.as_str()),
            ]);
            let rendered_value;
            match violation.code {
                "PLG-5101" => {
                    rendered_value = value
                        .ok_or("violating value path does not resolve")?
                        .to_string();
                    arguments.insert("value", rendered_value.as_str());
                }
                "PLG-5102" if value.is_none() => {}
                _ => return Err("inconsistent limit violation".into()),
            }
            let mut diagnostic = Diagnostic::from_catalog(violation.code, frontend, &arguments)?
                .at_resource(resource, &violation.path);
            if violation.code == "PLG-5102" {
                diagnostic.hint = Some(format!(
                    "define the bound; {} = {limit} (set at {limit_origin})",
                    violation.limit_path
                ));
            }
            Ok(diagnostic)
        })
        .collect()
}

#[test]
fn limit_diagnostics_preserve_values_and_both_origins() {
    let document = json!({"resources":[
        {"kind":"Project","name":"main","spec":{"limits":{"budget":{"session_usd":"1"},"net":{"allow":["*.example.com"]}}},
         "origin":{"spec.limits":{"layer":"project","source":"project.yaml","line":3,"column":1}}},
        {"kind":"Budget","name":"large","spec":{"limits":{"session_usd":"2"}},
         "origin":{"spec.limits":{"layer":"project","source":"budget.yaml","line":7,"column":2}}},
        {"kind":"Blueprint","name":"unset","spec":{},
         "origin":{"spec":{"layer":"project","source":"blueprint.yaml","line":9,"column":1}}},
        {"kind":"Egress","name":"outside","spec":{"allow":["example.com"]}}
    ]});
    let diagnostics = limit_diagnostics(&document, "yaml").unwrap();
    assert_eq!(diagnostics.len(), 3);
    let excess = diagnostics
        .iter()
        .find(|d| d.key_path.as_deref() == Some("spec.limits.session_usd"))
        .unwrap();
    assert_eq!(excess.to_json()["file"], "budget.yaml");
    assert!(excess.message.contains("project.yaml"));
    assert!(excess.message.contains("\"2\""));
    let missing = diagnostics.iter().find(|d| d.code == "PLG-5102").unwrap();
    assert_eq!(missing.to_json()["file"], "blueprint.yaml");
    assert!(missing.to_text().contains("project.yaml"));
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("example.com"))
    );
}

#[test]
fn diagnostic_prose_redaction_covers_hints_and_contextual_values() {
    let token = format!("sk-{}", "x".repeat(24));
    let entropy = "aAbBcCdDeEfFgGhH0123456789!@#$";
    let mut diagnostic = Diagnostic::new(
        "PLG-3107",
        Severity::Error,
        format!("bad {token} and {entropy}"),
        "ir".into(),
    );
    diagnostic.hint = Some(format!("replace {token} and {entropy}"));
    assert!(!diagnostic.to_text().contains(&token));
    diagnostic.redact_values(&[entropy]);
    for output in [diagnostic.to_text(), diagnostic.to_json().to_string()] {
        assert!(!output.contains(&token));
        assert!(!output.contains(entropy));
        assert!(output.contains("[redacted]"));
    }
}

fn render_template(
    template: &str,
    arguments: &std::collections::BTreeMap<&str, &str>,
) -> Result<String, String> {
    let mut result = String::new();
    let mut remaining = template;
    while let Some(start) = remaining.find('{') {
        result.push_str(&remaining[..start]);
        let Some(end) = remaining[start + 1..].find('}') else {
            result.push_str(&remaining[start..]);
            return Ok(result);
        };
        let end = start + 1 + end;
        let key = &remaining[start + 1..end];
        let value = arguments
            .get(key)
            .ok_or_else(|| format!("missing diagnostic argument: {key}"))?;
        // Insert once: braces inside an argument are data, never another template.
        result.push_str(value);
        remaining = &remaining[end + 1..];
    }
    result.push_str(remaining);
    Ok(result)
}

/// Convert field-presence errors without including the offending field's value.
/// Unknown-field suggestions must be selected from the enclosing schema by the caller.
pub fn field_presence_error(
    resource: &Value,
    error: &crate::schema::SchemaError,
    frontend: &str,
    suggestion: Option<&str>,
) -> Result<Diagnostic, String> {
    use crate::key_path::Segment;
    let segments =
        crate::key_path::parse(&error.key_path).map_err(|_| "invalid schema error path")?;
    let Some(Segment::Key(key)) = segments.last() else {
        return Err("field error must identify a map key".into());
    };
    let kind = resource["kind"]
        .as_str()
        .ok_or("resource kind is missing")?;
    let mut arguments = std::collections::BTreeMap::from([("key", key.as_str()), ("Kind", kind)]);
    let diagnostic = match error.code {
        "PLG-3105" => Diagnostic::from_catalog(error.code, frontend, &arguments)?,
        "PLG-3104" => {
            if let Some(suggestion) = suggestion {
                arguments.insert("suggestion", suggestion);
                Diagnostic::from_catalog(error.code, frontend, &arguments)?
            } else {
                let definition = plugness_types::errors::lookup(error.code)
                    .ok_or("missing field diagnostic definition")?;
                Diagnostic::new(
                    definition.code,
                    Severity::Error,
                    render_template(definition.message, &arguments)?,
                    frontend.into(),
                )
            }
        }
        _ => return Err(format!("not a field-presence error: {}", error.code)),
    };
    Ok(diagnostic.at_resource(resource, &error.key_path))
}

#[derive(Debug)]
pub struct SchemaDiagnostics {
    pub diagnostics: Vec<Diagnostic>,
    /// Unconverted errors remain explicit until every schema family has an adapter.
    pub pending: Vec<crate::schema::SchemaError>,
}

#[derive(Debug)]
pub struct ReferenceDiagnostics<'a> {
    pub diagnostics: Vec<Diagnostic>,
    pub pending: Vec<&'a crate::references::ReferenceError>,
}

pub fn reference_diagnostics<'a>(
    document: &Value,
    report: &'a crate::semantic::PartialReport,
    frontend: &str,
    host_tools: &std::collections::BTreeSet<String>,
) -> Result<ReferenceDiagnostics<'a>, String> {
    let mut result = ReferenceDiagnostics {
        diagnostics: Vec::new(),
        pending: Vec::new(),
    };
    for error in &report.references {
        let diagnostic = match error.code {
            "PLG-4001" => missing_reference_error(document, error, frontend, host_tools)?,
            "PLG-4003" => wrong_kind_reference_error(document, error, frontend)?,
            "PLG-4004" => domain_reference_error(document, error, frontend)?,
            "PLG-6002" => {
                let resource = document["resources"]
                    .as_array()
                    .and_then(|items| items.get(error.resource_index))
                    .ok_or("reference resource index is invalid")?;
                let wildcard = error
                    .name
                    .chars()
                    .find(|c| matches!(c, '*' | '?' | '[' | ']' | '{' | '}'))
                    .ok_or("wildcard evidence is missing")?;
                let mut diagnostic = Diagnostic::new(
                    "PLG-6002",
                    Severity::Error,
                    format!(
                        "tools entry \"{}\" at {} contains wildcard \"{wildcard}\"",
                        error.name, error.path
                    ),
                    frontend.into(),
                )
                .at_resource(resource, &error.path);
                diagnostic.hint = Some("list each tool by its exact name".into());
                diagnostic
            }
            _ => {
                result.pending.push(error);
                continue;
            }
        };
        result.diagnostics.push(diagnostic);
    }
    for error in &report.secret_grants {
        result
            .diagnostics
            .push(secret_grant_error(document, error, frontend)?);
    }
    Ok(result)
}

#[test]
fn reference_report_conversion_accounts_for_every_reference_and_grant() {
    let document = json!({"resources":[
        {"kind":"Project","name":"project","spec":{"classes":{},"domains":{}}},
        {"kind":"Blueprint","name":"worker","spec":{"class":"missing","domains":["unknown"],"tools":["db.read","Read*"],"policy":["missing"]}},
        {"kind":"Connector","name":"db","spec":{"target":"secret://db","tools":[{"name":"read"}]}}
    ]});
    let host = std::collections::BTreeSet::from(["Read".into()]);
    let report = crate::semantic::partial_report(&document, &host, &Default::default());
    let converted = reference_diagnostics(&document, &report, "ir", &host).unwrap();
    assert!(converted.pending.is_empty());
    assert_eq!(
        converted.diagnostics.len(),
        report.references.len() + report.secret_grants.len()
    );
    for code in ["PLG-4001", "PLG-4004", "PLG-4005", "PLG-6002"] {
        assert!(
            converted.diagnostics.iter().any(|d| d.code == code),
            "{code}"
        );
    }
}

pub fn wrong_kind_reference_error(
    document: &Value,
    error: &crate::references::ReferenceError,
    frontend: &str,
) -> Result<Diagnostic, String> {
    if error.code != "PLG-4003" {
        return Err("not a wrong-kind reference error".into());
    }
    let resources = document["resources"]
        .as_array()
        .ok_or("resources are missing")?;
    let resource = resources
        .get(error.resource_index)
        .ok_or("reference resource index is invalid")?;
    let targets: Vec<_> = resources
        .iter()
        .filter(|r| r["name"] == error.name)
        .collect();
    let actual = if error.expected_kind.starts_with("Extension/") {
        let target = targets
            .iter()
            .find(|r| r["kind"] == "Extension")
            .ok_or("Extension target is missing")?;
        format!(
            "Extension/{}",
            target["spec"]["type"]
                .as_str()
                .ok_or("Extension type is missing")?
        )
    } else if error.expected_kind == "Brief template" {
        if !targets
            .iter()
            .any(|r| r["kind"] == "Brief" && r["spec"].get("from").is_some())
        {
            return Err("Brief instance target is missing".into());
        }
        "Brief instance".into()
    } else {
        let kinds: std::collections::BTreeSet<_> =
            targets.iter().filter_map(|r| r["kind"].as_str()).collect();
        if kinds.is_empty() || kinds.contains(error.expected_kind.as_str()) {
            return Err("wrong-kind evidence is inconsistent".into());
        }
        kinds.into_iter().collect::<Vec<_>>().join(" or ")
    };
    let args = std::collections::BTreeMap::from([
        ("name", error.name.as_str()),
        ("keyPath", error.path.as_str()),
        ("actualKind", actual.as_str()),
        ("expectedKind", error.expected_kind.as_str()),
    ]);
    Ok(Diagnostic::from_catalog(error.code, frontend, &args)?.at_resource(resource, &error.path))
}

#[test]
fn wrong_kind_diagnostics_distinguish_interfaces_and_brief_instances() {
    let document = json!({"resources":[
        {"kind":"Blueprint","name":"worker","spec":{}},
        {"kind":"Policy","name":"shared","spec":{}},
        {"kind":"Budget","name":"shared","spec":{}},
        {"kind":"Extension","name":"plugin","spec":{"type":"check"}},
        {"kind":"Brief","name":"instance","spec":{"from":"template"}}
    ]});
    for (name, expected, actual) in [
        ("shared", "Shield", "Budget or Policy"),
        ("plugin", "Extension/rule", "Extension/check"),
        ("instance", "Brief template", "Brief instance"),
    ] {
        let error = crate::references::ReferenceError {
            code: "PLG-4003",
            resource_index: 0,
            path: "spec.shield".into(),
            expected_kind: expected.into(),
            name: name.into(),
        };
        let diagnostic = wrong_kind_reference_error(&document, &error, "ir").unwrap();
        assert!(
            diagnostic
                .message
                .contains(&format!("is a {actual}, expected {expected}"))
        );
    }
}

pub fn missing_reference_error(
    document: &Value,
    error: &crate::references::ReferenceError,
    frontend: &str,
    host_tools: &std::collections::BTreeSet<String>,
) -> Result<Diagnostic, String> {
    if error.code != "PLG-4001" {
        return Err("not a missing reference error".into());
    }
    let resources = document["resources"]
        .as_array()
        .ok_or("resources are missing")?;
    let resource = resources
        .get(error.resource_index)
        .ok_or("reference resource index is invalid")?;
    let mut candidates = std::collections::BTreeSet::new();
    match error.expected_kind.as_str() {
        "Class" | "Domain" => {
            let field = if error.expected_kind == "Class" {
                "classes"
            } else {
                "domains"
            };
            if let Some(project) = resources.iter().find(|r| r["kind"] == "Project") {
                if let Some(entries) = project["spec"][field].as_object() {
                    candidates.extend(entries.keys().cloned());
                }
            }
        }
        "Tool" => {
            candidates.extend(host_tools.iter().cloned());
            for connector in resources.iter().filter(|r| r["kind"] == "Connector") {
                if let (Some(name), Some(tools)) = (
                    connector["name"].as_str(),
                    connector["spec"]["tools"].as_array(),
                ) {
                    for tool in tools {
                        if let Some(tool) = tool["name"].as_str() {
                            candidates.insert(format!("{name}.{tool}"));
                        }
                    }
                }
            }
        }
        kind if crate::document::KINDS.contains(&kind) => {
            candidates.extend(
                resources
                    .iter()
                    .filter(|r| r["kind"] == kind)
                    .filter_map(|r| r["name"].as_str().map(str::to_owned)),
            );
        }
        _ => return Err("unsupported reference scope".into()),
    }
    let candidates = serde_json::to_string(&candidates).map_err(|error| error.to_string())?;
    let args = std::collections::BTreeMap::from([
        ("Kind", error.expected_kind.as_str()),
        ("name", error.name.as_str()),
        ("keyPath", error.path.as_str()),
        ("candidates", candidates.as_str()),
    ]);
    Ok(Diagnostic::from_catalog(error.code, frontend, &args)?.at_resource(resource, &error.path))
}

#[test]
fn missing_reference_candidates_use_the_correct_namespace() {
    let document = json!({"resources":[
        {"kind":"Blueprint","name":"worker","spec":{}},
        {"kind":"Project","spec":{"classes":{"fast":{}}}},
        {"kind":"Policy","name":"fast","spec":{}},
        {"kind":"Policy","name":"safe","spec":{}},
        {"kind":"Connector","name":"db","spec":{"tools":[{"name":"read"}]}}
    ]});
    let host = std::collections::BTreeSet::from(["Read".into()]);
    for (kind, expected) in [
        ("Class", "[\"fast\"]"),
        ("Policy", "[\"fast\",\"safe\"]"),
        ("Tool", "[\"Read\",\"db.read\"]"),
    ] {
        let error = crate::references::ReferenceError {
            code: "PLG-4001",
            resource_index: 0,
            path: "spec.policy[0]".into(),
            expected_kind: kind.into(),
            name: "missing".into(),
        };
        let diagnostic = missing_reference_error(&document, &error, "ir", &host).unwrap();
        assert!(diagnostic.hint.unwrap().ends_with(expected));
        assert_eq!(diagnostic.resource.unwrap()["name"], "worker");
    }
}

pub fn domain_reference_error(
    document: &Value,
    error: &crate::references::ReferenceError,
    frontend: &str,
) -> Result<Diagnostic, String> {
    if error.code != "PLG-4004" {
        return Err("not a domain reference error".into());
    }
    let resource = document["resources"]
        .as_array()
        .and_then(|items| items.get(error.resource_index))
        .ok_or("reference resource index is invalid")?;
    let args = std::collections::BTreeMap::from([
        ("id", error.name.as_str()),
        ("keyPath", error.path.as_str()),
    ]);
    Ok(Diagnostic::from_catalog(error.code, frontend, &args)?.at_resource(resource, &error.path))
}

pub fn secret_grant_error(
    document: &Value,
    error: &crate::references::SecretGrantError,
    frontend: &str,
) -> Result<Diagnostic, String> {
    let resource = document["resources"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|r| r["kind"] == "Blueprint" && r["name"] == error.blueprint)
        })
        .ok_or("grant Blueprint is missing")?;
    let path = crate::key_path::render(&[
        crate::key_path::Segment::Key("spec".into()),
        crate::key_path::Segment::Key("secrets".into()),
        crate::key_path::Segment::Key(error.connector.clone()),
    ])
    .map_err(|_| "invalid connector key")?;
    let args = std::collections::BTreeMap::from([
        ("ref", error.secret_ref.as_str()),
        ("connector", error.connector.as_str()),
        ("blueprint", error.blueprint.as_str()),
    ]);
    Ok(Diagnostic::from_catalog("PLG-4005", frontend, &args)?.at_resource(resource, &path))
}

#[test]
fn reference_diagnostics_attach_domain_and_grant_locations() {
    let document = json!({"resources":[{"kind":"Blueprint","name":"worker","spec":{},"origin":{"spec":{"source":"agent.yaml","line":3}}}]});
    let domain = crate::references::ReferenceError {
        code: "PLG-4004",
        resource_index: 0,
        path: "spec.domains[missing]".into(),
        expected_kind: "Domain".into(),
        name: "missing".into(),
    };
    let diagnostic = domain_reference_error(&document, &domain, "yaml").unwrap();
    assert_eq!(
        diagnostic.message,
        "domain \"missing\" referenced at spec.domains[missing] is not declared"
    );
    assert_eq!(diagnostic.to_json()["file"], "agent.yaml");
    let grant = crate::references::SecretGrantError {
        code: "PLG-4005",
        blueprint: "worker".into(),
        connector: "database".into(),
        secret_ref: "secret://database".into(),
    };
    let diagnostic = secret_grant_error(&document, &grant, "yaml").unwrap();
    assert_eq!(
        diagnostic.key_path.as_deref(),
        Some("spec.secrets.database")
    );
    assert_eq!(
        diagnostic.hint.as_deref(),
        Some("add it to secrets.database")
    );
    assert!(diagnostic.message.contains("Blueprint \"worker\""));
}

pub fn resource_schema_diagnostics(
    resource: &Value,
    frontend: &str,
) -> Result<SchemaDiagnostics, String> {
    let kind = resource["kind"]
        .as_str()
        .ok_or("resource kind is missing")?;
    let name = resource["name"]
        .as_str()
        .ok_or("resource name is missing")?;
    let spec = resource.get("spec").ok_or("resource spec is missing")?;
    let schema = crate::schema::resource_schema(kind).ok_or("unsupported resource kind")?;
    let errors =
        crate::schema::validate_spec(kind, name, spec).map_err(|_| "unsupported resource kind")?;
    let mut result = SchemaDiagnostics {
        diagnostics: Vec::new(),
        pending: Vec::new(),
    };
    for error in errors {
        if matches!(error.code, "PLG-3104" | "PLG-3105") {
            let suggestion = if error.code == "PLG-3104" {
                schema.suggest_key(spec, &error.key_path)
            } else {
                None
            };
            result.diagnostics.push(field_presence_error(
                resource,
                &error,
                frontend,
                suggestion.as_deref(),
            )?);
        } else if error.code == "PLG-3106" {
            if let (Some(expected), Some(value)) = (
                schema.expected_type_at_path(spec, &error.key_path),
                schema.value_at_path(spec, &error.key_path),
            ) {
                let actual = match value {
                    Value::Null => "null",
                    Value::Bool(_) => "boolean",
                    Value::String(_) => "string",
                    Value::Array(_) => "array",
                    Value::Object(_) => "object",
                    Value::Number(number) if number.is_i64() || number.is_u64() => "integer",
                    Value::Number(_) => "number",
                };
                let args = std::collections::BTreeMap::from([
                    ("keyPath", error.key_path.as_str()),
                    ("expected", expected),
                    ("actual", actual),
                ]);
                result.diagnostics.push(
                    Diagnostic::from_catalog(error.code, frontend, &args)?
                        .at_resource(resource, &error.key_path),
                );
            } else {
                result.pending.push(error);
            }
        } else if error.code == "PLG-3107" {
            if let Some(constraint) = schema.violated_bound_at_path(spec, &error.key_path) {
                let hint = format!("use a value satisfying {constraint}");
                let args = std::collections::BTreeMap::from([
                    ("keyPath", error.key_path.as_str()),
                    ("value", "[not shown]"),
                    ("constraint", constraint.as_str()),
                    ("constraintHint", hint.as_str()),
                ]);
                result.diagnostics.push(
                    Diagnostic::from_catalog(error.code, frontend, &args)?
                        .at_resource(resource, &error.key_path),
                );
            } else {
                result.pending.push(error);
            }
        } else if error.code == "PLG-3110" {
            let parsed = crate::key_path::parse(&error.key_path).ok();
            if let Some(crate::key_path::Segment::Selector(value)) =
                parsed.as_ref().and_then(|path| path.last())
            {
                let sensitive = crate::secret_scan::known_form(value).is_some()
                    || crate::secret_scan::high_entropy(value)
                    || value.starts_with("secret://");
                let shown = if sensitive {
                    "[redacted]"
                } else {
                    value.as_str()
                };
                let mut parent = parsed.clone().unwrap();
                parent.pop();
                let parent = crate::key_path::render(&parent)
                    .map_err(|_| "invalid duplicate parent path")?;
                let args = std::collections::BTreeMap::from([
                    ("keyPath", parent.as_str()),
                    ("value", shown),
                ]);
                result.diagnostics.push(
                    Diagnostic::from_catalog(error.code, frontend, &args)?
                        .at_resource(resource, &error.key_path),
                );
            } else {
                result.pending.push(error);
            }
        } else if error.code == "PLG-3111" {
            if let (Some(allowed), Some(value)) = (
                schema.allowed_values_at_path(spec, &error.key_path),
                schema
                    .value_at_path(spec, &error.key_path)
                    .and_then(Value::as_str),
            ) {
                let allowed = serde_json::to_string(&allowed).map_err(|error| error.to_string())?;
                let value = if crate::secret_scan::known_form(value).is_some()
                    || crate::secret_scan::high_entropy(value)
                    || value.starts_with("secret://")
                {
                    "[redacted]"
                } else {
                    value
                };
                let args = std::collections::BTreeMap::from([
                    ("keyPath", error.key_path.as_str()),
                    ("value", value),
                    ("allowed", allowed.as_str()),
                ]);
                result.diagnostics.push(
                    Diagnostic::from_catalog(error.code, frontend, &args)?
                        .at_resource(resource, &error.key_path),
                );
            } else {
                result.pending.push(error);
            }
        } else {
            result.pending.push(error);
        }
    }
    Ok(result)
}

#[test]
fn resource_schema_adapter_suggests_keys_and_retains_unconverted_errors() {
    let resource = json!({"kind":"Blueprint","name":"worker","spec":{"instructions":false,"fence":{"shel":"off","fs":"invalid"}}});
    let result = resource_schema_diagnostics(&resource, "yaml").unwrap();
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "PLG-3104" && d.hint.as_deref() == Some("did you mean \"shell\"?"))
    );
    assert!(result.diagnostics.iter().any(|d| d.code == "PLG-3105"));
    assert!(
        result
            .diagnostics
            .iter()
            .any(|e| e.code == "PLG-3111" && e.key_path.as_deref() == Some("spec.fence.fs"))
    );
    assert!(result.diagnostics.iter().any(|d| d.code == "PLG-3106"
        && d.message == "spec.instructions must be of type string, found boolean"));
    let raw = crate::schema::validate_spec("Blueprint", "worker", &resource["spec"]).unwrap();
    assert_eq!(raw.len(), result.diagnostics.len() + result.pending.len());
}

#[test]
fn invalid_enum_diagnostics_redact_secret_forms_and_show_allowed_values() {
    let secret = format!("sk-{}", "a".repeat(24));
    let resource = json!({"kind":"Blueprint","name":"worker","spec":{"fence":{"fs":secret}}});
    let result = resource_schema_diagnostics(&resource, "ir").unwrap();
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|d| d.code == "PLG-3111")
        .unwrap();
    assert!(diagnostic.message.contains("[redacted]"));
    assert!(diagnostic.message.contains("read_only"));
    assert!(diagnostic.message.contains("workcell"));
    assert!(!diagnostic.to_text().contains(&secret));
    assert!(!diagnostic.to_json().to_string().contains(&secret));
}

#[test]
fn duplicate_set_diagnostics_name_the_collection_and_identity() {
    let resource = json!({"kind":"Blueprint","name":"worker","spec":{"tools":["Read","Read"]},"origin":{"spec.tools":{"source":"agent.yaml","line":5}}});
    let result = resource_schema_diagnostics(&resource, "yaml").unwrap();
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|d| d.code == "PLG-3110")
        .unwrap();
    assert_eq!(
        diagnostic.message,
        "duplicate element \"Read\" in spec.tools"
    );
    assert_eq!(diagnostic.key_path.as_deref(), Some("spec.tools[Read]"));
    assert_eq!(diagnostic.to_json()["line"], 5);
    assert_eq!(diagnostic.hint.as_deref(), Some("remove the duplicate"));
}

#[test]
fn field_presence_diagnostics_keep_nested_paths_and_never_copy_values() {
    let resource = json!({"kind":"Blueprint","name":"worker","spec":{"fence":{"shel":"secret-value"}},"origin":{"spec.fence":{"source":"project.yaml","line":12}}});
    let unknown = crate::schema::SchemaError {
        code: "PLG-3104",
        key_path: "spec.fence.shel".into(),
    };
    let diagnostic = field_presence_error(&resource, &unknown, "yaml", Some("shell")).unwrap();
    assert_eq!(diagnostic.message, "unknown key \"shel\" in Blueprint.spec");
    assert_eq!(diagnostic.hint.as_deref(), Some("did you mean \"shell\"?"));
    assert_eq!(diagnostic.to_json()["line"], 12);
    assert!(!diagnostic.to_text().contains("secret-value"));
    assert!(
        field_presence_error(&resource, &unknown, "yaml", None)
            .unwrap()
            .hint
            .is_none()
    );
    let missing = crate::schema::SchemaError {
        code: "PLG-3105",
        key_path: "spec.fence.shell".into(),
    };
    let diagnostic = field_presence_error(&resource, &missing, "yaml", None).unwrap();
    assert_eq!(diagnostic.hint.as_deref(), Some("add \"shell\""));
    assert_eq!(diagnostic.key_path.as_deref(), Some("spec.fence.shell"));
}

#[test]
fn catalog_rendering_requires_arguments_and_never_reinterprets_values() {
    use std::collections::BTreeMap;
    assert!(Diagnostic::from_catalog("PLG-1001", "yaml", &BTreeMap::new()).is_err());
    let args = BTreeMap::from([("directory", "project/{literal}")]);
    let diagnostic = Diagnostic::from_catalog("PLG-1001", "yaml", &args).unwrap();
    assert_eq!(
        diagnostic.message,
        "no entry file found from project/{literal} upward"
    );
    assert_eq!(diagnostic.severity, Severity::Error);
    assert!(diagnostic.hint.unwrap().contains("plugness init"));
    assert!(Diagnostic::from_catalog("PLG-0000", "ir", &args).is_err());
}

/// Keep unsupported capability families explicit while converting known ones.
pub struct CapabilityDiagnostics<'a> {
    pub diagnostics: Vec<Diagnostic>,
    pub pending: Vec<crate::capability::Finding<'a>>,
}

/// Recheck version evidence and preserve Project-error versus manifest-warning
/// severity. Unknown/in-range versions produce no diagnostic.
pub fn host_version_diagnostic(
    document: &Value,
    profile: &crate::capability::HostProfile,
    measured: Option<&str>,
    frontend: &str,
) -> Result<Option<Diagnostic>, String> {
    let project = document["resources"]
        .as_array()
        .ok_or("resources missing")?
        .iter()
        .find(|r| r["kind"] == "Project")
        .ok_or("Project missing")?;
    let project_range = project["spec"]["requires"]["hosts"]
        .get(&profile.host)
        .map(|range| {
            crate::version::Range::new(
                range.get("min").and_then(Value::as_str),
                range.get("max").and_then(Value::as_str),
            )
        })
        .transpose()?;
    let checked = crate::capability::host_version_check(
        measured,
        &profile.version_range,
        project_range.as_ref(),
    )?;
    let crate::capability::HostVersionCheck::OutsideRange {
        severity,
        outside_project,
        ..
    } = checked
    else {
        return Ok(None);
    };
    let range = if outside_project {
        project_range.as_ref().ok_or("Project range missing")?
    } else {
        &profile.version_range
    }
    .to_string();
    let args = std::collections::BTreeMap::from([
        ("host", profile.host.as_str()),
        ("version", measured.ok_or("measured version missing")?),
        ("range", range.as_str()),
    ]);
    let mut diagnostic = Diagnostic::from_catalog("PLG-7004", frontend, &args)?;
    diagnostic.severity = severity;
    if outside_project {
        diagnostic =
            diagnostic.at_resource(project, &format!("spec.requires.hosts.{}", profile.host));
    }
    Ok(Some(diagnostic))
}

/// Render all currently implemented capability families from their evidence.
/// This does not turn a partial assessment into a validated/authorized plan.
pub fn assessment_diagnostics<'a>(
    assessment: &'a crate::capability::Assessment,
    document: &Value,
    profile: &crate::capability::HostProfile,
    measured_version: Option<&str>,
    frontend: &str,
) -> Result<CapabilityDiagnostics<'a>, String> {
    let project = document["resources"]
        .as_array()
        .ok_or("resources missing")?
        .iter()
        .find(|r| r["kind"] == "Project")
        .ok_or("Project missing")?;
    let project_range = project["spec"]["requires"]["hosts"]
        .get(&profile.host)
        .map(|range| {
            crate::version::Range::new(
                range.get("min").and_then(Value::as_str),
                range.get("max").and_then(Value::as_str),
            )
        })
        .transpose()?;
    let checked = crate::capability::host_version_check(
        measured_version,
        &profile.version_range,
        project_range.as_ref(),
    )?;
    if checked != assessment.version {
        return Err("version assessment no longer matches evidence".into());
    }
    let mut result = capability_diagnostics_with_context(assessment, document, profile, frontend)?;
    if let Some(diagnostic) =
        host_version_diagnostic(document, profile, measured_version, frontend)?
    {
        let before = result.pending.len();
        result.pending.retain(|finding| {
            !matches!(finding.source, crate::capability::FindingSource::Version(_))
        });
        if before != result.pending.len() + 1 {
            return Err("version diagnostic inventory mismatch".into());
        }
        result.diagnostics.push(diagnostic);
    }
    if result.diagnostics.len() + result.pending.len() != assessment.findings().len() {
        return Err("capability diagnostic inventory mismatch".into());
    }
    Ok(result)
}

/// Add document-backed host constraints and proposal provenance. The supplied
/// profile must be the profile used for the assessment.
pub fn capability_diagnostics_with_context<'a>(
    assessment: &'a crate::capability::Assessment,
    document: &Value,
    profile: &crate::capability::HostProfile,
    frontend: &str,
) -> Result<CapabilityDiagnostics<'a>, String> {
    use crate::capability::FindingSource;
    let mut result = capability_diagnostics(assessment, &profile.host, frontend)?;
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let expected = crate::capability::host_constraint_errors(
        document,
        None,
        profile.hook_timeout,
        &profile.tools,
    )?;
    let mut pending = Vec::new();
    for finding in result.pending {
        let FindingSource::Host(issue) = &finding.source else {
            pending.push(finding);
            continue;
        };
        if !matches!(issue.code, "PLG-7006" | "PLG-7007") {
            pending.push(finding);
            continue;
        }
        if !expected.contains(issue) {
            return Err("host constraint no longer matches document/profile".into());
        }
        let resource = resources
            .get(issue.resource_index)
            .ok_or("resource index out of range")?;
        let mut arguments = std::collections::BTreeMap::new();
        arguments.insert("host", profile.host.as_str());
        let limit = profile
            .hook_timeout
            .map(|value| format!("{}ms", value.as_millis()));
        let kind = resource["kind"].as_str().ok_or("resource kind missing")?;
        let schema = crate::schema::resource_schema(kind).ok_or("unsupported resource kind")?;
        let value = schema
            .value_at_path(&resource["spec"], &issue.path)
            .and_then(Value::as_str)
            .ok_or("host constraint value missing")?;
        if issue.code == "PLG-7006" {
            arguments.insert("value", value);
            arguments.insert("limit", limit.as_deref().ok_or("host hook timeout absent")?);
        } else {
            arguments.insert("tool", value);
            arguments.insert(
                "blueprint",
                resource["name"].as_str().ok_or("Blueprint name missing")?,
            );
        }
        result.diagnostics.push(
            Diagnostic::from_catalog(issue.code, frontend, &arguments)?
                .at_resource(resource, &issue.path),
        );
    }
    result.pending = pending;
    for proposal in &assessment.proposals {
        let resource = resources
            .get(proposal.resource_index)
            .ok_or("proposal resource missing")?;
        if resource["kind"] != "Policy" || resource["name"] != proposal.policy {
            return Err("proposal resource identity mismatch".into());
        }
        for diagnostic in &mut result.diagnostics {
            if diagnostic.code == "PLG-7008"
                && diagnostic
                    .resource
                    .as_ref()
                    .is_some_and(|r| r["name"] == proposal.policy)
                && diagnostic.key_path.as_deref() == Some(proposal.path.as_str())
            {
                let located =
                    Diagnostic::new("PLG-7008", Severity::Info, String::new(), frontend.into())
                        .at_resource(resource, &proposal.path);
                diagnostic.origin = located.origin;
            }
        }
    }
    Ok(result)
}

pub fn capability_diagnostics<'a>(
    assessment: &'a crate::capability::Assessment,
    host: &str,
    frontend: &str,
) -> Result<CapabilityDiagnostics<'a>, String> {
    use crate::capability::FindingSource;
    use std::collections::BTreeMap;
    if !matches!(host, "claude" | "codex") {
        return Err("unsupported host".into());
    }
    let mut result = CapabilityDiagnostics {
        diagnostics: Vec::new(),
        pending: Vec::new(),
    };
    for finding in assessment.findings() {
        let mut args = BTreeMap::<&str, String>::new();
        args.insert("host", host.into());
        match (&finding.source, finding.code) {
            (FindingSource::Level(level), "PLG-7001" | "PLG-7002" | "PLG-7003") => {
                args.insert("component", level.component.clone());
                args.insert("achievable", format!("{:?}", level.achievable));
                if let Some(required) = level.required {
                    args.insert("required", format!("{required:?}"));
                }
                if let Some(measured) = level.measured {
                    args.insert("measured", format!("{measured:?}"));
                }
                if finding.code == "PLG-7003" {
                    let measured = level.measured.ok_or("measured level missing")?;
                    let declared = level
                        .required
                        .filter(|required| *required != measured)
                        .unwrap_or(level.achievable);
                    if declared == measured {
                        return Err("level difference missing".into());
                    }
                    args.insert("declared", format!("{declared:?}"));
                }
            }
            (FindingSource::Control(control), "PLG-7010") => {
                args.insert("component", control.component.clone());
            }
            (FindingSource::Proposal(proposal), "PLG-7008") => {
                if host != "codex" {
                    return Err("Codex proposal supplied for another host".into());
                }
                args.insert("tool", proposal.tool.clone());
            }
            (FindingSource::Instruction(warning), "PLG-7009") => {
                if !warning.exceeds_threshold() {
                    return Err("instruction warning lacks threshold violation".into());
                }
                // Display conservatively to hundredths, rounding upward so a
                // real threshold excess is never displayed as exactly 75%.
                let hundredths =
                    (u128::from(warning.bytes) * 10_000).div_ceil(u128::from(warning.limit));
                args.insert(
                    "percent",
                    format!("{}.{:02}", hundredths / 100, hundredths % 100),
                );
            }
            _ => {
                result.pending.push(finding);
                continue;
            }
        }
        let arguments = args
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        let mut diagnostic = Diagnostic::from_catalog(finding.code, frontend, &arguments)?;
        if let FindingSource::Proposal(proposal) = finding.source {
            diagnostic.resource = Some(json!({"kind":"Policy","name":proposal.policy}));
            diagnostic.key_path = Some(proposal.path.clone());
        }
        result.diagnostics.push(diagnostic);
    }
    Ok(result)
}

#[test]
fn host_constraint_messages_resolve_values_origins_and_reject_stale_context() {
    use crate::capability::*;
    use plugness_types::Level;
    let document = json!({"resources":[
        {"kind":"Project","name":"main","spec":{"hooks":{"timeout":"2s"}},"origin":{"spec.hooks":{"source":"project.yaml","line":8}}},
        {"kind":"Blueprint","name":"worker","spec":{"tools":["Read"]},"origin":{"spec.tools":{"source":"worker.yaml","line":3}}}
    ]});
    let mut profile = HostProfile {
        host: "claude".into(),
        version_range: crate::version::Range::new(None, None).unwrap(),
        achievable: std::collections::BTreeMap::from([
            ("EGR".into(), Level::L1),
            ("FNC".into(), Level::L1),
            ("POL".into(), Level::L1),
        ]),
        hook_timeout: Some("1s".parse().unwrap()),
        tools: Default::default(),
        instruction_limit: 8192,
    };
    let assessment = assess(
        &document,
        "worker",
        Some(&profile),
        None,
        &Default::default(),
        "",
    )
    .unwrap();
    let result =
        capability_diagnostics_with_context(&assessment, &document, &profile, "yaml").unwrap();
    assert!(result.pending.is_empty());
    assert_eq!(result.diagnostics.len(), 2);
    assert_eq!(
        result.diagnostics[0].message,
        "hooks.timeout 2s is above the host hook timeout 1000ms"
    );
    assert_eq!(result.diagnostics[0].to_json()["line"], 8);
    assert_eq!(
        result.diagnostics[1].message,
        "tool \"Read\" of Blueprint \"worker\" is not available in host \"claude\""
    );
    assert_eq!(result.diagnostics[1].to_json()["file"], "worker.yaml");
    profile.tools.insert("Read".into());
    assert!(capability_diagnostics_with_context(&assessment, &document, &profile, "yaml").is_err());
    // MAN-X explicitly has no hook timeout. Do not invent a zero limit or
    // suppress unrelated host-tool checks; no probe has been supplied.
    profile.host = "codex".into();
    profile.hook_timeout = None;
    profile.tools.clear();
    let absent = assess(
        &document,
        "worker",
        Some(&profile),
        None,
        &Default::default(),
        "",
    )
    .unwrap();
    assert!(absent.controls.is_none());
    assert_eq!(absent.version, HostVersionCheck::Unknown);
    let rendered =
        capability_diagnostics_with_context(&absent, &document, &profile, "yaml").unwrap();
    assert!(rendered.pending.is_empty());
    assert_eq!(rendered.diagnostics.len(), 1);
    assert_eq!(rendered.diagnostics[0].code, "PLG-7007");
    assert_eq!(
        rendered.diagnostics[0].message,
        "tool \"Read\" of Blueprint \"worker\" is not available in host \"codex\""
    );
    assert!(capability_diagnostics_with_context(&assessment, &document, &profile, "yaml").is_err());
}

#[test]
fn aggregate_capability_rendering_includes_version_and_matches_counts() {
    use crate::capability::*;
    use plugness_types::Level;
    let document = json!({"resources":[
        {"kind":"Project","name":"main","spec":{"hooks":{"timeout":"2s"},"requires":{"fence":"L2","hosts":{"claude":{"max":"1.5.0"}}}}},
        {"kind":"Blueprint","name":"worker","spec":{"tools":["Read"]}}
    ]});
    let profile = HostProfile {
        host: "claude".into(),
        version_range: crate::version::Range::new(None, None).unwrap(),
        achievable: std::collections::BTreeMap::from([
            ("EGR".into(), Level::L1),
            ("FNC".into(), Level::L1),
            ("POL".into(), Level::L1),
        ]),
        hook_timeout: Some("1s".parse().unwrap()),
        tools: Default::default(),
        instruction_limit: 4,
    };
    let assessment = assess(
        &document,
        "worker",
        Some(&profile),
        Some("1.6.0"),
        &Default::default(),
        "four",
    )
    .unwrap();
    let result =
        assessment_diagnostics(&assessment, &document, &profile, Some("1.6.0"), "ir").unwrap();
    assert!(result.pending.is_empty());
    let counts = assessment.diagnostic_counts();
    assert_eq!(
        result
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count(),
        counts.errors
    );
    assert_eq!(
        result
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .count(),
        counts.warnings
    );
    assert_eq!(
        result
            .diagnostics
            .iter()
            .filter(|d| d.code == "PLG-7004")
            .count(),
        1
    );
    assert!(assessment_diagnostics(&assessment, &document, &profile, Some("1.4.0"), "ir").is_err());
    assert!(assessment_diagnostics(&assessment, &document, &profile, None, "ir").is_err());
}

#[test]
fn version_diagnostics_preserve_range_severity_and_project_origin() {
    let profile = crate::capability::HostProfile {
        host: "claude".into(),
        version_range: crate::version::Range::new(Some("1.0.0-alpha"), Some("2.0.0")).unwrap(),
        achievable: Default::default(),
        hook_timeout: Some("1s".parse().unwrap()),
        tools: Default::default(),
        instruction_limit: 8192,
    };
    let mut document = json!({"resources":[{"kind":"Project","name":"main","spec":{},"origin":{"spec.requires":{"source":"project.yaml","line":4}}}]});
    let warning = host_version_diagnostic(&document, &profile, Some("3.0.0"), "ir")
        .unwrap()
        .unwrap();
    assert_eq!(warning.severity, Severity::Warning);
    assert_eq!(
        warning.message,
        "host claude version 3.0.0 is outside >=1.0.0-alpha, <=2.0.0"
    );
    assert!(warning.resource.is_none());
    document["resources"][0]["spec"] = json!({"requires":{"hosts":{"claude":{"max":"1.5.0"}}}});
    let error = host_version_diagnostic(&document, &profile, Some("1.6.0+build"), "ir")
        .unwrap()
        .unwrap();
    assert_eq!(error.severity, Severity::Error);
    assert!(error.message.ends_with("outside <=1.5.0"));
    assert_eq!(error.to_json()["file"], "project.yaml");
    assert!(
        host_version_diagnostic(&document, &profile, None, "ir")
            .unwrap()
            .is_none()
    );
    assert!(
        host_version_diagnostic(&document, &profile, Some("1.5.0"), "ir")
            .unwrap()
            .is_none()
    );
}

#[test]
fn capability_rendering_keeps_pending_findings_and_actual_level_evidence() {
    use crate::capability::*;
    use plugness_types::Level;
    let assessment = Assessment {
        levels: vec![
            compare_levels("FNC", Some(Level::L2), Level::L1, Some(Level::L0)),
            compare_levels("POL", Some(Level::L1), Level::L2, Some(Level::L1)),
        ],
        version: HostVersionCheck::Unknown,
        errors: vec![HostIssue {
            code: "PLG-7007",
            resource_index: 0,
            path: "spec.tools[Read]".into(),
        }],
        proposals: vec![],
        instruction_warning: instruction_size_warning("four", 4).unwrap(),
        controls: Some(vec![check_control("EGR", &[]).unwrap()]),
    };
    let result = capability_diagnostics(&assessment, "claude", "ir").unwrap();
    assert_eq!(result.diagnostics.len(), 6);
    assert_eq!(result.pending.len(), 1);
    assert_eq!(result.pending[0].code, "PLG-7007");
    assert_eq!(
        result.diagnostics[0].message,
        "FNC requires L2 but host claude can achieve L1"
    );
    assert_eq!(
        result.diagnostics[3].message,
        "declared level L2 of POL differs from the measured level L1"
    );
    assert_eq!(
        result.diagnostics[5].hint.as_deref(),
        Some("see plugness doctor")
    );
    assert_eq!(
        assessment.findings().len(),
        result.diagnostics.len() + result.pending.len()
    );
}

#[test]
fn capability_proposals_and_instruction_percent_preserve_severity_and_boundaries() {
    use crate::capability::*;
    let mut assessment = Assessment {
        levels: vec![],
        version: HostVersionCheck::Unknown,
        errors: vec![],
        controls: None,
        proposals: vec![ConnectorProposal {
            code: "PLG-7008",
            policy: "p".into(),
            rule: "r".into(),
            tool: "shell".into(),
            matchers: vec!["argv"],
            resource_index: 0,
            path: "spec.rules[0].match".into(),
        }],
        instruction_warning: Some(InstructionSizeWarning {
            code: "PLG-7009",
            bytes: 750001,
            limit: 1000000,
        }),
    };
    let result = capability_diagnostics(&assessment, "codex", "ir").unwrap();
    assert!(result.pending.is_empty());
    assert_eq!(result.diagnostics[0].severity, Severity::Info);
    assert_eq!(result.diagnostics[0].to_json()["resource"]["name"], "p");
    assert_eq!(
        result.diagnostics[1].message,
        "instruction block uses 75.01 % of the limit"
    );
    assert_eq!(result.diagnostics[1].severity, Severity::Warning);
    assert!(capability_diagnostics(&assessment, "claude", "ir").is_err());
    assessment.proposals.clear();
    assessment.instruction_warning = Some(InstructionSizeWarning {
        code: "PLG-7009",
        bytes: u64::MAX,
        limit: 1,
    });
    assert!(
        capability_diagnostics(&assessment, "codex", "ir")
            .unwrap()
            .diagnostics[0]
            .message
            .contains("1844674407370955161500.00")
    );
    assessment.instruction_warning.as_mut().unwrap().limit = 0;
    assert!(capability_diagnostics(&assessment, "codex", "ir").is_err());
}

/// Render CHK-6013 with the rule identity and the precise nested matcher path.
/// Returns an error for stale/mismatched report paths instead of dropping them.
pub fn extractor_diagnostics(
    document: &Value,
    report: &crate::semantic::PartialReport,
    frontend: &str,
) -> Result<Vec<Diagnostic>, String> {
    extractor_issue_diagnostics(document, &report.warnings, frontend)
}

/// Render a freshly reassessed extractor inventory without rebuilding unrelated
/// semantic findings or mutating an earlier inspection's evidence.
pub fn extractor_issue_diagnostics(
    document: &Value,
    warnings: &[crate::semantic::Issue],
    frontend: &str,
) -> Result<Vec<Diagnostic>, String> {
    use crate::key_path::Segment::{Key, Selector};
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    warnings
        .iter()
        .filter(|issue| issue.code == "PLG-6013")
        .map(|issue| {
            let resource = resources
                .get(issue.resource_index)
                .ok_or("resource index out of range")?;
            let segments =
                crate::key_path::parse(&issue.path).map_err(|_| "invalid matcher path")?;
            let (rules, policy, offset) = match resource["kind"].as_str() {
                Some("Policy")
                    if segments.starts_with(&[Key("spec".into()), Key("rules".into())]) =>
                {
                    (
                        &resource["spec"]["rules"],
                        resource["name"].as_str().ok_or("policy name missing")?,
                        2,
                    )
                }
                Some("Project")
                    if segments.starts_with(&[
                        Key("spec".into()),
                        Key("limits".into()),
                        Key("deny_rules".into()),
                    ]) =>
                {
                    (&resource["spec"]["limits"]["deny_rules"], "limits", 3)
                }
                _ => return Err("unsupported rule path".into()),
            };
            let Some(Selector(index)) = segments.get(offset) else {
                return Err("rule index missing".into());
            };
            let index = index.parse::<usize>().map_err(|_| "invalid rule index")?;
            let rule = rules
                .as_array()
                .and_then(|rules| rules.get(index))
                .ok_or("rule index out of range")?;
            if segments.get(offset + 1) != Some(&Key("match".into())) {
                return Err("matcher outside rule condition".into());
            }
            // Traverse only the condition's nested objects and ordered lists.
            let mut value = &rule["match"];
            for segment in &segments[offset + 2..] {
                value = match segment {
                    Key(key) => value.get(key),
                    Selector(index) => index
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| value.as_array()?.get(i)),
                }
                .ok_or("matcher path does not resolve")?;
            }
            let Some(Key(matcher)) = segments.last() else {
                return Err("matcher kind missing".into());
            };
            if !["argv", "path", "url"].contains(&matcher.as_str()) {
                return Err("unsupported matcher kind".into());
            }
            let args = std::collections::BTreeMap::from([
                ("policy", policy),
                ("rule", rule["id"].as_str().ok_or("rule id missing")?),
                ("tool", rule["tool"].as_str().ok_or("rule tool missing")?),
                ("matcher", matcher.as_str()),
            ]);
            Ok(Diagnostic::from_catalog("PLG-6013", frontend, &args)?
                .at_resource(resource, &issue.path))
        })
        .collect()
}

#[test]
fn extractor_diagnostics_identify_nested_and_protected_rules() {
    let document = json!({"resources":[
        {"kind":"Policy","name":"read-policy","spec":{"rules":[{"id":"read","tool":"Read","match":{"not":{"argv":["x"]}}}]},
         "origin":{"spec.rules[0].match":{"source":"policy.yaml","line":12}}},
        {"kind":"Project","name":"main","spec":{"limits":{"deny_rules":[{"id":"protect","tool":"Read","match":{"url":{"host":{"equals":"example.com"}}}}]}},
         "origin":{"spec.limits":{"source":"project.yaml","line":4}}}
    ]});
    let mut report = crate::semantic::partial_report_with_extractors(
        &document,
        &std::collections::BTreeSet::new(),
        &crate::semantic::ToolClasses::default(),
        &crate::semantic::Extractors::default(),
    );
    let diagnostics = extractor_diagnostics(&document, &report, "yaml").unwrap();
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(
        diagnostics[0].message,
        "rule \"read-policy/read\" uses argv on tool \"Read\", which has no argv input; the condition never matches"
    );
    assert_eq!(diagnostics[0].to_json()["line"], 12);
    assert!(diagnostics[1].message.contains("limits/protect"));
    assert_eq!(diagnostics[1].to_json()["file"], "project.yaml");
    assert!(
        diagnostics
            .iter()
            .all(|d| d.severity == Severity::Warning && d.hint.is_some())
    );
    report.warnings.push(crate::semantic::Issue {
        code: "PLG-6013",
        resource_index: 0,
        path: "spec.rules[99].match.argv".into(),
    });
    assert!(extractor_diagnostics(&document, &report, "yaml").is_err());
}

/// Render the three semantic families which currently carry full detail.
/// This is not a replacement for the report's other issues and warnings.
pub fn detailed_semantics(
    document: &Value,
    report: &crate::semantic::PartialReport,
    frontend: &str,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let Some(resources) = document["resources"].as_array() else {
        return diagnostics;
    };
    for finding in &report.secret_findings {
        if let Some(resource) = resources.get(finding.resource_index) {
            let mut diagnostic = Diagnostic::new(
                "PLG-6005",
                Severity::Error,
                format!(
                    "value at {} looks like a plaintext secret ({}); the value is not shown",
                    finding.path, finding.reason
                ),
                frontend.into(),
            )
            .at_resource(resource, &finding.path);
            diagnostic.hint =
                Some("store the value in the secret store and write secret://<name>".into());
            diagnostics.push(diagnostic);
        }
    }
    for cycle in &report.link_cycles {
        if let Some(resource) = resources.get(cycle.resource_index) {
            let mut diagnostic = Diagnostic::new(
                "PLG-6006",
                Severity::Error,
                format!("link cycle: {}", cycle.chain.join(" -> ")),
                frontend.into(),
            )
            .at_resource(resource, "spec.links.allow");
            diagnostic.hint = Some("remove one link of the cycle".into());
            diagnostics.push(diagnostic);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for rule in &report.shadowed_rules {
        if !seen.insert((
            &rule.earlier,
            &rule.shadowed,
            rule.resource_index,
            &rule.path,
        )) {
            continue;
        }
        if let Some(resource) = resources.get(rule.resource_index) {
            let mut diagnostic = Diagnostic::new(
                "PLG-6003",
                Severity::Warning,
                format!(
                    "rule \"{}\" is shadowed by \"{}\" and is never evaluated",
                    rule.shadowed, rule.earlier
                ),
                frontend.into(),
            )
            .at_resource(resource, &rule.path);
            diagnostic.hint = Some(format!(
                "move rule \"{}\" before \"{}\" or remove it",
                rule.shadowed.rsplit('/').next().unwrap_or(&rule.shadowed),
                rule.earlier.rsplit('/').next().unwrap_or(&rule.earlier)
            ));
            diagnostics.push(diagnostic);
        }
    }
    diagnostics
}

#[test]
fn secret_diagnostics_render_location_and_remediation_without_value() {
    let secret = format!("sk-{}", "a".repeat(24));
    let document = json!({"resources":[{"kind":"Blueprint","name":"worker","spec":{"instructions":secret},"origin":{"spec":{"source":"input.yaml","line":4,"column":2}}}]});
    let report =
        crate::semantic::partial_report(&document, &Default::default(), &Default::default());
    let diagnostics = detailed_semantics(&document, &report, "yaml");
    assert_eq!(diagnostics.len(), 1);
    let text = diagnostics[0].to_text();
    assert!(text.starts_with("input.yaml:4:2  error  PLG-6005\n"));
    assert!(text.contains("hint: store the value"));
    assert!(text.ends_with("more: plugness explain PLG-6005"));
    assert!(!text.contains(&secret));
    assert!(!diagnostics[0].to_json().to_string().contains(&secret));
}

#[test]
fn provenance_uses_nearest_segment_ancestor_and_omits_absent_members() {
    let resource = json!({"kind":"Blueprint","name":"worker","origin":{
        "spec":{"source":"project.yaml","line":1},
        "spec.fence":{"source":"local.yaml","line":8},
        "spec.fences":{"source":"wrong.yaml","line":9}
    }});
    let diagnostic = Diagnostic::new(
        "PLG-6001",
        Severity::Error,
        "fence conflict".into(),
        "yaml".into(),
    )
    .at_resource(&resource, "spec.fence.fs");
    let value = diagnostic.to_json();
    assert_eq!(value["file"], "local.yaml");
    assert_eq!(value["line"], 8);
    assert_eq!(value["resource"]["name"], "worker");
    assert_eq!(value["keyPath"], "spec.fence.fs");
    assert!(value.get("hint").is_none());
    assert!(value["column"].is_null());
}
