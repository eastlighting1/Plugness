//! Bounded one-shot process plumbing, not authorization to execute arbitrary Git
//! subcommands. Repository config, hooks, aliases and filters remain caller
//! concerns. Executable identity is explicit, not hash-pinned or sandboxed.
//! Git environment semantics: https://git-scm.com/docs/git . Older Git versions
//! may ignore newer environment settings; callers must enforce their version floor.
use std::{
    ffi::OsString,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
pub const MAX_OUTPUT: usize = 16 * 1024 * 1024;
const MAX_READERS: usize = 16;
static READERS: AtomicUsize = AtomicUsize::new(0);
struct Permit;
impl Permit {
    fn acquire() -> Result<Self, Failure> {
        READERS
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_READERS).then_some(n + 1)
            })
            .map(|_| Self)
            .map_err(|_| Failure::Capacity)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        READERS.fetch_sub(1, Ordering::AcqRel);
    }
}
#[derive(Debug)]
pub enum Failure {
    InvalidExecutable,
    InvalidCwd,
    InvalidLimits,
    Capacity,
    Spawn(io::Error),
    Io(io::Error),
    ThreadSpawn,
    Worker,
    Timeout,
    OutputLimit,
}
#[derive(Debug, Clone, Copy)]
pub struct Cleanup {
    /// Direct child exit observed with try_wait. Never proves descendant exit.
    pub child_exited: bool,
    /// Both owned readers finished; unfinished workers retain their cap permits.
    pub readers_finished: bool,
}
#[derive(Debug)]
pub struct Error {
    pub cause: Failure,
    pub cleanup: Cleanup,
}
fn before_spawn(cause: Failure) -> Error {
    Error {
        cause,
        cleanup: Cleanup {
            child_exited: true,
            readers_finished: true,
        },
    }
}
/// No Debug: process output can contain source content and credentials.
pub struct Output {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
}
pub struct Runner {
    executable: PathBuf,
}
impl Runner {
    pub(crate) fn executable(&self) -> &Path { &self.executable }
}
fn limits(timeout: Duration, max: usize) -> bool {
    !timeout.is_zero() && timeout <= Duration::from_secs(60) && (1..=MAX_OUTPUT).contains(&max)
}
fn command(executable: &Path, cwd: &Path, args: &[OsString]) -> Command {
    let mut cmd = Command::new(executable);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.current_dir(cwd).args(args).env_clear();
    for key in ["SystemRoot", "WINDIR", "PATH", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}
fn capture(mut source: impl Read, keep: bool, max: usize) -> Result<Vec<u8>, Failure> {
    let mut output = Vec::new();
    let mut buffer = [0u8; 8192];
    let mut count = 0usize;
    loop {
        let read = match source.read(&mut buffer) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            result => result.map_err(Failure::Io)?,
        };
        if read == 0 {
            return Ok(output);
        }
        count = count.checked_add(read).ok_or(Failure::OutputLimit)?;
        if count > max {
            return Err(Failure::OutputLimit);
        }
        if keep {
            output.extend_from_slice(&buffer[..read]);
        }
    }
}
fn reader(
    source: impl Read + Send + 'static,
    stdout: bool,
    max: usize,
    permit: Permit,
    sender: mpsc::SyncSender<(bool, Result<Vec<u8>, Failure>)>,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("plugness-git-reader".into())
        .spawn(move || {
            let _permit = permit;
            let result = capture(source, stdout, max);
            let _ = sender.send((stdout, result));
        })
}
fn cleanup(child: &mut Child, readers: Vec<JoinHandle<()>>, already_exited: bool) -> Cleanup {
    let mut exited = already_exited;
    if !exited {
        let _ = child.kill();
        let end = Instant::now() + Duration::from_millis(250);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => {
                    exited = true;
                    break;
                }
                Err(_) => break,
                _ => (),
            }
            if Instant::now() >= end {
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
    let mut finished = true;
    for handle in readers {
        if handle.is_finished() {
            let _ = handle.join();
        } else {
            finished = false;
        } // detach, never await a descendant-held pipe
    }
    Cleanup {
        child_exited: exited,
        readers_finished: finished,
    }
}
impl Runner {
    pub fn new(executable: &Path) -> Result<Self, Error> {
        if !executable.is_absolute() || !executable.is_file() {
            return Err(before_spawn(Failure::InvalidExecutable));
        }
        let executable = executable
            .canonicalize()
            .map_err(|_| before_spawn(Failure::InvalidExecutable))?;
        Ok(Self { executable })
    }
    /// The deadline bounds supervision after spawn, plus at most 250ms direct-
    /// child cleanup polling. OS spawn/kill calls themselves are synchronous.
    /// Detached readers can outlive this call, globally capped at sixteen.
    pub fn run(
        &self,
        cwd: &Path,
        args: &[OsString],
        timeout: Duration,
        max_output: usize,
    ) -> Result<Output, Error> {
        if !limits(timeout, max_output) {
            return Err(before_spawn(Failure::InvalidLimits));
        }
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err(before_spawn(Failure::InvalidCwd));
        }
        let out_permit = Permit::acquire().map_err(before_spawn)?;
        let err_permit = Permit::acquire().map_err(before_spawn)?;
        use plugness_platform::SpawnAlone;
        let mut child = command(&self.executable, cwd, args)
            .spawn_alone()
            .map_err(|e| before_spawn(Failure::Spawn(e)))?;
        let deadline = Instant::now() + timeout;
        let (sender, receiver) = mpsc::sync_channel(2);
        let mut readers = Vec::with_capacity(2);
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let mut spawn_failed = false;
        for result in [
            reader(stdout, true, max_output, out_permit, sender.clone()),
            reader(stderr, false, max_output, err_permit, sender.clone()),
        ] {
            match result {
                Ok(handle) => readers.push(handle),
                Err(_) => spawn_failed = true,
            }
        }
        drop(sender);
        if spawn_failed {
            return Err(Error {
                cause: Failure::ThreadSpawn,
                cleanup: cleanup(&mut child, readers, false),
            });
        }
        let mut stdout = None;
        let mut stderr_done = false;
        let mut status = None;
        let result = loop {
            match child.try_wait() {
                Ok(Some(value)) => status = Some(value),
                Err(e) => break Err(Failure::Io(e)),
                _ => (),
            }
            match receiver.try_recv() {
                Ok((is_stdout, Ok(bytes))) => {
                    if is_stdout {
                        stdout = Some(bytes);
                    } else {
                        stderr_done = true;
                    }
                }
                Ok((_, Err(error))) => break Err(error),
                Err(mpsc::TryRecvError::Disconnected) if stdout.is_none() || !stderr_done => {
                    break Err(Failure::Worker);
                }
                _ => (),
            }
            if let Some(exit) = status {
                if stderr_done && stdout.is_some() {
                    break Ok(Output {
                        success: exit.success(),
                        code: exit.code(),
                        stdout: stdout.take().unwrap(),
                    });
                }
            }
            if Instant::now() >= deadline {
                break Err(Failure::Timeout);
            }
            thread::sleep(Duration::from_millis(2));
        };
        let cleanup = cleanup(&mut child, readers, status.is_some());
        result.map_err(|cause| Error { cause, cleanup })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "subprocess fixture invoked by supervisor tests"]
    fn reader_fixture() {
        use std::io::Write;
        std::io::stdout().write_all(&[b'x'; 2048]).unwrap();
        std::io::stdout().flush().unwrap();
        thread::sleep(Duration::from_millis(100));
    }
    #[test]
    fn direct_child_output_status_limit_and_deadline() {
        let executable = std::env::current_exe().unwrap();
        let cwd = std::env::current_dir().unwrap();
        let runner = Runner::new(&executable).unwrap();
        let args: Vec<OsString> = [
            "--exact",
            "git_process::tests::reader_fixture",
            "--ignored",
            "--nocapture",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let output = runner
            .run(&cwd, &args, Duration::from_secs(5), 4096)
            .unwrap();
        assert!(output.success);
        assert_eq!(output.code, Some(0));
        assert!(
            output
                .stdout
                .windows(2048)
                .any(|bytes| bytes == [b'x'; 2048])
        );
        let error = runner
            .run(&cwd, &args, Duration::from_secs(5), 512)
            .err()
            .unwrap();
        assert!(matches!(error.cause, Failure::OutputLimit));
        assert!(error.cleanup.child_exited);
        let started = Instant::now();
        let error = runner
            .run(&cwd, &args, Duration::from_millis(1), 4096)
            .err()
            .unwrap();
        assert!(matches!(error.cause, Failure::Timeout));
        assert!(started.elapsed() < Duration::from_secs(2));
    }
    #[test]
    fn bounds_and_capture_do_not_retain_stderr_or_excess() {
        assert!(!limits(Duration::ZERO, 1));
        assert!(!limits(Duration::from_secs(61), 1));
        assert!(!limits(Duration::from_secs(1), MAX_OUTPUT + 1));
        assert!(capture(&b"abc"[..], false, 3).unwrap().is_empty());
        assert_eq!(capture(&b"abc"[..], true, 3).unwrap(), b"abc");
        assert!(matches!(
            capture(&b"abcd"[..], true, 3),
            Err(Failure::OutputLimit)
        ));
        assert!(Runner::new(Path::new("git")).is_err());
        assert!(Runner::new(&std::env::temp_dir()).is_err());
    }
    #[test]
    fn explicit_environment_contains_no_inherited_git_overrides() {
        let cmd = command(Path::new("fixture"), Path::new("."), &[]);
        let env: std::collections::BTreeMap<_, _> = cmd
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.unwrap().to_string_lossy().into_owned(),
                )
            })
            .collect();
        assert_eq!(env["GIT_CONFIG_NOSYSTEM"], "1");
        assert_eq!(env["GIT_TERMINAL_PROMPT"], "0");
        assert_eq!(env["GIT_NO_LAZY_FETCH"], "1");
        assert!(!env.contains_key("GIT_CONFIG_COUNT"));
        assert!(!env.contains_key("GIT_DIR"));
        assert!(!env.contains_key("GIT_WORK_TREE"));
    }
}
