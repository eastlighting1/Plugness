//! Bind measured evidence to declared manifest identities before assessment.
//! This validates provenance relationships, not whether a probe really ran.
use crate::host_manifest::ProfileFields;
use plugness_ir::capability::MechanismEvidence;
use plugness_types::Level;
use std::collections::{BTreeMap, BTreeSet};

/// A supplied mechanism inventory must cover every assessed component and
/// exactly its declared mechanism names. Missing measurements may be explicitly
/// Unknown inside that inventory. None retains unresolved evidence; it never
/// synthesizes passing probes or classifications from mechanism names.
pub fn validate(
    profile: &ProfileFields,
    measured_levels: &BTreeMap<String, Level>,
    mechanisms: Option<&BTreeMap<String, Vec<MechanismEvidence>>>,
) -> Result<(), &'static str> {
    if measured_levels
        .keys()
        .any(|key| !profile.achievable.contains_key(key))
    {
        return Err("measured component absent from manifest");
    }
    let Some(mechanisms) = mechanisms else {
        return Ok(());
    };
    let declared = profile
        .mechanisms
        .as_ref()
        .ok_or("manifest mechanism inventory unknown")?;
    // capability::assess evaluates all achievable components, including those
    // beyond the three components that have configurable required levels.
    if mechanisms
        .keys()
        .any(|key| !profile.achievable.contains_key(key))
    {
        return Err("measured mechanism component absent from manifest");
    }
    for component in profile.achievable.keys() {
        let names = declared
            .get(component)
            .ok_or("manifest component mechanism inventory missing")?;
        let observed = mechanisms
            .get(component)
            .ok_or("measured component mechanism inventory missing")?;
        let mut expected = BTreeSet::new();
        for name in names {
            if name.is_empty() || !expected.insert(name.as_str()) {
                return Err("invalid manifest mechanism identity");
            }
        }
        let mut actual = BTreeSet::new();
        for observation in observed {
            if observation.name.is_empty() || !actual.insert(observation.name.as_str()) {
                return Err("invalid measured mechanism identity");
            }
        }
        if actual != expected {
            return Err("measured mechanism inventory differs from manifest");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::capability::ProbeResult;
    use serde_json::json;

    fn profile() -> ProfileFields {
        ProfileFields::from_value(&json!({"host":"claude","manifest_version":"fixture-v1",
            "version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1","ISH":"L1"},
            "hook_timeout":"5s","tools":[],"instruction_limit":100,
            "mechanisms":{"EGR":["proxy"],"FNC":["sandbox"],"POL":["hook"],"ISH":[]}})).unwrap()
    }
    fn observations() -> BTreeMap<String, Vec<MechanismEvidence>> {
        [
            (
                "EGR",
                vec![MechanismEvidence {
                    name: "proxy".into(),
                    instruction_only: false,
                    probe: ProbeResult::Unknown,
                }],
            ),
            (
                "FNC",
                vec![MechanismEvidence {
                    name: "sandbox".into(),
                    instruction_only: false,
                    probe: ProbeResult::Failed,
                }],
            ),
            (
                "POL",
                vec![MechanismEvidence {
                    name: "hook".into(),
                    instruction_only: true,
                    probe: ProbeResult::Passed,
                }],
            ),
            ("ISH", vec![]),
        ]
        .into_iter()
        .map(|(key, value)| (key.into(), value))
        .collect()
    }
    #[test]
    fn valid_binding_preserves_unknown_failed_and_instruction_only_observations() {
        let profile = profile();
        let observed = observations();
        let levels = BTreeMap::from([("FNC".into(), Level::L0)]);
        assert_eq!(validate(&profile, &levels, Some(&observed)), Ok(()));
        assert_eq!(observed["EGR"][0].probe, ProbeResult::Unknown);
        assert_eq!(observed["FNC"][0].probe, ProbeResult::Failed);
        assert!(observed["POL"][0].instruction_only);
        assert_eq!(validate(&profile, &levels, None), Ok(()));
        let mut unknown = profile;
        unknown.mechanisms = None;
        assert_eq!(validate(&unknown, &levels, None), Ok(()));
        assert_eq!(
            validate(&unknown, &levels, Some(&observed)),
            Err("manifest mechanism inventory unknown")
        );
    }
    #[test]
    fn invented_partial_and_duplicate_evidence_is_rejected() {
        let profile = profile();
        let levels = BTreeMap::new();
        let mut observed = observations();
        observed.get_mut("EGR").unwrap()[0].name = "invented".into();
        assert!(validate(&profile, &levels, Some(&observed)).is_err());
        let mut observed = observations();
        observed.remove("ISH"); // explicit empty inventory is still required
        assert!(validate(&profile, &levels, Some(&observed)).is_err());
        let mut observed = observations();
        observed.get_mut("EGR").unwrap().push(MechanismEvidence {
            name: "proxy".into(),
            instruction_only: false,
            probe: ProbeResult::Passed,
        });
        assert!(validate(&profile, &levels, Some(&observed)).is_err());
        let mut observed = observations();
        observed.insert("XYZ".into(), vec![]);
        assert!(validate(&profile, &levels, Some(&observed)).is_err());
        let levels = BTreeMap::from([("XYZ".into(), Level::L3)]);
        assert!(validate(&profile, &levels, None).is_err());
        let mut profile = profile;
        profile.mechanisms.as_mut().unwrap().remove("FNC");
        assert!(validate(&profile, &BTreeMap::new(), Some(&observations())).is_err());
    }
}
