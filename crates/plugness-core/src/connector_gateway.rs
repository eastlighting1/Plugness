//! Fixed-template connector execution. All effects are behind the session decision gate.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
pub enum Reservation {
    New,
    Replay(Value),
    Pending,
}
pub trait Context {
    fn authorize(&mut self, tool: &str, input: &Value) -> Result<(), &'static str>;
    fn live(&mut self, connector: &str, tool: &str) -> Result<Value, &'static str>;
    fn audit(&mut self, event: Value) -> Result<(), &'static str>;
    /// Broker retrieval must record secret_use; implementations must not expose secrets in errors.
    fn secret(&mut self, reference: &Value) -> Result<zeroize::Zeroizing<String>, &'static str>;
    fn shield(&mut self, source: &str, value: Value) -> Result<Value, &'static str>;
    /// Durable atomic reservation under idem/<connector>/<tool>/<key>. Hash mismatch is conflict.
    fn reserve(&mut self, key: &str, hash: &str) -> Result<Reservation, &'static str>;
    fn generated_key(&mut self, _tool: &str, _input_hash: &str) -> Result<String, &'static str> {
        Err("idempotency_key_required")
    }
    fn complete(&mut self, key: &str, hash: &str, value: &Value) -> Result<(), &'static str>;
    fn uncertain(&mut self, _key: &str) -> Result<(), &'static str> {
        Ok(())
    }
    fn reconcile(&mut self, reason: &str) -> Result<(), &'static str>;
    /// Core follows up a write that was announced before.
    fn recovering(&self) -> bool {
        false
    }
    /// Nobody but a person can tell now whether the write took effect.
    fn confirm(&mut self) -> Result<(), &'static str> {
        Ok(())
    }
    /// The write did not reach the service or was refused by it: forget it.
    fn abandon(&mut self, _key: &str) -> Result<(), &'static str> {
        Ok(())
    }
    /// Whether the original write may be sent again with its own key.
    fn authorize_again(&mut self, _tool: &str, _input: &Value) -> Result<(), &'static str> {
        Ok(())
    }
    fn reconciled(&mut self) -> Result<(), &'static str>;
    /// Fixed endpoint HTTP executor, normally the session proxy client. No redirects.
    fn http(&mut self, request: &Value, timeout: Duration) -> Result<Value, &'static str>;
}
/// Failures that prove that a write had no effect.
const NOT_APPLIED: &[&str] = &[
    "egress_denied",
    "egress_missing",
    "egress_down",
    "connector_unreachable",
    "connector_http_refused",
    "connector_unavailable",
    "http_transport_unavailable",
    "bound_value_rejected",
    "secret_unavailable",
    "secret_not_mapped",
];
struct Found<'a> {
    name: &'a str,
    tool: &'a Value,
    live: &'a Value,
    key: &'a str,
    input_hash: &'a str,
    call_key: &'a Option<String>,
}
pub struct Gateway {
    root: PathBuf,
    name: String,
    spec: Value,
    hash: String,
    executable: std::collections::BTreeMap<PathBuf, String>,
}
impl Gateway {
    pub fn load_from_snapshot(
        root: &Path,
        ir: &Value,
        resource: &Value,
    ) -> Result<Self, &'static str> {
        let Some(extension) = resource["spec"]["server"]["extension"].as_str() else {
            return Self::load(root, resource);
        };
        let declaration = ir["resources"]
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|r| r["kind"] == "Extension" && r["name"] == extension)
            })
            .ok_or("connector_extension_missing")?;
        let declared = crate::extension_runtime::Declaration::load(root, declaration)?;
        if declared.kind != "connector" {
            return Err("connector_extension_kind");
        }
        let mut resolved = resource.clone();
        resolved["spec"]["server"]["run"] = json!(
            declared
                .argv
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        );
        resolved["spec"]["code_sha256"] = json!(declared.hash);
        Self::load(root, &resolved)
    }
    pub fn load(root: &Path, resource: &Value) -> Result<Self, &'static str> {
        if resource["kind"] != "Connector" {
            return Err("connector_invalid");
        }
        let name = resource["name"]
            .as_str()
            .ok_or("connector_invalid")?
            .to_owned();
        let spec = resource["spec"].clone();
        let mut executable = std::collections::BTreeMap::new();
        let runs: Vec<&str> = if spec["type"] == "command" {
            spec["tools"]
                .as_array()
                .ok_or("connector_invalid")?
                .iter()
                .map(|t| t["argv"][0].as_str().ok_or("connector_invalid"))
                .collect::<Result<_, _>>()?
        } else if spec["type"] == "mcp" {
            vec![
                spec["server"]["run"][0]
                    .as_str()
                    .ok_or("connector_invalid")?,
            ]
        } else {
            vec![]
        };
        for run in runs {
            let path = program(root, run)?;
            let hash = file_hash(&path)?;
            if spec["code_sha256"]
                .as_str()
                .is_some_and(|v| v.trim_start_matches("sha256:") != hash)
            {
                return Err("connector_hash_mismatch");
            }
            executable.insert(path, hash);
        }
        let hash = format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(
                    &json!({"spec":spec,"code":executable.values().collect::<Vec<_>>()})
                )
                .map_err(|_| "connector_invalid")?
            )
        );
        Ok(Self {
            root: root.to_owned(),
            name,
            spec,
            hash,
            executable,
        })
    }
    pub fn hash(&self) -> &str {
        &self.hash
    }
    pub fn tools(&self) -> Vec<Value> {
        self.spec["tools"].as_array().into_iter().flatten().map(|t| {
            let mut schema=t["input"].clone();
            if schema.get("additionalProperties").is_none() { schema["additionalProperties"]=json!(false); }
            if t["write"]==true {
                if let Some(key)=t["idempotency"]["key"].as_str() {
                    if let Some(required)=schema["required"].as_array_mut() { required.retain(|r|r!=key); }
                }
            }
            json!({"name":format!("{}__{}",self.name,t["name"].as_str().unwrap_or("")),"description":t["description"],"inputSchema":schema})
        }).collect()
    }
    pub fn call(
        &self,
        name: &str,
        input: &Value,
        ctx: &mut dyn Context,
    ) -> Result<Value, &'static str> {
        let tool = self.spec["tools"]
            .as_array()
            .and_then(|a| a.iter().find(|t| t["name"] == name))
            .ok_or("tool_not_found")?;
        ctx.authorize(&format!("{}__{name}", self.name), input)?;
        let write = tool["write"].as_bool().unwrap_or(false);
        let key_property = tool["idempotency"]["key"]
            .as_str()
            .unwrap_or("idempotency_key");
        let mut hash_input = input.clone();
        if write {
            hash_input
                .as_object_mut()
                .ok_or("schema_violation")?
                .remove(key_property);
        }
        let input_hash = digest(&hash_input)?;
        let mut schema = tool["input"].clone();
        if schema.get("additionalProperties").is_none() {
            schema["additionalProperties"] = json!(false)
        }
        let generate = write && input.get(key_property).is_none();
        let mut admission_schema = schema.clone();
        if generate {
            if let Some(required) = admission_schema["required"].as_array_mut() {
                required.retain(|k| k != key_property);
            }
        }
        if !crate::output_check::schema::validate(&admission_schema, input)
            .map_err(|_| "schema_violation")?
            .is_empty()
        {
            ctx.audit(json!({"type":"connector","connector":self.name,"tool":name,"error":"schema_violation","plg":"PLG-9028"}))?;
            return Err("schema_violation");
        }
        let call_key = if write {
            Some(if generate {
                ctx.generated_key(&format!("{}__{name}", self.name), &input_hash)?
            } else {
                input[key_property]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 128)
                    .ok_or("idempotency_key_required")?
                    .to_owned()
            })
        } else {
            None
        };
        let mut prepared_input = input.clone();
        if generate && schema["properties"].get(key_property).is_some() {
            prepared_input[key_property] = json!(call_key);
        }
        let input = &prepared_input;
        if !crate::output_check::schema::validate(&schema, input)
            .map_err(|_| "schema_violation")?
            .is_empty()
        {
            return Err("schema_violation");
        }
        let live = ctx.live(&self.name, name)?;
        ctx.audit(json!({"type":"connector","phase":"intent","connector":self.name,"tool":name,"input_digest":input_hash,"connector_hash":self.hash}))?;
        let mut reserved = None;
        if write {
            let key = call_key.as_deref().ok_or("idempotency_key_required")?;
            let key = format!(
                "idem/{}/{name}/{:x}",
                self.name,
                Sha256::digest(key.as_bytes())
            );
            // Settling an earlier write does not announce another one.
            if !ctx.recovering() {
                ctx.audit(json!({"type":"write_intent","connector":self.name,"tool":name,"idempotency_key":call_key,"input_hash":input_hash,"input_digest":input_hash}))?;
            }
            match ctx.reserve(&key, &input_hash)? {
                Reservation::Replay(value) => {
                    ctx.audit(json!({"type":"write_result","connector":self.name,"tool":name,"idempotency_key":call_key,"replayed":true,"outcome":"success","source":"response"}))?;
                    ctx.reconciled()?;
                    return Ok(
                        json!({"result":ctx.shield(&format!("connector:{}.{name}",self.name),filter(value,tool,&live)?)?,"replayed":true,"idempotency_key":call_key}),
                    );
                }
                Reservation::Pending => {
                    ctx.reconcile("connector_response_uncertain")?;
                    match self.probe(tool, input, ctx) {
                        Ok(Some(status)) => {
                            let found = Found {
                                name,
                                tool,
                                live: &live,
                                key: &key,
                                input_hash: &input_hash,
                                call_key: &call_key,
                            };
                            return self.recovered(&found, status, "status_query", ctx);
                        }
                        Ok(None) => ctx.authorize_again(&format!("{}__{name}", self.name), input)?,
                        Err(_) => {
                            ctx.uncertain(&key)?;
                            ctx.confirm()?;
                            return Err("reconcile");
                        }
                    }
                    // A declared status query proved absence; retry the original fixed write with the same key.
                }
                Reservation::New => {}
            }
            reserved = Some(key);
        }
        if let Some(key) = &reserved {
            if let Err(fault) = crate::failpoints::hit("FP-WRITE-INTENT") {
                ctx.uncertain(key)?;
                ctx.reconcile("connector_response_uncertain")?;
                ctx.confirm()?;
                return Err(fault.reason());
            }
        }
        let result = self.execute(tool, input, ctx);
        let result = match result {
            Ok(v) => v,
            Err(e) => {
                ctx.audit(json!({"type":"connector","phase":"complete","connector":self.name,"tool":name,"error":e}))?;
                let Some(key) = &reserved else { return Err(e) };
                if NOT_APPLIED.contains(&e) {
                    ctx.abandon(key)?;
                    ctx.audit(json!({"type":"write_result","connector":self.name,"tool":name,"idempotency_key":call_key,"outcome":"not_applied","source":"response","reason":e}))?;
                    ctx.reconciled()?;
                    return Err(e);
                }
                let found = Found {
                    name,
                    tool,
                    live: &live,
                    key,
                    input_hash: &input_hash,
                    call_key: &call_key,
                };
                return self.settle(&found, input, ctx, e);
            }
        };
        if let Some(key) = &reserved {
            if let Err(fault) = crate::failpoints::hit("FP-WRITE-CALLED")
                .and_then(|()| crate::failpoints::hit("FP-PCN-WRITE"))
            {
                ctx.uncertain(key)?;
                ctx.reconcile("connector_response_uncertain")?;
                ctx.confirm()?;
                return Err(fault.reason());
            }
        }
        let filtered = match filter(result, tool, &live) {
            Ok(v) => v,
            Err(e) => {
                if let Some(key) = &reserved {
                    ctx.uncertain(key)?;
                    ctx.reconcile("connector_response_uncertain")?;
                    ctx.confirm()?;
                }
                return Err(e);
            }
        };
        if let Some(key) = reserved {
            if let Err(e) = ctx.complete(&key, &input_hash, &filtered) {
                ctx.uncertain(&key)?;
                ctx.reconcile("connector_response_uncertain")?;
                ctx.confirm()?;
                return Err(e);
            }
            ctx.audit(json!({"type":"write_result","connector":self.name,"tool":name,"idempotency_key":call_key,"output_digest":digest(&filtered)?,"outcome":"success","source":"response"}))?;
            ctx.reconciled()?;
        }
        let delivered = ctx.shield(&format!("connector:{}.{name}", self.name), filtered)?;
        ctx.audit(json!({"type":"connector","phase":"complete","connector":self.name,"tool":name,"input_digest":input_hash,"output_digest":digest(&delivered)?}))?;
        Ok(json!({"result":delivered,"replayed":false,"idempotency_key":call_key}))
    }
    /// Asks the service itself. `None` means that the write had no effect.
    fn probe(
        &self,
        tool: &Value,
        input: &Value,
        ctx: &mut dyn Context,
    ) -> Result<Option<Value>, &'static str> {
        let status = tool.get("status").ok_or("reconcile")?;
        let mut probe = tool.clone();
        probe["write"] = json!(false);
        if self.spec["type"] == "sql" {
            probe["query"] = status["query"].clone();
        } else if self.spec["type"] == "http" {
            probe["path"] = status["path"].clone();
            probe["params"] = status["params"].clone();
            probe["method"] = json!("GET");
            probe["body"] = Value::Null;
            probe["status_probe"] = json!(true);
        } else {
            return Err("reconcile");
        }
        let mut answer = self.execute(&probe, input, ctx)?;
        Ok(if self.spec["type"] == "sql" {
            answer["rows"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
                .then_some(answer)
        } else if answer["applied"] == true {
            Some(answer["body"].take()).map(|body| if body.is_object() { body } else { json!({}) })
        } else {
            None
        })
    }
    /// The effect exists: the call ends with it, and nothing is sent again.
    fn recovered(
        &self,
        found: &Found<'_>,
        value: Value,
        source: &str,
        ctx: &mut dyn Context,
    ) -> Result<Value, &'static str> {
        let value = filter(value, found.tool, found.live)?;
        ctx.complete(found.key, found.input_hash, &value)?;
        ctx.audit(json!({"type":"write_result","connector":self.name,"tool":found.name,"idempotency_key":found.call_key,"recovered":true,"outcome":"success","source":source}))?;
        ctx.reconciled()?;
        Ok(
            json!({"result":ctx.shield(&format!("connector:{}.{}",self.name,found.name),value)?,"replayed":true,"recovered":true,"idempotency_key":found.call_key}),
        )
    }
    /// The answer to a write did not come. The service is asked what happened
    /// before anything else; a person is asked only when it cannot tell.
    fn settle(
        &self,
        found: &Found<'_>,
        input: &Value,
        ctx: &mut dyn Context,
        cause: &'static str,
    ) -> Result<Value, &'static str> {
        ctx.reconcile("connector_response_uncertain")?;
        let mut absent = false;
        if found.tool.get("status").is_some() {
            for wait in [0, 500, 1500] {
                std::thread::sleep(Duration::from_millis(wait));
                match self.probe(found.tool, input, ctx) {
                    Ok(Some(value)) => return self.recovered(found, value, "status_query", ctx),
                    Ok(None) => absent = true,
                    Err(_) => absent = false,
                }
            }
        }
        // The service knows no such write: once more, with the same key.
        if absent {
            if let Ok(value) = self.execute(found.tool, input, ctx) {
                return self.recovered(found, value, "retry", ctx);
            }
            if let Ok(Some(value)) = self.probe(found.tool, input, ctx) {
                return self.recovered(found, value, "status_query", ctx);
            }
        }
        ctx.uncertain(found.key)?;
        ctx.confirm()?;
        Err(cause)
    }
    fn execute(
        &self,
        tool: &Value,
        input: &Value,
        ctx: &mut dyn Context,
    ) -> Result<Value, &'static str> {
        let timeout = Duration::from_millis(
            self.spec["timeout"]
                .as_str()
                .unwrap_or("30s")
                .parse::<plugness_types::Duration>()
                .map_err(|_| "connector_invalid")?
                .as_millis(),
        );
        if timeout.is_zero() {
            return Err("connector_timeout_invalid");
        }
        for (path, hash) in &self.executable {
            if file_hash(path)? != *hash {
                return Err("connector_hash_mismatch");
            }
        }
        match self.spec["type"].as_str() {
            Some("file") => self.file(tool, input),
            Some("sql") => self.sql(tool, input, ctx),
            Some("http") => {
                let base = self.spec["base_url"].as_str().ok_or("connector_invalid")?;
                let path = template(
                    tool["path"].as_str().ok_or("connector_invalid")?,
                    input,
                    true,
                )?;
                let mut req = json!({"url":format!("{}{path}",base.trim_end_matches('/')),"method":tool["method"].as_str().unwrap_or("GET"),"headers":tool["headers"].as_object().cloned().unwrap_or_default(),"body":body(tool, input)?,"status_probe":tool["status_probe"],"write":tool["write"]});
                if let Some(params) = tool["params"].as_object() {
                    let query = params
                        .iter()
                        .map(|(k, v)| {
                            Ok(format!(
                                "{}={}",
                                percent(k),
                                template(v.as_str().ok_or("connector_invalid")?, input, true)?
                            ))
                        })
                        .collect::<Result<Vec<_>, &'static str>>()?
                        .join("&");
                    if !query.is_empty() {
                        req["url"] = json!(format!("{}?{query}", req["url"].as_str().unwrap_or("")))
                    }
                }
                if let Some(auth) = self.spec.get("auth") {
                    let secret = ctx.secret(&auth["secret"])?;
                    if secret.contains(['\r', '\n']) {
                        return Err("secret_invalid");
                    }
                    let (header, value) = if auth["scheme"] == "header" {
                        (
                            auth["header"].as_str().ok_or("connector_invalid")?,
                            secret.to_string(),
                        )
                    } else {
                        ("Authorization", format!("Bearer {}", secret.as_str()))
                    };
                    req["headers"][header] = json!(value);
                }
                if tool["write"] == true {
                    if let Some(key) = tool["idempotency"]["key"].as_str() {
                        req["headers"]["Idempotency-Key"] = input[key].clone()
                    }
                }
                let result = ctx.http(&req, timeout);
                if let Some(headers) = req["headers"].as_object_mut() {
                    for v in headers.values_mut() {
                        if let Some(s) = v.as_str() {
                            let mut copy = zeroize::Zeroizing::new(s.to_owned());
                            zeroize::Zeroize::zeroize(&mut *copy);
                        }
                        *v = Value::Null;
                    }
                }
                result
            }
            Some("command") => {
                let argv = tool["argv"]
                    .as_array()
                    .ok_or("connector_invalid")?
                    .iter()
                    .map(|v| {
                        template(v.as_str().ok_or("connector_invalid")?, input, false)
                            .map(OsString::from)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let program = program(
                    &self.root,
                    argv.first()
                        .and_then(|name| name.to_str())
                        .ok_or("connector_invalid")?,
                )?;
                // Every tool executable is measured, not just the first tool in the resource.
                if !self.executable.contains_key(&program) {
                    return Err("connector_hash_mismatch");
                }
                let cwd = self
                    .root
                    .join(self.spec["cwd"].as_str().unwrap_or("."))
                    .canonicalize()
                    .map_err(|_| "connector_unavailable")?;
                if !cwd.starts_with(
                    &self
                        .root
                        .canonicalize()
                        .map_err(|_| "connector_unavailable")?,
                ) {
                    return Err("bound_value_rejected");
                }
                let env = self.env(&self.spec["env"], ctx)?;
                let ok_exit = tool["ok_exit"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_i64)
                            .filter_map(|i| i32::try_from(i).ok())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_else(|| vec![0]);
                let bytes = run_inner(
                    &program,
                    &argv[1..],
                    crate::agent_auth::native_path(&cwd),
                    &env,
                    &[],
                    timeout,
                    tool["max_bytes"].as_u64().unwrap_or(1_048_576),
                    &ok_exit,
                )?;
                match tool["output"].as_str().unwrap_or("json") {
                    "json" => {
                        serde_json::from_slice(&bytes).map_err(|_| "connector_output_invalid")
                    }
                    "text" => Ok(
                        json!({"output":plugness_platform::console_text(&bytes)}),
                    ),
                    "lines" => Ok(
                        json!({"output":plugness_platform::console_text(&bytes).lines().collect::<Vec<_>>()}),
                    ),
                    _ => Err("connector_invalid"),
                }
            }
            Some("mcp") => self.mcp(tool, input, ctx, timeout),
            _ => Err("connector_invalid"),
        }
    }
    fn env(
        &self,
        spec: &Value,
        ctx: &mut dyn Context,
    ) -> Result<Vec<(OsString, OsString)>, &'static str> {
        let mut env = crate::extension_runtime::base_environment();
        if let Some(map) = spec.as_object() {
            for (k, v) in map {
                let s = ctx.secret(v)?;
                env.push((k.into(), s.as_str().into()));
            }
        }
        Ok(env)
    }
    fn file(&self, t: &Value, input: &Value) -> Result<Value, &'static str> {
        let root = self
            .root
            .join(self.spec["root"].as_str().ok_or("connector_invalid")?)
            .canonicalize()
            .map_err(|_| "connector_unavailable")?;
        let path = template(t["path"].as_str().ok_or("connector_invalid")?, input, false)?;
        let resolved = root
            .join(&path)
            .canonicalize()
            .map_err(|_| "connector_unavailable")?;
        if !resolved.starts_with(&root) {
            return Err("bound_value_rejected");
        }
        if t["op"] == "list" {
            let mut entries = std::fs::read_dir(resolved)
                .map_err(|_| "connector_unavailable")?
                .take(100001)
                .map(|e| {
                    e.map(|e| e.file_name().to_string_lossy().into_owned())
                        .map_err(|_| "connector_unavailable")
                })
                .collect::<Result<Vec<_>, _>>()?;
            if entries.len() > 100000 {
                return Err("result_too_large");
            }
            entries.sort();
            Ok(json!({"entries":entries}))
        } else {
            let relative = resolved
                .strip_prefix(&root)
                .map_err(|_| "bound_value_rejected")?;
            let mut components = relative
                .components()
                .map(|c| c.as_os_str().to_str().ok_or("bound_value_rejected"))
                .collect::<Result<Vec<_>, _>>()?;
            let name = components.pop().ok_or("bound_value_rejected")?;
            let mut binding = plugness_platform::DirectoryBinding::open(&root)
                .map_err(|_| "bound_value_rejected")?;
            for component in components {
                binding = binding
                    .open_source_directory(component)
                    .map_err(|_| "bound_value_rejected")?;
            }
            let file = binding
                .open_source_file(name)
                .map_err(|_| "bound_value_rejected")?;
            let max = t["max_bytes"].as_u64().unwrap_or(1_048_576);
            let mut bytes = Vec::new();
            file.take(max + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| "connector_unavailable")?;
            if bytes.len() as u64 > max {
                return Err("result_too_large");
            }
            Ok(
                json!({"path":path,"size":bytes.len(),"content":String::from_utf8(bytes).map_err(|_|"connector_output_invalid")?}),
            )
        }
    }
    fn sql(&self, t: &Value, input: &Value, ctx: &mut dyn Context) -> Result<Value, &'static str> {
        let secret = ctx.secret(&self.spec["target"])?;
        let flags = if t["write"] == true {
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        let db = rusqlite::Connection::open_with_flags(secret.as_str(), flags)
            .map_err(|_| "connector_unavailable")?;
        let timeout = Duration::from_millis(
            self.spec["timeout"]
                .as_str()
                .unwrap_or("30s")
                .parse::<plugness_types::Duration>()
                .map_err(|_| "connector_invalid")?
                .as_millis(),
        );
        let _deadline = SqlDeadline::new(&db, timeout);
        db.busy_timeout(timeout.min(Duration::from_secs(5)))
            .map_err(|_| "connector_unavailable")?;
        let query = t["query"].as_str().ok_or("connector_invalid")?;
        let mut stmt = db.prepare(query).map_err(|_| "connector_query_failed")?;
        if t["write"] != true && !stmt.readonly() {
            return Err("bound_value_rejected");
        }
        for i in 1..=stmt.parameter_count() {
            let name = stmt
                .parameter_name(i)
                .and_then(|s| s.strip_prefix(':'))
                .ok_or("bound_value_rejected")?;
            let v = sql_value(input.get(name).ok_or("schema_violation")?)?;
            stmt.raw_bind_parameter(i, v)
                .map_err(|_| "bound_value_rejected")?;
        }
        let columns = stmt
            .column_names()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if columns.is_empty() {
            return Ok(
                json!({"affected":stmt.raw_execute().map_err(|_|"connector_query_failed")?}),
            );
        }
        let max = t["max_rows"].as_u64().unwrap_or(100);
        let mut rows = stmt.raw_query();
        let mut out = Vec::new();
        let mut bytes = 0usize;
        let mut truncated = false;
        while let Some(row) = rows.next().map_err(|_| "connector_query_failed")? {
            if out.len() as u64 >= max {
                truncated = true;
                break;
            }
            let mut item = serde_json::Map::new();
            for (i, name) in columns.iter().enumerate() {
                use rusqlite::types::ValueRef;
                let value = match row.get_ref(i).map_err(|_| "connector_query_failed")? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(n) => json!(n),
                    ValueRef::Text(s) => {
                        json!(std::str::from_utf8(s).map_err(|_| "connector_output_invalid")?)
                    }
                    ValueRef::Blob(_) => return Err("connector_output_invalid"),
                };
                item.insert(name.clone(), value);
            }
            bytes = bytes.saturating_add(
                serde_json::to_vec(&item)
                    .map_err(|_| "connector_output_invalid")?
                    .len(),
            );
            if bytes as u64 > t["max_bytes"].as_u64().unwrap_or(1_048_576) {
                return Err("result_too_large");
            }
            out.push(Value::Object(item));
        }
        Ok(json!({"rows":out,"truncated":truncated}))
    }
    fn mcp(
        &self,
        t: &Value,
        input: &Value,
        ctx: &mut dyn Context,
        timeout: Duration,
    ) -> Result<Value, &'static str> {
        let argv = self.spec["server"]["run"]
            .as_array()
            .ok_or("connector_invalid")?
            .iter()
            .map(|v| v.as_str().map(OsString::from).ok_or("connector_invalid"))
            .collect::<Result<Vec<_>, _>>()?;
        let program = self
            .executable
            .keys()
            .next()
            .ok_or("connector_invalid")?
            .clone();
        let env = self.env(&self.spec["server"]["env"], ctx)?;
        let mut peer = Peer::start(&program, &argv[1..], &self.root, &env, timeout)?;
        peer.call(1,"initialize",json!({"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"plugness","version":env!("CARGO_PKG_VERSION")}}))?;
        peer.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
        let list = peer.call(2, "tools/list", json!({}))?;
        let found = list["tools"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["name"] == t["name"]))
            .ok_or("connector_schema_drift")?;
        let mut expected = t["input"].clone();
        if expected.get("additionalProperties").is_none() {
            expected["additionalProperties"] = json!(false)
        }
        let actual = found["inputSchema"].clone();
        if actual != expected {
            return Err("connector_schema_drift");
        }
        let result = peer.call(3, "tools/call", json!({"name":t["name"],"arguments":input}))?;
        if result["isError"] == true {
            return Err("connector_upstream_error");
        }
        if let Some(s) = result.get("structuredContent") {
            return Ok(s.clone());
        }
        let text = result["content"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|x| x["text"].as_str())
            .ok_or("connector_output_invalid")?;
        serde_json::from_str(text).map_err(|_| "connector_output_invalid")
    }
}
fn digest(v: &Value) -> Result<String, &'static str> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(v).map_err(|_| "connector_output_invalid")?)
    ))
}
fn file_hash(path: &Path) -> Result<String, &'static str> {
    let bytes = std::fs::read(path).map_err(|_| "connector_unavailable")?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}
fn sql_value(v: &Value) -> Result<rusqlite::types::Value, &'static str> {
    use rusqlite::types::Value as S;
    match v {
        Value::Null => Ok(S::Null),
        Value::Bool(v) => Ok(S::Integer(i64::from(*v))),
        Value::Number(n) => n
            .as_i64()
            .map(S::Integer)
            .or_else(|| n.as_f64().map(S::Real))
            .ok_or("bound_value_rejected"),
        Value::String(v) => Ok(S::Text(v.clone())),
        _ => Err("bound_value_rejected"),
    }
}
fn filter(mut v: Value, t: &Value, live: &Value) -> Result<Value, &'static str> {
    let names = t["returns"].as_array().ok_or("connector_invalid")?;
    let allowed = |k: &str| {
        names.iter().any(|n| n == k)
            && live
                .get("returns")
                .is_none_or(|a| a.as_array().is_some_and(|a| a.iter().any(|n| n == k)))
    };
    if let Some(rows) = v.get_mut("rows").and_then(Value::as_array_mut) {
        let max = t["max_rows"]
            .as_u64()
            .unwrap_or(100)
            .min(live["max_rows"].as_u64().unwrap_or(u64::MAX));
        let truncate = rows.len() as u64 > max;
        rows.truncate(max as usize);
        for row in rows {
            row.as_object_mut()
                .ok_or("connector_output_invalid")?
                .retain(|k, _| allowed(k));
        }
        if truncate {
            v["truncated"] = json!(true)
        }
    } else {
        v.as_object_mut()
            .ok_or("connector_output_invalid")?
            .retain(|k, _| allowed(k));
    }
    let max = t["max_bytes"]
        .as_u64()
        .unwrap_or(1_048_576)
        .min(live["max_bytes"].as_u64().unwrap_or(u64::MAX));
    if serde_json::to_vec(&v)
        .map_err(|_| "connector_output_invalid")?
        .len() as u64
        > max
    {
        return Err("result_too_large");
    }
    Ok(v)
}
fn scalar(v: &Value) -> Result<String, &'static str> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        _ => Err("bound_value_rejected"),
    }
}
/// Why a Connector that this Blueprint uses cannot start, in words for the operator.
pub(crate) fn missing_program(root: &Path, ir: &Value, blueprint: &str) -> Option<String> {
    let resources = ir["resources"].as_array()?;
    let spec = &resources
        .iter()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == blueprint)?["spec"];
    for resource in resources
        .iter()
        .filter(|r| r["kind"] == "Connector" && r["spec"]["type"] == "command")
    {
        let connector = resource["name"].as_str()?;
        let tools = resource["spec"]["tools"].as_array()?;
        if !tools.iter().any(|tool| {
            crate::connector_service::declared_name(
                spec,
                &format!("{connector}__{}", tool["name"].as_str().unwrap_or_default()),
            )
            .is_some()
        }) {
            continue;
        }
        for tool in tools {
            let name = tool["argv"][0].as_str()?;
            if program(root, name).is_err() {
                return Some(format!(
                    "connector \"{connector}\" needs the program \"{name}\" for its tool \"{}\", and it was not found; install it or put it on PATH",
                    tool["name"].as_str().unwrap_or_default()
                ));
            }
        }
    }
    None
}
/// A path names a file relative to the project. A bare name such as `python` is a
/// program on PATH, as the documented `argv` writes it. Both are measured.
fn program(root: &Path, name: &str) -> Result<PathBuf, &'static str> {
    if Path::new(name).components().count() == 1 && !Path::new(name).is_absolute() {
        return crate::extension_runtime::program(name.as_ref(), root)
            .map_err(|_| "connector_unavailable");
    }
    root.join(name)
        .canonicalize()
        .map_err(|_| "connector_unavailable")
}
fn template(text: &str, input: &Value, url: bool) -> Result<String, &'static str> {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, tail)) = rest.split_once('{') {
        out.push_str(before);
        let (name, after) = tail.split_once('}').ok_or("connector_invalid")?;
        let value = scalar(input.get(name).ok_or("schema_violation")?)?;
        if value.chars().any(char::is_control)
            || url && (value.contains("://") || value.contains("//") || value.contains(".."))
        {
            return Err("bound_value_rejected");
        }
        out.push_str(&if url { percent(&value) } else { value });
        rest = after;
    }
    out.push_str(rest);
    Ok(out)
}
fn percent(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
/// The declared template, or the validated inputs that the URL does not carry.
/// Without the second case a write without `body` would reach the service empty.
fn body(tool: &Value, input: &Value) -> Result<Value, &'static str> {
    if !tool["body"].is_null() || tool["write"] != true || tool["method"] == "GET" {
        return bind_json(&tool["body"], input);
    }
    let placed = |name: &str| {
        let slot = format!("{{{name}}}");
        let holds = |v: &Value| v.as_str().is_some_and(|text| text.contains(&slot));
        holds(&tool["path"])
            || tool["params"]
                .as_object()
                .is_some_and(|params| params.values().any(holds))
    };
    let rest: serde_json::Map<_, _> = input
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| !placed(name))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    Ok(if rest.is_empty() {
        Value::Null
    } else {
        Value::Object(rest)
    })
}
fn bind_json(v: &Value, input: &Value) -> Result<Value, &'static str> {
    match v {
        Value::String(s) => Ok(json!(template(s, input, false)?)),
        Value::Array(a) => a
            .iter()
            .map(|v| bind_json(v, input))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::Object(o) => o
            .iter()
            .map(|(k, v)| Ok((k.clone(), bind_json(v, input)?)))
            .collect::<Result<serde_json::Map<_, _>, _>>()
            .map(Value::Object),
        _ => Ok(v.clone()),
    }
}
pub(crate) fn run(
    program: &Path,
    args: &[OsString],
    cwd: &Path,
    env: &[(OsString, OsString)],
    input: &[u8],
    timeout: Duration,
    max: u64,
) -> Result<Vec<u8>, &'static str> {
    run_inner(program, args, cwd, env, input, timeout, max, &[0])
}
#[allow(clippy::too_many_arguments)]
fn run_inner(
    program: &Path,
    args: &[OsString],
    cwd: &Path,
    env: &[(OsString, OsString)],
    input: &[u8],
    timeout: Duration,
    max: u64,
    ok_exit: &[i32],
) -> Result<Vec<u8>, &'static str> {
    let (code, bytes) = run_coded(program, args, cwd, env, input, timeout, max)?;
    if code.is_some_and(|code| ok_exit.contains(&code)) {
        return Ok(bytes);
    }
    #[cfg(test)]
    eprintln!("connector exited with {code:?}");
    Err("connector_exit")
}
/// The exit code and the bounded standard output of one contained process.
pub(crate) fn run_coded(
    program: &Path,
    args: &[OsString],
    cwd: &Path,
    env: &[(OsString, OsString)],
    input: &[u8],
    timeout: Duration,
    max: u64,
) -> Result<(Option<i32>, Vec<u8>), &'static str> {
    let mut child = plugness_platform::ContainedChild::spawn_with_args(program, args, cwd, env)
        .map_err(|_| "connector_unavailable")?;
    let mut stdin = child.stdin.take().ok_or("connector_unavailable")?;
    let output = child.stdout.take().ok_or("connector_unavailable")?;
    let stderr = child.stderr.take().ok_or("connector_unavailable")?;
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = output.take(max + 1).read_to_end(&mut bytes).map(|_| bytes);
        let _ = tx.send(result);
    });
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut stderr.take(4096), &mut std::io::sink());
    });
    let input = input.to_vec();
    std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let end = Instant::now() + timeout;
    let result = rx
        .recv_timeout(timeout)
        .map_err(|_| "connector_timeout")?
        .map_err(|_| "connector_output_invalid")?;
    if result.len() as u64 > max {
        return Err("result_too_large");
    }
    loop {
        if let Some(status) = child.try_wait().map_err(|_| "connector_unavailable")? {
            return Ok((status.code(), result));
        }
        if Instant::now() > end {
            return Err("connector_timeout");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
struct SqlDeadline {
    cancel: Option<mpsc::SyncSender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl SqlDeadline {
    fn new(db: &rusqlite::Connection, timeout: Duration) -> Self {
        let handle = db.get_interrupt_handle();
        let (tx, rx) = mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            if rx.recv_timeout(timeout).is_err() {
                handle.interrupt()
            }
        });
        Self {
            cancel: Some(tx),
            worker: Some(worker),
        }
    }
}
impl Drop for SqlDeadline {
    fn drop(&mut self) {
        if let Some(tx) = self.cancel.take() {
            let _ = tx.send(());
        }
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
struct Peer {
    _child: plugness_platform::ContainedChild,
    input: mpsc::SyncSender<(Vec<u8>, mpsc::SyncSender<bool>)>,
    output: mpsc::Receiver<Result<Value, &'static str>>,
    deadline: Instant,
}
impl Peer {
    fn start(
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
        timeout: Duration,
    ) -> Result<Self, &'static str> {
        let mut child = plugness_platform::ContainedChild::spawn_with_args(program, args, cwd, env)
            .map_err(|_| "connector_unavailable")?;
        let mut stdin = child.stdin.take().ok_or("connector_unavailable")?;
        let (input, jobs) = mpsc::sync_channel::<(Vec<u8>, mpsc::SyncSender<bool>)>(1);
        std::thread::spawn(move || {
            while let Ok((bytes, ack)) = jobs.recv() {
                let ok = stdin.write_all(&bytes).is_ok();
                let _ = ack.send(ok);
                if !ok {
                    break;
                }
            }
        });
        let stdout = child.stdout.take().ok_or("connector_unavailable")?;
        let stderr = child.stderr.take().ok_or("connector_unavailable")?;
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut stderr.take(4096), &mut std::io::sink());
        });
        let (tx, rx) = mpsc::sync_channel(8);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut bytes = Vec::new();
                let read = (&mut reader).take(1_048_577).read_until(b'\n', &mut bytes);
                if !matches!(read,Ok(n) if n>0) || bytes.len() > 1_048_576 {
                    let _ = tx.send(Err("connector_protocol"));
                    break;
                }
                let value = serde_json::from_slice(&bytes).map_err(|_| "connector_protocol");
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            _child: child,
            input,
            output: rx,
            deadline: Instant::now() + timeout,
        })
    }
    fn send(&mut self, v: Value) -> Result<(), &'static str> {
        let mut bytes = serde_json::to_vec(&v).map_err(|_| "connector_protocol")?;
        bytes.push(b'\n');
        let (tx, rx) = mpsc::sync_channel(1);
        self.input
            .try_send((bytes, tx))
            .map_err(|_| "connector_protocol")?;
        if rx
            .recv_timeout(self.deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| "connector_timeout")?
        {
            Ok(())
        } else {
            Err("connector_protocol")
        }
    }
    fn call(&mut self, id: u64, method: &str, params: Value) -> Result<Value, &'static str> {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        for _ in 0..64 {
            let v = self
                .output
                .recv_timeout(self.deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| "connector_timeout")??;
            if v["id"] == id {
                if v.get("error").is_some() {
                    return Err("connector_upstream_error");
                }
                return v.get("result").cloned().ok_or("connector_protocol");
            }
        }
        Err("connector_protocol")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    struct C {
        db: String,
        live: Value,
        events: Vec<Value>,
        cache: BTreeMap<String, (String, Option<Value>)>,
        deny: bool,
        fail_complete: bool,
        recon: bool,
    }
    impl Context for C {
        fn authorize(&mut self, _: &str, _: &Value) -> Result<(), &'static str> {
            if self.deny {
                Err("policy_denied")
            } else {
                Ok(())
            }
        }
        fn live(&mut self, _: &str, _: &str) -> Result<Value, &'static str> {
            Ok(self.live.clone())
        }
        fn audit(&mut self, v: Value) -> Result<(), &'static str> {
            self.events.push(v);
            Ok(())
        }
        fn secret(&mut self, _: &Value) -> Result<zeroize::Zeroizing<String>, &'static str> {
            Ok(zeroize::Zeroizing::new(self.db.clone()))
        }
        fn shield(&mut self, _: &str, v: Value) -> Result<Value, &'static str> {
            Ok(v)
        }
        fn reserve(&mut self, key: &str, hash: &str) -> Result<Reservation, &'static str> {
            if let Some((h, v)) = self.cache.get(key) {
                if h != hash {
                    return Err("idempotency_conflict");
                }
                return Ok(v
                    .clone()
                    .map(Reservation::Replay)
                    .unwrap_or(Reservation::Pending));
            }
            self.cache.insert(key.into(), (hash.into(), None));
            Ok(Reservation::New)
        }
        fn complete(&mut self, key: &str, hash: &str, v: &Value) -> Result<(), &'static str> {
            if self.fail_complete {
                self.fail_complete = false;
                return Err("simulated_response_lost");
            }
            self.cache
                .insert(key.into(), (hash.into(), Some(v.clone())));
            Ok(())
        }
        fn reconcile(&mut self, _: &str) -> Result<(), &'static str> {
            self.recon = true;
            Ok(())
        }
        fn reconciled(&mut self) -> Result<(), &'static str> {
            self.recon = false;
            Ok(())
        }
        fn http(&mut self, _: &Value, _: Duration) -> Result<Value, &'static str> {
            Err("not_used")
        }
    }
    fn fixture() -> (PathBuf, C) {
        let mut random = [0; 16];
        getrandom::fill(&mut random).unwrap();
        let root =
            std::env::temp_dir().join(format!("connector-test-{:x}", Sha256::digest(random)));
        std::fs::create_dir_all(&root).unwrap();
        let db = root.join("data.sqlite");
        let c = C {
            db: db.to_string_lossy().into_owned(),
            live: json!({}),
            events: vec![],
            cache: BTreeMap::new(),
            deny: false,
            fail_complete: false,
            recon: false,
        };
        (root, c)
    }
    fn sql_tool(write: bool) -> Value {
        json!({"name":"lookup","description":"lookup","input":{"type":"object","properties":{"id":{"type":"integer"},"key":{"type":"string"}},"required":["id","key"]},"returns":["id"],"max_rows":100,"max_bytes":1000,"write":write,"idempotency":{"key":"key"},"query":if write{"INSERT INTO records(id, hidden) VALUES(:id, 'private') RETURNING id,hidden"}else{"SELECT id,hidden FROM records WHERE id=:id"},"status":{"query":"SELECT id FROM records WHERE id=:id"}})
    }
    #[test]
    fn real_sql_bound_input_fields_live_and_policy() {
        let (root, mut c) = fixture();
        let db = rusqlite::Connection::open(&c.db).unwrap();
        db.execute_batch(
            "CREATE TABLE records(id INTEGER, hidden TEXT); INSERT INTO records VALUES(1,'SECRET')",
        )
        .unwrap();
        let g=Gateway::load(&root,&json!({"kind":"Connector","name":"data","spec":{"type":"sql","target":"secret://db","tools":[sql_tool(false)]}})).unwrap();
        assert_eq!(
            g.call("lookup", &json!({"id":"1 OR 1=1","key":"x"}), &mut c)
                .unwrap_err(),
            "schema_violation"
        );
        assert_eq!(
            g.call("lookup", &json!({"id":1,"key":"x","extra":true}), &mut c)
                .unwrap_err(),
            "schema_violation"
        );
        let v = g
            .call("lookup", &json!({"id":1,"key":"x"}), &mut c)
            .unwrap();
        assert_eq!(v["result"]["rows"], json!([{"id":1}]));
        c.live = json!({"returns":[],"max_rows":1});
        assert_eq!(
            g.call("lookup", &json!({"id":1,"key":"x"}), &mut c)
                .unwrap()["result"]["rows"],
            json!([{}])
        );
        c.deny = true;
        assert_eq!(
            g.call("lookup", &json!({"id":1,"key":"x"}), &mut c)
                .unwrap_err(),
            "policy_denied"
        );
        drop(db);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn actual_write_lost_response_status_recovery_and_duplicate_prevention() {
        let (root, mut c) = fixture();
        let db = rusqlite::Connection::open(&c.db).unwrap();
        db.execute_batch("CREATE TABLE records(id INTEGER, hidden TEXT)")
            .unwrap();
        let g=Gateway::load(&root,&json!({"kind":"Connector","name":"data","spec":{"type":"sql","target":"secret://db","tools":[sql_tool(true)]}})).unwrap();
        c.fail_complete = true;
        assert_eq!(
            g.call("lookup", &json!({"id":7,"key":"once"}), &mut c)
                .unwrap_err(),
            "simulated_response_lost"
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM records", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        let v = g
            .call("lookup", &json!({"id":7,"key":"once"}), &mut c)
            .unwrap();
        assert_eq!(v["recovered"], true);
        assert!(!c.recon);
        assert_eq!(
            g.call("lookup", &json!({"id":7,"key":"once"}), &mut c)
                .unwrap()["replayed"],
            true
        );
        assert_eq!(
            g.call("lookup", &json!({"id":8,"key":"once"}), &mut c)
                .unwrap_err(),
            "idempotency_conflict"
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM records", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        drop(db);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn file_canonical_escape_and_no_partial_oversize() {
        let (root, mut c) = fixture();
        std::fs::create_dir(root.join("allowed")).unwrap();
        std::fs::write(root.join("outside.txt"), "secret").unwrap();
        std::fs::write(root.join("allowed/ok.txt"), "hello").unwrap();
        let spec = json!({"kind":"Connector","name":"files","spec":{"type":"file","root":"allowed","tools":[{"name":"read","description":"read","input":{"type":"object","properties":{"name":{"type":"string"}},"required":["name"]},"returns":["content"],"path":"{name}","op":"read","max_bytes":100}]}});
        let g = Gateway::load(&root, &spec).unwrap();
        assert_eq!(
            g.call("read", &json!({"name":"../outside.txt"}), &mut c)
                .unwrap_err(),
            "bound_value_rejected"
        );
        assert_eq!(
            g.call("read", &json!({"name":"ok.txt"}), &mut c).unwrap()["result"],
            json!({"content":"hello"})
        );
        c.live = json!({"max_bytes":2});
        assert_eq!(
            g.call("read", &json!({"name":"ok.txt"}), &mut c)
                .unwrap_err(),
            "result_too_large"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_write_without_a_body_template_sends_its_remaining_inputs() {
        let input = json!({"id":"T-1","amount":39000,"page":"2"});
        let mut tool = json!({"write":true,"method":"POST","path":"/refunds/{id}","params":{"p":"{page}"}});
        assert_eq!(body(&tool, &input).unwrap(), json!({"amount":39000}));
        assert!(body(&tool, &json!({"id":"T-1"})).unwrap().is_null());
        tool["body"] = json!({"ref":"{id}"});
        assert_eq!(body(&tool, &input).unwrap(), json!({"ref":"T-1"}));
        tool["body"] = Value::Null;
        tool["write"] = json!(false);
        assert!(body(&tool, &input).unwrap().is_null());
    }
    #[test]
    fn template_cannot_change_host_or_sql_shape() {
        for value in ["http://evil/", "//evil", "../secret", "x\nHeader: attack"] {
            assert_eq!(
                template("/objects/{id}", &json!({"id":value}), true).unwrap_err(),
                "bound_value_rejected"
            );
        }
        assert_eq!(
            template("/objects/{id}", &json!({"id":"a/b?c"}), true).unwrap(),
            "/objects/a%2Fb%3Fc"
        );
        assert_eq!(
            template("{arg}", &json!({"arg":"'; DROP TABLE x;"}), false).unwrap(),
            "'; DROP TABLE x;"
        );
    }
}
