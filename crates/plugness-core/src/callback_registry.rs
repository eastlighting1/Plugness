//! Ephemeral callbacks live in the library process. Only an authenticated owner
//! can register them; a separate authenticated pump carries bounded JSON jobs.
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, mpsc},
    time::Duration,
};
type Function = std::sync::Arc<dyn Fn(Value) -> Value + Send + Sync + 'static>;
struct Entry {
    admitted: bool,
    callback: Option<Function>,
    root: PathBuf,
    owner: String,
    name: String,
    kind: String,
    queue: VecDeque<u64>,
}
struct Job {
    ticket: String,
    request: Value,
    reply: mpsc::SyncSender<Value>,
}
#[derive(Default)]
struct State {
    entries: BTreeMap<String, Entry>,
    jobs: BTreeMap<u64, Job>,
    sequence: u64,
}
fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Default::default)
}
pub(crate) fn remove_owner(owner: &str) {
    if let Ok(mut s) = state().lock() {
        let tickets = s
            .entries
            .iter()
            .filter(|(_, e)| e.owner == owner)
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>();
        for t in tickets {
            s.entries.remove(&t);
            s.jobs.retain(|_, j| j.ticket != t);
        }
    }
}
pub(crate) fn dispatch(
    root: &Path,
    owner: &str,
    method: &str,
    p: &Value,
) -> Result<Value, plugness_ir::ipc_wire::RpcError> {
    use crate::service_api::{ok, protocol, strict, text};
    let root = root
        .canonicalize()
        .map_err(|_| protocol(-32603, "project_unavailable"))?;
    let mut s = state()
        .lock()
        .map_err(|_| protocol(-32603, "callback_unavailable"))?;
    match method {
        "library.callback.register" => {
            strict(p, &["name", "kind"], &["name", "kind"])?;
            let name = text(p, "name")?;
            name.parse::<plugness_types::Name>()
                .map_err(|_| protocol(-32602, "invalid_params"))?;
            let kind = text(p, "kind")?;
            if !matches!(kind, "rule" | "scanner" | "classifier" | "backend") {
                return Err(protocol(-32602, "invalid_params"));
            }
            if s.entries.len() >= 64 || s.entries.values().any(|e| e.root == root && e.name == name)
            {
                return Err(protocol(-32602, "callback_conflict"));
            }
            let mut raw = [0u8; 32];
            getrandom::fill(&mut raw).map_err(|_| protocol(-32603, "random_unavailable"))?;
            let ticket = plugness_ir::canonical::sha256_hex(&raw);
            s.entries.insert(
                ticket.clone(),
                Entry {
                    callback: None,
                    admitted: false,
                    root,
                    owner: owner.into(),
                    name: name.into(),
                    kind: kind.into(),
                    queue: VecDeque::new(),
                },
            );
            Ok(ok(json!({"registration":ticket})))
        }
        "library.callback.next" => {
            strict(p, &["registration"], &["registration"])?;
            let ticket = text(p, "registration")?;
            let e = s
                .entries
                .get_mut(ticket)
                .filter(|e| e.root == root)
                .ok_or_else(|| protocol(-32013, "callback_forbidden"))?;
            let id = e.queue.pop_front();
            Ok(ok(id
                .and_then(|id| {
                    s.jobs
                        .get(&id)
                        .map(|j| json!({"id":id,"request":j.request}))
                })
                .unwrap_or(Value::Null)))
        }
        "library.callback.complete" => {
            strict(
                p,
                &["registration", "id", "response"],
                &["registration", "id", "response"],
            )?;
            let ticket = text(p, "registration")?;
            s.entries
                .get(ticket)
                .filter(|e| e.root == root)
                .ok_or_else(|| protocol(-32013, "callback_forbidden"))?;
            let id = p["id"]
                .as_u64()
                .ok_or_else(|| protocol(-32602, "invalid_params"))?;
            if serde_json::to_vec(&p["response"])
                .map_err(|_| protocol(-32602, "invalid_params"))?
                .len()
                > 1024 * 1024
            {
                return Err(protocol(-32602, "callback_response_too_large"));
            }
            let owned = s.jobs.get(&id).is_some_and(|j| j.ticket == ticket);
            let accepted = owned
                && s.jobs
                    .remove(&id)
                    .is_some_and(|j| j.reply.try_send(p["response"].clone()).is_ok());
            Ok(ok(json!({"accepted":accepted})))
        }
        "library.callback.unregister" => {
            strict(p, &["registration"], &["registration"])?;
            let ticket = text(p, "registration")?;
            if !s
                .entries
                .get(ticket)
                .is_some_and(|e| e.root == root && e.owner == owner)
            {
                return Err(protocol(-32013, "callback_forbidden"));
            }
            s.entries.remove(ticket);
            s.jobs.retain(|_, j| j.ticket != ticket);
            Ok(ok(json!({"removed":true})))
        }
        _ => Err(protocol(-32601, "method_not_found")),
    }
}
pub fn invoke(
    root: &Path,
    name: &str,
    kind: &str,
    request: Value,
    timeout: Duration,
) -> Option<Result<Value, &'static str>> {
    let root = root.canonicalize().ok()?;
    let mut s = state().lock().ok()?;
    let ticket = s
        .entries
        .iter()
        .find(|(_, e)| e.root == root && e.name == name)
        .map(|(t, _)| t.clone())?;
    if kind == "backend" && request["registration"].as_str() != Some(ticket.as_str()) {
        return Some(Err("backend_registration_changed"));
    }
    if s.entries[&ticket].kind != kind {
        return Some(Err("extension_type"));
    }
    if let Some(callback) = s.entries[&ticket].callback.clone() {
        drop(s);
        return Some(execute_callback(kind, request, timeout, move |p| {
            callback(p)
        }));
    }
    if s.jobs.len() >= 64 {
        return Some(Err("extension_capacity"));
    }
    if serde_json::to_vec(&request).map_or(true, |b| b.len() > 1024 * 1024) {
        return Some(Err("extension_request"));
    }
    s.sequence = s.sequence.checked_add(1)?;
    let id = s.sequence;
    let (send, receive) = mpsc::sync_channel(1);
    s.jobs.insert(
        id,
        Job {
            ticket: ticket.clone(),
            request,
            reply: send,
        },
    );
    s.entries.get_mut(&ticket)?.queue.push_back(id);
    drop(s);
    let result = execute_callback(kind, Value::Null, timeout, move |_| {
        receive.recv().unwrap_or(Value::Null)
    });
    if let Ok(mut s) = state().lock() {
        s.jobs.remove(&id);
        if let Some(e) = s.entries.get_mut(&ticket) {
            e.queue.retain(|n| *n != id);
        }
    }
    Some(result)
}

/// Rust library callback registration. RAII ownership revokes it on drop.
/// Declaration and code pinning are still checked at every production call.
pub struct Registration {
    owner: String,
}
impl Drop for Registration {
    fn drop(&mut self) {
        remove_owner(&self.owner);
    }
}
pub fn register_in_process(
    root: &Path,
    name: &str,
    kind: &str,
    callback: std::sync::Arc<dyn Fn(Value) -> Value + Send + Sync + 'static>,
) -> Result<Registration, &'static str> {
    let mut random = [0u8; 32];
    getrandom::fill(&mut random).map_err(|_| "random_unavailable")?;
    let owner = format!(
        "rust-callback-{}",
        plugness_ir::canonical::sha256_hex(&random)
    );
    let v = dispatch(
        root,
        &owner,
        "library.callback.register",
        &json!({"name":name,"kind":kind}),
    )
    .map_err(|_| "callback_registration_failed")?;
    let ticket = v["data"]["registration"]
        .as_str()
        .ok_or("callback_registration_failed")?;
    let mut s = state().lock().map_err(|_| "callback_unavailable")?;
    s.entries
        .get_mut(ticket)
        .ok_or("callback_unavailable")?
        .callback = Some(callback);
    Ok(Registration { owner })
}

fn execute_callback(
    kind: &str,
    request: Value,
    timeout: Duration,
    function: impl FnOnce(Value) -> Value + Send + 'static,
) -> Result<Value, &'static str> {
    if kind == "backend" {
        crate::extension_runtime::callback_transport(request, timeout, function)
    } else {
        crate::extension_runtime::callback(kind, request, timeout, function)
    }
}
pub(crate) fn backend_admission(
    root: &Path,
    owner: &str,
    ticket: &str,
    passed: bool,
) -> Result<String, &'static str> {
    let root = root.canonicalize().map_err(|_| "project_unavailable")?;
    let mut s = state().lock().map_err(|_| "callback_unavailable")?;
    let e = s
        .entries
        .get_mut(ticket)
        .filter(|e| e.root == root && e.owner == owner && e.kind == "backend")
        .ok_or("callback_forbidden")?;
    e.admitted = passed;
    Ok(e.name.clone())
}
pub(crate) fn backend_admitted(root: &Path, name: &str) -> bool {
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    state().lock().is_ok_and(|s| {
        s.entries
            .values()
            .any(|e| e.root == root && e.name == name && e.kind == "backend" && e.admitted)
    })
}
pub(crate) fn backend_registration(root: &Path, name: &str) -> Option<(String, String)> {
    let root = root.canonicalize().ok()?;
    let s = state().lock().ok()?;
    s.entries
        .iter()
        .find(|(_, e)| e.root == root && e.name == name && e.kind == "backend")
        .map(|(ticket, e)| (e.owner.clone(), ticket.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cross_connection_callback_has_unguessable_capability_timeout_and_revocation() {
        let root = std::env::temp_dir().join(format!("plugness-callback-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let registered = dispatch(
            &root,
            "owner",
            "library.callback.register",
            &json!({"name":"test-rule","kind":"rule"}),
        )
        .ok()
        .unwrap();
        let ticket = registered["data"]["registration"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(ticket.len(), 64);
        assert!(
            dispatch(
                &root,
                "pump",
                "library.callback.next",
                &json!({"registration":"0".repeat(64)})
            )
            .is_err()
        );
        assert!(
            dispatch(
                &root,
                "pump",
                "library.callback.unregister",
                &json!({"registration":ticket})
            )
            .is_err()
        );
        let r = root.clone();
        let worker = std::thread::spawn(move || {
            invoke(
                &r,
                "test-rule",
                "rule",
                json!({"sentinel":42}),
                Duration::from_secs(2),
            )
            .unwrap()
        });
        let job = loop {
            let v = dispatch(
                &root,
                "pump",
                "library.callback.next",
                &json!({"registration":ticket}),
            )
            .ok()
            .unwrap()["data"]
                .clone();
            if !v.is_null() {
                break v;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(job["request"]["sentinel"], 42);
        dispatch(&root,"pump","library.callback.complete",&json!({"registration":ticket,"id":job["id"],"response":{"decision":"allow","reason":"callback"}})).ok().unwrap();
        assert_eq!(worker.join().unwrap().unwrap()["decision"], "allow");
        assert_eq!(
            invoke(
                &root,
                "test-rule",
                "rule",
                json!({}),
                Duration::from_millis(10)
            )
            .unwrap(),
            Err("extension_timeout")
        );
        assert!(
            dispatch(
                &root,
                "pump",
                "library.callback.next",
                &json!({"registration":ticket})
            )
            .ok()
            .unwrap()["data"]
                .is_null()
        );
        remove_owner("owner");
        assert!(
            invoke(
                &root,
                "test-rule",
                "rule",
                json!({}),
                Duration::from_millis(10)
            )
            .is_none()
        );
        std::fs::remove_dir(root).unwrap();
    }
}
