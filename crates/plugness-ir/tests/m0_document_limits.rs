//! IR-03/04/12 count boundaries on otherwise valid direct-IR documents.
use plugness_ir::document::{StructuralError, parse, schema_errors};
use serde_json::{Value, json};

fn document() -> Value {
    json!({
        "irVersion":"plugness.dev/ir/v1alpha1",
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},
        "inputs":[],
        "resources":[{"kind":"Project","name":"demo","spec":{
            "domains":[{"id":"default"}],
            "classes":{"standard":{"model":"m","max_turns":20}}
        }}]
    })
}

fn through_bytes(value: &Value) -> Vec<StructuralError> {
    let bytes = serde_json::to_vec(value).unwrap();
    schema_errors(&parse(&bytes).unwrap())
}

#[test]
fn exactly_2048_resources_are_valid_and_one_more_has_only_resource_limit_error() {
    let mut value = document();
    let resources = value["resources"].as_array_mut().unwrap();
    // Literal Annex B bound is independent of the implementation's constant.
    resources.extend((0..2047).map(|index| {
        json!({"kind":"Cache","name":format!("cache-{index:04}"),
            "spec":{"task_types":["review"]}})
    }));
    assert_eq!(resources.len(), 2048);
    assert_eq!(through_bytes(&value), vec![]);
    value["resources"].as_array_mut().unwrap().push(json!({
        "kind":"Cache","name":"cache-2047","spec":{"task_types":["review"]}
    }));
    assert_eq!(
        through_bytes(&value),
        vec![StructuralError {
            code: "PLG-3003",
            path: "resources".into()
        }]
    );
}

#[test]
fn exactly_4096_unique_sorted_inputs_are_valid_and_one_more_has_only_input_limit_error() {
    let mut value = document();
    value["inputs"] = Value::Array((0..4096).map(|index| {
        json!({"path":format!("inputs/file-{index:04}.json"),"sha256":"b".repeat(64)})
    }).collect());
    assert_eq!(through_bytes(&value), vec![]);
    value["inputs"].as_array_mut().unwrap().push(json!({
        "path":"inputs/file-4096.json","sha256":"b".repeat(64)
    }));
    assert_eq!(
        through_bytes(&value),
        vec![StructuralError {
            code: "PLG-3003",
            path: "inputs".into()
        }]
    );
}
