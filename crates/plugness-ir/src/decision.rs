//! Pure Annex E stage reduction over already resolved evidence.
//!
//! This is not snapshot loading, Policy matching, path/Fence enforcement or
//! delegation evaluation. Those adapters must supply trustworthy evidence.
//! No approval, extension invocation, clock read or Trail write happens here.
use crate::canonical::MAX_SAFE_INTEGER;
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Allow,
    Ask,
    Deny,
}
impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
    pub fn combine(self, other: Self) -> Self {
        self.max(other)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Read,
    Write,
    Exec,
    Other,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OnFlag {
    Mark,
    Ask,
    Deny,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionRound {
    First,
    Final,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleMatch {
    /// Qualified identity: policy_name/rule_id or limits/rule_id.
    pub id: String,
    pub decision: Level,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionResult {
    pub name: String,
    pub decision: Level,
    pub reason: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionFailure {
    Timeout,
    Crash,
    Malformed,
}
impl ExtensionResult {
    pub fn failure(name: String, failure: ExtensionFailure) -> Self {
        let cause = match failure {
            ExtensionFailure::Timeout => "timeout",
            ExtensionFailure::Crash => "crash",
            ExtensionFailure::Malformed => "malformed",
        };
        Self {
            reason: format!("{name}:{cause}"),
            name,
            decision: Level::Deny,
        }
    }
    pub fn to_value(&self) -> Value {
        json!({"name":self.name,"decision":self.decision.as_str(),"reason":self.reason})
    }
}
#[derive(Debug, Clone)]
pub struct Evidence {
    pub target_domain: DomainId,
    pub request_domain: DomainId,
    pub phase: String,
    pub stop_flag: bool,
    /// Exact Tool Port membership, evaluated by the upstream adapter.
    pub in_port: bool,
    pub fence_allows: bool,
    pub is_web: bool,
    pub start_web: bool,
    pub live_web: Option<bool>,
    /// Effective dispatch/link/cycle/depth checks, all required for delegation.
    pub delegation_allows: bool,
    /// First matching rules, including Project limits before Policy rules.
    pub start_rule: Option<RuleMatch>,
    pub live_rule: Option<RuleMatch>,
    /// Extracted shell command used unsupported syntax; apply DR-POL-04 ask floor.
    pub unsupported_construct: Option<String>,
    /// Declared order, unique names; only these results are accepted.
    pub extensions: Vec<String>,
    pub shield_flag: bool,
    pub effect: Effect,
    pub start_on_flag: OnFlag,
    pub live_on_flag: Option<OnFlag>,
    pub live_revision: u64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub decision: Level,
    pub reason: String,
    pub rule_id: Option<String>,
    pub live_revision: u64,
    pub stages: Vec<Value>,
    pub time: i64,
}
impl Decision {
    pub fn to_value(&self) -> Value {
        json!({"decision":self.decision.as_str(),"reason":self.reason,"rule_id":self.rule_id,
            "live_revision":self.live_revision,"stages":self.stages,"time":self.time})
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Final(Decision),
    NeedsExtensions {
        names: Vec<String>,
        live_revision: u64,
        stages: Vec<Value>,
    },
}
fn stage(number: u8, result: Level, reason: Option<&str>) -> Value {
    json!({"stage":number,"result":result.as_str(),"reason":reason})
}
fn finish(
    evidence: &Evidence,
    clock: i64,
    stages: Vec<Value>,
    level: Level,
    reason: String,
    rule_id: Option<String>,
) -> Outcome {
    Outcome::Final(Decision {
        decision: level,
        reason,
        rule_id,
        live_revision: evidence.live_revision,
        stages,
        time: clock,
    })
}
fn valid_text(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(char::is_control)
}

/// Deterministic stage reducer. First round can request extensions without
/// returning any final decision. The facade must use Final for its second call.
pub fn decide(
    evidence: &Evidence,
    results: &[ExtensionResult],
    clock: i64,
    round: ExtensionRound,
) -> Outcome {
    let mut stages = Vec::new();
    if !matches!(
        evidence.phase.as_str(),
        "pre_tool"
            | "approval_request"
            | "connector_call"
            | "proxy_request"
            | "link_call"
            | "delegate"
    ) {
        return finish(
            evidence,
            clock,
            stages,
            Level::Deny,
            "unknown_phase".into(),
            None,
        );
    }
    if !(-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&clock)
        || evidence.live_revision > MAX_SAFE_INTEGER as u64
    {
        return finish(
            evidence,
            clock,
            stages,
            Level::Deny,
            "malformed_request".into(),
            None,
        );
    }
    for (number, failed, reason) in [
        (0, evidence.stop_flag, "stopped"),
        (
            1,
            evidence.request_domain != evidence.target_domain,
            "domain_mismatch",
        ),
        (
            2,
            !evidence.in_port || !evidence.fence_allows,
            if !evidence.in_port {
                "not_in_port"
            } else {
                "fence"
            },
        ),
    ] {
        stages.push(stage(
            number,
            if failed { Level::Deny } else { Level::Allow },
            failed.then_some(reason),
        ));
        if failed {
            return finish(evidence, clock, stages, Level::Deny, reason.into(), None);
        }
    }
    if evidence.is_web {
        let failed = !evidence.start_web || evidence.live_web == Some(false);
        stages.push(stage(
            3,
            if failed { Level::Deny } else { Level::Allow },
            failed.then_some("web_off"),
        ));
        if failed {
            return finish(evidence, clock, stages, Level::Deny, "web_off".into(), None);
        }
    }
    if matches!(evidence.phase.as_str(), "delegate" | "link_call") {
        let failed = !evidence.delegation_allows;
        stages.push(stage(
            4,
            if failed { Level::Deny } else { Level::Allow },
            failed.then_some("delegate_denied"),
        ));
        if failed {
            return finish(
                evidence,
                clock,
                stages,
                Level::Deny,
                "delegate_denied".into(),
                None,
            );
        }
    }
    let Some(start) = &evidence.start_rule else {
        let mut no_rule = stage(5, Level::Deny, Some("no_rule"));
        if let Some(construct) = &evidence.unsupported_construct {
            no_rule["construct"] = json!(construct);
        }
        stages.push(no_rule);
        return finish(evidence, clock, stages, Level::Deny, "no_rule".into(), None);
    };
    if !valid_text(&start.id)
        || evidence
            .live_rule
            .as_ref()
            .is_some_and(|rule| !valid_text(&rule.id))
    {
        stages.push(stage(5, Level::Deny, Some("malformed_request")));
        return finish(
            evidence,
            clock,
            stages,
            Level::Deny,
            "malformed_request".into(),
            None,
        );
    }
    let winner = evidence
        .live_rule
        .as_ref()
        .filter(|live| live.decision > start.decision)
        .unwrap_or(start);
    let mut level = winner.decision;
    if evidence.unsupported_construct.is_some() {
        level = level.combine(Level::Ask);
    }
    let rule_id = Some(winner.id.clone());
    let mut reason = format!("rule:{}", winner.id);
    let mut policy = stage(5, level, Some(&reason));
    policy["start_rule_id"] = json!(start.id);
    policy["live_rule_id"] = json!(evidence.live_rule.as_ref().map(|rule| &rule.id));
    if let Some(construct) = &evidence.unsupported_construct {
        policy["construct"] = json!(construct);
    }
    stages.push(policy);
    if level == Level::Deny {
        return finish(evidence, clock, stages, level, reason, rule_id);
    }

    let declared: BTreeSet<_> = evidence.extensions.iter().map(String::as_str).collect();
    let answered: BTreeSet<_> = results.iter().map(|result| result.name.as_str()).collect();
    if declared.len() != evidence.extensions.len()
        || answered.len() != results.len()
        || evidence
            .extensions
            .iter()
            .any(|name| name.parse::<plugness_types::Name>().is_err())
        || !answered.is_subset(&declared)
    {
        stages.push(stage(6, Level::Deny, Some("malformed_request")));
        return finish(
            evidence,
            clock,
            stages,
            Level::Deny,
            "malformed_request".into(),
            rule_id,
        );
    }
    let missing: Vec<_> = evidence
        .extensions
        .iter()
        .filter(|name| !answered.contains(name.as_str()))
        .cloned()
        .collect();
    if !missing.is_empty() && round == ExtensionRound::First {
        return Outcome::NeedsExtensions {
            names: missing,
            live_revision: evidence.live_revision,
            stages,
        };
    }
    // A missing second-round answer is materialized as deny in declared order.
    for name in &evidence.extensions {
        let result = results.iter().find(|result| &result.name == name);
        let next = level.combine(result.map_or(Level::Deny, |result| result.decision));
        if next > level {
            reason = format!("extension:{name}");
        }
        level = next;
        if level == Level::Deny {
            break;
        }
    }
    let mut extension_stage = stage(6, level, Some(&reason));
    if !missing.is_empty() {
        extension_stage["missing_extensions"] = json!(missing);
    }
    stages.push(extension_stage);
    if level == Level::Deny {
        return finish(evidence, clock, stages, level, reason, rule_id);
    }

    if evidence.shield_flag && matches!(evidence.effect, Effect::Write | Effect::Exec) {
        let mode = evidence
            .start_on_flag
            .max(evidence.live_on_flag.unwrap_or(OnFlag::Mark));
        let next = level.combine(match mode {
            OnFlag::Mark => Level::Allow,
            OnFlag::Ask => Level::Ask,
            OnFlag::Deny => Level::Deny,
        });
        if next > level {
            reason = "shield_flag".into();
        }
        level = next;
        let mut shield = stage(7, level, Some(&reason));
        shield["shield_flag"] = Value::Bool(true);
        shield["on_flag"] = json!(match mode {
            OnFlag::Mark => "mark",
            OnFlag::Ask => "ask",
            OnFlag::Deny => "deny",
        });
        stages.push(shield);
    }
    finish(evidence, clock, stages, level, reason, rule_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn evidence() -> Evidence {
        Evidence {
            target_domain: "a".parse().unwrap(),
            request_domain: "a".parse().unwrap(),
            phase: "pre_tool".into(),
            stop_flag: false,
            in_port: true,
            fence_allows: true,
            is_web: false,
            start_web: true,
            live_web: None,
            delegation_allows: true,
            start_rule: Some(RuleMatch {
                id: "policy/start".into(),
                decision: Level::Allow,
            }),
            live_rule: None,
            unsupported_construct: None,
            extensions: vec![],
            shield_flag: false,
            effect: Effect::Read,
            start_on_flag: OnFlag::Mark,
            live_on_flag: None,
            live_revision: 7,
        }
    }
    fn final_decision(value: Outcome) -> Decision {
        match value {
            Outcome::Final(value) => value,
            _ => panic!("expected final"),
        }
    }
    #[test]
    fn combine_obeys_all_lattice_laws() {
        for a in [Level::Allow, Level::Ask, Level::Deny] {
            assert_eq!(a.combine(a), a);
            assert_eq!(a.combine(Level::Allow), a);
            for b in [Level::Allow, Level::Ask, Level::Deny] {
                assert_eq!(a.combine(b), b.combine(a));
                for c in [Level::Allow, Level::Ask, Level::Deny] {
                    assert_eq!(a.combine(b).combine(c), a.combine(b.combine(c)));
                }
            }
        }
    }
    #[test]
    fn gates_stop_at_first_denial_and_skip_inapplicable_stages() {
        let mut input = evidence();
        input.request_domain = "b".parse().unwrap();
        input.start_rule = None;
        input.in_port = false;
        let out = final_decision(decide(&input, &[], 12, ExtensionRound::First));
        assert_eq!(out.reason, "domain_mismatch");
        assert_eq!(out.stages.len(), 2);
        input.stop_flag = true;
        assert_eq!(
            final_decision(decide(&input, &[], 12, ExtensionRound::First))
                .stages
                .len(),
            1
        );
        input = evidence();
        input.in_port = false;
        input.fence_allows = false;
        assert_eq!(
            final_decision(decide(&input, &[], 12, ExtensionRound::First)).reason,
            "not_in_port"
        );
        input.in_port = true;
        assert_eq!(
            final_decision(decide(&input, &[], 12, ExtensionRound::First)).reason,
            "fence"
        );
        input = evidence();
        input.is_web = true;
        input.live_web = Some(false);
        assert_eq!(
            final_decision(decide(&input, &[], 12, ExtensionRound::First)).reason,
            "web_off"
        );
        input.start_web = false;
        input.live_web = Some(true);
        assert_eq!(
            final_decision(decide(&input, &[], 12, ExtensionRound::First)).reason,
            "web_off"
        );
        input = evidence();
        input.phase = "delegate".into();
        input.delegation_allows = false;
        assert_eq!(
            final_decision(decide(&input, &[], 12, ExtensionRound::First)).reason,
            "delegate_denied"
        );
        let out = final_decision(decide(&evidence(), &[], 12, ExtensionRound::First));
        assert_eq!(
            out.stages
                .iter()
                .map(|s| s["stage"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            vec![0, 1, 2, 5, 6]
        );
    }
    // verifies: RT-DEC-08
    #[test]
    fn policy_first_matches_cannot_be_relaxed_and_start_wins_ties() {
        for start in [Level::Allow, Level::Ask, Level::Deny] {
            for live in [Level::Allow, Level::Ask, Level::Deny] {
                let mut input = evidence();
                input.start_rule.as_mut().unwrap().decision = start;
                input.live_rule = Some(RuleMatch {
                    id: "policy/live".into(),
                    decision: live,
                });
                let out = final_decision(decide(&input, &[], 8, ExtensionRound::First));
                assert_eq!(out.decision, start.combine(live));
                assert_eq!(
                    out.rule_id.as_deref(),
                    Some(if live > start {
                        "policy/live"
                    } else {
                        "policy/start"
                    })
                );
                assert_eq!(out.stages[3]["start_rule_id"], "policy/start");
                assert_eq!(out.stages[3]["live_rule_id"], "policy/live");
            }
        }
        let mut input = evidence();
        input.start_rule = None;
        input.live_rule = Some(RuleMatch {
            id: "policy/live".into(),
            decision: Level::Allow,
        });
        assert_eq!(
            final_decision(decide(&input, &[], 8, ExtensionRound::First)).reason,
            "no_rule"
        );
    }
    // verifies: RT-DEC-11
    #[test]
    fn extensions_need_explicit_second_round_and_follow_declared_order() {
        let mut input = evidence();
        input.extensions = vec!["first".into(), "second".into()];
        let needed = decide(&input, &[], 1, ExtensionRound::First);
        assert!(matches!(needed,Outcome::NeedsExtensions{names,..} if names==input.extensions));
        let results = [
            ExtensionResult::failure("second".into(), ExtensionFailure::Timeout),
            ExtensionResult {
                name: "first".into(),
                decision: Level::Deny,
                reason: "policy".into(),
            },
        ];
        let out = final_decision(decide(&input, &results, 1, ExtensionRound::Final));
        assert_eq!(out.reason, "extension:first");
        assert_eq!(out.rule_id.as_deref(), Some("policy/start"));
        assert_eq!(
            final_decision(decide(&input, &[], 1, ExtensionRound::Final)).reason,
            "extension:first"
        );
        let duplicate = [results[0].clone(), results[0].clone()];
        assert_eq!(
            final_decision(decide(&input, &duplicate, 1, ExtensionRound::Final)).reason,
            "malformed_request"
        );
        input.start_rule.as_mut().unwrap().decision = Level::Deny;
        assert_eq!(
            final_decision(decide(&input, &[], 1, ExtensionRound::First)).reason,
            "rule:policy/start"
        );
    }
    // verifies: RT-DEC-13
    #[test]
    fn shield_marks_or_tightens_only_write_exec_and_never_relaxes() {
        for effect in [Effect::Read, Effect::Write, Effect::Exec, Effect::Other] {
            for start in [OnFlag::Mark, OnFlag::Ask, OnFlag::Deny] {
                for live in [OnFlag::Mark, OnFlag::Ask, OnFlag::Deny] {
                    let mut input = evidence();
                    input.effect = effect;
                    input.shield_flag = true;
                    input.start_on_flag = start;
                    input.live_on_flag = Some(live);
                    let out = final_decision(decide(&input, &[], 123, ExtensionRound::First));
                    let applicable = matches!(effect, Effect::Write | Effect::Exec);
                    let expected = if applicable {
                        match start.max(live) {
                            OnFlag::Mark => Level::Allow,
                            OnFlag::Ask => Level::Ask,
                            OnFlag::Deny => Level::Deny,
                        }
                    } else {
                        Level::Allow
                    };
                    assert_eq!(out.decision, expected);
                    assert_eq!(
                        out.stages.last().unwrap()["stage"],
                        if applicable { 7 } else { 6 }
                    );
                    assert_eq!(out.time, 123);
                }
            }
        }
    }
    #[test]
    fn malformed_phase_clock_and_extension_inventory_fail_closed_deterministically() {
        let mut input = evidence();
        input.phase = "unknown".into();
        assert_eq!(
            final_decision(decide(&input, &[], 1, ExtensionRound::First)).reason,
            "unknown_phase"
        );
        input = evidence();
        assert_eq!(
            final_decision(decide(&input, &[], i64::MAX, ExtensionRound::First)).reason,
            "malformed_request"
        );
        input.extensions = vec!["one".into(), "one".into()];
        assert_eq!(
            final_decision(decide(&input, &[], 1, ExtensionRound::First)).reason,
            "malformed_request"
        );
        let input = evidence();
        assert_eq!(
            decide(&input, &[], -8, ExtensionRound::First),
            decide(&input, &[], -8, ExtensionRound::First)
        );
    }
}
