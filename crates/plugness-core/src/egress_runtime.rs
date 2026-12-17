//! Session-owned HTTP proxy. Authorization and audit precede every upstream connection.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
mod process;
pub use process::worker_main;

#[derive(Clone, Debug)]
pub struct Policy {
    pub web: bool,
    pub allow: Vec<String>,
    pub allow_ip: Vec<AllowedIp>,
    pub ports: Vec<u16>,
    pub max_bytes: u64,
    pub revision: u64,
}
#[derive(Clone, Debug)]
pub struct AllowedIp {
    address: IpAddr,
    prefix: u32,
}
impl std::str::FromStr for AllowedIp {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (a, p) = s.split_once('/').map_or((s, None), |(a, p)| (a, Some(p)));
        let address: IpAddr = a.parse().map_err(|_| "bad_address")?;
        let max = if address.is_ipv4() { 32 } else { 128 };
        let prefix = p
            .map(str::parse)
            .transpose()
            .map_err(|_| "bad_address")?
            .unwrap_or(max);
        if prefix > max {
            return Err("bad_address");
        }
        Ok(Self { address, prefix })
    }
}
impl AllowedIp {
    fn contains(&self, ip: IpAddr) -> bool {
        match (self.address, ip) {
            (IpAddr::V4(a), IpAddr::V4(b)) => {
                self.prefix == 0
                    || u32::from(a) >> (32 - self.prefix) == u32::from(b) >> (32 - self.prefix)
            }
            (IpAddr::V6(a), IpAddr::V6(b)) => {
                self.prefix == 0
                    || u128::from(a) >> (128 - self.prefix) == u128::from(b) >> (128 - self.prefix)
            }
            _ => false,
        }
    }
}
fn allowed_ip(policy: &Policy, ip: IpAddr) -> bool {
    policy.allow_ip.iter().any(|rule| rule.contains(ip))
}
impl Policy {
    pub fn from_spec(web: bool, spec: &Value, revision: u64) -> Result<Self, &'static str> {
        let allow = spec["allow"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let allow_ip = spec["allow_ip"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::parse)
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()
            .map_err(|_| "bad_target")?
            .unwrap_or_default();
        let ports = spec["ports"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_u64)
                    .filter_map(|n| u16::try_from(n).ok())
                    .collect()
            })
            .unwrap_or_else(|| vec![80, 443]);
        Ok(Self {
            web,
            allow,
            allow_ip,
            ports,
            max_bytes: spec["max_response_bytes"].as_u64().unwrap_or(10_485_760),
            revision,
        })
    }
}
pub trait Context: Send + Sync + 'static {
    /// Return one authenticated Live snapshot; a failed read closes the request.
    fn live(&self) -> Result<Policy, &'static str>;
    /// Persist to the session's hash-chained Trail. Never record proxy credentials.
    fn audit(&self, record: Value) -> Result<(), &'static str>;
}
pub struct Proxy {
    broker_start:Policy,
    broker_context:Arc<dyn Context>,
    broker_scope:Option<(std::path::PathBuf,String,String,String)>,
    address: SocketAddr,
    token: String,
    stop: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    process: Option<Arc<std::sync::Mutex<plugness_platform::ContainedChild>>>,
}
impl Proxy {
    pub fn start(start: Policy, context: Arc<dyn Context>) -> Result<Self, &'static str> {
        let broker_start=start.clone();let broker_context=context.clone();
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "setup_failed")?;
        listener.set_nonblocking(true).map_err(|_| "setup_failed")?;
        let address = listener.local_addr().map_err(|_| "setup_failed")?;
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes).map_err(|_| "setup_failed")?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let stop = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let (s, a, t) = (stop.clone(), alive.clone(), token.clone());
        let worker = thread::spawn(move || {
            // Serial dispatch bounds the number of sockets and work in one session.
            // A worker panic must publish the same fail-closed liveness state
            // as an unexpected listener failure; it is never an implicit restart.
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            while !s.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = serve(stream, &start, context.as_ref(), &t, &s);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    Err(_) => break,
                }
            }
            }));
            drop(listener);
            a.store(false, Ordering::Release);
            if !s.load(Ordering::Acquire) {
                let _ = context.audit(json!({"type":"egress_down","reason":if outcome.is_err(){"worker_panicked"}else{"listener_failed"}}));
            }
        });
        Ok(Self {
            broker_start,broker_context,broker_scope:None,
            address,
            token,
            stop,
            alive,
            worker: Some(worker),
            process: None,
        })
    }
    pub fn address(&self) -> SocketAddr {
        self.address
    }
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }
    /// Observational identifier; not authority to terminate an unrelated PID.
    pub fn process_id(&self) -> Option<u32> {
        self.process.as_ref().and_then(|p|p.lock().ok().map(|p|p.id()))
    }
    /// Proxy credentials belong in the private host launch environment, never CLI output.
    pub fn environment(&self) -> Vec<(String, String)> {
        let url = format!("http://plugness:{}@{}", self.token, self.address);
        ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"]
            .into_iter()
            .map(|k| (k.to_owned(), url.clone()))
            .chain([
                ("NO_PROXY".into(), String::new()),
                ("no_proxy".into(), String::new()),
            ])
            .collect()
    }
}
impl Drop for Proxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(child)=self.process.take() {
            if let Ok(mut child)=child.lock() {let _=child.kill();}
        }
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
pub fn blocked(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let o = ip.octets();
            o[0] == 0
                || o[0] == 10
                || o[0] == 127
                || (o[0] == 100 && (64..=127).contains(&o[1]))
                || (o[0] == 169 && o[1] == 254)
                || (o[0] == 172 && (16..=31).contains(&o[1]))
                || (o[0] == 192 && o[1] == 168)
                || ip.is_multicast()
                || ip.is_broadcast()
        }
        IpAddr::V6(ip) => ip
            .to_ipv4_mapped()
            .map(|v| blocked(IpAddr::V4(v)))
            .unwrap_or_else(|| {
                ip.is_unspecified()
                    || ip.is_loopback()
                    || ip.segments()[0] & 0xfe00 == 0xfc00
                    || ip.segments()[0] & 0xffc0 == 0xfe80
                    || ip.is_multicast()
            }),
    }
}
fn matches(host: &str, list: &[String]) -> bool {
    list.iter().any(|p| {
        p.eq_ignore_ascii_case(host)
            || p.strip_prefix("*.").is_some_and(|s| {
                host.len() > s.len() + 1
                    && host
                        .to_ascii_lowercase()
                        .ends_with(&format!(".{}", s.to_ascii_lowercase()))
            })
    })
}
#[derive(Debug)]
struct Target {
    host: String,
    port: u16,
    path: String,
    tunnel: bool,
}
fn target(method: &str, raw: &str) -> Result<Target, &'static str> {
    let tunnel = method == "CONNECT";
    let rest = if tunnel {
        raw
    } else {
        raw.strip_prefix("http://").ok_or("bad_target")?
    };
    let (authority, path) = rest
        .split_once('/')
        .map(|(a, p)| (a, format!("/{p}")))
        .unwrap_or((rest, "/".into()));
    if authority.contains(['@', '\\', '?', '#'])
        || authority.bytes().any(|b| b <= 32 || b == 127)
        || raw.contains(['\r', '\n'])
    {
        return Err("bad_target");
    }
    let (host, port) = if authority.starts_with('[') {
        let (h, p) = authority.split_once(']').ok_or("bad_target")?;
        (
            h[1..].to_owned(),
            if p.is_empty() {
                80
            } else {
                p.strip_prefix(':')
                    .ok_or("bad_target")?
                    .parse()
                    .map_err(|_| "bad_target")?
            },
        )
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (h.to_ascii_lowercase(), p.parse().map_err(|_| "bad_target")?)
    } else if tunnel {
        return Err("bad_target");
    } else {
        (authority.to_ascii_lowercase(), 80)
    };
    if host.is_empty() || port == 0 || host.ends_with('.') || host.starts_with('.') {
        return Err("bad_target");
    }
    // Reject noncanonical numeric IPv4 spellings before the platform resolver sees them.
    if host.parse::<IpAddr>().is_err()
        && (host.starts_with("0x") || host.chars().all(|c| c.is_ascii_digit() || c == '.'))
    {
        return Err("blocked_address");
    }
    let host = if host.parse::<IpAddr>().is_ok() {
        host
    } else {
        match url::Host::parse(&host).map_err(|_| "bad_target")? {
            url::Host::Domain(s) => s,
            _ => return Err("blocked_address"),
        }
    };
    Ok(Target {
        host,
        port,
        path,
        tunnel,
    })
}
fn response(stream: &mut TcpStream, status: u16, reason: &str) {
    let body =
        json!({"error":"plugness_egress_denied","plg":"PLG-9008","reason":reason}).to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 {status} Denied\r\nContent-Type: application/json\r\nX-Plugness-Reason: {reason}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
}
fn header(stream: &mut TcpStream) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::new();
    let mut b = [0];
    let deadline = Instant::now() + Duration::from_secs(2);
    while out.len() < 32768 {
        if Instant::now() >= deadline {
            return Err("bad_target");
        }
        stream.read_exact(&mut b).map_err(|_| "bad_target")?;
        out.push(b[0]);
        if out.ends_with(b"\r\n\r\n") {
            return Ok(out);
        }
    }
    Err("bad_target")
}
fn serve(
    mut client: TcpStream,
    start: &Policy,
    ctx: &dyn Context,
    token: &str,
    stop: &AtomicBool,
) -> Result<(), &'static str> {
    let began = Instant::now();
    // Windows can inherit nonblocking mode from the listening socket.
    // Accepted streams need timed blocking reads for fragmented headers.
    client.set_nonblocking(false).map_err(|_| "bad_target")?;
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "bad_target")?;
    client
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "bad_target")?;
    let bytes = match header(&mut client) {
        Ok(v) => v,
        Err(r) => {
            response(&mut client, 400, r);
            let _ = ctx.audit(json!({"type":"egress","decision":"deny","reason":r}));
            return Ok(());
        }
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| "bad_target")?;
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or("");
    let parts = first.split(' ').collect::<Vec<_>>();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned()))
        .collect::<Vec<_>>();
    let expected = format!("Basic {}", base64(format!("plugness:{token}").as_bytes()));
    let auth = headers
        .iter()
        .filter(|(k, _)| k == "proxy-authorization")
        .collect::<Vec<_>>();
    if auth.len() != 1
        || !bool::from(subtle::ConstantTimeEq::ct_eq(
            auth[0].1.as_bytes(),
            expected.as_bytes(),
        ))
    {
        let _ =
            ctx.audit(json!({"type":"egress","decision":"deny","reason":"proxy_auth_required"}));
        response(&mut client, 407, "proxy_auth_required");
        return Ok(());
    }
    let target = if parts.len() == 3 && parts[2] == "HTTP/1.1" {
        target(parts[0], parts[1])
    } else {
        Err("bad_target")
    };
    let t = match target {
        Ok(t) => t,
        Err(r) => {
            let _ = ctx.audit(json!({"type":"egress","decision":"deny","reason":r}));
            response(&mut client, 400, r);
            return Ok(());
        }
    };
    let live = ctx.live();
    let mut reason = live.as_ref().err().map(|_| "live_unreadable");
    let mut limit = start.max_bytes;
    let mut revision = 0;
    if let Ok(live) = &live {
        revision = live.revision;
        limit = limit.min(live.max_bytes);
        if !start.web || !live.web {
            reason = Some("web_off")
        } else if !start.ports.contains(&t.port) || !live.ports.contains(&t.port) {
            reason = Some("not_in_allow_list")
        } else if let Ok(ip) = t.host.parse::<IpAddr>() {
            if !allowed_ip(start, ip) || !allowed_ip(live, ip) {
                reason = Some("blocked_address")
            }
        } else if !matches(&t.host, &start.allow) || !matches(&t.host, &live.allow) {
            reason = Some("not_in_allow_list")
        }
    }
    let mut address = None;
    let mut others = Vec::new();
    if reason.is_none() {
        match (t.host.as_str(), t.port).to_socket_addrs() {
            Ok(all) => {
                let all = all.collect::<Vec<_>>();
                if all.is_empty() {
                    reason = Some("dns_failed")
                } else if all.iter().any(|a| {
                    blocked(a.ip())
                        && (!allowed_ip(start, a.ip())
                            || live.as_ref().is_ok_and(|p| !allowed_ip(p, a.ip())))
                }) {
                    reason = Some("blocked_address")
                } else {
                    address = all.first().copied();
                    others = all;
                }
            }
            Err(_) => reason = Some("dns_failed"),
        }
    }
    let lengths = headers
        .iter()
        .filter(|(k, _)| k == "content-length")
        .map(|(_, v)| v.parse::<u64>())
        .collect::<Vec<_>>();
    let length = lengths
        .first()
        .and_then(|x| x.as_ref().ok())
        .copied()
        .unwrap_or(0);
    if lengths.len() > 1
        || lengths.iter().any(Result::is_err)
        || headers.iter().any(|(k, _)| k == "transfer-encoding")
    {
        reason = Some("bad_target")
    }
    if length > limit {
        reason = Some("size_limit")
    }
    let mut record = json!({"type":"egress","phase":"decision","method":parts[0],"scheme":if t.tunnel{"tunnel"}else{"http"},"host":t.host,"port":t.port,"path_digest":format!("{:x}",Sha256::digest(t.path.as_bytes())),"resolved_ip":address.map(|a|a.ip().to_string()),"decision":if reason.is_some(){"deny"}else{"allow"},"reason":reason.unwrap_or("allow"),"live_revision":revision});
    if ctx.audit(record.clone()).is_err() {
        reason = Some("trail_write_failed")
    }
    if let Some(r) = reason {
        response(
            &mut client,
            if r == "size_limit" {
                413
            } else if r == "dns_failed" {
                502
            } else {
                403
            },
            r,
        );
        return Ok(());
    }
    // A name can have several addresses, all of them checked above. The first
    // one may not answer, as with IPv6 on a machine that only has IPv4.
    let wait = if others.len() > 1 { 3 } else { 10 };
    let connected = others.iter().find_map(|candidate| {
        TcpStream::connect_timeout(candidate, Duration::from_secs(wait)).ok()
    });
    let Some(mut upstream) = connected else {
        response(&mut client, 502, "upstream_unreachable");
        return Ok(());
    };
    if let Ok(peer) = upstream.peer_addr() {
        record["resolved_ip"] = json!(peer.ip().to_string());
    }
    upstream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .map_err(|_| "upstream_unreachable")?;
    upstream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "upstream_unreachable")?;
    let (out, inc, result) = if t.tunnel {
        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .map_err(|_| "client_closed")?;
        client
            .set_read_timeout(Some(Duration::from_millis(100)))
            .map_err(|_| "client_closed")?;
        relay(&mut client, &mut upstream, limit, stop)
    } else {
        write!(
            upstream,
            "{} {} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\n",
            parts[0], t.path, t.host, t.port
        )
        .map_err(|_| "upstream_unreachable")?;
        for (k, v) in &headers {
            if ![
                "host",
                "connection",
                "proxy-authorization",
                "proxy-connection",
                "keep-alive",
                "upgrade",
                "te",
                "trailer",
            ]
            .contains(&k.as_str())
            {
                write!(upstream, "{k}: {v}\r\n").map_err(|_| "upstream_unreachable")?
            }
        }
        upstream
            .write_all(b"\r\n")
            .map_err(|_| "upstream_unreachable")?;
        let mut copied = 0u64;
        let mut buffer = [0u8; 8192];
        while copied < length {
            if stop.load(Ordering::Acquire) || began.elapsed() > Duration::from_secs(10) {
                return Err("upstream_timeout");
            }
            let size = buffer.len().min((length - copied) as usize);
            let n = client.read(&mut buffer[..size]).map_err(|_| "bad_target")?;
            if n == 0 {
                break;
            }
            upstream
                .write_all(&buffer[..n])
                .map_err(|_| "upstream_unreachable")?;
            copied += n as u64;
        }
        if copied != length {
            return Err("bad_target");
        }
        // Buffer one bounded response to avoid releasing an over-limit payload.
        let mut data = Vec::new();
        let mut chunk = [0; 8192];
        let mut why = "complete";
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if Instant::now() > deadline {
                why = "upstream_timeout";
                break;
            }
            if stop.load(Ordering::Acquire) {
                why = "session_ended";
                break;
            }
            match upstream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if data.len() as u64 + n as u64 > limit + 32768 {
                        why = "size_limit";
                        break;
                    }
                    data.extend_from_slice(&chunk[..n]);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    if Instant::now() > deadline {
                        why = "upstream_timeout";
                        break;
                    }
                }
                Err(_) => {
                    why = "upstream_unreachable";
                    break;
                }
            }
        }
        if why == "complete" {
            let split = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|n| n + 4);
            if split.is_none_or(|n| n > 32768 || (data.len() - n) as u64 > limit) {
                why = "size_limit"
            }
        }
        if why == "complete" {
            let _ = client.write_all(&data);
        } else {
            response(
                &mut client,
                if why == "upstream_timeout" { 504 } else { 502 },
                why,
            )
        }
        (copied, data.len() as u64, why)
    };
    record["phase"] = json!("complete");
    record["reason"] = json!(result);
    record["bytes_out"] = json!(out);
    record["bytes_in"] = json!(inc);
    record["duration_ms"] = json!(began.elapsed().as_millis());
    ctx.audit(record)
}
fn relay(
    a: &mut TcpStream,
    b: &mut TcpStream,
    limit: u64,
    stop: &AtomicBool,
) -> (u64, u64, &'static str) {
    let (mut out, mut inc) = (0, 0);
    let mut buf = [0; 8192];
    let mut last = Instant::now();
    loop {
        if stop.load(Ordering::Acquire) {
            return (out, inc, "session_ended");
        }
        if last.elapsed() > Duration::from_secs(10) {
            return (out, inc, "upstream_timeout");
        }
        for direction in [true, false] {
            let (src, dst) = if direction {
                (&mut *a, &mut *b)
            } else {
                (&mut *b, &mut *a)
            };
            match src.read(&mut buf) {
                Ok(0) => return (out, inc, "complete"),
                Ok(n) => {
                    if out + inc + n as u64 > limit {
                        return (out, inc, "size_limit");
                    }
                    if dst.write_all(&buf[..n]).is_err() {
                        return (out, inc, "upstream_unreachable");
                    }
                    if direction {
                        out += n as u64
                    } else {
                        inc += n as u64
                    }
                    last = Instant::now();
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => return (out, inc, "upstream_unreachable"),
            }
        }
    }
}
fn base64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in bytes.chunks(3) {
        let v = ((c[0] as u32) << 16)
            | ((c.get(1).copied().unwrap_or(0) as u32) << 8)
            | c.get(2).copied().unwrap_or(0) as u32;
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            s.push(if i > c.len() {
                '='
            } else {
                T[((v >> shift) & 63) as usize] as char
            });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    struct C {
        policy: Mutex<Policy>,
        events: Mutex<Vec<Value>>,
        fail: AtomicBool,
    }
    impl Context for C {
        fn live(&self) -> Result<Policy, &'static str> {
            Ok(self.policy.lock().unwrap().clone())
        }
        fn audit(&self, v: Value) -> Result<(), &'static str> {
            if self.fail.load(Ordering::Relaxed) {
                return Err("failed");
            }
            self.events.lock().unwrap().push(v);
            Ok(())
        }
    }
    fn policy(port: u16) -> Policy {
        Policy {
            web: true,
            allow: vec!["localhost".into()],
            allow_ip: vec!["127.0.0.1".parse().unwrap()],
            ports: vec![port],
            max_bytes: 1024,
            revision: 1,
        }
    }
    fn request(p: &Proxy, target: &str, auth: bool) -> String {
        let mut s = TcpStream::connect(p.address()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        let auth = if auth {
            format!(
                "Proxy-Authorization: Basic {}\r\n",
                base64(format!("plugness:{}", p.token).as_bytes())
            )
        } else {
            String::new()
        };
        // Split the header across reads to exercise a delayed TCP segment.
        s.write_all(b"GET ").unwrap();
        thread::sleep(Duration::from_millis(100));
        write!(s, "{target} HTTP/1.1\r\n{auth}\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }
    #[test]
    fn actual_http_live_auth_and_audit_fail_closed() {
        let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = upstream.local_addr().unwrap().port();
        let worker = thread::spawn(move || {
            let (mut s, _) = upstream.accept().unwrap();
            let h = header(&mut s).unwrap();
            assert!(
                !String::from_utf8(h)
                    .unwrap()
                    .to_ascii_lowercase()
                    .contains("proxy-authorization")
            );
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")
                .unwrap();
        });
        let ctx = Arc::new(C {
            policy: Mutex::new(policy(port)),
            events: Mutex::new(vec![]),
            fail: AtomicBool::new(false),
        });
        let proxy = Proxy::start(policy(port), ctx.clone()).unwrap();
        let url = format!("http://127.0.0.1:{port}/private?secret=neverlog");
        assert!(request(&proxy, &url, false).starts_with("HTTP/1.1 407"));
        assert!(request(&proxy, &url, true).ends_with("OK"));
        worker.join().unwrap();
        let events = ctx.events.lock().unwrap().clone();
        assert!(events.iter().any(|e| e["phase"] == "complete"));
        assert!(!serde_json::to_string(&events).unwrap().contains("neverlog"));
        ctx.policy.lock().unwrap().web = false;
        assert!(request(&proxy, &url, true).contains("web_off"));
        ctx.policy.lock().unwrap().web = true;
        ctx.fail.store(true, Ordering::Relaxed);
        assert!(request(&proxy, &url, true).contains("trail_write_failed"));
    }
    #[test]
    fn actual_connect_raw_bytes_and_shared_limit() {
        let up = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = up.local_addr().unwrap().port();
        let worker = thread::spawn(move || {
            let (mut s, _) = up.accept().unwrap();
            let mut b = [0; 4];
            s.read_exact(&mut b).unwrap();
            assert_eq!(&b, b"PING");
            s.write_all(b"PONG").unwrap();
        });
        let ctx = Arc::new(C {
            policy: Mutex::new(policy(port)),
            events: Mutex::new(vec![]),
            fail: AtomicBool::new(false),
        });
        let proxy = Proxy::start(policy(port), ctx.clone()).unwrap();
        let mut s = TcpStream::connect(proxy.address()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        write!(
            s,
            "CONNECT 127.0.0.1:{port} HTTP/1.1\r\nProxy-Authorization: Basic {}\r\n\r\n",
            base64(format!("plugness:{}", proxy.token).as_bytes())
        )
        .unwrap();
        assert!(
            String::from_utf8(header(&mut s).unwrap())
                .unwrap()
                .contains("200")
        );
        s.write_all(b"PING").unwrap();
        let mut b = [0; 4];
        s.read_exact(&mut b).unwrap();
        assert_eq!(&b, b"PONG");
        drop(s);
        worker.join().unwrap();
        drop(proxy);
        assert!(
            ctx.events
                .lock()
                .unwrap()
                .iter()
                .all(|e| e["type"] != "egress_down")
        );
    }
    #[test]
    fn worker_panic_closes_listener_and_audits_down_without_restart() {
        struct PanicContext(Mutex<Vec<Value>>);
        impl Context for PanicContext {
            fn live(&self)->Result<Policy,&'static str>{panic!("injected policy worker panic")}
            fn audit(&self,value:Value)->Result<(),&'static str>{self.0.lock().unwrap().push(value);Ok(())}
        }
        let context=Arc::new(PanicContext(Mutex::new(vec![])));
        let proxy=Proxy::start(policy(80),context.clone()).unwrap();let address=proxy.address();
        let mut socket=TcpStream::connect(address).unwrap();socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        write!(socket,"GET http://127.0.0.1/ HTTP/1.1\r\nProxy-Authorization: Basic {}\r\n\r\n",base64(format!("plugness:{}",proxy.token).as_bytes())).unwrap();
        let mut bytes=Vec::new();let _=socket.read_to_end(&mut bytes);
        let start=Instant::now();while proxy.is_alive(){assert!(start.elapsed()<Duration::from_secs(1));thread::sleep(Duration::from_millis(5));}
        assert!(TcpStream::connect(address).is_err());drop(proxy);
        let events=context.0.lock().unwrap();assert_eq!(events.iter().filter(|v|v["type"]=="egress_down"&&v["reason"]=="worker_panicked").count(),1);
    }
    #[test]
    fn address_and_target_ambiguity_denials() {
        for s in [
            "127.0.0.1",
            "10.1.2.3",
            "100.64.0.1",
            "169.254.1.1",
            "172.31.0.1",
            "192.168.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "fc00::1",
            "fe80::1",
        ] {
            assert!(blocked(s.parse().unwrap()), "{s}");
        }
        for s in [
            "http://2130706433/",
            "http://0177.0.0.1/",
            "http://0x7f000001/",
            "http://good.example@evil.example/",
        ] {
            assert!(target("GET", s).is_err());
        }
        assert!(matches("a.example.com", &["*.example.com".into()]));
        assert!(!matches("example.com", &["*.example.com".into()]));
    }
    #[test]
    fn default_private_ip_and_oversize_denied() {
        let ctx = Arc::new(C {
            policy: Mutex::new(policy(80)),
            events: Mutex::new(vec![]),
            fail: AtomicBool::new(false),
        });
        let mut start = policy(80);
        start.allow_ip.clear();
        let proxy = Proxy::start(start, ctx).unwrap();
        assert!(request(&proxy, "http://127.0.0.1/", true).contains("blocked_address"));
    }
}

/// A clone retains liveness observations, not ownership: dropping the session
/// Proxy revokes this endpoint immediately through its shared stop flag.
pub(crate) struct BrokerEndpoint{address:SocketAddr,token:zeroize::Zeroizing<String>,stop:Arc<AtomicBool>,alive:Arc<AtomicBool>,start:Policy,context:Arc<dyn Context>,pub(crate) scope:(std::path::PathBuf,String,String,String)}
impl Proxy{
 pub(crate) fn bind_broker_session(&mut self,root:&std::path::Path,domain:&str,session:&str,snapshot:&str)->Result<(),&'static str>{if self.broker_scope.is_some(){return Err("broker_already_bound")}self.broker_scope=Some((root.canonicalize().map_err(|_|"broker_root")?,domain.into(),session.into(),snapshot.into()));Ok(())}
 pub(crate) fn broker_endpoint(&self)->Result<BrokerEndpoint,&'static str>{Ok(BrokerEndpoint{address:self.address,token:zeroize::Zeroizing::new(self.token.clone()),stop:self.stop.clone(),alive:self.alive.clone(),start:self.broker_start.clone(),context:self.broker_context.clone(),scope:self.broker_scope.clone().ok_or("broker_session_unbound")?})}
}
impl BrokerEndpoint{
 pub(crate) fn allows(&self,url:&str)->Result<bool,&'static str>{
  if self.stop.load(Ordering::Acquire)||!self.alive.load(Ordering::Acquire){return Err("egress_down")}
  allows(&self.start,&self.context.live()?,url)
 }
 pub(crate) fn transport(&self)->Result<zeroize::Zeroizing<String>,&'static str>{if self.stop.load(Ordering::Acquire)||!self.alive.load(Ordering::Acquire){return Err("egress_down")}Ok(zeroize::Zeroizing::new(format!("http://plugness:{}@{}",self.token.as_str(),self.address)))}
}
/// The proxy's own rule for one URL, without a connection.
pub(crate) fn allows(start:&Policy,live:&Policy,url:&str)->Result<bool,&'static str>{
  let parsed=url::Url::parse(url).map_err(|_|"bad_target")?;
  if !matches!(parsed.scheme(),"http"|"https")||!parsed.username().is_empty()||parsed.password().is_some()||parsed.fragment().is_some(){return Err("bad_target")}
  let host=parsed.host_str().ok_or("bad_target")?.trim_matches(['[',']']);let port=parsed.port_or_known_default().ok_or("bad_target")?;
  for p in [start,live]{if !p.web||!p.ports.contains(&port){return Ok(false)}if let Ok(ip)=host.parse::<IpAddr>(){if !allowed_ip(p,ip){return Ok(false)}}else if !matches(host,&p.allow){return Ok(false)}}
  Ok(true)
}
