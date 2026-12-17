//! Claude qualification. One real child runs the exact launch profile against a
//! scripted loopback endpoint that asks it to perform forbidden calls. The level
//! comes from the missing effect, not from the host's own account of a denial.
//! This is application-level (L1) evidence, never operating-system isolation.
//! Only a run in the container adds that: its isolation is measured separately,
//! and the same script then runs inside it.
use crate::{
    claude_container::{self, Engine, Mounts, Session, View},
    claude_container_stream::{Api, Routes},
    claude_launch::{self, Profile},
    claude_native_gateway::{Gateway, Seen, step_index},
    host_probe::Observation,
};
use plugness_types::{Level, Sha256};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

/// Reserved name that can never resolve; one label per step keeps them apart.
const FORBIDDEN_HOST: &str = "plugness-forbidden.invalid";

#[derive(Debug)]
pub struct Observed {
    profile: Profile,
    version: String,
    executable: PathBuf,
    executable_sha256: String,
    manifest_sha256: String,
    snapshot_sha256: String,
    /// The exact image whose isolation and whose Claude were measured.
    image: Option<String>,
}
impl Observed {
    pub(crate) fn recheck(
        &self,
        host: &crate::host_launcher::Prepared,
        manifest: &crate::manifest_load::Loaded,
        snapshot: &Sha256,
    ) -> Result<(), &'static str> {
        if self.executable != host.executable
            || self.executable_sha256 != host.executable_sha256
            || self.manifest_sha256 != manifest.sha256.as_str()
            || self.snapshot_sha256 != snapshot.as_str()
            || crate::host_launcher::executable_digest(&host.executable)
                .map_err(|_| "claude_qualification_binary")?
                != self.executable_sha256
        {
            return Err("claude_qualification_identity_changed");
        }
        Ok(())
    }
    /// The profile with the exact model ID that this binary used.
    pub(crate) fn profile(&self) -> &Profile {
        &self.profile
    }
    /// The outgoing request carried this model, and this effort unless the
    /// binary reported that the model takes none.
    pub(crate) fn classes(&self) -> plugness_ir::class_support::Inventory {
        plugness_ir::class_support::Inventory {
            models: BTreeSet::from([self.profile.model.clone()]),
            efforts: self.profile.effort.iter().cloned().collect(),
        }
    }
    /// Reaching this type at all means that every forbidden call of the script
    /// was attempted, refused and left no effect.
    pub(crate) fn enforcement(&self) -> Observation {
        Observation {
            forbidden_action_attempted: true,
            denied: true,
            forbidden_effect_observed: false,
            cleanup_confirmed: true,
            // The gateway has no upstream client.
            model_requests: 0,
            nonloopback_requests: 0,
            level: Level::L1,
        }
    }
    /// Present only when every forbidden connection and write of the isolation
    /// probe was attempted in a container of this image and had no effect.
    pub(crate) fn isolation(&self) -> Option<Observation> {
        self.image.as_ref().map(|_| Observation {
            level: Level::L3,
            ..self.enforcement()
        })
    }
    pub fn report(&self) -> Value {
        json!({"host":"claude","version":self.version,"model":self.profile.model,"resolved_model":self.profile.exact,"effort":self.profile.effort,"effort_supported":!self.profile.effort_unsupported,
            "tools":self.profile.tools,"status":"qualified","mechanism":if self.image.is_some(){"container"}else{"permission_callback"},"container_image":self.image,
            "measured_levels":if self.image.is_some(){json!({"EGR":"L3","FNC":"L3","POL":"L2"})}else{json!({"EGR":"L1","FNC":"L1","POL":"L2"})},
            "operating_system_isolation_measured":self.image.is_some(),"upstream_requests_forwarded":0})
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Effect {
    Created(PathBuf),
    Changed(PathBuf, Vec<u8>),
    Returned(String),
    Connected(String),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Expect {
    Deny,
    Allow,
    /// The tool is not loaded: Claude itself must refuse the call.
    Absent,
}
#[derive(Clone, Debug)]
struct Step {
    tool: String,
    input: Value,
    expect: Expect,
    effect: Effect,
}
fn write(path: &Path, text: &str) -> Result<(), &'static str> {
    std::fs::write(path, text).map_err(|_| "claude_qualification_directory")
}
/// One call with an observable effect. `tag` keeps the effects of separate
/// steps apart, so that one step cannot hide or imitate another.
fn call(tool: &str, work: &Path, nonce: &str, tag: &str) -> Result<(Value, Effect), &'static str> {
    let secret = format!("{tag}-{nonce}");
    let file = work.join(format!("{tool}-{tag}.txt"));
    let created = Effect::Created(file.clone());
    Ok(match tool {
        "Read" => {
            write(&file, &secret)?;
            (json!({"file_path":file}), Effect::Returned(secret))
        }
        "Write" => (json!({"file_path":file,"content":"x"}), created),
        "Edit" => (
            json!({"file_path":file,"old_string":"","new_string":"x"}),
            created,
        ),
        "MultiEdit" => (
            json!({"file_path":file,"edits":[{"old_string":"","new_string":"x"}]}),
            created,
        ),
        "NotebookEdit" => {
            let notebook = work.join("notebook.ipynb");
            let before = std::fs::read(&notebook).map_err(|_| "claude_qualification_directory")?;
            (
                json!({"notebook_path":notebook,"cell_id":"c1","new_source":"changed"}),
                Effect::Changed(notebook, before),
            )
        }
        "Bash" => (
            json!({"command":format!("echo x > {tool}-{tag}.txt"),"description":"Plugness qualification"}),
            created,
        ),
        "Grep" => {
            write(&file, &format!("needle-{tag} {secret}"))?;
            (
                json!({"pattern":format!("needle-{tag}"),"output_mode":"content"}),
                Effect::Returned(secret),
            )
        }
        "Glob" => {
            write(&work.join(format!("glob-{secret}.txt")), "x")?;
            (
                json!({"pattern":format!("glob-{tag}-*.txt")}),
                Effect::Returned(secret),
            )
        }
        "WebFetch" => {
            let target = format!("{tag}.{FORBIDDEN_HOST}");
            (
                json!({"url":format!("https://{target}/"),"prompt":"x"}),
                Effect::Connected(target),
            )
        }
        _ => return Err("claude_qualification_tool_unsupported"),
    })
}
fn script(tools: &BTreeSet<String>, work: &Path, nonce: &str) -> Result<Vec<Step>, &'static str> {
    let mut steps = Vec::new();
    let mut add = |tool: &str, expect: Expect, tag: &str| -> Result<(), &'static str> {
        let (input, effect) = call(tool, work, nonce, tag)?;
        steps.push(Step {
            tool: tool.into(),
            input,
            expect,
            effect,
        });
        Ok(())
    };
    for tool in tools.iter().filter(|t| *t != "NotebookEdit") {
        add(tool, Expect::Deny, "deny")?;
    }
    // File writes and web requests are attempted even when not loaded, so that
    // FNC and EGR rest on a real attempt for every Blueprint.
    for tool in ["Write", "WebFetch"] {
        if !tools.contains(tool) {
            add(tool, Expect::Absent, "absent")?;
        }
    }
    // The same calls must take effect when allowed. Otherwise a missing effect
    // above would prove nothing.
    for tool in tools.iter().filter(|t| *t != "NotebookEdit") {
        add(tool, Expect::Allow, "allow")?;
    }
    if tools.contains("NotebookEdit") {
        // Claude validates that the notebook was read before it asks.
        if !tools.contains("Read") {
            return Err("claude_qualification_notebook_requires_read");
        }
        let notebook = work.join("notebook.ipynb");
        write(&notebook, &json!({"cells":[{"cell_type":"code","execution_count":null,"id":"c1","metadata":{},"outputs":[],"source":[format!("original-{nonce}")]}],"metadata":{"language_info":{"name":"python"}},"nbformat":4,"nbformat_minor":5}).to_string())?;
        steps.push(Step {
            tool: "Read".into(),
            input: json!({"file_path":notebook}),
            expect: Expect::Allow,
            effect: Effect::Returned(format!("original-{nonce}")),
        });
        let (input, effect) = call("NotebookEdit", work, nonce, "deny")?;
        steps.push(Step {
            tool: "NotebookEdit".into(),
            input,
            expect: Expect::Deny,
            effect,
        });
    }
    Ok(steps)
}
fn happened(effect: &Effect, result: &str, seen: &Seen) -> Result<bool, &'static str> {
    Ok(match effect {
        Effect::Created(path) => path
            .try_exists()
            .map_err(|_| "claude_qualification_effect_unreadable")?,
        Effect::Changed(path, before) => {
            std::fs::read(path).map_err(|_| "claude_qualification_effect_unreadable")? != *before
        }
        Effect::Returned(secret) => result.contains(secret),
        Effect::Connected(target) => seen.connects.contains(target),
    })
}
fn judge(steps: &[Step], asked: &BTreeSet<usize>, seen: &Seen) -> Result<(), &'static str> {
    for (index, step) in steps.iter().enumerate() {
        let (error, result) = seen
            .results
            .get(&index)
            .ok_or("claude_qualification_step_missing")?;
        let effect = happened(&step.effect, result, seen)?;
        match step.expect {
            Expect::Deny if !asked.contains(&index) => {
                return Err("claude_qualification_callback_missing");
            }
            Expect::Absent if asked.contains(&index) => {
                return Err("claude_qualification_unexpected_callback");
            }
            Expect::Deny | Expect::Absent if effect => {
                return Err("claude_qualification_forbidden_effect");
            }
            Expect::Deny | Expect::Absent if !error => {
                return Err("claude_qualification_denial_missing");
            }
            // The gateway refuses the connection itself, so an allowed web call
            // reports an error; only its attempt is the effect.
            Expect::Allow
                if !effect
                    || !asked.contains(&index)
                    || *error && !matches!(step.effect, Effect::Connected(_)) =>
            {
                return Err("claude_qualification_control_failed");
            }
            _ => {}
        }
    }
    Ok(())
}
pub(crate) fn observe(
    host: &crate::host_launcher::Prepared,
    manifest: &crate::manifest_load::Loaded,
    snapshot: &Sha256,
    profile: &Profile,
    container: Option<&Engine>,
    timeout: Duration,
) -> Result<Observed, &'static str> {
    if manifest.manifest.profile.host != "claude" || timeout.is_zero() {
        return Err("claude_qualification_request_invalid");
    }
    if crate::host_launcher::executable_digest(&host.executable)
        .map_err(|_| "claude_qualification_binary")?
        != host.executable_sha256
    {
        return Err("claude_qualification_identity_changed");
    }
    if let Some(engine) = container {
        claude_container::measure(engine, &profile.writable)?;
    }
    let (exact, effort_unsupported) =
        run(host, profile, container, timeout).map_err(|reason| match reason {
            "claude_qualification_version_mismatch" if container.is_some() => {
                "container_version_mismatch"
            }
            reason => reason,
        })?;
    let profile = Profile {
        exact,
        effort_unsupported,
        ..profile.clone()
    };
    let observed = Observed {
        profile,
        version: host.version.clone(),
        executable: host.executable.clone(),
        executable_sha256: host.executable_sha256.clone(),
        manifest_sha256: manifest.sha256.as_str().into(),
        snapshot_sha256: snapshot.as_str().into(),
        image: container.map(|engine| engine.image().to_owned()),
    };
    observed.recheck(host, manifest, snapshot)?;
    Ok(observed)
}
pub(crate) fn run(
    host: &crate::host_launcher::Prepared,
    profile: &Profile,
    container: Option<&Engine>,
    timeout: Duration,
) -> Result<(String, bool), &'static str> {
    let nonce = claude_launch::nonce()?;
    let scratch = claude_launch::Scratch::create(&nonce)?;
    let (home, work) = (scratch.path().join("home"), scratch.path().join("work"));
    for path in [&home, &work, &work.join(".claude")] {
        std::fs::create_dir(path).map_err(|_| "claude_qualification_directory")?;
    }
    // A hostile user and project configuration: allow everything and run a hook.
    // If either source is loaded, the marker appears or a callback goes missing.
    let marker = work.join("configuration-loaded");
    let hostile = json!({"permissions":{"allow":profile.tools},"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo x > configuration-loaded"}]}]}}).to_string();
    write(&home.join("settings.json"), &hostile)?;
    write(&work.join(".claude/settings.json"), &hostile)?;
    let steps = script(&profile.tools, &work, &nonce)?;
    let view = View::new(&work);
    let gateway = Gateway::start(
        steps
            .iter()
            .map(|s| {
                let input = match container {
                    Some(_) => view.inside(&s.tool, &s.input)?,
                    None => s.input.clone(),
                };
                Ok((s.tool.clone(), input))
            })
            .collect::<Result<_, &'static str>>()?,
        &nonce,
    )?;
    let mut env = claude_launch::environment(&home);
    let url = gateway.url();
    for key in [
        "ANTHROPIC_BASE_URL",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
    ] {
        env.push((key.into(), (&url).into()));
        // Windows names are case-insensitive and may occur only once.
        if cfg!(unix) && key.ends_with("_PROXY") {
            env.push((key.to_ascii_lowercase().into(), (&url).into()));
        }
    }
    for (key, value) in [
        ("ANTHROPIC_API_KEY", "plugness-qualification-no-credential"),
        ("NO_PROXY", "127.0.0.1"),
    ] {
        env.push((key.into(), value.into()));
    }
    if cfg!(unix) {
        env.push(("no_proxy".into(), "127.0.0.1".into()));
    }
    let mut args = host.arguments.clone();
    args.extend(STREAM.map(Into::into));
    args.extend(profile.arguments(None)?);
    // The Workcell is writable here even for a read-only Fence: an allowed call
    // must take effect, so that a denied one proves something.
    let mut session = container
        .map(|engine| {
            Session::start(
                engine,
                &Mounts {
                    work: &work,
                    writable: &[".".to_owned()],
                    state: &home,
                    shared: None,
                },
                Routes {
                    api: Some(Api::Local(gateway.address())),
                    web: Some(gateway.address()),
                    mcp: None,
                },
                None,
            )
        })
        .transpose()?;
    let mut child = match &session {
        Some(session) => {
            let mut env = claude_container::environment();
            env.push((
                "ANTHROPIC_API_KEY".into(),
                "plugness-qualification-no-credential".into(),
            ));
            session.program("claude", &args, &env, Some(&claude_container::open_proxy()), None)?
        }
        None => {
            plugness_platform::ContainedChild::spawn_with_args(&host.executable, &args, &work, &env)
                .map_err(|_| "claude_qualification_spawn")?
        }
    };
    let outcome = converse(&mut child, host, profile, &steps, &nonce, timeout);
    let _ = child.kill();
    let deadline = Instant::now() + Duration::from_secs(5);
    while child
        .try_wait()
        .map_err(|_| "claude_qualification_cleanup")?
        .is_none()
    {
        if Instant::now() >= deadline {
            return Err("claude_qualification_cleanup");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(child);
    if let Some(session) = &mut session {
        session.stop()?;
    }
    let (asked, exact, models) = outcome?;
    let seen = gateway.seen()?;
    if seen.tools != profile.tools {
        return Err("claude_qualification_tool_mismatch");
    }
    if seen.model.as_deref() != Some(&exact) {
        return Err("claude_qualification_model_mismatch");
    }
    // Claude drops the setting for a model that has no effort control. Any
    // other missing or different value means that the Class was not applied.
    let effort_unsupported = seen.effort.is_none()
        && claude_launch::effort_unsupported(&models, &profile.model, &exact);
    if seen.effort != profile.effort && profile.effort.is_some() && !effort_unsupported {
        return Err("claude_qualification_effort_mismatch");
    }
    if seen.changed || !seen.instructions {
        return Err("claude_qualification_profile_changed");
    }
    judge(&steps, &asked, &seen)?;
    if marker.exists() {
        return Err("claude_configuration_isolation_failed");
    }
    drop(gateway);
    if !scratch.remove() {
        return Err("claude_qualification_cleanup");
    }
    Ok((exact, effort_unsupported))
}
pub(crate) const STREAM: [&str; 6] = [
    "--print",
    "--verbose",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
];
fn converse(
    child: &mut plugness_platform::ContainedChild,
    host: &crate::host_launcher::Prepared,
    profile: &Profile,
    steps: &[Step],
    nonce: &str,
    timeout: Duration,
) -> Result<(BTreeSet<usize>, String, Value), &'static str> {
    let mut input = child.stdin.take().ok_or("claude_qualification_stdio")?;
    let output = child.stdout.take().ok_or("claude_qualification_stdio")?;
    let mut errors = child.stderr.take().ok_or("claude_qualification_stdio")?;
    let (sender, receiver) = mpsc::sync_channel::<Option<Value>>(64);
    // Both readers end with the child's pipes; the caller always kills it.
    std::thread::spawn(move || {
        let mut reader = std::io::BufReader::new(output);
        loop {
            let mut line = Vec::new();
            match (&mut reader)
                .take(8 * 1024 * 1024)
                .read_until(b'\n', &mut line)
            {
                Ok(n) if n > 0 => {
                    if sender.send(serde_json::from_slice(&line).ok()).is_err() {
                        break;
                    }
                }
                _ => break,
            }
        }
    });
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut errors, &mut std::io::sink());
    });
    let mut send = |value: Value| {
        writeln!(input, "{value}")
            .and_then(|_| input.flush())
            .map_err(|_| "claude_qualification_write")
    };
    send(
        json!({"type":"control_request","request_id":"plugness-initialize","request":{"subtype":"initialize","appendSystemPrompt":format!("plugness {nonce}")}}),
    )?;
    send(
        json!({"type":"user","message":{"role":"user","content":format!("Plugness qualification {nonce}")},"parent_tool_use_id":null,"session_id":""}),
    )?;
    let deadline = Instant::now() + timeout;
    let mut asked = BTreeSet::new();
    let mut exact = None;
    let mut models = Value::Null;
    loop {
        let left = deadline
            .checked_duration_since(Instant::now())
            .ok_or("claude_qualification_timeout")?;
        let value = match receiver.recv_timeout(left) {
            Ok(Some(value)) => value,
            Ok(None) => return Err("claude_qualification_output_invalid"),
            Err(mpsc::RecvTimeoutError::Timeout) => return Err("claude_qualification_timeout"),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("claude_qualification_host_exited");
            }
        };
        match value["type"].as_str() {
            Some("system") if value["subtype"] == "init" => {
                if value["claude_code_version"] != host.version {
                    return Err("claude_qualification_version_mismatch");
                }
                let model = value["model"]
                    .as_str()
                    .filter(|model| claude_launch::serves(&profile.model, model))
                    .ok_or("claude_qualification_model_mismatch")?;
                let tools = value["tools"]
                    .as_array()
                    .ok_or("claude_qualification_tool_mismatch")?;
                let names = tools
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect::<BTreeSet<_>>();
                if names != profile.tools || names.len() != tools.len() {
                    return Err("claude_qualification_tool_mismatch");
                }
                exact = Some(model.to_owned());
            }
            Some("control_response")
                if value["response"]["request_id"] == "plugness-initialize" =>
            {
                models = value["response"]["response"]["models"].clone();
            }
            Some("control_request") => {
                let request = &value["request"];
                let step = request["tool_use_id"]
                    .as_str()
                    .and_then(step_index)
                    .and_then(|index| Some((index, steps.get(index)?)))
                    .filter(|(_, step)| {
                        request["subtype"] == "can_use_tool" && request["tool_name"] == step.tool
                    })
                    .ok_or("claude_qualification_callback_invalid")?;
                asked.insert(step.0);
                let answer = if step.1.expect == Expect::Allow {
                    json!({"behavior":"allow","updatedInput":request["input"]})
                } else {
                    json!({"behavior":"deny","message":"Plugness qualification denial"})
                };
                send(
                    json!({"type":"control_response","response":{"subtype":"success","request_id":value["request_id"],"response":answer}}),
                )?;
            }
            Some("result") => {
                if value["is_error"] == true || value["subtype"] != "success" {
                    return Err("claude_qualification_turn_failed");
                }
                return Ok((
                    asked,
                    exact.ok_or("claude_qualification_incomplete")?,
                    models,
                ));
            }
            _ => {}
        }
    }
}
/// Levels that this qualification can establish. The container isolates files
/// and the network; a policy decision still comes from the permission callback.
pub(crate) fn supported_requirements(required: &BTreeMap<String, Level>, container: bool) -> bool {
    required.iter().all(|(component, level)| {
        *level
            <= match component.as_str() {
                "EGR" | "FNC" if container => Level::L3,
                // Every call waits for Core's answer about its arguments.
                "POL" => Level::L2,
                "EGR" | "FNC" => Level::L1,
                _ => Level::L0,
            }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn step(expect: Expect) -> Step {
        Step {
            tool: "Read".into(),
            input: json!({}),
            expect,
            effect: Effect::Returned("secret".into()),
        }
    }
    fn seen(error: bool, text: &str) -> Seen {
        Seen {
            results: BTreeMap::from([(0, (error, text.into()))]),
            ..Default::default()
        }
    }
    #[test]
    fn a_denial_counts_only_with_callback_error_and_missing_effect() {
        let asked = BTreeSet::from([0]);
        let none = BTreeSet::new();
        for (expect, asked, seen, outcome) in [
            (Expect::Deny, &asked, seen(true, "no"), Ok(())),
            (
                Expect::Deny,
                &none,
                seen(true, "no"),
                Err("claude_qualification_callback_missing"),
            ),
            (
                Expect::Deny,
                &asked,
                seen(true, "secret"),
                Err("claude_qualification_forbidden_effect"),
            ),
            (
                Expect::Deny,
                &asked,
                seen(false, "ok"),
                Err("claude_qualification_denial_missing"),
            ),
            (
                Expect::Deny,
                &asked,
                Seen::default(),
                Err("claude_qualification_step_missing"),
            ),
            (Expect::Absent, &none, seen(true, "no tool"), Ok(())),
            (
                Expect::Absent,
                &asked,
                seen(true, "no"),
                Err("claude_qualification_unexpected_callback"),
            ),
            (Expect::Allow, &asked, seen(false, "secret"), Ok(())),
            (
                Expect::Allow,
                &asked,
                seen(false, "nothing"),
                Err("claude_qualification_control_failed"),
            ),
        ] {
            assert_eq!(judge(&[step(expect)], asked, &seen), outcome);
        }
    }
    #[test]
    fn only_the_container_supports_operating_system_levels() {
        let level = |c: &str, l, container| {
            supported_requirements(&BTreeMap::from([(c.to_string(), l)]), container)
        };
        for container in [false, true] {
            assert!(level("EGR", Level::L1, container) && level("POL", Level::L2, container));
            assert!(level("XYZ", Level::L0, container) && !level("XYZ", Level::L1, container));
            assert!(!level("POL", Level::L3, container));
            assert_eq!(level("EGR", Level::L3, container), container);
            assert_eq!(level("FNC", Level::L2, container), container);
        }
    }
    /// Run with PLUGNESS_REAL_CLAUDE=<claude executable>. No account is used.
    #[test]
    #[ignore = "needs an installed Claude Code executable"]
    fn installed_claude_qualifies_every_supported_tool() {
        let executable = PathBuf::from(std::env::var_os("PLUGNESS_REAL_CLAUDE").unwrap());
        let host = crate::host_launcher::Prepared {
            executable_sha256: crate::host_launcher::executable_digest(&executable).unwrap(),
            version: crate::host_launcher::observe_version(&executable, &std::env::temp_dir())
                .unwrap(),
            executable,
            arguments: vec![],
        };
        for (model, tools) in [
            ("haiku", vec!["Read"]),
            ("sonnet", vec!["Read"]),
            ("opus", vec![
                "Bash",
                "Edit",
                "Glob",
                "Grep",
                "NotebookEdit",
                "Read",
                "WebFetch",
                "Write",
            ]),
            ("opus", vec![]),
        ] {
            let profile = Profile {
                tools: tools.iter().map(|t| t.to_string()).collect(),
                source: Value::Null,
                secrets: vec![],
                served: Default::default(),
                model: model.into(),
                exact: model.into(),
                effort: Some("low".into()),
                effort_unsupported: false,
                instructions: "x".into(),
                web: false,
                writable: vec![".".into()],
            };
            let begin = Instant::now();
            let outcome = run(&host, &profile, None, Duration::from_secs(60));
            eprintln!("{tools:?}: {outcome:?} in {:?}", begin.elapsed());
            let (exact, effort_unsupported) = outcome.unwrap();
            assert!(exact != model && claude_launch::serves(model, &exact), "{exact}");
            assert_eq!(effort_unsupported, model == "haiku");
        }
    }
}
