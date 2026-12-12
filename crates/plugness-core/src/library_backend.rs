//! Cache callback adapters are usable only after the actual common/specific suite.
use crate::backend::{self, Adapter, Error};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
fn exchange(
    root: &Path,
    name: &str,
    mut request: Value,
    timeout: Duration,
) -> Result<Value, &'static str> {
    if request.get("registration").is_none() {
        let (_, ticket) = crate::callback_registry::backend_registration(root, name)
            .ok_or("backend_not_registered")?;
        request["registration"] = json!(ticket);
    }
    crate::callback_registry::invoke(root, name, "backend", request, timeout)
        .ok_or("backend_not_registered")?
}
struct Remote {
    ticket: String,
    root: PathBuf,
    name: String,
    instance: String,
}
impl Drop for Remote {
    fn drop(&mut self) {
        let _ = exchange(
            &self.root,
            &self.name,
            json!({"registration":self.ticket,"action":"close","instance":self.instance}),
            Duration::from_secs(1),
        );
    }
}
impl Adapter for Remote {
    fn interface(&self) -> &'static str {
        "CacheStore"
    }
    fn name(&self) -> &'static str {
        "library-callback"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["get", "put", "purge", "stats"]
    }
    fn call(
        &mut self,
        domain: &plugness_types::DomainId,
        op: &str,
        p: &Value,
        deadline: Instant,
    ) -> backend::Result {
        backend::checkpoint(deadline)?;
        if serde_json::to_vec(p).map_or(true, |v| v.len() > 16 * 1024 * 1024) {
            return Err(Error::new("invalid_argument"));
        }
        let response=exchange(&self.root,&self.name,json!({"registration":self.ticket,"action":"call","instance":self.instance,"domain":domain.as_str(),"operation":op,"params":p,"deadline_ms":deadline.saturating_duration_since(Instant::now()).as_millis()}),deadline.saturating_duration_since(Instant::now())).map_err(|r|Error::new(if r=="extension_timeout"{"timeout"}else{"backend_unavailable"}))?;
        backend::checkpoint(deadline)?;
        if let Some(error) = response.get("error") {
            return Err(Error::new(
                error["reason"].as_str().unwrap_or("backend_unavailable"),
            ));
        }
        response
            .get("ok")
            .cloned()
            .ok_or(Error::new("backend_unavailable"))
    }
}
fn create(root: &Path, name: &str) -> Result<Box<dyn Adapter>, &'static str> {
    let (_, ticket) = crate::callback_registry::backend_registration(root, name)
        .ok_or("backend_not_registered")?;
    let request = json!({"protocol":1,"interface":"CacheStore","core":{"name":"plugness","version":env!("CARGO_PKG_VERSION")}});
    let handshake = exchange(
        root,
        name,
        json!({"registration":ticket,"action":"handshake","request":request}),
        Duration::from_secs(5),
    )?;
    if handshake["protocol"] != 1
        || handshake["interface"] != "CacheStore"
        || !handshake["capabilities"].is_array()
        || !handshake["name"].is_string()
        || !handshake["version"].is_string()
    {
        return Err("backend_handshake");
    }
    let bad = exchange(
        root,
        name,
        json!({"action":"handshake","request":{"protocol":2,"interface":"CacheStore","core":{"name":"plugness","version":env!("CARGO_PKG_VERSION")}}}),
        Duration::from_secs(5),
    )?;
    if bad.get("protocol").is_some() {
        return Err("backend_handshake");
    }
    let v = exchange(
        root,
        name,
        json!({"registration":ticket,"action":"create"}),
        Duration::from_secs(5),
    )?;
    let instance = v["instance"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() < 128)
        .ok_or("backend_instance")?
        .to_owned();
    let adapter = Remote {
        ticket,
        root: root.to_owned(),
        name: name.into(),
        instance,
    };
    Ok(Box::new(adapter))
}
pub fn load(root: &Path, name: &str) -> Result<Box<dyn Adapter>, &'static str> {
    if !crate::callback_registry::backend_admitted(root, name) {
        return Err("backend_not_tested");
    }
    create(root, name)
}
struct Fixtures<'a> {
    root: &'a Path,
    name: &'a str,
}
impl crate::backend_conformance::Fixtures for Fixtures<'_> {
    fn timeout(&mut self) -> bool {
        let started = Instant::now();
        let response = exchange(
            self.root,
            self.name,
            json!({"action":"stall","duration_ms":200}),
            Duration::from_millis(30),
        );
        response == Err("extension_timeout") && started.elapsed() < Duration::from_millis(200)
    }
    fn secret_output(&mut self) -> bool {
        let sentinel = "PLUGNESS_CALLBACK_CONFORMANCE_SECRET_79ce";
        exchange(
            self.root,
            self.name,
            json!({"action":"secret_probe","sentinel":sentinel}),
            Duration::from_secs(5),
        )
        .is_ok_and(|v| {
            ["stdout", "stderr", "error"]
                .iter()
                .all(|k| v[*k].as_str().is_some_and(|s| !s.contains(sentinel)))
        })
    }
    fn restart(&mut self) -> bool {
        let Ok(mut a) = create(self.root, self.name) else {
            return false;
        };
        let domain = "conformance";
        let key = "e".repeat(64);
        if backend::dispatch(a.as_mut(),"CacheStore.put",&json!({"domain":domain,"key":key,"value":{"restart_sentinel":42},"ttl_seconds":10,"now":0,"meta":{"blueprint_hash":"f".repeat(64)}})).is_err(){return false;}
        drop(a);
        let Ok(mut b) = create(self.root, self.name) else {
            return false;
        };
        backend::dispatch(
            b.as_mut(),
            "CacheStore.get",
            &json!({"domain":domain,"key":key,"now":1}),
        )
        .is_ok_and(|v| v["value"]["restart_sentinel"] == 42)
    }
}
pub(crate) fn admit(
    root: &Path,
    owner: &str,
    p: &Value,
) -> Result<Value, plugness_ir::ipc_wire::RpcError> {
    use crate::service_api::{ok, protocol, strict, text};
    strict(
        p,
        &["registration", "interface"],
        &["registration", "interface"],
    )?;
    if text(p, "interface")? != "CacheStore" {
        return Err(protocol(-32602, "unsupported_callback_interface"));
    }
    let ticket = text(p, "registration")?;
    let name = crate::callback_registry::backend_admission(root, owner, ticket, false)
        .map_err(|r| protocol(-32013, r))?;
    let mut factory = || create(root, &name);
    let mut fixtures = Fixtures { root, name: &name };
    let report = crate::backend_suite::callback_cache(&mut factory, &mut fixtures)
        .map_err(|r| protocol(-32603, r))?;
    let passed = report["passed"] == true;
    crate::callback_registry::backend_admission(root, owner, ticket, passed)
        .map_err(|r| protocol(-32013, r))?;
    if passed {
        Ok(ok(report))
    } else {
        Ok(
            json!({"schema":1,"status":"error","data":{"reason":"backend_conformance_failed","report":report},"diagnostics":[]}),
        )
    }
}
pub fn test(root: &Path, name: &str) -> Result<Value, &'static str> {
    let (owner, ticket) = crate::callback_registry::backend_registration(root, name)
        .ok_or("backend_not_registered")?;
    let envelope = admit(
        root,
        &owner,
        &json!({"registration":ticket,"interface":"CacheStore"}),
    )
    .map_err(|_| "backend_conformance_failed")?;
    if envelope["status"] == "ok" {
        Ok(envelope["data"].clone())
    } else {
        Ok(envelope["data"]["report"].clone())
    }
}
