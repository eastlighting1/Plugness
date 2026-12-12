//! Test adapter for early decision stages; no runtime authority or I/O.
use plugness_ir::decision::{self, Effect, Evidence, ExtensionRound, OnFlag, Outcome};
use serde_json::Value;

pub fn evaluate(input: &Value) -> Result<Value, &'static str> {
    let text = |key: &str| input[key].as_str().ok_or("missing string input");
    let flag = |key: &str| input[key].as_bool().ok_or("missing bool input");
    let evidence = Evidence {
        target_domain: text("target_domain")?
            .parse()
            .map_err(|_| "invalid domain")?,
        request_domain: text("request_domain")?
            .parse()
            .map_err(|_| "invalid domain")?,
        phase: text("phase")?.into(),
        stop_flag: flag("stop_flag")?,
        in_port: flag("in_port")?,
        fence_allows: flag("fence_allows")?,
        is_web: false,
        start_web: false,
        live_web: None,
        delegation_allows: false,
        start_rule: None,
        live_rule: None,
        unsupported_construct: None,
        extensions: vec![],
        shield_flag: false,
        effect: Effect::Read,
        start_on_flag: OnFlag::Deny,
        live_on_flag: None,
        live_revision: input["live_revision"].as_u64().ok_or("missing revision")?,
    };
    let clock = input["clock"].as_i64().ok_or("missing clock")?;
    match decision::decide(&evidence, &[], clock, ExtensionRound::Final) {
        Outcome::Final(decision) => Ok(decision.to_value()),
        Outcome::NeedsExtensions { .. } => Err("unexpected extension request"),
    }
}
