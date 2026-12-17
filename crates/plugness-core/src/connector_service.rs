//! Authenticated connector dispatch with durable replay reservations and fresh Live reads.
use crate::{
    connector_gateway::{Context, Gateway, Reservation},
    credential_broker::Credentials,
    pinned_decision::{Identity, Pinned},
    sqlite_store::Store,
};
use plugness_ir::{tool_exposure::Role, trail_record::Event};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
/// Configuration names an operation `orders.get_order`. Hosts allow no dot in a
/// tool name, so it travels as `orders__get_order`. Port, Policy and the Trail
/// use the configured name.
pub(crate) fn wire_name(declared: &str) -> Option<String> {
    declared
        .split_once('.')
        .or_else(|| declared.split_once("__"))
        .filter(|(connector, tool)| !connector.is_empty() && !tool.is_empty())
        .map(|(connector, tool)| format!("{connector}__{tool}"))
}
/// The spelling under which this Blueprint declares an operation, if it does.
pub(crate) fn declared_name<'a>(bp: &'a Value, wire: &str) -> Option<&'a str> {
    bp["tools"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find(|declared| wire_name(declared).as_deref() == Some(wire))
}
pub fn tools(root: &Path, ir: &Value, bp: &Value) -> Result<Vec<Value>, &'static str> {
    let mut out = Vec::new();
    for resource in ir["resources"]
        .as_array()
        .ok_or("snapshot_invalid")?
        .iter()
        .filter(|r| r["kind"] == "Connector")
    {
        let name = resource["name"].as_str().ok_or("connector_invalid")?;
        if bp["tools"].as_array().is_some_and(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter_map(wire_name)
                .any(|v| v.starts_with(&format!("{name}__")))
        }) {
            let gateway = Gateway::load_from_snapshot(root, ir, resource)?;
            for tool in gateway.tools() {
                if tool["name"]
                    .as_str()
                    .is_some_and(|wire| declared_name(bp, wire).is_some())
                {
                    out.push(tool)
                }
            }
        }
    }
    Ok(out)
}
#[allow(clippy::too_many_arguments)]
pub fn call(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    record: &Value,
    role: Role,
    wire_name: &str,
    input: &Value,
    clock: i64,
) -> Result<Value, &'static str> {
    call_as(root, store, domain, record, role, wire_name, input, clock, false)
}
/// `recovering`: Core settles a write that was permitted before. Asking the
/// service about it needs no new permission; sending it again does.
#[allow(clippy::too_many_arguments)]
fn call_as(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    record: &Value,
    role: Role,
    wire_name: &str,
    input: &Value,
    clock: i64,
    recovering: bool,
) -> Result<Value, &'static str> {
    let task = record["task_id"].as_str().ok_or("session_invalid")?;
    let expired:bool=store.connection.query_row("SELECT EXISTS(SELECT 1 FROM tasks t JOIN approvals a ON a.domain=t.domain AND a.task_id=t.task_id WHERE t.domain=?1 AND t.task_id=?2 AND t.state='reconcile' AND a.kind='reconcile' AND CAST(substr(a.approval_id,5) AS INTEGER)>COALESCE((SELECT MAX(seq) FROM trail WHERE domain=t.domain AND task=t.task_id AND type='state_transition' AND json_extract(payload,'$.trigger') IN ('T10','T23')),0) AND (a.status='timeout' OR (a.status='pending' AND a.expires<=?3)))",params![domain.as_str(),task,clock],|r|r.get(0)).map_err(|_|"store_unavailable")?;
    if expired {
        store
            .ledger_transition(
                domain,
                &crate::ledger_transition::TransitionRequest {
                    task_id: task,
                    clock,
                    actor: crate::ledger_transition::Actor::Core,
                    event: crate::ledger_transition::Event::ReconcileTimedOut,
                },
            )
            .map_err(|_| "reconcile_failed")?;
        return Err("unreconciled");
    }
    let (connector, tool) = wire_name.split_once("__").ok_or("tool_not_found")?;
    let digest = record["snapshot_id"]
        .as_str()
        .ok_or("session_invalid")?
        .parse()
        .map_err(|_| "snapshot_invalid")?;
    let ir =
        crate::session_snapshot::load_record(root,record,&digest)?;
    let resources = ir["resources"].as_array().ok_or("snapshot_invalid")?;
    let bp = &resources
        .iter()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == record["blueprint"])
        .ok_or("blueprint_missing")?["spec"];
    let declared = declared_name(bp, wire_name).ok_or("not_in_port")?;
    let resource = resources
        .iter()
        .find(|r| r["kind"] == "Connector" && r["name"] == connector)
        .ok_or("connector_missing")?;
    let gateway = Gateway::load_from_snapshot(root, &ir, resource)?;
    // New sessions record these measurements before host admission. Old records cannot
    // silently acquire a new connector implementation during a running attempt.
    if record["fingerprint"]["connector_code_hashes"]
        .get(connector)
        .and_then(Value::as_str)
        .is_none_or(|hash| hash.trim_start_matches("sha256:") != gateway.hash())
    {
        return Err("connector_hash_mismatch");
    }
    let config = plugness_ir::decision_configuration::Config::compile(
        &ir,
        record["blueprint"].as_str().ok_or("session_invalid")?,
        plugness_ir::tool_exposure::Session {
            role,
            task_bound: true,
        },
    )?;
    let mut context = Boundary {
        root,
        store,
        domain,
        record,
        role,
        clock,
        connector,
        tool,
        declared,
        config,
        ir: &ir,
        recovering,
        credentials: None,
        request: input.clone(),
        mapping: bp["secrets"]
            .as_object()
            .cloned()
            .map(Value::Object)
            .unwrap_or(json!({})),
    };
    gateway.call(tool, input, &mut context)
}
struct Boundary<'a> {
    root: &'a Path,
    store: &'a mut Store,
    domain: &'a DomainId,
    record: &'a Value,
    role: Role,
    clock: i64,
    connector: &'a str,
    tool: &'a str,
    declared: &'a str,
    config: plugness_ir::decision_configuration::Config,
    ir: &'a Value,
    recovering: bool,
    credentials: Option<Credentials>,
    request: Value,
    mapping: Value,
}
/// Replay only the exact persisted request through the original Policy, Live,
/// code-hash and idempotency boundaries. Unknown outcomes remain quarantined.
pub fn recover(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    task: &str,
    clock: i64,
) -> Result<(), &'static str> {
    let rows: Vec<Vec<u8>> = {
        let mut q = store.connection.prepare("SELECT result FROM result_cache WHERE domain=?1 AND blueprint_hash='connector-idempotency' AND json_extract(CAST(result AS TEXT),'$.request.task')=?2 AND (json_extract(CAST(result AS TEXT),'$.state')!='complete' OR COALESCE(json_extract(CAST(result AS TEXT),'$.settled'),0)!=1) ORDER BY key LIMIT 1001").map_err(|_|"store_unavailable")?;
        q.query_map(params![domain.as_str(), task], |r| r.get(0))
            .map_err(|_| "store_unavailable")?
            .collect::<Result<_, _>>()
            .map_err(|_| "store_unavailable")?
    };
    if rows.is_empty() {
        return Err("recovery_write_descriptor_missing");
    }
    if rows.len() > 1000 {
        return Err("recovery_write_limit");
    }
    let answer = answered(store, domain, task)?;
    for bytes in rows {
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| "idempotency_corrupt")?;
        let request = &value["request"];
        let session = request["session"]
            .as_str()
            .ok_or("idempotency_corrupt")?
            .parse()
            .map_err(|_| "idempotency_corrupt")?;
        let record =
            crate::session_record::read(root, domain, &session).map_err(|_| "session_invalid")?;
        if record["task_id"] != task || record["attempt_id"] != request["attempt"] {
            return Err("recovery_write_identity");
        }
        let current:bool = store.connection.query_row("SELECT EXISTS(SELECT 1 FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id WHERE t.domain=?1 AND t.task_id=?2 AND a.attempt_id=?3 AND a.contract_version=t.contract_version AND a.attempt_id=(SELECT attempt_id FROM attempts WHERE domain=t.domain AND task_id=t.task_id ORDER BY started DESC,attempt_id DESC LIMIT 1))",params![domain.as_str(),task,request["attempt"].as_str()],|r|r.get(0)).map_err(|_|"store_unavailable")?;
        if !current {
            continue;
        }
        if let Some(applied) = answer.filter(|_| value["state"] != "complete") {
            operator_settled(store, domain, &record, &value, applied, clock)?;
            continue;
        }
        let role = match request["role"].as_str() {
            Some("main") => Role::Main,
            Some("sub") => Role::Sub,
            _ => return Err("idempotency_corrupt"),
        };
        let result = call_as(
            root,
            store,
            domain,
            &record,
            role,
            request["wire_name"].as_str().ok_or("idempotency_corrupt")?,
            &request["input"],
            clock,
            true,
        );
        if let Err(reason) = result {
            // A declared unknown or a still-in-flight call is not permission to
            // dispatch another write. The task remains in reconcile for a later tick.
            if !matches!(
                reason,
                "reconcile"
                    | "write_in_progress"
                    | "unreconciled"
                    | "policy_denied"
                    | "approval_required"
            ) {
                return Err(reason);
            }
            store.append_masked_event(domain,&Event{kind:"control".into(),time:clock,session:Some(session.as_str().into()),task:Some(task.into()),attempt:request["attempt"].as_str().map(str::to_owned),actor:"plugness".into(),live_revision:0,payload:json!({"operation":"write_recovery","outcome":"pending","reason":reason})}).map_err(|_|"trail_write_failed")?;
        }
    }
    Ok(())
}
/// What a person said about the writes of this task since it went to reconcile.
pub(crate) fn answered(
    store: &Store,
    domain: &DomainId,
    task: &str,
) -> Result<Option<bool>, &'static str> {
    let status: Option<String> = store
        .connection
        .query_row(
            "SELECT a.status FROM approvals a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.task_id=?2 AND a.kind='reconcile' AND t.state='reconcile' AND CAST(substr(a.approval_id,5) AS INTEGER)>COALESCE((SELECT MAX(seq) FROM trail WHERE domain=?1 AND task=?2 AND type='state_transition' AND json_extract(payload,'$.trigger') IN ('T10','T23')),0) ORDER BY CAST(substr(a.approval_id,5) AS INTEGER) DESC LIMIT 1",
            params![domain.as_str(), task],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| "store_unavailable")?;
    Ok(match status.as_deref() {
        Some("approved") => Some(true),
        Some("denied") => Some(false),
        _ => None,
    })
}
fn operator_settled(
    store: &mut Store,
    domain: &DomainId,
    record: &Value,
    value: &Value,
    applied: bool,
    clock: i64,
) -> Result<(), &'static str> {
    let request = &value["request"];
    let (task, attempt) = (
        request["task"].as_str().ok_or("idempotency_corrupt")?,
        request["attempt"].as_str().ok_or("idempotency_corrupt")?,
    );
    let wire = request["wire_name"].as_str().ok_or("idempotency_corrupt")?;
    let (connector, tool) = wire.split_once("__").ok_or("idempotency_corrupt")?;
    // The intent of this call names its key.
    let call_key: Option<String> = store
        .connection
        .query_row(
            "SELECT json_extract(payload,'$.idempotency_key') FROM trail WHERE domain=?1 AND task=?2 AND attempt=?3 AND type='write_intent' AND json_extract(payload,'$.connector')=?4 AND json_extract(payload,'$.tool')=?5 AND json_extract(payload,'$.input_hash')=?6 ORDER BY seq DESC LIMIT 1",
            params![domain.as_str(), task, attempt, connector, tool, value["input_hash"].as_str()],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| "store_unavailable")?
        .flatten();
    let selected = "domain=?1 AND blueprint_hash='connector-idempotency' AND json_extract(CAST(result AS TEXT),'$.request.task')=?2 AND json_extract(CAST(result AS TEXT),'$.request.attempt')=?3 AND json_extract(CAST(result AS TEXT),'$.request.wire_name')=?4 AND json_extract(CAST(result AS TEXT),'$.input_hash')=?5 AND json_extract(CAST(result AS TEXT),'$.state')!='complete'";
    let sql = if applied {
        format!("UPDATE result_cache SET result=CAST(json_set(CAST(result AS TEXT),'$.state','complete','$.settled',json('true'),'$.result',json('{{}}')) AS BLOB) WHERE {selected}")
    } else {
        format!("DELETE FROM result_cache WHERE {selected}")
    };
    store
        .append_masked_event(
            domain,
            &Event {
                kind: "write_result".into(),
                time: clock,
                session: record["session_id"].as_str().map(str::to_owned),
                task: Some(task.into()),
                attempt: Some(attempt.into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"type":"write_result","connector":connector,"tool":tool,"idempotency_key":call_key,"outcome":if applied {"success"} else {"not_applied"},"source":"operator"}),
            },
        )
        .map_err(|_| "trail_write_failed")?;
    store
        .connection
        .execute(&sql, params![domain.as_str(), task, attempt, wire, value["input_hash"].as_str()])
        .map_err(|_| "store_unavailable")?;
    match store.ledger_transition(
        domain,
        &crate::ledger_transition::TransitionRequest {
            task_id: task,
            clock,
            actor: crate::ledger_transition::Actor::Core,
            event: crate::ledger_transition::Event::Reconciled,
        },
    ) {
        Ok(_) | Err(crate::session_store::Error::Rejected("write_unresolved")) => Ok(()),
        Err(_) => Err("reconcile_failed"),
    }
}
impl Context for Boundary<'_> {
    fn generated_key(&mut self, tool: &str, input_hash: &str) -> Result<String, &'static str> {
        let task = self.record["task_id"].as_str().ok_or("session_invalid")?;
        let allocation = format!("idem/generated/{task}/{tool}/{input_hash}");
        let tx = self
            .store
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| "store_unavailable")?;
        let old: Option<Vec<u8>> = tx
            .query_row(
                "SELECT result FROM result_cache WHERE domain=?1 AND key=?2",
                params![self.domain.as_str(), allocation],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| "store_unavailable")?;
        if let Some(bytes) = old {
            let value: Value = serde_json::from_slice(&bytes).map_err(|_| "idempotency_corrupt")?;
            return value["key"]
                .as_str()
                .map(str::to_owned)
                .ok_or("idempotency_corrupt");
        }
        let call_seq = crate::trail_store::next_sequence_in(&tx, self.domain)
            .map_err(|_| "trail_write_failed")?;
        let key=plugness_ir::canonical::sha256_hex(&plugness_ir::canonical::to_vec(&json!({"domain":self.domain.as_str(),"task_id":task,"tool":tool,"input_digest":input_hash,"call_seq":call_seq})).map_err(|_|"idempotency_corrupt")?);
        let event = Event {
            kind: "host_event".into(),
            time: self.clock,
            session: self.record["session_id"].as_str().map(str::to_owned),
            task: Some(task.into()),
            attempt: self.record["attempt_id"].as_str().map(str::to_owned),
            actor: "plugness".into(),
            live_revision: 0,
            payload: json!({"type":"connector_call_allocated","call_seq":call_seq,"tool":tool,"input_hash":input_hash,"idempotency_key":key}),
        };
        crate::trail_store::append_in(&tx, self.domain, &event)
            .map_err(|_| "trail_write_failed")?;
        let retention = self.config.project()["retention"]["ledger"]
            .as_str()
            .unwrap_or("365d")
            .parse::<plugness_types::Duration>()
            .map_err(|_| "retention_invalid")?
            .as_millis();
        let expires = self
            .clock
            .checked_add(i64::try_from(retention).map_err(|_| "retention_invalid")?)
            .ok_or("retention_invalid")?;
        tx.execute("INSERT INTO result_cache(domain,key,blueprint_hash,data_version,plugness_version,result,created,expires) VALUES(?1,?2,'connector-allocation',?3,?4,?5,?6,?7)",params![self.domain.as_str(),allocation,input_hash,env!("CARGO_PKG_VERSION"),serde_json::to_vec(&json!({"key":key,"call_seq":call_seq})).map_err(|_|"idempotency_corrupt")?,self.clock,expires]).map_err(|_|"store_unavailable")?;
        tx.commit().map_err(|_| "store_unavailable")?;
        Ok(key)
    }
    fn recovering(&self) -> bool {
        self.recovering
    }
    fn authorize_again(&mut self, _wire: &str, input: &Value) -> Result<(), &'static str> {
        if self.recovering {
            self.clock = crate::service_agent_gate::check_now(
                self.root,
                self.store,
                self.domain,
                self.record,
                self.role,
                self.declared,
                input,
                self.clock,
            )?;
        }
        Ok(())
    }
    fn authorize(&mut self, _wire: &str, input: &Value) -> Result<(), &'static str> {
        if self.recovering {
            return Ok(());
        }
        // Approval may have taken minutes; later records follow that time.
        self.clock = crate::service_agent_gate::check(
            self.root,
            self.store,
            self.domain,
            self.record,
            self.role,
            self.declared,
            input,
            self.clock,
        )?;
        Ok(())
    }
    fn live(&mut self, connector: &str, tool: &str) -> Result<Value, &'static str> {
        let controls = Default::default();
        let session = self.record["session_id"]
            .as_str()
            .ok_or("session_invalid")?
            .parse()
            .map_err(|_| "session_invalid")?;
        let live = crate::live_preparation::read(
            self.root,
            self.domain,
            &session,
            &crate::live_preparation::Context {
                catalog: self.config.catalog(),
                project: self.config.project(),
                blueprint: self.config.blueprint(),
                policies: self.config.policies(),
                start_controls: &controls,
            },
        )
        .map_err(|_| "live_unreadable")?;
        let resource = self.ir["resources"]
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|r| r["kind"] == "Connector" && r["name"] == connector)
            })
            .ok_or("connector_missing")?;
        let prefix = format!("Connector/{connector}:");
        let values = live
            .values
            .iter()
            .filter_map(|(k, v)| {
                k.strip_prefix(&prefix)
                    .map(|k| (k.to_owned(), v.value.clone()))
            })
            .collect();
        let spec = plugness_ir::schema::resource_schema("Connector")
            .ok_or("connector_invalid")?
            .apply_live_values(&resource["spec"], &values)
            .map_err(|_| "live_unreadable")?;
        spec["tools"]
            .as_array()
            .and_then(|a| a.iter().find(|t| t["name"] == tool))
            .cloned()
            .ok_or("connector_missing")
    }
    fn audit(&mut self, event: Value) -> Result<(), &'static str> {
        let event = if let Some(credentials) = &self.credentials {
            credentials.mask(&event)?
        } else {
            event
        };
        self.store
            .append_masked_event(
                self.domain,
                &Event {
                    kind: match event["type"].as_str() {
                        Some("write_intent") => "write_intent",
                        Some("write_result") => "write_result",
                        Some("secret_use") => "host_event",
                        _ => "host_event",
                    }
                    .into(),
                    time: self.clock,
                    session: self.record["session_id"].as_str().map(str::to_owned),
                    task: self.record["task_id"].as_str().map(str::to_owned),
                    attempt: self.record["attempt_id"].as_str().map(str::to_owned),
                    actor: "plugness".into(),
                    live_revision: 0,
                    payload: event,
                },
            )
            .map_err(|_| "trail_write_failed")?;
        Ok(())
    }
    fn secret(&mut self, reference: &Value) -> Result<zeroize::Zeroizing<String>, &'static str> {
        if self.credentials.is_none() {
            let mut bp = self.config.blueprint().clone();
            bp["secrets"] = self.mapping.clone();
            let mut broker = crate::credential_broker::from_snapshot(
                crate::credential_broker::Origin { root: self.root, document: self.ir },
                self.config.project(),
                &bp,
                Path::new(
                    self.record["workcell"]["path"]
                        .as_str()
                        .ok_or("session_invalid")?,
                ),
                None,
            )?;
            let connector = self.connector.to_owned();
            let credentials=broker.resolve(&connector,|name|self.audit(json!({"type":"secret_use","connector":connector,"secret":format!("secret://{name}")})))?;
            self.credentials = Some(credentials)
        }
        self.credentials
            .as_ref()
            .ok_or("secret_unavailable")?
            .with_value(reference.as_str().ok_or("secret_unavailable")?, |s| {
                zeroize::Zeroizing::new(s.to_owned())
            })
    }
    fn shield(&mut self, _source: &str, value: Value) -> Result<Value, &'static str> {
        let masked = if let Some(credentials) = &self.credentials {
            credentials.mask(&value)?
        } else {
            value
        };
        let digest = self.record["snapshot_id"]
            .as_str()
            .ok_or("session_invalid")?
            .parse()
            .map_err(|_| "snapshot_invalid")?;
        let pinned = Pinned::load(
            self.root,
            &digest,
            self.record["blueprint"].as_str().ok_or("session_invalid")?,
            Identity {
                session: self.record["session_id"]
                    .as_str()
                    .ok_or("session_invalid")?
                    .parse()
                    .map_err(|_| "session_invalid")?,
                domain: self.domain.clone(),
                role: self.role,
                task: self.record["task_id"].as_str().map(str::to_owned),
            },
        )
        .map_err(|_| "snapshot_invalid")?;
        let bytes = serde_json::to_vec(&masked).map_err(|_| "connector_output_invalid")?;
        let result = pinned.inspect_external_input(
            self.store,
            &bytes,
            plugness_ir::input_shield::Source::Connector {
                connector: self.connector,
                tool: self.tool,
            },
            &format!("connector:{}__{}", self.connector, self.tool),
            "application/json",
            self.clock,
            &[],
        )?;
        Ok(json!({"content":result.delivery,"blocked":result.blocked,"flagged":result.flagged}))
    }
    fn reserve(&mut self, key: &str, hash: &str) -> Result<Reservation, &'static str> {
        let connector = self.ir["resources"]
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|r| r["kind"] == "Connector" && r["name"] == self.connector)
            })
            .ok_or("connector_missing")?;
        let timeout = connector["spec"]["timeout"]
            .as_str()
            .unwrap_or("30s")
            .parse::<plugness_types::Duration>()
            .map_err(|_| "connector_invalid")?
            .as_millis();
        let recovery_after = self
            .clock
            .checked_add(i64::try_from(timeout).map_err(|_| "connector_invalid")?)
            .and_then(|v| v.checked_add(10_000))
            .ok_or("connector_invalid")?;
        let tx = self
            .store
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| "store_unavailable")?;
        let old: Option<Vec<u8>> = tx
            .query_row(
                "SELECT result FROM result_cache WHERE domain=?1 AND key=?2",
                params![self.domain.as_str(), key],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| "store_unavailable")?;
        if let Some(bytes) = old {
            let mut old: Value =
                serde_json::from_slice(&bytes).map_err(|_| "idempotency_corrupt")?;
            if old["input_hash"] != hash {
                return Err("idempotency_conflict");
            }
            if old["state"] == "complete" {
                return Ok(Reservation::Replay(old["result"].clone()));
            }
            if old["state"] == "pending"
                && old["recovery_after"]
                    .as_i64()
                    .is_none_or(|t| self.clock < t)
            {
                return Err("write_in_progress");
            }
            old["state"] = json!("pending");
            old["recovery_after"] = json!(recovery_after);
            tx.execute(
                "UPDATE result_cache SET result=?1 WHERE domain=?2 AND key=?3",
                params![
                    serde_json::to_vec(&old).map_err(|_| "idempotency_corrupt")?,
                    self.domain.as_str(),
                    key
                ],
            )
            .map_err(|_| "store_unavailable")?;
            tx.commit().map_err(|_| "store_unavailable")?;
            return Ok(Reservation::Pending);
        }
        let bytes = serde_json::to_vec(
            &json!({"state":"pending","settled":false,"input_hash":hash,"recovery_after":recovery_after,"request":{"session":self.record["session_id"],"task":self.record["task_id"],"attempt":self.record["attempt_id"],"role":match self.role { Role::Main=>"main",Role::Sub=>"sub" },"wire_name":format!("{}__{}",self.connector,self.tool),"input":self.request}}),
        )
        .map_err(|_| "idempotency_corrupt")?;
        let retention = self.config.project()["retention"]["ledger"]
            .as_str()
            .unwrap_or("365d")
            .parse::<plugness_types::Duration>()
            .map_err(|_| "retention_invalid")?
            .as_millis();
        let expires = self
            .clock
            .checked_add(retention.try_into().map_err(|_| "retention_invalid")?)
            .ok_or("retention_invalid")?;
        tx.execute("INSERT INTO result_cache(domain,key,blueprint_hash,data_version,plugness_version,result,created,expires) VALUES(?1,?2,'connector-idempotency',?3,?4,?5,?6,?7)",params![self.domain.as_str(),key,hash,env!("CARGO_PKG_VERSION"),bytes,self.clock,expires]).map_err(|_|"store_unavailable")?;
        tx.commit().map_err(|_| "store_unavailable")?;
        Ok(Reservation::New)
    }
    fn complete(&mut self, key: &str, hash: &str, value: &Value) -> Result<(), &'static str> {
        let value = if let Some(credentials) = &self.credentials {
            credentials.mask(value)?
        } else {
            value.clone()
        };
        let bytes =
            serde_json::to_vec(&json!({"state":"complete","input_hash":hash,"result":value}))
                .map_err(|_| "idempotency_corrupt")?;
        let n = self
            .store
            .connection
            .execute(
                "UPDATE result_cache SET result=CAST(json_set(CAST(result AS TEXT),'$.state','complete','$.result',json_extract(CAST(?1 AS TEXT),'$.result')) AS BLOB) WHERE domain=?2 AND key=?3 AND data_version=?4",
                params![bytes, self.domain.as_str(), key, hash],
            )
            .map_err(|_| "store_unavailable")?;
        if n != 1 {
            return Err("idempotency_conflict");
        }
        Ok(())
    }
    fn uncertain(&mut self, key: &str) -> Result<(), &'static str> {
        self.store.connection.execute("UPDATE result_cache SET result=CAST(json_set(CAST(result AS TEXT),'$.state','uncertain') AS BLOB) WHERE domain=?1 AND key=?2 AND json_extract(CAST(result AS TEXT),'$.state')='pending'",params![self.domain.as_str(),key]).map_err(|_|"store_unavailable")?;
        Ok(())
    }
    fn reconcile(&mut self, _reason: &str) -> Result<(), &'static str> {
        let task = self.record["task_id"].as_str().ok_or("session_invalid")?;
        let tx = self
            .store
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| "store_unavailable")?;
        let state: String = tx
            .query_row(
                "SELECT state FROM tasks WHERE domain=?1 AND task_id=?2",
                params![self.domain.as_str(), task],
                |r| r.get(0),
            )
            .map_err(|_| "store_unavailable")?;
        if state != "reconcile" {
            crate::ledger_transition::transition_in(
                &tx,
                self.domain,
                &crate::ledger_transition::TransitionRequest {
                    task_id: task,
                    clock: self.clock,
                    actor: crate::ledger_transition::Actor::Core,
                    event: crate::ledger_transition::Event::WriteUnconfirmed,
                },
            )
            .map_err(|_| "reconcile_failed")?;
        }
        tx.commit().map_err(|_| "store_unavailable")?;
        Ok(())
    }
    fn abandon(&mut self, key: &str) -> Result<(), &'static str> {
        self.store
            .connection
            .execute(
                "DELETE FROM result_cache WHERE domain=?1 AND key=?2 AND blueprint_hash='connector-idempotency' AND json_extract(CAST(result AS TEXT),'$.state')!='complete'",
                params![self.domain.as_str(), key],
            )
            .map_err(|_| "store_unavailable")?;
        Ok(())
    }
    fn confirm(&mut self) -> Result<(), &'static str> {
        let task = self.record["task_id"].as_str().ok_or("session_invalid")?;
        let timeout = self.config.project()["approvals"]["timeout"]
            .as_str()
            .unwrap_or("5m")
            .parse::<plugness_types::Duration>()
            .map_err(|_| "approval_failed")?
            .as_millis();
        let expires = self
            .clock
            .checked_add(timeout.try_into().map_err(|_| "approval_failed")?)
            .ok_or("approval_failed")?;
        let summary = format!(
            "The result of {}.{} is unknown. Approve if it took effect, deny if it did not",
            self.connector, self.tool
        );
        let tx = self
            .store
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| "store_unavailable")?;
        let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM approvals WHERE domain=?1 AND task_id=?2 AND kind='reconcile' AND status='pending')",params![self.domain.as_str(),task],|r|r.get(0)).map_err(|_|"store_unavailable")?;
        if !exists {
            let id = plugness_ir::approval::ApprovalId::from_sequence(
                crate::trail_store::next_sequence_in(&tx, self.domain)
                    .map_err(|_| "trail_write_failed")?,
            )
            .map_err(|_| "approval_failed")?;
            let id = id.as_str();
            tx.execute("INSERT INTO approvals(domain,approval_id,kind,session_id,task_id,status,subject_digest,subject_summary,requested,expires) VALUES(?1,?2,'reconcile',?3,?4,'pending',?5,?8,?6,?7)",params![self.domain.as_str(),id,self.record["session_id"].as_str(),task,plugness_ir::canonical::sha256_hex(task.as_bytes()),self.clock,expires,summary]).map_err(|_|"approval_failed")?;
            crate::trail_store::append_in(&tx,self.domain,&Event{kind:"approval_request".into(),time:self.clock,session:self.record["session_id"].as_str().map(str::to_owned),task:Some(task.into()),attempt:None,actor:"plugness".into(),live_revision:0,payload:json!({"action":"requested","approval_id":id,"kind":"reconcile","expires":expires,"subject_digest":plugness_ir::canonical::sha256_hex(task.as_bytes()),"summary":summary})}).map_err(|_|"trail_write_failed")?;
        }
        tx.commit().map_err(|_| "store_unavailable")?;
        Ok(())
    }
    fn reconciled(&mut self) -> Result<(), &'static str> {
        let task = self.record["task_id"].as_str().ok_or("session_invalid")?;
        let state: String = self
            .store
            .connection
            .query_row(
                "SELECT state FROM tasks WHERE domain=?1 AND task_id=?2",
                params![self.domain.as_str(), task],
                |r| r.get(0),
            )
            .map_err(|_| "store_unavailable")?;
        if state == "reconcile" {
            self.store
                .ledger_transition(
                    self.domain,
                    &crate::ledger_transition::TransitionRequest {
                        task_id: task,
                        clock: self.clock,
                        actor: crate::ledger_transition::Actor::Core,
                        event: crate::ledger_transition::Event::Reconciled,
                    },
                )
                .map_err(|_| "reconcile_failed")?;
        }
        self.store.connection.execute("UPDATE result_cache SET result=CAST(json_set(CAST(result AS TEXT),'$.settled',json('true')) AS BLOB) WHERE domain=?1 AND blueprint_hash='connector-idempotency' AND json_extract(CAST(result AS TEXT),'$.request.task')=?2 AND json_extract(CAST(result AS TEXT),'$.request.attempt')=?3 AND json_extract(CAST(result AS TEXT),'$.state')='complete'",params![self.domain.as_str(),task,self.record["attempt_id"].as_str()]).map_err(|_|"store_unavailable")?;
        Ok(())
    }
    fn http(&mut self, request: &Value, timeout: Duration) -> Result<Value, &'static str> {
        let proxy =
            crate::session_network::start_record(self.root, self.domain, self.record, self.role)?
                .ok_or("egress_missing")?;
        let mut request = request.clone();
        request["proxy"] = json!(proxy.environment().first().ok_or("egress_down")?.1);
        let begun = std::time::Instant::now();
        let result = crate::connector_http::request(self.root, &request, timeout);
        // What follows is recorded at the time when the answer came.
        self.clock = self
            .clock
            .saturating_add(i64::try_from(begun.elapsed().as_millis()).unwrap_or(0));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "failpoints")]
    #[test]
    #[ignore]
    fn write_crash_child() {
        let root = std::path::PathBuf::from(std::env::var_os("CONNECTOR_TEST_ROOT").unwrap());
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&root, &domain, Default::default()).unwrap();
        let clock = std::env::var("CONNECTOR_TEST_CLOCK")
            .unwrap()
            .parse()
            .unwrap();
        let result = if std::env::var_os("CONNECTOR_TEST_RECOVER").is_some() {
            recover(&root,&mut store,&domain,"task",clock).map(|()|json!({"recovery_state":store.session_task(&domain,"task").unwrap().state}))
        } else {
        let record: Value =
            serde_json::from_slice(&std::fs::read(root.join("record.json")).unwrap()).unwrap();
            call(
            &root,
            &mut store,
            &domain,
            &record,
            Role::Main,
            "data__write",
            &json!({"id":7}),
            clock,
        )
        };
        std::fs::write(
            root.join("reply.json"),
            serde_json::to_vec(&json!({"ok":result.is_ok(),"result":result})).unwrap(),
        )
        .unwrap();
        assert!(result.is_ok(), "{result:?}");
    }
    #[cfg(feature = "failpoints")]
    #[test]
    fn vt_flt_08_09_kill_write_restart_reconciles_without_duplicate_effect() {
        for (point, without_status) in [
            ("FP-WRITE-INTENT", false),
            ("FP-WRITE-CALLED", false),
            ("FP-WRITE-CALLED", true),
        ] {
            let mut entropy = [0u8; 16];
            getrandom::fill(&mut entropy).unwrap();
            let root = std::env::temp_dir().join(format!(
                "connector-kill-{}",
                plugness_ir::canonical::sha256_hex(&entropy)
            ));
            let directory = plugness_platform::PrivateDirectory::create(&root).unwrap();
            let home = root.join("fault-home");
            let private = plugness_platform::PrivateDirectory::create(&home).unwrap();
            let external = root.join("external.sqlite");
            let external_db = rusqlite::Connection::open(&external).unwrap();
            external_db
                .execute_batch("CREATE TABLE records(id INTEGER,private TEXT)")
                .unwrap();
            let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["data__write"],"domains":["default"],"policy":["base"],"shield":[],"secrets":{"data":["secret://db"]}}},{"kind":"Policy","name":"base","spec":{"rules":[{"id":"write","tool":"data__write","decide":"allow"}]}},{"kind":"Connector","name":"data","spec":{"type":"sql","driver":"sqlite","target":"secret://db","timeout":"1s","tools":[{"name":"write","description":"write","input":{"type":"object","properties":{"id":{"type":"integer"},"key":{"type":"string"}},"required":["id","key"]},"returns":["id"],"write":true,"idempotency":{"key":"key"},"query":"INSERT INTO records(id,private) VALUES(:id,'secret') RETURNING id","status":{"query":"SELECT id FROM records WHERE id=:id"}}]}}]});
            let mut ir = ir;
            if without_status {
                ir["resources"][3]["spec"]["tools"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("status");
            }
            let ir =
                plugness_ir::document::normalize_direct_ir(&ir, &"fixture.json".parse().unwrap())
                    .unwrap()
                    .value;
            let artifacts = crate::snapshot_publication::Artifacts::from_candidate(
                plugness_ir::snapshot::candidate(&ir).unwrap(),
                &Default::default(),
            )
            .unwrap();
            crate::snapshot_publication::publish(&root, &artifacts).unwrap();
            let domain = "default".parse().unwrap();
            let mut store = Store::open(&root, &domain, Default::default()).unwrap();
            store
                .create_session_task(&domain, "task", &"main".parse().unwrap(), 0)
                .unwrap();
            store
                .claim_session_task(
                    &domain,
                    &crate::session_store::Claim {
                        task_id: "task",
                        owner: "owner",
                        lease_id: "lease",
                        clock: 1,
                        lease_ms: 1_000_000,
                        max_concurrent: 1,
                        budget_open: true,
                    },
                )
                .unwrap();
            let fingerprint = "a".repeat(64).parse().unwrap();
            let request = crate::session_store::StartAttempt {
                task_id: "task",
                owner: "owner",
                attempt_id: "attempt",
                session_id: "session",
                host: "codex",
                fingerprint: &fingerprint,
                clock: 2,
                host_pid: None,
            };
            store.start_session_attempt(&domain, &request).unwrap();
            store.session_running(&domain, &request, true).unwrap();
            let resource = ir["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["kind"] == "Connector")
                .unwrap();
            let hash = Gateway::load(&root, resource).unwrap();
            let record = json!({"session_id":"session","task_id":"task","attempt_id":"attempt","snapshot_id":artifacts.digest().as_str(),"blueprint":"main","host":"codex","workcell":{"path":root},"fingerprint":{"connector_code_hashes":{"data":hash.hash()}}});
            let mut record = record;
            record["domain"] = json!("default");
            record["launched_by"] = json!("plugness");
            record["live_revision_at_start"] = json!(0);
            record["brief_sha256"] = json!("b".repeat(64));
            record["copy_manifest"] = json!({"schema":1,"workcell_mode":"copy","entries":[]});
            record["workcell"]["mode"] = json!("copy");
            record["workcell"]["base_commit"] = json!("none");
            record["fingerprint"]["snapshot_id"] =
                json!(format!("sha256:{}", artifacts.digest().as_str()));
            record["fingerprint"]["host"] = json!({"name":"codex"});
            record["fingerprint"]["live_revision_at_start"] = json!(0);
            record["fingerprint"]["launched_by"] = json!("plugness");
            record["fingerprint"]["workcell"] = json!({"mode":"copy","base_commit":"none"});
            record["fingerprint_sha256"] = json!(plugness_ir::canonical::sha256_hex(
                &plugness_ir::canonical::to_vec(&record["fingerprint"]).unwrap()
            ));
            crate::session_record::create(&root, &domain, &"session".parse().unwrap(), &record)
                .unwrap();
            std::fs::write(
                root.join("record.json"),
                serde_json::to_vec(&record).unwrap(),
            )
            .unwrap();
            let observed_effects=external_db.prepare("SELECT id FROM records ORDER BY id").unwrap().query_map([],|r|r.get::<_,i64>(0)).unwrap().map(|r|r.unwrap().to_string()).collect::<Vec<_>>();
            crate::fault_postconditions::assert_postconditions(&root,&mut store,&domain,artifacts.digest(),&observed_effects,&[]);
            drop(store);
            private
                .replace_file(
                    "failpoints.json",
                    &serde_json::to_vec(&json!({point:{"action":"kill","nth":1}})).unwrap(),
                )
                .unwrap();
            let spawn = |clock: &str| {
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "connector_service::tests::write_crash_child",
                        "--ignored",
                        "--nocapture",
                    ])
                    .env("CONNECTOR_TEST_ROOT", &root)
                    .env("CONNECTOR_TEST_CLOCK", clock)
                    .envs(if clock == "100000" {vec![("CONNECTOR_TEST_RECOVER","1")]} else {vec![]})
                    .env("DB", &external)
                    .env("PLUGNESS_HOME", &home)
                    .output()
                    .unwrap()
            };
            let killed = spawn("100");
            assert!(!killed.status.success());
            assert_ne!(
                killed.status.code(),
                Some(101),
                "{}",
                String::from_utf8_lossy(&killed.stderr)
            );
            assert!(!root.join("reply.json").exists());
            let count = || {
                external_db
                    .query_row("SELECT COUNT(*) FROM records", [], |r| r.get::<_, i64>(0))
                    .unwrap()
            };
            assert_eq!(count(), if point == "FP-WRITE-CALLED" { 1 } else { 0 });
            private.replace_file("failpoints.json", b"{}").unwrap();
            let recovered = spawn("100000");
            if without_status {
                assert!(recovered.status.success(),"{}",String::from_utf8_lossy(&recovered.stderr));
                let reply: Value =
                    serde_json::from_slice(&std::fs::read(root.join("reply.json")).unwrap())
                        .unwrap();
                assert_eq!(reply["result"]["Ok"]["recovery_state"], "reconcile");
                let mut store = Store::open(&root, &domain, Default::default()).unwrap();
                let expired:i64=store.connection.query_row("SELECT MAX(expires)+1 FROM approvals WHERE domain='default' AND kind='reconcile'",[],|r|r.get(0)).unwrap();
                store.expire_approvals(&domain, expired, 100).unwrap();
                crate::reconcile_sweep::sweep(&mut store, &domain, expired).unwrap();
                let state: (String, String) = store
                    .connection
                    .query_row(
                        "SELECT state,reason FROM tasks WHERE domain='default' AND task_id='task'",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert_eq!(state, ("failed".into(), "unreconciled".into()));
                assert_eq!(count(), 1);
                assert!(store.verify_trail(&domain, 10000, None).unwrap() > 0);
                let observed_effects=external_db.prepare("SELECT id FROM records ORDER BY id").unwrap().query_map([],|r|r.get::<_,i64>(0)).unwrap().map(|r|r.unwrap().to_string()).collect::<Vec<_>>();
            crate::fault_postconditions::assert_postconditions(&root,&mut store,&domain,artifacts.digest(),&observed_effects,&[]);
            drop(store);
                drop(external_db);
                drop(private);
                drop(directory);
                std::fs::remove_dir_all(root).unwrap();
                continue;
            }
            assert!(
                recovered.status.success(),
                "{}",
                String::from_utf8_lossy(&recovered.stderr)
            );
            assert_eq!(count(), 1);
            let replay = spawn("100001");
            assert!(
                replay.status.success(),
                "{}",
                String::from_utf8_lossy(&replay.stderr)
            );
            assert_eq!(count(), 1);
            let mut store = Store::open(&root, &domain, Default::default()).unwrap();
            let state: String = store
                .connection
                .query_row(
                    "SELECT state FROM tasks WHERE domain='default' AND task_id='task'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(state, "running");
            let unresolved:i64=store.connection.query_row("SELECT COUNT(*) FROM approvals WHERE domain='default' AND kind='reconcile' AND status='pending'",[],|r|r.get(0)).unwrap();
            assert_eq!(unresolved, 0);
            assert!(store.verify_trail(&domain, 10000, None).unwrap() > 0);
            let observed_effects=external_db.prepare("SELECT id FROM records ORDER BY id").unwrap().query_map([],|r|r.get::<_,i64>(0)).unwrap().map(|r|r.unwrap().to_string()).collect::<Vec<_>>();
            crate::fault_postconditions::assert_postconditions(&root,&mut store,&domain,artifacts.digest(),&observed_effects,&[]);
            drop(store);
            drop(external_db);
            drop(private);
            drop(directory);
            std::fs::remove_dir_all(root).unwrap();
        }
    }
    #[test]
    fn normalized_snapshot_real_file_gate_shield_and_pinned_hash() {
        let mut random = [0; 16];
        getrandom::fill(&mut random).unwrap();
        let root = std::env::temp_dir().join(format!(
            "connector-service-{}",
            plugness_ir::canonical::sha256_hex(&random)
        ));
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/readme.txt"), "untrusted fixture text").unwrap();
        let ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},{"kind":"Blueprint","name":"main","spec":{"instructions":"Work","tools":["docs__read"],"domains":["default"],"policy":["base"],"shield":[]}},{"kind":"Policy","name":"base","spec":{"rules":[{"id":"read","tool":"docs__read","decide":"allow"}]}},{"kind":"Connector","name":"docs","spec":{"type":"file","root":"docs","tools":[{"name":"read","description":"read","input":{"type":"object","properties":{}},"returns":["content"],"op":"read","path":"readme.txt"}]}}]});
        let ir = plugness_ir::document::normalize_direct_ir(&ir, &"fixture.json".parse().unwrap())
            .unwrap()
            .value;
        let artifacts = crate::snapshot_publication::Artifacts::from_candidate(
            plugness_ir::snapshot::candidate(&ir).unwrap(),
            &Default::default(),
        )
        .unwrap();
        crate::snapshot_publication::publish(&root, &artifacts).unwrap();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&root, &domain, Default::default()).unwrap();
        store
            .create_session_task(&domain, "task", &"main".parse().unwrap(), 0)
            .unwrap();
        let gateway = Gateway::load(
            &root,
            ir["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["kind"] == "Connector")
                .unwrap(),
        )
        .unwrap();
        let mut record = json!({"session_id":"session","task_id":"task","attempt_id":"attempt","snapshot_id":artifacts.digest().as_str(),"blueprint":"main","host":"codex","workcell":{"path":root},"fingerprint":{"connector_code_hashes":{"docs":gateway.hash()}}});
        let result = call(
            &root,
            &mut store,
            &domain,
            &record,
            Role::Main,
            "docs__read",
            &json!({}),
            1,
        )
        .unwrap();
        assert!(
            result["result"]["content"]
                .as_str()
                .unwrap()
                .contains("untrusted fixture text")
        );
        assert_eq!(result["result"]["blocked"], false);
        let rows = store
            .query_trail(
                &domain,
                &crate::trail_store::Query {
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(rows.records.iter().any(|r| r["type"] == "decision"));
        assert!(rows.records.iter().any(|r| r["type"] == "shield"));
        record["fingerprint"]["connector_code_hashes"]["docs"] = json!("0".repeat(64));
        assert_eq!(
            call(
                &root,
                &mut store,
                &domain,
                &record,
                Role::Main,
                "docs__read",
                &json!({}),
                2
            )
            .unwrap_err(),
            "connector_hash_mismatch"
        );
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }
}
