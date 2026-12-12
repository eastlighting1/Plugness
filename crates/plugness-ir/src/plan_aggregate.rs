//! Conservative all-Blueprint component rows for CHK-7012 presentation.
//! Scoped diagnostics remain with the caller; this projection never replaces
//! them or certifies that a complete host plan has been assembled.
use crate::{
    capability::{Assessment, ControlStatus},
    plan::{Component, Status},
    plan_components,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub struct Pending {
    pub blueprint: String,
    pub component: String,
    pub reason: &'static str,
}

#[derive(Debug)]
pub struct Report {
    pub components: Vec<Component>,
    pub pending: Vec<Pending>,
}

/// Session admission is narrower than plan/doctor certification (CHK-7010):
/// a Blueprint must prove each enforcement control it requires. L0 requests no
/// enforcement, so its unknown control remains unknown in `aggregate`, without
/// preventing admission. This never promotes an observation or certifies L0.
/// Every selected scope must still contain the complete component inventory.
pub fn session_admissible(assessments: &[(&str, &Assessment)]) -> Result<bool, String> {
    // Validate identities, duplicate/contradictory evidence and nonempty scopes.
    let _report = aggregate(assessments)?;
    let inventory = assessments.iter().flat_map(|(_, a)|a.levels.iter().map(|l|l.component.as_str())).collect::<BTreeSet<_>>();
    for (_, assessment) in assessments {
        if assessment.levels.len()!=inventory.len() { return Ok(false); }
        for level in &assessment.levels {
            if !level.errors.is_empty() { return Ok(false); }
            if level.required.is_some_and(|required|required>plugness_types::Level::L0) {
                if level.measured.is_none_or(|measured|measured<level.required.unwrap()) {return Ok(false);}
                let control=assessment.controls.as_ref().and_then(|controls|controls.iter().find(|control|control.component==level.component));
                if control.is_none_or(|control|control.status!=ControlStatus::Passing) {return Ok(false);}
            }
        }
    }
    Ok(true)
}

/// Required is the maximum across selected Blueprints; achievable is the
/// minimum. Measured is present only when every selected scope supplies it.
/// Mechanism names carry their Blueprint scope, so disjoint mechanisms are
/// never presented as a single mechanism proven to cover every Blueprint.
/// Missing evidence stays pending even when a known shortfall is displayable.
pub fn aggregate(assessments: &[(&str, &Assessment)]) -> Result<Report, String> {
    if assessments.is_empty() {
        return Err("Blueprint assessment selection is empty".into());
    }
    let mut ordered = BTreeMap::new();
    let mut components = BTreeSet::new();
    let mut pending = Vec::new();
    for &(blueprint, assessment) in assessments {
        if blueprint.parse::<plugness_types::Name>().is_err()
            || ordered.insert(blueprint, assessment).is_some()
        {
            return Err("invalid or duplicate Blueprint assessment".into());
        }
        let projected = plan_components::project(assessment)?;
        if assessment.levels.is_empty() {
            return Err("Blueprint component inventory is empty".into());
        }
        components.extend(
            assessment
                .levels
                .iter()
                .map(|level| level.component.as_str()),
        );
        pending.extend(projected.pending.into_iter().map(|item| Pending {
            blueprint: blueprint.into(),
            component: item.component,
            reason: item.reason,
        }));
    }
    let mut rows = Vec::new();
    for component in components {
        let mut levels = Vec::new();
        let mut missing = false;
        let mut unknown = false;
        let mut failing = false;
        let mut mechanisms = Vec::new();
        for (&blueprint, assessment) in &ordered {
            let Some(level) = assessment
                .levels
                .iter()
                .find(|level| level.component == component)
            else {
                pending.push(Pending {
                    blueprint: blueprint.into(),
                    component: component.into(),
                    reason: "component level evidence missing",
                });
                missing = true;
                continue;
            };
            levels.push(level);
            let control = assessment.controls.as_ref().and_then(|controls| {
                controls
                    .iter()
                    .find(|control| control.component == component)
            });
            match control.map(|control| &control.status) {
                Some(ControlStatus::Passing) => {
                    let mut names = control.unwrap().passing_mechanisms.clone();
                    names.sort();
                    mechanisms.push(format!("{blueprint}: {}", names.join(", ")));
                }
                Some(ControlStatus::Failing) => failing = true,
                _ => unknown = true,
            }
        }
        // The union contains each component at least once.
        let required = levels.iter().filter_map(|level| level.required).max();
        let achievable = levels.iter().map(|level| level.achievable).min().unwrap();
        let measured = if !missing && levels.iter().all(|level| level.measured.is_some()) {
            levels.iter().filter_map(|level| level.measured).min()
        } else {
            None
        };
        let shortfall = levels.iter().any(|level| !level.errors.is_empty())
            || required.is_some_and(|required| {
                achievable < required || measured.is_some_and(|measured| measured < required)
            });
        if (missing || unknown) && !shortfall && !failing {
            continue;
        }
        let status = if shortfall {
            Status::BelowRequired
        } else if failing {
            Status::NoMechanism
        } else {
            Status::Ok
        };
        let mut notes = Vec::new();
        if assessments.len() > 1 {
            notes.push("Across selected Blueprints: maximum required, minimum achievable; mechanisms are scoped");
        }
        if missing || unknown {
            notes.push("Some Blueprint evidence remains unresolved");
        }
        if failing {
            notes.push("At least one Blueprint has no passing enforcement mechanism");
        }
        if measured.is_none() {
            notes.push("No complete measured level is available across selected Blueprints");
        }
        rows.push(Component {
            component: component.into(),
            required,
            achievable,
            measured,
            mechanism: mechanisms.join("; "),
            status,
            note: (!notes.is_empty()).then(|| notes.join(". ")),
        });
    }
    pending.sort_by(|left, right| {
        (&left.blueprint, &left.component, left.reason).cmp(&(
            &right.blueprint,
            &right.component,
            right.reason,
        ))
    });
    Ok(Report {
        components: rows,
        pending,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{self, ControlCheck, HostVersionCheck};
    use plugness_types::Level;
    use serde_json::{Value, json};

    fn assessment(
        required: Level,
        achievable: Level,
        measured: Option<Level>,
        status: ControlStatus,
    ) -> Assessment {
        let passing = status == ControlStatus::Passing;
        let failed = status == ControlStatus::Failing;
        Assessment {
            levels: vec![capability::compare_levels(
                "POL",
                Some(required),
                achievable,
                measured,
            )],
            version: HostVersionCheck::Unknown,
            errors: vec![],
            proposals: vec![],
            instruction_warning: None,
            controls: Some(vec![ControlCheck {
                component: "POL".into(),
                status,
                passing_mechanisms: if passing { vec!["hook".into()] } else { vec![] },
                error: failed.then_some("PLG-7010"),
            }]),
        }
    }
    fn view(report: &Report) -> Value {
        json!({"components":report.components.iter().map(|row|json!({
            "component":row.component,"required":format!("{:?}",row.required),
            "achievable":format!("{:?}",row.achievable),"measured":format!("{:?}",row.measured),
            "mechanism":row.mechanism,"status":format!("{:?}",row.status),"note":row.note})).collect::<Vec<_>>(),
            "pending":report.pending.iter().map(|item|json!([item.blueprint,item.component,item.reason])).collect::<Vec<_>>()})
    }
    #[test]
    fn admission_does_not_certify_unrequested_enforcement() {
        let zero=assessment(Level::L0,Level::L2,Some(Level::L0),ControlStatus::Unmeasured);
        assert!(session_admissible(&[("alpha",&zero)]).unwrap());
        let report=aggregate(&[("alpha",&zero)]).unwrap();
        assert!(report.components.is_empty());
        assert_eq!(report.pending.len(),1);
        for status in [ControlStatus::Unmeasured,ControlStatus::Failing] {
            let positive=assessment(Level::L1,Level::L2,Some(Level::L1),status);
            assert!(!session_admissible(&[("alpha",&zero),("beta",&positive)]).unwrap());
        }
        let measured=assessment(Level::L1,Level::L2,Some(Level::L1),ControlStatus::Passing);
        assert!(session_admissible(&[("alpha",&zero),("beta",&measured)]).unwrap());
        let missing_measurement=assessment(Level::L1,Level::L2,None,ControlStatus::Passing);
        assert!(!session_admissible(&[("alpha",&missing_measurement)]).unwrap());
        let shortfall=assessment(Level::L2,Level::L1,Some(Level::L1),ControlStatus::Passing);
        assert!(!session_admissible(&[("alpha",&shortfall)]).unwrap());
        let mut missing_scope=assessment(Level::L0,Level::L2,Some(Level::L0),ControlStatus::Unmeasured);
        missing_scope.levels[0].component="FNC".into();
        missing_scope.controls.as_mut().unwrap()[0].component="FNC".into();
        assert!(!session_admissible(&[("alpha",&zero),("beta",&missing_scope)]).unwrap());
        assert!(session_admissible(&[]).is_err());
        assert!(session_admissible(&[("alpha",&zero),("alpha",&zero)]).is_err());
        let mut contradictory=assessment(Level::L0,Level::L2,Some(Level::L0),ControlStatus::Unmeasured);
        contradictory.levels[0].errors.push("PLG-7001");
        assert!(session_admissible(&[("alpha",&contradictory)]).is_err());
    }
    #[test]
    fn aggregates_bounds_and_preserves_scoped_mechanisms_in_stable_order() {
        let alpha = assessment(
            Level::L2,
            Level::L3,
            Some(Level::L3),
            ControlStatus::Passing,
        );
        let beta = assessment(
            Level::L1,
            Level::L2,
            Some(Level::L2),
            ControlStatus::Passing,
        );
        let report = aggregate(&[("beta", &beta), ("alpha", &alpha)]).unwrap();
        assert_eq!(
            view(&report),
            view(&aggregate(&[("alpha", &alpha), ("beta", &beta)]).unwrap())
        );
        let row = &report.components[0];
        assert_eq!(row.required, Some(Level::L2));
        assert_eq!(row.achievable, Level::L2);
        assert_eq!(row.measured, Some(Level::L2));
        assert_eq!(row.status, Status::Ok);
        assert_eq!(row.mechanism, "alpha: hook; beta: hook");
        assert!(report.pending.is_empty());
    }
    #[test]
    fn unknown_and_failed_scopes_cannot_be_hidden_by_a_passing_scope() {
        let passing = assessment(
            Level::L1,
            Level::L2,
            Some(Level::L2),
            ControlStatus::Passing,
        );
        let mut other = assessment(Level::L1, Level::L2, None, ControlStatus::Unmeasured);
        let report = aggregate(&[("alpha", &passing), ("beta", &other)]).unwrap();
        assert!(report.components.is_empty());
        assert_eq!(report.pending[0].blueprint, "beta");
        other.controls.as_mut().unwrap()[0].status = ControlStatus::Failing;
        other.controls.as_mut().unwrap()[0].error = Some("PLG-7010");
        let report = aggregate(&[("alpha", &passing), ("beta", &other)]).unwrap();
        assert_eq!(report.components[0].status, Status::NoMechanism);
        assert!(report.components[0].measured.is_none());
        assert!(report.pending.is_empty());
    }
    #[test]
    fn missing_components_and_known_shortfalls_remain_visible() {
        let alpha = assessment(Level::L3, Level::L1, None, ControlStatus::Unmeasured);
        let mut beta = assessment(
            Level::L1,
            Level::L2,
            Some(Level::L2),
            ControlStatus::Passing,
        );
        beta.levels[0].component = "FNC".into();
        beta.controls.as_mut().unwrap()[0].component = "FNC".into();
        let report = aggregate(&[("alpha", &alpha), ("beta", &beta)]).unwrap();
        assert_eq!(report.components.len(), 1);
        assert_eq!(report.components[0].component, "POL");
        assert_eq!(report.components[0].status, Status::BelowRequired);
        assert_eq!(report.pending.len(), 3);
        assert!(
            report
                .pending
                .iter()
                .any(|item| item.blueprint == "beta" && item.component == "POL")
        );
        assert!(aggregate(&[]).is_err());
        assert!(aggregate(&[("alpha", &alpha), ("alpha", &alpha)]).is_err());
    }

    #[test]
    fn partial_measurements_do_not_erase_a_known_measured_shortfall() {
        let alpha = assessment(Level::L1, Level::L3, None, ControlStatus::Passing);
        let mut beta = assessment(
            Level::L3,
            Level::L3,
            Some(Level::L1),
            ControlStatus::Passing,
        );
        let report = aggregate(&[("alpha", &alpha), ("beta", &beta)]).unwrap();
        assert!(report.components[0].measured.is_none());
        assert_eq!(report.components[0].status, Status::BelowRequired);
        // Recomputed projection rejects a caller that clears an actual error.
        beta.levels[0].errors.clear();
        assert!(aggregate(&[("alpha", &alpha), ("beta", &beta)]).is_err());
    }
}
