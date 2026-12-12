//! Windows physical approval service with independently owned sessions.
//! Callers schedule sessions and provide one Store per worker.
use crate::{ipc_connection, operator_auth::Authority, operator_home::Home};
use plugness_platform::{LocalPipe, LocalPipeListener};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Debug)]
pub enum Error {
    Home(crate::operator_home::Error),
    Authority(crate::operator_auth::Error),
    Transport(io::Error),
    Protocol(ipc_connection::Error),
    InvalidTimeout,
    ClockUnavailable,
    Capacity,
    Closed,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Activity {
    Idle,
    Progress,
    Closed,
}
pub struct Server {
    // Drop endpoint before releasing authority/home ownership.
    listener: Option<LocalPipeListener>,
    agents: Arc<crate::agent_auth::Registry>,
    authority: Arc<Authority>,
    identity: Arc<crate::serve_operation::RunningDaemon>,
    sessions: Arc<Sessions>,
    name: String,
    sequence: u64,
}
impl Server {
    /// Endpoint creation precedes new token publication. A busy/insecure pipe
    /// therefore cannot cause an existing token to be silently rotated.
    pub fn bind(home: Home) -> Result<Self, Error> {
        let home = home.claim().map_err(Error::Home)?;
        let name = home.endpoint_name().map_err(Error::Home)?;
        let listener = LocalPipeListener::bind(&name).map_err(Error::Transport)?;
        let authority = Authority::publish_claimed(home).map_err(Error::Authority)?;
        Ok(Self {
            listener: Some(listener),
            agents: Arc::default(),
            authority: Arc::new(authority),
            identity: Arc::new(crate::serve_operation::RunningDaemon::new(name.clone())),
            sessions: Arc::new(Sessions {
                active: AtomicUsize::new(0),
                stopped: AtomicBool::new(false),
            }),
            name,
            sequence: 0,
        })
    }
    pub fn set_agents(&mut self, agents: Arc<crate::agent_auth::Registry>) {
        self.agents = agents;
    }
    pub fn agents(&self) -> Arc<crate::agent_auth::Registry> {
        self.agents.clone()
    }
    pub fn endpoint_name(&self) -> &str {
        &self.name
    }
    /// Refuse new authorization and wait for admitted synchronous operations.
    /// Success is a commit barrier, not a promise that peers have read replies
    /// or that native cancellation has finished. Must not be called from an
    /// operation holding this server's authorization guard.
    pub fn shutdown(&mut self) -> Result<(), Error> {
        self.request_shutdown();
        self.authority.shutdown().map_err(Error::Authority)
    }
    fn request_shutdown(&mut self) {
        self.authority.request_shutdown();
        self.sessions.stopped.store(true, Ordering::Release);
        self.listener = None;
    }
    pub fn accept(&mut self, timeout: Duration) -> Result<Session<'static>, Error> {
        validate_timeout(timeout)?;
        let listener = self.listener.as_mut().ok_or(Error::Closed)?;
        let permit = SessionPermit::acquire(self.sessions.clone())?;
        self.sequence = self.sequence.checked_add(1).ok_or(Error::Closed)?;
        crate::failpoints::hit("FP-DAEMON-EXIT")
            .map_err(|f| Error::Transport(std::io::Error::other(f.reason())))?;
        let pipe = listener.accept(timeout).map_err(Error::Transport)?;
        let accepted = pipe.accepted_at();
        Ok(Session {
            pipe: Some(pipe),
            protocol: ipc_connection::Connection::new_shared(
                self.authority.clone(),
                format!("c-{}", self.sequence),
                accepted,
            )
            .with_daemon(self.identity.clone())
            .with_agents(self.agents.clone()),
            pending: Vec::new(),
            permit: Some(permit),
            offset: 0,
        })
    }
}
// Bounded local safeguard. VT-PRF-13 requires sixteen admitted clients.
// Windows keeps a seventeenth native I/O worker available for accept.
pub const MAX_SESSIONS: usize = 16;
struct Sessions {
    active: AtomicUsize,
    stopped: AtomicBool,
}
struct SessionPermit(Arc<Sessions>);
impl SessionPermit {
    fn acquire(state: Arc<Sessions>) -> Result<Self, Error> {
        state
            .active
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_SESSIONS).then_some(n + 1)
            })
            .map_err(|_| Error::Capacity)?;
        Ok(Self(state))
    }
}
impl Drop for SessionPermit {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::AcqRel);
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        // Never wait for a database callback or native cancellation in Drop.
        self.request_shutdown();
    }
}
fn validate_timeout(timeout: Duration) -> Result<(), Error> {
    if timeout.is_zero() || timeout > Duration::from_secs(60) {
        Err(Error::InvalidTimeout)
    } else {
        Ok(())
    }
}
pub struct Session<'a> {
    pipe: Option<LocalPipe>,
    protocol: ipc_connection::Connection<'a>,
    permit: Option<SessionPermit>,
    pending: Vec<u8>,
    offset: usize,
}
impl Session<'_> {
    pub fn close(&mut self) {
        self.protocol.close();
        self.pipe = None;
        self.permit = None;
        self.pending.clear();
        self.offset = 0;
    }
    fn fail(&mut self, error: Error) -> Error {
        self.close();
        error
    }
    /// Process at most one frame (possibly partial). I/O uses one requested
    /// write deadline, and reads cannot extend the original hello deadline.
    pub fn step(
        &mut self,
        service: &mut impl ipc_connection::MessageService,
        timeout: Duration,
    ) -> Result<Activity, Error> {
        let clock = service.clock();
        self.step_with_clock(service, timeout, || Some(clock))
    }
    /// Runtime clocks are sampled after transport reads, immediately before
    /// dispatch. A clock captured before a blocking read can approve an already
    /// expired request. None refuses dispatch and closes the connection.
    pub(crate) fn step_with_clock(
        &mut self,
        service: &mut impl ipc_connection::MessageService,
        timeout: Duration,
        clock: impl FnOnce() -> Option<i64>,
    ) -> Result<Activity, Error> {
        self.advance(service, timeout, false, clock)
    }
    /// Poll a retained read without disconnecting idle authenticated peers.
    /// The supplied timeout bounds response writes; reads yield every 100ms.
    pub(crate) fn poll_with_clock(
        &mut self,
        service: &mut impl ipc_connection::MessageService,
        timeout: Duration,
        clock: impl FnOnce() -> Option<i64>,
    ) -> Result<Activity, Error> {
        self.advance(service, timeout, true, clock)
    }
    fn advance(
        &mut self,
        service: &mut impl ipc_connection::MessageService,
        timeout: Duration,
        poll: bool,
        clock: impl FnOnce() -> Option<i64>,
    ) -> Result<Activity, Error> {
        validate_timeout(timeout)?;
        if self.pipe.is_none()
            || self
                .permit
                .as_ref()
                .is_none_or(|p| p.0.stopped.load(Ordering::Acquire))
        {
            self.close();
            return Err(Error::Closed);
        }
        let budget = self
            .protocol
            .read_budget(if poll {
                Duration::from_millis(100)
            } else {
                timeout
            })
            .map_err(|e| self.fail(Error::Protocol(e)))?;
        if self.offset == self.pending.len() {
            self.pending.clear();
            self.offset = 0;
            let result = if poll {
                self.pipe
                    .as_mut()
                    .expect("open")
                    .poll_read(64 * 1024, budget)
            } else {
                self.pipe
                    .as_mut()
                    .expect("open")
                    .read(64 * 1024, budget)
                    .map(Some)
            };
            let bytes = result.map_err(|e| self.fail(Error::Transport(e)))?;
            let Some(bytes) = bytes else {
                self.protocol
                    .check_deadline()
                    .map_err(|e| self.fail(Error::Protocol(e)))?;
                if self
                    .permit
                    .as_ref()
                    .is_none_or(|p| p.0.stopped.load(Ordering::Acquire))
                {
                    return Err(self.fail(Error::Closed));
                }
                if !self
                    .protocol
                    .has_event_subscriptions()
                    .map_err(|e| self.fail(Error::Protocol(e)))?
                {
                    return Ok(Activity::Idle);
                }
                service.set_clock(clock().ok_or_else(|| self.fail(Error::ClockUnavailable))?);
                if let Some(output) = self
                    .protocol
                    .events(service)
                    .map_err(|e| self.fail(Error::Protocol(e)))?
                {
                    self.write_output(&output, timeout)?;
                    return Ok(Activity::Progress);
                }
                return Ok(Activity::Idle);
            };
            self.pending = bytes;
            if self.pending.is_empty() {
                self.close();
                return Ok(Activity::Closed);
            }
        }
        if self
            .permit
            .as_ref()
            .is_none_or(|p| p.0.stopped.load(Ordering::Acquire))
        {
            return Err(self.fail(Error::Closed));
        }
        service.set_clock(clock().ok_or_else(|| self.fail(Error::ClockUnavailable))?);
        let step = self
            .protocol
            .feed(service, &self.pending[self.offset..])
            .map_err(|e| self.fail(Error::Protocol(e)))?;
        self.offset += step.consumed;
        if let Some(output) = step.output {
            self.write_output(&output, timeout)?;
        }
        if step.close {
            self.close();
            Ok(Activity::Closed)
        } else {
            Ok(Activity::Progress)
        }
    }
    fn write_output(&mut self, output: &[u8], timeout: Duration) -> Result<(), Error> {
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(Error::InvalidTimeout)?;
        let mut sent = 0;
        while sent < output.len() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let _ = self.protocol.acknowledge_write(false);
                return Err(self.fail(Error::Transport(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "pipe write timeout",
                ))));
            }
            let end = (sent + 64 * 1024).min(output.len());
            let result = self
                .pipe
                .as_mut()
                .expect("open")
                .write(&output[sent..end], remaining);
            match result {
                Ok(0) => {
                    let _ = self.protocol.acknowledge_write(false);
                    return Err(self.fail(Error::Transport(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "pipe write made no progress",
                    ))));
                }
                Ok(count) => sent += count,
                Err(error) => {
                    let _ = self.protocol.acknowledge_write(false);
                    return Err(self.fail(Error::Transport(error)));
                }
            }
        }
        // OS completion is not proof that the peer consumed the response.
        self.protocol
            .acknowledge_write(true)
            .map_err(|e| self.fail(Error::Protocol(e)))?;
        Ok(())
    }
}
impl Drop for Session<'_> {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::ipc_approval::Service;
    #[test]
    fn session_permits_enforce_capacity_release_and_reacquire() {
        assert_eq!(MAX_SESSIONS, 16, "VT-PRF-13 sixteen-client workload");
        fn assert_send<T: Send>() {}
        assert_send::<Session<'static>>();
        let state = Arc::new(Sessions {
            active: AtomicUsize::new(0),
            stopped: AtomicBool::new(false),
        });
        let mut permits: Vec<_> = (0..MAX_SESSIONS)
            .map(|_| SessionPermit::acquire(state.clone()).unwrap())
            .collect();
        assert_eq!(state.active.load(Ordering::Acquire), MAX_SESSIONS);
        assert!(matches!(
            SessionPermit::acquire(state.clone()),
            Err(Error::Capacity)
        ));
        assert_eq!(state.active.load(Ordering::Acquire), MAX_SESSIONS);
        drop(permits.pop());
        assert_eq!(state.active.load(Ordering::Acquire), MAX_SESSIONS - 1);
        let replacement = SessionPermit::acquire(state.clone()).unwrap();
        assert_eq!(state.active.load(Ordering::Acquire), MAX_SESSIONS);
        drop(replacement);
        drop(permits);
        assert_eq!(state.active.load(Ordering::Acquire), 0);
        drop(SessionPermit::acquire(state.clone()).unwrap());
        assert_eq!(state.active.load(Ordering::Acquire), 0);
    }
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture {
        root: PathBuf,
        project: PathBuf,
        home: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "plugness-daemon-start-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let project = root.join("project");
            fs::create_dir(&project).unwrap();
            let home = root.join("home");
            Self {
                root,
                project,
                home,
            }
        }
        fn open(&self) -> Home {
            Home::open(&self.home, &self.project, &[]).unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    #[test]
    fn explicit_shutdown_is_terminal_and_idempotent() {
        let fixture = Fixture::new();
        let home = Home::create(&fixture.home, &fixture.project, &[]).unwrap();
        let mut server = Server::bind(home).unwrap();
        let connection = crate::operator_auth::Connection::new();
        let session = server.authority.test_authenticate(&connection);
        server.shutdown().unwrap();
        server.shutdown().unwrap();
        assert!(matches!(
            server.accept(Duration::from_secs(1)),
            Err(Error::Closed)
        ));
        assert_eq!(
            server
                .authority
                .with_operator(&connection, &session, || panic!(
                    "shutdown admitted operation"
                )),
            Err::<(), _>(crate::operator_auth::Error::Closed)
        );
        assert!(server.listener.is_none());
    }
    #[test]
    fn startup_failures_preserve_token_and_release_partial_resources() {
        let fixture = Fixture::new();
        let home = Home::create(&fixture.home, &fixture.project, &[]).unwrap();
        let endpoint = home.endpoint_name().unwrap();
        drop(Authority::publish(home).unwrap());
        let reader = fixture.open();
        let old = reader.read_token().unwrap();
        let occupied = LocalPipeListener::bind(&endpoint).unwrap();
        assert!(matches!(
            Server::bind(fixture.open()),
            Err(Error::Transport(_))
        ));
        assert!(old.with_value(|a| reader.read_token().unwrap().with_value(|b| a == b)));
        drop(occupied);
        // Pipe creation succeeds, but token replacement must fail while a
        // verified reader excludes deletion; startup must drop that new pipe.
        let lock = reader.open_token_file().unwrap();
        assert!(matches!(
            Server::bind(fixture.open()),
            Err(Error::Authority(_))
        ));
        drop(LocalPipeListener::bind(&endpoint).unwrap());
        drop(lock);
        assert!(old.with_value(|a| reader.read_token().unwrap().with_value(|b| a == b)));
        let server = Server::bind(fixture.open()).unwrap();
        assert_eq!(server.endpoint_name(), endpoint);
        let current = reader.read_token().unwrap();
        assert!(old.with_value(|a| current.with_value(|b| a != b)));
        assert!(matches!(Server::bind(fixture.open()), Err(Error::Home(_))));
        assert!(current.with_value(|a| reader.read_token().unwrap().with_value(|b| a == b)));
        drop(server);
        drop(LocalPipeListener::bind(&endpoint).unwrap());
    }
    #[test]
    fn accepted_timestamp_keeps_original_hello_deadline() {
        let authority = Authority::generate().unwrap();
        let mut protocol = ipc_connection::Connection::new_at(
            &authority,
            "delayed".into(),
            Instant::now() - Duration::from_secs(5),
        );
        assert_eq!(
            protocol.read_budget(Duration::from_secs(60)),
            Err(ipc_connection::Error::Closed)
        );
        assert!(protocol.is_closed());
        let mut protocol = ipc_connection::Connection::new_at(
            &authority,
            "partial".into(),
            Instant::now() - Duration::from_secs(4),
        );
        assert!(protocol.read_budget(Duration::from_secs(60)).unwrap() <= Duration::from_secs(1));
    }
    #[test]
    #[ignore = "requires unrestricted local named-pipe client access"]
    fn physical_serve_start_reports_bound_identity_without_restarting() {
        use serde_json::{Value, json};
        use std::io::{BufRead, BufReader, Write};
        let fixture = Fixture::new();
        let mut server =
            Server::bind(Home::create(&fixture.home, &fixture.project, &[]).unwrap()).unwrap();
        let endpoint = server.endpoint_name().to_owned();
        let home = fixture.open();
        let token = home.read_token().unwrap();
        let mut bytes = token.with_value(|secret| serde_json::to_vec(&json!({"jsonrpc":"2.0","id":0,"method":"ipc.hello","params":{"protocol":1,"role":"operator","token":secret,"client":{"name":"fixture","version":"1","language":"rust"}}})).unwrap());
        bytes.push(b'\n');
        for request in [
            json!({"jsonrpc":"2.0","id":1,"method":"serve.start"}),
            json!({"jsonrpc":"2.0","id":2,"method":"serve.start","params":{"pid":999}}),
            json!({"jsonrpc":"2.0","method":"serve.start"}),
            json!({"jsonrpc":"2.0","id":3,"method":"serve.start","params":{}}),
        ] {
            bytes.extend(serde_json::to_vec(&request).unwrap());
            bytes.push(b'\n');
        }
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        let client_endpoint = endpoint.clone();
        let client = std::thread::spawn(move || {
            let result = (|| -> std::io::Result<Vec<Value>> {
                let mut pipe = fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(client_endpoint)?;
                pipe.write_all(&bytes)?;
                let mut reader = BufReader::new(pipe);
                let mut replies = Vec::new();
                for _ in 0..4 {
                    let mut line = String::new();
                    if reader.read_line(&mut line)? == 0 {
                        return Err(std::io::ErrorKind::UnexpectedEof.into());
                    }
                    replies.push(
                        serde_json::from_str(&line)
                            .map_err(|_| std::io::Error::other("invalid fixture response"))?,
                    );
                }
                Ok(replies)
            })();
            let _ = sender.send(result);
        });
        let domain = "default".parse().unwrap();
        let mut store = crate::sqlite_store::Store::open(
            &fixture.project,
            &domain,
            crate::sqlite_store::Options::default(),
        )
        .unwrap();
        let mut session = server.accept(Duration::from_secs(2)).unwrap();
        for _ in 0..5 {
            session
                .step(
                    &mut Service {
                        store: &mut store,
                        domain: &domain,
                        clock: 25,
                        secrets: &[],
                    },
                    Duration::from_secs(2),
                )
                .unwrap();
        }
        let replies = receiver
            .recv_timeout(Duration::from_secs(3))
            .expect("client deadline")
            .expect("client exchange");
        client.join().unwrap();
        assert_eq!(replies[0]["result"]["role"], "operator");
        for (index, id) in [(1, 1), (3, 3)] {
            assert_eq!(replies[index]["id"], id);
            assert_eq!(replies[index]["result"]["status"], "ok");
            assert_eq!(
                replies[index]["result"]["data"],
                json!({"started":false,"reason":"already_running","pid":std::process::id(),"endpoint":endpoint})
            );
        }
        assert_eq!(replies[2]["error"]["code"], -32602);
        assert!(token.with_value(|a| home.read_token().unwrap().with_value(|b| a == b)));
        let count: i64 = store
            .connection
            .query_row("SELECT count(*) FROM trail", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
    #[test]
    #[ignore = "requires unrestricted local named-pipe client access"]
    fn physical_idle_poll_keeps_original_hello_deadline() {
        let fixture = Fixture::new();
        let mut server =
            Server::bind(Home::create(&fixture.home, &fixture.project, &[]).unwrap()).unwrap();
        let client = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(server.endpoint_name())
            .unwrap();
        let mut session = server.accept(Duration::from_secs(2)).unwrap();
        let domain = "default".parse().unwrap();
        let mut store = crate::sqlite_store::Store::open(
            &fixture.project,
            &domain,
            crate::sqlite_store::Options::default(),
        )
        .unwrap();
        let started = Instant::now();
        loop {
            let result = session.poll_with_clock(
                &mut Service {
                    store: &mut store,
                    domain: &domain,
                    clock: 0,
                    secrets: &[],
                },
                Duration::from_secs(60),
                || panic!("idle poll must not sample dispatch clock"),
            );
            match result {
                Ok(Activity::Idle) => assert!(started.elapsed() < Duration::from_secs(7)),
                Err(Error::Protocol(ipc_connection::Error::Closed)) => break,
                _ => panic!("silent peer must idle until hello expires"),
            }
        }
        assert!(started.elapsed() >= Duration::from_secs(4));
        assert!(session.pipe.is_none());
        drop(client);
    }
}
