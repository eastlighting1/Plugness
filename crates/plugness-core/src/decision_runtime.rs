//! Ordered composition over a caller-captured session and Live view.
//! Snapshot authenticity, Live reads and host probe binding are caller obligations.
use crate::{
    decision_record::{self, Context, RecordedDecision},
    fence_host_inputs::{self, Runtime},
    manifest_document::Manifest,
    policy_host_inputs,
    policy_path_context::Roots,
    sqlite_store::Store,
    trail_store::PayloadStorage,
};
use plugness_ir::{
    decision::{self, Effect, Evidence, ExtensionResult, ExtensionRound, OnFlag, Outcome},
    delegation::Rules,
    policy_set::PolicySet,
    tool_fence::{Assessment, Fence, Kind},
    tool_port::Port,
    trail_mask::Secret,
};
use plugness_types::DomainId;

pub struct Session<'a> {
    pub domain: &'a DomainId,
    pub port: &'a Port,
    pub fence: &'a Fence,
    pub policy: &'a PolicySet,
    pub delegation: &'a Rules,
    pub manifest: &'a Manifest,
    pub roots: Roots<'a>,
    pub web: bool,
    pub on_flag: OnFlag,
}
pub struct Live<'a> {
    pub revision: u64,
    pub stop: bool,
    pub shield_flag: bool,
    pub web: Option<bool>,
    pub on_flag: Option<OnFlag>,
    pub policy: Option<&'a PolicySet>,
    pub delegation: Option<&'a Rules>,
}
pub struct Call<'a> {
    pub context: &'a Context,
    pub target: Option<&'a str>,
    pub chain: &'a [String],
    pub runtime: Runtime,
    pub extensions: &'a [ExtensionResult],
    pub round: ExtensionRound,
    pub clock: i64,
}
pub fn evaluate(session: &Session<'_>, live: &Live<'_>, call: &Call<'_>) -> Outcome {
    evaluate_with_egress(session,live,call,true)
}
pub(crate) fn evaluate_with_egress(session: &Session<'_>, live: &Live<'_>, call: &Call<'_>,egress_available:bool) -> Outcome {
    let context = call.context;
    let core_metadata = crate::manifest_document::core_tool_metadata(&context.tool);
    let metadata = core_metadata
        .as_ref()
        .or_else(|| session.manifest.tool_metadata.get(&context.tool));
    let mut evidence = Evidence {
        target_domain: session.manifest.owner(&context.tool).unwrap_or(session.domain).clone(),
        request_domain: context.domain.clone(),
        phase: context.phase.clone(),
        stop_flag: live.stop,
        in_port: session.port.contains(&context.tool),
        fence_allows: false,
        is_web: metadata.is_some_and(|meta| meta.kind == Kind::Web),
        start_web: session.web,
        live_web: live.web,
        delegation_allows: true,
        start_rule: None,
        live_rule: None,
        unsupported_construct: None,
        extensions: vec![],
        shield_flag: live.shield_flag,
        effect: metadata.map_or(Effect::Other, |meta| meta.effect),
        start_on_flag: session.on_flag,
        live_on_flag: live.on_flag,
        live_revision: live.revision,
    };
    let reduce =
        |evidence: &Evidence| decision::decide(evidence, call.extensions, call.clock, call.round);
    if live.stop
        || context.domain != *session.domain
        || !evidence.in_port
        || !(-plugness_ir::canonical::MAX_SAFE_INTEGER..=plugness_ir::canonical::MAX_SAFE_INTEGER)
            .contains(&call.clock)
        || live.revision > plugness_ir::canonical::MAX_SAFE_INTEGER as u64
        || !matches!(
            context.phase.as_str(),
            "pre_tool"
                | "approval_request"
                | "connector_call"
                | "proxy_request"
                | "link_call"
                | "delegate"
        )
    {
        return reduce(&evidence);
    }
    evidence.fence_allows = matches!(
        fence_host_inputs::assess(
            session.manifest,
            session.port,
            session.fence,
            &session.roots,
            &context.tool,
            &context.tool_input,
            &call.runtime
        ),
        Ok(Assessment::Allowed)
    );
    if !evidence.fence_allows || (evidence.is_web && (!session.web || live.web == Some(false))) {
        return reduce(&evidence);
    }
    if evidence.is_web && !egress_available {
        let result=reduce(&evidence);
        let mut stages=match result{Outcome::Final(d)=>d.stages,Outcome::NeedsExtensions{stages,..}=>stages};
        stages.retain(|stage|stage["stage"].as_u64().is_some_and(|s|s<3));
        stages.push(serde_json::json!({"stage":3,"result":"deny","reason":"egress_down"}));
        return Outcome::Final(decision::Decision{decision:decision::Level::Deny,reason:"egress_down".into(),rule_id:None,live_revision:live.revision,stages,time:call.clock});
    }
    if matches!(context.phase.as_str(), "delegate" | "link_call") {
        evidence.delegation_allows = call.target.is_some_and(|target| {
            if context.phase == "delegate" {
                session.delegation.evaluate_dispatch(target, live.delegation).allowed
            } else {
                session.delegation.evaluate(target, call.chain, live.delegation).allowed
            }
        });
        if !evidence.delegation_allows {
            return reduce(&evidence);
        }
    }
    let select = |policy, every| {
        policy_host_inputs::select(
            every,
            policy,
            session.manifest,
            session.port,
            &session.roots,
            &context.tool,
            &context.tool_input,
        )
    };
    let selected = select(session.policy, true);
    let selected_live = live.policy.map(|policy| select(policy, false)).transpose();
    match (selected, selected_live) {
        (Ok(start), Ok(live_match)) => {
            session.policy.apply_start(&mut evidence, start);
            evidence.live_rule = live_match.and_then(|selection| selection.matched);
            reduce(&evidence)
        }
        _ => {
            // Failure is at the Policy-input boundary. Keep the evaluated prefix
            // but replace the terminal no_rule with an explicit input failure.
            let Outcome::Final(mut result) = reduce(&evidence) else {
                unreachable!("no start rule denies")
            };
            result.reason = "malformed_request".into();
            if let Some(stage) = result.stages.last_mut() {
                stage["reason"] = serde_json::json!("malformed_request");
            }
            Outcome::Final(result)
        }
    }
}
pub enum RecordedOutcome {
    Final(RecordedDecision),
    NeedsExtensions(Outcome),
}
/// NeedsExtensions is returned without a Trail decision. Only a final outcome
/// is committed; normalized extension answers replace any duplicate caller field.
pub fn record(
    store: &mut Store,
    session: &Session<'_>,
    live: &Live<'_>,
    call: &Call<'_>,
    secrets: &[Secret],
    mode: PayloadStorage,
) -> RecordedOutcome {
    record_outcome_captured(
        store,
        session,
        call,
        evaluate(session, live, call),
        secrets,
        mode,
        None,
        Some(replay_context(session, call, live.shield_flag)),
    )
}

/// Shared commit boundary for outcomes produced by the Live-reading entrypoint.
pub(crate) fn record_outcome(
    store: &mut Store,
    session: &Session<'_>,
    call: &Call<'_>,
    outcome: Outcome,
    secrets: &[Secret],
    mode: PayloadStorage,
    bound_session: Option<&str>,
) -> RecordedOutcome {
    record_outcome_captured(
        store,
        session,
        call,
        outcome,
        secrets,
        mode,
        bound_session,
        None,
    )
}
pub(crate) fn replay_context(
    session: &Session<'_>,
    call: &Call<'_>,
    shield_flag: bool,
) -> serde_json::Value {
    use plugness_ir::tool_fence::Network;
    serde_json::json!({"schema":1,"manifest":session.manifest.replay_source(),"cwd":session.roots.cwd,"workcell":session.roots.workcell,"shared":session.roots.shared,"shield_flag":shield_flag,"target":call.target,"chain":call.chain,"network":match call.runtime.network{Network::None=>"none",Network::Direct=>"direct",Network::ProxyAllowed=>"proxy_allowed",Network::ProxyDenied=>"proxy_denied",Network::Unknown=>"unknown"},"exec_filesystem_enforced":call.runtime.exec_filesystem_enforced,"exec_network_enforced":call.runtime.exec_network_enforced})
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_outcome_captured(
    store: &mut Store,
    session: &Session<'_>,
    call: &Call<'_>,
    outcome: Outcome,
    secrets: &[Secret],
    mode: PayloadStorage,
    bound_session: Option<&str>,
    replay: Option<serde_json::Value>,
) -> RecordedOutcome {
    match outcome {
        Outcome::Final(mut decision) => {
            let mut replay=replay;
            if let Some(captured)=replay.as_mut(){
                captured["egress_available"]=serde_json::json!(decision.reason!="egress_down");
            }
            let mut context = call.context.clone();
            if let Some(bound) = bound_session.filter(|bound| *bound != context.session) {
                decision.stages.push(serde_json::json!({"stage":0,"result":"deny","reason":"malformed_request","request_session":context.session,"target_session":bound}));
                context.session = bound.to_owned();
            }
            // Route audit to the session's Domain, never the untrusted request
            // selector that may itself have caused a domain_mismatch denial.
            if context.domain != *session.domain {
                if let Some(stage) = decision.stages.iter_mut().find(|stage| stage["stage"] == 1) {
                    stage["request_domain"] = serde_json::json!(context.domain.as_str());
                    stage["target_domain"] = serde_json::json!(session.domain.as_str());
                }
                context.domain = session.domain.clone();
            }
            context.extension_results = serde_json::Value::Array(
                call.extensions
                    .iter()
                    .map(ExtensionResult::to_value)
                    .collect(),
            );
            RecordedOutcome::Final(decision_record::commit_with_replay(
                store, &context, decision, secrets, mode, replay,
            ))
        }
        pending => RecordedOutcome::NeedsExtensions(pending),
    }
}
