//! DR-CLS-01 / PLG-7011 checks against declared host model/effort vocabularies.
//! These declarations are not measurements or proof that a host will launch.
use crate::{
    diagnostic::Diagnostic,
    key_path::{self, Segment},
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Independent vocabularies, not an invented model-to-effort compatibility map.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    pub models: BTreeSet<String>,
    pub efforts: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub class: String,
    pub model: String,
    pub effort: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub class: String,
    pub path: String,
    pub reason: &'static str,
}

#[derive(Debug)]
pub struct Report {
    pub errors: Vec<Finding>,
    pub pending: Vec<Pending>,
    inventory: Option<Inventory>,
    selection: Option<String>,
}

fn project(document: &Value) -> Result<&Value, &'static str> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let mut projects = resources.iter().filter(|item| item["kind"] == "Project");
    let project = projects.next().ok_or("Project missing")?;
    if projects.next().is_some() {
        return Err("multiple Projects");
    }
    Ok(project)
}

fn path(class: &str, field: Option<&str>) -> Result<String, &'static str> {
    let mut segments = vec![
        Segment::Key("spec".into()),
        Segment::Key("classes".into()),
        Segment::Key(class.into()),
    ];
    if let Some(field) = field {
        segments.push(Segment::Key(field.into()));
    }
    key_path::render(&segments).map_err(|_| "invalid Class path")
}

/// Check Classes reached by the selected Blueprint, or by all Blueprints when
/// no selection is given (Annex B 7.4). `effort` is optional: RS-PROJECT-10 delegates omission to
/// the host default, so omission is neither an unsupported value nor pending.
/// A missing inventory is unknown; an explicitly empty inventory supports none.
pub fn assess(
    document: &Value,
    inventory: Option<&Inventory>,
    selection: Option<&str>,
) -> Result<Report, &'static str> {
    if inventory.is_some_and(|inventory| {
        inventory
            .models
            .iter()
            .any(|v| v.is_empty() || v.chars().count() > 128)
            || inventory
                .efforts
                .iter()
                .any(|v| v.is_empty() || v.chars().count() > 32)
    }) {
        return Err("invalid host Class inventory");
    }
    let project = project(document)?;
    let classes = project["spec"]["classes"]
        .as_object()
        .filter(|items| !items.is_empty())
        .ok_or("Class declarations missing")?;
    let mut selected_classes = BTreeSet::new();
    let mut selected_names = BTreeSet::new();
    for blueprint in document["resources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["kind"] == "Blueprint")
    {
        let name = blueprint["name"].as_str().ok_or("Blueprint name missing")?;
        if selection.is_some_and(|selection| selection != name) {
            continue;
        }
        if !selected_names.insert(name) {
            return Err("duplicate selected Blueprint");
        }
        let class = match blueprint["spec"].get("class") {
            None => "standard", // RS-BLUEPRINT default; normalized input normally carries it.
            Some(value) => value.as_str().ok_or("Blueprint Class invalid")?,
        };
        if !classes.contains_key(class) {
            return Err("referenced Class missing");
        }
        selected_classes.insert(class);
    }
    if selected_names.is_empty() {
        return Err("Blueprint missing");
    }
    let mut report = Report {
        errors: vec![],
        pending: vec![],
        inventory: inventory.cloned(),
        selection: selection.map(str::to_owned),
    };
    for (class, definition) in classes {
        if !selected_classes.contains(class.as_str()) {
            continue;
        }
        class
            .parse::<plugness_types::Name>()
            .map_err(|_| "invalid Class name")?;
        let model = definition["model"]
            .as_str()
            .filter(|value| !value.is_empty() && value.chars().count() <= 128)
            .ok_or("Class model missing or invalid")?;
        let effort = match definition.get("effort") {
            None => None,
            Some(value) => Some(
                value
                    .as_str()
                    .filter(|value| !value.is_empty() && value.chars().count() <= 32)
                    .ok_or("Class effort invalid")?,
            ),
        };
        let Some(inventory) = inventory else {
            report.pending.push(Pending {
                class: class.clone(),
                path: path(class, None)?,
                reason: "host Class inventory unavailable",
            });
            continue;
        };
        for (field, unsupported) in [
            ("model", !inventory.models.contains(model)),
            (
                "effort",
                effort.is_some_and(|effort| !inventory.efforts.contains(effort)),
            ),
        ] {
            if unsupported {
                report.errors.push(Finding {
                    class: class.clone(),
                    model: model.into(),
                    effort: effort.map(str::to_owned),
                    path: path(class, Some(field))?,
                });
            }
        }
    }
    Ok(report)
}

/// Render catalog text only after confirming findings against the same declared
/// inventory and current document. Stale/mutated evidence cannot yield a code.
pub fn diagnostics(
    document: &Value,
    report: &Report,
    frontend: &str,
) -> Result<Vec<Diagnostic>, String> {
    let actual = assess(
        document,
        report.inventory.as_ref(),
        report.selection.as_deref(),
    )
    .map_err(str::to_owned)?;
    if actual.errors != report.errors || actual.pending != report.pending {
        return Err("Class support evidence differs from current document".into());
    }
    let project = project(document).map_err(str::to_owned)?;
    report
        .errors
        .iter()
        .map(|finding| {
            let mut diagnostic = Diagnostic::from_catalog("PLG-7011", frontend, &BTreeMap::new())?
                .at_resource(project, &finding.path);
            let (field, value) = if finding.path.ends_with(".effort") {
                ("effort", finding.effort.as_deref().unwrap())
            } else {
                ("model", finding.model.as_str())
            };
            let safe = |value: &str| {
                let flagged = if crate::secret_scan::high_entropy(value) {
                    vec![value]
                } else {
                    vec![]
                };
                serde_json::to_string(&crate::secret_scan::redact(value, &flagged)).unwrap()
            };
            diagnostic.hint = Some(format!(
                "Class {} uses unsupported {field} {}. {}",
                safe(&finding.class),
                safe(value),
                diagnostic.hint.as_deref().unwrap_or_default()
            ));
            Ok(diagnostic)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn document() -> Value {
        json!({"resources":[{"kind":"Project","name":"demo","spec":{"classes":{
            "standard":{"model":"exact-Model","max_turns":20},
            "heavy":{"model":"other","effort":"high","max_turns":30}}},
            "origin":{"spec.classes":{"layer":"project","source":"config.yaml","line":8}}},
            {"kind":"Blueprint","name":"worker","spec":{"class":"standard"}},
            {"kind":"Blueprint","name":"reviewer","spec":{"class":"heavy"}}]})
    }
    fn inventory() -> Inventory {
        Inventory {
            models: ["exact-Model", "other"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            efforts: BTreeSet::from(["high".into()]),
        }
    }

    #[test]
    fn exact_declared_names_and_omitted_host_default_are_supported() {
        let doc = document();
        let before = doc.clone();
        let report = assess(&doc, Some(&inventory()), None).unwrap();
        assert!(report.errors.is_empty());
        assert!(report.pending.is_empty());
        assert_eq!(doc, before);
        let mut host = inventory();
        host.models.remove("exact-Model");
        host.models.insert("exact-model".into());
        host.efforts.clear();
        let report = assess(&doc, Some(&host), None).unwrap();
        assert_eq!(
            report
                .errors
                .iter()
                .map(|e| e.path.as_str())
                .collect::<Vec<_>>(),
            ["spec.classes.heavy.effort", "spec.classes.standard.model"]
        );
        assert_eq!(report.errors[1].model, "exact-Model");
        assert!(report.errors[1].effort.is_none());
    }

    #[test]
    fn unknown_inventory_differs_from_empty_and_diagnostics_keep_class_origins() {
        let doc = document();
        let unknown = assess(&doc, None, None).unwrap();
        assert!(unknown.errors.is_empty());
        assert_eq!(unknown.pending.len(), 2);
        let mut empty = assess(&doc, Some(&Inventory::default()), None).unwrap();
        assert_eq!(empty.errors.len(), 3);
        assert!(empty.pending.is_empty());
        let rendered = diagnostics(&doc, &empty, "core").unwrap();
        assert_eq!(rendered.len(), 3);
        for value in rendered.iter().map(Diagnostic::to_json) {
            assert_eq!(value["code"], "PLG-7011");
            assert_eq!(value["file"], "config.yaml");
            assert_eq!(value["line"], 8);
            assert_eq!(value["resource"]["kind"], "Project");
        }
        empty.errors.pop();
        assert!(diagnostics(&doc, &empty, "core").is_err());
    }

    #[test]
    fn invalid_values_and_stale_evidence_never_become_support() {
        let doc = document();
        let report = assess(&doc, Some(&Inventory::default()), None).unwrap();
        let mut altered = doc.clone();
        altered["resources"][0]["spec"]["classes"]["standard"]["model"] = json!("changed");
        assert!(diagnostics(&altered, &report, "core").is_err());
        for invalid in [Value::Null, json!(""), json!(false)] {
            altered["resources"][0]["spec"]["classes"]["standard"]["effort"] = invalid;
            assert!(assess(&altered, Some(&inventory()), None).is_err());
        }
        assert!(assess(&json!({"resources":[]}), None, None).is_err());
        let mut invalid_inventory = inventory();
        invalid_inventory.models.insert(String::new());
        assert!(assess(&doc, Some(&invalid_inventory), None).is_err());
    }

    #[test]
    fn selected_scope_ignores_unused_classes_and_redacts_unsupported_secrets() {
        let mut doc = document();
        doc["resources"][0]["spec"]["classes"]["unused"] =
            json!({"model":"unavailable","effort":"ultra","max_turns":10});
        let mut host = inventory();
        host.efforts.clear();
        let selected = assess(&doc, Some(&host), Some("worker")).unwrap();
        assert!(selected.errors.is_empty());
        assert!(selected.pending.is_empty());
        assert_eq!(assess(&doc, Some(&host), None).unwrap().errors.len(), 1);
        assert!(assess(&doc, Some(&host), Some("missing")).is_err());
        let secret = format!("sk-{}", "a".repeat(24));
        doc["resources"][0]["spec"]["classes"]["heavy"]["model"] = json!(secret);
        doc["resources"][0]["spec"]["classes"]["heavy"]["effort"] = json!("ultra");
        let report = assess(&doc, Some(&host), Some("reviewer")).unwrap();
        let diagnostics = diagnostics(&doc, &report, "core").unwrap();
        let rendered: String = diagnostics
            .iter()
            .map(|item| item.to_json().to_string())
            .collect();
        assert!(!rendered.contains(&secret));
        assert!(rendered.contains("heavy"));
        assert!(rendered.contains("ultra"));
        assert!(rendered.contains("redacted"));
    }
}
