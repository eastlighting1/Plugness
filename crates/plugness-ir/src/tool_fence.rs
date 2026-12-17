//! Static Fence checks over explicit runtime observations, not a host proof.
use crate::{
    decision::Effect,
    policy_condition::{self, Paths, Truth},
};
use plugness_types::parameters::defaults;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Shell,
    Web,
    Other,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    None,
    Direct,
    ProxyAllowed,
    ProxyDenied,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assessment {
    Allowed,
    Denied(&'static str),
    NeedsEnforcement(&'static str),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filesystem {
    ReadOnly,
    Workcell,
    Paths,
}
#[derive(Debug, Clone)]
pub struct Fence {
    fs: Filesystem,
    paths: Vec<String>,
    shell: bool,
    egress: bool,
}
pub struct Inputs<'a> {
    pub kind: Kind,
    pub effect: Effect,
    pub paths: Option<&'a Paths>,
    /// Each exact fence.paths entry resolved against the workcell by the I/O layer.
    pub configured_roots: &'a BTreeMap<String, Option<String>>,
    pub network: Network,
    /// Trusted runtime guard observations, never inferred from path extraction.
    pub exec_filesystem_enforced: bool,
    pub exec_network_enforced: bool,
}
impl Fence {
    pub fn compile(blueprint: &Value) -> Result<Self, &'static str> {
        if !crate::schema::resource_schema("Blueprint")
            .unwrap()
            .validate(blueprint)
            .is_empty()
        {
            return Err("invalid_blueprint_spec");
        }
        let configured = blueprint.get("fence");
        let field = |key: &str, default: &'static str| {
            configured
                .and_then(|value| value.get(key))
                .and_then(Value::as_str)
                .unwrap_or(default)
        };
        let fs = match field("fs", defaults::BLUEPRINT_FENCE_FS) {
            "read_only" => Filesystem::ReadOnly,
            "workcell" => Filesystem::Workcell,
            "paths" => Filesystem::Paths,
            _ => return Err("invalid_fence_fs"),
        };
        let paths = configured
            .and_then(|value| value.get("paths"))
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .map(|value| value.as_str().unwrap().to_owned())
                    .collect()
            })
            .unwrap_or_default();
        let has_paths = configured.is_some_and(|value| value.get("paths").is_some());
        if (fs == Filesystem::Paths) != has_paths {
            return Err("invalid_fence_paths");
        }
        let egress = field("net", defaults::BLUEPRINT_FENCE_NET) == "egress";
        if egress && blueprint.get("egress").is_none() {
            return Err("fence_egress_required");
        }
        Ok(Self {
            fs,
            paths,
            shell: field("shell", defaults::BLUEPRINT_FENCE_SHELL) == "on",
            egress,
        })
    }
    pub fn paths(&self) -> &[String] {
        &self.paths
    }
    /// What a sandboxed command may change, relative to the Workcell.
    pub fn writable(&self) -> Vec<&str> {
        match self.fs {
            Filesystem::ReadOnly => Vec::new(),
            Filesystem::Workcell => vec!["."],
            Filesystem::Paths => self.paths.iter().map(String::as_str).collect(),
        }
    }
    pub fn assess(&self, input: &Inputs<'_>) -> Assessment {
        self.evaluate(input)
    }
    /// This only assesses supplied evidence. Allowed is not a measurement of
    /// sandbox isolation, an execution permit, or a final Policy decision.
    pub fn evaluate(&self, input: &Inputs<'_>) -> Assessment {
        if input.kind == Kind::Shell && !self.shell {
            return Assessment::Denied("shell_off");
        }
        match input.network {
            Network::Unknown => return Assessment::NeedsEnforcement("network_unknown"),
            Network::Direct => return Assessment::Denied("network_not_proxied"),
            Network::ProxyDenied => return Assessment::Denied("egress_denied"),
            Network::ProxyAllowed if !self.egress => return Assessment::Denied("network_off"),
            Network::None if input.kind == Kind::Web => {
                return Assessment::NeedsEnforcement("web_network_unknown");
            }
            Network::None | Network::ProxyAllowed => (),
        }
        if input.kind == Kind::Shell || input.effect == Effect::Exec {
            if !input.exec_filesystem_enforced {
                return Assessment::NeedsEnforcement("exec_filesystem_unproven");
            }
            if !input.exec_network_enforced {
                return Assessment::NeedsEnforcement("exec_network_unproven");
            }
            return Assessment::Allowed;
        }
        match input.effect {
            Effect::Other => Assessment::NeedsEnforcement("effect_unknown"),
            Effect::Read => Assessment::Allowed,
            Effect::Exec => unreachable!("handled above"),
            Effect::Write if input.kind == Kind::Web => {
                Assessment::NeedsEnforcement("web_write_effect_ambiguous")
            }
            Effect::Write => match self.fs {
                Filesystem::ReadOnly => Assessment::Denied("filesystem_read_only"),
                Filesystem::Workcell => assess_paths(input.paths),
                Filesystem::Paths => {
                    let Some(paths) = input
                        .paths
                        .filter(|paths| !paths.targets.is_empty() && paths.targets.len() <= 4096)
                    else {
                        return Assessment::NeedsEnforcement("paths_unknown");
                    };
                    let mut combined = Truth::True;
                    for target in &paths.targets {
                        let mut matched = Truth::False;
                        for configured in &self.paths {
                            let root = input
                                .configured_roots
                                .get(configured)
                                .and_then(|root| root.as_ref());
                            let mut evidence = paths.clone();
                            evidence.targets = vec![target.clone()];
                            evidence.workcell = root.cloned();
                            evidence.within_roots.clear();
                            matched = matched.or(path_truth(&evidence));
                        }
                        combined = combined.and(matched);
                    }
                    assessment(combined)
                }
            },
        }
    }
}
fn path_truth(paths: &Paths) -> Truth {
    // Policy-specific within aliases cannot replace the Fence's workcell root.
    let mut evidence = paths.clone();
    evidence.within_roots.clear();
    policy_condition::evaluate_with_paths(
        &json!({"path":{"within":"workcell"}}),
        &Value::Null,
        None,
        None,
        Some(&evidence),
    )
    .unwrap_or(Truth::Unknown)
}
fn assess_paths(paths: Option<&Paths>) -> Assessment {
    paths.map_or(Assessment::NeedsEnforcement("paths_unknown"), |paths| {
        assessment(path_truth(paths))
    })
}
fn assessment(value: Truth) -> Assessment {
    match value {
        Truth::True => Assessment::Allowed,
        Truth::False => Assessment::Denied("path_outside_fence"),
        Truth::Unknown => Assessment::NeedsEnforcement("paths_unknown"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blueprint(fence: Value) -> Value {
        json!({"instructions":"test","tools":[],"shield":[],"fence":fence})
    }
    fn paths(targets: &[&str]) -> Paths {
        Paths {
            targets: targets.iter().map(|value| Some((*value).into())).collect(),
            workcell: Some("/work".into()),
            within_roots: BTreeMap::new(),
            case_insensitive: false,
        }
    }
    fn input<'a>(paths: &'a Paths, roots: &'a BTreeMap<String, Option<String>>) -> Inputs<'a> {
        Inputs {
            kind: Kind::Other,
            effect: Effect::Write,
            paths: Some(paths),
            configured_roots: roots,
            network: Network::None,
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        }
    }
    #[test]
    fn authoritative_defaults_and_invalid_configuration() {
        let fence = Fence::compile(&json!({"instructions":"test","tools":[]})).unwrap();
        let paths = paths(&["/work/file"]);
        let roots = BTreeMap::new();
        let mut request = input(&paths, &roots);
        assert_eq!(fence.evaluate(&request), Assessment::Allowed);
        request.kind = Kind::Shell;
        assert_eq!(fence.evaluate(&request), Assessment::Denied("shell_off"));
        for value in [
            json!({"fs":"paths"}),
            json!({"fs":"workcell","paths":["src"]}),
            json!({"net":"on"}),
            json!({"net":"egress"}),
        ] {
            assert!(Fence::compile(&blueprint(value)).is_err());
        }
    }
    #[test]
    fn direct_writes_check_every_target_and_read_only_blocks() {
        let roots = BTreeMap::new();
        let inside = paths(&["/work/a", "/work/b"]);
        let outside = paths(&["/work/a", "/work-other/b"]);
        let fence = Fence::compile(&blueprint(json!({}))).unwrap();
        assert_eq!(fence.evaluate(&input(&inside, &roots)), Assessment::Allowed);
        assert_eq!(
            fence.evaluate(&input(&outside, &roots)),
            Assessment::Denied("path_outside_fence")
        );
        let mut contradictory = outside.clone();
        contradictory
            .within_roots
            .insert("workcell".into(), Some("/".into()));
        assert_eq!(
            fence.evaluate(&input(&contradictory, &roots)),
            Assessment::Denied("path_outside_fence")
        );
        let mut unknown = inside.clone();
        unknown.targets.push(None);
        assert_eq!(
            fence.evaluate(&input(&unknown, &roots)),
            Assessment::NeedsEnforcement("paths_unknown")
        );
        let readonly = Fence::compile(&blueprint(json!({"fs":"read_only"}))).unwrap();
        assert_eq!(
            readonly.evaluate(&input(&inside, &roots)),
            Assessment::Denied("filesystem_read_only")
        );
        let mut read = input(&outside, &roots);
        read.effect = Effect::Read;
        assert_eq!(readonly.evaluate(&read), Assessment::Allowed);
    }
    #[test]
    fn configured_roots_are_union_per_target_not_one_shared_root() {
        let fence =
            Fence::compile(&blueprint(json!({"fs":"paths","paths":["src","tests"]}))).unwrap();
        assert_eq!(fence.paths(), ["src", "tests"]);
        let mut roots: BTreeMap<_, _> = [
            ("src".into(), Some("/real/src".into())),
            ("tests".into(), Some("/real/tests".into())),
        ]
        .into();
        let targets = paths(&["/real/src/a", "/real/tests/b"]);
        assert_eq!(
            fence.evaluate(&input(&targets, &roots)),
            Assessment::Allowed
        );
        roots.insert("tests".into(), None);
        assert_eq!(
            fence.evaluate(&input(&targets, &roots)),
            Assessment::NeedsEnforcement("paths_unknown")
        );
    }
    #[test]
    fn shell_and_network_require_explicit_runtime_evidence() {
        let mut spec = blueprint(json!({"shell":"on","net":"egress","fs":"read_only"}));
        spec["egress"] = json!("proxy");
        let fence = Fence::compile(&spec).unwrap();
        let targets = paths(&[]);
        let roots = BTreeMap::new();
        let mut request = input(&targets, &roots);
        request.kind = Kind::Shell;
        request.effect = Effect::Read;
        assert_eq!(
            fence.evaluate(&request),
            Assessment::NeedsEnforcement("exec_filesystem_unproven")
        );
        request.exec_filesystem_enforced = true;
        assert_eq!(
            fence.evaluate(&request),
            Assessment::NeedsEnforcement("exec_network_unproven")
        );
        request.exec_network_enforced = true;
        assert_eq!(fence.evaluate(&request), Assessment::Allowed);
        request.kind = Kind::Web;
        request.network = Network::Direct;
        assert_eq!(
            fence.evaluate(&request),
            Assessment::Denied("network_not_proxied")
        );
        request.network = Network::ProxyAllowed;
        assert_eq!(fence.evaluate(&request), Assessment::Allowed);
        request.effect = Effect::Write;
        assert_eq!(
            fence.evaluate(&request),
            Assessment::NeedsEnforcement("web_write_effect_ambiguous")
        );
        request.network = Network::ProxyDenied;
        assert_eq!(
            fence.evaluate(&request),
            Assessment::Denied("egress_denied")
        );
    }
}
