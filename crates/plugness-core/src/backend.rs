//! Common built-in backend contract. Errors never carry backend payloads.
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
pub const INTERFACES: [&str; 12] = [
    "LedgerStore",
    "QueueStore",
    "TrailStore",
    "ArtifactStore",
    "CacheStore",
    "SecretStore",
    "IndexStore",
    "MetricsSink",
    "Notifier",
    "Scanner",
    "Classifier",
    "LiveStore",
];
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub code: i64,
    pub reason: &'static str,
}
impl Error {
    pub fn new(reason: &str) -> Self {
        Self {
            code: -32000,
            reason: match reason {
                "not_found" => "not_found",
                "conflict" => "conflict",
                "invalid_argument" => "invalid_argument",
                "integrity_error" => "integrity_error",
                "unsupported" => "unsupported",
                "timeout" => "timeout",
                "queue_full" => "queue_full",
                "invalid_transition" => "invalid_transition",
                "concurrency_limit" => "concurrency_limit",
                "referenced" => "referenced",
                _ => "backend_unavailable",
            },
        }
    }
    pub fn wire(&self) -> Value {
        json!({"code":self.code,"message":self.reason,"data":{"reason":self.reason}})
    }
}
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::new(match error.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
                "timeout"
            }
            _ => "backend_unavailable",
        })
    }
}
pub type Result = std::result::Result<Value, Error>;
#[derive(Clone, Copy, Debug)]
pub struct Timeouts {
    decision: Duration,
    call: Duration,
}
impl Default for Timeouts {
    fn default() -> Self {
        Self {
            decision: Duration::from_millis(500),
            call: Duration::from_secs(5),
        }
    }
}
fn duration(value: Option<&Value>, default: &str) -> std::result::Result<Duration, Error> {
    let text = match value {
        None => default,
        Some(value) => value.as_str().ok_or(Error::new("invalid_argument"))?,
    };
    let parsed = text
        .parse::<plugness_types::Duration>()
        .map_err(|_| Error::new("invalid_argument"))?;
    Ok(Duration::from_millis(parsed.as_millis()))
}
impl Timeouts {
    pub fn call_timeout(self) -> Duration {
        self.call
    }
    /// Annex C9 backend settings, supplied by the runtime/library configuration.
    /// They are not invented Project.spec fields. hooks.timeout is the defined
    /// Project setting and bounds the decision path.
    pub fn from_config(backend: &Value, project_spec: &Value) -> std::result::Result<Self, Error> {
        let fields = backend.as_object().ok_or(Error::new("invalid_argument"))?;
        if fields
            .keys()
            .any(|k| !matches!(k.as_str(), "decision_timeout" | "call_timeout"))
        {
            return Err(Error::new("invalid_argument"));
        }
        let decision = duration(fields.get("decision_timeout"), "500ms")?;
        let call = duration(fields.get("call_timeout"), "5s")?;
        let hook = duration(project_spec.pointer("/hooks/timeout"), "2s")?;
        if decision >= hook {
            return Err(Error::new("invalid_argument"));
        }
        Ok(Self { decision, call })
    }
    fn operation(self, interface: &str, operation: &str) -> Duration {
        if matches!(
            (interface, operation),
            ("TrailStore", "append" | "head") | ("LiveStore", "read") | ("LedgerStore", "task.get")
        ) {
            self.decision
        } else {
            self.call
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Retention {
    pub ledger: Duration,
    pub sessions: Duration,
}
impl Retention {
    pub fn from_project(project_spec: &Value) -> std::result::Result<Self, Error> {
        if !project_spec.is_object() {
            return Err(Error::new("invalid_argument"));
        }
        Ok(Self {
            ledger: duration(project_spec.pointer("/retention/ledger"), "365d")?,
            sessions: duration(project_spec.pointer("/retention/sessions"), "30d")?,
        })
    }
}
pub struct Configured<A> {
    pub adapter: A,
    timeouts: Timeouts,
}
impl<A: Adapter> Configured<A> {
    pub fn new(adapter: A, timeouts: Timeouts) -> Self {
        Self { adapter, timeouts }
    }
}
impl<A: Adapter> Adapter for Configured<A> {
    fn interface(&self) -> &'static str {
        self.adapter.interface()
    }
    fn name(&self) -> &'static str {
        self.adapter.name()
    }
    fn operations(&self) -> &'static [&'static str] {
        self.adapter.operations()
    }
    fn capabilities(&self) -> &'static [&'static str] {
        self.adapter.capabilities()
    }
    fn timeouts(&self) -> Timeouts {
        self.timeouts
    }
    fn call(&mut self, d: &DomainId, op: &str, p: &Value, deadline: Instant) -> Result {
        self.adapter.call(d, op, p, deadline)
    }
}
/// Implementations must check the deadline before publishing any write and use
/// bounded I/O. External subprocess cancellation belongs to the process driver.
pub trait Adapter {
    fn timeouts(&self) -> Timeouts {
        Timeouts::default()
    }
    fn interface(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn operations(&self) -> &'static [&'static str];
    fn call(
        &mut self,
        domain: &DomainId,
        operation: &str,
        params: &Value,
        deadline: Instant,
    ) -> Result;
    fn capabilities(&self) -> &'static [&'static str] {
        &[]
    }
}
pub fn checkpoint(deadline: Instant) -> std::result::Result<(), Error> {
    if Instant::now() >= deadline {
        Err(Error::new("timeout"))
    } else {
        Ok(())
    }
}
pub fn dispatch(adapter: &mut dyn Adapter, method: &str, params: &Value) -> Result {
    if method == "handshake" {
        if params["protocol"] != 1
            || params["interface"] != adapter.interface()
            || params["core"]["name"] != "plugness"
            || params["core"]["version"].as_str().is_none()
        {
            return Err(Error::new("invalid_argument"));
        }
        return Ok(
            json!({"protocol":1,"interface":adapter.interface(),"name":adapter.name(),"version":env!("CARGO_PKG_VERSION"),"capabilities":adapter.capabilities()}),
        );
    }
    let operation = method
        .strip_prefix(&format!("{}.", adapter.interface()))
        .filter(|op| adapter.operations().contains(op))
        .ok_or(Error {
            code: -32601,
            reason: "unsupported",
        })?;
    let domain: DomainId = params["domain"]
        .as_str()
        .and_then(|d| d.parse().ok())
        .ok_or(Error {
            code: -32602,
            reason: "invalid_argument",
        })?;
    let deadline = Instant::now()
        .checked_add(adapter.timeouts().operation(adapter.interface(), operation))
        .ok_or(Error::new("invalid_argument"))?;
    adapter.call(&domain, operation, params, deadline)
}
pub(crate) fn string<'a>(v: &'a Value, k: &str) -> std::result::Result<&'a str, Error> {
    v[k].as_str().ok_or(Error::new("invalid_argument"))
}
pub(crate) fn integer(v: &Value, k: &str) -> std::result::Result<i64, Error> {
    v[k].as_i64().ok_or(Error::new("invalid_argument"))
}
#[cfg(test)]
mod configuration_tests {
    use super::*;
    struct Delay;
    impl Adapter for Delay {
        fn interface(&self) -> &'static str {
            "TrailStore"
        }
        fn name(&self) -> &'static str {
            "delay"
        }
        fn operations(&self) -> &'static [&'static str] {
            &["head", "read"]
        }
        fn call(&mut self, _: &DomainId, _: &str, _: &Value, deadline: Instant) -> Result {
            std::thread::sleep(Duration::from_millis(30));
            checkpoint(deadline)?;
            Ok(Value::Null)
        }
    }
    #[test]
    fn defined_runtime_timeouts_reach_callback_dispatch_and_hook_bound() {
        let settings = Timeouts::from_config(
            &json!({"decision_timeout":"5ms","call_timeout":"200ms"}),
            &json!({"hooks":{"timeout":"2s"}}),
        )
        .unwrap();
        let mut short = Configured::new(
            crate::backend_callback::Callback::new(Box::new(Delay)).unwrap(),
            settings,
        );
        assert_eq!(
            dispatch(&mut short, "TrailStore.head", &json!({"domain":"default"}))
                .unwrap_err()
                .reason,
            "timeout"
        );
        let mut long = Configured::new(
            crate::backend_callback::Callback::new(Box::new(Delay)).unwrap(),
            settings,
        );
        assert!(dispatch(&mut long, "TrailStore.read", &json!({"domain":"default"})).is_ok());
        assert!(
            Timeouts::from_config(
                &json!({"decision_timeout":"2s"}),
                &json!({"hooks":{"timeout":"2s"}})
            )
            .is_err()
        );
        assert!(Timeouts::from_config(&json!({"call_timeout":"0ms"}), &json!({})).is_err());
        let retention =
            Retention::from_project(&json!({"retention":{"ledger":"2d","sessions":"60d"}}))
                .unwrap();
        assert_eq!(retention.ledger.as_millis(), 2 * 86400000);
        assert_eq!(retention.sessions.as_millis(), 60 * 86400000);
        assert!(Retention::from_project(&json!({"retention":{"sessions":0}})).is_err());
    }
}
