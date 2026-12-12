//! Accepted-result cache at structured task intake; missing observations bypass.
use super::*;
use std::path::Path;
pub struct Context<'a> {
    pub root: &'a Path,
    pub ir: &'a Value,
    pub classes: &'a Value,
    pub knowledge_version: Option<&'a str>,
    /// Current P3 durations by Cache resource name, separate from immutable IR.
    pub ttl_overrides: Option<&'a Value>,
}
impl Context<'_> {
    fn extension(&self) -> Option<&str> {
        self.ir["resources"]
            .as_array()?
            .iter()
            .find(|r| r["kind"] == "Project")?["spec"]["backends"]["cache"]["extension"]
            .as_str()
    }
    fn identity(&self, name: &str, bp: &Value, input: &Value) -> Option<(String, String, i64)> {
        if !cacheable(bp, self.classes) {
            return None;
        }
        let base = input["base_commit"].as_str()?;
        if base != "none"
            && !(matches!(base.len(), 40 | 64) && base.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return None;
        }
        let knowledge = self.knowledge_version?;
        let candidate = plugness_ir::snapshot::candidate(self.ir).ok()?;
        let index = plugness_ir::index::SnapshotIndex::from_bytes(
            &candidate.bytes,
            candidate.id.strip_prefix("sha256:")?,
        )
        .ok()?;
        let hash = index.blueprint_hash(name).ok()?;
        let cache = bp["cache"].as_str()?;
        let spec = &self.ir["resources"]
            .as_array()?
            .iter()
            .find(|r| r["kind"] == "Cache" && r["name"] == cache)?["spec"];
        let ttl = self
            .ttl_overrides
            .and_then(|v| v.get(cache))
            .unwrap_or(&spec["ttl"])
            .as_str()
            .unwrap_or("1h")
            .parse::<plugness_types::Duration>()
            .ok()?
            .as_millis()
            .try_into()
            .ok()?;
        let key = cache_key(
            &hash,
            input,
            &format!("{base};{knowledge}"),
            env!("CARGO_PKG_VERSION"),
        )
        .ok()?;
        Some((key, hash, ttl))
    }
    pub fn lookup(
        &self,
        store: &mut Store,
        domain: &DomainId,
        name: &str,
        bp: &Value,
        input: &Value,
        clock: i64,
    ) -> Result<Option<Value>, Error> {
        let Some((key, hash, ttl)) = self.identity(name, bp, input) else {
            return Ok(None);
        };
        // Validate referenced bytes before publishing a cache-hit audit.
        let external = if let Some(name) = self.extension() {
            let mut adapter =
                crate::library_backend::load(self.root, name).map_err(Error::Rejected)?;
            if adapter.interface() != "CacheStore" {
                return Err(Error::Rejected("backend_interface_mismatch"));
            }
            let value=crate::backend::dispatch(adapter.as_mut(),"CacheStore.get",&json!({"domain":domain.as_str(),"key":key.trim_start_matches("sha256:"),"now":clock})).map_err(|_|Error::Rejected("cache_backend_failed"))?;
            if value.is_null() {
                return Ok(None);
            }
            let stored = value["stored"].as_i64().ok_or_else(invalid)?;
            if clock < stored
                || stored.saturating_add(ttl) <= clock
                || value["expires"].as_i64().ok_or_else(invalid)? <= clock
            {
                return Ok(None);
            }
            Some(value["value"].clone())
        } else {
            None
        };
        let raw: Option<Vec<u8>> = if external.is_some() {
            None
        } else {
            store
                .connection
                .query_row(
                    "SELECT result FROM result_cache WHERE domain=?1 AND key=?2",
                    params![domain.as_str(), key.trim_start_matches("sha256:")],
                    |r| r.get(0),
                )
                .optional()?
        };
        let Some(value) = external
            .clone()
            .or_else(|| raw.and_then(|v| serde_json::from_slice::<Value>(&v).ok()))
        else {
            return Ok(None);
        };
        let Some(task) = value["source_task_id"].as_str() else {
            return Ok(None);
        };
        if store.session_task(domain, task)?.state != "done" {
            return Ok(None);
        }
        let local = crate::artifact_store::Local::open(self.root)
            .map_err(|_| Error::Rejected("cache_artifact_store"))?;
        for artifact in value["artifacts"].as_array().ok_or_else(invalid)? {
            let key = string(artifact, "key")?;
            let Ok(stat) = local.stat(store, domain, key) else {
                return Ok(None);
            };
            if artifact["checksum"] != stat.checksum
                || local.get(store, domain, key, clock).is_err()
            {
                return Ok(None);
            }
        }
        if external.is_some() {
            let tx = store
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            audit(
                &tx,
                domain,
                clock,
                "cache_hit",
                None,
                0,
                json!({"key":key,"blueprint_hash":hash,"backend":self.extension()}),
            )?;
            tx.commit()?;
            Ok(Some(value))
        } else {
            store.result_lookup(domain, &key, bp, self.classes, ttl, clock)
        }
    }
    pub fn accepted(
        &self,
        store: &mut Store,
        domain: &DomainId,
        name: &str,
        bp: &Value,
        task: &str,
        clock: i64,
    ) -> Result<bool, Error> {
        if store.session_task(domain, task)?.state != "done" {
            return Ok(false);
        }
        let raw:Option<String>=store.connection.query_row("SELECT body FROM task_contracts WHERE domain=?1 AND task_id=?2 ORDER BY version DESC LIMIT 1",params![domain.as_str(),task],|r|r.get(0)).optional()?;
        let Some(raw) = raw else { return Ok(false) };
        let input: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
        let Some((key, hash, ttl)) = self.identity(name, bp, &input) else {
            return Ok(false);
        };
        let mut value = store.multiagent_collect(domain, task)?;
        if value["stale"] == true || value["late"] == true || value["check"]["result"] != "pass" {
            return Ok(false);
        }
        value["cached"] = json!(true);
        value["source_task_id"] = json!(task);
        value["source_attempt_id"] = value["attempt_id"].clone();
        value["stored_at"] =
            json!(crate::extension_runtime::rfc3339(clock).map_err(|_| invalid())?);
        if let Some(name) = self.extension() {
            let mut adapter =
                crate::library_backend::load(self.root, name).map_err(Error::Rejected)?;
            if adapter.interface() != "CacheStore" {
                return Err(Error::Rejected("backend_interface_mismatch"));
            }
            crate::backend::dispatch(adapter.as_mut(),"CacheStore.put",&json!({"domain":domain.as_str(),"key":key.trim_start_matches("sha256:"),"value":value,"now":clock,"ttl_seconds":ttl/1000,"meta":{"blueprint_hash":hash}})).map_err(|_|Error::Rejected("cache_backend_failed"))?;
            Ok(true)
        } else {
            store.result_put(domain, &key, &hash, bp, self.classes, &value, ttl, clock)
        }
    }
}
