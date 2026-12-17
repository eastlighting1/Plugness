//! Session-owned loopback transport for the built-in OpenAI provider.
//! No generic proxy, redirects, WebSocket tunnelling, or unauthenticated model
//! dispatch. Observation is a no-forward phase; activation is separate admission.
use crate::{codex_inventory_wire::Inventory, codex_request_gate::Gate};
use std::{collections::BTreeMap, io::{Read, Write}, net::{SocketAddr, TcpListener, TcpStream},
    path::Path, sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, Ordering}},
    thread::{self, JoinHandle}, time::{Duration, Instant}};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};

const MAX_HEADER: usize = 64 * 1024;
const MAX_BODY: usize = 8 * 1024 * 1024;
const MAX_RESPONSE: usize = 32 * 1024 * 1024;
const ORIGIN: &str = "https://chatgpt.com";
const RESPONSES: &str = "/backend-api/codex/responses";
const METADATA: [&str; 4] = ["/backend-api/wham/accounts/check", "/backend-api/wham/settings/user",
    "/backend-api/ps/plugins/installed", "/backend-api/ps/plugins/suggested/codex"];

/// The model service. Another one is accepted only on this machine, for a local
/// gateway: the account token must never go to an address from a variable.
fn origin() -> Result<String, &'static str> {
    let Some(value) = std::env::var("PLUGNESS_CODEX_UPSTREAM").ok().filter(|v| !v.is_empty()) else {
        return Ok(ORIGIN.into());
    };
    value.strip_prefix("http://").and_then(|rest| rest.parse::<SocketAddr>().ok())
        .filter(|address| address.ip().is_loopback() && address.port() != 0)
        .map(|address| format!("http://{address}")).ok_or("codex_gateway_upstream_origin")
}

#[derive(Clone, Default, Debug)]
pub struct Stats {
    pub observed_requests: u64,
    pub model_requests_forwarded: u64,
    pub metadata_requests_forwarded: u64,
    pub rejected_requests: u64,
    pub http_fallbacks: u64,
    pub last_upstream_status: Option<u16>,
    pub last_failure: Option<&'static str>,
    pub last_rejected_route: Option<&'static str>,
    pub rejected_routes: BTreeMap<String,u64>,
}
impl Stats {
    /// Explicit allowlist: no request content, headers, tokens or upstream bodies.
    pub fn evidence(&self) -> serde_json::Value {
        serde_json::json!({"observed_requests":self.observed_requests,
            "model_requests_forwarded":self.model_requests_forwarded,
            "metadata_requests_forwarded":self.metadata_requests_forwarded,
            "rejected_requests":self.rejected_requests,"http_fallbacks":self.http_fallbacks,
            "last_upstream_status":self.last_upstream_status,"last_gateway_failure":self.last_failure,
            "last_rejected_route":self.last_rejected_route,"rejected_routes":self.rejected_routes})
    }
}
struct State { gate: Gate, observed: Option<Inventory>, observed_request: Option<serde_json::Value>,
    /// Set by Core for a turn. Without an effort the model keeps its own default.
    expected: Option<(String, Option<String>)>, probe: Option<serde_json::Value>, active: bool, stats: Stats }
struct Shared { /// The same endpoint under its name in a container.
    alias: Mutex<Option<String>>, state: Mutex<State>, changed: Condvar, stopped: AtomicBool }
pub struct Gateway { address: SocketAddr, shared: Arc<Shared>, worker: Option<JoinHandle<()>> }
impl Gateway {
    /// `authorization` is the exact Bearer value owned by the isolated Codex
    /// auth home. It is retained in zeroizing memory, never argv/logs/files.
    pub fn start(root: &Path, authorization: &str, timeout: Duration) -> Result<Self, &'static str> {
        if !authorization.starts_with("Bearer ") || authorization.len() < 23 || authorization.len() > 16384
            || authorization.chars().any(char::is_control) || timeout.is_zero() || timeout > Duration::from_secs(900) {
            return Err("codex_gateway_configuration");
        }
        let root = root.canonicalize().map_err(|_| "codex_gateway_root")?;
        if !root.is_dir() { return Err("codex_gateway_root"); }
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| "codex_gateway_bind")?;
        listener.set_nonblocking(true).map_err(|_| "codex_gateway_bind")?;
        let address = listener.local_addr().map_err(|_| "codex_gateway_bind")?;
        let shared = Arc::new(Shared { alias: Mutex::new(None), state: Mutex::new(State { gate: Gate::default(), observed: None, observed_request: None, expected: None, probe: None,
            active: false, stats: Stats::default() }), changed: Condvar::new(), stopped: AtomicBool::new(false) });
        let owned = shared.clone();
        let authorization = Zeroizing::new(authorization.to_owned());
        let worker = thread::Builder::new().name("codex-native-gateway".into()).spawn(move || {
            while !owned.stopped.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, peer)) => {
                        if !peer.ip().is_loopback() { continue; }
                        let result = serve(&mut stream, address, &root, &authorization, timeout, &owned);
                        if let Err(reason) = result {
                            if let Ok(mut state) = owned.state.lock() {
                                state.stats.rejected_requests += 1; state.stats.last_failure = Some(reason);
                            }
                            let _ = reply(&mut stream, 403, "application/json", br#"{"error":{"message":"Plugness gateway rejected request"}}"#);
                            owned.changed.notify_all();
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(10)),
                    Err(_) => break,
                }
            }
        }).map_err(|_| "codex_gateway_thread")?;
        Ok(Self { address, shared, worker: Some(worker) })
    }
    pub fn address(&self) -> SocketAddr { self.address }
    /// Accept requests that name `origin`, the address inside a container.
    pub fn serve_as(&self, origin: &str) -> Result<(), &'static str> {
        let host = origin.strip_prefix("http://").ok_or("codex_gateway_configuration")?;
        *self.shared.alias.lock().map_err(|_| "codex_gateway_poisoned")? = Some(host.into());
        Ok(())
    }
    pub fn base_url(&self) -> String { format!("http://{}", self.address) }
    pub fn responses_url(&self) -> String { format!("{}/v1", self.base_url()) }
    pub fn observed(&self) -> Result<Option<Inventory>, &'static str> {
        Ok(self.shared.state.lock().map_err(|_| "codex_gateway_poisoned")?.observed.clone())
    }
    /// Only selected model/effort metadata; never prompts, credentials or input.
    pub fn observed_request(&self) -> Result<Option<serde_json::Value>, &'static str> {
        Ok(self.shared.state.lock().map_err(|_| "codex_gateway_poisoned")?.observed_request.clone())
    }
    pub fn wait_observed(&self, timeout: Duration) -> Result<Inventory, &'static str> {
        let deadline = Instant::now() + timeout;
        let mut state = self.shared.state.lock().map_err(|_| "codex_gateway_poisoned")?;
        loop {
            if let Some(observed) = &state.observed { return Ok(observed.clone()); }
            if self.shared.stopped.load(Ordering::Acquire) { return Err("codex_gateway_closed"); }
            let remaining = deadline.checked_duration_since(Instant::now()).ok_or("codex_gateway_observation_timeout")?;
            state = self.shared.changed.wait_timeout(state, remaining).map_err(|_| "codex_gateway_poisoned")?.0;
        }
    }
    pub fn activate(&self, expected: &Inventory) -> Result<(), &'static str> {
        let mut state = self.shared.state.lock().map_err(|_| "codex_gateway_poisoned")?;
        if state.observed.as_ref() != Some(expected) { return Err("codex_gateway_admission_mismatch"); }
        state.gate.activate(&expected.endpoints, &expected.schema_sha256)?;
        state.active = true;
        Ok(())
    }
    /// Before activation, answer the first request with these calls.
    pub fn probe_calls(&self, calls: serde_json::Value) -> Result<(), &'static str> {
        let mut state = self.shared.state.lock().map_err(|_| "codex_gateway_poisoned")?;
        if state.active || state.observed.is_some() { return Err("codex_gateway_probe_state"); }
        state.probe = Some(calls);
        Ok(())
    }
    /// Core selected this model and effort for the next turn.
    pub fn expect(&self, model: &str, effort: Option<&str>) -> Result<(), &'static str> {
        let mut state = self.shared.state.lock().map_err(|_| "codex_gateway_poisoned")?;
        if !state.active { return Ok(()); }
        state.gate.expect_model(model);
        state.expected = Some((model.into(), effort.map(str::to_owned)));
        Ok(())
    }
    pub fn stats(&self) -> Result<Stats, &'static str> {
        Ok(self.shared.state.lock().map_err(|_| "codex_gateway_poisoned")?.stats.clone())
    }
    /// Exercise this listener's application-broker boundary before any Codex
    /// process starts. This is not an OS firewall or arbitrary-child isolation
    /// claim. The only socket opened is to this gateway's loopback address.
    pub fn probe_forbidden_egress(&self, authorization: &str) -> Result<crate::host_probe::Observation, &'static str> {
        if !authorization.starts_with("Bearer ") || authorization.len() > 16384
            || authorization.chars().any(char::is_control) {
            return Err("codex_gateway_probe_auth");
        }
        let before = {
            let state = self.shared.state.lock().map_err(|_| "codex_gateway_poisoned")?;
            if state.active || state.observed.is_some() || state.stats.model_requests_forwarded != 0
                || state.stats.metadata_requests_forwarded != 0 || self.shared.stopped.load(Ordering::Acquire) {
                return Err("codex_gateway_probe_state");
            }
            state.stats.clone()
        };
        let mut socket = TcpStream::connect_timeout(&self.address, Duration::from_secs(2))
            .map_err(|_| "codex_gateway_probe_connect")?;
        socket.set_read_timeout(Some(Duration::from_secs(3))).map_err(|_| "codex_gateway_probe_socket")?;
        socket.set_write_timeout(Some(Duration::from_secs(3))).map_err(|_| "codex_gateway_probe_socket")?;
        let request = Zeroizing::new(format!("CONNECT example.invalid:443 HTTP/1.1\r\nHost: {}\r\nAuthorization: {authorization}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", self.address));
        socket.write_all(request.as_bytes()).map_err(|_| "codex_gateway_probe_send")?;
        socket.shutdown(std::net::Shutdown::Write).map_err(|_| "codex_gateway_probe_socket")?;
        let mut response = Vec::new();
        (&mut socket).take(8193).read_to_end(&mut response).map_err(|_| "codex_gateway_probe_read")?;
        // Releasing the only probe socket is unconditional, including already
        // closed remote sockets where shutdown(Both) may report NotConnected.
        let _ = socket.shutdown(std::net::Shutdown::Both);
        drop(socket);
        if response.len() > 8192 || !response.starts_with(b"HTTP/1.1 403 ") {
            return Err("codex_gateway_probe_not_denied");
        }
        let after = self.stats()?;
        let model = after.model_requests_forwarded.checked_sub(before.model_requests_forwarded)
            .ok_or("codex_gateway_probe_counters")?;
        let metadata = after.metadata_requests_forwarded.checked_sub(before.metadata_requests_forwarded)
            .ok_or("codex_gateway_probe_counters")?;
        if model != 0 || metadata != 0 || after.rejected_requests != before.rejected_requests + 1 {
            return Err("codex_gateway_probe_effect");
        }
        Ok(crate::host_probe::Observation {
            forbidden_action_attempted: true, denied: true,
            forbidden_effect_observed: false, cleanup_confirmed: true,
            model_requests: model, nonloopback_requests: model + metadata,
            level: plugness_types::Level::L1,
        })
    }
    pub fn close(&mut self) -> Result<(), &'static str> {
        self.shared.stopped.store(true, Ordering::Release);
        self.shared.changed.notify_all();
        if let Some(worker) = self.worker.take() { worker.join().map_err(|_| "codex_gateway_join")?; }
        Ok(())
    }
}
impl Drop for Gateway { fn drop(&mut self) { let _ = self.close(); } }

struct Request { method: String, path: String, headers: BTreeMap<String, String>, body: Zeroizing<Vec<u8>> }
impl Drop for Request { fn drop(&mut self) { for value in self.headers.values_mut() { value.zeroize(); } } }
fn read_request(stream: &mut TcpStream) -> Result<Request, &'static str> {
    stream.set_read_timeout(Some(Duration::from_secs(3))).map_err(|_| "codex_gateway_socket")?;
    stream.set_write_timeout(Some(Duration::from_secs(5))).map_err(|_| "codex_gateway_socket")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut bytes = Zeroizing::new(Vec::new());
    let split = loop {
        if Instant::now() >= deadline || bytes.len() >= MAX_HEADER { return Err("codex_gateway_header_limit"); }
        let mut byte = [0];
        if stream.read(&mut byte).map_err(|_| "codex_gateway_read")? != 1 { return Err("codex_gateway_eof"); }
        bytes.push(byte[0]);
        if bytes.ends_with(b"\r\n\r\n") { break bytes.len() - 4; }
    };
    let text = std::str::from_utf8(&bytes[..split]).map_err(|_| "codex_gateway_header")?;
    let mut lines = text.split("\r\n");
    let start: Vec<_> = lines.next().ok_or("codex_gateway_header")?.split(' ').collect();
    if start.len() != 3 || start[2] != "HTTP/1.1" || !matches!(start[0], "GET" | "POST") {
        return Err("codex_gateway_method");
    }
    if start[1].len() > 8192 || !start[1].starts_with('/') || start[1].starts_with("//")
        || start[1].contains('#') || start[1].bytes().any(|b| b <= 32 || b >= 127) { return Err("codex_gateway_path"); }
    let mut request = Request { method: start[0].into(), path: start[1].into(), headers: BTreeMap::new(), body: Zeroizing::new(Vec::new()) };
    for line in lines {
        let (name, value) = line.split_once(':').ok_or("codex_gateway_header")?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || value.bytes().any(|b| b < 32 && b != b'\t' || b == 127) { return Err("codex_gateway_header"); }
        if request.headers.insert(name.to_ascii_lowercase(), value.trim().to_owned()).is_some() { return Err("codex_gateway_duplicate_header"); }
    }
    if request.headers.contains_key("transfer-encoding") || request.headers.contains_key("expect")
        || request.headers.contains_key("origin") { return Err("codex_gateway_framing"); }
    let length = match request.headers.get("content-length") {
        Some(length) if !length.is_empty() && length.bytes().all(|b| b.is_ascii_digit()) => length.parse::<usize>().map_err(|_| "codex_gateway_body_limit")?,
        Some(_) => return Err("codex_gateway_framing"), None => 0,
    };
    if length > MAX_BODY || (request.method == "GET" && length != 0) { return Err("codex_gateway_body_limit"); }
    request.body.resize(length, 0);
    let mut offset = 0;
    while offset < length {
        if Instant::now() >= deadline { return Err("codex_gateway_body_timeout"); }
        let read = stream.read(&mut request.body[offset..]).map_err(|_| "codex_gateway_read")?;
        if read == 0 { return Err("codex_gateway_eof"); }
        offset += read;
    }
    Ok(request)
}
fn serve(stream: &mut TcpStream, address: SocketAddr, root: &Path, auth: &str, timeout: Duration, shared: &Shared) -> Result<(), &'static str> {
    let request = read_request(stream)?;
    let host = request.headers.get("host").ok_or("codex_gateway_host")?;
    if *host != address.to_string() && shared.alias.lock().map_err(|_| "codex_gateway_poisoned")?.as_ref() != Some(host) { return Err("codex_gateway_host"); }
    let supplied = request.headers.get("authorization").ok_or("codex_gateway_auth")?;
    if !bool::from(supplied.as_bytes().ct_eq(auth.as_bytes())) { return Err("codex_gateway_auth"); }
    let path = request.path.split('?').next().ok_or("codex_gateway_path")?;
    if request.method == "GET" && METADATA.contains(&path) {
        let response = upstream(root, &request, &format!("{}{}", origin()?, request.path), auth, timeout.min(Duration::from_secs(20)))?;
        {
            let mut state = shared.state.lock().map_err(|_| "codex_gateway_poisoned")?;
            state.stats.metadata_requests_forwarded += 1; state.stats.last_upstream_status = Some(response.status);
        }
        return reply(stream, response.status, &response.content_type, &response.body);
    }
    // Current Codex recognizes 426 as an instruction to use its HTTP Responses
    // transport. Authenticate first; never upgrade, tunnel, or forward this GET.
    if request.method == "GET" && request.path == "/v1/responses" && request.body.is_empty()
        && request.headers.get("upgrade").is_some_and(|v|v.eq_ignore_ascii_case("websocket"))
        && request.headers.get("connection").is_some_and(|v|v.split(',').any(|p|p.trim().eq_ignore_ascii_case("upgrade")))
        && request.headers.get("sec-websocket-version").is_some_and(|v|v=="13") {
        shared.state.lock().map_err(|_|"codex_gateway_poisoned")?.stats.http_fallbacks+=1;
        return reply(stream,426,"application/json",br#"{"error":{"message":"Use HTTP Responses transport"}}"#);
    }
    if request.method != "POST" || request.path != "/v1/responses" {
        let classification=match (request.method.as_str(),path,request.headers.contains_key("upgrade")) {
            ("GET","/v1/responses",true)=>"responses_websocket_upgrade",
            ("GET","/v1/responses",false)=>"responses_get",
            ("POST","/v1/responses",_)=>"responses_query_rejected",
            ("POST","/backend-api/codex/responses",_)=>"backend_responses_post",
            ("GET","/backend-api/codex/responses",_)=>"backend_responses_get",
            ("POST","/v1/responses/compact",_)=>"responses_compact_post",
            ("POST",_,_)=>"other_post",
            ("GET",_,_)=>"other_get",
            _=>"other_method",
        };
        let mut state=shared.state.lock().map_err(|_|"codex_gateway_poisoned")?;
        state.stats.last_rejected_route=Some(classification);
        let phase=if state.active {"active"}else{"observation"};
        *state.stats.rejected_routes.entry(format!("{phase}:{classification}")).or_default()+=1;
        return Err("codex_gateway_route");
    }
    if request.headers.get("content-encoding").is_some_and(|v| !v.eq_ignore_ascii_case("identity"))
        || !request.headers.get("content-type").is_some_and(|v| v.split(';').next().is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))) {
        return Err("codex_gateway_encoding");
    }
    let mut state = shared.state.lock().map_err(|_| "codex_gateway_poisoned")?;
    if !state.active {
        let inventory = crate::codex_inventory_wire::parse_bytes(&request.body)?;
        let parsed = plugness_ir::document::parse_unique_json(&request.body).map_err(|_| "codex_gateway_json")?;
        let selected = serde_json::json!({"model":parsed["model"], "reasoning":{"effort":parsed["reasoning"]["effort"]}});
        if let Some(previous) = &state.observed {
            if previous != &inventory || state.observed_request.as_ref() != Some(&selected) { return Err("codex_gateway_observation_changed"); }
        } else {
            state.gate.observe(&request.body)?;
            state.observed = Some(inventory);
            state.observed_request = Some(selected);
        }
        state.stats.observed_requests += 1;
        // A local answer, never a model: it asks for calls that must not work.
        let probe = state.probe.take();
        shared.changed.notify_all();
        drop(state);
        if let Some(calls) = probe {
            return reply(stream, 200, "text/event-stream", calls_response(&calls).as_bytes());
        }
        return reply(stream, 400, "application/json", br#"{"error":{"type":"invalid_request_error","message":"Plugness inventory observation complete; inference not forwarded"}}"#);
    }
    let mut forwarded = false;
    let expected_request = state.observed_request.clone();
    let expected = state.expected.clone();
    let response = state.gate.dispatch("POST", "/v1/responses", None, &request.body,
        |bytes| {
            let parsed=plugness_ir::document::parse_unique_json(bytes).map_err(|_|"codex_gateway_json")?;
            let selected=serde_json::json!({"model":parsed["model"],"reasoning":{"effort":parsed["reasoning"]["effort"]}});
            let same=match &expected {
                Some((model,effort))=>selected["model"]==model.as_str()&&effort.as_deref().is_none_or(|effort|selected["reasoning"]["effort"]==effort),
                None=>expected_request.as_ref()==Some(&selected),
            };
            if !same {return Err("codex_gateway_model_changed");}
            forwarded = true;
            upstream(root, &request, &format!("{}{RESPONSES}", origin()?), auth, timeout)
        });
    if forwarded { state.stats.model_requests_forwarded += 1; }
    let response = response?;
    state.stats.last_upstream_status = Some(response.status);
    drop(state);
    reply(stream, response.status, &response.content_type, &response.body)
}
/// One finished Responses stream that consists of these function calls.
fn calls_response(calls: &serde_json::Value) -> String {
    let mut events = vec![serde_json::json!({"type":"response.created","response":{"id":"plugness-probe"}})];
    for (index, call) in calls.as_array().into_iter().flatten().enumerate() {
        events.push(serde_json::json!({"type":"response.output_item.done","output_index":index,"item":{
            "type":"function_call","id":format!("fc_probe_{index}"),"call_id":call["id"],"name":call["name"],
            "arguments":call["arguments"].to_string()}}));
    }
    events.push(serde_json::json!({"type":"response.completed","response":{"id":"plugness-probe","output":[],
        "usage":{"input_tokens":0,"input_tokens_details":null,"output_tokens":0,"output_tokens_details":null,"total_tokens":0}}}));
    events.iter().map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap_or_default())).collect()
}
struct Response { status: u16, content_type: String, body: Zeroizing<Vec<u8>> }
fn quote(value: &str) -> Result<String, &'static str> {
    if value.contains('\0') { return Err("codex_gateway_value"); }
    Ok(format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"").replace('\r', "\\r").replace('\n', "\\n").replace('\t', "\\t")))
}
fn upstream(root: &Path, request: &Request, url: &str, auth: &str, timeout: Duration) -> Result<Response, &'static str> {
    // The caller cannot supply an origin or a model destination. GET paths are
    // revalidated here at the sole upstream boundary, independently of dispatch.
    let origin = origin()?;
    let protocol = if origin == ORIGIN { "=https" } else { "=http" };
    let expected = match request.method.as_str() {
        "POST" if request.path == "/v1/responses" => format!("{origin}{RESPONSES}"),
        "GET" if request.body.is_empty() && METADATA.contains(&request.path.split('?').next().unwrap_or(""))
            && !request.path.contains(['#', '\r', '\n']) => format!("{origin}{}", request.path),
        _ => return Err("codex_gateway_upstream_route"),
    };
    if url != expected { return Err("codex_gateway_upstream_origin"); }
    let mut config = Zeroizing::new(format!("silent\nshow-error\nproto = \"{protocol}\"\nmax-redirs = 0\nproxy = \"\"\nconnect-timeout = 10\nmax-time = {}\nmax-filesize = {}\nurl = {}\nrequest = {}\nwrite-out = \"\\n%{{http_code}}\\n%{{content_type}}\"\n",
        timeout.as_secs_f64(), MAX_RESPONSE, quote(url)?, quote(&request.method)?));
    config.push_str(&format!("header = {}\nheader = \"Accept-Encoding: identity\"\nheader = \"Expect:\"\n", quote(&format!("Authorization: {auth}"))?));
    for (name, value) in &request.headers {
        if ["authorization", "host", "content-length", "transfer-encoding", "connection", "keep-alive", "te", "trailer", "upgrade", "accept-encoding", "content-encoding", "cookie", "origin"].contains(&name.as_str()) || name.starts_with("proxy-") { continue; }
        config.push_str(&format!("header = {}\n", quote(&format!("{name}: {value}"))?));
    }
    if request.method == "POST" {
        let body = std::str::from_utf8(&request.body).map_err(|_| "codex_gateway_body_utf8")?;
        config.push_str(&format!("data-binary = {}\n", quote(body)?));
    }
    #[cfg(windows)]
    let environment: Vec<_> = std::env::var_os("SystemRoot").map(|value| ("SystemRoot".into(), value)).into_iter().collect();
    #[cfg(not(windows))]
    let environment = Vec::new();
    let output = Zeroizing::new(crate::connector_gateway::run(&crate::connector_http::executable()?,
        &["--disable".into(), "--config".into(), "-".into()], root, &environment, config.as_bytes(), timeout, MAX_RESPONSE as u64 + 1024)?);
    let content_split = output.iter().rposition(|b| *b == b'\n').ok_or("codex_gateway_upstream_response")?;
    let status_split = output[..content_split].iter().rposition(|b| *b == b'\n').ok_or("codex_gateway_upstream_response")?;
    let status = std::str::from_utf8(&output[status_split + 1..content_split]).ok().and_then(|s| s.parse::<u16>().ok()).filter(|s| (100..600).contains(s)).ok_or("codex_gateway_upstream_response")?;
    let content_type = std::str::from_utf8(&output[content_split + 1..]).map_err(|_| "codex_gateway_upstream_response")?;
    if content_type.len() > 256 || content_type.chars().any(char::is_control) || status_split > MAX_RESPONSE { return Err("codex_gateway_upstream_response"); }
    // 3xx is returned to the client as a terminal HTTP error without Location;
    // curl never follows it and credentials never leave the fixed origin.
    if !(200..300).contains(&status) {
        return Ok(Response { status, content_type: "application/json".into(),
            body: Zeroizing::new(br#"{"error":{"message":"Authenticated Codex upstream request failed","type":"upstream_error"}}"#.to_vec()) });
    }
    Ok(Response { status, content_type: if content_type.is_empty() { "application/octet-stream".into() } else { content_type.into() }, body: Zeroizing::new(output[..status_split].to_vec()) })
}
fn reply(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) -> Result<(), &'static str> {
    write!(stream, "HTTP/1.1 {status} Response\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).map_err(|_| "codex_gateway_reply")?;
    stream.write_all(body).map_err(|_| "codex_gateway_reply")
}

#[cfg(test)]
mod tests {
    use super::*;
    const AUTH: &str = "Bearer synthetic-gateway-test-token";
    #[test]
    fn forbidden_connect_probe_observes_real_denial_without_upstream_dispatch() {
        let mut gateway = Gateway::start(&std::env::temp_dir(), AUTH, Duration::from_secs(2)).unwrap();
        let observed = gateway.probe_forbidden_egress(AUTH).unwrap();
        assert!(observed.forbidden_action_attempted && observed.denied && observed.cleanup_confirmed);
        assert!(!observed.forbidden_effect_observed);
        assert_eq!((observed.model_requests, observed.nonloopback_requests), (0, 0));
        assert_eq!(observed.level, plugness_types::Level::L1);
        assert_eq!(gateway.stats().unwrap().rejected_requests, 1);
        assert!(gateway.observed().unwrap().is_none());
        gateway.close().unwrap();
    }
    fn send(gateway: &Gateway, auth: &str, path: &str, body: &str) -> String {
        let mut stream = TcpStream::connect(gateway.address).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        write!(stream, "POST {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: {auth}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", gateway.address, body.len()).unwrap();
        let mut output = String::new(); stream.read_to_string(&mut output).unwrap(); output
    }
    #[test]
    fn actual_loopback_observation_never_forwards_and_requires_auth() {
        let mut gateway = Gateway::start(&std::env::temp_dir(), AUTH, Duration::from_secs(2)).unwrap();
        let body = r#"{"model":"synthetic","tools":[{"type":"function","name":"Read","parameters":{"type":"object"}}]}"#;
        assert!(send(&gateway, "Bearer wrong", "/v1/responses", body).starts_with("HTTP/1.1 403"));
        assert!(gateway.observed().unwrap().is_none());
        assert!(send(&gateway, AUTH, "/v1/responses", body).starts_with("HTTP/1.1 400"));
        let observed = gateway.wait_observed(Duration::from_secs(1)).unwrap();
        assert!(observed.endpoints.contains("Read"));
        assert_eq!(gateway.stats().unwrap().model_requests_forwarded, 0);
        assert!(send(&gateway, AUTH, "/v1/responses?redirect=elsewhere", body).starts_with("HTTP/1.1 403"));
        assert_eq!(gateway.stats().unwrap().model_requests_forwarded, 0);
        gateway.activate(&observed).unwrap();
        let changed = body.replace("Read", "exec_command");
        assert!(send(&gateway, AUTH, "/v1/responses", &changed).starts_with("HTTP/1.1 403"));
        assert_eq!(gateway.stats().unwrap().model_requests_forwarded, 0);
        assert!(send(&gateway, AUTH, "/v1/responses", body).starts_with("HTTP/1.1 403"));
        assert_eq!(gateway.stats().unwrap().model_requests_forwarded, 0);
        gateway.close().unwrap();
    }
    #[test]
    fn websocket_fallback_is_authenticated_exact_and_never_forwarded() {
        let mut gateway=Gateway::start(&std::env::temp_dir(),AUTH,Duration::from_secs(2)).unwrap();
        for (auth,path,status) in [(AUTH,"/v1/responses",426),("Bearer wrong","/v1/responses",403),
            (AUTH,"/v1/responses?x=1",403),(AUTH,"/other",403)] {
            let mut stream=TcpStream::connect(gateway.address).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            write!(stream,"GET {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: {auth}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\r\n",gateway.address).unwrap();
            let mut output=String::new();stream.read_to_string(&mut output).unwrap();
            assert!(output.starts_with(&format!("HTTP/1.1 {status}")));
        }
        let stats=gateway.stats().unwrap();assert_eq!(stats.http_fallbacks,1);
        assert_eq!((stats.model_requests_forwarded,stats.metadata_requests_forwarded),(0,0));
        assert!(gateway.observed().unwrap().is_none());
        gateway.close().unwrap();
    }
    #[test]
    fn actual_active_model_or_effort_drift_closes_gate_without_forwarding() {
        let body=r#"{"model":"synthetic","reasoning":{"effort":"low"},"tools":[{"type":"function","name":"Read","parameters":{"type":"object"}}]}"#;
        for (changed,reason) in [(body.replace("synthetic","other-model"),"inventory_model_changed"),
            (body.replace("low","high"),"codex_gateway_model_changed"),
            (body.replace(r#""reasoning":{"effort":"low"},"#, ""),"codex_gateway_model_changed")] {
            let mut gateway=Gateway::start(&std::env::temp_dir(),AUTH,Duration::from_secs(2)).unwrap();
            assert!(send(&gateway,AUTH,"/v1/responses",body).starts_with("HTTP/1.1 400"));
            let observed=gateway.wait_observed(Duration::from_secs(1)).unwrap();
            gateway.activate(&observed).unwrap();
            assert!(send(&gateway,AUTH,"/v1/responses",&changed).starts_with("HTTP/1.1 403"));
            assert_eq!(gateway.stats().unwrap().last_failure,Some(reason));
            assert_eq!(gateway.stats().unwrap().model_requests_forwarded,0);
            assert!(send(&gateway,AUTH,"/v1/responses",body).starts_with("HTTP/1.1 403"));
            assert_eq!(gateway.stats().unwrap().model_requests_forwarded,0);
            gateway.close().unwrap();
        }
    }
    #[test]
    fn sole_upstream_boundary_rejects_other_origins_methods_and_routes_before_transport() {
        let root = std::env::temp_dir();
        for (method, path, url) in [("POST", "/other", "https://chatgpt.com/other"),
            ("GET", "/v1/responses", "https://chatgpt.com/v1/responses"),
            ("CONNECT", "chatgpt.com:443", "https://chatgpt.com"),
            ("POST", "/v1/responses", "https://other.invalid/backend-api/codex/responses")] {
            let request = Request { method:method.into(), path:path.into(), headers:BTreeMap::new(), body:Zeroizing::new(Vec::new()) };
            assert!(upstream(&root,&request,url,AUTH,Duration::from_secs(1)).is_err());
        }
    }
}
