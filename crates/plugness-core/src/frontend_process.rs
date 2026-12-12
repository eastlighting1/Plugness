//! Supervised FEP child with one blocking I/O worker and a separate stderr drain.
use crate::{
    frontend_launch,
    frontend_lock::Entry,
    frontend_session::{self, Session},
    frontend_stderr::{self, Capture},
    frontend_wire::{self, Response},
};
use plugness_platform::ContainedChild as Child;
use serde_json::Value;
use std::{
    io::{self, BufReader},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Resource bound, not a frontend protocol limit. A group remains charged until
/// both workers exit, even if descendants retain pipes after direct-child exit.
pub const MAX_WORKER_GROUPS: usize = 64;
static WORKER_GROUPS: AtomicUsize = AtomicUsize::new(0);
struct WorkerPermit(&'static AtomicUsize);
impl WorkerPermit {
    fn acquire(counter: &'static AtomicUsize) -> io::Result<Arc<Self>> {
        counter
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_WORKER_GROUPS).then_some(n + 1)
            })
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "frontend worker capacity exhausted",
                )
            })?;
        Ok(Arc::new(Self(counter)))
    }
}
impl Drop for WorkerPermit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Clone, Copy)]
pub struct Limits {
    pub compile: Duration,
    pub light: Duration,
    pub shutdown: Duration,
    pub max_line: usize,
    pub max_output: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            compile: Duration::from_secs(30),
            light: Duration::from_secs(10),
            shutdown: Duration::from_secs(5),
            max_line: frontend_wire::MAX_LINE_BYTES,
            max_output: frontend_wire::MAX_RESPONSE_BYTES,
        }
    }
}
#[derive(Debug)]
pub enum Error {
    Launch(frontend_launch::Error),
    Io(io::Error),
    Session(frontend_session::Error),
    Timeout,
    WorkerStopped,
    Closed,
    UnsuccessfulExit,
    ShutdownTimeout,
    ResultProtocol(&'static str),
    Remote(Response),
    Cleanup {
        original: Box<Error>,
        failure: CleanupFailure,
    },
}

/// Cleanup could not confirm child exit. The triggering failure is retained
/// separately in Error::Cleanup; callers must not report termination as proven.
#[derive(Debug)]
pub struct CleanupFailure {
    pub child_id: u32,
    pub kill: Option<io::Error>,
    pub reap: Option<io::Error>,
    pub timed_out: bool,
}

trait ChildControl {
    fn child_id(&self) -> u32;
    fn exited(&mut self) -> io::Result<bool>;
    fn kill_child(&mut self) -> io::Result<()>;
}
impl ChildControl for Child {
    fn child_id(&self) -> u32 {
        self.id()
    }
    fn exited(&mut self) -> io::Result<bool> {
        self.try_wait().map(|status| status.is_some())
    }
    fn kill_child(&mut self) -> io::Result<()> {
        self.kill()
    }
}

fn stop_child(child: &mut impl ChildControl, timeout: Duration) -> Result<(), CleanupFailure> {
    if matches!(child.exited(), Ok(true)) {
        return Ok(());
    }
    if let Err(kill) = child.kill_child() {
        // Exit can race kill. One nonblocking observation resolves that race;
        // a failed kill must never be followed by a potentially endless wait.
        return match child.exited() {
            Ok(true) => Ok(()),
            result => Err(CleanupFailure {
                child_id: child.child_id(),
                kill: Some(kill),
                reap: result.err(),
                timed_out: false,
            }),
        };
    }
    let start = Instant::now();
    loop {
        match child.exited() {
            Ok(true) => return Ok(()),
            Err(reap) => {
                return Err(CleanupFailure {
                    child_id: child.child_id(),
                    kill: None,
                    reap: Some(reap),
                    timed_out: false,
                });
            }
            Ok(false) => (),
        }
        if start.elapsed() >= timeout {
            return Err(CleanupFailure {
                child_id: child.child_id(),
                kill: None,
                reap: None,
                timed_out: true,
            });
        }
        thread::sleep(Duration::from_millis(2).min(timeout.saturating_sub(start.elapsed())));
    }
}

fn attach_cleanup(original: Error, cleanup: Result<(), CleanupFailure>) -> Error {
    match cleanup {
        Ok(()) => original,
        Err(failure) => Error::Cleanup {
            original: Box::new(original),
            failure,
        },
    }
}
enum Request {
    Handshake(String),
    Call(String, Value),
}
pub struct Process {
    child: Child,
    requests: Option<SyncSender<Request>>,
    responses: Receiver<Result<Response, frontend_session::Error>>,
    worker: Option<JoinHandle<()>>,
    stderr_worker: Option<JoinHandle<io::Result<()>>>,
    stderr: Capture,
    limits: Limits,
    closed: bool,
    reaped: bool,
    identity: crate::frontend_lock::VerifiedExecutable,
}
impl Process {
    pub fn spawn(
        entry: &Entry,
        executable: &Path,
        project_root: &Path,
        limits: Limits,
    ) -> Result<Self, Error> {
        if limits.compile.is_zero()
            || limits.light.is_zero()
            || limits.shutdown.is_zero()
            || limits.max_line == 0
            || limits.max_output == 0
        {
            return Err(Error::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "frontend limits must be positive",
            )));
        }
        let permit = WorkerPermit::acquire(&WORKER_GROUPS).map_err(Error::Io)?;
        let (command, verified) =
            frontend_launch::prepare(entry, executable, project_root).map_err(Error::Launch)?;
        let environment = command
            .get_envs()
            .filter_map(|(key, value)| value.map(|value| (key.to_owned(), value.to_owned())))
            .collect::<Vec<_>>();
        let cwd = command
            .get_current_dir()
            .ok_or_else(|| Error::Io(io::Error::other("missing frontend working directory")))?;
        let mut child =
            Child::spawn_ephemeral(Path::new(command.get_program()), cwd, &environment).map_err(Error::Io)?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let (capture, stderr_worker) =
            match frontend_stderr::start_with_guard(stderr, permit.clone()) {
                Ok(result) => result,
                Err(error) => {
                    return Err(attach_cleanup(
                        Error::Io(error),
                        stop_child(&mut child, limits.shutdown),
                    ));
                }
            };
        let (requests, rx) = mpsc::sync_channel(1);
        let (tx, responses) = mpsc::sync_channel(1);
        let name = verified.name().to_owned();
        let version = verified.version().to_owned();
        let worker = thread::Builder::new()
            .name("plugness-fep-io".into())
            .spawn(move || {
                let _permit = permit;
                let mut session = Session::new(
                    BufReader::new(stdout),
                    stdin,
                    limits.max_line,
                    limits.max_output,
                );
                while let Ok(request) = rx.recv() {
                    let result = match request {
                        Request::Handshake(core_version) => {
                            session.handshake(&name, &core_version).and_then(|()| {
                                if session.frontend_version() != Some(version.as_str()) {
                                    Err(frontend_session::Error::Wire(
                                        frontend_wire::Error::Protocol(
                                            "handshake version differs from lock",
                                        ),
                                    ))
                                } else {
                                    Ok(Response::Result(Value::Null))
                                }
                            })
                        }
                        Request::Call(method, params) => session.call(&method, params),
                    };
                    if tx.send(result).is_err() {
                        break;
                    }
                }
                // Closing the command channel drops Session and closes child stdin.
            });
        let worker = match worker {
            Ok(worker) => worker,
            Err(error) => {
                return Err(attach_cleanup(
                    Error::Io(error),
                    stop_child(&mut child, limits.shutdown),
                ));
            }
        };
        Ok(Self {
            identity: verified,
            child,
            requests: Some(requests),
            responses,
            worker: Some(worker),
            stderr_worker: Some(stderr_worker),
            stderr: capture,
            limits,
            closed: false,
            reaped: false,
        })
    }
    pub fn stderr_bytes(&self) -> Vec<u8> {
        self.stderr.bytes()
    }
    pub fn handshake(&mut self, core_version: &str) -> Result<(), Error> {
        self.exchange(Request::Handshake(core_version.into()), self.limits.light)
            .map(|_| ())
    }
    pub fn call(&mut self, method: &str, params: Value) -> Result<Response, Error> {
        let timeout = if matches!(method, "compile" | "export") {
            self.limits.compile
        } else {
            self.limits.light
        };
        self.exchange(Request::Call(method.into(), params), timeout)
    }

    pub fn detect(&mut self, params: Value) -> Result<Option<plugness_types::ProjectPath>, Error> {
        let response = self.call("detect", params)?;
        let Response::Result(value) = response else {
            return Err(Error::Remote(response));
        };
        crate::frontend_result::detect(&value)
            .map_err(|reason| self.stop_with(Error::ResultProtocol(reason)))
    }

    pub fn compile(
        &mut self,
        params: Value,
    ) -> Result<crate::frontend_result::CompileResult, Error> {
        let response = self.call("compile", params)?;
        let Response::Result(value) = response else {
            return Err(Error::Remote(response));
        };
        crate::frontend_result::compile(
            &value,
            self.identity.name(),
            self.identity.version(),
            self.identity.hash(),
        )
        .map_err(|reason| self.stop_with(Error::ResultProtocol(reason)))
    }
    pub fn file_operation(
        &mut self,
        operation: crate::frontend_files::Operation,
        params: Value,
    ) -> Result<crate::frontend_files::ResultFiles, Error> {
        let response = self.call(operation.method(), params)?;
        let Response::Result(value) = response else {
            return Err(Error::Remote(response));
        };
        crate::frontend_files::parse(operation, &value, self.identity.name())
            .map_err(|reason| self.stop_with(Error::ResultProtocol(reason)))
    }

    pub fn inspect_operation(
        &mut self,
        operation: crate::frontend_inspect::Operation,
        params: Value,
    ) -> Result<Value, Error> {
        let response = self.call(operation.method(), params.clone())?;
        let Response::Result(value) = response else {
            return Err(Error::Remote(response));
        };
        crate::frontend_inspect::parse(operation, &params, &value, self.identity.name())
            .map_err(|reason| self.stop_with(Error::ResultProtocol(reason)))
    }

    fn exchange(&mut self, request: Request, timeout: Duration) -> Result<Response, Error> {
        if self.closed {
            return Err(Error::Closed);
        }
        if self
            .requests
            .as_ref()
            .ok_or(Error::Closed)?
            .send(request)
            .is_err()
        {
            return Err(self.stop_with(Error::WorkerStopped));
        }
        match self.responses.recv_timeout(timeout) {
            Ok(Ok(result)) => Ok(result),
            Ok(Err(error)) => {
                if !matches!(
                    &error,
                    frontend_session::Error::NotInitialized
                        | frontend_session::Error::AlreadyInitialized
                        | frontend_session::Error::Negotiation(
                            crate::frontend_handshake::Error::UnsupportedMethod
                        )
                ) {
                    return Err(self.stop_with(Error::Session(error)));
                }
                Err(Error::Session(error))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Err(self.stop_with(Error::Timeout)),
            Err(_) => Err(self.stop_with(Error::WorkerStopped)),
        }
    }
    fn reap_finished_workers(&mut self) {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.is_finished())
        {
            let _ = self.worker.take().unwrap().join();
        }
        if self
            .stderr_worker
            .as_ref()
            .is_some_and(|worker| worker.is_finished())
        {
            let _ = self.stderr_worker.take().unwrap().join();
        }
    }
    fn terminate(&mut self, timeout: Duration) -> Result<(), CleanupFailure> {
        self.closed = true;
        self.requests.take();
        let result = stop_child(&mut self.child, timeout);
        self.reaped = result.is_ok();
        self.reap_finished_workers();
        result
    }
    fn stop_with(&mut self, original: Error) -> Error {
        let cleanup = self.terminate(self.limits.shutdown);
        attach_cleanup(original, cleanup)
    }
    pub fn shutdown(&mut self) -> Result<(), Error> {
        if self.closed {
            return Err(Error::Closed);
        }
        self.requests.take();
        let start = Instant::now();
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    self.closed = true;
                    self.reaped = true;
                    self.reap_finished_workers();
                    return if status.success() {
                        Ok(())
                    } else {
                        Err(Error::UnsuccessfulExit)
                    };
                }
                Err(error) => {
                    return Err(self.stop_with(Error::Io(error)));
                }
                Ok(None) => (),
            }
            if start.elapsed() >= self.limits.shutdown {
                return Err(self.stop_with(Error::ShutdownTimeout));
            }
            thread::sleep(
                Duration::from_millis(2).min(self.limits.shutdown.saturating_sub(start.elapsed())),
            );
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.terminate(self.limits.shutdown);
        }
        self.reap_finished_workers();
    }
}

#[cfg(test)]
mod cleanup_tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn worker_capacity_is_retained_until_last_worker_and_reacquired() {
        static TEST_GROUPS: AtomicUsize = AtomicUsize::new(0);
        let mut permits = (0..MAX_WORKER_GROUPS)
            .map(|_| WorkerPermit::acquire(&TEST_GROUPS).unwrap())
            .collect::<Vec<_>>();
        assert!(
            matches!(WorkerPermit::acquire(&TEST_GROUPS), Err(e) if e.kind()==io::ErrorKind::WouldBlock)
        );
        let lingering = permits.last().unwrap().clone();
        permits.pop();
        assert!(WorkerPermit::acquire(&TEST_GROUPS).is_err());
        drop(lingering);
        permits.push(WorkerPermit::acquire(&TEST_GROUPS).unwrap());
        drop(permits);
        assert_eq!(TEST_GROUPS.load(Ordering::Acquire), 0);
    }

    #[test]
    fn defaults_match_fep_contract() {
        let limits = Limits::default();
        assert_eq!(limits.compile, Duration::from_secs(30));
        assert_eq!(limits.light, Duration::from_secs(10));
        assert_eq!(limits.shutdown, Duration::from_secs(5));
        assert_eq!(limits.max_line, 64 * 1024 * 1024);
        assert_eq!(limits.max_output, 64 * 1024 * 1024);
    }

    struct FakeChild {
        observations: VecDeque<io::Result<bool>>,
        kill_error: Option<io::Error>,
        kills: usize,
        polls: usize,
    }
    impl ChildControl for FakeChild {
        fn child_id(&self) -> u32 {
            42
        }
        fn exited(&mut self) -> io::Result<bool> {
            self.polls += 1;
            self.observations
                .pop_front()
                .expect("unexpected additional poll")
        }
        fn kill_child(&mut self) -> io::Result<()> {
            self.kills += 1;
            self.kill_error.take().map_or(Ok(()), Err)
        }
    }
    fn child(observations: Vec<io::Result<bool>>, kill_fails: bool) -> FakeChild {
        FakeChild {
            observations: observations.into(),
            kill_error: kill_fails
                .then(|| io::Error::new(io::ErrorKind::PermissionDenied, "kill denied")),
            kills: 0,
            polls: 0,
        }
    }
    #[test]
    fn failed_kill_never_waits_and_preserves_original_failure() {
        let mut child = child(vec![Ok(false), Ok(false)], true);
        let cleanup = stop_child(&mut child, Duration::from_secs(30));
        assert_eq!((child.kills, child.polls), (1, 2));
        let Error::Cleanup { original, failure } = attach_cleanup(Error::Timeout, cleanup) else {
            panic!("cleanup failure must remain explicit");
        };
        assert!(matches!(*original, Error::Timeout));
        assert_eq!(failure.child_id, 42);
        assert!(failure.kill.is_some() && failure.reap.is_none() && !failure.timed_out);
    }
    #[test]
    fn cleanup_handles_exit_race_reap_errors_and_bounded_polling() {
        let mut already_exited = child(vec![Ok(true)], false);
        stop_child(&mut already_exited, Duration::ZERO).unwrap();
        assert_eq!(already_exited.kills, 0);
        let mut race = child(vec![Ok(false), Ok(true)], true);
        stop_child(&mut race, Duration::ZERO).unwrap();
        let mut reap_error = child(vec![Ok(false), Err(io::Error::other("reap failed"))], false);
        let failure = stop_child(&mut reap_error, Duration::ZERO).unwrap_err();
        assert!(failure.reap.is_some() && failure.kill.is_none() && !failure.timed_out);
        let mut still_running = child(vec![Ok(false), Ok(false)], false);
        assert!(
            stop_child(&mut still_running, Duration::ZERO)
                .unwrap_err()
                .timed_out
        );
        assert_eq!(still_running.polls, 2);
    }
}
