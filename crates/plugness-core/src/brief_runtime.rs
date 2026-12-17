//! Core-owned Brief resolution, pure rendering and immutable session material.
pub(crate) use plugness_ir::brief_render::valid_task_id;
pub use plugness_ir::brief_render::{RenderError, render};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};
#[derive(Debug)]
pub struct Error {
    pub code: &'static str,
    pub key_path: String,
}
impl Error {
    pub fn message(&self) -> String {
        let what = match (self.code, self.key_path.as_str()) {
            ("PLG-1001", _) => "the Brief file cannot be read",
            ("PLG-1002", _) => "the Brief file is not a regular file",
            ("PLG-3107", "brief_file") => {
                "the file is not a Brief. Write `apiVersion: plugness/v1alpha1`, `kind: Brief`, and a `spec` with `from` (the name of a Brief template) and `values`"
            }
            ("PLG-3114", "spec.from") => {
                "`spec.from` is missing. Name the Brief template that this file fills in"
            }
            ("PLG-4003", _) => "`spec.from` does not name a Brief template of this configuration",
            ("PLG-3106", _) => "`spec.values` is missing or has a value of the wrong type",
            ("PLG-3105", _) => "a required value is missing",
            _ => "the Brief is not valid",
        };
        format!("{}: {} ({})", self.code, what, self.key_path)
    }
}
fn error(code: &'static str, key: impl Into<String>) -> Error {
    Error {
        code,
        key_path: key.into(),
    }
}
pub struct RenderedBrief {
    pub text: String,
    pub values: Map<String, Value>,
    pub template_hash: String,
    pub fingerprint_brief_hash: String,
    template_name: plugness_types::Name,
    template_spec: Value,
}
impl RenderedBrief {
    pub fn template_name(&self) -> &str {
        self.template_name.as_str()
    }
    /// Resolve a symbolic HEAD once, before session fingerprint/publication.
    /// The trusted caller obtains this commit from Git, not from Agent output.
    pub fn resolve_base_commit(&mut self, commit: &str) -> Result<(), Error> {
        if commit.len() != 40
            || !commit
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err(error("PLG-3107", "base_commit"));
        }
        let old = self.values["base_commit"]
            .as_str()
            .ok_or_else(|| error("PLG-3107", "base_commit"))?;
        if old != "HEAD" && !old.eq_ignore_ascii_case(commit) {
            return Err(error("PLG-9023", "base_commit"));
        }
        let mut values = self.values.clone();
        values.insert("base_commit".into(), Value::String(commit.into()));
        let required = self.template_spec["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>();
        let optional = self.template_spec["optional"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>();
        let text = render(
            self.template_spec["template"].as_str().unwrap(),
            &required,
            &optional,
            &values,
        )
        .map_err(|e| error(e.code, e.key_path))?;
        let hash = plugness_ir::fingerprint::brief_hash(
            &self.template_name,
            self.template_spec.as_object().unwrap(),
            &values,
        )
        .map_err(|_| error("PLG-3107", "values"))?;
        self.text = text;
        self.values = values;
        self.fingerprint_brief_hash = hash;
        Ok(())
    }
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn schema(spec: &Value) -> Result<(), Error> {
    let errors = plugness_ir::schema::validate_spec("Brief", "runtime", spec)
        .map_err(|_| error("PLG-3107", "spec"))?;
    if let Some(e) = errors.first() {
        return Err(error(e.code, e.key_path.clone()));
    }
    Ok(())
}
fn find<'a>(ir: &'a Value, name: &str) -> Result<&'a Value, Error> {
    ir["resources"]
        .as_array()
        .and_then(|a| a.iter().find(|r| r["kind"] == "Brief" && r["name"] == name))
        .map(|r| &r["spec"])
        .ok_or_else(|| error("PLG-4003", "spec.from"))
}
/// The core template of a delegated task. Its name cannot clash with a project
/// Brief, because the document that carries it holds no project resource.
const CONTRACT_TEMPLATE: &str = "{{#if task_type}}# Task type\n{{task_type}}\n{{/if}}# Task {{task_id}}\n# Goal\n{{goal}}\n# Done criteria\n{{#each done_criteria}}- {{this}}\n{{/each}}# Base commit\n{{base_commit}}\n# Inputs\n{{inputs}}\n# Scope\n{{scope}}\n";
pub const CONTRACT_BRIEF: &str = "plugness-contract";
/// What a stored contract says about its Brief. A task that began with a
/// project Brief keeps that template; a delegated one uses the core template.
/// The result is a document for `resolve`, whose instance is `CONTRACT_BRIEF`.
pub fn from_contract(ir: &Value, task: &str, body: &Value) -> Result<Value, Error> {
    let brief = |from: &str, template: &Value, values: Value| {
        json!({"resources":[{"kind":"Brief","name":from,"spec":template},
            {"kind":"Brief","name":CONTRACT_BRIEF,"spec":{"from":from,"values":values}}]})
    };
    if let Some(from) = body["brief"]["from"].as_str() {
        let mut values = body["brief"]["values"].clone();
        values["task_id"] = json!(task);
        return Ok(brief(from, find(ir, from)?, values));
    }
    let text = |key: &str| match &body[key] {
        Value::Null => json!("none"),
        Value::String(s) => json!(s),
        other => json!(other.to_string()),
    };
    let mut values = json!({"task_id":task,"goal":body["goal"],"done_criteria":body["done_criteria"],
        "base_commit":body["base_commit"].as_str().unwrap_or("HEAD"),"inputs":text("inputs"),"scope":text("scope")});
    if let Some(kind) = body["task_type"].as_str() {
        values["task_type"] = json!(kind);
    }
    let template = json!({"template":CONTRACT_TEMPLATE,
        "required":["task_id","goal","done_criteria","base_commit","inputs","scope"],
        "optional":["task_type"],"types":{"done_criteria":"list"}});
    Ok(brief("delegation", &template, values))
}
/// A runtime file is explicit external input, never a frontend include. Decode
/// one bounded YAML document without aliases/tags; validate the same Brief form.
pub fn resolve(
    ir: &Value,
    brief_name: &str,
    brief_file: Option<&Path>,
) -> Result<RenderedBrief, Error> {
    let file_value;
    let instance = if let Some(path) = brief_file {
        let metadata = fs::symlink_metadata(path).map_err(|_| error("PLG-1001", "brief_file"))?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(error("PLG-1002", "brief_file"));
        }
        let file = fs::File::open(path).map_err(|_| error("PLG-1001", "brief_file"))?;
        let mut bytes = Vec::new();
        file.take(1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| error("PLG-1001", "brief_file"))?;
        file_value =
            crate::manifest_yaml::decode(&bytes).map_err(|_| error("PLG-3107", "brief_file"))?;
        if file_value["kind"] != "Brief" || file_value["apiVersion"] != "plugness/v1alpha1" {
            return Err(error("PLG-3107", "brief_file"));
        }
        &file_value["spec"]
    } else {
        find(ir, brief_name)?
    };
    schema(instance)?;
    let from = instance["from"]
        .as_str()
        .ok_or_else(|| error("PLG-3114", "spec.from"))?;
    let template = find(ir, from)?;
    schema(template)?;
    if template.get("template").is_none() {
        return Err(error("PLG-4003", "spec.from"));
    }
    let normalized = plugness_ir::schema::normalize_spec("Brief", from, template, &json!({}))
        .map_err(|_| error("PLG-3107", "spec.template"))?
        .value;
    let required: Vec<_> = normalized["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let optional: Vec<_> = normalized["optional"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let values = instance["values"]
        .as_object()
        .ok_or_else(|| error("PLG-3106", "spec.values"))?;
    for name in &required {
        if !values.contains_key(*name) {
            return Err(error("PLG-3105", *name));
        }
    }
    for (name, value) in values {
        if !required.contains(&name.as_str()) && !optional.contains(&name.as_str()) {
            return Err(error("PLG-3104", format!("spec.values.{name}")));
        }
        let kind = normalized["types"][name].as_str().unwrap_or("string");
        let valid = match kind {
            "string" => value.is_string(),
            "integer" => value.is_i64() || value.is_u64(),
            "boolean" => value.is_boolean(),
            "list" => value
                .as_array()
                .is_some_and(|a| a.iter().all(Value::is_string)),
            _ => false,
        };
        if !valid {
            return Err(error("PLG-3106", format!("spec.values.{name}")));
        }
        let standard = match name.as_str() {
            "task_id" => value.as_str().is_some_and(valid_task_id),
            "goal" => value.as_str().is_some_and(|s| !s.is_empty()),
            "done_criteria" => value.as_array().is_some_and(|a| {
                !a.is_empty() && a.iter().all(|v| v.as_str().is_some_and(|s| !s.is_empty()))
            }),
            "base_commit" => value.as_str().is_some_and(|s| {
                matches!(s, "HEAD" | "none")
                    || (matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()))
            }),
            _ => true,
        };
        if !standard {
            return Err(error("PLG-3107", format!("spec.values.{name}")));
        }
    }
    let source = normalized["template"].as_str().unwrap();
    for name in plugness_ir::schema::brief_variables(source)
        .map_err(|_| error("PLG-3107", "spec.template"))?
    {
        if name != "this"
            && !required.contains(&name.as_str())
            && !optional.contains(&name.as_str())
        {
            return Err(error("CHK-6017", "spec.template"));
        }
    }
    let text =
        render(source, &required, &optional, values).map_err(|e| error(e.code, e.key_path))?;
    let template_name = from
        .parse::<plugness_types::Name>()
        .map_err(|_| error("PLG-3107", "spec.from"))?;
    let template_hash = format!(
        "sha256:{}",
        plugness_ir::canonical::hash(&json!({"kind":"Brief","name":from,"spec":normalized}))
            .map_err(|_| error("PLG-3107", "spec"))?
    );
    let fingerprint_brief_hash = plugness_ir::fingerprint::brief_hash(
        &template_name,
        normalized.as_object().unwrap(),
        values,
    )
    .map_err(|_| error("PLG-3107", "spec.values"))?;
    Ok(RenderedBrief {
        text,
        values: values.clone(),
        template_hash,
        fingerprint_brief_hash,
        template_name,
        template_spec: normalized,
    })
}
/// Materialize before publishing session.json. Caller records this returned
/// rendered-file hash in session.json, distinct from fingerprint_brief_hash.
pub fn persist(root: &Path, session_id: &str, brief: &RenderedBrief) -> Result<String, Error> {
    let root = root
        .canonicalize()
        .map_err(|_| error("PLG-1002", "session"))?;
    if session_id.is_empty()
        || !session_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(error("PLG-3107", "session_id"));
    }
    let relative = format!(".plugness/state/sessions/{session_id}");
    crate::private_state::directory(&root, &relative).map_err(|_| error("PLG-1002", "session"))?;
    let directory = root.join(relative);
    for (name, bytes) in [
        ("brief.md", brief.text.as_bytes().to_vec()),
        (
            "brief.values.json",
            plugness_ir::canonical::to_vec(&json!(brief.values))
                .map_err(|_| error("PLG-3107", "values"))?,
        ),
    ] {
        let path = directory.join(name);
        let relative: plugness_types::ProjectPath =
            format!(".plugness/state/sessions/{session_id}/{name}")
                .parse()
                .map_err(|_| error("PLG-1004", name))?;
        match crate::apply_backup::observe(&root, &relative, 1024 * 1024)
            .map_err(|_| error("PLG-1004", name))?
        {
            Some(existing) if existing == bytes => (),
            Some(_) => return Err(error("PLG-1004", name)),
            None => crate::private_state::write(&path, &bytes, false)
                .map_err(|_| error("PLG-1004", name))?,
        }
        let mut permissions = fs::metadata(&path)
            .map_err(|_| error("PLG-1004", name))?
            .permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).map_err(|_| error("PLG-1004", name))?;
    }
    Ok(hash(brief.text.as_bytes()))
}
