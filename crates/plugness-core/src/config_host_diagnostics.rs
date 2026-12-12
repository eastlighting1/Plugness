//! Scoped stage-7 diagnostics. Shared host/Project findings remain associated
//! with every affected Blueprint; this adapter never deduplicates them away.
use crate::config_host;
use plugness_ir::{
    capability::{self, HostProfile},
    diagnostic::{self, Diagnostic},
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub struct Scoped {
    /// Resource identity, not a preformatted display string. Display consumers
    /// must apply the same secret redaction as Diagnostic serialization.
    pub blueprint: String,
    pub diagnostics: Vec<Diagnostic>,
    /// One entry per unrendered finding, including repeated codes.
    pub pending_codes: Vec<&'static str>,
}
#[derive(Debug)]
pub struct Report {
    pub scopes: Vec<Scoped>,
}

/// Validate reconstructible assessment evidence and render all known families.
/// Measured levels are carried by the supplied assessment, not newly measured.
/// Original instruction bytes and probe records are unavailable to this API;
/// their retained findings are not represented as independently reverified.
pub fn collect(
    report: &config_host::Report,
    document: &Value,
    profile: &HostProfile,
    measured_version: Option<&str>,
    frontend: &str,
) -> Result<Report, String> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    if report.assessments.is_empty() {
        return Err("host assessment selection is empty".into());
    }
    let mut seen = BTreeSet::new();
    let mut scopes = Vec::with_capacity(report.assessments.len());
    for entry in &report.assessments {
        if !seen.insert(&entry.blueprint) {
            return Err("duplicate host assessment Blueprint".into());
        }
        if resources
            .iter()
            .filter(|resource| {
                resource["kind"] == "Blueprint" && resource["name"] == entry.blueprint
            })
            .count()
            != 1
        {
            return Err("host assessment Blueprint identity mismatch".into());
        }
        let assessment = &entry.assessment;
        let mut measured = BTreeMap::new();
        let mut components = BTreeSet::new();
        for level in &assessment.levels {
            if !components.insert(&level.component) {
                return Err("duplicate assessed component".into());
            }
            if let Some(value) = level.measured {
                measured.insert(level.component.clone(), value);
            }
        }
        let checked = capability::assess(
            document,
            &entry.blueprint,
            Some(profile),
            measured_version,
            &measured,
            "",
        )?;
        if checked.levels != assessment.levels
            || checked.version != assessment.version
            || checked.errors != assessment.errors
            || checked.proposals != assessment.proposals
        {
            return Err("host assessment no longer matches document/profile".into());
        }
        if assessment
            .instruction_warning
            .as_ref()
            .is_some_and(|warning| warning.limit != profile.instruction_limit)
        {
            return Err("instruction warning no longer matches host limit".into());
        }
        let converted = diagnostic::assessment_diagnostics(
            assessment,
            document,
            profile,
            measured_version,
            frontend,
        )?;
        scopes.push(Scoped {
            blueprint: entry.blueprint.clone(),
            diagnostics: converted.diagnostics,
            pending_codes: converted
                .pending
                .into_iter()
                .map(|finding| finding.code)
                .collect(),
        });
    }
    scopes.sort_by(|a, b| a.blueprint.cmp(&b.blueprint));
    Ok(Report { scopes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::diagnostic::Severity;
    use plugness_types::Level;
    use serde_json::json;

    fn document() -> Value {
        json!({"resources":[
            {"kind":"Project","name":"demo","spec":{"hooks":{"timeout":"2s"}},"origin":{"spec.hooks.timeout":{"source":"config.yaml","line":4}}},
            {"kind":"Blueprint","name":"zulu","spec":{"tools":["UnknownZ"],"requires":{"fence":"L2"}},"origin":{"spec.tools":{"source":"roles.yaml","line":8}}},
            {"kind":"Blueprint","name":"alpha","spec":{"tools":["UnknownA"],"requires":{"policy":"L3"}},"origin":{"spec.tools":{"source":"roles.yaml","line":3}}}
        ]})
    }
    fn profile() -> HostProfile {
        HostProfile {
            host: "claude".into(),
            version_range: plugness_ir::version::Range::new(Some("1.0.0"), Some("2.0.0")).unwrap(),
            achievable: ["EGR", "FNC", "POL"]
                .into_iter()
                .map(|component| (component.into(), Level::L1))
                .collect(),
            hook_timeout: Some("1s".parse().unwrap()),
            tools: BTreeSet::new(),
            instruction_limit: 100,
        }
    }
    fn assessment(document: &Value, profile: &HostProfile) -> config_host::Report {
        config_host::assess(
            document,
            &config_host::Request {
                selection: None,
                profile: Some(profile),
                measured_version: Some("2.0.1"),
                measured_levels: &BTreeMap::new(),
                instruction_blocks: &BTreeMap::from([
                    ("alpha".into(), "x".repeat(90)),
                    ("zulu".into(), "short".into()),
                ]),
                mechanisms: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn every_blueprint_retains_all_findings_and_resource_provenance() {
        let document = document();
        let profile = profile();
        let original = assessment(&document, &profile);
        let rendered = collect(&original, &document, &profile, Some("2.0.1"), "ir").unwrap();
        assert_eq!(
            rendered
                .scopes
                .iter()
                .map(|scope| scope.blueprint.as_str())
                .collect::<Vec<_>>(),
            ["alpha", "zulu"]
        );
        for (scope, source) in rendered.scopes.iter().zip(&original.assessments) {
            assert!(scope.pending_codes.is_empty());
            assert_eq!(scope.diagnostics.len(), source.assessment.findings().len());
            for code in ["PLG-7001", "PLG-7004", "PLG-7006", "PLG-7007"] {
                assert_eq!(
                    scope
                        .diagnostics
                        .iter()
                        .filter(|item| item.code == code)
                        .count(),
                    1
                );
            }
            let tool = scope
                .diagnostics
                .iter()
                .find(|item| item.code == "PLG-7007")
                .unwrap();
            assert_eq!(tool.resource.as_ref().unwrap()["name"], scope.blueprint);
            assert_eq!(tool.origin.as_ref().unwrap()["source"], "roles.yaml");
            let timeout = scope
                .diagnostics
                .iter()
                .find(|item| item.code == "PLG-7006")
                .unwrap();
            assert_eq!(timeout.origin.as_ref().unwrap()["line"], 4);
        }
        assert_eq!(
            rendered
                .scopes
                .iter()
                .flat_map(|scope| &scope.diagnostics)
                .filter(|item| item.severity == Severity::Error)
                .count(),
            original.counts().errors
        );
        assert_eq!(
            rendered.scopes[0]
                .diagnostics
                .iter()
                .filter(|item| item.code == "PLG-7009")
                .count(),
            1
        );
        assert!(
            !rendered.scopes[1]
                .diagnostics
                .iter()
                .any(|item| item.code == "PLG-7009")
        );
    }

    #[test]
    fn stale_selection_version_and_profile_fail_without_inventing_messages() {
        let document = document();
        let mut profile = profile();
        let mut original = assessment(&document, &profile);
        assert!(collect(&original, &document, &profile, Some("1.0.0"), "ir").is_err());
        profile.achievable.insert("POL".into(), Level::L3);
        assert!(collect(&original, &document, &profile, Some("2.0.1"), "ir").is_err());
        profile.achievable.insert("POL".into(), Level::L1);
        original.assessments[0].blueprint = "missing".into();
        assert!(collect(&original, &document, &profile, Some("2.0.1"), "ir").is_err());

        let mut original = assessment(&document, &profile);
        // An unsupported finding survives explicitly rather than disappearing.
        original.assessments[0]
            .assessment
            .instruction_warning
            .as_mut()
            .unwrap()
            .code = "PLG-7999";
        let rendered = collect(&original, &document, &profile, Some("2.0.1"), "ir").unwrap();
        assert_eq!(rendered.scopes[0].pending_codes, ["PLG-7999"]);
        assert_eq!(
            rendered.scopes[0].diagnostics.len() + rendered.scopes[0].pending_codes.len(),
            original.assessments[0].assessment.findings().len()
        );
    }
}
