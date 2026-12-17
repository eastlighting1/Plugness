//! JSON-RPC 2.0 JSONL backend subprocess, born in OS process containment.
use crate::backend::{Adapter, Error, Result};
use plugness_platform::ContainedChild;
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};
const MAX_LINE: usize = 32 * 1024 * 1024;
type WriteJob = (Vec<u8>, mpsc::SyncSender<bool>);
/// What an adapter learns in its handshake besides the interface.
pub struct Startup {
    pub timeout: Duration,
    /// `Project.backends.<kind>.options`, with secret references resolved.
    pub options: Value,
    /// The conformance suite is calling: keep all data in the scratch place.
    pub scratch: bool,
    pub protocol: u64,
}
impl Default for Startup {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(5),
            options: Value::Null,
            scratch: false,
            protocol: 1,
        }
    }
}
pub struct Process {
    child: ContainedChild,
    errors: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    input: Option<mpsc::SyncSender<WriteJob>>,
    output: mpsc::Receiver<std::result::Result<Value, ()>>,
    interface: &'static str,
    operations: &'static [&'static str],
    sequence: u64,
    closed: bool,
    handshake: Value,
    timeouts: crate::backend::Timeouts,
    _slot: crate::backend_callback::Slot,
}
impl Process {
    pub fn spawn(
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
        interface: &'static str,
        operations: &'static [&'static str],
    ) -> std::result::Result<Self, Error> {
        Self::spawn_configured(
            program,
            args,
            cwd,
            env,
            interface,
            operations,
            Default::default(),
        )
    }
    pub fn spawn_configured(
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
        interface: &'static str,
        operations: &'static [&'static str],
        timeouts: crate::backend::Timeouts,
    ) -> std::result::Result<Self, Error> {
        let startup = Startup {
            timeout: timeouts.call_timeout(),
            ..Default::default()
        };
        Self::start(
            program, args, cwd, env, interface, operations, timeouts, startup,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
        interface: &'static str,
        operations: &'static [&'static str],
        timeouts: crate::backend::Timeouts,
        startup: Startup,
    ) -> std::result::Result<Self, Error> {
        if !crate::backend::INTERFACES.contains(&interface) {
            return Err(Error::new("invalid_argument"));
        }
        let slot = crate::backend_callback::Slot::acquire()?;
        let mut child = ContainedChild::spawn_with_args(program, args, cwd, env)
            .map_err(|_| Error::new("backend_unavailable"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or(Error::new("backend_unavailable"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or(Error::new("backend_unavailable"))?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or(Error::new("backend_unavailable"))?;
        let (input, jobs) = mpsc::sync_channel::<WriteJob>(1);
        let (send, output) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("plugness-backend-write".into())
            .spawn(move || {
                while let Ok((bytes, reply)) = jobs.recv() {
                    let ok = stdin.write_all(&bytes).and_then(|_| stdin.flush()).is_ok();
                    let _ = reply.try_send(ok);
                    if !ok {
                        break;
                    }
                }
            })
            .map_err(|_| Error::new("backend_unavailable"))?;
        std::thread::Builder::new()
            .name("plugness-backend-read".into())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut bytes = Vec::new();
                    let read = reader
                        .by_ref()
                        .take(MAX_LINE as u64 + 1)
                        .read_until(b'\n', &mut bytes);
                    if read.is_err()
                        || bytes.is_empty()
                        || bytes.len() > MAX_LINE
                        || bytes.last() != Some(&b'\n')
                    {
                        let _ = send.send(Err(()));
                        break;
                    }
                    let parsed = plugness_ir::document::parse_unique_json(&bytes).map_err(|_| ());
                    let bad = parsed.is_err();
                    if send.send(parsed).is_err() || bad {
                        break;
                    }
                }
            })
            .map_err(|_| Error::new("backend_unavailable"))?;
        let errors = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = errors.clone();
        std::thread::Builder::new()
            .name("plugness-backend-stderr".into())
            .spawn(move || {
                let mut buffer = [0u8; 4096];
                while let Ok(count @ 1..) = stderr.read(&mut buffer) {
                    if let Ok(mut kept) = kept.lock() {
                        let free = (64 * 1024usize).saturating_sub(kept.len());
                        kept.extend_from_slice(&buffer[..count.min(free)]);
                    }
                }
            })
            .map_err(|_| Error::new("backend_unavailable"))?;
        let mut process = Self {
            child,
            errors,
            input: Some(input),
            output,
            interface,
            operations,
            sequence: 0,
            closed: false,
            handshake: Value::Null,
            timeouts,
            _slot: slot,
        };
        let mut hello = json!({"protocol":startup.protocol,"interface":interface,"core":{"name":"plugness","version":env!("CARGO_PKG_VERSION")}});
        if !startup.options.is_null() {
            hello["options"] = startup.options;
        }
        if startup.scratch {
            hello["scratch"] = json!(true);
        }
        let response = process.request("handshake", hello, Instant::now() + startup.timeout)?;
        if response["protocol"] != 1
            || response["interface"] != interface
            || response["name"].as_str().is_none_or(str::is_empty)
            || response["version"].as_str().is_none_or(str::is_empty)
            || response["capabilities"]
                .as_array()
                .is_none_or(|a| a.iter().any(|v| !v.is_string()))
        {
            process.close();
            return Err(Error::new("invalid_argument"));
        }
        process.handshake = response;
        Ok(process)
    }
    pub fn handshake(&self) -> &Value {
        &self.handshake
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    /// The first 64 KiB that the adapter wrote to standard error.
    pub fn errors(&self) -> String {
        self.errors
            .lock()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default()
    }
    /// Wait for an answer that was never requested: the core must give up at
    /// the deadline and end the process.
    pub(crate) fn stalled(&mut self, deadline: Instant) -> Error {
        match self
            .output
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            Err(mpsc::RecvTimeoutError::Timeout) => self.failed("timeout"),
            _ => self.failed("backend_unavailable"),
        }
    }
    /// A request that the core would refuse to make.
    pub(crate) fn raw(&mut self, method: &str, params: Value) -> Result {
        let deadline = Instant::now() + self.timeouts.call_timeout();
        self.request(method, params, deadline)
    }
    /// Send a request and end the process without reading the answer.
    pub(crate) fn interrupt(&mut self, method: &str, params: Value, after: Duration) {
        let _ = self.request(method, params, Instant::now() + after);
        self.close();
    }
    fn close(&mut self) {
        self.closed = true;
        self.input = None;
        let _ = self.child.kill();
        // Termination is asynchronous on Windows; do not release the caller's
        // scratch/work directory while the child still holds its cwd handle.
        let deadline = Instant::now() + Duration::from_millis(250);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => break,
                Err(_) => break,
                Ok(None) => (),
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn failed(&mut self, reason: &str) -> Error {
        self.close();
        Error::new(reason)
    }
    fn request(&mut self, method: &str, params: Value, deadline: Instant) -> Result {
        if self.closed {
            return Err(Error::new("backend_unavailable"));
        }
        crate::backend::checkpoint(deadline)?;
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or(Error::new("backend_unavailable"))?;
        let mut bytes = serde_json::to_vec(
            &json!({"jsonrpc":"2.0","id":self.sequence,"method":method,"params":params}),
        )
        .map_err(|_| Error::new("invalid_argument"))?;
        bytes.push(b'\n');
        if bytes.len() > MAX_LINE {
            return Err(Error::new("invalid_argument"));
        }
        let (ack, receive) = mpsc::sync_channel(1);
        if self
            .input
            .as_ref()
            .ok_or(Error::new("backend_unavailable"))?
            .try_send((bytes, ack))
            .is_err()
        {
            return Err(self.failed("backend_unavailable"));
        }
        match receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(true) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(self.failed("timeout")),
            _ => return Err(self.failed("backend_unavailable")),
        }
        let value = match self
            .output
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            Ok(Ok(v)) => v,
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(self.failed("timeout")),
            _ => return Err(self.failed("backend_unavailable")),
        };
        if value["jsonrpc"] != "2.0"
            || value["id"] != self.sequence
            || value.get("result").is_some() == value.get("error").is_some()
        {
            return Err(self.failed("backend_unavailable"));
        }
        if let Some(result) = value.get("result") {
            Ok(result.clone())
        } else {
            let error = &value["error"];
            if error["code"].as_i64().is_none() || error["message"].as_str().is_none() {
                return Err(self.failed("backend_unavailable"));
            }
            let mut known = Error::new(
                error["data"]["reason"]
                    .as_str()
                    .unwrap_or("backend_unavailable"),
            );
            if error["code"] == -32601 {
                known = Error {
                    code: -32601,
                    reason: "unsupported",
                };
            }
            Err(known)
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        self.close();
    }
}
impl Adapter for Process {
    fn timeouts(&self) -> crate::backend::Timeouts {
        self.timeouts
    }
    fn interface(&self) -> &'static str {
        self.interface
    }
    fn name(&self) -> &'static str {
        "subprocess"
    }
    fn operations(&self) -> &'static [&'static str] {
        self.operations
    }
    fn call(
        &mut self,
        domain: &DomainId,
        operation: &str,
        params: &Value,
        deadline: Instant,
    ) -> Result {
        let mut params = params
            .as_object()
            .cloned()
            .ok_or(Error::new("invalid_argument"))?;
        params.insert("domain".into(), json!(domain.as_str()));
        self.request(
            &format!("{}.{operation}", self.interface),
            Value::Object(params),
            deadline,
        )
    }
}
