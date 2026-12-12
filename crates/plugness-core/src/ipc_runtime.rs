//! Bounded owned-session runner. One fresh Store per worker, no global DB lock.
//! Callbacks and synchronous DB work must eventually return: shutdown joins
//! scoped workers and cannot forcibly interrupt a hung factory/clock/transaction.
//! The caller's I/O timeout bounds response writes; idle reads are polled. Native
//! cancellation may outlive joined session workers while retaining its buffers.
use crate::{
    ipc_approval::Service,
    ipc_daemon::{self, Activity, Server},
    sqlite_store::Store,
};
use plugness_ir::trail_mask::Secret;
use plugness_types::DomainId;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread::{self, ScopedJoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub struct Worker {
    pub store: Store,
    pub domain: DomainId,
    pub secrets: Vec<Secret>,
}
#[derive(Debug)]
pub enum Error {
    InvalidTimeout,
    Daemon(ipc_daemon::Error),
    WorkerInitialization,
    Clock,
    ThreadSpawn,
    WorkerPanicked,
}
/// Production wall-clock input; failures have no synthetic timestamp fallback.
pub fn unix_millis() -> Result<i64, Error> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Clock)?;
    i64::try_from(elapsed.as_millis()).map_err(|_| Error::Clock)
}
/// Accepted counts acquired pipe sessions. Completed means normal close or
/// cooperative stop; failed means a session transport/protocol/worker failure.
/// Systemic errors return Err after draining, rather than a partial report.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub accepted: u64,
    pub completed: u64,
    pub failed: u64,
}
enum Finished {
    Completed,
    Failed,
    Systemic(Error),
}

fn account(result: thread::Result<Finished>, report: &mut Report, failure: &mut Option<Error>) {
    match result {
        Ok(Finished::Completed) => report.completed += 1,
        Ok(Finished::Failed) => report.failed += 1,
        Ok(Finished::Systemic(error)) => {
            report.failed += 1;
            if failure.is_none() {
                *failure = Some(error);
            }
        }
        Err(_) => {
            report.failed += 1;
            if failure.is_none() {
                *failure = Some(Error::WorkerPanicked);
            }
        }
    }
}
fn valid_timeout(timeout: Duration) -> bool {
    !timeout.is_zero() && timeout <= Duration::from_secs(60)
}

/// Run until stop or a systemic failure, then stop admission, wait for admitted
/// commits, and join every session worker. Client errors never stop the daemon.
/// Clock sampling occurs after each blocking read, immediately before dispatch.
pub fn run(
    mut server: Server,
    stop: &AtomicBool,
    factory: &(impl Fn() -> Result<Worker, Error> + Sync),
    clock: &(impl Fn() -> Result<i64, Error> + Sync),
    io_timeout: Duration,
) -> Result<Report, Error> {
    if !valid_timeout(io_timeout) {
        let _ = server.shutdown();
        return Err(Error::InvalidTimeout);
    }
    let stopping = AtomicBool::new(false);
    thread::scope(|scope| {
        let mut handles: Vec<ScopedJoinHandle<'_, Finished>> =
            Vec::with_capacity(ipc_daemon::MAX_SESSIONS);
        let mut report = Report::default();
        let mut failure = None;
        while !stop.load(Ordering::Acquire) && failure.is_none() {
            let mut index = 0;
            while index < handles.len() {
                if handles[index].is_finished() {
                    account(handles.swap_remove(index).join(), &mut report, &mut failure);
                } else {
                    index += 1;
                }
            }
            if failure.is_some() || stop.load(Ordering::Acquire) {
                break;
            }
            if handles.len() >= ipc_daemon::MAX_SESSIONS {
                thread::sleep(Duration::from_millis(10));
                continue;
            }
            let mut session = match server.accept(Duration::from_millis(100)) {
                Ok(session) => session,
                Err(ipc_daemon::Error::Transport(error))
                    if error.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(ipc_daemon::Error::Capacity) => {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }
                Err(ipc_daemon::Error::Transport(error))
                    if error.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }
                Err(error) => {
                    failure = Some(Error::Daemon(error));
                    break;
                }
            };
            report.accepted += 1;
            let stopping = &stopping;
            let worker = thread::Builder::new()
                .name("plugness-ipc-session".into())
                .spawn_scoped(scope, move || {
                    if stopping.load(Ordering::Acquire) || stop.load(Ordering::Acquire) {
                        return Finished::Completed;
                    }
                    let mut worker = match factory() {
                        Ok(worker) => worker,
                        Err(_) => return Finished::Systemic(Error::WorkerInitialization),
                    };
                    loop {
                        if stopping.load(Ordering::Acquire) || stop.load(Ordering::Acquire) {
                            return Finished::Completed;
                        }
                        let mut service = Service {
                            store: &mut worker.store,
                            domain: &worker.domain,
                            clock: 0,
                            secrets: &worker.secrets,
                        };
                        match session.poll_with_clock(&mut service, io_timeout, || clock().ok()) {
                            Ok(Activity::Progress | Activity::Idle) => (),
                            Ok(Activity::Closed) => return Finished::Completed,
                            Err(ipc_daemon::Error::ClockUnavailable) => {
                                return Finished::Systemic(Error::Clock);
                            }
                            Err(_)
                                if stopping.load(Ordering::Acquire)
                                    || stop.load(Ordering::Acquire) =>
                            {
                                return Finished::Completed;
                            }
                            Err(_) => return Finished::Failed,
                        }
                    }
                });
            match worker {
                Ok(handle) => handles.push(handle),
                Err(_) => {
                    report.failed += 1;
                    failure = Some(Error::ThreadSpawn);
                    break;
                }
            }
        }
        stopping.store(true, Ordering::Release);
        if let Err(error) = server.shutdown() {
            if failure.is_none() {
                failure = Some(Error::Daemon(error));
            }
        }
        for handle in handles {
            account(handle.join(), &mut report, &mut failure);
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(report),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn pre_set_stop_and_invalid_timeout_never_initialize_workers() {
        use crate::operator_home::Home;
        use std::sync::atomic::AtomicU64;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        for invalid in [false, true] {
            let fixture = Fixture(std::env::temp_dir().join(format!(
                "plugness-runtime-boundary-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )));
            std::fs::create_dir(&fixture.0).unwrap();
            let project = fixture.0.join("project");
            std::fs::create_dir(&project).unwrap();
            let home_path = fixture.0.join("home");
            let home = Home::create(&home_path, &project, &[]).unwrap();
            let server = Server::bind(home).unwrap();
            let result = run(
                server,
                &AtomicBool::new(!invalid),
                &|| panic!("worker factory must not run"),
                &|| panic!("clock must not run"),
                if invalid {
                    Duration::ZERO
                } else {
                    Duration::from_secs(1)
                },
            );
            if invalid {
                assert!(matches!(result, Err(Error::InvalidTimeout)));
            } else {
                assert_eq!(result.unwrap(), Report::default());
            }
            // Both paths release the singleton claim and listening endpoint.
            drop(Server::bind(Home::open(&home_path, &project, &[]).unwrap()).unwrap());
        }
    }
    #[test]
    fn timeout_policy_and_error_accounting_are_bounded_and_distinct() {
        assert!(!valid_timeout(Duration::ZERO));
        assert!(valid_timeout(Duration::from_nanos(1)));
        assert!(valid_timeout(Duration::from_secs(60)));
        assert!(!valid_timeout(Duration::from_secs(61)));
        let mut report = Report::default();
        let mut failure = None;
        account(Ok(Finished::Failed), &mut report, &mut failure);
        assert!(failure.is_none());
        account(Ok(Finished::Completed), &mut report, &mut failure);
        account(
            Ok(Finished::Systemic(Error::Clock)),
            &mut report,
            &mut failure,
        );
        account(Err(Box::new("fixture panic")), &mut report, &mut failure);
        assert!(matches!(failure, Some(Error::Clock)));
        assert_eq!(report.completed, 1);
        assert_eq!(report.failed, 3);
    }
}
