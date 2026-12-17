//! Model API access for Claude in the container. Claude holds placeholders; the
//! real credential is added here, outside, and only for the configured API.
//! Curl provides TLS with this machine's certificate roots, as for Connectors.
use crate::claude_container_stream::{Message, Outlet, Stream};
use serde_json::json;
use std::{
    ffi::OsString,
    io::{Read, Write},
    path::PathBuf,
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const HEADER: usize = 64 * 1024;
const BODY: usize = 64 * 1024 * 1024;
/// Curl joins these parts again. One line of its configuration is limited.
const PART: usize = 48 * 1024;

/// What Claude sees, per variable. Each value names its own header.
const PLACEHOLDERS: [(&str, &str, &str); 3] = [
    ("ANTHROPIC_API_KEY", "plugness-placeholder-key", "x-api-key"),
    ("ANTHROPIC_AUTH_TOKEN", "plugness-placeholder-token", "authorization"),
    ("CLAUDE_CODE_OAUTH_TOKEN", "plugness-placeholder-login", "authorization"),
];

pub(crate) struct Upstream {
    base: String,
    curl: PathBuf,
    /// Header, the value that Claude sends, and the value that leaves.
    credentials: Vec<(&'static str, String, Zeroizing<String>)>,
    environment: Vec<(String, String)>,
}
impl Upstream {
    /// `credentials` are the variables that Claude would receive outside a
    /// container. `ANTHROPIC_BASE_URL` among them selects another API.
    pub(crate) fn new(credentials: &[(OsString, OsString)]) -> Result<Self, &'static str> {
        const INVALID: &str = "claude_credentials_invalid";
        let mut upstream = Self {
            base: "https://api.anthropic.com".into(),
            curl: crate::connector_http::executable()?,
            credentials: Vec::new(),
            environment: Vec::new(),
        };
        for (key, value) in credentials {
            let (key, value) = (key.to_str().ok_or(INVALID)?, value.to_str().ok_or(INVALID)?);
            if key == "ANTHROPIC_BASE_URL" {
                upstream.base = value.trim_end_matches('/').into();
                continue;
            }
            let (_, placeholder, header) = PLACEHOLDERS
                .into_iter()
                .find(|(name, _, _)| *name == key)
                .ok_or(INVALID)?;
            let scheme = if header == "authorization" { "Bearer " } else { "" };
            upstream.credentials.push((
                header,
                format!("{scheme}{placeholder}"),
                Zeroizing::new(format!("{scheme}{value}")),
            ));
            upstream.environment.push((key.into(), placeholder.into()));
        }
        Ok(upstream)
    }
    /// The variables for Claude inside the container.
    pub(crate) fn environment(&self) -> &[(String, String)] {
        &self.environment
    }
    pub(crate) fn serve(&self, stream: &Stream) {
        let outlet = stream.outlet();
        let result = read_request(stream).and_then(|request| self.forward(stream, &request));
        match result {
            Ok(()) => outlet.end(),
            Err(Refusal::Gone) => {}
            Err(Refusal::Status(status, reason)) => {
                reply(&outlet, status, reason);
                outlet.end();
            }
        }
    }
    fn configuration(&self, request: &Request) -> Result<Zeroizing<String>, Refusal> {
        let path = request.target.split('?').next().unwrap_or_default();
        // Only the operations that a session needs. Account, file and log
        // endpoints of the same credential stay out of reach.
        let allowed = match request.method.as_str() {
            "POST" => ["/v1/messages", "/v1/messages/count_tokens"].contains(&path),
            "HEAD" | "GET" => path == "/",
            _ => false,
        };
        if !allowed || request.target.chars().any(|c| c.is_control() || c == ' ') {
            return Err(Refusal::Status(404, "not_available_in_this_session"));
        }
        let mut config = Zeroizing::new(String::from(
            "silent\ninclude\nno-buffer\nhttp1.1\nproto = \"=http,https\"\nmax-redirs = 0\nconnect-timeout = 30\nheader = \"Expect:\"\nheader = \"Accept:\"\n",
        ));
        let mut option = |name: &str, value: &str| {
            config.push_str(&format!("{name} = {}\n", quote(value)));
        };
        option("url", &format!("{}{}", self.base, request.target));
        let mut authenticated = false;
        for (name, value) in &request.headers {
            let lower = name.to_ascii_lowercase();
            if matches!(lower.as_str(), "x-api-key" | "authorization") {
                // A different value was not issued to this session.
                let real = self
                    .credentials
                    .iter()
                    .find(|(header, shown, _)| *header == lower && shown == value)
                    .ok_or(Refusal::Status(401, "credential_not_issued"))?;
                option("header", &format!("{name}: {}", real.2.as_str()));
                authenticated = true;
            } else if !matches!(
                lower.as_str(),
                "host" | "content-length" | "connection" | "keep-alive" | "accept-encoding"
                    | "te" | "trailer" | "upgrade" | "expect"
            ) && !lower.starts_with("proxy-")
            {
                option("header", &format!("{name}: {value}"));
            }
        }
        if request.method == "POST" {
            if !authenticated {
                return Err(Refusal::Status(401, "credential_missing"));
            }
            let body = std::str::from_utf8(&request.body)
                .map_err(|_| Refusal::Status(400, "body_invalid"))?;
            if body.is_empty() {
                return Err(Refusal::Status(400, "body_missing"));
            }
            // Unlike `data`, repeated `json` options are joined without a
            // separator. Their default headers were set above already.
            let mut rest = body;
            while !rest.is_empty() {
                let end = (0..=PART.min(rest.len())).rev().find(|&end| rest.is_char_boundary(end));
                let (part, next) = rest.split_at(end.unwrap_or(rest.len()));
                option("json", part);
                rest = next;
            }
        } else if request.method == "HEAD" {
            config.push_str("head\n");
        }
        Ok(config)
    }
    fn forward(&self, stream: &Stream, request: &Request) -> Result<(), Refusal> {
        const FAILED: Refusal = Refusal::Status(502, "api_transport_failed");
        let config = self.configuration(request)?;
        let environment = std::env::var_os("SystemRoot")
            .map(|value| ("SystemRoot".into(), value))
            .into_iter()
            .collect::<Vec<_>>();
        let mut child = plugness_platform::ContainedChild::spawn_with_args(
            &self.curl,
            &["--disable".into(), "--config".into(), "-".into()],
            self.curl.parent().ok_or(FAILED)?,
            &environment,
        )
        .map_err(|_| FAILED)?;
        let (Some(mut input), Some(output), Some(mut errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(FAILED);
        };
        std::thread::spawn(move || std::io::copy(&mut errors, &mut std::io::sink()));
        std::thread::spawn(move || input.write_all(config.as_bytes()));
        let outlet = stream.outlet();
        let copy = std::thread::spawn(move || answer(&outlet, output));
        // A cancelled turn closes the connection: the request must end as well.
        while !copy.is_finished() {
            if matches!(
                stream.receive(Duration::from_millis(50)),
                Err(RecvTimeoutError::Disconnected)
            ) {
                let _ = child.kill();
                let _ = copy.join();
                return Err(Refusal::Gone);
            }
        }
        let _ = child.kill();
        match copy.join() {
            Ok(true) => Ok(()),
            _ => Err(FAILED),
        }
    }
}
enum Refusal {
    Gone,
    Status(u16, &'static str),
}
struct Request {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}
fn read_request(stream: &Stream) -> Result<Request, Refusal> {
    const INVALID: Refusal = Refusal::Status(400, "request_invalid");
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut bytes = Vec::new();
    let fill = |bytes: &mut Vec<u8>| {
        let left = deadline
            .checked_duration_since(Instant::now())
            .ok_or(Refusal::Gone)?;
        match stream.receive(left) {
            Ok(Message::Data(data)) => {
                bytes.extend_from_slice(&data);
                Ok(())
            }
            _ => Err(Refusal::Gone),
        }
    };
    let split = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if bytes.len() > HEADER {
            return Err(INVALID);
        }
        fill(&mut bytes)?;
    };
    let head = std::str::from_utf8(&bytes[..split]).map_err(|_| INVALID)?;
    let mut lines = head.split("\r\n");
    let start = lines.next().unwrap_or_default().split(' ').collect::<Vec<_>>();
    let [method, target, _] = start[..] else {
        return Err(INVALID);
    };
    let headers = lines
        .map(|line| {
            let (name, value) = line.split_once(':').ok_or(INVALID)?;
            let value = value.trim();
            if name.is_empty()
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
                || value.chars().any(char::is_control)
            {
                return Err(INVALID);
            }
            Ok((name.to_owned(), value.to_owned()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let find = |wanted: &str| {
        headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(wanted))
            .map(|(_, value)| value.as_str())
            .collect::<Vec<_>>()
    };
    let lengths = find("content-length");
    if !find("transfer-encoding").is_empty() || lengths.len() > 1 {
        return Err(Refusal::Status(411, "length_required"));
    }
    let length: usize = match lengths.first() {
        Some(value) => value.parse().map_err(|_| INVALID)?,
        None => 0,
    };
    if length > BODY {
        return Err(Refusal::Status(413, "request_too_large"));
    }
    let (method, target) = (method.to_owned(), target.to_owned());
    let mut body = bytes.split_off(split + 4);
    while body.len() < length {
        fill(&mut body)?;
    }
    body.truncate(length);
    Ok(Request {
        method,
        target,
        headers,
        body,
    })
}
/// Rewrites the response head and passes the rest on as it arrives. False: no
/// complete head was received, so the caller still has to answer.
fn answer(outlet: &Outlet, mut output: impl Read) -> bool {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 16384];
    let split = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        match output.read(&mut buffer) {
            Ok(n) if n > 0 && bytes.len() <= HEADER => bytes.extend_from_slice(&buffer[..n]),
            _ => return false,
        }
    };
    let Ok(head) = std::str::from_utf8(&bytes[..split]) else {
        return false;
    };
    let mut lines = head.split("\r\n");
    let Some(status) = lines
        .next()
        .and_then(|line| line.split(' ').nth(1)?.parse::<u16>().ok())
    else {
        return false;
    };
    // The connection's end marks the end of the body.
    let mut out = format!("HTTP/1.1 {status} Plugness\r\nConnection: close\r\n");
    for line in lines {
        let name = line.split(':').next().unwrap_or_default().to_ascii_lowercase();
        if matches!(name.as_str(), "content-type" | "request-id" | "retry-after" | "x-should-retry")
            || name.starts_with("anthropic-")
        {
            out.push_str(&format!("{line}\r\n"));
        }
    }
    out.push_str("\r\n");
    if !outlet.write(out.as_bytes()) || !outlet.write(&bytes[split + 4..]) {
        return true;
    }
    while let Ok(n) = output.read(&mut buffer) {
        if n == 0 || !outlet.write(&buffer[..n]) {
            break;
        }
    }
    true
}
fn reply(outlet: &Outlet, status: u16, reason: &str) {
    let body = json!({"type":"error","error":{"type":"api_error","message":format!("Plugness: {reason}")}}).to_string();
    outlet.write(
        format!(
            "HTTP/1.1 {status} Plugness\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    );
}
/// The string syntax of a curl configuration file.
fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    fn credentials(base: &str) -> Vec<(OsString, OsString)> {
        vec![
            ("CLAUDE_CODE_OAUTH_TOKEN".into(), "real-login".into()),
            ("ANTHROPIC_BASE_URL".into(), base.into()),
        ]
    }
    fn exchange(upstream: &Upstream, request: &str) -> String {
        let nonce = crate::claude_launch::nonce().unwrap();
        let path = std::env::temp_dir().join(format!("plugness-relay-{nonce}"));
        let (stream, sender) = Stream::for_test(std::fs::File::create(&path).unwrap());
        for part in request.as_bytes().chunks(50_000) {
            sender.send(Message::Data(part.to_vec())).unwrap();
        }
        upstream.serve(&stream);
        let framed = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(path);
        let (mut text, mut rest) = (Vec::new(), framed.as_slice());
        while rest.len() >= 9 {
            let size = u32::from_be_bytes(rest[5..9].try_into().unwrap()) as usize;
            text.extend_from_slice(&rest[9..9 + size]);
            rest = &rest[9 + size..];
        }
        String::from_utf8(text).unwrap()
    }
    fn post(token: &str, target: &str, body: &str) -> String {
        format!(
            "POST {target} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\nanthropic-beta: b\r\nContent-Type: application/json\r\nAccept-Encoding: br\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }
    #[test]
    fn the_real_credential_is_added_outside_and_the_body_is_unchanged() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        // Larger than one part, with every escaped character and a wide one.
        let body = json!({"t":"a\"\\\n\t한".repeat(40_000)}).to_string();
        let expected = body.clone();
        let worker = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0u8; 65536];
            let at = loop {
                let n = socket.read(&mut buffer).unwrap();
                bytes.extend_from_slice(&buffer[..n]);
                if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    break at;
                }
            };
            let head = String::from_utf8(bytes[..at].to_vec()).unwrap().to_ascii_lowercase();
            while bytes.len() < at + 4 + expected.len() {
                let n = socket.read(&mut buffer).unwrap();
                bytes.extend_from_slice(&buffer[..n]);
            }
            assert!(bytes[at + 4..] == *expected.as_bytes());
            assert!(head.contains("authorization: bearer real-login"), "{head}");
            assert!(head.contains("anthropic-beta: b") && !head.contains("placeholder"));
            assert!(!head.contains("accept-encoding") && !head.contains("expect:"));
            assert_eq!(head.matches("content-type").count(), 1, "{head}");
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nSet-Cookie: a=b\r\nConnection: close\r\n\r\ndata: x\n\n")
                .unwrap();
        });
        let upstream = Upstream::new(&credentials(&base)).unwrap();
        assert!(!format!("{:?}", upstream.environment()).contains("real-login"));
        let shown = &upstream.environment()[0].1;
        let answer = exchange(&upstream, &post(shown, "/v1/messages?beta=true", &body));
        worker.join().unwrap();
        assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
        assert!(answer.ends_with("\r\n\r\ndata: x\n\n") && !answer.contains("Set-Cookie"));
    }
    #[test]
    fn other_operations_and_foreign_credentials_never_leave() {
        // Nothing listens here: a forwarded request would answer 502.
        let upstream = Upstream::new(&credentials("http://127.0.0.1:9")).unwrap();
        let shown = upstream.environment()[0].1.clone();
        for (request, status) in [
            (post(&shown, "/v1/messages", "{}"), "502"),
            (post("other", "/v1/messages", "{}"), "401"),
            (post(&shown, "/v1/files", "{}"), "404"),
            (post(&shown, "/api/oauth/profile", "{}"), "404"),
            (post(&shown, "http://example.com/v1/messages", "{}"), "404"),
            (post(&shown, "/v1/messages", ""), "400"),
            ("POST /v1/messages HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n".into(), "411"),
            ("POST /v1/messages HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}".into(), "401"),
        ] {
            let answer = exchange(&upstream, &request);
            assert!(answer.starts_with(&format!("HTTP/1.1 {status} ")), "{status}: {answer}");
        }
    }
}
