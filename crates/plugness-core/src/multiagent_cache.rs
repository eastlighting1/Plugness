//! Accepted-result cache at structured task intake; missing observations bypass.
use super::*;
use std::path::Path;
pub struct Context<'a> {
    pub root: &'a Path,
    pub ir: &'a Value,
    pub classes: &'a Value,
    /// Current P3 durations by Cache resource name, separate from immutable IR.
    pub ttl_overrides: Option<&'a Value>,
}
/// Read only where every bundled host and Connector that names the tool says so.
pub(crate) fn tool_classes(ir: &Value) -> Value {
    use plugness_ir::decision::Effect;
    let mut classes = serde_json::Map::new();
    let bundle = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_owned));
    for host in ["claude", "codex"] {
        let Some(loaded) = bundle
            .as_deref()
            .and_then(|root| crate::manifest_load::load(root, host).ok())
        else {
            continue;
        };
        for (name, tool) in &loaded.manifest.tool_metadata {
            let class = match tool.effect {
                Effect::Read => "read",
                Effect::Write => "write",
                Effect::Exec => "execute",
                Effect::Other => "unknown",
            };
            let known = classes.entry(name.clone()).or_insert_with(|| json!(class));
            if *known != class {
                *known = json!("unknown");
            }
        }
    }
    for connector in ir["resources"].as_array().into_iter().flatten() {
        let (true, Some(name)) = (connector["kind"] == "Connector", connector["name"].as_str())
        else {
            continue;
        };
        for tool in connector["spec"]["tools"].as_array().into_iter().flatten() {
            if let Some(tool_name) = tool["name"].as_str() {
                let class = if tool["write"] == true { "write" } else { "read" };
                classes.insert(format!("{name}__{tool_name}"), json!(class));
            }
        }
    }
    Value::Object(classes)
}
fn spec<'a>(ir: &'a Value, kind: &str, name: &str) -> Option<&'a Value> {
    ir["resources"]
        .as_array()?
        .iter()
        .find(|r| r["kind"] == kind && r["name"] == name)
        .map(|r| &r["spec"])
}
/// The lifetimes that hold now for the Cache resources of this document.
fn current_ttl(root: &Path, domain: &DomainId, snapshot: &plugness_types::Sha256, ir: &Value) -> Value {
    Value::Object(
        ir["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["kind"] == "Cache")
            .filter_map(|r| {
                let name = r["name"].as_str()?;
                let now = crate::service_api::effective_resource(
                    root, domain, snapshot, "Cache", &name.parse().ok()?,
                )
                .ok()?;
                Some((name.to_owned(), now["ttl"].clone()))
            })
            .filter(|(_, ttl)| ttl.is_string())
            .collect(),
    )
}
/// A request that an operator or the router hands in: the stored result of an
/// equal one, if there is any. Every problem is a miss.
pub(crate) fn intake(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    snapshot: &plugness_types::Sha256,
    ir: &Value,
    blueprint: &str,
    contract: &Value,
    clock: i64,
) -> Option<Value> {
    let bp = spec(ir, "Blueprint", blueprint).filter(|bp| bp["cache"].is_string())?;
    let (classes, ttl) = (tool_classes(ir), current_ttl(root, domain, snapshot, ir));
    Context { root, ir, classes: &classes, ttl_overrides: Some(&ttl) }
        .lookup(store, domain, blueprint, bp, contract, clock)
        .ok()
        .flatten()
}
/// Keeps the accepted result of a finished task for the next equal request.
pub(crate) fn remember(root: &Path, store: &mut Store, domain: &DomainId, task: &str, clock: i64) {
    let _ = (|| {
        let record = last_record(root, store, domain, task)?;
        let name = record["blueprint"].as_str()?;
        let snapshot = record["snapshot_id"].as_str()?.parse().ok()?;
        let ir = crate::snapshot_store::load_artifacts(root, &snapshot).ok()?;
        let bp = spec(&ir, "Blueprint", name).filter(|bp| bp["cache"].is_string())?;
        let (classes, ttl) = (tool_classes(&ir), current_ttl(root, domain, &snapshot, &ir));
        Context { root, ir: &ir, classes: &classes, ttl_overrides: Some(&ttl) }
            .accepted(store, domain, name, bp, task, clock)
            .ok()
    })();
}
fn last_record(root: &Path, store: &Store, domain: &DomainId, task: &str) -> Option<Value> {
    let session: String = store
        .connection
        .query_row(
            "SELECT session_id FROM attempts WHERE domain=?1 AND task_id=?2 ORDER BY started DESC,attempt_id DESC LIMIT 1",
            params![domain.as_str(), task],
            |r| r.get(0),
        )
        .ok()?;
    crate::session_record::read(root, domain, &session.parse().ok()?).ok()
}
fn commit(base: &str) -> bool {
    matches!(base.len(), 40 | 64) && base.bytes().all(|b| b.is_ascii_hexdigit())
}
/// The commit that `HEAD` names now. A Project outside Git has none.
fn head(root: &Path) -> Option<String> {
    if !root.join(".git").exists() {
        return Some("none".into());
    }
    let file = if cfg!(windows) { "git.exe" } else { "git" };
    let git = std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|directory| directory.join(file))
        .find(|path| path.is_absolute() && path.is_file() && !path.starts_with(root))?;
    let out = crate::git_process::Runner::new(&git)
        .ok()?
        .run(
            root,
            &["rev-parse".into(), "--verify".into(), "HEAD^{commit}".into()],
            std::time::Duration::from_secs(5),
            4096,
        )
        .ok()?;
    let base = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.success && commit(&base)).then_some(base)
}
impl Context<'_> {
    fn extension(&self) -> Option<&str> {
        self.ir["resources"]
            .as_array()?
            .iter()
            .find(|r| r["kind"] == "Project")?["spec"]["backends"]["cache"]["extension"]
            .as_str()
    }
    /// `input` names its data exactly: a commit or `none`.
    fn identity(
        &self,
        name: &str,
        bp: &Value,
        input: &Value,
        knowledge: &str,
    ) -> Option<(String, String, i64)> {
        if !cacheable(bp, self.classes) {
            return None;
        }
        let base = input["base_commit"].as_str()?;
        if base != "none" && !commit(base) {
            return None;
        }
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
        // Only the kinds of work that the Cache lists are kept.
        let kind = input["task_type"].as_str()?;
        if !spec["task_types"].as_array()?.iter().any(|t| t == kind) {
            return None;
        }
        let declared = spec["data_version"].as_str().unwrap_or_default();
        let data = if declared.is_empty() {
            format!("{base};{knowledge}")
        } else {
            format!("{base};{knowledge};{declared}")
        };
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
            &data,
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
        if !bp["cache"].is_string() || !cacheable(bp, self.classes) {
            return Ok(None);
        }
        let mut input = input.clone();
        if input["base_commit"] == "HEAD" {
            let Some(head) = head(self.root) else {
                return Ok(None);
            };
            input["base_commit"] = json!(head);
        }
        let knowledge = match bp["knowledge"].as_str() {
            None => "none".to_owned(),
            Some(index) => {
                let version = spec(self.ir, "Knowledge", index).and_then(|s| {
                    crate::knowledge_index::selected(store, domain, index, s).ok()
                });
                let Some(version) = version else {
                    return Ok(None);
                };
                version.to_string()
            }
        };
        let Some((key, hash, ttl)) = self.identity(name, bp, &input, &knowledge) else {
            return Ok(None);
        };
        // Validate referenced bytes before publishing a cache-hit audit.
        let external = if self.extension().is_some() {
            let mut adapter =
                crate::external_backend::cache(self.root, self.ir).map_err(Error::Rejected)?;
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
    /// The oldest results leave when a Cache holds more than it may.
    fn bound(&self, store: &Store, domain: &DomainId, bp: &Value) -> Result<(), Error> {
        let Some(max) = bp["cache"]
            .as_str()
            .and_then(|name| spec(self.ir, "Cache", name))
            .map(|s| s["max_entries"].as_i64().unwrap_or(10_000))
        else {
            return Ok(());
        };
        let candidate = plugness_ir::snapshot::candidate(self.ir).map_err(|_| invalid())?;
        let (_, hashes) = candidate.indexed().map_err(|_| invalid())?;
        let users: Vec<&str> = self.ir["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["kind"] == "Blueprint" && r["spec"]["cache"] == bp["cache"])
            .filter_map(|r| hashes.get(r["name"].as_str()?).map(String::as_str))
            .collect();
        store.connection.execute(
            "DELETE FROM result_cache WHERE domain=?1 AND key IN (SELECT key FROM result_cache WHERE domain=?1 AND blueprint_hash IN (SELECT value FROM json_each(?2)) ORDER BY created DESC,key LIMIT -1 OFFSET ?3)",
            params![domain.as_str(), json!(users).to_string(), max],
        )?;
        Ok(())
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
        // What the session really read, not what is current now.
        let record = last_record(self.root, store, domain, task).unwrap_or_default();
        let mut input = input;
        if input["base_commit"] == "HEAD" {
            input["base_commit"] = record["workcell"]["base_commit"].clone();
        }
        let knowledge = if bp["knowledge"].is_string() {
            match record["fingerprint"]["knowledge_index_version"].as_i64() {
                Some(version) => version.to_string(),
                None => return Ok(false),
            }
        } else {
            "none".to_owned()
        };
        let Some((key, hash, ttl)) = self.identity(name, bp, &input, &knowledge) else {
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
        if self.extension().is_some() {
            let mut adapter =
                crate::external_backend::cache(self.root, self.ir).map_err(Error::Rejected)?;
            if adapter.interface() != "CacheStore" {
                return Err(Error::Rejected("backend_interface_mismatch"));
            }
            crate::backend::dispatch(adapter.as_mut(),"CacheStore.put",&json!({"domain":domain.as_str(),"key":key.trim_start_matches("sha256:"),"value":value,"now":clock,"ttl_seconds":ttl/1000,"meta":{"blueprint_hash":hash}})).map_err(|_|Error::Rejected("cache_backend_failed"))?;
            Ok(true)
        } else {
            let stored =
                store.result_put(domain, &key, &hash, bp, self.classes, &value, ttl, clock)?;
            self.bound(store, domain, bp)?;
            Ok(stored)
        }
    }
}
