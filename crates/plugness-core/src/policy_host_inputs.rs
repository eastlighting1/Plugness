//! Explicit manifest input bindings to Policy conditions. No guessed fields.
use crate::{
    manifest_document::Manifest,
    policy_path_context::{self, Roots},
};
use plugness_ir::{
    input_extractors::{Extracted, Extraction, Matcher, UnknownReason},
    policy_set::{Inputs, PolicySet, Selection},
};
use serde_json::Value;
use std::path::PathBuf;

pub fn select(
    set: &PolicySet,
    manifest: &Manifest,
    port: &plugness_ir::tool_port::Port,
    roots: &Roots<'_>,
    tool: &str,
    input: &Value,
) -> Result<Selection, &'static str> {
    if !port.contains(tool)
        || (!manifest.profile.tools.contains(tool)
            && crate::manifest_document::core_tool_metadata(tool).is_none())
    {
        return Err("not_in_port");
    }
    let mut construct = None;
    let argv = match manifest.extractors.extract(tool, Matcher::Argv, input) {
        Extraction::Known(Extracted::Argv(argv)) => Some(argv),
        Extraction::UnsupportedCommand(reason) => {
            construct = Some(reason);
            None
        }
        Extraction::Unknown(UnknownReason::NoExtractor) => None,
        _ => return Err("invalid_extracted_argv"),
    };
    let url = match manifest.extractors.extract(tool, Matcher::Url, input) {
        Extraction::Known(Extracted::Url(url)) => Some(url),
        Extraction::Unknown(UnknownReason::NoExtractor) => None,
        _ => return Err("invalid_extracted_url"),
    };
    let paths: Option<Vec<PathBuf>> = match manifest.extractors.extract(tool, Matcher::Path, input)
    {
        Extraction::Known(Extracted::Path(path)) => Some(vec![path.into()]),
        Extraction::Known(Extracted::Paths(paths)) => {
            Some(paths.into_iter().map(PathBuf::from).collect())
        }
        Extraction::Unknown(UnknownReason::NoExtractor) => None,
        _ => return Err("invalid_extracted_paths"),
    };
    let observed = policy_path_context::observe(set, roots, paths.as_deref());
    set.select_extracted(
        tool,
        input,
        &Inputs {
            argv: argv.as_deref(),
            url: url.as_deref(),
            paths: Some(&observed),
            unsupported_construct: construct,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-host-inputs-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn manifest(bindings: Value) -> Manifest {
        Manifest::from_value(&json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"test","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Tool"],"instruction_limit":100},"input_extractors":bindings,"payload_fields":{},"controlled_options":[]})).unwrap()
    }
    fn policy(condition: Value) -> PolicySet {
        PolicySet::compile(&json!({}),&json!({"policy":["p"]}),&[json!({"kind":"Policy","name":"p","spec":{"rules":[{"id":"r","tool":"Tool","match":condition,"decide":"allow"}]}})]).unwrap()
    }
    fn port(tools: Value) -> plugness_ir::tool_port::Port {
        plugness_ir::tool_port::Port::compile(
            &json!({}),
            &json!({"instructions":"test","tools":tools,"shield":[]}),
            plugness_ir::tool_exposure::Session {
                role: plugness_ir::tool_exposure::Role::Main,
                task_bound: false,
            },
        )
        .unwrap()
    }
    #[test]
    fn declared_nested_fields_feed_argv_url_and_all_path_conditions() {
        let root = Root::new();
        let roots = Roots {
            project: &root.0,
            cwd: &root.0,
            workcell: &root.0,
            shared: None,
        };
        let manifest = manifest(json!([
            {"tool":"Tool","matcher":"argv","pointer":"/declared/command","format":"posix_command"},
            {"tool":"Tool","matcher":"path","pointer":"/declared/targets","format":"paths"},
            {"tool":"Tool","matcher":"url","pointer":"/declared/url"}
        ]));
        let set = policy(
            json!({"all":[{"argv":["git","status"]},{"path":{"within":"workcell"}},{"url":{"host":{"equals":"example.com"}}}]}),
        );
        let mut input = json!({"command":"untrusted guessed field","declared":{"command":"git status","targets":["new1","new2"],"url":"https://EXAMPLE.com/"}});
        assert_eq!(
            select(
                &set,
                &manifest,
                &port(json!(["Tool"])),
                &roots,
                "Tool",
                &input
            )
            .unwrap()
            .matched
            .unwrap()
            .id,
            "p/r"
        );
        input["declared"]["targets"] = json!(["new1", "../outside"]);
        assert!(
            select(
                &set,
                &manifest,
                &port(json!(["Tool"])),
                &roots,
                "Tool",
                &input
            )
            .unwrap()
            .matched
            .is_none()
        );
        assert_eq!(
            select(
                &set,
                &manifest,
                &port(json!(["Tool"])),
                &roots,
                "tool",
                &input
            )
            .err(),
            Some("not_in_port")
        );
        input["declared"]["targets"] = json!([1]);
        assert_eq!(
            select(&set, &manifest, &port(json!([])), &roots, "Tool", &input).err(),
            Some("not_in_port")
        );
        assert_eq!(
            select(
                &set,
                &manifest,
                &port(json!(["Tool"])),
                &roots,
                "Tool",
                &input
            )
            .err(),
            Some("invalid_extracted_paths")
        );
    }
    #[test]
    fn no_binding_never_guesses_and_unsupported_shell_keeps_construct() {
        let root = Root::new();
        let roots = Roots {
            project: &root.0,
            cwd: &root.0,
            workcell: &root.0,
            shared: None,
        };
        let empty = manifest(json!([]));
        let set = policy(json!({"not":{"argv":["unsafe","**"]}}));
        assert!(
            select(
                &set,
                &empty,
                &port(json!(["Tool"])),
                &roots,
                "Tool",
                &json!({"command":"safe","args":["safe"]})
            )
            .unwrap()
            .matched
            .is_none()
        );
        let manifest = manifest(
            json!([{"tool":"Tool","matcher":"argv","pointer":"/command","format":"posix_command"}]),
        );
        let selected = select(
            &set,
            &manifest,
            &port(json!(["Tool"])),
            &roots,
            "Tool",
            &json!({"command":"git status | cat"}),
        )
        .unwrap();
        assert!(selected.construct.is_some());
        assert!(selected.matched.is_none());
        assert_eq!(
            select(
                &set,
                &manifest,
                &port(json!(["Tool"])),
                &roots,
                "Tool",
                &json!({})
            )
            .err(),
            Some("invalid_extracted_argv")
        );
    }
}
