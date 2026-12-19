//! Bounded check execution. Process containment alone is NOT a Fence.
pub mod bubblewrap;
pub mod appcontainer;
use crate::output_check::{CommandResult, CommandSpec, Executor, Verdict};
use plugness_platform::{ContainedChild, DirectoryBinding};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
pub const OUTPUT_LIMIT: usize = 65536;
static READERS: AtomicUsize = AtomicUsize::new(0);
struct Permit;
impl Permit {
    fn get() -> Option<Self> {
        READERS
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < 16).then_some(n + 1)
            })
            .ok()
            .map(|_| Self)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        READERS.fetch_sub(1, Ordering::AcqRel);
    }
}
/// A platform backend must apply the session's filesystem/network Fence before
/// any command instruction executes. Implementations may not just spawn a child
/// and relabel it sandboxed. The unavailable backend below is the safe default.
pub trait Sandbox {
    fn command_exit(&self, code: i32) -> std::result::Result<i32, &'static str> {
        Ok(code)
    }
    fn spawn(
        &mut self,
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
    ) -> io::Result<ContainedChild>;
}
pub struct Unavailable;
impl Sandbox for Unavailable {
    fn spawn(
        &mut self,
        _: &Path,
        _: &[OsString],
        _: &Path,
        _: &[(OsString, OsString)],
    ) -> io::Result<ContainedChild> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "check sandbox unavailable",
        ))
    }
}
pub struct Runner<S> {
    root: DirectoryBinding,
    executables: BTreeMap<String, PathBuf>,
    env: Vec<(OsString, OsString)>,
    sandbox: S,
}
impl<S: Sandbox> Runner<S> {
    /// Explicit executable inventory; no PATH lookup or Workcell-controlled
    /// command replacement. The Sandbox is responsible for actual OS enforcement.
    pub fn new(
        workcell: &Path,
        executables: BTreeMap<String, PathBuf>,
        env: Vec<(OsString, OsString)>,
        sandbox: S,
    ) -> io::Result<Self> {
        for (key, value) in &env {
            if ![
                "SystemRoot",
                "WINDIR",
                "PATH",
                "TEMP",
                "TMP",
                "LANG",
                "LC_ALL",
                "PYTHONDONTWRITEBYTECODE",
            ]
            .iter()
            .any(|allowed| key == allowed)
                || value.to_string_lossy().contains('\0')
                || (key == "PYTHONDONTWRITEBYTECODE" && value != "1")
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid check environment",
                ));
            }
        }
        if executables.values().any(|p| !p.is_absolute()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "absolute executable inventory required",
            ));
        }
        Ok(Self {
            root: DirectoryBinding::open(workcell)?,
            executables,
            env,
            sandbox,
        })
    }
    fn execute(
        &mut self,
        command: &CommandSpec,
    ) -> std::result::Result<(i32, u64, String, String), &'static str> {
        let start = Instant::now();
        if command.timeout.is_zero()
            || command.timeout > Duration::from_secs(3600)
            || command.argv.is_empty()
        {
            return Err("invalid_command");
        }
        let relative = command
            .cwd
            .parse::<plugness_types::ProjectPath>()
            .map_err(|_| "invalid_cwd")?;
        let cwd_path = if relative.as_str() == "." { self.root.path().to_owned() }
            else { self.root.path().join(relative.as_str()) };
        let cwd = DirectoryBinding::open(&cwd_path)
            .map_err(|_| "invalid_cwd")?;
        if !plugness_platform::path_within(cwd.path(), self.root.path())
            .map_err(|_| "invalid_cwd")?
        {
            return Err("outside_workcell");
        }
        let executable = self
            .executables
            .get(&command.argv[0])
            .ok_or("command_not_found")?;
        let parent = DirectoryBinding::open(executable.parent().ok_or("invalid_executable")?)
            .map_err(|_| "invalid_executable")?;
        let name = executable
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("invalid_executable")?;
        let _executable_guard = parent
            .open_source_file(name)
            .map_err(|_| "invalid_executable")?;
        let first = Permit::get().ok_or("capture_capacity")?;
        let second = Permit::get().ok_or("capture_capacity")?;
        let args = command.argv[1..]
            .iter()
            .map(OsString::from)
            .collect::<Vec<_>>();
        let mut child = self
            .sandbox
            .spawn(executable, &args, cwd.path(), &self.env)
            .map_err(|_| "sandbox_or_spawn_failed")?;
        let mut readers = Vec::new();
        let result = (|| {
            drop(child.stdin.take());
            let (sender, receiver) = mpsc::sync_channel(2);
            for (index, source, permit) in [
                (0, child.stdout.take(), first),
                (1, child.stderr.take(), second),
            ] {
                let source = source.ok_or("capture_unavailable")?;
                let sender = sender.clone();
                let reader = thread::Builder::new()
                    .name("plugness-check-output".into())
                    .spawn(move || {
                        let _permit = permit;
                        let result = capture(source);
                        let _ = sender.send((index, result));
                    })
                    .map_err(|_| "capture_spawn_failed")?;
                readers.push(reader);
            }
            drop(sender);
            let mut hashes: [Option<String>; 2] = [None, None];
            let mut status = None;
            loop {
                while let Ok((index, result)) = receiver.try_recv() {
                    match result {
                        Ok(hash) => hashes[index] = Some(hash),
                        Err(reason) => {
                            return Err(reason);
                        }
                    }
                }
                if status.is_none() {
                    status = child.try_wait().map_err(|_| "wait_failed")?;
                }
                if let Some(status) = status {
                    if hashes.iter().all(Option::is_some) {
                        let code = self
                            .sandbox
                            .command_exit(status.code().ok_or("command_signal")?)?;
                        return Ok((
                            code,
                            start.elapsed().as_millis() as u64,
                            hashes[0].take().unwrap(),
                            hashes[1].take().unwrap(),
                        ));
                    }
                }
                if start.elapsed() >= command.timeout {
                    return Err("command_timeout");
                }
                thread::sleep(Duration::from_millis(2));
            }
        })();
        // TerminateJobObject/SIGKILL request termination asynchronously. Do not
        // report a finished check while its image or descendants remain alive.
        let cleanup = stop_and_observe(&mut child);
        drop(child);
        let deadline = Instant::now() + Duration::from_secs(1);
        while readers.iter().any(|reader| !reader.is_finished()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        let mut drained = true;
        for reader in readers {
            if reader.is_finished() {
                drained &= reader.join().is_ok();
            } else {
                drained = false;
            }
        }
        cleanup?;
        if !drained {
            // A slow end of the output must not hide why the command failed.
            return result.and(Err("capture_cleanup_failed"));
        }
        result
    }
}
fn stop_and_observe(child: &mut ContainedChild) -> std::result::Result<(), &'static str> {
    child.kill().map_err(|_| "command_cleanup_failed")?;
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        if child
            .try_wait()
            .map_err(|_| "command_cleanup_failed")?
            .is_some()
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("command_cleanup_timeout");
        }
        thread::sleep(Duration::from_millis(2));
    }
}
fn capture(mut source: impl Read) -> std::result::Result<String, &'static str> {
    let mut digest = Sha256::new();
    let mut total = 0;
    let mut bytes = [0u8; 8192];
    loop {
        let count = match source.read(&mut bytes) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err("capture_failed"),
            Ok(n) => n,
        };
        if count == 0 {
            break;
        }
        total += count;
        if total > OUTPUT_LIMIT {
            return Err("capture_limit");
        }
        digest.update(&bytes[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}
impl<S: Sandbox> Executor for Runner<S> {
    fn run(&mut self, command: &CommandSpec) -> CommandResult {
        match self.execute(command) {
            Ok((code, duration_ms, stdout_sha256, stderr_sha256)) => CommandResult {
                id: command.id.clone(),
                verdict: if command.ok_exit.contains(&code) {
                    Verdict::Pass
                } else {
                    Verdict::Fail
                },
                exit_code: Some(code),
                duration_ms,
                stdout_sha256,
                stderr_sha256,
                reason: None,
            },
            Err(reason) => CommandResult::error(&command.id, reason),
        }
    }
}
