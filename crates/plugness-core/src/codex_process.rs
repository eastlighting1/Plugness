//! Bounded direct-child stdio supervision; not a handshake or sandbox launcher.
use crate::{codex_stdio, frontend_stderr};
use plugness_ir::codex_wire::{self, Message};
use std::{
    io::{self, BufReader},
    process::{Child as DirectChild, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
enum ChildKind {
    Direct(DirectChild),
    Contained(Arc<Mutex<plugness_platform::ContainedChild>>),
}
struct Child {
    pid: u32,
    inner: ChildKind,
    stdin: Option<Box<dyn io::Write + Send>>,
    stdout: Option<Box<dyn io::Read + Send>>,
    stderr: Option<Box<dyn io::Read + Send>>,
}
impl Child {
    fn recovery_identity(
        &self,
    ) -> io::Result<Option<plugness_platform::process_identity::Identity>> {
        match &self.inner {
            ChildKind::Contained(child) => child.lock().map_err(|_|io::Error::other("contained child lock poisoned"))?.recovery_identity(),
            ChildKind::Direct(_) => Ok(None),
        }
    }
    fn direct(mut child: DirectChild) -> Self {
        Self {
            pid: child.id(),
            stdin: child.stdin.take().map(|p| Box::new(p) as _),
            stdout: child.stdout.take().map(|p| Box::new(p) as _),
            stderr: child.stderr.take().map(|p| Box::new(p) as _),
            inner: ChildKind::Direct(child),
        }
    }
    fn contained(mut child: plugness_platform::ContainedChild) -> Self {
        Self {
            pid: child.id(),
            stdin: child.stdin.take().map(|p| Box::new(p) as _),
            stdout: child.stdout.take().map(|p| Box::new(p) as _),
            stderr: child.stderr.take().map(|p| Box::new(p) as _),
            inner: ChildKind::Contained(Arc::new(Mutex::new(child))),
        }
    }
    fn id(&self) -> u32 {
        self.pid
    }
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        match &mut self.inner {
            ChildKind::Direct(c) => c.try_wait(),
            // Cleanup still owns the process if an observer panics while
            // holding its lock. Poison never permits abandoning the child.
            ChildKind::Contained(c) => c.lock().unwrap_or_else(|e|e.into_inner()).try_wait(),
        }
    }
    fn kill(&mut self) -> io::Result<()> {
        match &mut self.inner {
            ChildKind::Direct(c) => c.kill(),
            ChildKind::Contained(c) => c.lock().unwrap_or_else(|e|e.into_inner()).kill(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_line: usize,
    pub io_timeout: Duration,
    pub shutdown_timeout: Duration,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_line: codex_wire::MAX_LINE_BYTES,
            io_timeout: Duration::from_secs(10),
            shutdown_timeout: Duration::from_secs(2),
        }
    }
}
#[derive(Debug)]
pub enum Failure {
    InvalidLimits,
    Spawn(io::Error),
    Io(codex_stdio::Error),
    Timeout,
    Closed,
    Worker(&'static str),
    Cleanup,
}
#[derive(Debug)]
pub struct Error {
    pub cause: Failure,
    pub cleanup: Vec<String>,
    pub stderr: Vec<u8>,
}
type Frame = Result<Option<Message>, codex_stdio::Error>;
type WriteJob = (Message, SyncSender<Result<(), codex_stdio::Error>>);

#[derive(Debug)]
pub enum Poll {
    Message(Box<Message>),
    /// No frame arrived within the interval; the connection remains usable.
    Idle,
    /// Frame-boundary EOF or previously closed, with cleanup confirmed.
    Closed,
}

/// In-memory identity of one transport. Clones keep the identity alive even
/// after its child exits; no PID, address or serializable token is exposed.
#[derive(Clone)]
pub struct ConnectionId(Arc<()>);
impl PartialEq for ConnectionId {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for ConnectionId {}
impl std::fmt::Debug for ConnectionId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ConnectionId(<opaque>)")
    }
}

pub struct Process {
    sandboxed: bool,
    connection_id: ConnectionId,
    child: Child,
    limits: Limits,
    input: Option<SyncSender<WriteJob>>,
    output: Option<Receiver<Frame>>,
    reader: Option<JoinHandle<()>>,
    writer: Option<JoinHandle<()>>,
    stderr_worker: Option<JoinHandle<io::Result<()>>>,
    stderr: frontend_stderr::Capture,
    closed: bool,
    reaped: bool,
    cleanup_failures: Vec<String>,
}
impl Process {
    pub fn spawn(command: &mut Command, limits: Limits) -> Result<Self, Error> {
        let bare_error = |cause| Error {
            cause,
            cleanup: Vec::new(),
            stderr: Vec::new(),
        };
        if limits.max_line == 0
            || limits.max_line > codex_wire::MAX_LINE_BYTES
            || limits.io_timeout.is_zero()
            || limits.io_timeout > Duration::from_secs(60)
            || limits.shutdown_timeout.is_zero()
            || limits.shutdown_timeout > Duration::from_secs(10)
        {
            return Err(bare_error(Failure::InvalidLimits));
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let child = Child::direct(plugness_platform::SpawnAlone::spawn_alone(command).map_err(|e| bare_error(Failure::Spawn(e)))?);
        Self::from_child(child, limits)
    }
    /// Production startup with an OS-owned Job/process group. Explicit argv,
    /// cwd and environment; there is no uncontained fallback.
    pub fn spawn_contained(
        program: &std::path::Path,
        args: &[std::ffi::OsString],
        cwd: &std::path::Path,
        environment: &[(std::ffi::OsString, std::ffi::OsString)],
        limits: Limits,
    ) -> Result<Self, Error> {
        let error = |cause| Error {
            cause,
            cleanup: vec![],
            stderr: vec![],
        };
        if limits.max_line == 0
            || limits.max_line > codex_wire::MAX_LINE_BYTES
            || limits.io_timeout.is_zero()
            || limits.io_timeout > Duration::from_secs(60)
            || limits.shutdown_timeout.is_zero()
            || limits.shutdown_timeout > Duration::from_secs(10)
        {
            return Err(error(Failure::InvalidLimits));
        }
        let child =
            plugness_platform::ContainedChild::spawn_with_args(program, args, cwd, environment)
                .map_err(|e| error(Failure::Spawn(e)))?;
        Self::from_child(Child::contained(child), limits)
    }
    /// A child that the container module started; it stays its owner's.
    pub(crate) fn supervise(child: plugness_platform::ContainedChild, limits: Limits) -> Result<Self, Error> {
        Self::from_child(Child::contained(child), limits)
    }
    /// The supplied compiled backend applies its OS sandbox before startup.
    /// No failure falls back to ordinary Job/process-group containment.
    pub fn spawn_with_sandbox(
        program: &std::path::Path,
        args: &[std::ffi::OsString],
        cwd: &std::path::Path,
        environment: &[(std::ffi::OsString, std::ffi::OsString)],
        limits: Limits,
        sandbox: &mut dyn crate::output_check_command::Sandbox,
    ) -> Result<Self, Error> {
        let error=|cause|Error{cause,cleanup:vec![],stderr:vec![]};
        if limits.max_line==0||limits.max_line>codex_wire::MAX_LINE_BYTES
            ||limits.io_timeout.is_zero()||limits.io_timeout>Duration::from_secs(60)
            ||limits.shutdown_timeout.is_zero()||limits.shutdown_timeout>Duration::from_secs(10){
            return Err(error(Failure::InvalidLimits));
        }
        let child=sandbox.spawn(program,args,cwd,environment).map_err(|e|error(Failure::Spawn(e)))?;
        let mut process=Self::from_child(Child::contained(child),limits)?;
        process.sandboxed=true;
        Ok(process)
    }
    /// A retained owned child, not a transferable sandbox verdict. Each guard
    /// must call live_containment and verify its current process/scope binding.
    pub fn sandbox_child(&self)->Option<Arc<Mutex<plugness_platform::ContainedChild>>>{
        if !self.sandboxed{return None}
        match &self.child.inner{ChildKind::Contained(child)=>Some(child.clone()),ChildKind::Direct(_)=>None}
    }
    fn from_child(child: Child, limits: Limits) -> Result<Self, Error> {
        let mut process = Self {
            sandboxed:false,
            connection_id: ConnectionId(Arc::new(())),
            child,
            limits,
            input: None,
            output: None,
            reader: None,
            writer: None,
            stderr_worker: None,
            stderr: frontend_stderr::Capture::default(),
            closed: false,
            reaped: false,
            cleanup_failures: Vec::new(),
        };
        if let Err(cause) = process.start_workers() {
            return Err(process.fail(cause));
        }
        Ok(process)
    }

    fn start_workers(&mut self) -> Result<(), Failure> {
        let stderr = self
            .child
            .stderr
            .take()
            .ok_or(Failure::Worker("missing_stderr"))?;
        let (capture, worker) = frontend_stderr::start(stderr).map_err(Failure::Spawn)?;
        self.stderr = capture;
        self.stderr_worker = Some(worker);
        let stdout = self
            .child
            .stdout
            .take()
            .ok_or(Failure::Worker("missing_stdout"))?;
        let (tx, rx) = mpsc::sync_channel(32);
        self.output = Some(rx);
        let max_line = self.limits.max_line;
        self.reader = Some(
            thread::Builder::new()
                .name("plugness-codex-read".into())
                .spawn(move || {
                    let mut reader = BufReader::new(stdout);
                    loop {
                        let frame = codex_stdio::read(&mut reader, max_line);
                        let terminal = !matches!(frame, Ok(Some(_)));
                        if tx.send(frame).is_err() || terminal {
                            break;
                        }
                    }
                })
                .map_err(Failure::Spawn)?,
        );
        let mut stdin = self
            .child
            .stdin
            .take()
            .ok_or(Failure::Worker("missing_stdin"))?;
        let (tx, rx) = mpsc::sync_channel::<WriteJob>(1);
        self.input = Some(tx);
        self.writer = Some(
            thread::Builder::new()
                .name("plugness-codex-write".into())
                .spawn(move || {
                    while let Ok((message, ack)) = rx.recv() {
                        let result = codex_stdio::write(&mut stdin, &message);
                        let terminal = result.is_err();
                        let _ = ack.try_send(result);
                        if terminal {
                            break;
                        }
                    }
                })
                .map_err(Failure::Spawn)?,
        );
        Ok(())
    }

    pub fn recovery_identity(
        &self,
    ) -> std::io::Result<Option<plugness_platform::process_identity::Identity>> {
        self.child.recovery_identity()
    }
    pub fn child_id(&self) -> u32 {
        self.child.id()
    }
    /// Stable for this Process, including after close; never authenticates a host.
    pub fn connection_id(&self) -> ConnectionId {
        self.connection_id.clone()
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    pub fn reaped(&self) -> bool {
        self.reaped
    }
    pub fn stderr_bytes(&self) -> Vec<u8> {
        self.stderr.bytes()
    }

    pub fn send(&mut self, message: &Message) -> Result<(), Error> {
        self.send_timeout(message, self.limits.io_timeout)
    }

    pub fn send_timeout(&mut self, message: &Message, timeout: Duration) -> Result<(), Error> {
        let started = Instant::now();
        let timeout = timeout.min(self.limits.io_timeout);
        if self.closed {
            return Err(self.error(Failure::Closed, Vec::new()));
        }
        let bytes = message
            .encode_line()
            .map_err(|e| self.fail(Failure::Io(codex_stdio::Error::Wire(e))))?;
        if bytes.len() > self.limits.max_line {
            return Err(self.fail(Failure::Io(codex_stdio::Error::TooLarge)));
        }
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(self.fail(Failure::Timeout));
        }
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        let sent = self
            .input
            .as_ref()
            .ok_or(Failure::Closed)
            .and_then(|input| {
                input
                    .try_send((message.clone(), ack_tx))
                    .map_err(|_| Failure::Worker("writer_unavailable"))
            });
        if let Err(cause) = sent {
            return Err(self.fail(cause));
        }
        match ack_rx.recv_timeout(timeout.saturating_sub(started.elapsed())) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(self.fail(Failure::Io(error))),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(self.fail(Failure::Timeout)),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err(self.fail(Failure::Worker("writer_disconnected")))
            }
        }
    }

    pub fn receive(&mut self, timeout: Duration) -> Result<Option<Message>, Error> {
        if self.closed {
            return Err(self.error(Failure::Closed, Vec::new()));
        }
        match self.poll(timeout)? {
            Poll::Message(message) => Ok(Some(*message)),
            Poll::Closed => Ok(None),
            Poll::Idle => Err(self.fail(Failure::Timeout)),
        }
    }

    /// Poll without treating an idle interval as a failed connection. Callers
    /// must enforce their own overall approval/deadline and cancellation rules.
    pub fn poll(&mut self, timeout: Duration) -> Result<Poll, Error> {
        if self.closed {
            self.close()?;
            return Ok(Poll::Closed);
        }
        let received = self
            .output
            .as_ref()
            .ok_or(Failure::Closed)
            .and_then(|output| {
                output
                    .recv_timeout(timeout.min(self.limits.io_timeout))
                    .map_err(|e| match e {
                        mpsc::RecvTimeoutError::Timeout => Failure::Timeout,
                        mpsc::RecvTimeoutError::Disconnected => {
                            Failure::Worker("reader_disconnected")
                        }
                    })
            });
        match received {
            Ok(Ok(Some(message))) => Ok(Poll::Message(Box::new(message))),
            Ok(Ok(None)) => {
                self.close()?;
                Ok(Poll::Closed)
            }
            Err(Failure::Timeout) => Ok(Poll::Idle),
            Ok(Err(error)) => Err(self.fail(Failure::Io(error))),
            Err(cause) => Err(self.fail(cause)),
        }
    }

    fn error(&self, cause: Failure, cleanup: Vec<String>) -> Error {
        Error {
            cause,
            cleanup,
            stderr: self.stderr.bytes(),
        }
    }
    fn fail(&mut self, cause: Failure) -> Error {
        let cleanup = self.shutdown();
        self.error(cause, cleanup)
    }
    pub fn close(&mut self) -> Result<(), Error> {
        let cleanup = self.shutdown();
        if cleanup.is_empty() {
            Ok(())
        } else {
            Err(self.error(Failure::Cleanup, cleanup))
        }
    }

    fn shutdown(&mut self) -> Vec<String> {
        if self.closed {
            return self.cleanup_failures.clone();
        }
        self.closed = true;
        // Drop both channel ends owned by the supervisor before waiting. This
        // releases a reader blocked on a full output queue and an idle writer.
        self.input.take();
        self.output.take();
        self.child.stdin.take();
        self.child.stdout.take();
        self.child.stderr.take();
        let deadline = Instant::now() + self.limits.shutdown_timeout;
        let mut failures = Vec::new();
        match self.child.try_wait() {
            Ok(Some(_)) => self.reaped = true,
            Ok(None) => (),
            Err(error) => failures.push(format!("child_poll:{:?}", error.kind())),
        }
        if !self.reaped {
            if let Err(error) = self.child.kill() {
                failures.push(format!("child_kill:{:?}", error.kind()));
            }
        }
        loop {
            if !self.reaped {
                match self.child.try_wait() {
                    Ok(Some(_)) => self.reaped = true,
                    Ok(None) => (),
                    Err(error) => {
                        failures.push(format!("child_reap:{:?}", error.kind()));
                        break;
                    }
                }
            }
            let workers_done = self.reader.as_ref().is_none_or(JoinHandle::is_finished)
                && self.writer.as_ref().is_none_or(JoinHandle::is_finished)
                && self
                    .stderr_worker
                    .as_ref()
                    .is_none_or(JoinHandle::is_finished);
            if self.reaped && workers_done {
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            thread::sleep(remaining.min(Duration::from_millis(5)));
        }
        if !self.reaped {
            failures.push("child_reap_unconfirmed".into());
        }
        for (name, worker) in [
            ("reader", self.reader.take()),
            ("writer", self.writer.take()),
        ] {
            if let Some(worker) = worker {
                if worker.is_finished() {
                    if worker.join().is_err() {
                        failures.push(format!("{name}_panicked"));
                    }
                } else {
                    failures.push(format!("{name}_shutdown_unconfirmed"));
                }
            }
        }
        if let Some(worker) = self.stderr_worker.take() {
            if worker.is_finished() {
                match worker.join() {
                    Ok(Ok(())) => (),
                    Ok(Err(error)) => failures.push(format!("stderr_io:{:?}", error.kind())),
                    Err(_) => failures.push("stderr_panicked".into()),
                }
            } else {
                failures.push("stderr_shutdown_unconfirmed".into());
            }
        }
        self.cleanup_failures = failures.clone();
        failures
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}
