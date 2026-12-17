//! Launch contract shared by the Claude qualification child and the admitted
//! session, so that qualification exercises the profile that really runs.
use plugness_ir::tool_exposure::MCP_TOOLS;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    path::{Path, PathBuf},
};

const MCP_PREFIX: &str = "mcp__plugness__";
/// `apply_patch`, `WebFetch` and the Connector operations run inside Core's own
/// MCP server, not in Claude: a page then passes the Input Shield before any
/// model reads it, and no request leaves but through the session proxy. Returns the name under which that server offers the tool.
fn core_served(declared: &str) -> Option<String> {
    if crate::claude_file_tool::SERVED.contains(&declared) {
        return Some(declared.into());
    }
    crate::connector_service::wire_name(declared)
}
/// Explicit credentials only. The user's stored Claude login is never read.
const CREDENTIALS: [&str; 3] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Profile {
    pub tools: BTreeSet<String>,
    /// Secrets its Connectors may request from this process.
    pub secrets: Vec<String>,
    /// The Project and its Extensions, where those secrets come from.
    pub source: Value,
    /// Claude's name of each Core-served tool, with its configured name.
    pub served: std::collections::BTreeMap<String, String>,
    /// The Class value: a full model ID or one of Claude's family aliases.
    pub model: String,
    /// The ID that the qualified binary used for `model`. Sessions start with
    /// this ID, so an alias cannot move between qualification and launch.
    pub exact: String,
    pub effort: Option<String>,
    /// The qualified binary reported that this model takes no effort setting.
    pub effort_unsupported: bool,
    pub instructions: String,
    /// Web requests through the session's Egress proxy. Only the container
    /// guarantees that they have no other way out.
    pub web: bool,
    /// The Fence's writable directories, relative to the Workcell.
    pub writable: Vec<String>,
}
/// Claude lists each model choice with its abilities in the initialize
/// response. A model that is absent from the list stays unknown: `false`.
pub(crate) fn effort_unsupported(models: &Value, declared: &str, exact: &str) -> bool {
    let entries = models.as_array().map(Vec::as_slice).unwrap_or_default();
    let find = |test: &dyn Fn(&str) -> bool| {
        entries
            .iter()
            .find(|entry| entry["value"].as_str().is_some_and(test))
    };
    find(&|value| value == declared)
        .or_else(|| find(&|value| serves(value, exact)))
        .is_some_and(|entry| entry["supportsEffort"] != true)
}
/// An alias may only resolve inside its own model family.
pub(crate) fn serves(declared: &str, actual: &str) -> bool {
    declared == actual
        || ["haiku", "sonnet", "opus"].contains(&declared)
            && actual.starts_with("claude-")
            && actual.split('-').any(|part| part == declared)
}
impl Profile {
    pub(crate) fn select(document: &Value, blueprint: &str) -> Result<Self, &'static str> {
        let resources = document["resources"]
            .as_array()
            .ok_or("claude_resources_missing")?;
        let blueprint = &resources
            .iter()
            .find(|r| r["kind"] == "Blueprint" && r["name"] == blueprint)
            .ok_or("claude_blueprint_missing")?["spec"];
        let project = &resources
            .iter()
            .find(|r| r["kind"] == "Project")
            .ok_or("claude_project_missing")?["spec"];
        // Pages and HTTP Connectors need no network here: Core sends those
        // requests itself. Only the programs that Bash starts have their own.
        let fence = &blueprint["fence"];
        let web = blueprint["tools"].as_array().is_some_and(|tools| tools.iter().any(|t| t == "Bash"))
            && fence["net"].as_str().is_some_and(|v| v != "off");
        let writable = match fence["fs"]
            .as_str()
            .unwrap_or(plugness_types::parameters::defaults::BLUEPRINT_FENCE_FS)
        {
            "read_only" => vec![],
            "workcell" => vec![".".to_owned()],
            "paths" => fence["paths"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|path| path.as_str().map(str::to_owned))
                .collect(),
            _ => return Err("claude_fence_invalid"),
        };
        let class = &project["classes"][blueprint["class"].as_str().unwrap_or("standard")];
        let model = class["model"]
            .as_str()
            .ok_or("claude_class_model_missing")?
            .to_owned();
        let mut instructions = blueprint["instructions"]
            .as_str()
            .ok_or("claude_instructions_missing")?
            .to_owned();
        instructions.push_str("\n\nPlugness managed tool contract:\nEvery tool call is checked by Plugness against the admitted Tool Port, Policy and Fence before it runs. Work inside the current directory. Respect a denial and do not try another route to the same effect; say what was denied.");
        Ok(Self {
            tools: blueprint["tools"]
                .as_array()
                .ok_or("claude_tools_invalid")?
                .iter()
                .filter_map(|t| t.as_str())
                .filter(|t| !MCP_TOOLS.contains(t) && core_served(t).is_none())
                .map(str::to_owned)
                .collect(),
            source: json!({"resources":resources.iter().filter(|r| r["kind"] == "Project" || r["kind"] == "Extension").collect::<Vec<_>>()}),
            secrets: if project["backends"]["secret"].get("extension").is_some() || matches!(
                project["backends"]["secret"]["options"]["type"].as_str(),
                None | Some("env")
            ) {
                blueprint["secrets"]
                    .as_object()
                    .into_iter()
                    .flat_map(|map| map.values())
                    .flat_map(|refs| refs.as_array().into_iter().flatten())
                    .filter_map(|r| Some(r.as_str()?.strip_prefix("secret://")?.to_owned()))
                    .collect()
            } else {
                Vec::new()
            },
            served: blueprint["tools"]
                .as_array()
                .ok_or("claude_tools_invalid")?
                .iter()
                .filter_map(|t| t.as_str())
                .filter_map(|t| Some((format!("{MCP_PREFIX}{}", core_served(t)?), t.into())))
                .collect(),
            exact: model.clone(),
            model,
            effort: class["effort"].as_str().map(str::to_owned),
            effort_unsupported: false,
            instructions,
            web,
            writable,
        })
    }
    /// `ask` outranks every allow rule, including Claude's own automatic
    /// approval of read-only calls, so each call reaches the stdio callback.
    pub(crate) fn settings(&self) -> Value {
        let mut ask = self.tools.iter().cloned().collect::<Vec<_>>();
        ask.push("mcp__plugness".into());
        json!({"permissions":{"ask":ask,"defaultMode":"default","disableBypassPermissionsMode":"disable"},
            "skipWebFetchPreflight":true})
    }
    pub(crate) fn arguments(&self, mcp: Option<&Value>) -> Result<Vec<OsString>, &'static str> {
        if self.tools.iter().any(|t| {
            t.is_empty() || !t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        }) || [Some(&self.exact), self.effort.as_ref()]
            .into_iter()
            .flatten()
            .any(|v| v.is_empty() || v.starts_with('-') || v.chars().any(char::is_control))
        {
            return Err("claude_launch_profile_invalid");
        }
        let mut args: Vec<OsString> = vec![
            "--tools".into(),
            self.tools
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(",")
                .into(),
            // No user, project or local settings source is loaded.
            "--setting-sources".into(),
            "".into(),
            "--settings".into(),
            self.settings().to_string().into(),
            "--strict-mcp-config".into(),
            "--permission-mode".into(),
            "default".into(),
            "--permission-prompt-tool".into(),
            "stdio".into(),
            "--model".into(),
            self.exact.clone().into(),
        ];
        if let Some(effort) = self.effort.as_ref().filter(|_| !self.effort_unsupported) {
            args.extend(["--effort".into(), effort.into()]);
        }
        if let Some(mcp) = mcp {
            args.extend(["--mcp-config".into(), mcp.to_string().into()]);
        }
        Ok(args)
    }
}
/// The built-in MCP services under the names used by the Tool Port.
pub(crate) fn port_name(name: &str) -> &str {
    name.strip_prefix(MCP_PREFIX)
        .filter(|tool| MCP_TOOLS.contains(tool))
        .unwrap_or(name)
}
/// The configured name of a tool that Claude reports.
pub(crate) fn declared<'a>(
    served: Option<&'a std::collections::BTreeMap<String, String>>,
    name: &'a str,
) -> &'a str {
    served
        .and_then(|served| served.get(name))
        .map_or_else(|| port_name(name), String::as_str)
}
pub(crate) fn mcp(core: &Path, root: &Path, domain: &str, session: &str) -> Value {
    json!({"mcpServers":{"plugness":{"type":"stdio","command":core,"args":["mcp","--tools-only"],
        "env":{"PLUGNESS_ROOT":root,"PLUGNESS_DOMAIN":domain,"PLUGNESS_SESSION":session}}}})
}
pub(crate) fn environment(home: &Path) -> Vec<(OsString, OsString)> {
    let mut env = Vec::new();
    for key in [
        "SystemRoot",
        "WINDIR",
        "PATH",
        "TEMP",
        "TMP",
        "CLAUDE_CODE_GIT_BASH_PATH",
    ] {
        if let Some(value) = std::env::var_os(key) {
            env.push((key.into(), value));
        }
    }
    for key in ["HOME", "USERPROFILE", "CLAUDE_CONFIG_DIR"] {
        env.push((key.into(), home.as_os_str().to_owned()));
    }
    env.extend(SETTINGS.map(|(key, value)| (key.into(), value.into())));
    env
}
/// Claude's own switches, the same on this machine and in a container.
pub(crate) const SETTINGS: [(&str, &str); 6] = [
    // Also keeps the qualified binary from replacing itself.
    ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
    ("DISABLE_AUTOUPDATER", "1"),
    ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    // A call may wait for a human approval. Its own timeout ends it.
    ("MCP_TOOL_TIMEOUT", "86400000"),
    // Deferred tool loading would add an undeclared tool to the inventory.
    ("ENABLE_TOOL_SEARCH", "false"),
    // Account connectors would add undeclared tools as well.
    ("ENABLE_CLAUDEAI_MCP_SERVERS", "false"),
];
pub(crate) fn nonce() -> Result<String, &'static str> {
    let mut entropy = [0u8; 16];
    getrandom::fill(&mut entropy).map_err(|_| "claude_qualification_random")?;
    Ok(entropy.iter().map(|b| format!("{b:02x}")).collect())
}
pub(crate) fn credentials() -> Result<Vec<(OsString, OsString)>, &'static str> {
    select_credentials(|key| std::env::var(key).ok())
}
fn select_credentials(
    read: impl Fn(&str) -> Option<String>,
) -> Result<Vec<(OsString, OsString)>, &'static str> {
    let mut found = Vec::new();
    for key in CREDENTIALS {
        if let Some(value) = read(key).filter(|v| !v.is_empty()) {
            if value.len() > 16384 || value.chars().any(char::is_control) {
                return Err("claude_credentials_invalid");
            }
            found.push((key.into(), value.into()));
        }
    }
    if found.is_empty() {
        return Err("claude_credentials_missing");
    }
    if let Some(base) = read("ANTHROPIC_BASE_URL").filter(|v| !v.is_empty()) {
        let url = url::Url::parse(&base).map_err(|_| "claude_base_url_invalid")?;
        let loopback = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        if !(url.scheme() == "https" || url.scheme() == "http" && loopback) {
            return Err("claude_base_url_invalid");
        }
        found.push(("ANTHROPIC_BASE_URL".into(), base.into()));
    }
    Ok(found)
}
/// Owner-private temporary directory whose removal is confirmed, not assumed.
pub(crate) struct Scratch(PathBuf);
impl Scratch {
    pub(crate) fn create(suffix: &str) -> Result<Self, &'static str> {
        let root = std::env::temp_dir().join(format!("plugness-claude-{suffix}"));
        std::fs::create_dir(&root).map_err(|_| "claude_qualification_directory")?;
        let scratch = Self(root);
        plugness_platform::restrict_owned_path(&scratch.0, true)
            .map_err(|_| "claude_qualification_directory")?;
        Ok(scratch)
    }
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
    pub(crate) fn remove(&self) -> bool {
        for _ in 0..100 {
            match std::fs::remove_dir_all(&self.0) {
                Ok(()) => return true,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
                // Windows releases the handles of a killed child with a delay.
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
            }
        }
        false
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn conversation_path(session: &str) -> Result<plugness_types::ProjectPath, &'static str> {
    format!(".plugness/state/sessions/{session}/claude-conversation")
        .parse()
        .map_err(|_| "claude_session_invalid")
}
/// The name that Claude gave to the conversation of a Plugness session.
pub(crate) fn conversation(root: &std::path::Path, session: &str) -> Result<String, &'static str> {
    crate::apply_backup::observe(root, &conversation_path(session)?, 256)
        .map_err(|_| "claude_conversation_unknown")?
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .ok_or("claude_conversation_unknown")
}
pub(crate) fn remember_conversation(
    root: &std::path::Path,
    session: &str,
    conversation: &str,
) -> Result<(), &'static str> {
    crate::private_state::write(
        &root.join(conversation_path(session)?.as_str()),
        conversation.as_bytes(),
        true,
    )
    .map_err(|_| "claude_conversation_unrecorded")
}
#[cfg(test)]
mod tests {
    use super::*;
    fn document(fence: Value) -> Value {
        json!({"resources":[{"kind":"Project","name":"p","spec":{"classes":{"standard":{"model":"m-1","effort":"low"}}}},
            {"kind":"Blueprint","name":"main","spec":{"instructions":"Do it","tools":["Read","Bash","plugness_read"],"fence":fence}}]})
    }
    #[test]
    fn only_a_reported_lack_of_effort_support_counts() {
        let models = json!([
            {"value":"default","supportsEffort":true},
            {"value":"sonnet","supportsEffort":true},
            {"value":"haiku"},
        ]);
        assert!(effort_unsupported(&models, "haiku", "claude-haiku-4-5"));
        assert!(effort_unsupported(&models, "claude-haiku-4-5", "claude-haiku-4-5"));
        for (models, name) in [(&models, "claude-sonnet-4-6"), (&models, "other"), (&Value::Null, "haiku")] {
            assert!(!effort_unsupported(models, name, name), "{name}");
        }
    }
    #[test]
    fn aliases_stay_inside_their_model_family() {
        assert!(serves("sonnet", "claude-sonnet-4-6"));
        assert!(serves("claude-sonnet-5-5", "claude-sonnet-5-5"));
        for (declared, actual) in [
            ("sonnet", "claude-opus-4-8"),
            ("sonnet", "other-sonnet-1"),
            ("standard", "claude-standard-1"),
            ("claude-sonnet-5-5", "claude-sonnet-4-6"),
        ] {
            assert!(!serves(declared, actual), "{declared} {actual}");
        }
    }
    #[test]
    fn every_launched_tool_is_forced_through_the_permission_callback() {
        let profile = Profile::select(&document(json!({"net":"off"})), "main").unwrap();
        assert_eq!(
            profile.tools,
            BTreeSet::from(["Bash".into(), "Read".into()])
        );
        assert_eq!(
            profile.settings()["permissions"]["ask"],
            json!(["Bash", "Read", "mcp__plugness"])
        );
        let args = profile.arguments(None).unwrap();
        let value = |name: &str| {
            args[args.iter().position(|a| a == name).unwrap() + 1]
                .to_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(value("--tools"), "Bash,Read");
        assert_eq!(value("--setting-sources"), "");
        assert_eq!(value("--permission-prompt-tool"), "stdio");
        assert_eq!(value("--model"), "m-1");
        assert_eq!(value("--effort"), "low");
        assert!(profile.instructions.starts_with("Do it\n"));
    }
    #[test]
    fn web_profiles_are_marked_and_option_injection_is_refused() {
        let web = |document: &Value| Profile::select(document, "main").unwrap().web;
        assert!(web(&document(json!({"net":"egress"}))));
        assert!(!web(&document(json!({"net":"off"}))));
        let mut document = document(json!({"net":"egress"}));
        document["resources"][1]["spec"]["egress"] = json!("orders-net");
        document["resources"][1]["spec"]["tools"] = json!(["Read", "WebFetch", "orders.get_order"]);
        assert!(!web(&document));
        document["resources"][1]["spec"]["egress"] = json!(null);
        let mut profile = Profile::select(&document, "main").unwrap();
        profile.exact = "--dangerously-skip-permissions".into();
        assert!(profile.arguments(None).is_err());
    }
    #[test]
    fn the_fence_decides_what_the_container_may_write() {
        for (fence, expected) in [
            (json!({}), vec!["."]),
            (json!({"fs":"workcell"}), vec!["."]),
            (json!({"fs":"read_only"}), vec![]),
            (json!({"fs":"paths","paths":["src","docs/a"]}), vec!["src", "docs/a"]),
        ] {
            assert_eq!(Profile::select(&document(fence), "main").unwrap().writable, expected);
        }
    }
    #[test]
    fn only_explicit_credentials_are_forwarded() {
        let pick = |pairs: &[(&str, &str)]| {
            select_credentials(|k| pairs.iter().find(|p| p.0 == k).map(|p| p.1.to_owned()))
        };
        assert_eq!(pick(&[]).unwrap_err(), "claude_credentials_missing");
        assert_eq!(
            pick(&[("ANTHROPIC_BASE_URL", "https://example.com")]).unwrap_err(),
            "claude_credentials_missing"
        );
        assert_eq!(pick(&[("ANTHROPIC_API_KEY", "k")]).unwrap().len(), 1);
        assert_eq!(
            pick(&[
                ("ANTHROPIC_API_KEY", "k"),
                ("ANTHROPIC_BASE_URL", "http://example.com")
            ])
            .unwrap_err(),
            "claude_base_url_invalid"
        );
        assert!(
            pick(&[
                ("CLAUDE_CODE_OAUTH_TOKEN", "t"),
                ("ANTHROPIC_BASE_URL", "http://127.0.0.1:1")
            ])
            .is_ok()
        );
    }
    #[test]
    fn core_served_tools_keep_their_configured_names() {
        let mut document = document(json!({"net":"off"}));
        document["resources"][1]["spec"]["tools"] =
            json!(["Read", "apply_patch", "WebFetch", "orders.get_order", "docs__read"]);
        let profile = Profile::select(&document, "main").unwrap();
        assert_eq!(profile.tools, BTreeSet::from(["Read".into()]));
        for (name, expected) in [
            ("mcp__plugness__apply_patch", "apply_patch"),
            ("mcp__plugness__WebFetch", "WebFetch"),
            ("mcp__plugness__orders__get_order", "orders.get_order"),
            ("mcp__plugness__docs__read", "docs__read"),
            ("mcp__plugness__orders__issue_refund", "mcp__plugness__orders__issue_refund"),
            ("mcp__other__orders__get_order", "mcp__other__orders__get_order"),
            ("apply_patch", "apply_patch"),
        ] {
            assert_eq!(declared(Some(&profile.served), name), expected);
        }
    }
    #[test]
    fn only_compiled_plugness_services_are_renamed() {
        assert_eq!(
            port_name("mcp__plugness__plugness_status"),
            "plugness_status"
        );
        for name in [
            "mcp__plugness__Read",
            "mcp__other__plugness_status",
            "Read",
        ] {
            assert_eq!(port_name(name), name);
        }
    }
}
