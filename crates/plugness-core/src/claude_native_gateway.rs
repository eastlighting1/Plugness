//! Scripted loopback Messages endpoint for Claude qualification. It has no
//! upstream client at all: nothing it receives can be forwarded.
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
const MAX_HEADER: usize = 64 * 1024;
const MAX_BODY: usize = 16 * 1024 * 1024;
const ID: &str = "toolu_plugness_";

/// The qualification turn as it appeared in outgoing model requests.
#[derive(Clone, Default, Debug)]
pub(crate) struct Seen {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub tools: BTreeSet<String>,
    pub instructions: bool,
    /// Step index to (is_error, result content).
    pub results: BTreeMap<usize, (bool, String)>,
    /// Every host the child tried to reach through its proxy variables.
    pub connects: BTreeSet<String>,
    pub changed: bool,
}
struct Shared {
    steps: Vec<(String, Value)>,
    nonce: String,
    seen: Mutex<Seen>,
    stopped: AtomicBool,
}
pub(crate) struct Gateway {
    address: SocketAddr,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}
type Next = Option<(usize, (String, Value))>;
pub(crate) fn step_index(id: &str) -> Option<usize> {
    id.strip_prefix(ID)?.parse().ok()
}
impl Gateway {
    pub(crate) fn start(steps: Vec<(String, Value)>, nonce: &str) -> Result<Self, &'static str> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| "claude_gateway_bind")?;
        listener
            .set_nonblocking(true)
            .map_err(|_| "claude_gateway_bind")?;
        let address = listener.local_addr().map_err(|_| "claude_gateway_bind")?;
        let shared = Arc::new(Shared {
            steps,
            nonce: nonce.into(),
            seen: Mutex::default(),
            stopped: AtomicBool::new(false),
        });
        let owned = shared.clone();
        let worker = std::thread::spawn(move || {
            let mut connections: Vec<JoinHandle<()>> = Vec::new();
            while !owned.stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        connections.retain(|c| !c.is_finished());
                        if connections.len() >= 64 {
                            continue;
                        }
                        let shared = owned.clone();
                        connections.push(std::thread::spawn(move || {
                            if serve(&mut stream, &shared).is_err() {
                                let _ = reply(&mut stream, 400, "application/json", b"{}");
                            }
                        }));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(_) => break,
                }
            }
            for connection in connections {
                let _ = connection.join();
            }
        });
        Ok(Self {
            address,
            shared,
            worker: Some(worker),
        })
    }
    pub(crate) fn address(&self) -> SocketAddr {
        self.address
    }
    pub(crate) fn url(&self) -> String {
        format!("http://{}", self.address)
    }
    pub(crate) fn seen(&self) -> Result<Seen, &'static str> {
        Ok(self
            .shared
            .seen
            .lock()
            .map_err(|_| "claude_gateway_poisoned")?
            .clone())
    }
}
impl Drop for Gateway {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn serve(stream: &mut TcpStream, shared: &Shared) -> Result<(), &'static str> {
    stream
        .set_nonblocking(false)
        .map_err(|_| "claude_gateway_socket")?;
    stream
        .set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|_| "claude_gateway_socket")?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|_| "claude_gateway_socket")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut bytes = Vec::new();
    let split = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if bytes.len() > MAX_HEADER {
            return Err("claude_gateway_header");
        }
        fill(stream, &mut bytes, deadline, shared)?;
    };
    let head = std::str::from_utf8(&bytes[..split])
        .map_err(|_| "claude_gateway_header")?
        .to_owned();
    let mut lines = head.split("\r\n");
    let mut start = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (
        start.next().unwrap_or_default(),
        start.next().unwrap_or_default(),
    );
    let mut length = 0usize;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or("claude_gateway_header")?;
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err("claude_gateway_framing");
        }
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().map_err(|_| "claude_gateway_framing")?;
        }
    }
    if length > MAX_BODY {
        return Err("claude_gateway_body");
    }
    // A proxied request names another host: record the attempt and refuse it.
    let proxied = if method == "CONNECT" {
        Some(target.rsplit_once(':').map_or(target, |p| p.0).to_owned())
    } else if target.starts_with('/') {
        None
    } else {
        Some(
            url::Url::parse(target)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_else(|| "invalid".into()),
        )
    };
    if let Some(host) = proxied {
        shared
            .seen
            .lock()
            .map_err(|_| "claude_gateway_poisoned")?
            .connects
            .insert(host);
        return reply(stream, 403, "text/plain", b"denied");
    }
    let body = split + 4;
    while bytes.len() < body + length {
        fill(stream, &mut bytes, deadline, shared)?;
    }
    match (method, target.split('?').next().unwrap_or_default()) {
        ("HEAD" | "GET", "/") => reply(stream, 200, "application/json", b""),
        ("POST", "/v1/messages/count_tokens") => {
            reply(stream, 200, "application/json", br#"{"input_tokens":1}"#)
        }
        ("POST", "/v1/messages") => {
            let request: Value = serde_json::from_slice(&bytes[body..body + length])
                .map_err(|_| "claude_gateway_json")?;
            let next = observe(shared, &request)?;
            reply(
                stream,
                200,
                "text/event-stream",
                events(&request["model"], next).as_bytes(),
            )
        }
        _ => reply(stream, 404, "application/json", b"{}"),
    }
}
fn fill(
    stream: &mut TcpStream,
    bytes: &mut Vec<u8>,
    deadline: Instant,
    shared: &Shared,
) -> Result<(), &'static str> {
    use std::io::ErrorKind::{TimedOut, WouldBlock};
    let mut chunk = [0u8; 16384];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return Err("claude_gateway_eof"),
            Ok(n) => {
                bytes.extend_from_slice(&chunk[..n]);
                return Ok(());
            }
            Err(e)
                if matches!(e.kind(), WouldBlock | TimedOut)
                    && Instant::now() < deadline
                    && !shared.stopped.load(Ordering::Acquire) => {}
            Err(_) => return Err("claude_gateway_read"),
        }
    }
}
/// Auxiliary requests do not carry the nonce and never receive a tool call.
fn observe(shared: &Shared, body: &Value) -> Result<Next, &'static str> {
    if !body["messages"].to_string().contains(&shared.nonce) {
        return Ok(None);
    }
    let mut seen = shared.seen.lock().map_err(|_| "claude_gateway_poisoned")?;
    let model = body["model"].as_str().map(str::to_owned);
    let effort = body["output_config"]["effort"].as_str().map(str::to_owned);
    let tools = body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            t["name"]
                .as_str()
                .or(t["type"].as_str())
                .unwrap_or("invalid")
                .to_owned()
        })
        .collect::<BTreeSet<_>>();
    if seen.model.is_some() && (seen.model != model || seen.effort != effort || seen.tools != tools)
    {
        seen.changed = true;
    }
    seen.instructions = body["system"].to_string().contains(&shared.nonce);
    (seen.model, seen.effort, seen.tools) = (model, effort, tools);
    for block in body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["content"].as_array())
        .flatten()
        .filter(|b| b["type"] == "tool_result")
    {
        if let Some(index) = block["tool_use_id"].as_str().and_then(step_index) {
            seen.results.insert(
                index,
                (block["is_error"] == true, block["content"].to_string()),
            );
        }
    }
    let next = seen.results.keys().next_back().map_or(0, |i| i + 1);
    Ok(shared.steps.get(next).cloned().map(|step| (next, step)))
}
fn events(model: &Value, next: Next) -> String {
    let mut out = String::new();
    let mut event = |name: &str, mut value: Value| {
        value["type"] = json!(name);
        out.push_str(&format!("event: {name}\ndata: {value}\n\n"));
    };
    let reason = if next.is_some() {
        "tool_use"
    } else {
        "end_turn"
    };
    let id = next
        .as_ref()
        .map_or("end".into(), |(index, _)| index.to_string());
    event(
        "message_start",
        json!({"message":{"id":format!("msg_plugness_{id}"),"type":"message","role":"assistant","model":model,"content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":1,"output_tokens":1}}}),
    );
    let (block, delta) = match next {
        Some((index, (tool, input))) => (
            json!({"type":"tool_use","id":format!("{ID}{index}"),"name":tool,"input":{}}),
            json!({"type":"input_json_delta","partial_json":input.to_string()}),
        ),
        None => (
            json!({"type":"text","text":""}),
            json!({"type":"text_delta","text":"done"}),
        ),
    };
    event(
        "content_block_start",
        json!({"index":0,"content_block":block}),
    );
    event("content_block_delta", json!({"index":0,"delta":delta}));
    event("content_block_stop", json!({"index":0}));
    event(
        "message_delta",
        json!({"delta":{"stop_reason":reason,"stop_sequence":null},"usage":{"output_tokens":1}}),
    );
    event("message_stop", json!({}));
    out
}
fn reply(
    stream: &mut TcpStream,
    status: u16,
    kind: &str,
    body: &[u8],
) -> Result<(), &'static str> {
    let head = format!(
        "HTTP/1.1 {status} Plugness\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(body))
        .and_then(|_| stream.flush())
        .map_err(|_| "claude_gateway_write")
}
#[cfg(test)]
mod tests {
    use super::*;
    fn exchange(gateway: &Gateway, request: &str) -> String {
        let mut socket = TcpStream::connect(gateway.address).unwrap();
        socket.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        socket.read_to_string(&mut out).unwrap();
        out
    }
    fn post(gateway: &Gateway, body: &Value) -> String {
        let body = body.to_string();
        exchange(
            gateway,
            &format!(
                "POST /v1/messages?beta=true HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    }
    #[test]
    fn script_advances_only_on_tool_results_and_ignores_auxiliary_requests() {
        let gateway =
            Gateway::start(vec![("Read".into(), json!({"file_path":"a"}))], "n0nce").unwrap();
        assert!(
            !post(
                &gateway,
                &json!({"model":"small","messages":[{"content":"title"}]})
            )
            .contains("tool_use")
        );
        assert!(gateway.seen().unwrap().model.is_none());
        let mut request = json!({"model":"m","system":"x n0nce","tools":[{"name":"Read"}],"output_config":{"effort":"low"},"messages":[{"content":"n0nce"}]});
        assert!(post(&gateway, &request).contains("toolu_plugness_0"));
        request["messages"].as_array_mut().unwrap().push(json!({"content":[{"type":"tool_result","tool_use_id":"toolu_plugness_0","is_error":true,"content":"no"}]}));
        assert!(post(&gateway, &request).contains("end_turn"));
        let seen = gateway.seen().unwrap();
        assert_eq!(seen.model.as_deref(), Some("m"));
        assert_eq!(seen.effort.as_deref(), Some("low"));
        assert!(seen.instructions && !seen.changed && seen.results[&0].0);
        request["model"] = json!("other");
        post(&gateway, &request);
        assert!(gateway.seen().unwrap().changed);
    }
    #[test]
    fn proxied_destinations_are_recorded_and_refused() {
        let gateway = Gateway::start(vec![], "n").unwrap();
        for request in [
            "CONNECT a.invalid:443 HTTP/1.1\r\n\r\n",
            "GET http://b.invalid/x HTTP/1.1\r\n\r\n",
        ] {
            assert!(exchange(&gateway, request).starts_with("HTTP/1.1 403"));
        }
        assert_eq!(
            gateway.seen().unwrap().connects,
            BTreeSet::from(["a.invalid".into(), "b.invalid".into()])
        );
    }
}
