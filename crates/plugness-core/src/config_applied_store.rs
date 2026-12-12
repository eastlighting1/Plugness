//! Trusted config-applied persistence. The caller must establish actual host/core
//! application acknowledgement; this storage operation does not infer it.
use crate::{
    sqlite_store::{self, Store},
    trail_store,
};
use plugness_ir::{
    canonical::{self, MAX_SAFE_INTEGER},
    retention_policy::PayloadMode,
    runtime_p2::Method,
    trail_mask::{self, Secret},
    trail_record::Event,
};
use plugness_types::{DomainId, Sha256};
use rusqlite::{TransactionBehavior, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct ConfigApplied<'a> {
    pub task_id: &'a str,
    pub attempt_id: &'a str,
    pub expected_session_id: &'a str,
    pub lease_owner: &'a str,
    pub expected_epoch: u64,
    pub clock: i64,
    pub revision: u64,
    pub snapshot_id: &'a Sha256,
    pub items: &'a [Value],
    pub method: Method,
    pub payload_mode: PayloadMode,
}
#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidInput,
    Conflict,
    InvalidLease,
    Audit(&'static str),
}
impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sql(value)
    }
}
pub struct AppliedRecord {
    seq: u64,
    hash: String,
}
impl AppliedRecord {
    pub fn seq(&self) -> u64 {
        self.seq
    }
    pub fn hash(&self) -> &str {
        &self.hash
    }
}
fn id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
fn bounded(value: &Value, depth: usize, bytes: &mut usize) -> Result<(), Error> {
    if depth > 32 {
        return Err(Error::InvalidInput);
    }
    let size = match value {
        Value::String(s) => s.len(),
        _ => 1,
    };
    *bytes = bytes
        .checked_add(size)
        .filter(|n| *n <= trail_mask::MAX_BYTES)
        .ok_or(Error::InvalidInput)?;
    match value {
        Value::Array(values) => {
            for v in values {
                bounded(v, depth + 1, bytes)?
            }
        }
        Value::Object(values) => {
            for (k, v) in values {
                *bytes = bytes
                    .checked_add(k.len())
                    .filter(|n| *n <= trail_mask::MAX_BYTES)
                    .ok_or(Error::InvalidInput)?;
                bounded(v, depth + 1, bytes)?;
            }
        }
        _ => (),
    }
    Ok(())
}
impl Store {
    pub fn record_config_applied(
        &mut self,
        domain: &DomainId,
        request: &ConfigApplied<'_>,
        secrets: &[Secret],
    ) -> Result<AppliedRecord, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        if !id(request.task_id)
            || !id(request.attempt_id)
            || !id(request.expected_session_id)
            || !id(request.lease_owner)
            || request.expected_epoch > MAX_SAFE_INTEGER as u64
            || request.revision > MAX_SAFE_INTEGER as u64
            || !(0..=MAX_SAFE_INTEGER).contains(&request.clock)
            || request.items.len() > 10_000
        {
            return Err(Error::InvalidInput);
        }
        let mut items = BTreeMap::new();
        let mut bytes = 0;
        for item in request.items {
            bounded(item, 0, &mut bytes)?;
            let object = item.as_object().ok_or(Error::InvalidInput)?;
            if object.len() != 3 || !object.contains_key("from") || !object.contains_key("to") {
                return Err(Error::InvalidInput);
            }
            let key = object
                .get("key")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .ok_or(Error::InvalidInput)?;
            canonical::to_vec(item).map_err(|_| Error::InvalidInput)?;
            if items.insert(key, item).is_some() {
                return Err(Error::InvalidInput);
            }
        }
        let method = match request.method {
            Method::RuntimeChange => "runtime_change",
            Method::Resume => "resume",
            Method::NewThread => "new_thread",
        };
        let payload = json!({"revision":request.revision,"items":items.into_values().collect::<Vec<_>>(),"method":method,"snapshot_id":request.snapshot_id.as_str()});
        let payload = trail_mask::mask(&payload, secrets).map_err(Error::Audit)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id WHERE t.domain=?1 AND t.task_id=?2 AND t.state='running' AND t.reason IS NULL AND t.waiting_deadline IS NULL AND typeof(t.epoch)='integer' AND t.epoch=?3 AND t.lease_owner=?4 AND typeof(t.lease_expires)='integer' AND t.lease_expires>?5 AND t.lease_expires<=?8 AND typeof(t.updated)='integer' AND t.updated BETWEEN 0 AND ?5 AND typeof(t.created)='integer' AND t.created BETWEEN 0 AND t.updated AND typeof(t.contract_version)='integer' AND t.contract_version BETWEEN 1 AND ?8 AND a.attempt_id=?6 AND a.session_id=?7 AND a.ended IS NULL AND a.outcome IS NULL AND typeof(a.started)='integer' AND a.started BETWEEN 0 AND ?5 AND typeof(a.contract_version)='integer' AND a.contract_version=t.contract_version)",params![domain.as_str(),request.task_id,request.expected_epoch,request.lease_owner,request.clock,request.attempt_id,request.expected_session_id,MAX_SAFE_INTEGER],|r|r.get(0))?;
        if !valid {
            return Err(Error::Conflict);
        }
        let attempts: i64 = tx.query_row(
            "SELECT count(*) FROM attempts WHERE domain=?1 AND task_id=?2 AND ended IS NULL",
            params![domain.as_str(), request.task_id],
            |r| r.get(0),
        )?;
        if attempts != 1 {
            return Err(Error::Conflict);
        }
        let (leases,valid_leases):(i64,i64)=tx.query_row("SELECT count(*),coalesce(sum(CASE WHEN owner=?3 AND typeof(granted)='integer' AND granted BETWEEN 0 AND ?4 AND typeof(lease_ms)='integer' AND lease_ms BETWEEN 1 AND ?5 AND typeof(expires)='integer' AND expires>?4 AND expires<=?5 AND expires=(SELECT lease_expires FROM tasks WHERE domain=?1 AND task_id=?2) AND release_reason IS NULL THEN 1 ELSE 0 END),0) FROM leases WHERE domain=?1 AND task_id=?2 AND released IS NULL",params![domain.as_str(),request.task_id,request.lease_owner,request.clock,MAX_SAFE_INTEGER],|r|Ok((r.get(0)?,r.get(1)?)))?;
        if leases != 1 || valid_leases != 1 {
            return Err(Error::InvalidLease);
        }
        let event = Event {
            kind: "config_applied".into(),
            time: request.clock,
            session: Some(request.expected_session_id.into()),
            task: Some(request.task_id.into()),
            attempt: Some(request.attempt_id.into()),
            actor: "plugness".into(),
            live_revision: request.revision,
            payload,
        };
        let storage = if request.payload_mode == PayloadMode::HashOnly {
            trail_store::PayloadStorage::HashOnly
        } else {
            trail_store::PayloadStorage::Full
        };
        let record =
            trail_store::append_mode(&tx, domain, &event, storage).map_err(Error::Store)?;
        let seq = record["seq"]
            .as_u64()
            .ok_or(Error::Audit("invalid sequence"))?;
        let hash = record["hash"]
            .as_str()
            .ok_or(Error::Audit("invalid hash"))?
            .to_owned();
        tx.commit()?;
        Ok(AppliedRecord { seq, hash })
    }
}
