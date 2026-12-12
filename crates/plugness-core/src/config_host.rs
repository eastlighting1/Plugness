//! Side-effect-free stage-7 assessment for one Blueprint or all Blueprints.
//! Caller evidence is never replaced by assumed measurements or host defaults.
use plugness_ir::capability::{self, Assessment, DiagnosticCounts, HostProfile, MechanismEvidence};
use plugness_types::Level;
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Request<'a> {
    /// None selects every Blueprint, in name order.
    pub selection: Option<&'a str>,
    pub profile: Option<&'a HostProfile>,
    pub measured_version: Option<&'a str>,
    pub measured_levels: &'a BTreeMap<String, Level>,
    /// Rendered instruction blocks for the selected Blueprints. An absent
    /// entry is unknown, not an empty block.
    pub instruction_blocks: &'a BTreeMap<String, String>,
    pub mechanisms: Option<&'a BTreeMap<String, Vec<MechanismEvidence>>>,
}

#[derive(Debug)]
pub struct BlueprintAssessment {
    pub blueprint: String,
    pub assessment: Assessment,
}

#[derive(Debug)]
pub struct Report {
    pub assessments: Vec<BlueprintAssessment>,
}

impl Report {
    /// Counts findings per Blueprint. A shared Project or host issue may
    /// affect several Blueprints; these entries retain that scope.
    pub fn counts(&self) -> DiagnosticCounts {
        let mut counts = DiagnosticCounts {
            errors: 0,
            warnings: 0,
            proposals: 0,
        };
        for entry in &self.assessments {
            let next = entry.assessment.diagnostic_counts();
            counts.errors += next.errors;
            counts.warnings += next.warnings;
            counts.proposals += next.proposals;
        }
        counts
    }
}

/// Requires schema-valid normalized input. A successful call means the stage
/// was evaluated, not that its findings passed or that activation is allowed.
/// Every selected Blueprint is assessed even when an earlier one has errors.
pub fn assess(document: &Value, request: &Request<'_>) -> Result<Report, &'static str> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let mut selected = BTreeMap::new();
    for resource in resources
        .iter()
        .filter(|resource| resource["kind"] == "Blueprint")
    {
        let name = resource["name"].as_str().ok_or("Blueprint name missing")?;
        if request.selection.is_some_and(|selection| selection != name) {
            continue;
        }
        if selected.insert(name, ()).is_some() {
            return Err("duplicate Blueprint identity");
        }
    }
    if selected.is_empty() {
        return Err("Blueprint missing");
    }
    // Validate all needed evidence before starting the batch. Empty blocks
    // are accepted only when explicitly supplied by the rendering caller.
    for name in selected.keys() {
        if !request.instruction_blocks.contains_key(*name) {
            return Err("Blueprint instruction block missing");
        }
    }
    let mut assessments = Vec::with_capacity(selected.len());
    for name in selected.keys() {
        let mut assessment = capability::assess(
            document,
            name,
            request.profile,
            request.measured_version,
            request.measured_levels,
            &request.instruction_blocks[*name],
        )?;
        if let Some(mechanisms) = request.mechanisms {
            assessment.assess_controls(mechanisms)?;
        }
        assessments.push(BlueprintAssessment {
            blueprint: (*name).into(),
            assessment,
        });
    }
    Ok(Report { assessments })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn document() -> Value {
        json!({"resources":[
            {"kind":"Project","name":"demo","spec":{"hooks":{"timeout":"1s"}}},
            {"kind":"Blueprint","name":"zulu","spec":{"tools":["UnknownZ"],"requires":{"fence":"L2"}}},
            {"kind":"Blueprint","name":"alpha","spec":{"tools":["UnknownA"],"requires":{"policy":"L3"}}}
        ]})
    }
    fn profile() -> HostProfile {
        HostProfile {
            host: "claude".into(),
            version_range: plugness_ir::version::Range::new(None, None).unwrap(),
            achievable: ["EGR", "FNC", "POL"]
                .into_iter()
                .map(|key| (key.into(), Level::L1))
                .collect(),
            hook_timeout: Some("2s".parse().unwrap()),
            tools: Default::default(),
            instruction_limit: 100,
        }
    }
    #[test]
    fn all_selection_collects_each_failure_in_name_order() {
        let profile = profile();
        let levels = BTreeMap::new();
        let blocks = BTreeMap::from([("alpha".into(), "".into()), ("zulu".into(), "x".repeat(90))]);
        let request = Request {
            selection: None,
            profile: Some(&profile),
            measured_version: None,
            measured_levels: &levels,
            instruction_blocks: &blocks,
            mechanisms: None,
        };
        let report = assess(&document(), &request).unwrap();
        assert_eq!(
            report
                .assessments
                .iter()
                .map(|entry| entry.blueprint.as_str())
                .collect::<Vec<_>>(),
            vec!["alpha", "zulu"]
        );
        assert_eq!(report.counts().errors, 4); // level shortfall and unknown tool for each
        assert!(
            report
                .assessments
                .iter()
                .all(|entry| entry.assessment.controls.is_none())
        );
        assert!(
            report.assessments[0]
                .assessment
                .instruction_warning
                .is_none()
        );
        assert!(
            report.assessments[1]
                .assessment
                .instruction_warning
                .is_some()
        );
        let selected = assess(
            &document(),
            &Request {
                selection: Some("zulu"),
                ..request
            },
        )
        .unwrap();
        assert_eq!(selected.assessments.len(), 1);
        assert_eq!(selected.counts().errors, 2);
    }
    #[test]
    fn absent_evidence_and_missing_selection_are_explicit() {
        let profile = profile();
        let levels = BTreeMap::new();
        let blocks = BTreeMap::new();
        let make = |blocks| Request {
            selection: None,
            profile: Some(&profile),
            measured_version: None,
            measured_levels: &levels,
            instruction_blocks: blocks,
            mechanisms: None,
        };
        assert_eq!(
            assess(&document(), &make(&blocks)).unwrap_err(),
            "Blueprint instruction block missing"
        );
        let blocks = BTreeMap::from([
            ("alpha".into(), String::new()),
            ("zulu".into(), String::new()),
        ]);
        assert_eq!(
            assess(
                &document(),
                &Request {
                    selection: Some("missing"),
                    ..make(&blocks)
                }
            )
            .unwrap_err(),
            "Blueprint missing"
        );
        assert_eq!(
            assess(
                &document(),
                &Request {
                    profile: None,
                    ..make(&blocks)
                }
            )
            .unwrap_err(),
            "PLG-7005"
        );
        assert_eq!(
            assess(&json!({"resources":[]}), &make(&blocks)).unwrap_err(),
            "Blueprint missing"
        );
    }
    #[test]
    fn explicit_mechanisms_are_assessed_for_every_blueprint() {
        let profile = profile();
        let levels = BTreeMap::new();
        let blocks = BTreeMap::from([
            ("alpha".into(), String::new()),
            ("zulu".into(), String::new()),
        ]);
        let mechanisms = ["EGR", "FNC", "POL"]
            .into_iter()
            .map(|code| {
                (
                    code.into(),
                    vec![MechanismEvidence {
                        name: "instruction".into(),
                        instruction_only: true,
                        probe: capability::ProbeResult::Passed,
                    }],
                )
            })
            .collect();
        let report = assess(
            &document(),
            &Request {
                selection: None,
                profile: Some(&profile),
                measured_version: None,
                measured_levels: &levels,
                instruction_blocks: &blocks,
                mechanisms: Some(&mechanisms),
            },
        )
        .unwrap();
        assert_eq!(report.counts().errors, 10);
        for entry in report.assessments {
            let controls = entry.assessment.controls.unwrap();
            assert_eq!(controls.len(), 3);
            assert!(
                controls
                    .iter()
                    .all(|control| control.error == Some("PLG-7010"))
            );
        }
    }
}
