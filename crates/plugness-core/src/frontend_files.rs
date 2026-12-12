//! File-producing optional FEP results. Validation does not authorize writes;
//! callers still enforce destination containment and overwrite policy.
use plugness_types::ProjectPath;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy)]
pub enum Operation {
    Init,
    Format,
    Migrate,
    PackEject,
    Export,
}
impl Operation {
    pub fn method(self) -> &'static str {
        match self {
            Self::Init => "init",
            Self::Format => "fmt",
            Self::Migrate => "migrate",
            Self::PackEject => "packs.eject",
            Self::Export => "export",
        }
    }
}
#[derive(Debug)]
pub struct File {
    pub path: ProjectPath,
    /// None only for an unchanged formatting result.
    pub content: Option<String>,
    pub summary: Option<String>,
}
#[derive(Debug)]
pub struct ResultFiles {
    pub files: Vec<File>,
    pub diagnostics: Vec<Value>,
}

pub fn parse(
    operation: Operation,
    result: &Value,
    frontend: &str,
) -> Result<ResultFiles, &'static str> {
    let key = match operation {
        Operation::Format => "changes",
        Operation::Migrate => "plan",
        _ => "files",
    };
    let items = result
        .get(key)
        .and_then(Value::as_array)
        .ok_or("file result array missing")?;
    let mut paths = BTreeSet::new();
    let mut files = Vec::new();
    for item in items {
        let path: ProjectPath = item
            .get("path")
            .and_then(Value::as_str)
            .ok_or("file path missing")?
            .parse()
            .map_err(|_| "invalid file path")?;
        if path.as_str() == "." || !paths.insert(path.as_str().to_owned()) {
            return Err("duplicate or nonfile output path");
        }
        let content = item.get("content").ok_or("file content missing")?;
        let content = if matches!(operation, Operation::Format)
            && item.get("changed").and_then(Value::as_bool) == Some(false)
        {
            if !content.is_null() {
                return Err("unchanged file content must be null");
            }
            None
        } else {
            if matches!(operation, Operation::Format)
                && item.get("changed").and_then(Value::as_bool) != Some(true)
            {
                return Err("format changed flag missing");
            }
            Some(
                content
                    .as_str()
                    .ok_or("file content must be a string")?
                    .to_owned(),
            )
        };
        let summary = if matches!(operation, Operation::Migrate) {
            Some(
                item.get("summary")
                    .and_then(Value::as_str)
                    .ok_or("migration summary missing")?
                    .to_owned(),
            )
        } else {
            None
        };
        files.push(File {
            path,
            content,
            summary,
        });
    }
    let diagnostics = if matches!(
        operation,
        Operation::Format | Operation::Migrate | Operation::Export
    ) {
        crate::frontend_result::diagnostics(
            result
                .get("diagnostics")
                .ok_or("file diagnostics missing")?,
            frontend,
        )?
    } else {
        Vec::new()
    };
    Ok(ResultFiles { files, diagnostics })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn file_plans_enforce_paths_content_flags_and_diagnostics() {
        for operation in [Operation::Init, Operation::PackEject, Operation::Export] {
            let value = json!({"files":[{"path":"config.yaml","content":""}],"diagnostics":[]});
            assert_eq!(
                parse(operation, &value, "yaml").unwrap().files[0]
                    .content
                    .as_deref(),
                Some("")
            );
            for path in ["../escape", "/absolute", "."] {
                let mut bad = value.clone();
                bad["files"][0]["path"] = json!(path);
                assert!(parse(operation, &bad, "yaml").is_err());
            }
            let mut duplicate = value.clone();
            duplicate["files"]
                .as_array_mut()
                .unwrap()
                .push(value["files"][0].clone());
            assert!(parse(operation, &duplicate, "yaml").is_err());
        }
        for (changed, content, valid) in [
            (json!(true), json!("new"), true),
            (json!(false), Value::Null, true),
            (json!(true), Value::Null, false),
            (json!(false), json!("new"), false),
            (Value::Null, Value::Null, false),
        ] {
            assert_eq!(parse(Operation::Format, &json!({"changes":[{"path":"config.yaml","changed":changed,"content":content}],"diagnostics":[]}), "yaml").is_ok(), valid);
        }
        let plan = json!({"plan":[{"path":"config.yaml","content":"new","summary":"upgrade"}],"diagnostics":[]});
        assert_eq!(
            parse(Operation::Migrate, &plan, "yaml").unwrap().files[0]
                .summary
                .as_deref(),
            Some("upgrade")
        );
        assert!(parse(Operation::Export, &json!({"files":[]}), "yaml").is_err());
    }
}
