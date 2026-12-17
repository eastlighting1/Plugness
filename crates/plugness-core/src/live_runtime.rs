//! Authenticated operator Live/control boundary. Start values come from persisted
//! session pins or the active snapshot, never from request-supplied configuration.
use crate::{backend::Adapter, operator_auth::Operator, sqlite_store::Store};
use plugness_ir::{
    canonical,
    live_binding::{Catalog, Resource},
    live_merge,
    trail_mask::Secret,
    trail_record::Event,
};
use plugness_types::{DomainId, Name};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct Error(pub &'static str);
thread_local! {
    /// What the last refused change asked for, for the answer to the operator.
    static DETAIL: std::cell::RefCell<Option<Value>> = const { std::cell::RefCell::new(None) };
}
pub fn take_detail() -> Option<Value> {
    DETAIL.with(std::cell::RefCell::take)
}
/// The first rule that asks for more than the start rules give. A session always
/// applies the stricter of both rule sets, so such a rule could never take effect.
fn relaxed_rule(start: &Value, proposed: &Value) -> Option<Value> {
    let level = |rule: &Value| match rule["decide"].as_str() {
        Some("allow") => 0,
        Some("ask") => 1,
        _ => 2,
    };
    let when = |rule: &Value| rule.get("match").cloned().unwrap_or(Value::Null);
    let covers = |outer: &Value, inner: &Value| {
        let (Some(pattern), Some(tool)) = (outer["tool"].as_str(), inner["tool"].as_str()) else {
            return false;
        };
        (pattern == tool || plugness_ir::policy_condition::glob_match(pattern, tool))
            && (when(outer).is_null() || when(outer) == when(inner))
    };
    let start = start.as_array()?;
    let proposed = proposed.as_array()?;
    for rule in proposed {
        if start.iter().any(|s| {
            s["tool"] == rule["tool"] && when(s) == when(rule) && level(s) <= level(rule)
        }) {
            continue;
        }
        let Some(limit) = start
            .iter()
            .filter(|s| level(s) > level(rule) && covers(s, rule))
            .max_by_key(|s| level(s))
        else {
            continue;
        };
        let effective = proposed
            .iter()
            .filter(|p| covers(p, rule))
            .chain([limit])
            .max_by_key(|p| level(p))?;
        return Some(json!({"rule":limit["id"],"requested":rule["decide"],"start":limit["decide"],"effective":effective["decide"]}));
    }
    None
}
pub struct Service<'a> {
    pub root: &'a Path,
    pub store: &'a mut Store,
    pub domain: &'a DomainId,
    pub clock: i64,
    pub secrets: &'a [Secret],
}
fn text<'a>(p: &'a Value, key: &str) -> Result<&'a str, Error> {
    p[key].as_str().ok_or(Error("invalid_params"))
}
fn backend(e: crate::backend::Error) -> Error {
    Error(e.reason)
}
struct Target {
    scope: &'static str,
    id: String,
    session: Option<Name>,
    record: Option<Value>,
    ir: Value,
    snapshot: String,
}
impl Target {
    fn scope_value(&self, domain: &DomainId) -> Value {
        json!({"domain":domain.as_str(),"session":self.session.as_ref().map(Name::as_str)})
    }
    fn project(&self) -> Result<&Value, Error> {
        self.ir["resources"]
            .as_array()
            .and_then(|a| a.iter().find(|r| r["kind"] == "Project"))
            .map(|r| &r["spec"])
            .ok_or(Error("snapshot_invalid"))
    }
    fn catalog(&self) -> Result<Catalog, Error> {
        let resources = self.ir["resources"]
            .as_array()
            .ok_or(Error("snapshot_invalid"))?;
        let rows = resources
            .iter()
            .map(|r| {
                Ok(Resource {
                    kind: text(r, "kind")?,
                    name: text(r, "name")?,
                    spec: &r["spec"],
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Catalog::compile(&rows).map_err(Error)
    }
}
impl Service<'_> {
    // Class changes use the same P1 approval timeout as other human decisions.
    // Capture it only when creating a request; existing request deadlines remain fixed.
    fn approval_timeout(&self, target: &Target, scope_values: &BTreeMap<String, Value>) -> Result<i64, Error> {
        let project = target.ir["resources"].as_array()
            .and_then(|rows| rows.iter().find(|r| r["kind"] == "Project"))
            .ok_or(Error("snapshot_invalid"))?;
        let key = format!("Project/{}:spec.approvals.timeout", text(project, "name")?);
        let mut values = BTreeMap::new();
        if let Some(session) = &target.session {
            let captured = crate::live_capture::capture(self.root, self.domain, session)
                .map_err(|_| Error("live_corrupt"))?;
            let inspected = crate::live_inspection::inspect(&captured, self.domain, session)
                .map_err(|_| Error("live_corrupt"))?;
            let selected = inspected.session.as_ref().and_then(|v| v.values.get(&key))
                .or_else(|| inspected.domain.as_ref().and_then(|v| v.values.get(&key)));
            if let Some(value) = selected { values.insert(key.clone(), value.clone()); }
        } else if let Some(value) = scope_values.get(&key) {
            // The caller already read/validated this Domain scope under its writer lock.
            // A Domain-only operation must not inspect an unrelated invented session.
            values.insert(key.clone(), value.clone());
        }
        let effective = target.catalog()?.effective_values(&values, &BTreeMap::new()).map_err(Error)?;
        let value = effective.get(&key).map(|v| &v.value).unwrap_or(&project["spec"]["approvals"]["timeout"]);
        value.as_str().ok_or(Error("schema_invalid"))?.parse::<plugness_types::Duration>()
            .map_err(|_| Error("schema_invalid"))?.as_millis().try_into()
            .map_err(|_| Error("schema_invalid"))
    }
    pub fn dispatch(
        &mut self,
        operator: &Operator<'_>,
        method: &str,
        params: &Value,
    ) -> Result<Value, Error> {
        operator
            .run(|| self.authorized(method, params))
            .map_err(|_| Error("operator_token_required"))?
    }
    fn target(&mut self, p: &Value, mutation: bool) -> Result<Target, Error> {
        let scope = text(p, "scope")?;
        let (scope, id, session, record, digest) = match scope {
            "domain" => {
                let id = p
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or(self.domain.as_str());
                if id != self.domain.as_str() {
                    return Err(Error("wrong_domain"));
                }
                let digest = crate::active_reference::read(self.root)
                    .map_err(|_| Error("snapshot_invalid"))?
                    .ok_or(Error("snapshot_absent"))?;
                ("domain", id.into(), None, None, digest)
            }
            "session" => {
                let session: Name = text(p, "id")?
                    .parse()
                    .map_err(|_| Error("invalid_params"))?;
                let record = crate::session_record::read(self.root, self.domain, &session)
                    .map_err(|_| Error("session_absent"))?;
                let task = self
                    .store
                    .session_task(self.domain, text(&record, "task_id")?)
                    .map_err(|_| Error("session_absent"))?;
                if mutation && matches!(task.state.as_str(), "done" | "failed" | "cancelled") {
                    return Err(Error("session_ended"));
                }
                let digest = text(&record, "snapshot_id")?
                    .parse()
                    .map_err(|_| Error("snapshot_invalid"))?;
                (
                    "session",
                    session.as_str().into(),
                    Some(session),
                    Some(record),
                    digest,
                )
            }
            _ => return Err(Error("invalid_params")),
        };
        let ir = if let Some(record)=record.as_ref(){crate::session_snapshot::load_record(self.root,record,&digest).map_err(|_|Error("snapshot_invalid"))?}else{crate::snapshot_store::load_artifacts(self.root,&digest).map_err(|_|Error("snapshot_invalid"))?};
        Ok(Target {
            scope,
            id,
            session,
            record,
            ir,
            snapshot: digest.as_str().into(),
        })
    }
    fn audit(
        &mut self,
        target: &Target,
        kind: &str,
        revision: u64,
        payload: Value,
    ) -> Result<u64, Error> {
        let event = Event {
            kind: kind.into(),
            time: self.clock,
            session: target.session.as_ref().map(|s| s.as_str().into()),
            task: target
                .record
                .as_ref()
                .and_then(|r| r["task_id"].as_str())
                .map(str::to_owned),
            attempt: target
                .record
                .as_ref()
                .and_then(|r| r["attempt_id"].as_str())
                .map(str::to_owned),
            actor: "operator".into(),
            live_revision: revision,
            payload,
        };
        self.store
            .append_event_with_secrets(
                self.domain,
                event,
                self.secrets,
                crate::trail_store::PayloadStorage::Full,
            )
            .map_err(|_| Error("trail_write_failed"))?["seq"]
            .as_u64()
            .ok_or(Error("trail_write_failed"))
    }
    /// A control command of a Main Agent. The caller has proved that the session
    /// belongs to a Sub-agent of that Main.
    pub(crate) fn from_main(&mut self, params: &Value) -> Result<Value, Error> {
        self.issued("control.send", params, "main_agent")
    }
    /// Apply the change that an operator has just approved. The request keeps what
    /// was asked for, so an approval is enough and nobody has to ask again.
    pub(crate) fn apply_approved(&mut self, id: &str) -> Option<Result<Value, Error>> {
        let sequence = id.parse::<plugness_ir::approval::ApprovalId>().ok()?.sequence();
        let tx = self.store.connection.unchecked_transaction().ok()?;
        let asked = crate::trail_store::read_in(&tx, self.domain, sequence).ok()??;
        drop(tx);
        if asked["payload"]["kind"] != "live_change" {
            return None;
        }
        let change = &asked["payload"]["change"];
        let method = change["method"].as_str()?;
        let mut params = change["params"].clone();
        if method == "live.set" {
            params["approval_id"] = json!(id);
        }
        Some(self.issued(
            method,
            &params,
            change["issuer"].as_str().unwrap_or("operator"),
        ))
    }
    fn authorized(&mut self, method: &str, p: &Value) -> Result<Value, Error> {
        self.issued(method, p, "operator")
    }
    fn issued(&mut self, method: &str, p: &Value, issuer: &str) -> Result<Value, Error> {
        if !p.is_object() || !crate::session_store::time(self.clock) {
            return Err(Error("invalid_params"));
        }
        let mut files = crate::backend_live::Files::open(self.root).map_err(backend)?;
        // Serialize the validation+revision proposal across all operator writers.
        // The adapter also checks per-scope CAS and the global history revision.
        let _lock = files.operator_lock().map_err(backend)?;
        let deadline = Instant::now() + Duration::from_secs(2);
        files
            .call(self.domain, "recover", &json!({}), deadline)
            .map_err(backend)?;
        recover_audit(self.root, self.store, self.domain, self.clock, self.secrets)?;
        match method {
            "live.history" => {
                if p.as_object()
                    .unwrap()
                    .keys()
                    .any(|k| !matches!(k.as_str(), "scope" | "id" | "from" | "from_revision" | "limit"))
                {
                    return Err(Error("invalid_params"));
                }
                let from = p.get("from_revision").or(p.get("from")).cloned().unwrap_or(json!(1));
                // The command line gives a number as it was typed.
                let from = from.as_str().and_then(|s| s.parse::<u64>().ok()).map_or(from.clone(), |n| json!(n));
                let limit = p.get("limit").cloned().unwrap_or(json!(100));
                let raw = files
                    .call(
                        self.domain,
                        "history_read",
                        &json!({"from_revision":from,"limit":limit}),
                        deadline,
                    )
                    .map_err(backend)?;
                let scope = p.get("scope").and_then(Value::as_str);
                if scope.is_some_and(|s| !matches!(s, "domain" | "session")) {
                    return Err(Error("invalid_params"));
                }
                let mut entries = vec![];
                for row in raw["entries"].as_array().ok_or(Error("live_corrupt"))? {
                    let kind = if row["scope"]["session"].is_null() {
                        "domain"
                    } else {
                        "session"
                    };
                    if scope.is_some_and(|s| s != kind)
                        || p.get("id").is_some_and(|id| *id != row["scope"][kind])
                    {
                        continue;
                    }
                    for (key, change) in row["keys"].as_object().ok_or(Error("live_corrupt"))? {
                        entries.push(json!({"revision":row["rev"],"time":row["time"],"scope":row["scope"],"key_path":key,"before":change["before"],"after":change["after"],"issuer":row["actor"],"approval_id":row["approval_id"]}));
                    }
                }
                Ok(
                    json!({"entries":entries,"complete":raw["entries"].as_array().unwrap().len() < limit.as_u64().unwrap_or(0) as usize}),
                )
            }
            "live.get" | "live.set" | "control.send" => {
                let tp = if method == "control.send" {
                    json!({"scope":"session","id":text(p,"session")?})
                } else {
                    p.clone()
                };
                let target = self.target(&tp, method == "live.set")?;
                let old = files
                    .call(
                        self.domain,
                        "read",
                        &json!({"scope":target.scope,"id":target.id}),
                        deadline,
                    )
                    .map_err(backend)?;
                let mut values: BTreeMap<String, Value> =
                    serde_json::from_value(old["values"].clone())
                        .map_err(|_| Error("live_corrupt"))?;
                if method == "live.get" {
                    let resources = values
                        .iter()
                        .filter(|(k, _)| !k.starts_with("control.") && !k.starts_with("Policy/"))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                    let mut effective = target
                        .catalog()?
                        .effective_values(&resources, &BTreeMap::new())
                        .map_err(Error)?
                        .into_iter()
                        .map(|(k, v)| (k, v.value))
                        .collect::<BTreeMap<_, _>>();
                    let inspection_session = target.session.clone().unwrap_or_else(|| {
                        "operator-view".parse().expect("valid fixed session name")
                    });
                    let captured =
                        crate::live_capture::capture(self.root, self.domain, &inspection_session)
                            .map_err(|_| Error("live_corrupt"))?;
                    let inspected = crate::live_inspection::inspect(
                        &captured,
                        self.domain,
                        &inspection_session,
                    )
                    .map_err(|_| Error("live_corrupt"))?;
                    let document = if target.scope == "session" {
                        inspected.session.as_ref()
                    } else {
                        inspected.domain.as_ref()
                    };
                    if let Some(document) = document {
                        for (key, id) in &document.approvals {
                            let value = document.values.get(key).ok_or(Error("live_corrupt"))?;
                            let id = id.parse().map_err(|_| Error("live_corrupt"))?;
                            self.store
                                .verify_live_change(
                                    self.domain,
                                    &id,
                                    &subject(
                                        self.domain,
                                        &target.snapshot,
                                        target.session.as_ref().map(Name::as_str),
                                        key,
                                        value,
                                    ),
                                )
                                .map_err(|_| Error("live_corrupt"))?;
                            effective.insert(key.clone(), value.clone());
                        }
                    }
                    return Ok(
                        json!({"revision":old["revision"],"values":values,"effective":effective}),
                    );
                }
                let rev = files
                    .call(self.domain, "revision", &json!({}), deadline)
                    .map_err(backend)?["revision"]
                    .as_u64()
                    .and_then(|r| r.checked_add(1))
                    .ok_or(Error("live_corrupt"))?;
                let (key, value, point, needs_approval, control) = if method == "control.send" {
                    let (key, value, point) = self.control(&target, p, &values, rev, issuer)?;
                    (
                        key,
                        value,
                        point,
                        text(p, "command")? == "change-class",
                        Some(text(p, "command")?.to_owned()),
                    )
                } else {
                    if p.as_object().unwrap().keys().any(|k| {
                        !matches!(
                            k.as_str(),
                            "scope" | "id" | "key_path" | "value" | "approval_id"
                        )
                    }) {
                        return Err(Error("invalid_params"));
                    }
                    let key = text(p, "key_path")?.to_owned();
                    let value = p.get("value").ok_or(Error("invalid_params"))?.clone();
                    let (point, needs) = self.validate_value(&target, &key, &value, &values)?;
                    (key, value, point, needs, None)
                };
                let subject = subject(
                    self.domain,
                    &target.snapshot,
                    target.session.as_ref().map(Name::as_str),
                    &key,
                    &value,
                );
                let mut approval = p
                    .get("approval_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                if needs_approval && approval.is_none() && control.is_some() {
                    let digest = canonical::hash(&subject).map_err(|_| Error("schema_invalid"))?;
                    approval=self.store.connection.query_row("SELECT approval_id FROM approvals WHERE domain=?1 AND kind='live_change' AND status='approved' AND subject_digest=?2 AND expires>?3 ORDER BY requested DESC LIMIT 1",rusqlite::params![self.domain.as_str(),digest,self.clock],|r|r.get(0)).optional().map_err(|_|Error("approval_read_failed"))?;
                }
                if needs_approval {
                    if let Some(id) = &approval {
                        self.store
                            .consume_live_change(
                                self.domain,
                                &id.parse().map_err(|_| Error("invalid_params"))?,
                                &subject,
                                self.clock,
                            )
                            .map_err(|_| Error("live_approval_required"))?;
                    } else {
                        let approval_timeout = self.approval_timeout(&target, &values)?;
                        let id = self
                            .store
                            .request_live_change(
                                self.domain,
                                target.session.as_ref(),
                                &subject,
                                &match p.get("class").and_then(Value::as_str) {
                                    Some(class) if control.is_some() => {
                                        format!("Change the Class of {} to {class}", target.id)
                                    }
                                    _ => format!("Live change: {key}"),
                                },
                                &json!({"method":method,"params":p,"issuer":issuer}),
                                self.clock,
                                approval_timeout,
                            )
                            .map_err(|_| Error("approval_write_failed"))?;
                        return Ok(
                            json!({"approval_required":true,"request_id":id,"applied":false}),
                        );
                    }
                } else if approval.is_some() {
                    return Err(Error("invalid_params"));
                }
                let previous = values
                    .insert(key.clone(), value.clone())
                    .unwrap_or(Value::Null);
                let mut keys = json!({key.clone():{"before":previous,"after":value}});
                if control.as_deref() == Some("resume") && p.get("clear_steer").is_some() {
                    let old_pause = values
                        .insert("control.pause".into(), json!(false))
                        .unwrap_or(Value::Null);
                    keys["control.pause"] = json!({"before":old_pause,"after":false});
                }
                let digest =
                    canonical::hash(&json!(values)).map_err(|_| Error("schema_invalid"))?;
                let scope = target.scope_value(self.domain);
                let entry = json!({"rev":rev,"time":self.clock,"scope":scope,"actor":issuer,"op":"set","keys":keys,"approval_id":approval,"file_sha256":digest});
                // Intent is durable before any Live publication. A failed publication
                // cannot leave an accepted=true command record or invoke a driver.
                if let Some(command) = &control {
                    self.audit(
                        &target,
                        "control",
                        old["revision"].as_u64().unwrap_or(0),
                        json!({"command":command,"issuer":issuer,"accepted":false,"reason":"pending_publication"}),
                    )?;
                }
                crate::external_sync::live_ready(self.root, self.store, self.domain)
                    .map_err(|_| Error("backend_unavailable"))?;
                files.call(self.domain,"write",&json!({"scope":target.scope,"id":target.id,"expected_revision":old["revision"],"values":values,"history_entry":entry}),deadline).map_err(backend)?;
                let seq=self.audit(&target,"config_change",rev,json!({"revision":rev,"scope":scope,"keys":keys,"before_digest":canonical::hash(&old["values"]).map_err(|_|Error("live_corrupt"))?,"after_digest":digest,"approval_id":approval,"recovered":false}))?;
                crate::external_sync::live_changed(self.root, self.store, self.domain);
                if let Some(command) = control {
                    let state = if values.get("control.stop") == Some(&json!(true)) {
                        "stopping"
                    } else if values.get("control.pause") == Some(&json!(true)) {
                        "paused"
                    } else {
                        "active"
                    };
                    self.audit(
                        &target,
                        "control",
                        rev,
                        json!({"command":command,"issuer":issuer,"accepted":true,"reason":null,"state":state}),
                    )?;
                    return Ok(
                        json!({"revision":rev,"state":state,"apply_point":point,"accepted":true,"command":command,"trail_seq":seq,"live_revision":rev,"control_state":state}),
                    );
                }
                Ok(
                    json!({"revision":rev,"previous":previous,"applied_at_point":point,"effective":value}),
                )
            }
            _ => Err(Error("method_not_found")),
        }
    }
    fn validate_value(
        &self,
        target: &Target,
        key: &str,
        value: &Value,
        old: &BTreeMap<String, Value>,
    ) -> Result<(&'static str, bool), Error> {
        if key.starts_with("control.") {
            plugness_ir::live_control::validate_write(key, value).map_err(|e| {
                Error(match e {
                    plugness_ir::live_control::Error::StopReset => "relaxation_beyond_start",
                    plugness_ir::live_control::Error::UnsupportedClass => "live_approval_required",
                    _ => "schema_invalid",
                })
            })?;
            return Ok((if key == "control.stop" { "P1" } else { "P2" }, false));
        }
        let mut proposed = old
            .iter()
            .filter(|(k, _)| !k.starts_with("control."))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect::<BTreeMap<_, _>>();
        proposed.insert(key.into(), value.clone());
        let bindings = target.catalog()?.bind(&proposed).map_err(|e| {
            Error(if e == "immutable_field" {
                e
            } else {
                "schema_invalid"
            })
        })?;
        let b = bindings
            .iter()
            .find(|b| b.key == key)
            .ok_or(Error("schema_invalid"))?;
        if key.starts_with("Budget/") {
            let path = key.split_once(':').ok_or(Error("schema_invalid"))?.1;
            for field in ["session_usd", "task_usd", "domain_usd", "day_usd"] {
                let proposed = if path == "spec.limits" {
                    value.get(field)
                } else if path == format!("spec.limits.{field}") {
                    Some(value)
                } else {
                    None
                };
                if let Some(proposed) = proposed {
                    if let Some(cap) = target.project()?["limits"]["budget"][field].as_str() {
                        let cap: plugness_types::UsdAmount =
                            cap.parse().map_err(|_| Error("schema_invalid"))?;
                        let amount = proposed
                            .as_str()
                            .and_then(|v| v.parse::<plugness_types::UsdAmount>().ok());
                        if amount.is_none_or(|v| v > cap) {
                            return Err(Error("relaxation_beyond_start"));
                        }
                    }
                }
            }
        }
        let kind = b.merge_kind().map_err(Error)?;
        if kind == live_merge::MergeKind::StricterPolicy {
            if let Some(mut detail) = relaxed_rule(&b.start, value) {
                detail["key"] = json!(key);
                DETAIL.with(|cell| cell.replace(Some(detail)));
                return Err(Error("relaxation_beyond_start"));
            }
            return Ok((b.apply, false));
        }
        let effective = live_merge::effective(&kind, &b.start, None, Some(value))
            .map_err(|_| Error("schema_invalid"))?;
        if effective.approval_pending {
            return Ok((b.apply, true));
        }
        if effective.value != *value {
            return Err(Error("relaxation_beyond_start"));
        }
        Ok((b.apply, false))
    }
    fn control(
        &mut self,
        target: &Target,
        p: &Value,
        values: &BTreeMap<String, Value>,
        rev: u64,
        issuer: &str,
    ) -> Result<(String, Value, &'static str), Error> {
        if p.as_object().unwrap().keys().any(|k| {
            !matches!(
                k.as_str(),
                "session" | "command" | "text" | "class" | "clear_steer"
            )
        }) {
            return Err(Error("invalid_params"));
        }
        let command = text(p, "command")?;
        if !["stop", "pause", "resume", "steer", "change-class"].contains(&command) {
            return Err(Error("control_unknown_command"));
        }
        let project = target.project()?;
        let allowed = project["control"]["allow"]
            .as_array()
            .is_some_and(|a| a.contains(&json!(command)))
            && project["control"]["issuers"]
                .as_array()
                .is_some_and(|a| a.contains(&json!(issuer)));
        let stopped = values.get("control.stop") == Some(&json!(true));
        let ended = if let Some(record) = &target.record {
            let task = self
                .store
                .session_task(self.domain, text(record, "task_id")?)
                .map_err(|_| Error("session_absent"))?;
            matches!(task.state.as_str(), "done" | "failed" | "cancelled")
        } else {
            false
        };
        let paused = values.get("control.pause") == Some(&json!(true));
        let refused = if !allowed {
            Some("control_issuer_denied")
        } else if stopped {
            Some(if ended {
                "already_stopped"
            } else {
                "already_stopping"
            })
        } else if ended {
            Some("session_ended")
        } else if command == "pause" && paused {
            Some("already_paused")
        } else if command == "resume" && !paused && p.get("clear_steer").is_none() {
            Some("not_paused")
        } else {
            None
        };
        if let Some(reason) = refused {
            self.audit(
                target,
                "control",
                rev - 1,
                json!({"command":command,"issuer":issuer,"accepted":false,"reason":reason}),
            )?;
            return Err(Error(reason));
        }
        match command {
            "stop" => Ok(("control.stop".into(), json!(true), "P1")),
            "pause" => Ok(("control.pause".into(), json!(true), "P2")),
            "resume" if p.get("clear_steer").is_none() => {
                Ok(("control.pause".into(), json!(false), "P2"))
            }
            "steer" | "resume" => {
                let mut directives = values
                    .get("control.steer")
                    .cloned()
                    .unwrap_or(json!([]))
                    .as_array()
                    .ok_or(Error("live_corrupt"))?
                    .clone();
                if command == "resume" {
                    let id = text(p, "clear_steer")?;
                    let count = directives.len();
                    directives.retain(|d| d["id"] != id);
                    if count == directives.len() {
                        return Err(Error("control_bad_state"));
                    }
                } else {
                    let text = text(p, "text")?;
                    if text.len() > plugness_ir::live_control::STEER_MAX_BYTES
                        || directives.len() >= 8
                    {
                        return Err(Error("invalid_params"));
                    }
                    let capture = crate::live_capture::capture(
                        self.root,
                        self.domain,
                        target.session.as_ref().ok_or(Error("invalid_params"))?,
                    )
                    .map_err(|_| Error("live_corrupt"))?;
                    let history = plugness_ir::live_history::History::parse(
                        capture.history.as_deref().unwrap_or_default(),
                    )
                    .map_err(|_| Error("live_corrupt"))?;
                    let max = history
                        .entries()
                        .iter()
                        .filter(|e| e.scope.session.as_deref() == Some(target.id.as_str()))
                        .filter_map(|e| e.keys.get("control.steer"))
                        .flat_map(|c| [&c.before, &c.after])
                        .filter_map(Value::as_array)
                        .flatten()
                        .filter_map(|d| {
                            d["id"]
                                .as_str()?
                                .strip_prefix("steer-")?
                                .parse::<u64>()
                                .ok()
                        })
                        .max()
                        .unwrap_or(0);
                    let number = max.checked_add(1).ok_or(Error("live_corrupt"))?;
                    directives.push(json!({"id":format!("steer-{number}"),"text":text,"rev":rev}));
                }
                Ok(("control.steer".into(), json!(directives), "P2"))
            }
            "change-class" => {
                let class = text(p, "class")?;
                if !project["classes"]
                    .as_object()
                    .is_some_and(|m| m.contains_key(class))
                {
                    return Err(Error("invalid_params"));
                }
                Ok(("control.class".into(), json!({"name":class}), "P2"))
            }
            _ => Err(Error("control_unknown_command")),
        }
    }
}

/// Stable approval binding shared by writers and decision-time readers.
pub(crate) fn subject(
    domain: &DomainId,
    snapshot: &str,
    session: Option<&str>,
    key: &str,
    value: &Value,
) -> Value {
    json!({"domain":domain.as_str(),"snapshot":snapshot,"session":session,"key":key,"value":value})
}

/// Backfill only validated committed history generations missing from Trail.
/// Caller holds the operator writer lock; a recovery error denies subsequent work.
fn recover_audit(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    clock: i64,
    secrets: &[Secret],
) -> Result<(), Error> {
    let capture = crate::live_capture::capture(
        root,
        domain,
        &"live-recovery".parse().map_err(|_| Error("live_corrupt"))?,
    )
    .map_err(|_| Error("live_corrupt"))?;
    let history =
        plugness_ir::live_history::History::parse(capture.history.as_deref().unwrap_or_default())
            .map_err(|_| Error("live_corrupt"))?;
    let mut before = BTreeMap::new();
    for entry in history.entries() {
        if &entry.scope.domain != domain {
            continue;
        }
        let scope = entry.scope.to_value();
        let key = canonical::hash(&scope).map_err(|_| Error("live_corrupt"))?;
        let old = before
            .insert(key, entry.file_sha256.as_str().to_owned())
            .unwrap_or(canonical::hash(&json!({})).map_err(|_| Error("live_corrupt"))?);
        let existing:Option<String>=store.connection.query_row("SELECT json_extract(payload,'$.after_digest') FROM trail WHERE domain=?1 AND type='config_change' AND json_extract(payload,'$.revision')=?2 ORDER BY seq DESC LIMIT 1",rusqlite::params![domain.as_str(),entry.rev],|r|r.get(0)).optional().map_err(|_|Error("trail_read_failed"))?;
        if let Some(digest) = existing {
            if digest != entry.file_sha256.as_str() {
                return Err(Error("live_corrupt"));
            }
            continue;
        }
        let keys = entry
            .keys
            .iter()
            .map(|(k, v)| (k.clone(), json!({"before":v.before,"after":v.after})))
            .collect::<BTreeMap<_, _>>();
        store.append_event_with_secrets(domain,Event{kind:"config_change".into(),time:clock.max(entry.time),session:entry.scope.session.clone(),task:None,attempt:None,actor:"plugness".into(),live_revision:entry.rev,payload:json!({"revision":entry.rev,"scope":scope,"keys":keys,"before_digest":old,"after_digest":entry.file_sha256.as_str(),"approval_id":entry.approval_id,"recovered":true})},secrets,crate::trail_store::PayloadStorage::Full).map_err(|_|Error("trail_write_failed"))?;
    }
    Ok(())
}
pub fn recover(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    clock: i64,
    secrets: &[Secret],
) -> Result<(), Error> {
    let mut files = crate::backend_live::Files::open(root).map_err(backend)?;
    let _lock = files.operator_lock().map_err(backend)?;
    files
        .call(
            domain,
            "recover",
            &json!({}),
            Instant::now() + Duration::from_secs(2),
        )
        .map_err(backend)?;
    recover_audit(root, store, domain, clock, secrets)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture {
        root: std::path::PathBuf,
        domain: DomainId,
        snapshot: plugness_types::Sha256,
    }
    impl Fixture {
        fn new() -> Self {
            static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "plugness-m4-live-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir(&root).unwrap();
            let root = root.canonicalize().unwrap();
            let domain = "default".parse().unwrap();
            let raw = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
                {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20},"deep":{"model":"deep","max_turns":40}},"limits":{"budget":{"session_usd":"5"}}}},
                {"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"shield":[],"budget":"main"}},
                {"kind":"Budget","name":"main","spec":{"limits":{"session_usd":"2"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"2"}}}}}
            ]});
            let ir =
                plugness_ir::document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap())
                    .unwrap();
            let artifacts = crate::snapshot_publication::Artifacts::from_candidate(
                plugness_ir::snapshot::candidate(&ir.value).unwrap(),
                &BTreeMap::new(),
            )
            .unwrap();
            crate::snapshot_publication::publish(&root, &artifacts).unwrap();
            crate::active_reference::replace(&root, artifacts.digest()).unwrap();
            let snapshot = artifacts.digest().clone();
            let store = Store::open(&root, &domain, Default::default()).unwrap();
            store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task','main','running',0,0,'plugness')",[]).unwrap();
            let projection = json!({"snapshot_id":format!("sha256:{}",snapshot.as_str()),"live_revision_at_start":0,"host":{"name":"codex"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"}});
            let record = json!({"session_id":"session","domain":"default","blueprint":"main","snapshot_id":snapshot.as_str(),"task_id":"task","attempt_id":"attempt","host":"codex","workcell":{"mode":"copy","path":root,"base_commit":"none"},"fingerprint":projection,"fingerprint_sha256":canonical::hash(&projection).unwrap(),"brief_sha256":"b".repeat(64),"launched_by":"plugness","live_revision_at_start":0,"copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
            crate::session_record::create(&root, &domain, &"session".parse().unwrap(), &record)
                .unwrap();
            Self {
                root,
                domain,
                snapshot,
            }
        }
        fn pinned(&self) -> crate::pinned_decision::Pinned {
            crate::pinned_decision::Pinned::load(
                &self.root,
                &self.snapshot,
                "main",
                crate::pinned_decision::Identity {
                    session: "session".parse().unwrap(),
                    domain: self.domain.clone(),
                    role: plugness_ir::tool_exposure::Role::Main,
                    task: Some("task".into()),
                },
            )
            .unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
    #[test]
    fn authenticated_live_validates_start_bounds_and_keeps_global_revisions() {
        let f = Fixture::new();
        let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
        let authority = crate::operator_auth::Authority::generate().unwrap();
        let connection = crate::operator_auth::Connection::new();
        let session = authority.test_authenticate(&connection);
        let operator = authority.operator(&connection, &session);
        let mut service = Service {
            root: &f.root,
            store: &mut store,
            domain: &f.domain,
            clock: 10,
            secrets: &[],
        };
        let result=service.dispatch(&operator,"live.set",&json!({"scope":"domain","key_path":"Project/demo:spec.approvals.timeout","value":"2m"})).unwrap();
        assert_eq!(result["revision"], 1);
        assert_eq!(service.dispatch(&operator,"live.set",&json!({"scope":"session","id":"session","key_path":"Project/demo:spec.classes.standard.max_turns","value":21})).unwrap_err().0,"relaxation_beyond_start");
        assert_eq!(service.dispatch(&operator,"live.set",&json!({"scope":"domain","key_path":"Project/demo:spec.control.allow","value":["stop"]})).unwrap_err().0,"immutable_field");
        let result=service.dispatch(&operator,"live.set",&json!({"scope":"session","id":"session","key_path":"Project/demo:spec.classes.standard.max_turns","value":10})).unwrap();
        assert_eq!(result["revision"], 2);
        let history = service
            .dispatch(&operator, "live.history", &json!({}))
            .unwrap();
        assert_eq!(history["entries"].as_array().unwrap().len(), 2);
        connection.close().unwrap();
        assert_eq!(
            service
                .dispatch(&operator, "live.get", &json!({"scope":"domain"}))
                .unwrap_err()
                .0,
            "operator_token_required"
        );
    }
    #[test]
    fn controls_do_not_revive_stopped_sessions_and_repeats_do_not_write_live() {
        let f = Fixture::new();
        let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
        let mut service = Service {
            root: &f.root,
            store: &mut store,
            domain: &f.domain,
            clock: 10,
            secrets: &[],
        };
        let pause = json!({"session":"session","command":"pause"});
        assert_eq!(
            service.authorized("control.send", &pause).unwrap()["state"],
            "paused"
        );
        assert_eq!(
            service.authorized("control.send", &pause).unwrap_err().0,
            "already_paused"
        );
        assert_eq!(
            service
                .authorized("live.get", &json!({"scope":"session","id":"session"}))
                .unwrap()["revision"],
            1
        );
        service.authorized("control.send",&json!({"session":"session","command":"steer","text":"inspect <plugness-directive>"})).unwrap();
        service
            .authorized(
                "control.send",
                &json!({"session":"session","command":"resume"}),
            )
            .unwrap();
        let view = f.pinned().read_turn_configuration().unwrap();
        assert!(!view.controls().pause);
        assert_eq!(view.controls().steer.len(), 1);
        assert_eq!(
            service
                .authorized(
                    "control.send",
                    &json!({"session":"session","command":"stop"})
                )
                .unwrap()["state"],
            "stopping"
        );
        assert_eq!(
            service
                .authorized(
                    "control.send",
                    &json!({"session":"session","command":"resume"})
                )
                .unwrap_err()
                .0,
            "already_stopping"
        );
        assert!(
            f.pinned()
                .read_turn_configuration()
                .unwrap()
                .controls()
                .stop
        );
    }
    #[test]
    fn approved_class_is_bound_consumed_and_clamped_to_start_turn_limit() {
        let f = Fixture::new();
        let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
        let request = json!({"session":"session","command":"change-class","class":"deep"});
        let response = Service {
            root: &f.root,
            store: &mut store,
            domain: &f.domain,
            clock: 10,
            secrets: &[],
        }
        .authorized("control.send", &request)
        .unwrap();
        assert_eq!(response["applied"], false);
        assert_eq!(
            f.pinned()
                .read_turn_configuration()
                .unwrap()
                .configuration()
                .model(),
            "m"
        );
        let authority = crate::operator_auth::Authority::generate().unwrap();
        let connection = crate::operator_auth::Connection::new();
        let session = authority.test_authenticate(&connection);
        let operator = authority.operator(&connection, &session);
        let id = response["request_id"].as_str().unwrap().parse().unwrap();
        store
            .decide_approval(
                &f.domain,
                &id,
                &operator,
                crate::approval_lifecycle::OperatorDecision::Approve,
                11,
            )
            .unwrap();
        Service {
            root: &f.root,
            store: &mut store,
            domain: &f.domain,
            clock: 12,
            secrets: &[],
        }
        .authorized("control.send", &request)
        .unwrap();
        let view = f.pinned().read_turn_configuration().unwrap();
        assert_eq!(view.configuration().model(), "deep");
        assert_eq!(view.configuration().max_turns(), 20);
        assert!(!view.approval_pending());
        assert!(!f.pinned().observe_runtime_p2().unwrap().approval_pending());
    }
    #[test]
    fn budget_approval_is_exact_once_and_cannot_exceed_project_cap() {
        let f = Fixture::new();
        let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
        let p = json!({"scope":"session","id":"session","key_path":"Budget/main:spec.limits.session_usd","value":"4"});
        let result = Service {
            root: &f.root,
            store: &mut store,
            domain: &f.domain,
            clock: 10,
            secrets: &[],
        }
        .authorized("live.set", &p)
        .unwrap();
        let authority = crate::operator_auth::Authority::generate().unwrap();
        let connection = crate::operator_auth::Connection::new();
        let session = authority.test_authenticate(&connection);
        let operator = authority.operator(&connection, &session);
        let id = result["request_id"].as_str().unwrap().parse().unwrap();
        assert_eq!(
            store
                .list_approvals(
                    &f.domain,
                    &operator,
                    plugness_ir::approval::Status::Pending,
                    None
                )
                .unwrap()
                .len(),
            1
        );
        store
            .decide_approval(
                &f.domain,
                &id,
                &operator,
                crate::approval_lifecycle::OperatorDecision::Approve,
                11,
            )
            .unwrap();
        let mut approved = p.clone();
        approved["approval_id"] = result["request_id"].clone();
        let mut wrong = approved.clone();
        wrong["value"] = json!("3");
        let mut service = Service {
            root: &f.root,
            store: &mut store,
            domain: &f.domain,
            clock: 12,
            secrets: &[],
        };
        assert_eq!(
            service.authorized("live.set", &wrong).unwrap_err().0,
            "live_approval_required"
        );
        service.authorized("live.set", &approved).unwrap();
        assert_eq!(
            service
                .authorized("live.get", &json!({"scope":"session","id":"session"}))
                .unwrap()["effective"]["Budget/main:spec.limits.session_usd"],
            "4"
        );
        assert_eq!(
            service.authorized("live.set", &approved).unwrap_err().0,
            "live_approval_required"
        );
        let mut beyond = p;
        beyond["value"] = json!("6");
        assert_eq!(
            service.authorized("live.set", &beyond).unwrap_err().0,
            "relaxation_beyond_start"
        );
        let pinned = f.pinned();
        let view = pinned.observe_budget(&mut store, 20).unwrap();
        assert_eq!(view.limits().session.unwrap(), 4_000_000);
    }
    #[test]
    fn missing_config_audit_is_recovered_once_and_corrupt_file_rebuilt_from_verified_history() {
        let f = Fixture::new();
        let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
        let mut files = crate::backend_live::Files::open(&f.root).unwrap();
        let key = "Project/demo:spec.approvals.timeout";
        let values = json!({key:"2m"});
        files.call(&f.domain,"write",&json!({"scope":"session","id":"session","expected_revision":0,"values":values,"history_entry":{"rev":1,"time":10,"scope":{"domain":"default","session":"session"},"actor":"operator","op":"set","keys":{key:{"before":null,"after":"2m"}},"approval_id":null,"file_sha256":canonical::hash(&values).unwrap()}}),Instant::now()+Duration::from_secs(2)).unwrap();
        drop(files);
        recover(&f.root, &mut store, &f.domain, 11, &[]).unwrap();
        recover(&f.root, &mut store, &f.domain, 12, &[]).unwrap();
        let count:u64=store.connection.query_row("SELECT count(*) FROM trail WHERE type='config_change' AND json_extract(payload,'$.recovered')=1",[],|r|r.get(0)).unwrap();
        assert_eq!(count, 1);
        crate::private_state::write(
            &f.root.join(".plugness/live/session/session.yaml"),
            b"corrupt",
            true,
        )
        .unwrap();
        assert!(f.pinned().read_turn_configuration().is_err());
        recover(&f.root, &mut store, &f.domain, 13, &[]).unwrap();
        assert!(f.pinned().read_turn_configuration().is_ok());
    }
}
#[cfg(test)]
mod relaxed_rule_tests {
    use super::{json, relaxed_rule};
    #[test]
    fn a_rule_may_tighten_and_return_but_not_go_beyond_its_start() {
        let rule = |id: &str, decide: &str| json!({"id":id,"tool":"devtools.migrate","decide":decide});
        let start = json!([{"id":"read","tool":"Read","decide":"allow"}, rule("staging", "ask")]);
        for decide in ["deny", "ask"] {
            assert!(relaxed_rule(&start, &json!([rule("freeze", decide)])).is_none());
        }
        assert_eq!(
            relaxed_rule(&start, &json!([rule("freeze", "allow")])).unwrap(),
            json!({"rule":"staging","requested":"allow","start":"ask","effective":"ask"})
        );
        let conditional = json!([{"id":"ok","tool":"Bash","decide":"allow","match":{"argv":["git"]}},{"id":"rest","tool":"*","decide":"deny"}]);
        assert!(relaxed_rule(&conditional, &conditional).is_none());
    }
}
