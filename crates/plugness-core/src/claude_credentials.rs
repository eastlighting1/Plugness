//! Environment-backed secrets for the Core MCP server that Claude starts.
//! Claude's environment is an allowlist, so its children never see a secret.
//! The `plugness` process that owns the session answers instead: only for names
//! its Blueprint maps, and only to a caller that holds the session token.
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};
use zeroize::Zeroizing;

const FILE: &str = "credentials.json";
const MAX_VALUE: u64 = 65536;
const IO_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) struct Relay {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl Relay {
    pub(crate) fn start(
        root: &Path,
        domain: &plugness_types::DomainId,
        session: &str,
        names: &[String],
        document: serde_json::Value,
    ) -> Result<Self, &'static str> {
        let registry = crate::agent_auth::Registry::for_project(root, domain);
        let caller = session.to_owned();
        let source = root.to_owned();
        Self::serve(
            root,
            session,
            names,
            move |token| registry.authenticate_inventory(&caller, token).is_ok(),
            move |name| crate::credential_broker::read_one(&source, &document, name),
        )
    }
    fn serve(
        root: &Path,
        session: &str,
        names: &[String],
        authorize: impl Fn(&str) -> bool + Send + 'static,
        value: impl Fn(&str) -> Result<Zeroizing<String>, &'static str> + Send + 'static,
    ) -> Result<Self, &'static str> {
        const FAILED: &str = "claude_credential_relay";
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| FAILED)?;
        listener.set_nonblocking(true).map_err(|_| FAILED)?;
        let address = listener.local_addr().map_err(|_| FAILED)?;
        let directory =
            crate::private_state::directory(root, &format!(".plugness/state/sessions/{session}"))
                .map_err(|_| FAILED)?;
        let path = directory.join(FILE);
        let body = serde_json::json!({"schema":1,"address":address.to_string()}).to_string();
        crate::private_state::write(&path, body.as_bytes(), path.exists()).map_err(|_| FAILED)?;
        let stop = Arc::new(AtomicBool::new(false));
        let names = names.to_vec();
        let stopped = stop.clone();
        let worker = std::thread::spawn(move || {
            while !stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    // One caller at a time; a silent one costs at most the timeout.
                    Ok((stream, _)) => {
                        let _ = answer(stream, &authorize, &names, &value);
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        });
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn answer(
    mut stream: TcpStream,
    authorize: &impl Fn(&str) -> bool,
    names: &[String],
    value: &impl Fn(&str) -> Result<Zeroizing<String>, &'static str>,
) -> Option<()> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(IO_TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(IO_TIMEOUT)).ok()?;
    let mut line = Zeroizing::new(String::new());
    BufReader::new((&stream).take(256)).read_line(&mut line).ok()?;
    let (token, name) = line.strip_suffix('\n')?.split_once(' ')?;
    if !authorize(token) || !names.iter().any(|known| known == name) {
        return None;
    }
    let value = value(name).ok()?;
    stream.write_all(value.as_bytes()).ok()
}

/// How the MCP server reaches its session's relay. Set once, before any call.
static CLIENT: OnceLock<Client> = OnceLock::new();
struct Client {
    path: PathBuf,
    token: Zeroizing<String>,
}
pub(crate) fn connect(root: &Path, session: &str, token: &str) {
    let path = root.join(format!(".plugness/state/sessions/{session}/{FILE}"));
    let _ = CLIENT.set(Client {
        path,
        token: Zeroizing::new(token.into()),
    });
}
/// None outside a Claude session that has a relay.
pub(crate) fn fetch(name: &str) -> Option<Result<Zeroizing<String>, &'static str>> {
    let client = CLIENT.get()?;
    if !client.path.is_file() {
        return None;
    }
    Some(request(&client.path, &client.token, name).ok_or("secret_unavailable"))
}
fn request(path: &Path, token: &str, name: &str) -> Option<Zeroizing<String>> {
    let directory =
        plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(path.parent()?))
            .ok()?;
    let mut body = String::new();
    let file = directory.open_file(FILE).ok()?;
    file.take(1024).read_to_string(&mut body).ok()?;
    let value: serde_json::Value = serde_json::from_str(&body).ok()?;
    let address: SocketAddr = value["address"].as_str()?.parse().ok()?;
    if !address.ip().is_loopback() {
        return None;
    }
    let mut stream = TcpStream::connect_timeout(&address, IO_TIMEOUT).ok()?;
    // A secret adapter has its own call timeout; the relay waits for it.
    stream.set_read_timeout(Some(Duration::from_secs(12))).ok()?;
    stream.set_write_timeout(Some(IO_TIMEOUT)).ok()?;
    let line = Zeroizing::new(format!("{token} {name}\n"));
    stream.write_all(line.as_bytes()).ok()?;
    let mut secret = Zeroizing::new(String::new());
    stream.take(MAX_VALUE + 1).read_to_string(&mut secret).ok()?;
    (!secret.is_empty() && secret.len() as u64 <= MAX_VALUE).then_some(secret)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_session_token_and_mapped_names_are_served() {
        let root = std::env::temp_dir().join(format!("plugness-relay-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let token = "a".repeat(64);
        let expected = token.clone();
        // PATH stands in for a secret: tests may not change the environment.
        let relay = Relay::serve(&root, "s-1", &["path".into()], move |t| t == expected, crate::credential_broker::environment_value).unwrap();
        let file = root.join(".plugness/state/sessions/s-1").join(FILE);
        assert_eq!(
            request(&file, &token, "path").unwrap().as_str(),
            std::env::var("PATH").unwrap()
        );
        assert!(request(&file, &token, "temp").is_none());
        assert!(request(&file, &"0".repeat(64), "path").is_none());
        drop(relay);
        assert!(request(&file, &token, "path").is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
