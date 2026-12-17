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

/// `every` is for the start Policy: each command of a joined shell line then
/// needs a rule. A live Policy only tightens, so its strictest match counts.
pub fn select(
    every: bool,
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
    let mut commands = Vec::new();
    match manifest.extractors.extract(tool, Matcher::Argv, input) {
        Extraction::Known(Extracted::Argv(argv)) => commands.push(Some(argv)),
        Extraction::Known(Extracted::Commands(list)) => commands.extend(list.into_iter().map(Some)),
        Extraction::UnsupportedCommand(reason) => {
            construct = Some(reason);
            commands.push(None);
        }
        Extraction::Unknown(UnknownReason::NoExtractor) => commands.push(None),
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
    let mut strictest: Option<plugness_ir::decision::RuleMatch> = None;
    for argv in &commands {
        let selected = set.select_extracted(
            tool,
            input,
            &Inputs {
                argv: argv.as_deref(),
                url: url.as_deref(),
                paths: Some(&observed),
                unsupported_construct: construct,
            },
        )?;
        match selected.matched {
            Some(rule) if strictest.as_ref().is_none_or(|s| rule.decision > s.decision) => {
                strictest = Some(rule);
            }
            None if every => {
                strictest = None;
                break;
            }
            _ => (),
        }
    }
    Ok(Selection { matched: strictest, construct })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn select(
        set: &PolicySet,
        manifest: &Manifest,
        port: &plugness_ir::tool_port::Port,
        roots: &Roots<'_>,
        tool: &str,
        input: &Value,
    ) -> Result<Selection, &'static str> {
        super::select(true, set, manifest, port, roots, tool, input)
    }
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
    fn bundled_claude_manifest_makes_preset_operator_rules_match() {
        let root = Root::new();
        let roots = Roots {
            project: &root.0,
            cwd: &root.0,
            workcell: &root.0,
            shared: None,
            own: None,
        };
        let manifest = Manifest::from_value(
            &crate::manifest_yaml::decode(include_bytes!("../../../hosts/claude.yaml")).unwrap(),
        )
        .unwrap();
        // The compiled starter and readonly packs, as used by the presets.
        let resources: Value = serde_json::from_str(include_str!(
            "../../../conformance/scenarios/pack-readonly-denial/expected.ir.json"
        ))
        .unwrap();
        let project = resources
            .as_array()
            .unwrap()
            .iter()
            .find(|resource| resource["kind"] == "Project")
            .unwrap();
        let set = PolicySet::compile(
            &project["spec"],
            &json!({"policy":["p"]}),
            &[json!({"kind":"Policy","name":"p","spec":{"rules":[{"id":"all","tool":"Bash","decide":"allow"}]}})],
        )
        .unwrap();
        let port = port(json!(["Bash"]));
        let run = |command: &str| {
            select(&set, &manifest, &port, &roots, "Bash", &json!({"command":command})).unwrap()
        };
        for (command, rule) in [
            ("plugness approve request-1", "limits/operator-deny-bash"),
            ("plugness --root . live set x", "limits/operator-deny-bash"),
            ("plugness task accept t", "limits/operator-deny-bash-task-accept"),
            ("git status", "p/all"),
        ] {
            assert_eq!(run(command).matched.unwrap().id, rule, "{command}");
        }
        // Every part of a compound command counts, and the strictest one wins.
        for command in ["cd x && plugness approve r", "git status; plugness approve r", "plugness approve r | cat"] {
            assert_eq!(run(command).matched.unwrap().id, "limits/operator-deny-bash", "{command}");
        }
        assert_eq!(run("git status && git log").matched.unwrap().id, "p/all");
        assert!(run("cd x && echo $(plugness approve r)").construct.is_some());
    }
    #[test]
    fn declared_nested_fields_feed_argv_url_and_all_path_conditions() {
        let root = Root::new();
        let roots = Roots {
            project: &root.0,
            cwd: &root.0,
            workcell: &root.0,
            shared: None,
            own: None,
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
            own: None,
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
            &json!({"command":"git status $(cat x)"}),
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
