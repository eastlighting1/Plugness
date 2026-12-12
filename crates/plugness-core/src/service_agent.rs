//! Trusted session projection for the shared service dispatcher.
use super::*;
use rusqlite::OptionalExtension;
impl Service<'_> {
    pub(super) fn dispatch_agent(
        &mut self,
        id: &crate::agent_auth::Identity,
        method: &str,
        p: &Value,
    ) -> Result<Value, RpcError> {
        crate::multiagent::notes::allowed(self.store, self.domain, &id.session)
            .map_err(|_| protocol(-32013, "note_chain_broken"))?;
        let session: plugness_types::Name = id
            .session
            .parse()
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        let record = crate::session_record::read(self.root, self.domain, &session)
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        if method == "context.directive" {
            strict(p, &[], &[])?;
            return crate::context_directive::read(self.root, self.domain, &session, self.store, self.clock)
                .map_err(|reason| protocol(-32013, reason));
        }
        let task = text(&record, "task_id")?;
        let digest = text(&record, "snapshot_id")?
            .parse()
            .map_err(|_| protocol(-32603, "snapshot_invalid"))?;
        let ir = crate::session_snapshot::load_record(self.root, &record, &digest)
            .map_err(|_| protocol(-32603, "snapshot_unavailable"))?;
        let parent: Option<String> = self
            .store
            .connection
            .query_row(
                "SELECT parent_task_id FROM tasks WHERE domain=?1 AND task_id=?2",
                rusqlite::params![self.domain.as_str(), task],
                |r| r.get(0),
            )
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        let role = plugness_ir::tool_exposure::Session {
            role: if parent.is_some() {
                plugness_ir::tool_exposure::Role::Sub
            } else {
                plugness_ir::tool_exposure::Role::Main
            },
            task_bound: true,
        };
        if method == "connector.call" {
            strict(p, &["name", "input"], &["name", "input"])?;
            return Ok(
                match crate::connector_service::call(
                    self.root,
                    self.store,
                    self.domain,
                    &record,
                    role.role,
                    text(p, "name")?,
                    &p["input"],
                    self.clock,
                ) {
                    Ok(v) => ok(v),
                    Err(reason) => failure(reason),
                },
            );
        }
        let config = plugness_ir::decision_configuration::Config::compile(&ir, &id.blueprint, role)
            .map_err(|_| protocol(-32603, "snapshot_invalid"))?;
        let controls = plugness_ir::live_control::Controls::default();
        let live = crate::live_preparation::read(
            self.root,
            self.domain,
            &session,
            &crate::live_preparation::Context {
                catalog: config.catalog(),
                project: config.project(),
                blueprint: config.blueprint(),
                policies: config.policies(),
                start_controls: &controls,
            },
        )
        .map_err(|_| protocol(-32603, "live_unavailable"))?;
        let resources = ir["resources"]
            .as_array()
            .ok_or_else(|| protocol(-32603, "snapshot_invalid"))?;
        let schema = plugness_ir::schema::resource_schema("Blueprint").unwrap();
        let mut blueprints = serde_json::Map::new();
        for r in resources.iter().filter(|r| r["kind"] == "Blueprint") {
            let prefix = format!("Blueprint/{}:", text(r, "name")?);
            let values = live
                .values
                .iter()
                .filter_map(|(k, v)| {
                    k.strip_prefix(&prefix)
                        .map(|k| (k.to_owned(), v.value.clone()))
                })
                .collect();
            let effective = schema
                .apply_live_values(&r["spec"], &values)
                .map_err(|_| protocol(-32603, "live_invalid"))?;
            blueprints.insert(text(r, "name")?.into(), effective);
        }
        let blueprints = Value::Object(blueprints);
        let bp = &blueprints[&id.blueprint];
        let exposure = plugness_ir::tool_exposure::BlueprintExposure::from_spec(bp)
            .map_err(|_| protocol(-32603, "blueprint_invalid"))?
            .for_session(role);
        let name = match method {
            "task.delegate" => "plugness_delegate",
            "ledger.list" | "ledger.show" => "plugness_status",
            "task.collect" => "plugness_collect",
            "task.accept" => "plugness_accept",
            "task.request_changes" => "plugness_request_changes",
            "task.cancel" => "plugness_cancel",
            "task.report_done" => "plugness_report_done",
            "reader.query" => "plugness_read",
            "hub.send" => "plugness_hub_send",
            "note.append" => "plugness_note_append",
            "knowledge.search" => "plugness_knowledge_search",
            _ => return Err(protocol(-32601, "method_not_found")),
        };
        if !exposure.plugness_tools.iter().any(|t| t == name) {
            return Ok(failure(
                if parent.is_some() && method.starts_with("task.") {
                    "depth_limit"
                } else {
                    "not_authorized"
                },
            ));
        }
        let mut params = p.clone();
        if method == "reader.query" {
            params = plugness_ir::reader::normalize_request(&params)
                .map_err(|_| protocol(-32602, "invalid_params"))?;
        }
        if matches!(
            method,
            "task.delegate"
                | "task.collect"
                | "task.accept"
                | "task.request_changes"
                | "task.cancel"
        ) && params.get("epoch").is_none()
        {
            return Err(protocol(-32602, "invalid_params"));
        }
        if params.get("epoch").is_some()
            && !matches!(
                method,
                "task.delegate"
                    | "task.collect"
                    | "task.accept"
                    | "task.request_changes"
                    | "task.cancel"
            )
        {
            return Err(protocol(-32602, "invalid_params"));
        }
        if let Some(epoch) = params.as_object_mut().unwrap().remove("epoch") {
            if epoch.as_u64() != Some(id.epoch) {
                return Ok(failure("stale_coordinator"));
            }
        }
        let schemas: Vec<Value> =
            serde_json::from_str(include_str!("../../../spec/api/mcp-tools.json")).unwrap();
        let spec = schemas.iter().find(|v| v["name"] == name).unwrap();
        // IPC exposes the C operation's optional pin; MCP itself has no such argument.
        // Reject a changed pin before Policy audit or any search/state mutation.
        let mut schema_params = params.clone();
        if method == "knowledge.search" {
            if let Some(version) = schema_params
                .as_object_mut()
                .unwrap()
                .remove("index_version")
            {
                let requested = version
                    .as_str()
                    .and_then(|s| s.parse::<i64>().ok())
                    .filter(|v| *v > 0)
                    .ok_or_else(|| protocol(-32602, "invalid_params"))?;
                if record["fingerprint"]["knowledge_index_version"].as_i64() != Some(requested) {
                    return Ok(
                        json!({"schema":1,"status":"error","data":{"reason":"immutable_start_value","code":"PLG-9023"},"diagnostics":[]}),
                    );
                }
            }
        }
        if !crate::output_check::schema::bounded(&params)
            || crate::output_check::schema::validate(&spec["inputSchema"], &schema_params)
                .map_or(true, |e| !e.is_empty())
        {
            return Err(protocol(-32602, "invalid_params"));
        }
        if let Err(reason) = crate::service_agent_gate::check(
            self.root,
            self.store,
            self.domain,
            &record,
            role.role,
            name,
            &params,
            self.clock,
        ) {
            return Ok(failure(reason));
        }
        if method == "knowledge.search" {
            return self.knowledge_session(&record, &params);
        }
        if method == "note.append" {
            let shared = bp["shared"]["path"]
                .as_str()
                .ok_or_else(|| protocol(-32603, "shared_unavailable"))?
                .parse()
                .map_err(|_| protocol(-32603, "shared_invalid"))?;
            return self
                .store
                .note_append_file(
                    self.root,
                    &shared,
                    self.domain,
                    text(&params, "name")?,
                    &id.session,
                    text(&params, "text")?,
                    self.clock,
                )
                .map(ok)
                .map_err(|_| protocol(-32603, "note_append_failed"));
        }
        if method == "reader.query" {
            if params
                .get("role")
                .is_some_and(|r| r != id.blueprint.as_str())
            {
                return Ok(failure("access_denied"));
            }
            if params["operation"] == "run_config" || params.get("attempt_id").is_some() {
                let attempt = text(&params, "attempt_id")?;
                let own:u64=self.store.connection.query_row("WITH RECURSIVE tree(id) AS (SELECT task_id FROM tasks WHERE domain=?1 AND task_id=?2 UNION ALL SELECT task_id FROM tasks JOIN tree ON parent_task_id=tree.id WHERE domain=?1) SELECT COUNT(*) FROM attempts WHERE domain=?1 AND attempt_id=?3 AND task_id IN (SELECT id FROM tree)",rusqlite::params![self.domain.as_str(),task,attempt],|r|r.get(0)).map_err(|_|protocol(-32603,"store_failed"))?;
                if own != 1 {
                    return Ok(failure("access_denied"));
                }
                let target: String = self
                    .store
                    .connection
                    .query_row(
                        "SELECT session_id FROM attempts WHERE domain=?1 AND attempt_id=?2",
                        rusqlite::params![self.domain.as_str(), attempt],
                        |r| r.get(0),
                    )
                    .map_err(|_| protocol(-32603, "store_failed"))?;
                let target_record = crate::session_record::read(
                    self.root,
                    self.domain,
                    &target
                        .parse()
                        .map_err(|_| protocol(-32603, "session_invalid"))?,
                )
                .map_err(|_| protocol(-32603, "session_unavailable"))?;
                let (target_ir, target_blueprints, target_revision) =
                    super::reader::run_projection(self.root, self.domain, &target_record)?;
                let target_ir = visible_reader_ir(
                    &target_ir,
                    target_record["blueprint"]
                        .as_str()
                        .ok_or_else(|| protocol(-32603, "session_invalid"))?,
                );
                let mut response = super::reader::reader(
                    &target_ir,
                    &target_record,
                    &params,
                    &target_blueprints,
                    target_revision,
                );
                if params["operation"] == "run_config" && response["status"] != "error" {
                    super::reader::run_application(
                        self.store,
                        self.domain,
                        &target_record,
                        &mut response,
                    )?;
                }
                super::reader::archived_diagnostics(
                    self.root,
                    &target_record,
                    &params,
                    &mut response,
                )?;
                return super::reader::masked_response(response, self.secrets);
            }
            let visible_ir = visible_reader_ir(&ir, &id.blueprint);
            let visible_blueprints = json!({id.blueprint.clone():bp});
            let mut response = super::reader::reader(
                &visible_ir,
                &record,
                &params,
                &visible_blueprints,
                live.revision,
            );
            super::reader::archived_diagnostics(self.root, &record, &params, &mut response)?;
            return super::reader::masked_response(response, self.secrets);
        }
        if method == "knowledge.search" {
            return Ok(failure("index_unavailable"));
        }
        if method == "ledger.list" {
            let limit = params["limit"].as_u64().unwrap_or(20);
            let mut q=self.store.connection.prepare("WITH RECURSIVE tree(id) AS (SELECT task_id FROM tasks WHERE domain=?1 AND task_id=?2 UNION ALL SELECT task_id FROM tasks JOIN tree ON parent_task_id=tree.id WHERE domain=?1) SELECT task_id FROM tasks WHERE domain=?1 AND task_id IN (SELECT id FROM tree) AND (?3 IS NULL OR state=?3) ORDER BY task_id LIMIT ?4").map_err(|_|protocol(-32603,"store_failed"))?;
            let ids = q
                .query_map(
                    rusqlite::params![self.domain.as_str(), task, params["state"].as_str(), limit],
                    |r| r.get::<_, String>(0),
                )
                .map_err(|_| protocol(-32603, "store_failed"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| protocol(-32603, "store_failed"))?;
            drop(q);
            let tasks = ids
                .iter()
                .map(|id| self.store.multiagent_status(self.domain, id))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| protocol(-32603, "store_failed"))?;
            return Ok(ok(json!({"tasks":tasks})));
        }
        if method == "task.report_done" && params.get("task_id").is_none() {
            params["task_id"] = json!(task);
        }
        let totals = self
            .store
            .usage_totals(self.domain, task, &id.session, self.clock)
            .map_err(|_| protocol(-32603, "budget_unavailable"))?;
        let caps = if let Some(b) = config.budget() {
            b.effective_limits_authorized(
                &live.values,
                config.project_budget_limits(),
                &live.approved_keys,
            )
            .map_err(|_| protocol(-32603, "budget_invalid"))?
            .limits
        } else {
            config.project_budget_limits()
        };
        let remaining = [
            (caps.session, totals.session.micro_usd),
            (caps.task, totals.task.micro_usd),
            (caps.domain, totals.domain.micro_usd),
            (caps.day, totals.day.micro_usd),
        ]
        .iter()
        .filter_map(|(cap, used)| cap.map(|c| c.saturating_sub(*used)))
        .min()
        .unwrap_or(plugness_ir::canonical::MAX_SAFE_INTEGER as u64);
        let contract:Option<String>=self.store.connection.query_row("SELECT body FROM task_contracts WHERE domain=?1 AND task_id=?2 ORDER BY version DESC LIMIT 1",rusqlite::params![self.domain.as_str(),task],|r|r.get(0)).optional().map_err(|_|protocol(-32603,"store_failed"))?;
        let contract = contract
            .map(|s| serde_json::from_str::<Value>(&s))
            .transpose()
            .map_err(|_| protocol(-32603, "contract_invalid"))?
            .unwrap_or(json!({}));
        let scope = contract
            .get("scope")
            .cloned()
            .unwrap_or_else(|| json!({"tools":bp["tools"],"fs":bp["fence"]["fs"]}));
        let manifest = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_owned))
            .and_then(|bundle| {
                record["host"]
                    .as_str()
                    .and_then(|h| crate::manifest_load::load(&bundle, h).ok())
            });
        let classes = Value::Object(
            manifest
                .as_ref()
                .map(|m| {
                    m.manifest
                        .tool_metadata
                        .iter()
                        .map(|(n, t)| {
                            (
                                n.clone(),
                                json!(match t.effect {
                                    plugness_ir::decision::Effect::Read => "read",
                                    plugness_ir::decision::Effect::Write => "write",
                                    plugness_ir::decision::Effect::Exec => "execute",
                                    _ => "unknown",
                                }),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
        );
        let knowledge = record["fingerprint"]["knowledge_index_version"]
            .as_i64()
            .map(|n| n.to_string());
        let knowledge = knowledge.as_deref().or_else(|| {
            resources
                .iter()
                .all(|r| r["kind"] != "Blueprint" || r["spec"]["knowledge"].is_null())
                .then_some("none")
        });
        let ttl_overrides = Value::Object(
            resources
                .iter()
                .filter(|r| r["kind"] == "Cache")
                .filter_map(|r| {
                    let name = r["name"].as_str()?;
                    let key = format!("Cache/{name}:spec.ttl");
                    live.values
                        .get(&key)
                        .map(|v| (name.to_owned(), v.value.clone()))
                })
                .collect(),
        );
        let cache = crate::multiagent::cache::Context {
            ttl_overrides: Some(&ttl_overrides),
            root: self.root,
            ir: &ir,
            classes: &classes,
            knowledge_version: knowledge,
        };
        let mut service = crate::multiagent::Service {
            cache: manifest.as_ref().map(|_| &cache),
            store: self.store,
            domain: self.domain,
            caller_task: task,
            caller_blueprint: &id.blueprint,
            caller_session: &id.session,
            epoch: id.epoch,
            effective_blueprint: bp,
            target_blueprints: &blueprints,
            remaining_budget: remaining,
            scope: &scope,
            live_revision: live.revision,
            clock: self.clock,
        };
        let target = match method {
            "ledger.show" => "status",
            "note.append" => "shared.note_append",
            m => m.strip_prefix("task.").unwrap_or(m),
        };
        let result = if method == "hub.send" {
            let routes = resources
                .iter()
                .filter(|r| r["kind"] == "Routes")
                .collect::<Vec<_>>();
            if routes.len() > 1 {
                return Ok(failure("ambiguous_routes"));
            }
            service.hub_send(
                routes
                    .first()
                    .map(|r| &r["spec"])
                    .unwrap_or(&json!({"hub":[]})),
                &params,
            )
        } else {
            service.call(target, &params)
        };
        result.map(ok).or_else(|e| match e {
            crate::session_store::Error::InvalidInput => Err(protocol(-32602, "invalid_params")),
            crate::session_store::Error::Rejected(reason) => Ok(failure(reason)),
            crate::session_store::Error::NotFound => Ok(failure("not_found")),
            _ => Err(protocol(-32603, "store_failed")),
        })
    }
}

fn visible_reader_ir(ir: &Value, blueprint: &str) -> Value {
    let mut visible =
        std::collections::BTreeSet::from([("Blueprint".to_owned(), blueprint.to_owned())]);
    let mut pending = vec![("Blueprint".to_owned(), blueprint.to_owned())];
    let Some(resources) = ir["resources"].as_array() else {
        return ir.clone();
    };
    for r in resources.iter().filter(|r| r["kind"] == "Project") {
        if let Some(name) = r["name"].as_str() {
            visible.insert(("Project".into(), name.into()));
        }
    }
    while let Some((kind, name)) = pending.pop() {
        let Some(r) = resources
            .iter()
            .find(|r| r["kind"] == kind && r["name"] == name)
        else {
            continue;
        };
        let spec = &r["spec"];
        let fields: &[(&str, &str)] = match kind.as_str() {
            "Blueprint" => &[
                ("policy", "Policy"),
                ("shield", "Shield"),
                ("check", "Check"),
                ("budget", "Budget"),
                ("egress", "Egress"),
                ("knowledge", "Knowledge"),
                ("cache", "Cache"),
            ],
            "Policy" | "Check" | "Shield" => &[("extensions", "Extension")],
            "Knowledge" => &[("connector", "Connector")],
            _ => &[],
        };
        for (field, target) in fields {
            let values = match &spec[*field] {
                Value::Array(a) => a.clone(),
                v => vec![v.clone()],
            };
            for value in values {
                if let Some(name) = value.as_str() {
                    let next = (target.to_string(), name.to_owned());
                    if visible.insert(next.clone()) {
                        pending.push(next);
                    }
                }
            }
        }
    }
    let mut out = ir.clone();
    out["resources"] = json!(
        resources
            .iter()
            .filter(|r| r["kind"]
                .as_str()
                .zip(r["name"].as_str())
                .is_some_and(|(k, n)| visible.contains(&(k.to_owned(), n.to_owned()))))
            .cloned()
            .collect::<Vec<_>>()
    );
    out
}
