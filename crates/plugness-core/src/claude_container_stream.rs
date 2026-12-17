//! The outside end of the container's only connection. Each frame is a kind, a
//! stream number and data; the container chooses one of three targets, and this
//! process alone knows what they are.
use crate::claude_api_relay::Upstream;
use plugness_platform::ContainedChild;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::File,
    io::{Read, Write},
    net::{Shutdown, SocketAddr, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const OPEN: u8 = 1;
const DATA: u8 = 2;
const END: u8 = 3;
const RESET: u8 = 4;
const READY: u8 = 5;
/// A busy session uses a few connections at a time.
const STREAMS: usize = 64;
const FRAME: usize = 1024 * 1024;

/// Where the streams of one container go. A missing route is refused.
#[derive(Default)]
pub(crate) struct Routes {
    pub api: Option<Api>,
    pub web: Option<SocketAddr>,
    pub mcp: Option<Service>,
}
pub(crate) enum Api {
    /// The scripted qualification endpoint.
    Local(SocketAddr),
    Upstream(Upstream),
}
/// A program of this machine whose standard streams the container receives.
pub(crate) struct Service {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub cwd: PathBuf,
    pub environment: Vec<(OsString, OsString)>,
}

pub(crate) type Writer = Arc<Mutex<File>>;
pub(crate) enum Message {
    Data(Vec<u8>),
    End,
}
/// The outside half of one loopback connection in the container.
pub(crate) struct Stream {
    outlet: Outlet,
    inbound: mpsc::Receiver<Message>,
}
#[derive(Clone)]
pub(crate) struct Outlet {
    id: u32,
    writer: Writer,
}
impl Outlet {
    fn send(&self, kind: u8, data: &[u8]) -> bool {
        let mut head = [0u8; 9];
        head[0] = kind;
        head[1..5].copy_from_slice(&self.id.to_be_bytes());
        head[5..].copy_from_slice(&(data.len() as u32).to_be_bytes());
        self.writer.lock().is_ok_and(|mut writer| {
            writer
                .write_all(&head)
                .and_then(|_| writer.write_all(data))
                .and_then(|_| writer.flush())
                .is_ok()
        })
    }
    pub(crate) fn write(&self, data: &[u8]) -> bool {
        data.chunks(65536).all(|part| self.send(DATA, part))
    }
    pub(crate) fn end(&self) {
        self.send(END, &[]);
    }
    pub(crate) fn reset(&self) {
        self.send(RESET, &[]);
    }
    /// Copies until the source ends, then ends the container's side.
    pub(crate) fn copy(&self, mut source: impl Read) {
        let mut buffer = [0u8; 16384];
        while let Ok(n) = source.read(&mut buffer) {
            if n == 0 || !self.write(&buffer[..n]) {
                break;
            }
        }
        self.end();
    }
}
impl Stream {
    pub(crate) fn outlet(&self) -> Outlet {
        self.outlet.clone()
    }
    /// Disconnected: the container closed the connection, or it has ended.
    pub(crate) fn receive(&self, timeout: Duration) -> Result<Message, mpsc::RecvTimeoutError> {
        self.inbound.recv_timeout(timeout)
    }
    #[cfg(test)]
    pub(crate) fn for_test(writer: File) -> (Self, mpsc::Sender<Message>) {
        let (sender, inbound) = mpsc::channel();
        let writer = Arc::new(Mutex::new(writer));
        let outlet = Outlet { id: 1, writer };
        (Self { outlet, inbound }, sender)
    }
}
fn tcp(stream: Stream, address: SocketAddr) {
    let outlet = stream.outlet();
    let opened = TcpStream::connect_timeout(&address, Duration::from_secs(5))
        .and_then(|socket| Ok((socket.try_clone()?, socket)));
    let Ok((reading, mut socket)) = opened else {
        return outlet.reset();
    };
    let reader = std::thread::spawn(move || outlet.copy(reading));
    loop {
        match stream.inbound.recv() {
            Ok(Message::Data(data)) if socket.write_all(&data).is_ok() => {}
            Ok(Message::End) => {
                let _ = socket.shutdown(Shutdown::Write);
            }
            _ => break,
        }
    }
    let _ = socket.shutdown(Shutdown::Both);
    let _ = reader.join();
}
fn service(stream: Stream, service: &Service) {
    let outlet = stream.outlet();
    let spawned = ContainedChild::spawn_with_args(
        &service.program,
        &service.arguments,
        &service.cwd,
        &service.environment,
    );
    let Ok(mut child) = spawned else {
        return outlet.reset();
    };
    let (Some(mut input), Some(output), Some(mut errors)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return outlet.reset();
    };
    std::thread::spawn(move || std::io::copy(&mut errors, &mut std::io::sink()));
    let reader = std::thread::spawn(move || outlet.copy(output));
    while let Ok(Message::Data(data)) = stream.inbound.recv() {
        if input.write_all(&data).and_then(|_| input.flush()).is_err() {
            break;
        }
    }
    // The end of its input asks the service to finish by itself first.
    drop(input);
    let deadline = Instant::now() + Duration::from_secs(2);
    while child.try_wait().is_ok_and(|status| status.is_none()) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = reader.join();
}
fn route(target: &[u8], stream: Stream, routes: &Routes) {
    match (target, &routes.api, &routes.web, &routes.mcp) {
        (b"api", Some(Api::Local(address)), _, _) | (b"web", _, Some(address), _) => {
            tcp(stream, *address)
        }
        (b"api", Some(Api::Upstream(upstream)), _, _) => upstream.serve(&stream),
        (b"mcp", _, _, Some(command)) => service(stream, command),
        _ => stream.outlet().reset(),
    }
}
fn read_frame(source: &mut impl Read) -> Option<(u8, u32, Vec<u8>)> {
    let mut head = [0u8; 9];
    source.read_exact(&mut head).ok()?;
    let word = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let size = word(5) as usize;
    if size > FRAME {
        return None;
    }
    let mut data = vec![0; size];
    source.read_exact(&mut data).ok()?;
    Some((head[0], word(1), data))
}
/// Runs until the container's output ends. Dropping the senders then ends
/// every worker.
pub(crate) fn dispatch(
    mut output: impl Read,
    writer: Writer,
    routes: Routes,
    ready: mpsc::Sender<Value>,
) {
    let routes = Arc::new(routes);
    let mut streams: BTreeMap<u32, mpsc::Sender<Message>> = BTreeMap::new();
    while let Some((kind, id, data)) = read_frame(&mut output) {
        match kind {
            READY => {
                let _ = ready.send(serde_json::from_slice(&data).unwrap_or(Value::Null));
            }
            OPEN => {
                let outlet = Outlet {
                    id,
                    writer: writer.clone(),
                };
                if streams.len() >= STREAMS || streams.contains_key(&id) {
                    outlet.reset();
                    continue;
                }
                let (sender, inbound) = mpsc::channel();
                streams.insert(id, sender);
                let routes = routes.clone();
                std::thread::spawn(move || route(&data, Stream { outlet, inbound }, &routes));
            }
            DATA | END => {
                if let Some(sender) = streams.get(&id) {
                    let _ = sender.send(if kind == DATA {
                        Message::Data(data)
                    } else {
                        Message::End
                    });
                }
            }
            RESET => {
                streams.remove(&id);
            }
            _ => break,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn frame(kind: u8, id: u32, data: &[u8]) -> Vec<u8> {
        let mut all = vec![kind];
        all.extend(id.to_be_bytes());
        all.extend((data.len() as u32).to_be_bytes());
        all.extend(data);
        all
    }
    #[test]
    fn a_stream_reaches_only_a_configured_target() {
        let path = std::env::temp_dir().join(format!("plugness-frames-{}", std::process::id()));
        let writer = Arc::new(Mutex::new(File::create(&path).unwrap()));
        let input = [
            frame(READY, 0, b"{\"a\":1}"),
            frame(OPEN, 1, b"api"),
            frame(OPEN, 2, b"127.0.0.1:80"),
            frame(OPEN, 2, b"mcp"),
        ]
        .concat();
        let (sender, ready) = mpsc::channel();
        dispatch(input.as_slice(), writer.clone(), Routes::default(), sender);
        assert_eq!(ready.recv().unwrap()["a"], 1);
        let begin = Instant::now();
        while Arc::strong_count(&writer) > 1 && begin.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let written = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(written.len(), 27);
        assert!(written.chunks(9).all(|part| part[0] == RESET));
    }
    #[test]
    fn an_oversized_or_cut_frame_ends_the_connection() {
        let mut large = vec![DATA, 0, 0, 0, 1];
        large.extend((FRAME as u32 + 1).to_be_bytes());
        assert!(read_frame(&mut large.as_slice()).is_none());
        let whole = frame(DATA, 7, b"abc");
        assert_eq!(read_frame(&mut whole.as_slice()), Some((DATA, 7, b"abc".to_vec())));
        assert!(read_frame(&mut &whole[..10]).is_none());
    }
}
