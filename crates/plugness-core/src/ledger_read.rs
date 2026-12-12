//! Read-only Ledger views. No state repair, lease refresh or implicit acceptance.
use crate::{session_store::Error, sqlite_store::Store};
use plugness_types::DomainId;
use rusqlite::params;
use serde_json::{Value, json};
impl Store {
    pub fn ledger_status(&mut self, domain: &DomainId, task_id: &str) -> Result<Value, Error> {
        let task = self.session_task(domain, task_id)?;
        let mut statement=self.connection.prepare("SELECT attempt_id,session_id,contract_version,started,ended,outcome,artifact_keys,check_failures FROM attempts WHERE domain=?1 AND task_id=?2 ORDER BY started,attempt_id")?;
        let attempts=statement.query_map(params![domain.as_str(),task_id],|r|Ok(json!({"attempt_id":r.get::<_,String>(0)?,"session_id":r.get::<_,String>(1)?,"contract_version":r.get::<_,u64>(2)?,"started":r.get::<_,i64>(3)?,"ended":r.get::<_,Option<i64>>(4)?,"outcome":r.get::<_,Option<String>>(5)?,"artifacts":serde_json::from_str::<Value>(&r.get::<_,String>(6)?).unwrap_or(Value::Null),"check_failures":r.get::<_,u64>(7)?})))?.collect::<Result<Vec<_>,_>>()?;
        let progress:Option<String>=self.connection.query_row("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND type='message' AND json_extract(payload,'$.type') IN ('progress','submit') ORDER BY seq DESC LIMIT 1",params![domain.as_str(),task_id],|r|r.get(0)).optional()?;
        let check_failures = attempts
            .last()
            .and_then(|a| a["check_failures"].as_u64())
            .unwrap_or(0);
        Ok(
            json!({"task_id":task.id,"state":task.state,"reason":task.reason,"contract_version":task.contract_version,"attempts":attempts,"check_failures":check_failures,"progress":progress.and_then(|s|serde_json::from_str::<Value>(&s).ok())}),
        )
    }
    pub fn ledger_collect(&mut self, domain: &DomainId, task_id: &str) -> Result<Value, Error> {
        let status = self.ledger_status(domain, task_id)?;
        let accepted:Option<String>=self.connection.query_row("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND type='acceptance' ORDER BY seq DESC LIMIT 1",params![domain.as_str(),task_id],|r|r.get(0)).optional()?;
        Ok(
            json!({"task":status,"acceptance":accepted.and_then(|s|serde_json::from_str::<Value>(&s).ok())}),
        )
    }
}
use rusqlite::OptionalExtension;
