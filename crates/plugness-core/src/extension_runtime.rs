//! Effectful, bounded extension transport (Annex C8). Extensions are not sandboxed.
use plugness_ir::decision::{ExtensionFailure, ExtensionResult, Level};
use plugness_platform::ContainedChild;
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

const MAX_MESSAGE: usize = 1024 * 1024;
/// Gregorian UTC rendering of the caller's millisecond clock, without reading time.
pub fn rfc3339(millis: i64) -> Result<String, &'static str> {
    if !(0..=253_402_300_799_999).contains(&millis) {
        return Err("invalid_clock");
    }
    let seconds = millis / 1000;
    let days = seconds / 86400;
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    Ok(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        seconds % 86400 / 3600,
        seconds % 3600 / 60,
        seconds % 60,
        millis % 1000
    ))
}
#[derive(Clone)]
pub struct Declaration {
    pub name: plugness_types::Name,
    pub kind: String,
    pub argv: Vec<OsString>,
    pub timeout: Duration,
    pub resident: bool,
    pub hash: String,
    /// Names of environment variables that the process may see.
    pub env: Vec<String>,
    root: PathBuf,
}
impl Declaration {
    /// IR has already passed schema validation; pinning is nevertheless checked here.
    pub fn load(root: &Path, resource: &Value) -> Result<Self, &'static str> {
        let name = resource["name"]
            .as_str()
            .ok_or("extension_name")?
            .parse()
            .map_err(|_| "extension_name")?;
        let spec = &resource["spec"];
        if resource["kind"] != "Extension" || spec["protocol"] != 1 {
            return Err("extension_protocol");
        }
        let kind = spec["type"].as_str().ok_or("extension_type")?;
        if ![
            "rule",
            "check",
            "scanner",
            "classifier",
            "connector",
            "backend",
        ]
        .contains(&kind)
        {
            return Err("extension_type");
        }
        let argv = spec["run"]
            .as_array()
            .ok_or("extension_run")?
            .iter()
            .map(|v| {
                v.as_str()
                    .filter(|s| !s.is_empty() && !s.contains('\0'))
                    .map(OsString::from)
                    .ok_or("extension_run")
            })
            .collect::<Result<Vec<_>, _>>()?;
        if argv.is_empty() {
            return Err("extension_run");
        }
        let timeout = spec["timeout"]
            .as_str()
            .unwrap_or("500ms")
            .parse::<plugness_types::Duration>()
            .map_err(|_| "extension_timeout")?
            .as_millis();
        if !(10..=60_000).contains(&timeout) {
            return Err("extension_timeout");
        }
        let resident = match spec["mode"].as_str().unwrap_or("command") {
            "command" => false,
            "resident" => true,
            _ => return Err("extension_mode"),
        };
        let hash = code_hash(root, &name)?;
        if spec
            .get("code_sha256")
            .is_some_and(|v| v.as_str() != Some(hash.as_str()))
        {
            return Err("extension_hash_mismatch");
        }
        Ok(Self {
            name,
            kind: kind.into(),
            argv,
            timeout: Duration::from_millis(timeout),
            resident,
            hash,
            env: spec["env"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            root: root.canonicalize().map_err(|_| "extension_root")?,
        })
    }
    pub fn unchanged(&self) -> bool {
        code_hash(&self.root, &self.name).is_ok_and(|h| h == self.hash)
    }
}
fn code_hash(root: &Path, name: &plugness_types::Name) -> Result<String, &'static str> {
    crate::extension_code::hash_tree(
        root,
        name,
        crate::extension_code::Limits {
            max_entries: 4096,
            max_bytes: 32 * 1024 * 1024,
        },
        |_, bytes| std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0),
    )
    .map(|v| v.sha256.to_string())
    .map_err(|_| "extension_hash_unavailable")
}
/// The operator declares `run` like a command line: `node`, or a path. A bare
/// name is searched in the absolute PATH entries only, never in the project.
/// Windows accepts an exact .exe name, not a script wrapper.
pub(crate) fn program(name: &std::ffi::OsStr, root: &Path) -> Result<PathBuf, &'static str> {
    let path = Path::new(name);
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    if path.components().count() != 1 {
        let path = root.join(path).canonicalize().map_err(|_| "extension_spawn")?;
        return if path.starts_with(root) { Ok(path) } else { Err("extension_spawn") };
    }
    let mut file = name.to_owned();
    if cfg!(windows) && path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("exe")) {
        file.push(".exe");
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|directory| directory.is_absolute())
        .filter_map(|directory| directory.join(&file).canonicalize().ok())
        .find(|found| found.is_file() && !found.starts_with(root))
        .ok_or("extension_spawn")
}
/// Everything a configured program inherits. No credential variable is listed.
pub(crate) fn base_environment() -> Vec<(OsString, OsString)> {
    ["SystemRoot", "WINDIR", "PATH", "TEMP", "TMP", "LANG", "LC_ALL"]
        .into_iter()
        .filter_map(|key| std::env::var_os(key).map(|value| (key.into(), value)))
        .collect()
}
type Job = (Vec<u8>, bool, mpsc::SyncSender<bool>);
struct Process {
    child: ContainedChild,
    input: mpsc::SyncSender<Job>,
    output: mpsc::Receiver<Result<Value, &'static str>>,
    stderr: mpsc::Receiver<Vec<u8>>,
}
impl Process {
    fn spawn(d: &Declaration) -> Result<Self, &'static str> {
        if !d.unchanged() {
            return Err("extension_hash_mismatch");
        }
        let slot = crate::backend_callback::Slot::acquire().map_err(|_| "extension_capacity")?;
        let mut env = base_environment();
        for key in &d.env {
            if let Some(value) = std::env::var_os(key) {
                env.push((key.into(), value));
            }
        }
        let mut child =
            ContainedChild::spawn_with_args(&program(&d.argv[0], &d.root)?, &d.argv[1..], crate::agent_auth::native_path(&d.root), &env)
                .map_err(|_| "extension_spawn")?;
        let mut stdin = child.stdin.take().ok_or("extension_stdin")?;
        let stdout = child.stdout.take().ok_or("extension_stdout")?;
        let mut stderr = child.stderr.take().ok_or("extension_stderr")?;
        let (input, jobs) = mpsc::sync_channel::<Job>(1);
        std::thread::Builder::new()
            .name("extension-write".into())
            .spawn(move || {
                while let Ok((bytes, close, ack)) = jobs.recv() {
                    let ok = stdin.write_all(&bytes).and_then(|_| stdin.flush()).is_ok();
                    let _ = ack.try_send(ok);
                    if close || !ok {
                        break;
                    }
                }
            })
            .map_err(|_| "extension_worker")?;
        let (send, output) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("extension-read".into())
            .spawn(move || {
                let _slot = slot;
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut bytes = Vec::new();
                    if reader
                        .by_ref()
                        .take(MAX_MESSAGE as u64 + 1)
                        .read_until(b'\n', &mut bytes)
                        .is_err()
                        || bytes.is_empty()
                    {
                        break;
                    }
                    let value = parse_frame(&bytes);
                    let bad = value.is_err();
                    if send.send(value).is_err() || bad {
                        break;
                    }
                }
            })
            .map_err(|_| "extension_worker")?;
        let (err_send, err_receive) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("extension-stderr".into())
            .spawn(move || {
                let mut prefix = Vec::new();
                let _ = (&mut stderr).take(4096).read_to_end(&mut prefix);
                let _ = err_send.try_send(prefix);
                let _ = std::io::copy(&mut stderr, &mut std::io::sink());
            })
            .map_err(|_| "extension_worker")?;
        Ok(Self {
            child,
            input,
            output,
            stderr: err_receive,
        })
    }
    fn exchange(
        &mut self,
        request: &Value,
        close: bool,
        deadline: Instant,
    ) -> Result<Value, &'static str> {
        let mut bytes = serde_json::to_vec(request).map_err(|_| "extension_request")?;
        if bytes.len() >= MAX_MESSAGE {
            return Err("extension_request");
        }
        bytes.push(b'\n');
        let (ack, receive) = mpsc::sync_channel(1);
        self.input
            .try_send((bytes, close, ack))
            .map_err(|_| "extension_write")?;
        if receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) != Ok(true) {
            return Err("extension_timeout");
        }
        self.output
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|error| match error { mpsc::RecvTimeoutError::Timeout => "extension_timeout", mpsc::RecvTimeoutError::Disconnected => "extension_exit" })?
    }
    fn wait_success(&mut self, deadline: Instant) -> Result<(), &'static str> {
        loop {
            if let Some(status) = self.child.try_wait().map_err(|_| "extension_exit")? {
                return if status.success() {
                    Ok(())
                } else {
                    Err("extension_exit")
                };
            }
            if Instant::now() >= deadline {
                return Err("extension_timeout");
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let end = Instant::now() + Duration::from_millis(250);
        while Instant::now() < end {
            if !matches!(self.child.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

pub struct Runtime {
    declaration: Declaration,
    process: Option<Process>,
    sequence: u64,
    pub stderr_prefix: Vec<u8>,
}
impl Runtime {
    pub fn new(declaration: Declaration) -> Self {
        Self {
            declaration,
            process: None,
            sequence: 0,
            stderr_prefix: vec![],
        }
    }
    pub fn declaration(&self) -> &Declaration {
        &self.declaration
    }
    pub fn call(&mut self, request: &Value) -> Result<Value, &'static str> {
        let result = self.call_inner(request);
        if result.is_err() || !self.declaration.resident {
            self.process = None;
        }
        result
    }
    fn call_inner(&mut self, request: &Value) -> Result<Value, &'static str> {
        if !self.declaration.unchanged() {
            return Err("extension_hash_mismatch");
        }
        if request["protocol"] != 1
            || request["extension"] != self.declaration.name.as_str()
            || request["type"] != self.declaration.kind
            || request["call_id"].as_str().is_none_or(str::is_empty)
        {
            return Err("extension_request");
        }
        let deadline = Instant::now() + self.declaration.timeout;
        if self.process.is_none() {
            let mut process = Process::spawn(&self.declaration)?;
            if self.declaration.resident {
                let value = process.exchange(
                    &json!({"jsonrpc":"2.0","id":0,"method":"handshake","params":{"protocol":1}}),
                    false,
                    deadline,
                )?;
                let result = rpc_result(value, 0)?;
                if result["protocol"] != 1 || result["name"] != self.declaration.name.as_str() {
                    return Err("extension_handshake");
                }
            }
            self.process = Some(process);
        }
        self.sequence = self.sequence.checked_add(1).ok_or("extension_sequence")?;
        let process = self.process.as_mut().ok_or("extension_process")?;
        let result = if self.declaration.resident {
            rpc_result(process.exchange(&json!({"jsonrpc":"2.0","id":self.sequence,"method":"extension.call","params":request}), false, deadline)?, self.sequence)?
        } else {
            let result = process.exchange(request, true, deadline)?;
            process.wait_success(deadline)?;
            match process
                .output
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Err(mpsc::RecvTimeoutError::Disconnected) => (),
                _ => return Err("extension_extra_output"),
            }
            result
        };
        if let Ok(prefix) = process.stderr.try_recv() {
            self.stderr_prefix = prefix;
        }
        validate_response(&self.declaration.kind, &result)?;
        Ok(result)
    }
    pub fn rule(&mut self, request: &Value) -> ExtensionResult {
        let name = self.declaration.name.to_string();
        match self.call(request) {
            Ok(value) => ExtensionResult {
                name,
                decision: match value["decision"].as_str() {
                    Some("allow") => Level::Allow,
                    Some("ask") => Level::Ask,
                    _ => Level::Deny,
                },
                reason: value["reason"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(1024)
                    .collect(),
            },
            Err(e) => ExtensionResult::failure(
                name,
                if e == "extension_timeout" {
                    ExtensionFailure::Timeout
                } else if e == "extension_exit" {
                    ExtensionFailure::Crash
                } else {
                    ExtensionFailure::Malformed
                },
            ),
        }
    }
    pub fn rule_bounded(&mut self, request: &Value, remaining: Duration) -> ExtensionResult {
        let configured = self.declaration.timeout;
        self.declaration.timeout = configured.min(remaining);
        let result = self.rule(request);
        self.declaration.timeout = configured;
        result
    }
}
/// Parse one bounded LF-terminated extension frame without running an extension.
pub fn parse_frame(bytes: &[u8]) -> Result<Value, &'static str> {
    if bytes.len() > MAX_MESSAGE || bytes.last() != Some(&b'\n') {
        return Err("extension_frame");
    }
    plugness_ir::document::parse_unique_json(bytes).map_err(|_| "extension_json")
}
pub fn rpc_result(value: Value, id: u64) -> Result<Value, &'static str> {
    if value["jsonrpc"] != "2.0" || value["id"] != id || value.get("error").is_some() {
        return Err("extension_rpc");
    }
    value.get("result").cloned().ok_or("extension_rpc")
}
pub fn validate_response(kind: &str, value: &Value) -> Result<(), &'static str> {
    let o = value.as_object().ok_or("extension_response")?;
    let ok = match kind {
        "rule" => {
            o.len() == 2
                && matches!(value["decision"].as_str(), Some("allow" | "ask" | "deny"))
                && value["reason"].is_string()
        }
        "check" => {
            o.len() == 2
                && matches!(value["result"].as_str(), Some("pass" | "fail" | "error"))
                && value["detail"].is_string()
        }
        "classifier" => {
            o.len() == 1
                && value["scores"]
                    .as_object()
                    .is_some_and(|s| s.values().all(|v| v.as_u64().is_some_and(|n| n <= 1000)))
        }
        "scanner" => {
            o.len() == 1
                && value["findings"].as_array().is_some_and(|a| {
                    a.iter().all(|f| {
                        f.as_object().is_some_and(|f| {
                            f.len() == 3
                                && ["rule", "location", "kind"]
                                    .iter()
                                    .all(|k| f.get(*k).is_some_and(Value::is_string))
                        })
                    })
                })
        }
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err("extension_response")
    }
}

/// Callback code cannot be forcibly cancelled. A bounded worker holds its slot
/// until it actually returns, and late results are discarded without publication.
pub(crate) fn callback_transport(
    request: Value,
    timeout: Duration,
    function: impl FnOnce(Value) -> Value + Send + 'static,
) -> Result<Value, &'static str> {
    if timeout.is_zero() || timeout > Duration::from_secs(60) {
        return Err("extension_timeout");
    }
    let slot = crate::backend_callback::Slot::acquire().map_err(|_| "extension_capacity")?;
    let (send, receive) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("extension-callback".into())
        .spawn(move || {
            let _slot = slot;
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| function(request)))
                    .map_err(|_| "extension_crash");
            let _ = send.try_send(result);
        })
        .map_err(|_| "extension_worker")?;
    let value = receive
        .recv_timeout(timeout)
        .map_err(|_| "extension_timeout")??;

    Ok(value)
}

pub fn callback(
    kind: &str,
    request: Value,
    timeout: Duration,
    function: impl FnOnce(Value) -> Value + Send + 'static,
) -> Result<Value, &'static str> {
    let value = callback_transport(request, timeout, function)?;
    validate_response(kind, &value)?;
    Ok(value)
}

#[cfg(test)]
mod program_tests {
    use super::*;
    #[test]
    fn a_bare_name_is_found_on_path_but_never_inside_the_project() {
        let exe = if cfg!(windows) { "cmd" } else { "sh" };
        let elsewhere = std::env::current_dir().unwrap().canonicalize().unwrap();
        let found = program(std::ffi::OsStr::new(exe), &elsewhere).unwrap();
        assert!(found.is_absolute() && found.is_file());
        // The same executable is refused when its directory is the project.
        let project = found.parent().unwrap();
        assert!(program(std::ffi::OsStr::new(exe), project).is_err());
        assert!(program(std::ffi::OsStr::new("plugness-no-such-program"), &elsewhere).is_err());
        assert!(program(std::ffi::OsStr::new("../outside"), &elsewhere).is_err());
    }
}
