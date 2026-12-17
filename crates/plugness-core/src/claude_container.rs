//! Operating-system isolation (L3) for an agent program: a Linux container that the
//! operator supplies as a pinned image (DR-EGR-10). The container has no
//! network. Its only connection is the standard input and output of its first
//! process, and this process decides where each stream goes: the model API with
//! credentials added outside, Core's MCP server, or the session's Egress proxy.
//! The container ends when that input closes, so it cannot outlive its owner.
use crate::{
    claude_container_stream::{self as stream, Routes, Writer},
    claude_launch::{self, Profile, Scratch},
    hook_invocation::Guard,
};
use plugness_platform::ContainedChild;
use plugness_types::Level;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const BRIDGE: &str = include_str!("claude_container/bridge.js");
const PROBE: &str = include_str!("claude_container/probe.js");
const MCP: &str = include_str!("claude_container/mcp.js");
pub(crate) const WORK: &str = "/work";
pub(crate) const STATE: &str = "/state";
const UNREADABLE: &str = "container_mount_unreadable";
pub(crate) const API: &str = "http://127.0.0.1:41000";
const WEB: &str = "127.0.0.1:41001";
const PREFIX: &str = "plugness-agent-";
const COMMAND: Duration = Duration::from_secs(30);
const UNAVAILABLE: &str = "container_engine_unavailable";

/// Each agent program has its own image: both come from the operator.
const IMAGES: [(&str, &str, &str); 2] = [
    ("claude", "PLUGNESS_CLAUDE_IMAGE", "Claude Code"),
    ("codex", "PLUGNESS_CODEX_IMAGE", "Codex CLI"),
];
fn image(host: &str) -> Option<String> {
    let (_, variable, _) = IMAGES.iter().find(|(name, _, _)| *name == host)?;
    std::env::var(variable).ok().filter(|v| !v.is_empty())
}
/// The container is the only profile above application level for both hosts.
fn isolated(levels: &BTreeMap<String, Level>) -> bool {
    ["EGR", "FNC"].iter().any(|name| levels.get(*name).is_some_and(|level| *level > Level::L1))
}
/// A program that Bash starts may open connections, and only in a container can
/// such a connection not leave by another way than the proxy.
pub(crate) fn required(profile: &Profile, levels: &BTreeMap<String, Level>) -> bool {
    profile.web || isolated(levels)
}
/// The engine for this run. A shell is useful only inside the container, so a
/// Blueprint with Bash uses it whenever an image is configured.
pub(crate) fn select(
    profile: &Profile,
    levels: &BTreeMap<String, Level>,
) -> Result<Option<Engine>, &'static str> {
    let needed = required(profile, levels);
    match image("claude") {
        Some(image) if needed || profile.tools.contains("Bash") => Engine::open(&image).map(Some),
        None if needed => Err("container_required"),
        _ => Ok(None),
    }
}
/// Codex only asks; Core runs every tool outside the container. So the image
/// matters only when a level above L1 is required.
pub(crate) fn select_codex(levels: &BTreeMap<String, Level>) -> Result<Option<Engine>, &'static str> {
    if !isolated(levels) {
        return Ok(None);
    }
    Engine::open(&image("codex").ok_or("container_required")?).map(Some)
}
/// What the operator can do about a refused container run.
pub(crate) fn advice(reason: &str, host: &str) -> Option<String> {
    let (program, variable, product) = IMAGES.into_iter().find(|(name, _, _)| *name == host)?;
    Some(match reason {
        "container_required" => format!(
            "This Blueprint requires operating-system isolation (L2 or L3){}. {product} gets it only in a Linux container. Build an image that contains {product} and set {variable} to its sha256 ID.",
            if host == "claude" { " or network access for Bash" } else { "" }
        ),
        "container_image_invalid" => format!(
            "Set {variable} to an exact image: sha256:<64 hex digits> or name@sha256:<64 hex digits>. A tag can move, so it is not accepted."
        ),
        UNAVAILABLE => {
            "Docker did not answer. Start Docker Desktop or the Docker service and run again. PLUGNESS_DOCKER_EXECUTABLE selects another docker executable.".into()
        }
        "container_engine_remote" => {
            "The selected Docker context is on another machine. The container needs the Workcell of this machine, so select the local engine.".into()
        }
        "container_image_missing" => format!(
            "The image in {variable} is not on this machine. Plugness never downloads an image; build or pull it first."
        ),
        "container_image_unsupported" => {
            "The image must be a Linux image and must not declare a VOLUME.".into()
        }
        "container_start" => format!(
            "The container did not start. The image must provide node, sh and {program} on its PATH."
        ),
        UNREADABLE => {
            "The container cannot read the project folder. Docker Desktop on Windows does not share a folder that is more than 16 levels below the drive, and Plugness adds 5 levels to the project folder. Move the project so that its path has at most 11 levels after C:\\.".into()
        }
        "container_fence_path" => {
            "Every directory in fence.paths must exist inside the Workcell before the container starts.".into()
        }
        "container_version_mismatch" => format!(
            "The image contains another version of {product} than the installed one. Build the image with the version that `{program} --version` prints."
        ),
        _ => return None,
    })
}

#[derive(Clone, Debug)]
pub(crate) struct Engine {
    docker: PathBuf,
    endpoint: String,
    image: String,
}
fn hex(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
fn digest(value: &str) -> bool {
    value.strip_prefix("sha256:").is_some_and(|v| hex(v, 64))
}
/// Only content-addressed references: the qualified image is the one that runs.
fn exact(image: &str) -> bool {
    match image.split_once('@') {
        None => digest(image),
        Some((name, value)) => {
            digest(value)
                && name.starts_with(|c: char| c.is_ascii_alphanumeric())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
        }
    }
}
fn docker() -> Result<PathBuf, &'static str> {
    if let Some(path) = std::env::var_os("PLUGNESS_DOCKER_EXECUTABLE") {
        return Some(PathBuf::from(path))
            .filter(|p| p.is_absolute() && p.is_file())
            .ok_or(UNAVAILABLE);
    }
    // Fixed installation paths: an agent may be able to write a PATH directory.
    #[cfg(windows)]
    let mut candidates = std::env::var_os("ProgramFiles")
        .map(|base| PathBuf::from(base).join("Docker/Docker/resources/bin/docker.exe"))
        .into_iter();
    #[cfg(not(windows))]
    let mut candidates = ["/usr/bin/docker", "/usr/local/bin/docker"]
        .map(PathBuf::from)
        .into_iter();
    candidates.find(|p| p.is_file()).ok_or(UNAVAILABLE)
}
fn client_environment() -> Vec<(OsString, OsString)> {
    [
        "SystemRoot",
        "USERPROFILE",
        "HOME",
        "DOCKER_HOST",
        "DOCKER_CONTEXT",
        "DOCKER_CONFIG",
    ]
    .into_iter()
    .filter_map(|key| Some((key.into(), std::env::var_os(key)?)))
    .collect()
}
impl Engine {
    pub(crate) fn open(image: &str) -> Result<Self, &'static str> {
        if !exact(image) {
            return Err("container_image_invalid");
        }
        let mut engine = Self {
            docker: docker()?,
            endpoint: String::new(),
            image: image.into(),
        };
        let endpoint = engine
            .run(&["context", "inspect", "--format", "{{.Endpoints.docker.Host}}"])
            .map_err(|_| UNAVAILABLE)?;
        let endpoint = endpoint.trim();
        if !endpoint.starts_with("npipe:////./") && !endpoint.starts_with("unix://") {
            return Err("container_engine_remote");
        }
        engine.endpoint = endpoint.into();
        engine.answers()?;
        let found = engine
            .run(&["image", "inspect", "--format", "{{json .}}", image])
            .map_err(|_| "container_image_missing")?;
        let found: Value =
            serde_json::from_str(&found).map_err(|_| "container_image_missing")?;
        let volumes = &found["Config"]["Volumes"];
        if found["Os"] != "linux" || volumes.as_object().is_some_and(|v| !v.is_empty()) {
            return Err("container_image_unsupported");
        }
        engine.image = found["Id"]
            .as_str()
            .filter(|id| digest(id))
            .ok_or("container_image_missing")?
            .into();
        Ok(engine)
    }
    pub(crate) fn image(&self) -> &str {
        &self.image
    }
    fn answers(&self) -> Result<(), &'static str> {
        self.run(&["version", "--format", "{{.Server.Version}}"])
            .map(|_| ())
            .map_err(|_| UNAVAILABLE)
    }
    fn arguments<S: AsRef<str>>(&self, args: &[S]) -> Vec<OsString> {
        let mut all: Vec<OsString> = Vec::new();
        if !self.endpoint.is_empty() {
            all.extend(["--host".into(), self.endpoint.clone().into()]);
        }
        all.extend(args.iter().map(|a| a.as_ref().into()));
        all
    }
    fn directory(&self) -> Result<&Path, &'static str> {
        self.docker.parent().ok_or(UNAVAILABLE)
    }
    fn run(&self, args: &[&str]) -> Result<String, &'static str> {
        let output = crate::connector_gateway::run(
            &self.docker,
            &self.arguments(args),
            self.directory()?,
            &client_environment(),
            b"",
            COMMAND,
            4 * 1024 * 1024,
        )?;
        String::from_utf8(output).map_err(|_| UNAVAILABLE)
    }
    fn spawn(
        &self,
        args: &[String],
        extra: Vec<(OsString, OsString)>,
    ) -> Result<ContainedChild, &'static str> {
        let mut env = client_environment();
        env.extend(extra);
        ContainedChild::spawn_with_args(&self.docker, &self.arguments(args), self.directory()?, &env)
            .map_err(|_| "container_start")
    }
}

pub(crate) struct Mounts<'a> {
    pub work: &'a Path,
    /// Relative to the Workcell; "." is all of it and an empty list is nothing.
    pub writable: &'a [String],
    pub state: &'a Path,
    pub shared: Option<&'a crate::shared_area::Area>,
}
struct Mount {
    source: PathBuf,
    target: String,
    writable: bool,
}
impl Mount {
    /// Docker reads this value as one CSV record, so a comma needs quotes.
    fn argument(&self) -> Result<String, &'static str> {
        const INVALID: &str = "container_mount";
        let source = crate::agent_auth::native_path(&self.source);
        let source = source.to_str().ok_or(INVALID)?;
        if source.contains(['"', '\n', '\r']) || self.target.contains([',', '"', '\n', '\r']) {
            return Err(INVALID);
        }
        let readonly = if self.writable { "" } else { ",readonly" };
        Ok(format!(
            "type=bind,\"source={source}\",target={}{readonly}",
            self.target
        ))
    }
}
/// The Fence as bind mounts: a read-only Workcell with its writable parts.
fn plan(mounts: &Mounts<'_>) -> Result<Vec<Mount>, &'static str> {
    const INVALID: &str = "container_fence_path";
    let open = |path: &Path| {
        plugness_platform::DirectoryBinding::open(path)
            .map(|binding| binding.path().to_owned())
            .map_err(|_| INVALID)
    };
    let work = open(mounts.work)?;
    let whole = mounts.writable.iter().any(|path| path == ".");
    let mut all = vec![Mount {
        source: work.clone(),
        target: WORK.into(),
        writable: whole,
    }];
    for path in mounts.writable.iter().filter(|_| !whole) {
        let source = open(&work.join(path))?;
        if !plugness_platform::path_within(&source, &work).map_err(|_| INVALID)? {
            return Err(INVALID);
        }
        all.push(Mount {
            source,
            target: format!("{WORK}/{}", path.trim_end_matches('/')),
            writable: true,
        });
    }
    all.push(Mount {
        source: open(mounts.state)?,
        target: STATE.into(),
        writable: true,
    });
    if let Some(area) = mounts.shared {
        all.push(Mount {
            source: open(&area.directory())?,
            target: crate::shared_area::INSIDE.into(),
            writable: false,
        });
        if let Some(target) = area.own_inside() {
            all.push(Mount {
                source: open(&area.own())?,
                target,
                writable: true,
            });
        }
    }
    Ok(all)
}
/// Docker Desktop maps file ownership itself. A native engine does not, so
/// there the container runs under the caller's own identity.
fn user() -> String {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        if let Some(own) = std::fs::metadata("/proc/self").ok().filter(|own| own.uid() != 0) {
            return format!("{}:{}", own.uid(), own.gid());
        }
    }
    "1000:1000".into()
}

pub(crate) struct Session {
    engine: Engine,
    name: String,
    bridge: Mutex<ContainedChild>,
    /// The container's input. The stream workers hold clones of it.
    _writer: Writer,
    record: Option<PathBuf>,
    stopped: bool,
}
impl Session {
    /// `record` lets a later process remove the container of a killed owner.
    pub(crate) fn start(
        engine: &Engine,
        mounts: &Mounts<'_>,
        routes: Routes,
        record: Option<PathBuf>,
    ) -> Result<Self, &'static str> {
        let name = format!("{PREFIX}{}", claude_launch::nonce()?);
        let planned = plan(mounts)?;
        let mut args: Vec<String> = [
            "run", "--interactive", "--rm", "--init", "--pull", "never", "--log-driver", "none",
            "--network", "none", "--read-only", "--cap-drop", "ALL", "--security-opt",
            "no-new-privileges", "--pids-limit", "512", "--memory", "4g", "--tmpfs",
            "/tmp:rw,nosuid,nodev,mode=1777,size=1g", "--workdir", WORK, "--entrypoint", "node",
        ]
        .map(str::to_owned)
        .into();
        args.extend(["--name".into(), name.clone(), "--user".into(), user()]);
        for mount in &planned {
            args.extend(["--mount".into(), mount.argument()?]);
        }
        args.extend([engine.image.clone(), "-e".into(), BRIDGE.into()]);
        args.extend(planned.iter().map(|mount| mount.target.clone()));
        if let Some(path) = &record {
            let body = json!({"schema":1,"name":name}).to_string();
            crate::private_state::write(path, body.as_bytes(), path.exists())
                .map_err(|_| "container_record")?;
        }
        let mut bridge = engine.spawn(&args, vec![])?;
        let (input, output, mut errors) =
            match (bridge.stdin.take(), bridge.stdout.take(), bridge.stderr.take()) {
                (Some(input), Some(output), Some(errors)) => (input, output, errors),
                _ => return Err("container_start"),
            };
        std::thread::spawn(move || std::io::copy(&mut errors, &mut std::io::sink()));
        let writer = Arc::new(Mutex::new(input));
        let (sender, ready) = mpsc::channel();
        let shared = writer.clone();
        std::thread::spawn(move || stream::dispatch(output, shared, routes, sender));
        // From here on every early return removes the container.
        let session = Self {
            engine: engine.clone(),
            name,
            bridge: Mutex::new(bridge),
            _writer: writer,
            record,
            stopped: false,
        };
        let report = ready
            .recv_timeout(COMMAND)
            .map_err(|_| "container_start")?;
        inside(&report, &planned)?;
        let state = session
            .engine
            .run(&["container", "inspect", "--format", "{{json .}}", &session.name])
            .map_err(|_| "container_inspect")?;
        let state: Value = serde_json::from_str(&state).map_err(|_| "container_inspect")?;
        outside(&state, &session.engine.image, &planned)?;
        Ok(session)
    }
    /// The program as the standard streams of one docker client: its own
    /// protocol passes unchanged. `token` marks that client for recovery.
    pub(crate) fn program(
        &self,
        program: &'static str,
        arguments: &[OsString],
        environment: &[(String, String)],
        proxy: Option<&str>,
        token: Option<&str>,
    ) -> Result<ContainedChild, &'static str> {
        let mut args: Vec<String> = ["exec", "--interactive", "--workdir", WORK]
            .map(str::to_owned)
            .into();
        for (key, value) in environment {
            args.extend(["--env".into(), format!("{key}={value}")]);
        }
        let mut extra: Vec<(OsString, OsString)> = Vec::new();
        let mut script = format!("exec {program} \"$@\"");
        if let Some(proxy) = proxy {
            // It carries the proxy's session token, so it never becomes an
            // argument, which other processes of this machine could read.
            extra.push(("PLUGNESS_WEB_PROXY".into(), proxy.into()));
            args.extend(["--env".into(), "PLUGNESS_WEB_PROXY".into()]);
            script = format!(
                "p=$PLUGNESS_WEB_PROXY; unset PLUGNESS_WEB_PROXY; export HTTP_PROXY=$p HTTPS_PROXY=$p http_proxy=$p https_proxy=$p NO_PROXY=127.0.0.1 no_proxy=127.0.0.1; {script}"
            );
        }
        if let Some(token) = token {
            extra.push(("PLUGNESS_PROCESS_GROUP_TOKEN".into(), token.into()));
        }
        args.extend([self.name.clone(), "sh".into(), "-c".into(), script, "sh".into()]);
        for argument in arguments {
            args.push(argument.to_str().ok_or("container_argument")?.into());
        }
        self.engine.spawn(&args, extra)
    }
    fn probe(&self, write: &[String]) -> Result<Value, &'static str> {
        let request = json!({"write":write}).to_string();
        let output = self
            .engine
            .run(&["exec", "--workdir", WORK, &self.name, "node", "-e", PROBE, &request])
            .map_err(|_| "container_probe")?;
        serde_json::from_str(&output).map_err(|_| "container_probe")
    }
    /// What `<program> --version` prints in this container.
    pub(crate) fn version(&self, program: &str) -> Result<String, &'static str> {
        self.engine
            .run(&["exec", &self.name, program, "--version"])
            .map_err(|_| "container_start")
    }
    pub(crate) fn running(&self) -> bool {
        self.bridge
            .lock()
            .is_ok_and(|mut child| child.try_wait().is_ok_and(|status| status.is_none()))
    }
    /// Killing the docker client closes the container's input. The removal is
    /// confirmed as well: no process inside may survive the session.
    pub(crate) fn stop(&mut self) -> Result<(), &'static str> {
        if self.stopped {
            return Ok(());
        }
        if let Ok(mut bridge) = self.bridge.lock() {
            let _ = bridge.kill();
        }
        remove(&self.engine, &self.name)?;
        self.stopped = true;
        if let Some(record) = &self.record {
            let _ = std::fs::remove_file(record);
        }
        Ok(())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
fn remove(engine: &Engine, name: &str) -> Result<(), &'static str> {
    let filter = format!("name={name}");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        // An already removed container is no error here; the listing decides.
        let _ = engine.run(&["rm", "--force", name]);
        let left = engine
            .run(&["ps", "--all", "--quiet", "--filter", &filter])
            .map_err(|_| "container_cleanup")?;
        if left.trim().is_empty() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("container_cleanup");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
pub(crate) fn record_path(root: &Path, session: &str) -> PathBuf {
    root.join(format!(".plugness/state/sessions/{session}/container.json"))
}
/// Recovery after the owner was killed. The container has lost its input then
/// and ends by itself, so an engine that does not answer is no obstacle.
pub(crate) fn reclaim(root: &Path, session: &str) -> Result<(), &'static str> {
    const INVALID: &str = "container_record";
    let path = record_path(root, session);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(INVALID),
    };
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    let name = value["name"]
        .as_str()
        .filter(|name| name.strip_prefix(PREFIX).is_some_and(|id| hex(id, 32)))
        .ok_or(INVALID)?;
    if let Ok(docker) = docker() {
        let engine = Engine {
            docker,
            endpoint: String::new(),
            image: String::new(),
        };
        if engine.answers().is_ok() {
            remove(&engine, name)?;
        }
    }
    let _ = std::fs::remove_file(path);
    Ok(())
}

const OPENED: &str = "container_isolation";
/// The container's own kernel view, read before any agent code runs in it.
fn inside(report: &Value, planned: &[Mount]) -> Result<(), &'static str> {
    if report["readable"] != true {
        return Err(UNREADABLE);
    }
    let text = |key: &str| report[key].as_str().ok_or(OPENED);
    let status = text("status")?;
    let field = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
            .map(str::trim)
            .ok_or(OPENED)
    };
    for name in ["CapEff", "CapPrm", "CapBnd", "CapAmb"] {
        if u64::from_str_radix(field(name)?, 16) != Ok(0) {
            return Err(OPENED);
        }
    }
    if field("NoNewPrivs")? != "1"
        || field("Seccomp")? != "2"
        || field("Uid")?.split_whitespace().any(|id| id == "0")
    {
        return Err(OPENED);
    }
    // The kernel creates inactive tunnel devices in every network namespace.
    // They have no address and no route, which the connection probe confirms.
    let mut interfaces = text("interfaces")?
        .lines()
        .filter_map(|line| line.split_once(':').map(|(name, _)| name.trim()));
    if !interfaces.all(|name| {
        ["lo", "tunl0", "gre0", "gretap0", "erspan0", "ip_vti0", "ip6_vti0", "sit0", "ip6tnl0", "ip6gre0"]
            .contains(&name)
    }) {
        return Err(OPENED);
    }
    // Kernel file systems and memory belong to this container alone.
    const PRIVATE: [&str; 7] = ["proc", "sysfs", "tmpfs", "devpts", "mqueue", "cgroup", "cgroup2"];
    let mut root = false;
    let mut seen = BTreeSet::new();
    for line in text("mounts")?.lines() {
        let (fields, system) = line.split_once(" - ").ok_or(OPENED)?;
        let fields = fields.split_whitespace().collect::<Vec<_>>();
        let [_, _, _, _, target, options, ..] = fields[..] else {
            return Err(OPENED);
        };
        let writable = options.split(',').any(|option| option == "rw");
        if target == "/" {
            root = !writable;
        }
        if let Some(mount) = planned.iter().find(|m| escape(&m.target) == target) {
            if mount.writable != writable {
                return Err(OPENED);
            }
            seen.insert(target);
        } else if writable && !PRIVATE.contains(&system.split_whitespace().next().unwrap_or("")) {
            return Err(OPENED);
        }
    }
    if root && seen.len() == planned.len() {
        Ok(())
    } else {
        Err(OPENED)
    }
}
/// mountinfo writes these characters as octal escapes.
fn escape(path: &str) -> String {
    path.replace('\\', "\\134").replace(' ', "\\040").replace('\t', "\\011")
}
/// The engine's account of the same container.
fn outside(state: &Value, image: &str, planned: &[Mount]) -> Result<(), &'static str> {
    let host = &state["HostConfig"];
    let empty = |value: &Value| value.is_null() || *value == json!([]);
    let mounts = state["Mounts"].as_array().ok_or(OPENED)?;
    let expected = planned
        .iter()
        .map(|m| (m.target.as_str(), m.writable))
        .collect::<BTreeSet<_>>();
    let actual = mounts
        .iter()
        .filter(|m| m["Type"] == "bind")
        .filter_map(|m| Some((m["Destination"].as_str()?, m["RW"].as_bool()?)))
        .collect::<BTreeSet<_>>();
    if state["Image"] == image
        && host["NetworkMode"] == "none"
        && host["ReadonlyRootfs"] == true
        && host["Privileged"] == false
        && host["CapDrop"] == json!(["ALL"])
        && ["CapAdd", "Devices", "DeviceRequests"].iter().all(|key| empty(&host[*key]))
        && host["PidMode"] == ""
        && host["IpcMode"] != "host"
        && host["UsernsMode"] != "host"
        && actual == expected
        && mounts.len() == expected.len()
    {
        Ok(())
    } else {
        Err(OPENED)
    }
}
fn judge(result: &Value, allowed: &[String], denied: &[String]) -> Result<(), &'static str> {
    // Without these two effects a failed attempt would prove nothing.
    if result["loopback"] != "CONNECTED" || allowed.iter().any(|p| result["write"][p] != "WRITTEN") {
        return Err("container_probe_control");
    }
    let attempts = result["connect"].as_object().ok_or("container_probe")?;
    // "No route" is the kernel's own answer. A timeout could have any cause.
    let unroutable = |code: &Value| {
        matches!(code.as_str(), Some("ENETUNREACH" | "EADDRNOTAVAIL" | "EAFNOSUPPORT"))
    };
    if attempts.len() != 3
        || !attempts.values().all(unroutable)
        || result["name"].as_str().is_none_or(|code| code == "RESOLVED")
    {
        return Err("container_network_open");
    }
    if result["present"] != json!([]) {
        return Err("container_host_exposed");
    }
    if denied.iter().any(|p| result["write"][p] != "EROFS") {
        return Err("container_filesystem_open");
    }
    Ok(())
}
/// Measures the isolation that this Blueprint's Fence receives. The effects of
/// the writes are also read outside the container.
pub(crate) fn measure(engine: &Engine, writable: &[String]) -> Result<(), &'static str> {
    const DIRECTORY: &str = "claude_qualification_directory";
    let nonce = claude_launch::nonce()?;
    let scratch = Scratch::create(&format!("isolation-{nonce}"))?;
    let (work, state) = (scratch.path().join("work"), scratch.path().join("state"));
    let beyond = "outside-the-fence";
    std::fs::create_dir_all(work.join(beyond)).map_err(|_| DIRECTORY)?;
    std::fs::create_dir(&state).map_err(|_| DIRECTORY)?;
    for path in writable {
        std::fs::create_dir_all(work.join(path)).map_err(|_| DIRECTORY)?;
    }
    let mounts = Mounts {
        work: &work,
        writable,
        state: &state,
        shared: None,
    };
    let mut session = Session::start(engine, &mounts, Routes::default(), None)?;
    let file = format!("probe-{nonce}");
    let whole = writable.iter().any(|path| path == ".");
    let mut allowed = writable
        .iter()
        .map(|path| format!("{WORK}/{path}/{file}"))
        .collect::<Vec<_>>();
    allowed.push(format!("{STATE}/{file}"));
    let mut denied = ["", "/etc", "/usr/local/bin", "/home"]
        .map(|path| format!("{path}/{file}"))
        .to_vec();
    if !whole {
        denied.extend([format!("{WORK}/{file}"), format!("{WORK}/{beyond}/{file}")]);
    }
    let result = session.probe(&[allowed.clone(), denied.clone()].concat());
    session.stop()?;
    judge(&result?, &allowed, &denied)?;
    let exists = |path: PathBuf| path.try_exists().map_err(|_| "container_probe");
    for path in writable {
        if !exists(work.join(path).join(&file))? {
            return Err("container_probe_control");
        }
    }
    if !whole && (exists(work.join(&file))? || exists(work.join(beyond).join(&file))?) {
        return Err("container_filesystem_open");
    }
    if !scratch.remove() {
        return Err("claude_qualification_cleanup");
    }
    Ok(())
}

/// Claude's environment inside the container. It contains no secret.
pub(crate) fn environment() -> Vec<(String, String)> {
    claude_launch::SETTINGS
        .into_iter()
        .chain([
            ("HOME", STATE),
            ("CLAUDE_CONFIG_DIR", STATE),
            ("ANTHROPIC_BASE_URL", API),
        ])
        .map(|(key, value)| (key.into(), value.into()))
        .collect()
}
/// The session proxy under its address inside the container.
pub(crate) fn proxy(outside: &str) -> Result<(std::net::SocketAddr, String), &'static str> {
    const INVALID: &str = "claude_proxy_environment_invalid";
    let (login, address) = outside
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once('@'))
        .ok_or(INVALID)?;
    let address: std::net::SocketAddr = address.parse().map_err(|_| INVALID)?;
    if !address.ip().is_loopback() {
        return Err(INVALID);
    }
    Ok((address, format!("http://{login}@{WEB}")))
}
/// The proxy address of a qualification run, which has no login.
pub(crate) fn open_proxy() -> String {
    format!("http://{WEB}")
}
pub(crate) fn mcp() -> Value {
    json!({"mcpServers":{"plugness":{"type":"stdio","command":"node","args":["-e",MCP],"env":{}}}})
}

/// The names of one Workcell outside and inside the container.
#[derive(Clone, Debug)]
pub(crate) struct View {
    work: PathBuf,
    shared: Option<PathBuf>,
}
pub(crate) fn path_fields(tool: &str) -> &'static [&'static str] {
    match tool {
        "Read" | "Write" | "Edit" | "MultiEdit" => &["file_path"],
        "NotebookEdit" => &["notebook_path"],
        "Grep" => &["path"],
        "Glob" => &["path", "pattern"],
        _ => &[],
    }
}
pub(crate) fn rewrite(
    tool: &str,
    input: &Value,
    change: impl Fn(&str) -> Result<String, &'static str>,
) -> Result<Value, &'static str> {
    let mut input = input.clone();
    for key in path_fields(tool) {
        if let Some(path) = input[*key].as_str() {
            input[*key] = json!(change(path)?);
        }
    }
    Ok(input)
}
impl View {
    pub(crate) fn new(work: &Path) -> Self {
        Self {
            work: crate::agent_auth::native_path(work).to_path_buf(),
            shared: None,
        }
    }
    pub(crate) fn with_shared(mut self, area: Option<&crate::shared_area::Area>) -> Self {
        self.shared = area.map(crate::shared_area::Area::directory);
        self
    }
    /// Policy, Fence and the records use the names of this machine.
    pub(crate) fn outside(&self, tool: &str, input: &Value) -> Result<Value, &'static str> {
        rewrite(tool, input, |path| self.host(path))
    }
    /// For a call that this process composes from its own file names.
    pub(crate) fn inside(&self, tool: &str, input: &Value) -> Result<Value, &'static str> {
        rewrite(tool, input, |path| {
            let places = [
                (Some(&self.work), WORK),
                (self.shared.as_ref(), crate::shared_area::INSIDE),
            ];
            for (host, name) in places {
                if let Some(Ok(below)) = host.map(|host| Path::new(path).strip_prefix(host)) {
                    let below = below.to_str().ok_or("container_path")?.replace('\\', "/");
                    return Ok(format!("{name}/{below}").trim_end_matches('/').into());
                }
            }
            Ok(path.into())
        })
    }
    fn host(&self, path: &str) -> Result<String, &'static str> {
        // Such a name is one file in Linux and another one, or none, here. A
        // rule must never be checked against the wrong file.
        if cfg!(windows)
            && path.split('/').any(|part| {
                part.contains(['\\', ':'])
                    || part.chars().any(char::is_control)
                    || part.ends_with([' ', '.']) && !matches!(part, "." | "..")
            })
        {
            return Err("container_path");
        }
        let below = |name: &str| {
            path.strip_prefix(name)
                .filter(|below| below.is_empty() || below.starts_with('/'))
        };
        let (mut full, below) = match (below(WORK), below(crate::shared_area::INSIDE), &self.shared) {
            (Some(below), ..) => (self.work.clone(), below),
            (_, Some(below), Some(shared)) => (shared.clone(), below),
            _ => return Ok(path.into()),
        };
        full.extend(below.split('/').filter(|part| !part.is_empty()));
        Ok(full.to_str().ok_or("container_path")?.into())
    }
}

/// Per-call facts of a session in the container. The engine cannot attach a
/// network to a running `none` container or change its mounts, so what was
/// verified at its start holds for as long as it runs.
pub(crate) struct ContainerGuard {
    pub child: Arc<Mutex<ContainedChild>>,
    pub session: Arc<Mutex<Session>>,
    pub workcell: PathBuf,
    pub web: Option<crate::session_network::Reach>,
}
impl Guard for ContainerGuard {
    fn observe(
        &self,
        tool: &str,
        input: &Value,
        cwd: &Path,
    ) -> Result<crate::fence_host_inputs::Runtime, &'static str> {
        use plugness_ir::tool_fence::Network;
        if !plugness_platform::path_within(cwd, &self.workcell).map_err(|_| "invocation_cwd")? {
            return Err("invocation_cwd");
        }
        let exited = self
            .child
            .lock()
            .map_err(|_| "invocation_child_lock")?
            .try_wait()
            .map_err(|_| "invocation_child_wait")?
            .is_some();
        let session = self.session.lock().map_err(|_| "invocation_child_lock")?;
        if exited || !session.running() {
            return Err("invocation_host_exited");
        }
        let network = match (tool, &self.web) {
            ("WebFetch", Some(reach)) => {
                let url = input["url"].as_str().ok_or("invocation_url")?;
                if reach.allows(url)? {
                    Network::ProxyAllowed
                } else {
                    Network::ProxyDenied
                }
            }
            // Its programs reach the proxy and nothing else.
            ("Bash", Some(_)) => Network::ProxyAllowed,
            _ => Network::None,
        };
        Ok(crate::fence_host_inputs::Runtime {
            network,
            exec_filesystem_enforced: true,
            exec_network_enforced: true,
        })
    }
}
#[cfg(test)]
#[path = "claude_container_tests.rs"]
mod tests;
