//! CHK-7012 presentation of a caller-supplied complete plan assessment.
//! This pure formatter is not a validation/activation authority. Callers must
//! include all pending checks; incomplete inspections cannot produce a plan.
use crate::diagnostic::{Diagnostic, Severity};
use plugness_types::{Level, Sha256};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub struct Host {
    pub name: String,
    pub version: Option<String>,
    pub version_range: String,
    pub manifest_version: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    BelowRequired,
    NoMechanism,
}
impl Status {
    fn text(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::BelowRequired => "below_required",
            Self::NoMechanism => "no_mechanism",
        }
    }
}
#[derive(Debug)]
pub struct Component {
    pub component: String,
    pub required: Option<Level>,
    pub achievable: Level,
    pub measured: Option<Level>,
    pub mechanism: String,
    pub status: Status,
    pub note: Option<String>,
}
#[derive(Clone, Copy)]
pub enum Action {
    Create,
    Update,
    Unchanged,
}
impl Action {
    fn text(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Unchanged => "unchanged",
        }
    }
}
#[derive(Clone, Copy)]
pub enum Managed {
    File,
    Block,
    Entries,
}
impl Managed {
    fn text(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Block => "block",
            Self::Entries => "entries",
        }
    }
}
pub struct File {
    pub path: String,
    pub action: Action,
    pub managed: Managed,
    pub summary: String,
    pub sha256: Sha256,
}
pub struct Suggestion {
    pub kind: String,
    pub rules: Vec<String>,
    pub tools: Vec<String>,
    pub text: String,
}
pub struct Input {
    pub snapshot_id: String,
    pub ir_version: String,
    pub resolver_version: String,
    pub host: Host,
    pub blueprint: Option<String>,
    pub components: Vec<Component>,
    pub files: Vec<File>,
    pub plugness_tools: Vec<String>,
    pub suggestions: Vec<Suggestion>,
    /// Includes info proposals as well as every error and warning.
    pub diagnostics: Vec<Diagnostic>,
    /// Unavailable evidence or unimplemented checks. Any entry blocks render.
    pub pending: Vec<String>,
    pub flagged_values: Vec<String>,
}
pub struct Rendered {
    json: Value,
    text: String,
}
impl Rendered {
    pub fn to_json(&self) -> &Value {
        &self.json
    }
    pub fn to_text(&self) -> &str {
        &self.text
    }
}
fn level(value: Level) -> &'static str {
    match value {
        Level::L0 => "L0",
        Level::L1 => "L1",
        Level::L2 => "L2",
        Level::L3 => "L3",
    }
}
fn nonempty(value: &str) -> bool {
    !value.trim().is_empty()
}
fn redact(value: &mut Value, flagged: &[&str]) {
    match value {
        Value::String(text) => *text = crate::secret_scan::redact(text, flagged),
        Value::Array(values) => {
            for value in values {
                redact(value, flagged);
            }
        }
        Value::Object(values) => {
            for value in values.values_mut() {
                redact(value, flagged);
            }
        }
        _ => (),
    }
}

pub fn render(mut input: Input) -> Result<Rendered, &'static str> {
    if !input.pending.is_empty() {
        return Err("plan assessment is incomplete");
    }
    input
        .snapshot_id
        .strip_prefix("sha256:")
        .ok_or("invalid snapshot ID")?
        .parse::<Sha256>()
        .map_err(|_| "invalid snapshot ID")?;
    if input.ir_version != plugness_types::IR_VERSION {
        return Err("unsupported IR version");
    }
    input
        .resolver_version
        .parse::<crate::version::Version>()
        .map_err(|_| "invalid resolver version")?;
    if !["claude", "codex"].contains(&input.host.name.as_str())
        || !nonempty(&input.host.version_range)
        || !nonempty(&input.host.manifest_version)
        || input
            .host
            .version
            .as_ref()
            .is_some_and(|value| !nonempty(value))
    {
        return Err("host evidence missing or invalid");
    }
    if input
        .blueprint
        .as_ref()
        .is_some_and(|value| value.parse::<plugness_types::Name>().is_err())
    {
        return Err("invalid Blueprint selection");
    }
    let mut names = BTreeSet::new();
    for component in &input.components {
        if !nonempty(&component.component) || !names.insert(&component.component) {
            return Err("missing or duplicate component");
        }
        if component.status == Status::Ok
            && (!nonempty(&component.mechanism)
                || component.required.is_some_and(|required| {
                    component.achievable < required
                        || component
                            .measured
                            .is_some_and(|measured| measured < required)
                }))
        {
            return Err("component status contradicts evidence");
        }
    }
    let mut paths = BTreeSet::new();
    if input
        .files
        .iter()
        .any(|file| !nonempty(&file.path) || !paths.insert(&file.path) || !nonempty(&file.summary))
    {
        return Err("missing or duplicate file evidence");
    }
    if input.plugness_tools.iter().any(|tool| !nonempty(tool))
        || input
            .suggestions
            .iter()
            .any(|item| !nonempty(&item.kind) || !nonempty(&item.text))
    {
        return Err("missing tool or suggestion evidence");
    }
    let errors = input
        .diagnostics
        .iter()
        .filter(|item| item.severity == Severity::Error)
        .count();
    let warnings = input
        .diagnostics
        .iter()
        .filter(|item| item.severity == Severity::Warning)
        .count();
    if errors == 0
        && input
            .components
            .iter()
            .any(|component| component.status != Status::Ok)
    {
        return Err("failed component lacks error diagnostic");
    }
    input
        .components
        .sort_by(|a, b| a.component.cmp(&b.component));
    input.files.sort_by(|a, b| a.path.cmp(&b.path));
    input.plugness_tools.sort();
    input.plugness_tools.dedup();
    input
        .suggestions
        .sort_by(|a, b| (&a.kind, &a.text).cmp(&(&b.kind, &b.text)));
    let flagged: Vec<_> = input.flagged_values.iter().map(String::as_str).collect();
    for diagnostic in &mut input.diagnostics {
        diagnostic.redact_values(&flagged);
    }
    let mut host = json!({"name":input.host.name,"version_range":input.host.version_range,"manifest_version":input.host.manifest_version});
    if let Some(version) = input.host.version {
        host["version"] = json!(version);
    }
    let components: Vec<_> = input.components.iter().map(|component| {
        let mut value = json!({"component":component.component,"achievable":level(component.achievable),"mechanism":component.mechanism,"status":component.status.text()});
        if let Some(required) = component.required { value["required"] = json!(level(required)); }
        if let Some(measured) = component.measured { value["measured"] = json!(level(measured)); }
        if let Some(note) = &component.note { value["note"] = json!(note); }
        value
    }).collect();
    let files: Vec<_> = input.files.iter().map(|file| json!({"path":file.path,"action":file.action.text(),"managed":file.managed.text(),"summary":file.summary,"sha256":file.sha256.as_str()})).collect();
    let suggestions: Vec<_> = input
        .suggestions
        .iter()
        .map(
            |item| json!({"kind":item.kind,"rules":item.rules,"tools":item.tools,"text":item.text}),
        )
        .collect();
    let mut value = json!({"snapshot_id":input.snapshot_id,"ir_version":input.ir_version,"resolver_version":input.resolver_version,"host":host,"components":components,"files":files,"plugness_tools":input.plugness_tools,"suggestions":suggestions,
        "proposals":input.diagnostics.iter().filter(|item| item.severity == Severity::Info).map(Diagnostic::to_json).collect::<Vec<_>>(),
        "diagnostics":input.diagnostics.iter().filter(|item| item.severity != Severity::Info).map(Diagnostic::to_json).collect::<Vec<_>>(),
        "result":{"status":if errors == 0 {"ok"} else {"error"},"errors":errors,"warnings":warnings}});
    if let Some(blueprint) = input.blueprint {
        value["blueprint"] = json!(blueprint);
    }
    redact(&mut value, &flagged);
    let mut text = String::from("Component / Required / Achievable / Mode\n");
    for item in value["components"].as_array().unwrap() {
        text.push_str(&format!(
            "{} / {} / {} / {} ({})\n",
            item["component"].as_str().unwrap(),
            item["required"].as_str().unwrap_or("-"),
            item["achievable"].as_str().unwrap(),
            item["mechanism"].as_str().unwrap(),
            item["status"].as_str().unwrap()
        ));
    }
    text.push_str("Files to write:\n");
    for item in value["files"].as_array().unwrap() {
        text.push_str(&format!(
            "{} {} [{}]: {}\n",
            item["action"].as_str().unwrap(),
            item["path"].as_str().unwrap(),
            item["managed"].as_str().unwrap(),
            item["summary"].as_str().unwrap()
        ));
    }
    for item in &input.diagnostics {
        text.push_str(&item.to_text());
        text.push('\n');
    }
    text.push_str(&format!(
        "Result: {} ({errors} errors, {warnings} warnings)",
        if errors == 0 { "ok" } else { "error" }
    ));
    Ok(Rendered { json: value, text })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn component(code: &str) -> Component {
        Component {
            component: code.into(),
            required: Some(Level::L1),
            achievable: Level::L2,
            measured: None,
            mechanism: "hook:PreToolUse".into(),
            status: Status::Ok,
            note: None,
        }
    }
    fn input() -> Input {
        Input {
            snapshot_id: format!("sha256:{}", "a".repeat(64)),
            ir_version: plugness_types::IR_VERSION.into(),
            resolver_version: "0.1.0".into(),
            host: Host {
                name: "codex".into(),
                version: None,
                version_range: ">=1.0.0".into(),
                manifest_version: "1".into(),
            },
            blueprint: None,
            components: vec![component("FNC"), component("APO")],
            files: vec![
                File {
                    path: "z/config".into(),
                    action: Action::Update,
                    managed: Managed::Entries,
                    summary: "managed settings".into(),
                    sha256: "b".repeat(64).parse().unwrap(),
                },
                File {
                    path: "a/brief".into(),
                    action: Action::Create,
                    managed: Managed::Block,
                    summary: "instruction block".into(),
                    sha256: "c".repeat(64).parse().unwrap(),
                },
            ],
            plugness_tools: vec!["plugness_read".into(), "plugness_apply".into()],
            suggestions: vec![Suggestion {
                kind: "shell_to_connector".into(),
                rules: vec!["p/r".into()],
                tools: vec!["db.read".into()],
                text: "Use the declared Connector".into(),
            }],
            diagnostics: vec![
                Diagnostic::new(
                    "PLG-7009",
                    Severity::Warning,
                    "Large instruction block".into(),
                    "ir".into(),
                ),
                Diagnostic::new(
                    "PLG-7008",
                    Severity::Info,
                    "Use a Connector".into(),
                    "ir".into(),
                ),
            ],
            pending: vec![],
            flagged_values: vec![],
        }
    }
    #[test]
    fn format_has_prescribed_shape_order_and_counts() {
        let rendered = render(input()).unwrap();
        let value = rendered.to_json();
        assert_eq!(value.as_object().unwrap().len(), 11);
        assert!(value.get("blueprint").is_none());
        assert!(value["host"].get("version").is_none());
        assert_eq!(value["components"][0]["component"], "APO");
        assert_eq!(value["files"][0]["path"], "a/brief");
        assert_eq!(
            value["plugness_tools"],
            json!(["plugness_apply", "plugness_read"])
        );
        assert_eq!(
            value["result"],
            json!({"status":"ok","errors":0,"warnings":1})
        );
        assert_eq!(value["diagnostics"].as_array().unwrap().len(), 1);
        assert_eq!(value["proposals"][0]["code"], "PLG-7008");
        assert!(
            rendered
                .to_text()
                .starts_with("Component / Required / Achievable / Mode\nAPO")
        );
        assert!(rendered.to_text().contains("create a/brief [block]"));
        assert!(
            rendered
                .to_text()
                .ends_with("Result: ok (0 errors, 1 warnings)")
        );
        let mut failed = input();
        failed.blueprint = Some("worker".into());
        failed.host.version = Some("1.0.0".into());
        failed.components[0].status = Status::BelowRequired;
        failed.components[0].achievable = Level::L0;
        failed.diagnostics.push(Diagnostic::new(
            "PLG-7001",
            Severity::Error,
            "Required level exceeds achievable".into(),
            "ir".into(),
        ));
        let rendered = render(failed).unwrap();
        assert_eq!(rendered.to_json()["blueprint"], "worker");
        assert_eq!(
            rendered.to_json()["result"],
            json!({"status":"error","errors":1,"warnings":1})
        );
    }
    #[test]
    fn incomplete_and_contradictory_evidence_cannot_render_success() {
        let mut missing = input();
        missing.pending.push("CHK-6013".into());
        assert!(matches!(
            render(missing),
            Err("plan assessment is incomplete")
        ));
        let mut missing = input();
        missing.host.manifest_version.clear();
        assert!(render(missing).is_err());
        let mut bad = input();
        bad.components[0].achievable = Level::L0;
        assert!(matches!(
            render(bad),
            Err("component status contradicts evidence")
        ));
        let mut bad = input();
        bad.components[0].status = Status::NoMechanism;
        assert!(matches!(
            render(bad),
            Err("failed component lacks error diagnostic")
        ));
        let mut duplicate = input();
        duplicate.files[1].path = duplicate.files[0].path.clone();
        assert!(render(duplicate).is_err());
        let mut missing = input();
        missing.snapshot_id = "sha256:unknown".into();
        assert!(render(missing).is_err());
    }
    #[test]
    fn both_formats_redact_contextual_and_known_secrets_in_all_text() {
        let mut source = input();
        let secret = format!("sk-{}", "x".repeat(24));
        let flagged = "contextually-sensitive-value";
        source.components[0].note = Some(secret.clone());
        source.components[0].mechanism = flagged.into();
        source.files[0].path = format!("config/{secret}");
        source.files[0].summary = flagged.into();
        source.suggestions[0].text = secret.clone();
        source.suggestions[0].rules.push(flagged.into());
        source.diagnostics[0].message = format!("{secret} {flagged}");
        source.diagnostics[0].origin = Some(json!({"source":flagged,"line":1}));
        source.flagged_values.push(flagged.into());
        let rendered = render(source).unwrap();
        for output in [
            rendered.to_json().to_string(),
            rendered.to_text().to_owned(),
        ] {
            assert!(!output.contains(&secret));
            assert!(!output.contains(flagged));
            assert!(output.contains("[redacted]"));
        }
    }
}
