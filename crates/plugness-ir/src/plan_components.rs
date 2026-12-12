//! CHK-7012 component projection from assessed levels and control evidence.
//! Missing probe evidence is an explicit gap, never an `ok` component.
use crate::{
    capability::{self, Assessment, ControlCheck, ControlStatus},
    plan::{Component, Status},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub struct Pending {
    pub component: String,
    pub reason: &'static str,
}
#[derive(Debug)]
pub struct Report {
    pub components: Vec<Component>,
    pub pending: Vec<Pending>,
}

fn validate_control(control: &ControlCheck) -> Result<(), String> {
    let mut names = BTreeSet::new();
    if control
        .passing_mechanisms
        .iter()
        .any(|name| name.trim().is_empty() || !names.insert(name))
    {
        return Err("invalid passing mechanism inventory".into());
    }
    let valid = match control.status {
        ControlStatus::Passing => !names.is_empty() && control.error.is_none(),
        ControlStatus::Unmeasured => names.is_empty() && control.error.is_none(),
        ControlStatus::Failing => names.is_empty() && control.error == Some("PLG-7010"),
    };
    if !valid {
        return Err("control status contradicts evidence".into());
    }
    Ok(())
}

/// This projection does not aggregate across Blueprints or certify complete
/// plan evidence. Callers must retain every pending entry before presentation.
pub fn project(assessment: &Assessment) -> Result<Report, String> {
    let mut levels = BTreeMap::new();
    for level in &assessment.levels {
        if level.component.trim().is_empty()
            || levels.insert(level.component.as_str(), level).is_some()
        {
            return Err("missing or duplicate component level".into());
        }
        if capability::compare_levels(
            &level.component,
            level.required,
            level.achievable,
            level.measured,
        ) != *level
        {
            return Err("level findings contradict measurements".into());
        }
    }
    let mut controls = BTreeMap::new();
    for control in assessment.controls.iter().flatten() {
        if !levels.contains_key(control.component.as_str())
            || controls
                .insert(control.component.as_str(), control)
                .is_some()
        {
            return Err("unknown or duplicate control component".into());
        }
        validate_control(control)?;
    }
    let mut report = Report {
        components: Vec::new(),
        pending: Vec::new(),
    };
    for (name, level) in levels {
        let control = controls.get(name).copied();
        let shortfall = !level.errors.is_empty();
        let unknown = control.is_none_or(|control| control.status == ControlStatus::Unmeasured);
        if unknown {
            report.pending.push(Pending {
                component: name.into(),
                reason: if control.is_none() {
                    "component mechanism evidence missing"
                } else {
                    "component enforcement mechanism unmeasured"
                },
            });
        }
        if unknown && !shortfall {
            continue;
        }
        let mut names = control.map_or_else(Vec::new, |control| control.passing_mechanisms.clone());
        names.sort();
        let failed = control.is_some_and(|control| control.status == ControlStatus::Failing);
        let status = if shortfall {
            Status::BelowRequired
        } else if failed {
            Status::NoMechanism
        } else {
            Status::Ok
        };
        let note = if unknown {
            Some("Required level is not met; mechanism evidence remains unresolved".into())
        } else if failed {
            Some("No passing enforcement mechanism; instruction-only mechanisms do not enforce controls".into())
        } else if level.measured.is_none() {
            Some("Host enforcement level has not been measured".into())
        } else {
            None
        };
        report.components.push(Component {
            component: name.into(),
            required: level.required,
            achievable: level.achievable,
            measured: level.measured,
            mechanism: names.join(", "),
            status,
            note,
        });
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{HostVersionCheck, MechanismEvidence, ProbeResult};
    use plugness_types::Level;

    fn assessment() -> Assessment {
        Assessment {
            levels: vec![capability::compare_levels(
                "POL",
                Some(Level::L1),
                Level::L2,
                None,
            )],
            version: HostVersionCheck::Unknown,
            errors: vec![],
            proposals: vec![],
            instruction_warning: None,
            controls: None,
        }
    }
    fn control(component: &str, probe: ProbeResult, instruction_only: bool) -> ControlCheck {
        capability::check_control(
            component,
            &[MechanismEvidence {
                name: "hook:fixture".into(),
                instruction_only,
                probe,
            }],
        )
        .unwrap()
    }
    #[test]
    fn missing_and_unmeasured_controls_do_not_become_ok() {
        let mut input = assessment();
        let output = project(&input).unwrap();
        assert!(output.components.is_empty());
        assert_eq!(output.pending[0].component, "POL");
        input.controls = Some(vec![control("POL", ProbeResult::Unknown, false)]);
        let output = project(&input).unwrap();
        assert!(output.components.is_empty());
        assert_eq!(
            output.pending[0].reason,
            "component enforcement mechanism unmeasured"
        );
        input.controls = Some(vec![control("POL", ProbeResult::Passed, false)]);
        let output = project(&input).unwrap();
        assert!(output.pending.is_empty());
        assert!(output.components[0].status == Status::Ok);
        assert!(output.components[0].measured.is_none());
        assert!(
            output.components[0]
                .note
                .as_ref()
                .unwrap()
                .contains("not been measured")
        );
        for (probe, instructions) in [(ProbeResult::Failed, false), (ProbeResult::Passed, true)] {
            input.controls = Some(vec![control("POL", probe, instructions)]);
            let output = project(&input).unwrap();
            assert!(output.components[0].status == Status::NoMechanism);
            assert!(output.components[0].mechanism.is_empty());
            assert!(output.pending.is_empty());
        }
    }
    #[test]
    fn shortfalls_remain_visible_with_unknown_mechanisms_and_sort_by_component() {
        let mut input = assessment();
        input.levels.push(capability::compare_levels(
            "EGR",
            Some(Level::L3),
            Level::L2,
            Some(Level::L1),
        ));
        let output = project(&input).unwrap();
        assert_eq!(output.components.len(), 1);
        assert_eq!(output.components[0].component, "EGR");
        assert!(output.components[0].status == Status::BelowRequired);
        assert!(output.components[0].mechanism.is_empty());
        assert_eq!(
            output
                .pending
                .iter()
                .map(|gap| gap.component.as_str())
                .collect::<Vec<_>>(),
            vec!["EGR", "POL"]
        );
        let mut passing = control("POL", ProbeResult::Passed, false);
        passing.passing_mechanisms = vec!["z".into(), "a".into()];
        input.controls = Some(vec![passing, control("EGR", ProbeResult::Passed, false)]);
        let output = project(&input).unwrap();
        assert!(output.pending.is_empty());
        assert_eq!(
            output
                .components
                .iter()
                .map(|row| row.component.as_str())
                .collect::<Vec<_>>(),
            vec!["EGR", "POL"]
        );
        assert_eq!(output.components[1].mechanism, "a, z");
        assert!(output.components[0].status == Status::BelowRequired);
    }
    #[test]
    fn contradictory_or_duplicate_assessment_evidence_is_rejected() {
        let mut input = assessment();
        input.levels[0].errors.push("PLG-7001");
        assert!(project(&input).is_err());
        let mut input = assessment();
        input.controls = Some(vec![control("FNC", ProbeResult::Passed, false)]);
        assert!(project(&input).is_err());
        let mut input = assessment();
        input.controls = Some(vec![
            control("POL", ProbeResult::Passed, false),
            control("POL", ProbeResult::Passed, false),
        ]);
        assert!(project(&input).is_err());
        let mut input = assessment();
        let mut invalid = control("POL", ProbeResult::Passed, false);
        invalid.passing_mechanisms.clear();
        input.controls = Some(vec![invalid]);
        assert!(project(&input).is_err());
    }
}
