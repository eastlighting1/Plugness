use super::*;
impl Service<'_> {
    pub(super) fn session_result(&mut self, p: &Value) -> Result<Value, RpcError> {
        strict(p, &["session_id", "wait", "timeout_ms"], &["session_id"])?;
        let session = text(p, "session_id")?;
        if p.get("wait").is_some_and(|v| !v.is_boolean())
            || p.get("timeout_ms").is_some_and(|v| v.as_u64().is_none())
        {
            return Err(protocol(-32602, "invalid_params"));
        }
        let mut q=self.store.connection.prepare("SELECT t.task_id,t.state,t.reason,a.artifact_keys FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.session_id=?2").map_err(db)?;
        use rusqlite::OptionalExtension;
        let row = q
            .query_row(rusqlite::params![self.domain.as_str(), session], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .optional()
            .map_err(db)?;
        let Some((task, state, reason, artifacts)) = row else {
            return Ok(failure("not_found"));
        };
        drop(q);
        let collected = self.store.ledger_collect(self.domain, &task).ok();
        let terminal = matches!(state.as_str(), "done" | "failed" | "cancelled");
        // The session has delivered. Only a decision about the result is missing.
        let delivered = state == "checking"
            && crate::task_turns::decision_due(self.store, self.domain, &task).unwrap_or(false);
        Ok(ok(
            json!({"final":terminal,"awaiting_acceptance":delivered,"status":match state.as_str(){"queued"=>"waiting","claimed"|"cancelling"=>"running","reconcile"=>"checking",s=>s},"reason":reason,"evidence":collected.as_ref().and_then(|v|v.get("evidence")).cloned().unwrap_or(json!([])),"artifacts":serde_json::from_str::<Value>(&artifacts).map_err(|_|protocol(-32603,"store_corrupt"))?}),
        ))
    }
    pub(super) fn purge(&mut self, p: &Value) -> Result<Value, RpcError> {
        strict(p, &["scope"], &[])?;
        let empty = json!({});
        let scope = p.get("scope").unwrap_or(&empty);
        strict(scope, &["blueprint", "older_than"], &[])?;
        let hash = if let Some(v) = scope.get("blueprint") {
            let name = v
                .as_str()
                .ok_or_else(|| protocol(-32602, "invalid_params"))?;
            let ir = crate::development_ops::document(self.root)
                .map_err(|_| protocol(-32603, "snapshot_unavailable"))?;
            let candidate = plugness_ir::snapshot::candidate(&ir)
                .map_err(|_| protocol(-32603, "snapshot_invalid"))?;
            let (_, hashes) = candidate
                .indexed()
                .map_err(|_| protocol(-32603, "snapshot_invalid"))?;
            Some(
                hashes
                    .get(name)
                    .ok_or_else(|| protocol(-32602, "blueprint_not_found"))?
                    .clone(),
            )
        } else {
            None
        };
        let older = if let Some(v) = scope.get("older_than") {
            let d: plugness_types::Duration = v
                .as_str()
                .ok_or_else(|| protocol(-32602, "invalid_params"))?
                .parse()
                .map_err(|_| protocol(-32602, "invalid_params"))?;
            Some(self.clock.saturating_sub(d.as_millis() as i64))
        } else {
            None
        };
        let document = crate::development_ops::document(self.root);
        if document.is_err()
            && [
                "plugness.yaml",
                "plugness.onto.ttl",
                ".plugness/state/active.json",
            ]
            .iter()
            .any(|p| self.root.join(p).exists())
        {
            return Ok(failure("configuration_invalid"));
        }
        let document = document.ok();
        let configured = document.as_ref().and_then(|ir| {
            ir["resources"]
                .as_array()
                .and_then(|rs| rs.iter().find(|r| r["kind"] == "Project"))
                .and_then(|p| p.pointer("/spec/backends/cache/extension"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
        if let Some(name) = configured {
            let mut adapter =
                document.as_ref().ok_or("adapter_not_declared").and_then(|ir| crate::external_backend::cache(self.root, ir)).map_err(|r| protocol(-32603, r))?;
            let mut filter = json!({});
            if let Some(hash) = hash {
                filter["blueprint_hash"] = json!(hash);
            }
            if let Some(older) = older {
                filter["older_than"] = json!(older);
            }
            let result = crate::backend::dispatch(
                adapter.as_mut(),
                "CacheStore.purge",
                &json!({"domain":self.domain.as_str(),"filter":filter}),
            )
            .map_err(|e| protocol(-32603, e.reason))?;
            let count = result["purged"]
                .as_u64()
                .ok_or_else(|| protocol(-32603, "backend_response"))?;
            self.store.append_masked_event(self.domain,&plugness_ir::trail_record::Event{kind:"config_change".into(),time:self.clock,session:None,task:None,attempt:None,actor:"operator".into(),live_revision:0,payload:json!({"operation":"cache.purge","backend":name,"purged":count,"scope":scope})}).map_err(|_|protocol(-32603,"trail_write_failed"))?;
            return Ok(ok(json!({"purged":count})));
        }
        let tx = self
            .store
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db)?;
        let count=tx.execute("DELETE FROM result_cache WHERE domain=?1 AND key NOT LIKE 'idem/%' AND (?2 IS NULL OR blueprint_hash=?2) AND (?3 IS NULL OR created<?3)",rusqlite::params![self.domain.as_str(),hash,older]).map_err(db)?;
        let event = plugness_ir::trail_record::Event {
            kind: "config_change".into(),
            time: self.clock,
            session: None,
            task: None,
            attempt: None,
            actor: "operator".into(),
            live_revision: 0,
            payload: json!({"operation":"cache.purge","purged":count,"scope":scope}),
        };
        crate::trail_store::append_in(&tx, self.domain, &event)
            .map_err(|_| protocol(-32603, "trail_write_failed"))?;
        tx.commit().map_err(db)?;
        Ok(ok(json!({"purged":count})))
    }
    pub(super) fn ledger(&mut self, method: &str, p: &Value) -> Result<Value, RpcError> {
        if method == "ledger.show" {
            strict(p, &["task_id"], &["task_id"])?;
            let id = text(p, "task_id")?;
            let Some(mut task) = self.task_record(id)? else {
                return Ok(failure("not_found"));
            };
            self.describe(std::slice::from_mut(&mut task))?;
            let mut q=self.store.connection.prepare("SELECT attempt_id,task_id,contract_version,session_id,host,fingerprint,started,ended,outcome,artifact_keys FROM attempts WHERE domain=?1 AND task_id=?2 ORDER BY started,attempt_id").map_err(db)?;
            let attempts=q.query_map(rusqlite::params![self.domain.as_str(),id],|r|Ok(json!({"attempt_id":r.get::<_,String>(0)?,"task_id":r.get::<_,String>(1)?,"contract_version":r.get::<_,u64>(2)?,"session_id":r.get::<_,String>(3)?,"host":r.get::<_,String>(4)?,"fingerprint":r.get::<_,String>(5)?,"started":events::rfc3339(r.get(6)?),"ended":r.get::<_,Option<i64>>(7)?.map(events::rfc3339),"outcome":r.get::<_,Option<String>>(8)?,"artifact_keys":serde_json::from_str::<Value>(&r.get::<_,String>(9)?).unwrap_or(Value::Null)}))).map_err(db)?.collect::<Result<Vec<_>,_>>().map_err(db)?;
            return Ok(ok(json!({"task":task,"attempts":attempts})));
        }
        strict(p, &["state", "parent_task_id", "limit", "cursor"], &[])?;
        let limit = match p.get("limit") {
            Some(v) => v
                .as_u64()
                .ok_or_else(|| protocol(-32602, "invalid_params"))?,
            None => 100,
        };
        if !(1..=1000).contains(&limit) {
            return Err(protocol(-32602, "invalid_params"));
        }
        for k in ["state", "parent_task_id", "cursor"] {
            if p.get(k).is_some_and(|v| !v.is_string()) {
                return Err(protocol(-32602, "invalid_params"));
            }
        }
        let mut q=self.store.connection.prepare("SELECT task_id FROM tasks WHERE domain=?1 AND (?2 IS NULL OR state=?2) AND (?3 IS NULL OR parent_task_id=?3) AND (?4 IS NULL OR task_id>?4) ORDER BY task_id LIMIT ?5").map_err(db)?;
        let mut ids = q
            .query_map(
                rusqlite::params![
                    self.domain.as_str(),
                    p["state"].as_str(),
                    p["parent_task_id"].as_str(),
                    p["cursor"].as_str(),
                    limit + 1
                ],
                |r| r.get::<_, String>(0),
            )
            .map_err(db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db)?;
        drop(q);
        let complete = ids.len() <= limit as usize;
        ids.truncate(limit as usize);
        let cursor = if complete { None } else { ids.last().cloned() };
        let mut tasks = ids
            .iter()
            .filter_map(|id| self.task_record(id).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        self.describe(&mut tasks)?;
        Ok(ok(
            json!({"tasks":tasks,"complete":complete,"cursor":cursor}),
        ))
    }
    /// What came of a task: the last check, who accepted the result, the tasks
    /// below it, and what Agents that got its result as input said about it.
    pub(super) fn outcome(&self, id: &str, data: &mut Value) -> Result<(), RpcError> {
        use rusqlite::{params, OptionalExtension};
        let domain = self.domain.as_str();
        let last = |query: &str| -> Result<Option<Value>, RpcError> {
            let raw: Option<Option<String>> = self.store.connection
                .query_row(query, params![domain, id], |r| r.get(0)).optional().map_err(db)?;
            Ok(raw.flatten().and_then(|raw| serde_json::from_str(&raw).ok()))
        };
        let verdict = last("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND type='check_result' ORDER BY seq DESC LIMIT 1")?;
        let detail = last("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND type='host_event' AND json_extract(payload,'$.event')='output_check_details' ORDER BY seq DESC LIMIT 1")?;
        data["check"] = verdict.map_or(Value::Null, |verdict| {
            let detail = detail.unwrap_or_default();
            let commands: Vec<Value> = detail["result"]["command_result"].as_array().into_iter().flatten()
                .map(|c| json!({"id":c["id"],"result":c["result"],"exit_code":c["exit_code"]})).collect();
            json!({"name":detail["check"],"result":verdict["result"],"commands":commands})
        });
        let accepted = last("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND type='acceptance' ORDER BY seq DESC LIMIT 1")?;
        data["accepted_by"] = match accepted.as_ref().and_then(|a| a["accepted_by"].as_str()) {
            Some("agent") => {
                let mut parent = data["task"]["parent_task_id"].as_str()
                    .map(|p| self.task_record(p)).transpose()?.flatten();
                if let Some(parent) = &mut parent {
                    self.describe(std::slice::from_mut(parent))?;
                }
                parent.map_or(json!("agent"), |p| if p["handle"].is_string() { p["handle"].clone() } else { p["blueprint"].clone() })
            }
            other => json!(other),
        };
        let mut children = serde_json::Map::new();
        let mut q = self.store.connection.prepare("SELECT state,COUNT(*) FROM tasks WHERE domain=?1 AND parent_task_id=?2 GROUP BY state ORDER BY state").map_err(db)?;
        for row in q.query_map(params![domain, id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?))).map_err(db)? {
            let (state, count) = row.map_err(db)?;
            children.insert(state, json!(count));
        }
        data["children"] = json!(children);
        let mut q = self.store.connection.prepare("SELECT t.task_id,t.state,(SELECT json_extract(m.payload,'$.summary') FROM trail m WHERE m.domain=t.domain AND m.task=t.task_id AND m.type='message' AND json_extract(m.payload,'$.type')='submit' ORDER BY m.seq DESC LIMIT 1) FROM tasks t WHERE t.domain=?1 AND t.task_id<>?2 AND EXISTS(SELECT 1 FROM task_contracts c,json_each(c.body,'$.inputs') i WHERE c.domain=t.domain AND c.task_id=t.task_id AND i.value IN (SELECT k.value FROM attempts a,json_each(a.artifact_keys) k WHERE a.domain=?1 AND a.task_id=?2)) ORDER BY t.created,t.task_id LIMIT 50").map_err(db)?;
        let reviews = q.query_map(params![domain, id], |r| {
            let said: Option<String> = r.get(2)?;
            let result = said.map(|text| serde_json::from_str::<Value>(&text).unwrap_or(json!(text)));
            Ok(json!({"task_id":r.get::<_, String>(0)?,"state":r.get::<_, String>(1)?,"result":result}))
        }).map_err(db)?.collect::<Result<Vec<_>, _>>().map_err(db)?;
        data["reviews"] = json!(reviews);
        Ok(())
    }
    /// What an operator looks for first: what kind of work, whose, at what cost.
    fn describe(&self, tasks: &mut [Value]) -> Result<(), RpcError> {
        let document = crate::development_ops::document(self.root).unwrap_or_default();
        for task in tasks {
            let id = task["task_id"].as_str().unwrap_or_default().to_owned();
            let key = rusqlite::params![self.domain.as_str(), id];
            let kind: Option<String> = self.store.connection.query_row("SELECT json_extract(body,'$.task_type') FROM task_contracts WHERE domain=?1 AND task_id=?2 ORDER BY version DESC LIMIT 1",key,|r|r.get(0)).unwrap_or(None);
            let cost: i64 = self.store.connection.query_row("SELECT COALESCE(SUM(cost_micro_usd),0) FROM usage WHERE domain=?1 AND task_id=?2",key,|r|r.get(0)).map_err(db)?;
            let handle = document["resources"].as_array().into_iter().flatten()
                .find(|r| r["kind"] == "Blueprint" && r["name"] == task["blueprint"])
                .map_or(Value::Null, |r| r["spec"]["handle"].clone());
            task["task_type"] = json!(kind);
            task["handle"] = handle;
            task["cost_usd"] = json!(format!("{}.{:06}", cost / 1_000_000, cost % 1_000_000));
        }
        Ok(())
    }
    fn task_record(&self, id: &str) -> Result<Option<Value>, RpcError> {
        use rusqlite::OptionalExtension;
        self.store.connection.query_row("SELECT task_id,domain,parent_task_id,blueprint,contract_version,state,reason,epoch,lease_owner,lease_expires,attempt_count,created,updated,origin FROM tasks WHERE domain=?1 AND task_id=?2",rusqlite::params![self.domain.as_str(),id],|r|Ok(json!({"task_id":r.get::<_,String>(0)?,"domain":r.get::<_,String>(1)?,"parent_task_id":r.get::<_,Option<String>>(2)?,"blueprint":r.get::<_,String>(3)?,"contract_version":r.get::<_,u64>(4)?,"state":r.get::<_,String>(5)?,"reason":r.get::<_,Option<String>>(6)?,"epoch":r.get::<_,u64>(7)?,"lease_owner":r.get::<_,Option<String>>(8)?,"lease_expires":r.get::<_,Option<i64>>(9)?.map(events::rfc3339),"attempt_count":r.get::<_,u64>(10)?,"created":events::rfc3339(r.get(11)?),"updated":events::rfc3339(r.get(12)?),"origin":r.get::<_,String>(13)?}))).optional().map_err(db)
    }
}
fn db(_: rusqlite::Error) -> RpcError {
    protocol(-32603, "store_failed")
}
