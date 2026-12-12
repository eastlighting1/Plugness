use plugness_core::output_check::{
    Attempts, CommandResult, CommandSpec, Contract, Executor, Next, Verdict,
};
use serde_json::{Value, json};
struct Fake {
    calls: usize,
    code: Option<i32>,
}
impl Executor for Fake {
    fn run(&mut self, c: &CommandSpec) -> CommandResult {
        self.calls += 1;
        CommandResult {
            id: c.id.clone(),
            verdict: if self.code.is_some() {
                Verdict::Pass
            } else {
                Verdict::Error
            },
            exit_code: self.code,
            duration_ms: 1,
            stdout_sha256: "0".repeat(64),
            stderr_sha256: "0".repeat(64),
            reason: None,
        }
    }
}
fn contract(spec: Value) -> Contract {
    let n = plugness_ir::schema::normalize_spec("Check", "test", &spec, &Value::Null).unwrap();
    Contract::from_snapshot("test", &n.value).unwrap()
}
#[test]
fn schema_first_points_at_missing_fields_and_never_runs_commands() {
    let c = contract(
        json!({"schema":{"type":"object","required":["a/b","findings"]},"commands":[{"id":"verify","run":["checker"]}]}),
    );
    let mut executor = Fake {
        calls: 0,
        code: Some(0),
    };
    let r = c.evaluate(&json!({}), &mut executor);
    assert_eq!(r.verdict, Verdict::Fail);
    assert_eq!(r.pointers, vec!["/a~1b", "/findings"]);
    assert_eq!(executor.calls, 0);
    assert_eq!(
        c.evaluate_json(br#"{"findings":1,"findings":2}"#, &mut executor)
            .verdict,
        Verdict::Fail
    );
    assert_eq!(executor.calls, 0);
    assert_eq!(
        c.evaluate(&json!({"a/b":1,"findings":[]}), &mut executor)
            .verdict,
        Verdict::Pass
    );
    assert_eq!(executor.calls, 1);
}
#[test]
fn closed_schema_vocabulary_executes_nested_constraints() {
    let c = contract(
        json!({"schema":{"type":"object","additionalProperties":false,"properties":{"s":{"type":"string","minLength":2,"maxLength":3,"pattern":"^é"},"a":{"type":"array","prefixItems":[{"const":1}],"items":{"type":"boolean"},"minItems":2,"maxItems":3,"uniqueItems":true},"n":{"allOf":[{"minimum":1},{"maximum":3}],"not":{"const":2}},"v":{"oneOf":[{"type":"string"},{"type":"integer"}],"anyOf":[{"enum":["yes",1]},{"const":3}]}}}}),
    );
    let mut e = Fake {
        calls: 0,
        code: Some(0),
    };
    assert_eq!(
        c.evaluate(&json!({"s":"éx","a":[1,true],"n":3,"v":1}), &mut e)
            .verdict,
        Verdict::Pass
    );
    let r = c.evaluate(
        &json!({"s":"x","a":[2,true,true],"n":2,"v":false,"extra":1}),
        &mut e,
    );
    assert_eq!(r.verdict, Verdict::Fail);
    for p in ["/s", "/a", "/a/0", "/n", "/v", "/extra"] {
        assert!(r.pointers.contains(&p.into()), "{p}");
    }
}
#[test]
fn command_exit_and_errors_are_distinct_and_run_in_order() {
    let c = contract(
        json!({"commands":[{"id":"a","run":["checker"],"ok_exit":[3]},{"id":"b","run":["checker"],"ok_exit":[3]}]}),
    );
    let mut e = Fake {
        calls: 0,
        code: Some(3),
    };
    assert_eq!(c.evaluate(&json!({}), &mut e).verdict, Verdict::Pass);
    assert_eq!(e.calls, 2);
    e.code = Some(0);
    assert_eq!(c.evaluate(&json!({}), &mut e).verdict, Verdict::Fail);
    e.code = None;
    assert_eq!(c.evaluate(&json!({}), &mut e).verdict, Verdict::Error);
}
#[test]
fn repair_budget_and_checker_errors_never_mix() {
    let c = contract(json!({"schema":{},"retries":2}));
    let mut a = Attempts::new(&c);
    assert_eq!(a.observe(Verdict::Error), Next::RetryError);
    assert_eq!(a.observe(Verdict::Error), Next::AttachCheckError);
    assert_eq!(a.used_retries(), 0);
    assert_eq!(a.observe(Verdict::Fail), Next::Repair { used_retries: 1 });
    assert!(a.tighten(3).is_err());
    a.tighten(1).unwrap();
    assert_eq!(a.observe(Verdict::Fail), Next::Failed);
    let mut a = Attempts::new(&c);
    assert_eq!(a.observe(Verdict::Fail), Next::Repair { used_retries: 1 });
    assert_eq!(a.observe(Verdict::Fail), Next::Repair { used_retries: 2 });
    assert_eq!(a.observe(Verdict::Fail), Next::Failed);
}
#[test]
fn unavailable_extensions_cannot_be_accepted() {
    let c = contract(json!({"schema":{},"extensions":["future-check"]}));
    let r = c.evaluate(
        &json!({}),
        &mut Fake {
            calls: 0,
            code: Some(0),
        },
    );
    assert_eq!(r.verdict, Verdict::Error);
}
#[test]
fn json_schema_numeric_equality_and_report_bounds() {
    let mut e = Fake {
        calls: 0,
        code: Some(0),
    };
    let c = contract(json!({"schema":{"const":{"n":1}}}));
    assert_eq!(c.evaluate(&json!({"n":1.0}), &mut e).verdict, Verdict::Pass);
    let c = contract(json!({"schema":{"uniqueItems":true}}));
    assert_eq!(c.evaluate(&json!([1, 1.0]), &mut e).verdict, Verdict::Fail);
    assert_eq!(
        c.evaluate(&json!("x".repeat(1024 * 1024 + 1)), &mut e)
            .verdict,
        Verdict::Fail
    );
}
