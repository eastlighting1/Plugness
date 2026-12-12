//! VT-PRF-05 raw, per-call samples of production policy selection + decide.
//! Sampling executable; environment qualification is performed by the report tool.
use plugness_ir::{
    decision::{self, Effect, Evidence, ExtensionRound, OnFlag, Outcome},
    policy_condition::Paths,
    policy_set::PolicySet,
};
use serde_json::json;
use std::{hint::black_box, time::Instant};
fn evidence() -> Evidence {
    Evidence {
        target_domain: "default".parse().unwrap(),
        request_domain: "default".parse().unwrap(),
        phase: "pre_tool".into(),
        stop_flag: false,
        in_port: true,
        fence_allows: true,
        is_web: false,
        start_web: true,
        live_web: None,
        delegation_allows: true,
        start_rule: None,
        live_rule: None,
        unsupported_construct: None,
        extensions: vec![],
        shield_flag: false,
        effect: Effect::Read,
        start_on_flag: OnFlag::Mark,
        live_on_flag: None,
        live_revision: 0,
    }
}
fn main() {
    let count = std::env::args()
        .nth(1)
        .map(|s| s.parse::<usize>().unwrap())
        .unwrap_or(100_000);
    assert!(count > 0);
    let warmup = (count / 10).max(100);
    for (case, hit, tokens, path) in [
        ("rule-first", 0, 0, false),
        ("rule-middle", 24, 0, false),
        ("rule-last", 49, 0, false),
        ("no-rule", 50, 0, false),
        ("argv-5", 0, 5, false),
        ("argv-15", 0, 15, false),
        ("argv-30", 0, 30, false),
        ("path-depth-10", 0, 0, true),
    ] {
        let rules=(0..50).map(|i|json!({"id":format!("r{i}"),"tool":format!("Tool{}",i%10),"match":if path {json!({"path":{"within":"workcell"}})} else {json!({"arg":{"pointer":"/index","equals":i}})},"decide":"allow"})).collect::<Vec<_>>();
        let set = PolicySet::compile(
            &json!({}),
            &json!({"policy":["bench"]}),
            &[json!({"kind":"Policy","name":"bench","spec":{"rules":rules}})],
        )
        .unwrap();
        let tool = format!("Tool{}", hit % 10);
        let input = json!({"index":hit});
        let command = vec!["literal"; tokens].join(" ");
        let paths = Paths {
            targets: vec![Some("/work/a/b/c/d/e/f/g/h/i/file".into())],
            workcell: Some("/work".into()),
            ..Paths::default()
        };
        let mut ev = evidence();
        let mut samples = Vec::with_capacity(count);
        for i in 0..warmup + count {
            let start = Instant::now();
            let selected = set
                .select_with_paths(
                    &tool,
                    &input,
                    (tokens > 0).then_some(command.as_str()),
                    None,
                    path.then_some(&paths),
                )
                .unwrap();
            set.apply_start(&mut ev, selected);
            let outcome = decision::decide(
                black_box(&ev),
                &[],
                1_760_000_000_000,
                ExtensionRound::Final,
            );
            let elapsed = start.elapsed().as_nanos() as u64;
            let Outcome::Final(result) = black_box(outcome) else {
                panic!("unexpected extension")
            };
            assert_eq!(
                result.decision.as_str(),
                if hit == 50 { "deny" } else { "allow" }
            );
            if i >= warmup {
                samples.push(elapsed);
            }
        }
        println!(
            "{}",
            json!({"case":case,"unit":"ns","state":"warm","samples":samples,"warmup":warmup,"target_ms":1,"scope":"policy-selection-and-pure-decide; excludes storage and filesystem resolution","profile":if cfg!(debug_assertions){"development"}else{"release"}})
        );
    }
}
