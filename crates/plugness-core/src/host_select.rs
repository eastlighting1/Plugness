//! Which host runs a Blueprint when nobody names one: the model of its Class
//! belongs to one vendor. Both launchers share this rule.
use serde_json::Value;

/// The vendor of a model name. An unknown name decides nothing.
pub fn for_model(model: &str) -> Option<&'static str> {
    let model = model.to_ascii_lowercase();
    let name = model.rsplit('/').next().unwrap_or(&model);
    let starts = |names: &[&str]| names.iter().any(|n| name.starts_with(n));
    if starts(&["claude", "haiku", "sonnet", "opus", "fable"]) {
        Some("claude")
    } else if starts(&["gpt", "codex", "o1", "o3", "o4"]) {
        Some("codex")
    } else {
        None
    }
}
pub fn for_blueprint(document: &Value, blueprint: &str) -> Option<&'static str> {
    let resources = document["resources"].as_array()?;
    let spec = |kind: &str, name: Option<&str>| {
        resources
            .iter()
            .find(|r| r["kind"] == kind && name.is_none_or(|n| r["name"] == n))
            .map(|r| &r["spec"])
    };
    let class = spec("Blueprint", Some(blueprint))?["class"]
        .as_str()
        .unwrap_or("standard");
    for_model(spec("Project", None)?["classes"][class]["model"].as_str()?)
}
pub struct Source<'a> {
    pub root: &'a std::path::Path,
    pub bundle: &'a std::path::Path,
    pub directories: &'a [std::path::PathBuf],
    pub domain: &'a str,
    pub blueprint: Option<&'a str>,
    pub set: &'a [String],
    pub direct_ir: Option<&'a plugness_types::ProjectPath>,
    pub golden: Option<&'a str>,
}
/// Reads the configuration of a run that names no host. Nothing is published,
/// and a configuration that is not accepted decides nothing: the run itself
/// then reports what is wrong with it.
pub fn for_run(source: &Source<'_>) -> Option<&'static str> {
    if let Some(id) = source.golden {
        let image = crate::config_golden::image(
            &crate::config_golden::Context {
                root: source.root,
                bundle: source.bundle,
                directories: source.directories,
            },
            id,
        )
        .ok()?;
        return for_document(&image.value["ir"], source.blueprint);
    }
    let (tools, extractors) = crate::manifest_load::authoring(source.bundle).ok()??;
    let checked = crate::config_publish::check(
        crate::config_load::Request {
            project_root: source.root,
            source: crate::config_load::Source::Frontend {
                explicit: None,
                lock_path: &source.bundle.join("frontends.lock"),
                search_directories: source.directories,
                reproduce: false,
            },
            core_version: env!("CARGO_PKG_VERSION"),
            compile_options: serde_json::json!({"selector":{"domain":source.domain,"blueprint":source.blueprint},"args":{"set":source.set}}),
            limits: Default::default(),
            max_source_bytes: plugness_ir::document::MAX_IR_BYTES as u64,
        }
        .with_ir(source.direct_ir),
        &tools,
        &Default::default(),
        Some(&extractors),
        crate::extension_code::Limits {
            max_entries: 10000,
            max_bytes: 64 * 1024 * 1024,
        },
        |_, bytes| std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0),
    )
    .ok()?;
    match checked {
        crate::config_publish::Check::Ready(checked) => {
            for_document(checked.document(), source.blueprint)
        }
        _ => None,
    }
}
fn for_document(document: &Value, blueprint: Option<&str>) -> Option<&'static str> {
    let name = match blueprint {
        Some(name) => name,
        None => document["resources"]
            .as_array()?
            .iter()
            .find(|r| r["kind"] == "Blueprint")?["name"]
            .as_str()?,
    };
    for_blueprint(document, name)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn the_class_model_names_the_host() {
        let document = json!({"resources":[
            {"kind":"Project","name":"p","spec":{"classes":{"lead":{"model":"claude-opus-5-5"},"worker":{"model":"gpt-6.2-sol"},"standard":{"model":"local-model"}}}},
            {"kind":"Blueprint","name":"main","spec":{"class":"lead"}},
            {"kind":"Blueprint","name":"sub","spec":{"class":"worker"}},
            {"kind":"Blueprint","name":"other","spec":{}}]});
        assert_eq!(for_blueprint(&document, "main"), Some("claude"));
        assert_eq!(for_blueprint(&document, "sub"), Some("codex"));
        assert_eq!(for_blueprint(&document, "other"), None);
        assert_eq!(for_blueprint(&document, "missing"), None);
        assert_eq!(for_model("haiku"), Some("claude"));
        assert_eq!(for_model("openai/gpt-6.2-sol"), Some("codex"));
    }
}
