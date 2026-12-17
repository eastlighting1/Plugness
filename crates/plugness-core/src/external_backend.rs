//! `Project.backends.<kind>.extension`: an adapter of the project that runs as
//! a child process and speaks JSON-RPC 2.0, one message per line.
//!
//! An adapter is used only while `plugness backend test` has passed for its
//! current code. One process serves one adapter and is started again when it
//! ended; a call that failed is never repeated here.
use crate::{
    backend::{self, Adapter, Error, Timeouts},
    backend_process::{Process, Startup},
    extension_runtime::Declaration,
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
/// Backend key, interface and the operations the core may call. `scanner` and
/// `classifier` are Extension types of their own and do not appear here.
pub const KINDS: [(&str, &str, &[&str]); 10] = [
    (
        "ledger",
        "LedgerStore",
        &[
            "task.create",
            "task.get",
            "task.list",
            "task.transition",
            "task.claim",
            "lease.extend",
            "lease.expire",
            "attempt.create",
            "attempt.update",
            "attempt.list",
            "handle.get",
            "handle.cas",
            "contract.advance",
            "epoch.bump",
        ],
    ),
    (
        "queue",
        "QueueStore",
        &["enqueue", "receive", "ack", "nack", "dead_letter", "dead_list", "length"],
    ),
    ("trail", "TrailStore", &["append", "head", "read", "query", "redact"]),
    ("artifact", "ArtifactStore", &["put", "get", "stat", "list", "delete"]),
    ("cache", "CacheStore", &["get", "put", "purge", "stats"]),
    ("secret", "SecretStore", &["get", "list", "exists"]),
    ("index", "IndexStore", &["build", "search", "versions", "drop"]),
    ("metrics", "MetricsSink", &["emit", "flush", "recent"]),
    ("notifier", "Notifier", &["notify"]),
    ("live", "LiveStore", &["read", "write", "revision", "history_read", "recover"]),
];
/// Where an adapter keeps its data while the conformance suite runs.
pub const SCRATCH: &str = "PLUGNESS_BACKEND_SCRATCH";

pub fn kind_of(interface: &str) -> Option<&'static str> {
    KINDS.iter().find(|k| k.1 == interface).map(|k| k.0)
}
fn entry(kind: &str) -> Result<&'static (&'static str, &'static str, &'static [&'static str]), &'static str> {
    KINDS.iter().find(|k| k.0 == kind).ok_or("backend_kind")
}
pub fn project(document: &Value) -> Option<&Value> {
    document["resources"]
        .as_array()?
        .iter()
        .find(|r| r["kind"] == "Project")
        .map(|r| &r["spec"])
}
/// The Extension that replaces this backend, if the Project names one.
pub fn configured<'a>(document: &'a Value, kind: &str) -> Option<&'a str> {
    project(document)?["backends"][kind]["extension"].as_str()
}
fn adopted() -> &'static Mutex<HashMap<PathBuf, Arc<Value>>> {
    static ADOPTED: OnceLock<Mutex<HashMap<PathBuf, Arc<Value>>>> = OnceLock::new();
    ADOPTED.get_or_init(Default::default)
}
fn same(root: &Path) -> PathBuf {
    crate::agent_auth::native_path(&root.canonicalize().unwrap_or_else(|_| root.to_owned()))
        .to_owned()
}
/// A run works with the configuration it was started with, which does not have
/// to be the activated one.
pub fn adopt(root: &Path, document: &Value) {
    if let Ok(mut adopted) = adopted().lock() {
        adopted.insert(same(root), Arc::new(document.clone()));
    }
}
/// The configuration in force for this project root in this process.
pub fn active(root: &Path) -> Option<Arc<Value>> {
    if let Some(document) = adopted().lock().ok()?.get(&same(root)) {
        return Some(document.clone());
    }
    type Entry = (String, Arc<Value>);
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Entry>>> = OnceLock::new();
    let digest = crate::active_reference::read(root).ok().flatten()?;
    let cache = CACHE.get_or_init(Default::default);
    if let Some((known, document)) = cache.lock().ok()?.get(root) {
        if known == digest.as_str() {
            return Some(document.clone());
        }
    }
    let document = Arc::new(crate::snapshot_store::load_artifacts(root, &digest).ok()?);
    cache
        .lock()
        .ok()?
        .insert(root.to_owned(), (digest.as_str().to_owned(), document.clone()));
    Some(document)
}
/// Replace `secret://name` strings in the options. Only the adapter receives
/// them, over its private input.
fn options(root: &Path, document: &Value, kind: &str) -> Result<Value, &'static str> {
    fn walk(
        value: &mut Value,
        read: &mut dyn FnMut(&str) -> Result<zeroize::Zeroizing<String>, &'static str>,
    ) -> Result<(), &'static str> {
        match value {
            Value::String(text) => {
                if let Some(name) = text.strip_prefix("secret://") {
                    let secret = read(name)?;
                    *text = secret.to_string();
                }
            }
            Value::Array(items) => {
                for item in items {
                    walk(item, read)?;
                }
            }
            Value::Object(fields) => {
                for item in fields.values_mut() {
                    walk(item, read)?;
                }
            }
            _ => (),
        }
        Ok(())
    }
    let project = project(document).ok_or("project_missing")?;
    let mut value = project["backends"][kind]["options"].clone();
    if value.is_null() {
        value = json!({});
    }
    walk(&mut value, &mut |name| {
        // The secret store cannot be the source of its own credentials.
        if kind == "secret" {
            crate::credential_broker::environment_value(name)
        } else {
            crate::credential_broker::read_one(root, document, name)
        }
    })?;
    Ok(value)
}
fn declaration(root: &Path, document: &Value, name: &str) -> Result<(Declaration, Duration), &'static str> {
    let resource = document["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["kind"] == "Extension" && r["name"] == name)
        .ok_or("adapter_not_declared")?;
    let startup = resource["spec"]["startup_timeout"]
        .as_str()
        .and_then(|v| v.parse::<plugness_types::Duration>().ok())
        .map_or(Duration::from_secs(5), |v| Duration::from_millis(v.as_millis()));
    let declaration = Declaration::load(root, resource)?;
    if declaration.kind != "backend" {
        return Err("extension_type");
    }
    Ok((declaration, startup))
}
/// The code hash that a conformance receipt has to name.
pub fn code_hash(root: &Path, document: &Value, name: &str) -> Result<String, &'static str> {
    Ok(format!("sha256:{}", declaration(root, document, name)?.0.hash))
}
/// Start the adapter without asking for a receipt. For the conformance suite,
/// which passes its scratch directory, and for `open`.
pub fn spawn(
    root: &Path,
    document: &Value,
    kind: &str,
    name: &str,
    scratch: Option<&Path>,
) -> Result<Process, &'static str> {
    start(root, document, kind, name, scratch, 1)
}
/// The suite checks that another protocol version prevents loading.
pub(crate) fn spawn_protocol(
    root: &Path,
    document: &Value,
    kind: &str,
    name: &str,
    scratch: &Path,
    protocol: u64,
) -> Result<Process, &'static str> {
    start(root, document, kind, name, Some(scratch), protocol)
}
fn start(
    root: &Path,
    document: &Value,
    kind: &str,
    name: &str,
    scratch: Option<&Path>,
    protocol: u64,
) -> Result<Process, &'static str> {
    let (_, interface, operations) = entry(kind)?;
    let (declaration, startup) = declaration(root, document, name)?;
    let mut environment = crate::extension_runtime::base_environment();
    for key in &declaration.env {
        if let Some(value) = std::env::var_os(key) {
            environment.push((key.into(), value));
        }
    }
    if let Some(scratch) = scratch {
        environment.push((
            SCRATCH.into(),
            crate::agent_auth::native_path(scratch).as_os_str().to_owned(),
        ));
    }
    let root = root.canonicalize().map_err(|_| "extension_root")?;
    let program = crate::extension_runtime::program(&declaration.argv[0], &root)?;
    let arguments: Vec<OsString> = declaration.argv[1..].to_vec();
    Process::start(
        &program,
        &arguments,
        crate::agent_auth::native_path(&root),
        &environment,
        interface,
        operations,
        Timeouts::default(),
        Startup {
            timeout: startup,
            options: options(&root, document, kind)?,
            scratch: scratch.is_some(),
            protocol,
        },
    )
    .map_err(|error| match error.reason {
        "invalid_argument" => "backend_handshake",
        reason => reason,
    })
}
type Slot = Arc<Mutex<Option<Process>>>;
fn slot(key: String) -> Option<Slot> {
    static POOL: OnceLock<Mutex<HashMap<String, Slot>>> = OnceLock::new();
    let mut pool = POOL.get_or_init(Default::default).lock().ok()?;
    Some(pool.entry(key).or_default().clone())
}
fn fixed(reason: &'static str) -> Error {
    Error {
        code: -32000,
        reason,
    }
}
/// One call to the adapter that the Project names for `kind`.
pub fn call(
    root: &Path,
    document: &Value,
    kind: &str,
    operation: &str,
    domain: &DomainId,
    params: &Value,
) -> backend::Result {
    let name = configured(document, kind).ok_or(fixed("adapter_not_declared"))?;
    let (_, interface, _) = entry(kind).map_err(fixed)?;
    let resource = document["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["kind"] == "Extension" && r["name"] == name)
        .ok_or(fixed("adapter_not_declared"))?;
    let options = project(document).map(|p| &p["backends"][kind]["options"]);
    let key = json!([root, kind, name, resource["spec"], options]).to_string();
    let slot = slot(key).ok_or(fixed("backend_unavailable"))?;
    let mut held = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if held.as_ref().is_none_or(Process::is_closed) {
        *held = None;
        let hash = code_hash(root, document, name).map_err(fixed)?;
        crate::backend_admission::admitted(root, name, interface, &hash).map_err(fixed)?;
        *held = Some(spawn(root, document, kind, name, None).map_err(fixed)?);
    }
    let process = held.as_mut().ok_or(fixed("backend_unavailable"))?;
    let mut params = params.clone();
    params["domain"] = json!(domain.as_str());
    backend::dispatch(process, &format!("{interface}.{operation}"), &params)
}
/// The bytes of an ArtifactStore answer: `content` or `content_base64`.
pub fn content(answer: &Value) -> Option<Vec<u8>> {
    if let Some(text) = answer["content"].as_str() {
        return Some(text.as_bytes().to_vec());
    }
    let text = answer["content_base64"].as_str()?.trim_end_matches('=');
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut word, mut bits) = (0u32, 0);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        word = (word << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((word >> bits) as u8);
            word &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}
/// ArtifactStore.put. Binary and large content is handed over as a private
/// file that exists only for the duration of the call.
pub fn put_artifact(
    root: &Path,
    document: &Value,
    domain: &DomainId,
    key: &str,
    bytes: &[u8],
    media_type: &str,
    now: i64,
) -> Result<(), &'static str> {
    let sha = plugness_ir::canonical::sha256_hex(bytes);
    let mut params = json!({"key":key,"sha256":sha,"media_type":media_type,"now":now});
    let text = (bytes.len() <= 1024 * 1024)
        .then(|| std::str::from_utf8(bytes).ok())
        .flatten();
    struct Upload(PathBuf);
    impl Drop for Upload {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _upload = if let Some(text) = text {
        params["content"] = json!(text);
        None
    } else {
        let directory = crate::private_state::directory(root, ".plugness/state/uploads")
            .map_err(|_| "artifact_upload")?;
        let mut entropy = [0u8; 16];
        getrandom::fill(&mut entropy).map_err(|_| "artifact_upload")?;
        let path = directory.join(plugness_ir::canonical::sha256_hex(&entropy));
        crate::private_state::write(&path, bytes, false).map_err(|_| "artifact_upload")?;
        params["content_ref"] = json!(crate::agent_auth::native_path(&path));
        Some(Upload(path))
    };
    let answer = call(root, document, "artifact", "put", domain, &params).map_err(|e| e.reason)?;
    if answer["key"] != key || answer["sha256"] != sha || answer["size"] != bytes.len() {
        return Err("integrity_error");
    }
    Ok(())
}
/// A cache adapter: a child process, or a callback of the library owner.
pub fn cache(root: &Path, document: &Value) -> Result<Box<dyn Adapter>, &'static str> {
    let name = configured(document, "cache").ok_or("adapter_not_declared")?;
    if crate::callback_registry::backend_registration(root, name).is_some() {
        return crate::library_backend::load(root, name);
    }
    Ok(Box::new(Remote::new(root, document, "cache")?))
}
/// Every configured adapter must be usable before a session or daemon starts.
/// The reason names what the operator has to do.
pub fn ready(root: &Path, document: &Value) -> Result<(), String> {
    for (kind, interface, _) in KINDS {
        let Some(name) = configured(document, kind) else {
            continue;
        };
        // An in-process callback of a library owner is admitted by its owner.
        if kind == "cache" && crate::callback_registry::backend_admitted(root, name) {
            continue;
        }
        let hash = code_hash(root, document, name)
            .map_err(|reason| format!("backend {kind}: extension \"{name}\": {reason}"))?;
        crate::backend_admission::admitted(root, name, interface, &hash).map_err(|reason| {
            format!("backend {kind}: {reason}: run `plugness backend test {name}` first")
        })?;
    }
    Ok(())
}
/// CacheStore and other interfaces that a caller drives through `Adapter`.
pub struct Remote {
    root: PathBuf,
    document: Arc<Value>,
    kind: &'static str,
    interface: &'static str,
    operations: &'static [&'static str],
}
impl Remote {
    pub fn new(root: &Path, document: &Value, kind: &str) -> Result<Self, &'static str> {
        let (kind, interface, operations) = entry(kind)?;
        configured(document, kind).ok_or("adapter_not_declared")?;
        Ok(Self {
            root: root.to_owned(),
            document: Arc::new(document.clone()),
            kind,
            interface,
            operations,
        })
    }
}
impl Adapter for Remote {
    fn interface(&self) -> &'static str {
        self.interface
    }
    fn name(&self) -> &'static str {
        "extension"
    }
    fn operations(&self) -> &'static [&'static str] {
        self.operations
    }
    fn call(
        &mut self,
        domain: &DomainId,
        operation: &str,
        params: &Value,
        _: std::time::Instant,
    ) -> backend::Result {
        call(&self.root, &self.document, self.kind, operation, domain, params)
    }
}
/// `Project.backends.secret`: one value per call, so a rotated value is used
/// by the next call.
pub struct Secrets {
    root: PathBuf,
    document: Arc<Value>,
    domain: DomainId,
    names: Vec<String>,
}
impl Secrets {
    pub fn new(root: &Path, document: &Value, names: Vec<String>) -> Result<Self, &'static str> {
        let domain = project(document)
            .and_then(|p| p["domains"][0]["id"].as_str())
            .unwrap_or("default")
            .parse()
            .map_err(|_| "invalid_domain")?;
        Ok(Self {
            root: root.to_owned(),
            document: Arc::new(document.clone()),
            domain,
            names,
        })
    }
}
impl crate::credential_broker::SecretStore for Secrets {
    fn get(&mut self, name: &str) -> Result<zeroize::Zeroizing<String>, &'static str> {
        if !self.names.iter().any(|known| known == name) {
            return Err("secret_unavailable");
        }
        // Claude's MCP child asks the process that owns the session instead.
        if let Some(value) = crate::claude_credentials::fetch(name) {
            return value;
        }
        let answer = call(
            &self.root,
            &self.document,
            "secret",
            "get",
            &self.domain,
            &json!({"name":name}),
        )
        .map_err(|_| "secret_unavailable")?;
        answer["value"]
            .as_str()
            .filter(|v| !v.is_empty() && v.len() <= 65536)
            .map(|v| zeroize::Zeroizing::new(v.to_owned()))
            .ok_or("secret_unavailable")
    }
    fn list(&self) -> Result<Vec<String>, &'static str> {
        Ok(self.names.clone())
    }
}
