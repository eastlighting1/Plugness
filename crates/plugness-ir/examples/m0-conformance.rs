//! Test-only JSON adapter for shared corpus runners; not the product CLI/API.
use plugness_ir::{canonical, schema};
use serde_json::{Value, json};
use std::io::{self, Read};
#[path = "support/decision_vectors.rs"]
mod decision_vectors;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    io::stdin().take(1_048_577).read_to_string(&mut input)?;
    if input.len() > 1_048_576 {
        return Err("fixture exceeds limit".into());
    }
    let fixture: Value = serde_json::from_str(&input)?;
    if fixture["schema"] != 1 {
        return Err("unsupported fixture schema".into());
    }
    let result = match fixture["operation"].as_str().unwrap_or("canonical") {
        "canonical" => {
            let value = fixture.get("input").ok_or("missing input")?;
            json!({"canonical":String::from_utf8(canonical::to_vec(value)?)?, "sha256":canonical::hash(value)?})
        }
        "decision_gates" => decision_vectors::evaluate(&fixture["input"])?,
        "normalize_spec" => {
            let kind = fixture["kind"].as_str().ok_or("missing kind")?;
            let name = fixture["name"].as_str().ok_or("missing name")?;
            let spec = fixture.get("spec").ok_or("missing spec")?;
            let project = fixture.get("project").ok_or("missing project")?;
            match schema::normalize_spec(kind, name, spec, project) {
                Ok(value) => json!({"value":value.value}),
                Err(schema::NormalizeError::Invalid(errors)) => {
                    json!({"diagnostics":errors.iter().map(|error|json!({"code":error.code,"key_path":error.key_path})).collect::<Vec<_>>()})
                }
                Err(schema::NormalizeError::Unsupported(_)) => {
                    return Err("unsupported resource kind".into());
                }
            }
        }
        _ => return Err("unsupported fixture operation".into()),
    };
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
