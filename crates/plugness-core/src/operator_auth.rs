//! Operator authentication and protected Windows token publication. Physical
//! IPC endpoint ACLs and serving remain separate boundaries.
use std::sync::{
    Arc, Mutex, RwLock, Weak,
    atomic::{AtomicBool, Ordering},
};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    RandomUnavailable,
    Unauthorized,
    Closed,
    AlreadyInitialized,
    Poisoned,
    PublicationFailed,
}
// No Debug/Display/Serialize implementations on any secret-bearing type.
struct SecretToken(Zeroizing<[u8; 64]>);
impl SecretToken {
    fn generate() -> Result<Self, Error> {
        Self::generate_with(|bytes| getrandom::fill(bytes).map_err(|_| Error::RandomUnavailable))
    }
    fn generate_with(fill: impl FnOnce(&mut [u8]) -> Result<(), Error>) -> Result<Self, Error> {
        let mut raw = Zeroizing::new([0u8; 32]);
        fill(raw.as_mut())?;
        let mut encoded = Zeroizing::new([0u8; 64]);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for (index, byte) in raw.iter().enumerate() {
            encoded[index * 2] = HEX[usize::from(byte >> 4)];
            encoded[index * 2 + 1] = HEX[usize::from(byte & 15)];
        }
        Ok(Self(encoded))
    }
    fn matches(&self, presented: &str) -> bool {
        // Shape checks depend only on untrusted public input. Secret comparison
        // is always through subtle's fixed-length constant-time primitive.
        if presented.len() != 64
            || !presented
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return false;
        }
        bool::from(self.0.as_ref().ct_eq(presented.as_bytes()))
    }
}
struct Generation;
struct State {
    token: SecretToken,
    generation: Arc<Generation>,
}
pub struct Authority {
    state: RwLock<State>,
    stopping: AtomicBool,
    home: Option<crate::operator_home::ClaimedHome>,
}
enum ConnectionState {
    New,
    Operator(Weak<Generation>),
    Closed,
}
pub struct Connection {
    state: Arc<Mutex<ConnectionState>>,
}
impl Default for Connection {
    fn default() -> Self {
        Self::new()
    }
}
impl Connection {
    /// The IPC owner creates one instance per accepted transport; it must not
    /// reuse it across sockets/pipes. This does not certify OS peer permissions.
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(ConnectionState::New)),
        }
    }
    pub fn close(&self) -> Result<(), Error> {
        *self.state.lock().map_err(|_| Error::Poisoned)? = ConnectionState::Closed;
        Ok(())
    }
}
/// Opaque capability. Copies still depend on the live original connection and
/// the issuing authority's current generation; no actor string can create one.
#[derive(Clone)]
pub struct OperatorSession {
    connection: Weak<Mutex<ConnectionState>>,
    generation: Weak<Generation>,
}
/// A borrowed authorization context, rechecked under locks for each operation.
/// Construction itself is not proof of current authorization.
pub struct Operator<'a> {
    authority: &'a Authority,
    connection: &'a Connection,
    session: &'a OperatorSession,
}
impl Operator<'_> {
    pub(crate) fn run<T>(&self, operation: impl FnOnce() -> T) -> Result<T, Error> {
        self.authority
            .with_operator(self.connection, self.session, operation)
    }
}
impl Authority {
    /// Permanently stop new admission without waiting. Safe for owner Drop;
    /// already admitted synchronous guarded operations may still finish.
    pub(crate) fn request_shutdown(&self) {
        self.stopping.store(true, Ordering::Release);
    }
    /// Commit barrier: after success, all previously admitted guarded work has
    /// returned. Must not be called from an authorization callback (lock reentry)
    /// or from Drop, since a callback may take an unbounded time to finish.
    pub(crate) fn shutdown(&self) -> Result<(), Error> {
        self.request_shutdown();
        let guard = self.state.write().map_err(|_| Error::Poisoned)?;
        drop(guard);
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn test_with_token<T>(&self, f: impl FnOnce(&str) -> T) -> T {
        let token = {
            let state = self.state.read().unwrap();
            Zeroizing::new(
                state
                    .token
                    .0
                    .iter()
                    .map(|b| char::from(*b))
                    .collect::<String>(),
            )
        };
        f(&token)
    }
    pub fn operator<'a>(
        &'a self,
        connection: &'a Connection,
        session: &'a OperatorSession,
    ) -> Operator<'a> {
        Operator {
            authority: self,
            connection,
            session,
        }
    }
    pub(crate) fn local_authenticate(&self, connection: &Connection) -> OperatorSession {
        let encoded = Zeroizing::new(
            self.state
                .read()
                .unwrap()
                .token
                .0
                .iter()
                .map(|b| char::from(*b))
                .collect::<String>(),
        );
        self.authenticate(connection, &encoded).unwrap()
    }
    #[cfg(test)]
    pub(crate) fn test_authenticate(&self, connection: &Connection) -> OperatorSession {
        self.local_authenticate(connection)
    }
    /// Creates fresh OS randomness, with no fallback. No token is returned or
    /// exposed via logging/formatting. A secure publisher is still required
    /// before production clients can authenticate against this authority.
    pub fn generate() -> Result<Self, Error> {
        Ok(Self {
            state: RwLock::new(State {
                token: SecretToken::generate()?,
                generation: Arc::new(Generation),
            }),
            home: None,
            stopping: AtomicBool::new(false),
        })
    }
    /// Publish a fresh daemon token before returning an authority. The retained
    /// Home pins its protected location for this authority's lifetime.
    pub fn publish(home: crate::operator_home::Home) -> Result<Self, Error> {
        let home = home.claim().map_err(|_| Error::PublicationFailed)?;
        Self::publish_claimed(home)
    }
    pub(crate) fn publish_claimed(home: crate::operator_home::ClaimedHome) -> Result<Self, Error> {
        let token = SecretToken::generate()?;
        let generation = Arc::new(Generation);
        home.publish_token(&token.0)
            .map_err(|_| Error::PublicationFailed)?;
        Ok(Self {
            state: RwLock::new(State { token, generation }),
            home: Some(home),
            stopping: AtomicBool::new(false),
        })
    }
    /// Serializes rotation with operations already holding an authorization
    /// guard. Those operations finish first; all later uses of old sessions fail.
    pub fn rotate(&self) -> Result<(), Error> {
        if self.stopping.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        let token = SecretToken::generate()?;
        let generation = Arc::new(Generation);
        let mut state = self.state.write().map_err(|_| Error::Poisoned)?;
        if self.stopping.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        if let Some(home) = &self.home {
            // Failure leaves both old authority and its generation untouched.
            home.publish_token(&token.0)
                .map_err(|_| Error::PublicationFailed)?;
        }
        *state = State { token, generation };
        Ok(())
    }
    pub fn authenticate(
        &self,
        connection: &Connection,
        presented: &str,
    ) -> Result<OperatorSession, Error> {
        let authority = self.state.read().map_err(|_| Error::Poisoned)?;
        if self.stopping.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        let mut state = connection.state.lock().map_err(|_| Error::Poisoned)?;
        match &*state {
            ConnectionState::Closed => return Err(Error::Closed),
            ConnectionState::Operator(_) => {
                *state = ConnectionState::Closed;
                return Err(Error::AlreadyInitialized);
            }
            ConnectionState::New => (),
        }
        if !authority.token.matches(presented) {
            *state = ConnectionState::Closed;
            return Err(Error::Unauthorized);
        }
        let generation = Arc::downgrade(&authority.generation);
        *state = ConnectionState::Operator(generation.clone());
        Ok(OperatorSession {
            connection: Arc::downgrade(&connection.state),
            generation,
        })
    }
    /// Run the entire authorized mutation/commit inside this guard. Rotation and
    /// connection close cannot race the commit. The callback MUST NOT re-enter
    /// this Authority or Connection (including rotate/close/shutdown), which would lock
    /// recursively. Failure invokes no callback and writes no audit record.
    pub fn with_operator<T>(
        &self,
        connection: &Connection,
        session: &OperatorSession,
        operation: impl FnOnce() -> T,
    ) -> Result<T, Error> {
        let authority = self.state.read().map_err(|_| Error::Poisoned)?;
        if self.stopping.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        let bound = session.connection.upgrade().ok_or(Error::Closed)?;
        if !Arc::ptr_eq(&bound, &connection.state) {
            return Err(Error::Unauthorized);
        }
        let state = bound.lock().map_err(|_| Error::Poisoned)?;
        let ConnectionState::Operator(generation) = &*state else {
            return Err(Error::Unauthorized);
        };
        let current = generation.upgrade().ok_or(Error::Unauthorized)?;
        let issued = session.generation.upgrade().ok_or(Error::Unauthorized)?;
        if !Arc::ptr_eq(&current, &authority.generation)
            || !Arc::ptr_eq(&issued, &authority.generation)
        {
            return Err(Error::Unauthorized);
        }
        Ok(operation())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn token(authority: &Authority) -> Zeroizing<String> {
        Zeroizing::new(
            authority
                .state
                .read()
                .unwrap()
                .token
                .0
                .iter()
                .map(|b| char::from(*b))
                .collect(),
        )
    }
    #[test]
    fn os_random_tokens_are_well_formed_and_no_fallback_exists() {
        let first = Authority::generate().unwrap();
        let second = Authority::generate().unwrap();
        let a = token(&first);
        let b = token(&second);
        assert!(
            a.len() == 64
                && a.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert!(a.as_str() != b.as_str());
        assert!(matches!(
            SecretToken::generate_with(|_| Err(Error::RandomUnavailable)),
            Err(Error::RandomUnavailable)
        ));
    }
    #[test]
    fn exact_authority_connection_and_live_session_are_required() {
        let authority = Authority::generate().unwrap();
        let connection = Connection::new();
        let session = authority
            .authenticate(&connection, &token(&authority))
            .unwrap();
        assert_eq!(
            authority.with_operator(&connection, &session, || 42),
            Ok(42)
        );
        let other = Authority::generate().unwrap();
        assert_eq!(
            other.with_operator(&connection, &session, || panic!("unauthorized callback")),
            Err::<(), _>(Error::Unauthorized)
        );
        assert_eq!(
            authority.with_operator(&Connection::new(), &session, || panic!("wrong connection")),
            Err::<(), _>(Error::Unauthorized)
        );
        connection.close().unwrap();
        assert!(
            authority
                .with_operator(&connection, &session, || panic!("closed callback"))
                .is_err()
        );
        drop(connection);
        assert!(session.connection.upgrade().is_none());
    }
    #[test]
    fn failed_authentication_and_reinitialization_close_the_connection() {
        let authority = Authority::generate().unwrap();
        for invalid in ["", "abc", &"F".repeat(64), &"0".repeat(63), &"z".repeat(64)] {
            let connection = Connection::new();
            assert!(matches!(
                authority.authenticate(&connection, invalid),
                Err(Error::Unauthorized)
            ));
            assert!(matches!(
                authority.authenticate(&connection, &token(&authority)),
                Err(Error::Closed)
            ));
        }
        let connection = Connection::new();
        let session = authority
            .authenticate(&connection, &token(&authority))
            .unwrap();
        assert!(matches!(
            authority.authenticate(&connection, &token(&authority)),
            Err(Error::AlreadyInitialized)
        ));
        assert!(
            authority
                .with_operator(&connection, &session, || panic!("reinitialized"))
                .is_err()
        );
    }
    #[test]
    fn rotation_revokes_cloned_capabilities_and_old_tokens() {
        let authority = Authority::generate().unwrap();
        let old = token(&authority);
        let connection = Connection::new();
        let session = authority.authenticate(&connection, &old).unwrap();
        let copied = session.clone();
        authority.rotate().unwrap();
        for session in [&session, &copied] {
            assert!(
                authority
                    .with_operator(&connection, session, || panic!("old generation"))
                    .is_err()
            );
        }
        assert!(matches!(
            authority.authenticate(&Connection::new(), &old),
            Err(Error::Unauthorized)
        ));
        let fresh = Connection::new();
        let session = authority.authenticate(&fresh, &token(&authority)).unwrap();
        assert_eq!(authority.with_operator(&fresh, &session, || 7), Ok(7));
    }
    #[test]
    fn panicking_operation_poison_cannot_silently_reauthorize() {
        let authority = Authority::generate().unwrap();
        let connection = Connection::new();
        let session = authority.test_authenticate(&connection);
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = authority.with_operator(&connection, &session, || {
                panic!("fixture operation failure")
            });
        }));
        assert!(failed.is_err());
        assert_eq!(
            authority.with_operator(&connection, &session, || panic!("poisoned callback")),
            Err::<(), _>(Error::Poisoned)
        );
    }
    #[test]
    fn authorization_guard_serializes_rotation_with_commit() {
        use std::{sync::mpsc, time::Duration};
        let authority = Authority::generate().unwrap();
        let connection = Connection::new();
        let session = authority
            .authenticate(&connection, &token(&authority))
            .unwrap();
        std::thread::scope(|scope| {
            let (entered_tx, entered_rx) = mpsc::sync_channel(1);
            let (release_tx, release_rx) = mpsc::sync_channel(1);
            let (authority_ref, connection_ref, session_ref) = (&authority, &connection, &session);
            let worker = scope.spawn(move || {
                authority_ref.with_operator(connection_ref, session_ref, || {
                    entered_tx.send(()).unwrap();
                    release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                    "committed"
                })
            });
            entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let (done_tx, done_rx) = mpsc::sync_channel(1);
            let rotation = scope.spawn(move || {
                authority_ref.rotate().unwrap();
                done_tx.send(()).unwrap();
            });
            assert!(done_rx.recv_timeout(Duration::from_millis(30)).is_err());
            release_tx.send(()).unwrap();
            assert_eq!(worker.join().unwrap(), Ok("committed"));
            done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            rotation.join().unwrap();
        });
        assert!(
            authority
                .with_operator(&connection, &session, || panic!("revoked"))
                .is_err()
        );
    }
    #[test]
    fn shutdown_is_terminal_for_authentication_rotation_and_callbacks() {
        let authority = Authority::generate().unwrap();
        let credential = token(&authority);
        let connection = Connection::new();
        let session = authority.authenticate(&connection, &credential).unwrap();
        authority.request_shutdown();
        assert!(matches!(
            authority.authenticate(&Connection::new(), &credential),
            Err(Error::Closed)
        ));
        assert_eq!(authority.rotate(), Err(Error::Closed));
        assert_eq!(
            authority.with_operator(&connection, &session, || panic!("closed admission")),
            Err::<(), _>(Error::Closed)
        );
        authority.shutdown().unwrap();
        authority.shutdown().unwrap();
        assert_eq!(authority.rotate(), Err(Error::Closed));
        assert!(token(&authority).as_str() == credential.as_str());
    }
    #[test]
    fn shutdown_waits_for_admitted_commit_but_request_is_nonblocking() {
        use std::{sync::mpsc, time::Duration};
        let authority = Authority::generate().unwrap();
        let connection = Connection::new();
        let session = authority.test_authenticate(&connection);
        std::thread::scope(|scope| {
            let (entered_tx, entered_rx) = mpsc::sync_channel(1);
            let (release_tx, release_rx) = mpsc::sync_channel(1);
            let (a, c, s) = (&authority, &connection, &session);
            let operation = scope.spawn(move || {
                a.with_operator(c, s, || {
                    entered_tx.send(()).unwrap();
                    release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                    "committed"
                })
            });
            entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            // This must return while another thread still owns the read guard.
            authority.request_shutdown();
            assert_eq!(
                authority.with_operator(&Connection::new(), &session, || panic!("new admission")),
                Err::<(), _>(Error::Closed)
            );
            let (started_tx, started_rx) = mpsc::sync_channel(1);
            let (done_tx, done_rx) = mpsc::sync_channel(1);
            let shutdown = scope.spawn(move || {
                started_tx.send(()).unwrap();
                let result = a.shutdown();
                done_tx.send(result).unwrap();
            });
            started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(matches!(
                done_rx.recv_timeout(Duration::from_millis(30)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ));
            release_tx.send(()).unwrap();
            assert_eq!(operation.join().unwrap(), Ok("committed"));
            assert_eq!(
                done_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
                Ok(())
            );
            shutdown.join().unwrap();
        });
        assert_eq!(
            authority.with_operator(&connection, &session, || panic!("post-barrier admission")),
            Err::<(), _>(Error::Closed)
        );
    }
}
