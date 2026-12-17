//! Pure stage-7 checks. Manifest and probe observations are caller supplied.
use plugness_types::Level;
use serde_json::Value;
use std::collections::BTreeMap;

/// Validated host data supplied by the eventual manifest loader.
pub struct HostProfile {
    pub host: String,
    pub version_range: crate::version::Range,
    pub achievable: BTreeMap<String, Level>,
    /// None declares that this host has no hook timeout; it is not zero or
    /// evidence of a passing control/probe.
    pub hook_timeout: Option<plugness_types::Duration>,
    pub tools: std::collections::BTreeSet<String>,
    pub instruction_limit: u64,
}

#[derive(Debug)]
pub struct Assessment {
    pub levels: Vec<LevelCheck>,
    pub version: HostVersionCheck,
    pub errors: Vec<HostIssue>,
    pub proposals: Vec<ConnectorProposal>,
    pub instruction_warning: Option<InstructionSizeWarning>,
    /// None means mechanism/probe evidence has not been assessed.
    pub controls: Option<Vec<ControlCheck>>,
}

/// Borrowed evidence for every diagnostic; retains component/resource context.
#[derive(Debug)]
pub enum FindingSource<'a> {
    Level(&'a LevelCheck),
    Version(&'a HostVersionCheck),
    Host(&'a HostIssue),
    Proposal(&'a ConnectorProposal),
    Instruction(&'a InstructionSizeWarning),
    Control(&'a ControlCheck),
}

#[derive(Debug)]
pub struct Finding<'a> {
    pub code: &'static str,
    pub severity: crate::diagnostic::Severity,
    pub source: FindingSource<'a>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DiagnosticCounts {
    pub errors: usize,
    pub warnings: usize,
    pub proposals: usize,
}

impl Assessment {
    /// Complete diagnostic inventory for the checks represented by this
    /// assessment. Empty findings do not prove full validation or probe success.
    pub fn findings(&self) -> Vec<Finding<'_>> {
        use crate::diagnostic::Severity::{Error, Info, Warning};
        let mut findings = Vec::new();
        for level in &self.levels {
            for (codes, severity) in [(&level.errors, Error), (&level.warnings, Warning)] {
                findings.extend(codes.iter().map(|code| Finding {
                    code,
                    severity,
                    source: FindingSource::Level(level),
                }));
            }
        }
        if let HostVersionCheck::OutsideRange { code, severity, .. } = &self.version {
            findings.push(Finding {
                code,
                severity: *severity,
                source: FindingSource::Version(&self.version),
            });
        }
        findings.extend(self.errors.iter().map(|issue| Finding {
            code: issue.code,
            severity: Error,
            source: FindingSource::Host(issue),
        }));
        findings.extend(self.proposals.iter().map(|proposal| Finding {
            code: proposal.code,
            severity: Info,
            source: FindingSource::Proposal(proposal),
        }));
        if let Some(warning) = &self.instruction_warning {
            findings.push(Finding {
                code: warning.code,
                severity: Warning,
                source: FindingSource::Instruction(warning),
            });
        }
        if let Some(controls) = &self.controls {
            findings.extend(controls.iter().filter_map(|control| {
                control.error.map(|code| Finding {
                    code,
                    severity: Error,
                    source: FindingSource::Control(control),
                })
            }));
        }
        findings
    }

    pub fn diagnostic_counts(&self) -> DiagnosticCounts {
        use crate::diagnostic::Severity;
        let mut counts = DiagnosticCounts {
            errors: 0,
            warnings: 0,
            proposals: 0,
        };
        for finding in self.findings() {
            match finding.severity {
                Severity::Error => counts.errors += 1,
                Severity::Warning => counts.warnings += 1,
                Severity::Info => counts.proposals += 1,
            }
        }
        counts
    }
}

#[test]
fn diagnostic_inventory_preserves_all_families_and_severity() {
    use crate::diagnostic::Severity;
    let mut assessment = Assessment {
        levels: vec![compare_levels(
            "FNC",
            Some(Level::L2),
            Level::L1,
            Some(Level::L0),
        )],
        version: HostVersionCheck::OutsideRange {
            code: "PLG-7004",
            severity: Severity::Error,
            outside_manifest: false,
            outside_project: true,
        },
        errors: vec![HostIssue {
            code: "PLG-7006",
            resource_index: 0,
            path: "spec.hooks.timeout".into(),
        }],
        proposals: vec![ConnectorProposal {
            code: "PLG-7008",
            policy: "p".into(),
            rule: "r".into(),
            tool: "shell".into(),
            matchers: vec!["argv"],
            resource_index: 1,
            path: "spec.rules[0]".into(),
        }],
        instruction_warning: instruction_size_warning("four", 4).unwrap(),
        controls: Some(vec![check_control("FNC", &[]).unwrap()]),
    };
    assert_eq!(
        assessment.diagnostic_counts(),
        DiagnosticCounts {
            errors: 5,
            warnings: 2,
            proposals: 1
        }
    );
    let findings = assessment.findings();
    assert_eq!(
        findings.iter().map(|f| f.code).collect::<Vec<_>>(),
        vec![
            "PLG-7001", "PLG-7002", "PLG-7003", "PLG-7004", "PLG-7006", "PLG-7008", "PLG-7009",
            "PLG-7010"
        ]
    );
    assert!(matches!(findings[0].source, FindingSource::Level(level) if level.component == "FNC"));
    assert!(matches!(findings[4].source, FindingSource::Host(issue) if issue.resource_index == 0));
    assessment.version = HostVersionCheck::OutsideRange {
        code: "PLG-7004",
        severity: Severity::Warning,
        outside_manifest: true,
        outside_project: false,
    };
    assert_eq!(
        assessment.diagnostic_counts(),
        DiagnosticCounts {
            errors: 4,
            warnings: 3,
            proposals: 1
        }
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeResult {
    Unknown,
    Passed,
    Failed,
}

#[derive(Debug)]
pub struct MechanismEvidence {
    pub name: String,
    /// Instruction-only mechanisms never constitute enforcement (CHK-7013).
    pub instruction_only: bool,
    pub probe: ProbeResult,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ControlStatus {
    Passing,
    Unmeasured,
    Failing,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ControlCheck {
    pub component: String,
    pub status: ControlStatus,
    pub passing_mechanisms: Vec<String>,
    pub error: Option<&'static str>,
}

/// Missing probe measurements are unknown, never a passing observation.
/// An explicitly empty mechanism list, all failed probes, or instruction-only
/// mechanisms yield PLG-7010. One passing enforcement mechanism suffices.
pub fn check_control(
    component: &str,
    mechanisms: &[MechanismEvidence],
) -> Result<ControlCheck, &'static str> {
    let mut names = std::collections::BTreeSet::new();
    for mechanism in mechanisms {
        if mechanism.name.is_empty() || !names.insert(&mechanism.name) {
            return Err("empty or duplicate mechanism name");
        }
    }
    let mut passing_mechanisms: Vec<_> = mechanisms
        .iter()
        .filter(|m| !m.instruction_only && m.probe == ProbeResult::Passed)
        .map(|m| m.name.clone())
        .collect();
    passing_mechanisms.sort();
    let status = if !passing_mechanisms.is_empty() {
        ControlStatus::Passing
    } else if mechanisms
        .iter()
        .any(|m| !m.instruction_only && m.probe == ProbeResult::Unknown)
    {
        ControlStatus::Unmeasured
    } else {
        ControlStatus::Failing
    };
    let error = (status == ControlStatus::Failing).then_some("PLG-7010");
    Ok(ControlCheck {
        component: component.into(),
        status,
        passing_mechanisms,
        error,
    })
}

impl Assessment {
    /// Attach a complete caller-supplied mechanism inventory atomically.
    /// Missing component evidence is not equivalent to an empty inventory.
    pub fn assess_controls(
        &mut self,
        evidence: &BTreeMap<String, Vec<MechanismEvidence>>,
    ) -> Result<(), &'static str> {
        let checks = self
            .levels
            .iter()
            .map(|level| {
                let mechanisms = evidence
                    .get(&level.component)
                    .ok_or("component mechanism inventory missing")?;
                check_control(&level.component, mechanisms)
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.controls = Some(checks);
        Ok(())
    }
}

#[test]
fn control_probes_distinguish_enforcement_advice_failure_and_unknown() {
    let mechanism = |name: &str, instruction_only, probe| MechanismEvidence {
        name: name.into(),
        instruction_only,
        probe,
    };
    for (mechanisms, status) in [
        (vec![], ControlStatus::Failing),
        (
            vec![mechanism("permissions", false, ProbeResult::Passed)],
            ControlStatus::Passing,
        ),
        (
            vec![mechanism("permissions", false, ProbeResult::Failed)],
            ControlStatus::Failing,
        ),
        (
            vec![mechanism("instructions", true, ProbeResult::Passed)],
            ControlStatus::Failing,
        ),
        (
            vec![mechanism("permissions", false, ProbeResult::Unknown)],
            ControlStatus::Unmeasured,
        ),
        (
            vec![
                mechanism("a", false, ProbeResult::Failed),
                mechanism("b", false, ProbeResult::Passed),
            ],
            ControlStatus::Passing,
        ),
    ] {
        let checked = check_control("FNC", &mechanisms).unwrap();
        assert_eq!(
            checked.error,
            (status == ControlStatus::Failing).then_some("PLG-7010")
        );
        assert_eq!(checked.status, status);
        assert_eq!(
            !checked.passing_mechanisms.is_empty(),
            status == ControlStatus::Passing
        );
    }
    assert!(
        check_control(
            "FNC",
            &[
                mechanism("same", false, ProbeResult::Passed),
                mechanism("same", false, ProbeResult::Failed)
            ]
        )
        .is_err()
    );
}

/// A partial, side-effect-free stage-7 assessment, not session authorization.
pub fn assess(
    document: &Value,
    blueprint: &str,
    profile: Option<&HostProfile>,
    measured_version: Option<&str>,
    measured_levels: &BTreeMap<String, Level>,
    instruction_block: &str,
) -> Result<Assessment, &'static str> {
    let profile = profile.ok_or("PLG-7005")?;
    if !matches!(profile.host.as_str(), "claude" | "codex") {
        return Err("unsupported host");
    }
    let required = required_levels(document, blueprint)?;
    let mut levels = Vec::new();
    for component in required
        .keys()
        .map(|s| (*s).to_owned())
        .chain(profile.achievable.keys().cloned())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let achievable = profile
            .achievable
            .get(&component)
            .copied()
            .ok_or("manifest lacks required component level")?;
        levels.push(compare_levels(
            &component,
            required.get(component.as_str()).copied().flatten(),
            achievable,
            measured_levels.get(&component).copied(),
        ));
    }
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let project = resources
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
    let selected = resources
        .iter()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == blueprint)
        .ok_or("Blueprint missing")?;
    let selected_policies = selected["spec"]["policy"].as_array();
    let proposals = connector_proposals(document, &profile.host, &profile.tools)
        .into_iter()
        .filter(|proposal| {
            selected_policies.is_some_and(|policies| policies.iter().any(|p| p == &proposal.policy))
        })
        .collect();
    Ok(Assessment {
        controls: None,
        levels,
        version: host_version_check(
            measured_version,
            &profile.version_range,
            project_range.as_ref(),
        )?,
        errors: host_constraint_errors(
            document,
            Some(blueprint),
            profile.hook_timeout,
            &profile.tools,
        )?,
        proposals,
        instruction_warning: instruction_size_warning(
            instruction_block,
            profile.instruction_limit,
        )?,
    })
}

#[test]
fn assessment_combines_host_evidence_without_claiming_authorization() {
    let document = serde_json::json!({"resources":[
        {"kind":"Project","spec":{"hooks":{"timeout":"2s"},"requires":{"egress":"L2"}}},
        {"kind":"Blueprint","name":"worker","spec":{"tools":["Read"]}}
    ]});
    let profile = HostProfile {
        host: "codex".into(),
        version_range: crate::version::Range::new(None, None).unwrap(),
        achievable: BTreeMap::from([
            ("EGR".into(), Level::L1),
            ("FNC".into(), Level::L2),
            ("POL".into(), Level::L2),
        ]),
        hook_timeout: Some("1s".parse().unwrap()),
        tools: Default::default(),
        instruction_limit: 4,
    };
    let mut result = assess(
        &document,
        "worker",
        Some(&profile),
        None,
        &BTreeMap::new(),
        "four",
    )
    .unwrap();
    assert_eq!(result.levels[0].errors, ["PLG-7001"]);
    assert_eq!(result.version, HostVersionCheck::Unknown);
    assert_eq!(result.errors.len(), 2);
    assert!(result.instruction_warning.is_some());
    assert!(result.controls.is_none());
    assert!(result.assess_controls(&BTreeMap::new()).is_err());
    assert!(result.controls.is_none());
    let evidence = result
        .levels
        .iter()
        .map(|level| {
            (
                level.component.clone(),
                vec![MechanismEvidence {
                    name: "host-permissions".into(),
                    instruction_only: false,
                    probe: ProbeResult::Failed,
                }],
            )
        })
        .collect();
    result.assess_controls(&evidence).unwrap();
    assert!(
        result
            .controls
            .as_ref()
            .unwrap()
            .iter()
            .all(|c| c.error == Some("PLG-7010"))
    );
    assert_eq!(
        assess(&document, "worker", None, None, &BTreeMap::new(), "").unwrap_err(),
        "PLG-7005"
    );
}

#[derive(Debug, PartialEq, Eq)]
pub enum HostVersionCheck {
    Unknown,
    WithinRange,
    OutsideRange {
        code: &'static str,
        severity: crate::diagnostic::Severity,
        outside_manifest: bool,
        outside_project: bool,
    },
}

/// CHK-7004: a Project range violation is an error even inside the manifest range.
pub fn host_version_check(
    measured: Option<&str>,
    manifest: &crate::version::Range,
    project: Option<&crate::version::Range>,
) -> Result<HostVersionCheck, &'static str> {
    let Some(measured) = measured else {
        return Ok(HostVersionCheck::Unknown);
    };
    let version = measured.parse::<crate::version::Version>()?;
    let outside_manifest = !manifest.contains(&version);
    let outside_project = project.is_some_and(|range| !range.contains(&version));
    if outside_manifest || outside_project {
        Ok(HostVersionCheck::OutsideRange {
            code: "PLG-7004",
            severity: if outside_project {
                crate::diagnostic::Severity::Error
            } else {
                crate::diagnostic::Severity::Warning
            },
            outside_manifest,
            outside_project,
        })
    } else {
        Ok(HostVersionCheck::WithinRange)
    }
}

#[test]
fn version_policy_distinguishes_manifest_warning_project_error_and_unknown() {
    use crate::{diagnostic::Severity, version::Range};
    let manifest = Range::new(Some("1.0.0"), Some("2.0.0")).unwrap();
    let project = Range::new(Some("1.2.0"), Some("1.8.0")).unwrap();
    assert_eq!(
        host_version_check(None, &manifest, Some(&project)).unwrap(),
        HostVersionCheck::Unknown
    );
    assert_eq!(
        host_version_check(Some("1.2.0+build"), &manifest, Some(&project)).unwrap(),
        HostVersionCheck::WithinRange
    );
    assert_eq!(
        host_version_check(Some("2.0.0"), &manifest, None).unwrap(),
        HostVersionCheck::WithinRange
    );
    assert!(matches!(
        host_version_check(Some("2.0.1"), &manifest, None).unwrap(),
        HostVersionCheck::OutsideRange {
            severity: Severity::Warning,
            ..
        }
    ));
    assert!(matches!(
        host_version_check(Some("1.1.0"), &manifest, Some(&project)).unwrap(),
        HostVersionCheck::OutsideRange {
            severity: Severity::Error,
            outside_manifest: false,
            outside_project: true,
            ..
        }
    ));
    assert!(host_version_check(Some("invalid"), &manifest, None).is_err());
    assert!(Range::new(Some("2.0.0"), Some("1.0.0")).is_err());
    assert!(
        Range::new(None, None)
            .unwrap()
            .contains(&"0.0.1-alpha".parse().unwrap())
    );
}

#[derive(Debug, PartialEq, Eq)]
pub struct HostIssue {
    pub code: &'static str,
    pub resource_index: usize,
    pub path: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ConnectorProposal {
    pub code: &'static str,
    pub policy: String,
    pub rule: String,
    pub tool: String,
    pub matchers: Vec<&'static str>,
    pub resource_index: usize,
    pub path: String,
}

/// Codex gets these tools from Plugness, not from its own built-in set.
const CORE_TOOLS: [&str; 7] = [
    "Read",
    "Write",
    "Edit",
    "apply_patch",
    "PowerShell",
    "cmd",
    "WebFetch",
];
/// CHK-7008 info proposals; these are never capability errors.
pub fn connector_proposals(
    document: &Value,
    host: &str,
    builtins: &std::collections::BTreeSet<String>,
) -> Vec<ConnectorProposal> {
    fn collect(value: &Value, found: &mut std::collections::BTreeSet<&'static str>) {
        for kind in ["argv", "path", "url"] {
            if value.get(kind).is_some() {
                found.insert(kind);
            }
        }
        for key in ["all", "any"] {
            if let Some(items) = value[key].as_array() {
                for item in items {
                    collect(item, found);
                }
            }
        }
        if let Some(item) = value.get("not") {
            collect(item, found);
        }
    }
    if host != "codex" {
        return Vec::new();
    }
    let Some(resources) = document["resources"].as_array() else {
        return Vec::new();
    };
    let mut proposals = Vec::new();
    for (resource_index, policy) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Policy")
    {
        if let Some(rules) = policy["spec"]["rules"].as_array() {
            for (index, rule) in rules.iter().enumerate() {
                let Some(tool) = rule["tool"]
                    .as_str()
                    .filter(|tool| builtins.contains(*tool))
                    // Plugness runs these itself and checks every argument.
                    .filter(|tool| !CORE_TOOLS.contains(tool))
                else {
                    continue;
                };
                let mut matchers = std::collections::BTreeSet::new();
                collect(&rule["match"], &mut matchers);
                if !matchers.is_empty() {
                    proposals.push(ConnectorProposal {
                        code: "PLG-7008",
                        policy: policy["name"].as_str().unwrap_or("").into(),
                        rule: rule["id"].as_str().unwrap_or("").into(),
                        tool: tool.into(),
                        matchers: matchers.into_iter().collect(),
                        resource_index,
                        path: format!("spec.rules[{index}].match"),
                    });
                }
            }
        }
    }
    proposals
}

#[derive(Debug, PartialEq, Eq)]
pub struct InstructionSizeWarning {
    pub code: &'static str,
    pub bytes: u64,
    pub limit: u64,
}

impl InstructionSizeWarning {
    pub fn exceeds_threshold(&self) -> bool {
        self.limit > 0
            && u128::from(self.bytes) * 100
                > u128::from(self.limit)
                    * u128::from(plugness_types::parameters::defaults::INSTRUCTION_WARNING_PERCENT)
    }
}

/// CHK-7009 uses a strict 75% boundary with overflow-free integer arithmetic.
pub fn instruction_size_warning(
    block: &str,
    limit: u64,
) -> Result<Option<InstructionSizeWarning>, &'static str> {
    if limit == 0 {
        return Err("instruction limit must be positive");
    }
    let bytes = u64::try_from(block.len()).map_err(|_| "instruction block too large")?;
    let warning = InstructionSizeWarning {
        code: "PLG-7009",
        bytes,
        limit,
    };
    Ok(warning.exceeds_threshold().then_some(warning))
}

#[test]
fn codex_proposals_follow_nested_matchers_and_exact_builtin_names() {
    let document = serde_json::json!({"resources":[{"kind":"Policy","name":"rules","spec":{"rules":[
        {"id":"nested","tool":"Bash","match":{"all":[{"argv":["git"]},{"not":{"path":{"within":"workcell"}}}]}},
        {"id":"connector","tool":"db.read","match":{"url":{}}},
        {"id":"pointer","tool":"Bash","match":{"arg":{"pointer":"/argv","equals":"git"}}}
    ]}}]});
    let tools = std::collections::BTreeSet::from(["Bash".into()]);
    let proposals = connector_proposals(&document, "codex", &tools);
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].matchers, ["argv", "path"]);
    assert!(connector_proposals(&document, "claude", &tools).is_empty());
    // Plugness runs these itself and checks every argument.
    for tool in ["Read", "Write", "Edit", "apply_patch", "PowerShell", "cmd", "WebFetch"] {
        let document = serde_json::json!({"resources":[{"kind":"Policy","name":"rules","spec":{"rules":[
            {"id":"own","tool":tool,"match":{"path":{"within":"workcell"}}}
        ]}}]});
        let tools = std::collections::BTreeSet::from([tool.into()]);
        assert!(connector_proposals(&document, "codex", &tools).is_empty(), "{tool}");
    }
}

#[test]
fn instruction_warning_counts_utf8_bytes_and_strict_threshold() {
    assert!(instruction_size_warning("abc", 4).unwrap().is_none());
    assert!(instruction_size_warning("abcd", 4).unwrap().is_some());
    assert_eq!(
        instruction_size_warning("한글", 7).unwrap().unwrap().bytes,
        6
    );
    assert!(instruction_size_warning("abc", u64::MAX).unwrap().is_none());
    assert!(instruction_size_warning("", 0).is_err());
}

/// CHK-7006/7007 over a selected Blueprint or all Blueprints.
pub fn host_constraint_errors(
    document: &Value,
    blueprint_name: Option<&str>,
    hook_timeout: Option<plugness_types::Duration>,
    host_tools: &std::collections::BTreeSet<String>,
) -> Result<Vec<HostIssue>, &'static str> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let (project_index, project) = resources
        .iter()
        .enumerate()
        .find(|(_, r)| r["kind"] == "Project")
        .ok_or("Project missing")?;
    let timeout = project
        .pointer("/spec/hooks/timeout")
        .and_then(Value::as_str)
        .ok_or("normalized hook timeout missing")?
        .parse::<plugness_types::Duration>()
        .map_err(|_| "invalid hook timeout")?;
    let mut errors = Vec::new();
    if hook_timeout.is_some_and(|limit| timeout.as_millis() > limit.as_millis()) {
        errors.push(HostIssue {
            code: "PLG-7006",
            resource_index: project_index,
            path: "spec.hooks.timeout".into(),
        });
    }
    let mut connector_tools = std::collections::BTreeSet::new();
    for connector in resources.iter().filter(|r| r["kind"] == "Connector") {
        if let (Some(name), Some(tools)) = (
            connector["name"].as_str(),
            connector["spec"]["tools"].as_array(),
        ) {
            for tool in tools.iter().filter_map(|tool| tool["name"].as_str()) {
                connector_tools.insert(format!("{name}.{tool}"));
            }
        }
    }
    let mut selected = false;
    for (resource_index, blueprint) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Blueprint")
    {
        if blueprint_name.is_some_and(|name| blueprint["name"] != name) {
            continue;
        }
        selected = true;
        if let Some(tools) = blueprint["spec"]["tools"].as_array() {
            for tool in tools.iter().filter_map(Value::as_str) {
                if !host_tools.contains(tool) && !connector_tools.contains(tool) {
                    use crate::key_path::Segment::{Key, Selector};
                    let path = crate::key_path::render(&[
                        Key("spec".into()),
                        Key("tools".into()),
                        Selector(tool.into()),
                    ])
                    .map_err(|_| "invalid tool path")?;
                    errors.push(HostIssue {
                        code: "PLG-7007",
                        resource_index,
                        path,
                    });
                }
            }
        }
    }
    if blueprint_name.is_some() && !selected {
        return Err("Blueprint missing");
    }
    Ok(errors)
}

#[test]
fn host_constraints_check_exact_tools_and_inclusive_timeout() {
    let document = serde_json::json!({"resources":[
        {"kind":"Project","spec":{"hooks":{"timeout":"2s"}}},
        {"kind":"Blueprint","name":"worker","spec":{"tools":["Read","db.read","db.missing"]}},
        {"kind":"Blueprint","name":"other","spec":{"tools":["Other"]}},
        {"kind":"Connector","name":"db","spec":{"tools":[{"name":"read"}]}}
    ]});
    let host = std::collections::BTreeSet::from(["Read".into()]);
    let errors = host_constraint_errors(
        &document,
        Some("worker"),
        Some("2s".parse().unwrap()),
        &host,
    )
    .unwrap();
    assert_eq!(
        errors,
        vec![HostIssue {
            code: "PLG-7007",
            resource_index: 1,
            path: "spec.tools[db.missing]".into()
        }]
    );
    let errors =
        host_constraint_errors(&document, None, Some("1999ms".parse().unwrap()), &host).unwrap();
    assert_eq!(errors.len(), 3);
    assert_eq!(errors[0].code, "PLG-7006");
    assert!(
        host_constraint_errors(
            &document,
            Some("missing"),
            Some("2s".parse().unwrap()),
            &host
        )
        .is_err()
    );
    let absent = host_constraint_errors(&document, None, None, &host).unwrap();
    assert_eq!(absent.len(), 2);
    assert!(absent.iter().all(|issue| issue.code == "PLG-7007"));
    let mut invalid = document.clone();
    invalid["resources"][0]["spec"]["hooks"]["timeout"] = serde_json::json!("invalid");
    assert!(host_constraint_errors(&invalid, None, None, &host).is_err());
}

#[derive(Debug, PartialEq, Eq)]
pub struct LevelCheck {
    pub component: String,
    pub required: Option<Level>,
    pub achievable: Level,
    pub measured: Option<Level>,
    pub errors: Vec<&'static str>,
    pub warnings: Vec<&'static str>,
}

pub fn compare_levels(
    component: &str,
    required: Option<Level>,
    achievable: Level,
    measured: Option<Level>,
) -> LevelCheck {
    let mut result = LevelCheck {
        component: component.into(),
        required,
        achievable,
        measured,
        errors: Vec::new(),
        warnings: Vec::new(),
    };
    if required.is_some_and(|level| level > achievable) {
        result.errors.push("PLG-7001");
    }
    if measured.is_some_and(|measured| required.is_some_and(|required| measured < required)) {
        result.errors.push("PLG-7002");
    }
    if measured.is_some_and(|measured| {
        measured != achievable || required.is_some_and(|required| measured != required)
    }) {
        result.warnings.push("PLG-7003");
    }
    result
}

/// Requires schema-valid normalized resources. Absent requirements stay absent.
pub fn required_levels(
    document: &Value,
    blueprint_name: &str,
) -> Result<BTreeMap<&'static str, Option<Level>>, &'static str> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let project = resources
        .iter()
        .find(|r| r["kind"] == "Project")
        .ok_or("Project missing")?;
    let blueprint = resources
        .iter()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == blueprint_name)
        .ok_or("Blueprint missing")?;
    fn read(value: Option<&Value>) -> Result<Option<Level>, &'static str> {
        value
            .map(|value| {
                value
                    .as_str()
                    .ok_or("level must be a string")?
                    .parse()
                    .map_err(|_| "invalid level")
            })
            .transpose()
    }
    let mut result = BTreeMap::new();
    for (component, field) in [("EGR", "egress"), ("FNC", "fence"), ("POL", "policy")] {
        let mut required = read(project["spec"]["requires"].get(field))?
            .max(read(blueprint["spec"]["requires"].get(field))?);
        if component == "EGR" {
            if let Some(name) = blueprint["spec"]["egress"].as_str() {
                let egress = resources
                    .iter()
                    .find(|r| r["kind"] == "Egress" && r["name"] == name)
                    .ok_or("referenced Egress missing")?;
                required = required.max(read(egress["spec"].get("requires"))?);
            }
        }
        result.insert(component, required);
    }
    Ok(result)
}

#[test]
fn level_comparisons_cover_all_declared_and_measured_levels() {
    let levels = [Level::L0, Level::L1, Level::L2, Level::L3];
    for required in std::iter::once(None).chain(levels.map(Some)) {
        for achievable in levels {
            for measured in std::iter::once(None).chain(levels.map(Some)) {
                let result = compare_levels("EGR", required, achievable, measured);
                assert_eq!(
                    result.errors.contains(&"PLG-7001"),
                    required.is_some_and(|r| r > achievable)
                );
                assert_eq!(
                    result.errors.contains(&"PLG-7002"),
                    matches!((required,measured),(Some(r),Some(m)) if m < r)
                );
                assert_eq!(
                    result.warnings.contains(&"PLG-7003"),
                    measured.is_some_and(|m| m != achievable || required.is_some_and(|r| r != m))
                );
            }
        }
    }
}

#[test]
fn requirements_take_maximum_across_project_blueprint_and_egress() {
    let document = serde_json::json!({"resources":[
        {"kind":"Project","spec":{"requires":{"egress":"L1","fence":"L2"}}},
        {"kind":"Blueprint","name":"worker","spec":{"egress":"network","requires":{"egress":"L2","fence":"L1"}}},
        {"kind":"Egress","name":"network","spec":{"requires":"L3"}}
    ]});
    let requirements = required_levels(&document, "worker").unwrap();
    assert_eq!(requirements["EGR"], Some(Level::L3));
    assert_eq!(requirements["FNC"], Some(Level::L2));
    assert_eq!(requirements["POL"], None);
    assert!(required_levels(&document, "missing").is_err());
}
