//! Shared read-only configuration projections. Never activates a snapshot.
use super::*;
pub(super) use plugness_ir::reader::query as reader;
use plugness_ir::reader::read_error;
impl Service<'_> {
    pub(super) fn reader_operator(&mut self, p: &Value) -> Result<Value, RpcError> {
        let normalized = plugness_ir::reader::normalize_request(p)
            .map_err(|_| protocol(-32602, "invalid_params"))?;
        let p = &normalized;
        strict(
            p,
            &[
                "operation",
                "role",
                "phase",
                "task_conditions",
                "include",
                "rule_id",
                "key_path",
                "attempt_id",
                "kind",
                "filter",
                "cursor",
                "snapshot",
                "limit",
            ],
            &["operation"],
        )?;
        if p["operation"] == "run_config" || p.get("attempt_id").is_some() {
            let runs = if p.get("attempt_id").is_some() {
                Vec::new()
            } else {
                self.runs_of(p["snapshot"].as_str().filter(|s| *s != "latest"), p["role"].as_str())?
            };
            let attempt = match (p["attempt_id"].as_str(), runs.first()) {
                (Some(attempt), _) => attempt,
                (None, Some(run)) => text(run, "attempt_id")?,
                (None, None) => {
                    return Ok(ok(read_error(p["snapshot"].as_str().unwrap_or(""), "absent")));
                }
            };
            let session: Result<String, _> = self.store.connection.query_row(
                "SELECT session_id FROM attempts WHERE domain=?1 AND attempt_id=?2",
                rusqlite::params![self.domain.as_str(), attempt],
                |r| r.get(0),
            );
            let Ok(session) = session else {
                return Ok(ok(read_error("", "absent")));
            };
            let session = session
                .parse()
                .map_err(|_| protocol(-32603, "session_invalid"))?;
            let record = crate::session_record::read(self.root, self.domain, &session)
                .map_err(|_| protocol(-32603, "session_unavailable"))?;
            let (ir, blueprints, revision) = run_projection(self.root, self.domain, &record)?;
            let mut response = reader(&ir, &record, p, &blueprints, revision);
            if p["operation"] == "run_config" && response["status"] != "error" {
                run_application(self.store, self.domain, &record, &mut response)?;
                if !runs.is_empty() {
                    // Several runs can share a snapshot. The newest one is shown.
                    response["result"]["runs"] = json!(runs);
                }
            }
            archived_diagnostics(self.root,&record,p,&mut response)?;
            return masked_response(response, self.secrets);
        }
        configuration_query(self.root, p, self.secrets)
    }
    /// The runs of one snapshot (or of any), the newest first.
    fn runs_of(&self, snapshot: Option<&str>, role: Option<&str>) -> Result<Vec<Value>, RpcError> {
        const KEPT: usize = 50;
        let failed = |_| protocol(-32603, "reader_failure");
        let snapshot = snapshot.map(|s| s.strip_prefix("sha256:").unwrap_or(s));
        let mut query = self.store.connection.prepare("SELECT a.attempt_id,a.session_id,a.task_id,t.blueprint,a.host,a.started FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND (?2 IS NULL OR t.blueprint=?2) ORDER BY a.started DESC,a.rowid DESC").map_err(failed)?;
        let rows = query
            .query_map(rusqlite::params![self.domain.as_str(), role], |r| {
                Ok(json!({"attempt_id":r.get::<_, String>(0)?,"session_id":r.get::<_, String>(1)?,"task_id":r.get::<_, String>(2)?,"blueprint":r.get::<_, String>(3)?,"host":r.get::<_, String>(4)?,"started":r.get::<_, i64>(5)?}))
            })
            .map_err(failed)?;
        let mut runs = Vec::new();
        for row in rows {
            let run = row.map_err(failed)?;
            let Some(record) = run["session_id"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .and_then(|session| crate::session_record::read(self.root, self.domain, &session).ok())
            else {
                continue;
            };
            let id = record["snapshot_id"].as_str().unwrap_or_default();
            if snapshot.is_none_or(|s| id.strip_prefix("sha256:").unwrap_or(id) == s) {
                runs.push(run);
                if runs.len() == KEPT {
                    break;
                }
            }
        }
        Ok(runs)
    }
}
/// Operator configuration projection with no Ledger dependency. Session/run
/// projections remain on the authenticated Store-backed path above.
pub(super) fn configuration_query(
    root: &Path,
    p: &Value,
    secrets: &[Secret],
) -> Result<Value, RpcError> {
    strict(
        p,
        &[
            "operation",
            "role",
            "phase",
            "task_conditions",
            "include",
            "rule_id",
            "key_path",
            "kind",
            "filter",
            "cursor",
            "snapshot",
            "limit",
        ],
        &["operation"],
    )?;
    if p["operation"] == "run_config" {
        return Err(protocol(-32602, "attempt_required"));
    }
    let mut diagnostics = Vec::new();
    let ir = if let Some(pin) = p["snapshot"].as_str().filter(|s| *s != "latest") {
        let digest = pin
            .strip_prefix("sha256:")
            .unwrap_or(pin)
            .parse()
            .map_err(|_| protocol(-32602, "invalid_params"))?;
        match crate::snapshot_store::load_artifacts(root, &digest) {
            Ok(ir) => {
                match crate::snapshot_store::load_build_diagnostics(root, &digest) {
                    Ok(saved) => diagnostics = saved,
                    Err(_) => return Ok(ok(read_error(pin, "reader_failure"))),
                }
                ir
            }
            Err(crate::snapshot_store::LoadError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                return Ok(ok(read_error(pin, "absent")));
            }
            Err(_) => return Ok(ok(read_error(pin, "reader_failure"))),
        }
    } else {
        let checked = match latest_checked(root) {
            Ok(checked) => checked,
            Err(error) => {
                let mut response = read_error(
                    "",
                    if error.message == "configuration_unstable" {
                        "reader_failure"
                    } else {
                        "config_error"
                    },
                );
                response["diagnostics"]=error.data.and_then(|v|v.get("diagnostics").cloned()).unwrap_or_else(||json!([{ "code":"PLG-3002","severity":"error","message":error.message }]));
                return masked_response(response, secrets);
            }
        };
        diagnostics.extend(
            checked
                .report()
                .configuration
                .frontend_diagnostics
                .iter()
                .cloned(),
        );
        diagnostics.extend(
            checked
                .report()
                .configuration
                .diagnostics
                .iter()
                .map(|d| d.to_json()),
        );
        checked.document().clone()
    };
    let snapshot =
        plugness_ir::snapshot::candidate(&ir).map_err(|_| protocol(-32603, "snapshot_invalid"))?;
    let record = json!({"snapshot_id":snapshot.id,"blueprint":p["role"]});
    let blueprints = ir["resources"]
        .as_array()
        .ok_or_else(|| protocol(-32603, "snapshot_invalid"))?
        .iter()
        .filter(|r| r["kind"] == "Blueprint")
        .map(|r| (r["name"].as_str().unwrap().to_owned(), r["spec"].clone()))
        .collect::<serde_json::Map<_, _>>();
    let mut response = reader(&ir, &record, p, &Value::Object(blueprints), 0);
    response["diagnostics"] = json!(diagnostics);
    if p["operation"] == "diagnostics" && response["status"] != "error" {
        response["result"]["diagnostics"] = response["diagnostics"].clone();
    }
    masked_response(response, secrets)
}

pub(super) fn masked_response(response: Value, secrets: &[Secret]) -> Result<Value, RpcError> {
    plugness_ir::trail_mask::mask(&response, secrets)
        .map(ok)
        .map_err(|_| protocol(-32603, "reader_masking_failed"))
}
pub(super) fn archived_diagnostics(
    root: &Path,
    record: &Value,
    p: &Value,
    response: &mut Value,
) -> Result<(), RpcError> {
    let id = text(record, "snapshot_id")?;
    let digest = id
        .strip_prefix("sha256:")
        .unwrap_or(id)
        .parse()
        .map_err(|_| protocol(-32603, "snapshot_invalid"))?;
    if record["fingerprint"]["golden_id"].as_str().is_some(){
        crate::session_snapshot::load_record(root,record,&digest).map_err(|_|protocol(-32603,"golden_pin_invalid"))?;
        // Golden v1 stores accepted IR and lock content, not historical build
        // diagnostic reports. Expose that provenance instead of reading an
        // unrelated mutable sidecar with the same semantic resource hash.
        response["diagnostics"]=json!([]);
        response["diagnostics_provenance"]=json!({"kind":"golden","historical_build_report":"not_embedded"});
        if p["operation"]=="diagnostics" && response["status"]!="error"{response["result"]["diagnostics"]=json!([]);}
        return Ok(())
    }
    response["diagnostics"] = json!(
        crate::snapshot_store::load_build_diagnostics(root, &digest)
            .map_err(|_| protocol(-32603, "snapshot_diagnostics_invalid"))?
    );
    if p["operation"] == "diagnostics" && response["status"] != "error" {
        response["result"]["diagnostics"] = response["diagnostics"].clone();
    }
    Ok(())
}
/// Latest means checked current source, never the last applied snapshot.
pub(super) fn latest_document(root: &Path) -> Result<Value, RpcError> {
    Ok(latest_checked(root)?.document().clone())
}
fn latest_checked(root: &Path) -> Result<std::sync::Arc<crate::config_publish::Checked>, RpcError> {
    let exe = std::env::current_exe().map_err(|_| protocol(-32603, "installation_missing"))?;
    let bundle = exe
        .parent()
        .ok_or_else(|| protocol(-32603, "installation_missing"))?;
    let directories = vec![bundle.to_path_buf()];
    let context = crate::config_golden::Context {
        root,
        bundle,
        directories: &directories,
    };
    let root = root
        .canonicalize()
        .map_err(|_| protocol(-32603, "project_unavailable"))?;
    if let Some(cached) = crate::reader_sources::get(&root, bundle) {
        return Ok(cached);
    }
    for _ in 0..3 {
        let inventory = crate::reader_sources::inventory(&root, bundle);
        let checked =
            crate::config_golden::checked(&context, &root, None).map_err(|failure| RpcError {
                code: -32603,
                message: failure.reason.into(),
                data: Some(json!({"diagnostics":failure.diagnostics})),
            })?;
        if checked
            .recheck(|_, bytes| std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0))
            .is_ok()
        {
            let checked = std::sync::Arc::from(checked);
            crate::reader_sources::put(&root, bundle, inventory, std::sync::Arc::clone(&checked));
            return Ok(checked);
        }
    }
    Err(protocol(-32603, "configuration_unstable"))
}
pub(super) fn run_projection(
    root: &Path,
    domain: &DomainId,
    record: &Value,
) -> Result<(Value, Value, u64), RpcError> {
    let digest = text(record, "snapshot_id")?
        .parse()
        .map_err(|_| protocol(-32603, "snapshot_invalid"))?;
    let mut ir = crate::session_snapshot::load_record(root,record,&digest)
        .map_err(|_| protocol(-32603, "snapshot_unavailable"))?;
    let session = text(record, "session_id")?
        .parse()
        .map_err(|_| protocol(-32603, "session_invalid"))?;
    let config = plugness_ir::decision_configuration::Config::compile(
        &ir,
        text(record, "blueprint")?,
        plugness_ir::tool_exposure::Session {
            role: plugness_ir::tool_exposure::Role::Main,
            task_bound: true,
        },
    )
    .map_err(|_| protocol(-32603, "snapshot_invalid"))?;
    let controls = plugness_ir::live_control::Controls::default();
    let live = crate::live_preparation::read(
        root,
        domain,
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
    let mut blueprints = serde_json::Map::new();
    let schema = plugness_ir::schema::resource_schema("Blueprint").unwrap();
    for resource in ir["resources"]
        .as_array()
        .ok_or_else(|| protocol(-32603, "snapshot_invalid"))?
        .iter()
        .filter(|r| r["kind"] == "Blueprint")
    {
        let name = text(resource, "name")?;
        let prefix = format!("Blueprint/{name}:");
        let values = live
            .values
            .iter()
            .filter_map(|(key, value)| {
                key.strip_prefix(&prefix)
                    .map(|key| (key.to_owned(), value.value.clone()))
            })
            .collect();
        blueprints.insert(
            name.into(),
            schema
                .apply_live_values(&resource["spec"], &values)
                .map_err(|_| protocol(-32603, "live_invalid"))?,
        );
    }
    for resource in ir["resources"]
        .as_array_mut()
        .ok_or_else(|| protocol(-32603, "snapshot_invalid"))?
    {
        let kind = text(resource, "kind")?.to_owned();
        let name = text(resource, "name")?;
        let prefix = format!("{kind}/{name}:");
        let values = live
            .values
            .iter()
            .filter_map(|(key, value)| {
                key.strip_prefix(&prefix)
                    .map(|key| (key.to_owned(), value.value.clone()))
            })
            .collect();
        let schema = plugness_ir::schema::resource_schema(&kind)
            .ok_or_else(|| protocol(-32603, "snapshot_invalid"))?;
        resource["spec"] = schema
            .apply_live_values(&resource["spec"], &values)
            .map_err(|_| protocol(-32603, "live_invalid"))?;
    }
    Ok((ir, Value::Object(blueprints), live.revision))
}
pub(super) fn run_application(
    store: &Store,
    domain: &DomainId,
    record: &Value,
    response: &mut Value,
) -> Result<(), RpcError> {
    let mut statement=store.connection.prepare("SELECT seq,live_revision,payload FROM trail WHERE domain=?1 AND session=?2 AND attempt=?3 AND type='config_applied' ORDER BY seq").map_err(|_|protocol(-32603,"reader_failure"))?;
    let rows = statement
        .query_map(
            rusqlite::params![
                domain.as_str(),
                text(record, "session_id")?,
                text(record, "attempt_id")?
            ],
            |row| {
                Ok((
                    row.get::<_, u64>(0)?,
                    row.get::<_, u64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .map_err(|_| protocol(-32603, "reader_failure"))?;
    let mut applied = None;
    let mut controls = serde_json::Map::new();
    for row in rows {
        let (seq, revision, payload) = row.map_err(|_| protocol(-32603, "reader_failure"))?;
        let payload: Value =
            serde_json::from_str(&payload).map_err(|_| protocol(-32603, "reader_failure"))?;
        if payload["snapshot_id"] != record["snapshot_id"] {
            continue;
        }
        applied = Some(revision);
        for item in payload["items"].as_array().into_iter().flatten() {
            if let Some(key) = item["key"].as_str() {
                controls.insert(key.into(),json!({"runtime_application":"enforced","value":item["to"],"live_revision":revision,"trail_seq":seq}));
            }
        }
    }
    response["result"]["captured_live_revision"] = response["result"]["live_revision"].clone();
    response["result"]["live_revision"] = json!(applied);
    response["result"]["fingerprint_hash"] = record["fingerprint_sha256"].clone();
    response["result"]["application"] = Value::Object(controls);
    Ok(())
}

impl Service<'_> {
    pub(super) fn ir_query(&mut self, p: &Value) -> Result<Value, RpcError> {
        strict(
            p,
            &[
                "snapshot",
                "select",
                "reachable",
                "sparql",
                "graph",
                "limit",
            ],
            &[],
        )?;
        if p.get("sparql").is_some() {
            if p.get("select").is_some() || p.get("reachable").is_some() {
                return Err(protocol(-32602, "invalid_params"));
            }
            let sparql = text(p, "sparql")?;
            if sparql.len() > 65536 {
                return Err(protocol(-32602, "invalid_params"));
            }
            let graph = p
                .get("graph")
                .map(|v| {
                    v.as_str()
                        .filter(|s| matches!(*s, "source" | "inferred"))
                        .ok_or_else(|| protocol(-32602, "invalid_params"))
                })
                .transpose()?
                .unwrap_or("inferred");
            let limit = p
                .get("limit")
                .map(|v| {
                    v.as_u64()
                        .filter(|n| (1..=10000).contains(n))
                        .ok_or_else(|| protocol(-32602, "invalid_limit"))
                })
                .transpose()?
                .unwrap_or(1000);
            // FEP query reads the project graph. Never silently answer a pinned
            // historical snapshot with the current source graph.
            if p.get("snapshot")
                .is_some_and(|s| s.as_str() != Some("latest"))
            {
                return Ok(failure("historical_source_graph_unavailable"));
            }
            return Ok(crate::service_config_extra::query(
                self.root,
                &json!({"sparql":sparql,"graph":graph,"limit":limit}),
            )
            .map(ok)
            .unwrap_or_else(failure));
        }
        if p.get("graph").is_some() || p.get("limit").is_some() {
            return Err(protocol(-32602, "invalid_params"));
        }
        let ir = if let Some(pin) = p["snapshot"].as_str().filter(|s| *s != "latest") {
            let digest = pin
                .strip_prefix("sha256:")
                .unwrap_or(pin)
                .parse()
                .map_err(|_| protocol(-32602, "invalid_params"))?;
            crate::snapshot_store::load_artifacts(self.root, &digest)
                .map_err(|_| protocol(-32603, "snapshot_unavailable"))?
        } else {
            latest_document(self.root).map_err(|_| protocol(-32603, "snapshot_unavailable"))?
        };
        let resources = ir["resources"]
            .as_array()
            .ok_or_else(|| protocol(-32603, "snapshot_invalid"))?;
        let identity = |r: &Value| {
            (
                r["kind"].as_str().unwrap().to_owned(),
                r["name"].as_str().unwrap().to_owned(),
            )
        };
        let mut selected = std::collections::BTreeSet::new();
        if let Some(select) = p.get("select") {
            strict(select, &["kind", "name", "where"], &[])?;
            if select.get("where").is_some_and(|v| !v.is_array()) {
                return Err(protocol(-32602, "invalid_params"));
            }
            for r in resources {
                if select.get("kind").is_some_and(|k| r["kind"] != *k)
                    || select.get("name").is_some_and(|n| r["name"] != *n)
                {
                    continue;
                }
                let schema = plugness_ir::schema::resource_schema(r["kind"].as_str().unwrap())
                    .ok_or_else(|| protocol(-32603, "snapshot_invalid"))?;
                let mut matches = true;
                for condition in select["where"].as_array().into_iter().flatten() {
                    strict(
                        condition,
                        &["path", "op", "value"],
                        &["path", "op", "value"],
                    )?;
                    let path = text(condition, "path")?;
                    let value = if path == "kind" {
                        Some(&r["kind"])
                    } else if path == "name" {
                        Some(&r["name"])
                    } else {
                        schema.value_at_path(&r["spec"], path)
                    };
                    let wanted = &condition["value"];
                    matches &= match text(condition, "op")? {
                        "equals" => value == Some(wanted),
                        "in" => wanted
                            .as_array()
                            .ok_or_else(|| protocol(-32602, "invalid_params"))?
                            .iter()
                            .any(|v| value == Some(v)),
                        "matches" => {
                            let pattern = wanted
                                .as_str()
                                .filter(|s| s.len() <= 4096)
                                .ok_or_else(|| protocol(-32602, "invalid_params"))?;
                            let re = regex::RegexBuilder::new(pattern)
                                .size_limit(1024 * 1024)
                                .build()
                                .map_err(|_| protocol(-32602, "invalid_params"))?;
                            value
                                .and_then(Value::as_str)
                                .is_some_and(|s| re.is_match(s))
                        }
                        _ => return Err(protocol(-32602, "invalid_params")),
                    };
                }
                if matches {
                    selected.insert(identity(r));
                }
            }
        } else if p.get("reachable").is_none() {
            selected.extend(resources.iter().map(identity));
        }
        let mut edges = std::collections::BTreeSet::new();
        for r in resources {
            let from = identity(r);
            let mut add = |via: &str, kind: &str, name: &Value| {
                if let Some(name) = name.as_str() {
                    if resources
                        .iter()
                        .any(|r| r["kind"] == kind && r["name"] == name)
                    {
                        edges.insert((
                            from.clone(),
                            (kind.to_owned(), name.to_owned()),
                            via.to_owned(),
                        ));
                    }
                }
            };
            let spec = &r["spec"];
            if r["kind"] == "Blueprint" {
                for (field, kind) in [
                    ("check", "Check"),
                    ("budget", "Budget"),
                    ("egress", "Egress"),
                    ("knowledge", "Knowledge"),
                    ("cache", "Cache"),
                ] {
                    add(field, kind, &spec[field]);
                }
                for (field, kind) in [("policy", "Policy"), ("shield", "Shield")] {
                    for name in spec[field].as_array().into_iter().flatten() {
                        add(field, kind, name);
                    }
                }
                for v in spec["delegate"].as_array().into_iter().flatten() {
                    add("delegate", "Blueprint", &v["to"]);
                }
                for v in spec["links"]["allow"].as_array().into_iter().flatten() {
                    add("links", "Blueprint", &v["to"]);
                }
            }
            if r["kind"] == "Policy" || r["kind"] == "Check" {
                for name in spec["extensions"].as_array().into_iter().flatten() {
                    add("extensions", "Extension", name);
                }
            }
        }
        if let Some(reach) = p.get("reachable") {
            strict(reach, &["from", "via"], &["from", "via"])?;
            strict(&reach["from"], &["kind", "name"], &["kind", "name"])?;
            let from = (
                text(&reach["from"], "kind")?.to_owned(),
                text(&reach["from"], "name")?.to_owned(),
            );
            if !resources.iter().any(|r| identity(r) == from) {
                return Ok(failure("not_found"));
            }
            let via = reach["via"]
                .as_array()
                .filter(|a| a.iter().all(Value::is_string))
                .ok_or_else(|| protocol(-32602, "invalid_params"))?;
            let mut frontier = vec![from.clone()];
            selected.insert(from);
            while let Some(from) = frontier.pop() {
                for (a, b, v) in &edges {
                    if *a == from && via.iter().any(|x| x == v) && selected.insert(b.clone()) {
                        frontier.push(b.clone());
                    }
                }
            }
        }
        let nodes = selected
            .iter()
            .map(|(k, n)| json!({"kind":k,"name":n}))
            .collect::<Vec<_>>();
        let edges=edges.into_iter().filter(|(a,b,_)|selected.contains(a)&&selected.contains(b)).map(|((ak,an),(bk,bn),via)|json!({"from":{"kind":ak,"name":an},"to":{"kind":bk,"name":bn},"via":via})).collect::<Vec<_>>();
        Ok(ok(json!({"nodes":nodes,"edges":edges,"complete":true})))
    }
}

#[cfg(test)]
mod reader_tests {
    use super::*;
    use crate::clock::Clock;
    #[test]
    fn reader_applied_revision_requires_exact_attempt_snapshot_evidence() {
        let root = std::env::temp_dir().join(format!(
            "reader-applied-{}-{}",
            std::process::id(),
            crate::clock::SystemClock.now_ms().unwrap()
        ));
        std::fs::create_dir(&root).unwrap();
        let domain: DomainId = "d".parse().unwrap();
        let mut store = Store::open(&root, &domain, Default::default()).unwrap();
        let record = json!({"session_id":"session","attempt_id":"attempt","snapshot_id":"a".repeat(64),"fingerprint_sha256":"b".repeat(64)});
        let mut response = json!({"result":{"live_revision":9}});
        run_application(&store, &domain, &record, &mut response)
            .unwrap_or_else(|e| panic!("{}", e.message));
        assert!(response["result"]["live_revision"].is_null());
        assert_eq!(response["result"]["captured_live_revision"], 9);
        for (attempt, snapshot, revision) in
            [("attempt", "a", 3), ("other", "a", 8), ("attempt", "c", 9)]
        {
            store.append_event_with_secrets(&domain,plugness_ir::trail_record::Event{kind:"config_applied".into(),time:revision,session:Some("session".into()),task:None,attempt:Some(attempt.into()),actor:"plugness".into(),live_revision:revision as u64,payload:json!({"snapshot_id":snapshot.repeat(64),"items":[{"key":"model","from":"old","to":"new"}]})},&[],crate::trail_store::PayloadStorage::Full).unwrap();
        }
        let mut response = json!({"result":{"live_revision":9}});
        run_application(&store, &domain, &record, &mut response)
            .unwrap_or_else(|e| panic!("{}", e.message));
        assert_eq!(response["result"]["live_revision"], 3);
        assert_eq!(
            response["result"]["application"]["model"]["runtime_application"],
            "enforced"
        );
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }
    fn fixture() -> Value {
        json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"p","spec":{"domains":[{"id":"d"}],"classes":{"standard":{"model":"m","max_turns":4}},"limits":{"deny_rules":[{"id":"protected","tool":"Read","decide":"deny","match":{"arg":{"pointer":"/blocked","equals":true}}}]}},"origin":{"spec":{"source":"project.yaml","keyPath":"spec","layer":"project"}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","domains":["d"],"class":"standard","tools":["Read"],"policy":["p"]},"origin":{"spec":{"source":"worker.yaml","keyPath":"spec","layer":"project"}}},
            {"kind":"Policy","name":"p","spec":{"rules":[{"id":"read","tool":"Read","decide":"allow","match":{"arg":{"pointer":"/path","equals":"ok"}}}]},"origin":{"spec":{"source":"policy.yaml","keyPath":"spec","layer":"project"},"spec.rules[0]":{"source":"specific.yaml","keyPath":"rules[0]","layer":"project"}}}
        ]})
    }
    // verifies: DR-RDR-04
    #[test]
    fn reader_policy_uses_index_order_same_evaluator_and_missing_input_pending() {
        let ir = fixture();
        plugness_ir::snapshot::candidate(&ir).unwrap();
        let record = json!({"snapshot_id":"a".repeat(64),"blueprint":"worker"});
        let blueprints = json!({"worker":ir["resources"][1]["spec"]});
        let response = reader(
            &ir,
            &record,
            &json!({"operation":"effective_config","role":"worker","task_conditions":{"path":"ok"}}),
            &blueprints,
            0,
        );
        assert_eq!(response["status"], "ok", "{response}");
        let rules = response["result"]["rules"].as_array().unwrap();
        assert_eq!(rules[0]["rule"]["id"], "protected");
        assert_eq!(rules[0]["evaluation"], "pending");
        assert_eq!(rules[1]["evaluation"], "matched");
        let response = reader(
            &ir,
            &record,
            &json!({"operation":"effective_config","role":"worker","task_conditions":{"path":"no","blocked":false}}),
            &blueprints,
            0,
        );
        assert_eq!(response["result"]["rules"][0]["evaluation"], "not_matched");
        assert_eq!(response["result"]["rules"][1]["evaluation"], "not_matched");
    }
    #[test]
    fn reader_provenance_is_exact_and_uses_nearest_origin() {
        let ir = fixture();
        let record = json!({"snapshot_id":"a".repeat(64)});
        let response = reader(
            &ir,
            &record,
            &json!({"operation":"provenance","rule_id":"read"}),
            &json!({}),
            0,
        );
        assert_eq!(response["result"]["entries"].as_array().unwrap().len(), 1);
        assert_eq!(
            response["result"]["entries"][0]["origin"]["source"],
            "specific.yaml"
        );
        let response = reader(
            &ir,
            &record,
            &json!({"operation":"provenance","key_path":"Blueprint/worker:spec.class"}),
            &json!({}),
            0,
        );
        assert_eq!(response["result"]["entries"].as_array().unwrap().len(), 1);
        assert_eq!(
            response["result"]["entries"][0]["origin"]["source"],
            "worker.yaml"
        );
        assert_eq!(
            reader(
                &ir,
                &record,
                &json!({"operation":"provenance","rule_id":"missing"}),
                &json!({}),
                0
            )["cause"],
            "absent"
        );
    }
    #[test]
    fn reader_pagination_binds_snapshot_filters_and_visibility() {
        let ir = json!({"resources":(0..120).map(|i|json!({"kind":"Policy","name":format!("p{i:03}")})).collect::<Vec<_>>()});
        let record = json!({"snapshot_id":"a".repeat(64)});
        let first = reader(&ir, &record, &json!({"operation":"list"}), &json!({}), 0);
        assert_eq!(first["status"], "partial");
        assert_eq!(first["result"]["items"].as_array().unwrap().len(), 50);
        let second = reader(
            &ir,
            &record,
            &json!({"operation":"list","cursor":first["cursor"]}),
            &json!({}),
            0,
        );
        assert_eq!(second["result"]["items"][0]["name"], "p050");
        let last = reader(
            &ir,
            &record,
            &json!({"operation":"list","cursor":second["cursor"]}),
            &json!({}),
            0,
        );
        assert_eq!(last["complete"], true);
        assert_eq!(last["result"]["items"].as_array().unwrap().len(), 20);
        assert_eq!(
            reader(
                &ir,
                &record,
                &json!({"operation":"list","kind":"Policy","cursor":first["cursor"]}),
                &json!({}),
                0
            )["cause"],
            "reader_failure"
        );
        assert_eq!(
            reader(
                &ir,
                &json!({"snapshot_id":"b".repeat(64)}),
                &json!({"operation":"list","cursor":first["cursor"]}),
                &json!({}),
                0
            )["cause"],
            "reader_failure"
        );
    }
}
