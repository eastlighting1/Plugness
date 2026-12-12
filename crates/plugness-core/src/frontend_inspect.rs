//! Read-only optional FEP result contracts. This validates wire shapes, not
//! schema semantics, pack content hashes or SPARQL execution correctness.
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy)]
pub enum Operation {
    Schema,
    Explain,
    PacksList,
    PacksShow,
    Query,
}
impl Operation {
    pub fn method(self) -> &'static str {
        match self {
            Self::Schema => "schema",
            Self::Explain => "explain",
            Self::PacksList => "packs.list",
            Self::PacksShow => "packs.show",
            Self::Query => "query",
        }
    }
}
fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, &'static str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or("required string missing")
}
fn array<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, &'static str> {
    value
        .get(key)
        .and_then(Value::as_array)
        .ok_or("required array missing")
}
fn pack(value: &Value) -> Result<(&str, u64), &'static str> {
    let name = string(value, "name")?;
    let version = value
        .get("version")
        .and_then(Value::as_u64)
        .filter(|v| *v > 0 && *v <= 9_007_199_254_740_991)
        .ok_or("invalid pack version")?;
    string(value, "contentSha256")?
        .parse::<plugness_types::Sha256>()
        .map_err(|_| "invalid pack hash")?;
    Ok((name, version))
}

pub fn parse(
    operation: Operation,
    params: &Value,
    result: &Value,
    frontend: &str,
) -> Result<Value, &'static str> {
    if !result.is_object() {
        return Err("result must be an object");
    }
    let mut validated = result.clone();
    match operation {
        Operation::Schema => {
            let mut files = BTreeSet::new();
            for item in array(result, "schemas")? {
                string(item, "kind")?;
                let path: plugness_types::ProjectPath = string(item, "file")?
                    .parse()
                    .map_err(|_| "invalid schema file")?;
                if path.as_str() == "." || !files.insert(path.as_str().to_owned()) {
                    return Err("duplicate or nonfile schema path");
                }
                if !item.get("schema").is_some_and(Value::is_object) {
                    return Err("schema must be an object");
                }
            }
        }
        Operation::Explain => {
            if string(result, "code")? != string(params, "code")? {
                return Err("explain code differs from request");
            }
            for key in ["cause", "resolution", "example"] {
                string(result, key)?;
            }
        }
        Operation::PacksList => {
            let mut identities = BTreeSet::new();
            for item in array(result, "packs")? {
                if !identities.insert(pack(item)?) {
                    return Err("duplicate pack identity");
                }
                string(item, "description")?;
            }
        }
        Operation::PacksShow => {
            let (name, version) = pack(result)?;
            if name != string(params, "name")?
                || params
                    .get("version")
                    .is_some_and(|v| v.as_u64() != Some(version))
            {
                return Err("pack identity differs from request");
            }
            crate::frontend_files::parse(crate::frontend_files::Operation::Init, result, frontend)?;
        }
        Operation::Query => {
            let variables = array(result, "variables")?;
            let mut names = BTreeSet::new();
            for variable in variables {
                let name = variable.as_str().ok_or("query variable must be a string")?;
                if !names.insert(name) {
                    return Err("duplicate query variable");
                }
            }
            let rows = array(result, "rows")?;
            let boolean = result.get("boolean").ok_or("query boolean missing")?;
            if !(boolean.is_null() || boolean.is_boolean()) {
                return Err("query boolean must be bool or null");
            }
            if boolean.is_boolean() && (!variables.is_empty() || !rows.is_empty()) {
                return Err("ASK result must have no variables or rows");
            }
            let limit = match params.get("limit") {
                None => 1000,
                Some(value) => value
                    .as_u64()
                    .filter(|limit| (1..=10000).contains(limit))
                    .ok_or("invalid query limit")?,
            };
            if rows.len() as u64 > limit {
                return Err("query row limit exceeded");
            }
            if !result.get("truncated").is_some_and(Value::is_boolean) {
                return Err("query truncated flag missing");
            }
            for row in rows {
                for (variable, term) in row.as_object().ok_or("query row must be an object")? {
                    if !names.contains(variable.as_str()) {
                        return Err("undeclared query variable");
                    }
                    if !["iri", "literal", "bnode"].contains(&string(term, "type")?) {
                        return Err("invalid query term type");
                    }
                    string(term, "value")?;
                    for key in ["datatype", "lang"] {
                        if !term.get(key).is_some_and(|v| v.is_null() || v.is_string()) {
                            return Err("query term nullable field missing or invalid");
                        }
                    }
                }
            }
            validated["diagnostics"] = Value::Array(crate::frontend_result::diagnostics(
                result
                    .get("diagnostics")
                    .ok_or("query diagnostics missing")?,
                frontend,
            )?);
        }
    }
    Ok(validated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn query_checks_nullable_fields_variables_and_row_limits() {
        let result = json!({"variables":["x"],"rows":[{"x":{"type":"iri","value":"urn:x","datatype":null,"lang":null}}],"boolean":null,"truncated":false,"diagnostics":[]});
        assert!(parse(Operation::Query, &json!({}), &result, "onto").is_ok());
        for (key, value) in [
            ("boolean", json!(true)),
            ("variables", json!(["y"])),
            ("variables", json!(["x", "x"])),
            ("truncated", Value::Null),
        ] {
            let mut bad = result.clone();
            bad[key] = value;
            assert!(parse(Operation::Query, &json!({}), &bad, "onto").is_err());
        }
        let mut bad = result.clone();
        bad["rows"][0]["x"].as_object_mut().unwrap().remove("lang");
        assert!(parse(Operation::Query, &json!({}), &bad, "onto").is_err());
        let mut too_many = result.clone();
        too_many["rows"]
            .as_array_mut()
            .unwrap()
            .push(result["rows"][0].clone());
        assert!(parse(Operation::Query, &json!({"limit":1}), &too_many, "onto").is_err());
        assert!(parse(Operation::Query,&json!({}),&json!({"variables":[],"rows":[],"boolean":false,"truncated":false,"diagnostics":[]}),"onto").is_ok());
    }
    #[test]
    fn inspection_checks_paths_identity_and_required_fields() {
        let schema = json!({"schemas":[{"kind":"Project","file":"project.json","schema":{}}]});
        assert!(parse(Operation::Schema, &json!({}), &schema, "yaml").is_ok());
        let mut bad = schema.clone();
        bad["schemas"][0]["file"] = json!("../escape");
        assert!(parse(Operation::Schema, &json!({}), &bad, "yaml").is_err());
        let explain = json!({"code":"PLG-3104","cause":"unknown","resolution":"fix","example":""});
        assert!(
            parse(
                Operation::Explain,
                &json!({"code":"PLG-3104"}),
                &explain,
                "yaml"
            )
            .is_ok()
        );
        assert!(
            parse(
                Operation::Explain,
                &json!({"code":"PLG-3105"}),
                &explain,
                "yaml"
            )
            .is_err()
        );
        let pack = json!({"name":"starter","version":1,"contentSha256":"a".repeat(64),"description":"starter","files":[]});
        assert!(
            parse(
                Operation::PacksList,
                &json!({}),
                &json!({"packs":[pack.clone()]}),
                "yaml"
            )
            .is_ok()
        );
        assert!(
            parse(
                Operation::PacksShow,
                &json!({"name":"starter"}),
                &pack,
                "yaml"
            )
            .is_ok()
        );
        assert!(
            parse(
                Operation::PacksShow,
                &json!({"name":"starter","version":2}),
                &pack,
                "yaml"
            )
            .is_err()
        );
    }
}
