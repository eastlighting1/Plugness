//! Read-only historical decision replay. Missing/redacted inputs are explicit.
use crate::{sqlite_store::Store, trail_store::Query};
use plugness_types::{DomainId, Name};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};
pub fn run(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    session: &str,
) -> Result<Value, &'static str> {
    let session: Name = session.parse().map_err(|_| "invalid_session")?;
    let verified = store
        .inspect_trail(domain, 1_000_000, None)
        .map_err(|_| "trail_unavailable")?;
    if !verified.ok {
        return Err("trail_integrity_error");
    }
    let mut query = Query {
        kind: Some("decision".into()),
        session: Some(session.to_string()),
        limit: 1000,
        ..Default::default()
    };
    let mut mismatches = vec![];
    let mut records = vec![];
    let mut replayed = 0;
    let mut full = true;
    let mut digests = BTreeMap::<String, Value>::new();
    loop {
        let page = store
            .query_trail(domain, &query)
            .map_err(|_| "trail_unavailable")?;
        for row in &page.records {
            let p = &row["payload"];
            let expected = projection(p);
            match replay_one(root, domain, &session, row) {
                Ok(actual) => {
                    replayed += 1;
                    let matches = actual == expected;
                    if !matches {
                        mismatches
                            .push(json!({"seq":row["seq"],"expected":expected,"actual":actual}));
                    }
                    records.push(
                        json!({"seq":row["seq"],"result":if matches{"match"}else{"mismatch"}}),
                    );
                }
                Err(cause) => {
                    full = false;
                    let mut mismatch = false;
                    if let (Some(snapshot), Some(rule)) =
                        (p["snapshot_id"].as_str(), p["rule_id"].as_str())
                    {
                        if let Ok(id) = snapshot.trim_start_matches("sha256:").parse() {
                            if let Ok(ir) = crate::snapshot_store::load_artifacts(root, &id) {
                                let exists = rule_exists(&ir, rule);
                                if !exists {
                                    mismatch = true;
                                    mismatches.push(json!({"seq":row["seq"],"expected":rule,"actual":"rule_absent"}));
                                }
                            }
                        }
                    }
                    if p["input_digest"].is_string() {
                        let key = json!([
                            p["snapshot_id"],
                            p["live_revision"],
                            p["phase"],
                            p["tool"],
                            p["input_digest"],
                            p["extension_results"]
                        ])
                        .to_string();
                        let decision = json!([p["decision"], p["reason"], p["rule_id"]]);
                        if let Some(previous) = digests.insert(key, decision.clone()) {
                            if previous != decision {
                                mismatch = true;
                                mismatches.push(
                                    json!({"seq":row["seq"],"expected":previous,"actual":decision}),
                                );
                            }
                        }
                    }
                    records.push(json!({"seq":row["seq"],"result":if mismatch{"mismatch"}else{"skipped"},"cause":cause}));
                }
            }
            if records.len() > 100_000 {
                return Err("replay_limit");
            }
        }
        if page.complete {
            break;
        }
        query.from_seq = page
            .records
            .last()
            .and_then(|r| r["seq"].as_u64())
            .and_then(|n| n.checked_add(1))
            .ok_or("trail_invalid")?;
    }
    Ok(
        json!({"replayed":replayed,"mismatches":mismatches,"completeness":if full{"full"}else{"digest_only"},"records":records}),
    )
}
fn projection(p: &Value) -> Value {
    json!({"decision":p["decision"],"reason":p["reason"],"rule_id":p["rule_id"],"stages":p["stages"]})
}
fn rule_exists(ir: &Value, id: &str) -> bool {
    let Some((policy, rule)) = id.split_once('/') else {
        return false;
    };
    ir["resources"].as_array().into_iter().flatten().any(|r| {
        if policy == "limits" {
            r["kind"] == "Project"
                && r["spec"]["limits"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|v| v["id"] == rule)
        } else {
            r["kind"] == "Policy"
                && r["name"] == policy
                && r["spec"]["rules"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|v| v["id"] == rule)
        }
    })
}
fn replay_one(
    root: &Path,
    domain: &DomainId,
    session: &Name,
    row: &Value,
) -> Result<Value, &'static str> {
    use plugness_ir::{
        decision::{ExtensionResult, ExtensionRound, Level, Outcome},
        tool_exposure::Role,
        tool_fence::Network,
    };
    let p = &row["payload"];
    let captured = &p["replay_context"];
    if !p.is_object() {
        return Err("payload_not_stored");
    }
    if captured["schema"] != 1 {
        return Err("runtime_context_not_stored");
    }
    let input = p.get("tool_input").ok_or("input_not_stored")?;
    if plugness_ir::canonical::hash(input).map_err(|_| "input_invalid")? != p["input_digest"] {
        return Err("input_redacted");
    }
    let digest = p["snapshot_id"]
        .as_str()
        .ok_or("snapshot_missing")?
        .trim_start_matches("sha256:")
        .parse()
        .map_err(|_| "snapshot_invalid")?;
    let record =
        crate::session_record::read(root, domain, session).map_err(|_| "session_record_missing")?;
    let role = match p["role"].as_str() {
        Some("main") => Role::Main,
        Some("sub") => Role::Sub,
        _ => return Err("role_invalid"),
    };
    let identity = crate::pinned_decision::Identity {
        session: session.clone(),
        domain: domain.clone(),
        role,
        task: row["task"].as_str().map(str::to_string),
    };
    let pin = crate::pinned_decision::Pinned::load(
        root,
        &digest,
        record["blueprint"].as_str().ok_or("blueprint_missing")?,
        identity,
    )
    .map_err(|_| "snapshot_unavailable")?;
    let manifest = crate::manifest_document::Manifest::from_value(&captured["manifest"])
        .map_err(|_| "manifest_unavailable")?;
    let context = crate::decision_record::Context {
        domain: domain.clone(),
        session: session.to_string(),
        task: row["task"].as_str().map(str::to_string),
        attempt: row["attempt"].as_str().map(str::to_string),
        role: p["role"].as_str().unwrap().into(),
        host: p["host"].as_str().ok_or("host_missing")?.into(),
        phase: p["phase"].as_str().ok_or("phase_missing")?.into(),
        tool: p["tool"].as_str().ok_or("tool_missing")?.into(),
        tool_input: input.clone(),
        snapshot_id: digest,
        extension_results: p["extension_results"].clone(),
    };
    let extensions = p["extension_results"]
        .as_array()
        .ok_or("extensions_not_stored")?
        .iter()
        .map(|v| {
            Ok(ExtensionResult {
                name: v["name"].as_str().ok_or("extension_invalid")?.into(),
                decision: match v["decision"].as_str() {
                    Some("allow") => Level::Allow,
                    Some("ask") => Level::Ask,
                    Some("deny") => Level::Deny,
                    _ => return Err("extension_invalid"),
                },
                reason: v["reason"].as_str().ok_or("extension_invalid")?.into(),
            })
        })
        .collect::<Result<Vec<_>, &'static str>>()?;
    let chain = captured["chain"]
        .as_array()
        .ok_or("chain_missing")?
        .iter()
        .map(|v| v.as_str().map(str::to_string).ok_or("chain_invalid"))
        .collect::<Result<Vec<_>, _>>()?;
    let network = match captured["network"].as_str() {
        Some("none") => Network::None,
        Some("direct") => Network::Direct,
        Some("proxy_allowed") => Network::ProxyAllowed,
        Some("proxy_denied") => Network::ProxyDenied,
        Some("unknown") => Network::Unknown,
        _ => return Err("network_missing"),
    };
    let call = crate::decision_runtime::Call {
        context: &context,
        target: captured["target"].as_str(),
        chain: &chain,
        runtime: crate::fence_host_inputs::Runtime {
            network,
            exec_filesystem_enforced: captured["exec_filesystem_enforced"]
                .as_bool()
                .ok_or("runtime_missing")?,
            exec_network_enforced: captured["exec_network_enforced"]
                .as_bool()
                .ok_or("runtime_missing")?,
        },
        extensions: &extensions,
        round: ExtensionRound::Final,
        clock: p["time"].as_i64().ok_or("clock_missing")?,
    };
    let revision = p["live_revision"].as_u64().ok_or("revision_missing")?;
    let inspection = historical(root, domain, session, revision)?;
    let cwd = Path::new(captured["cwd"].as_str().ok_or("cwd_missing")?);
    let workcell = Path::new(captured["workcell"].as_str().ok_or("workcell_missing")?);
    let outcome = pin.replay(
        &manifest,
        cwd,
        crate::pinned_decision::Workspace {
            workcell,
            shared: captured["shared"].as_str().map(Path::new),
        },
        captured["shield_flag"].as_bool().ok_or("shield_missing")?,
        &inspection,
        &call,
        match captured.get("egress_available") {
            None=>true, // Historical rows predate the process-backed observation.
            Some(v)=>v.as_bool().ok_or("egress_observation_invalid")?,
        },
    )?;
    match outcome {
        Outcome::Final(v) => Ok(projection(&v.to_value())),
        _ => Err("extension_results_incomplete"),
    }
}
fn historical(
    root: &Path,
    domain: &DomainId,
    session: &Name,
    revision: u64,
) -> Result<crate::live_inspection::Inspection, &'static str> {
    use plugness_ir::{
        live_document::{Document, Scope},
        live_history::{History, Operation},
    };
    let capture =
        crate::live_capture::capture(root, domain, session).map_err(|_| "history_unavailable")?;
    let history = History::parse(capture.history.as_deref().unwrap_or_default())
        .map_err(|_| "history_invalid")?;
    if revision > history.revision() {
        return Err("historical_revision_missing");
    }
    let mut scopes = BTreeMap::<Option<String>, Document>::new();
    for e in history
        .entries()
        .iter()
        .take_while(|e| e.rev <= revision)
        .filter(|e| {
            e.scope.domain == *domain
                && (e.scope.session.is_none()
                    || e.scope.session.as_deref() == Some(session.as_str()))
        })
    {
        if e.op == Operation::RemoveScope {
            scopes.remove(&e.scope.session);
            continue;
        }
        let doc = scopes
            .entry(e.scope.session.clone())
            .or_insert_with(|| Document {
                scope: Scope {
                    domain: domain.clone(),
                    session: e.scope.session.clone(),
                },
                revision: 0,
                updated: 0,
                sha256: e.file_sha256.clone(),
                values: BTreeMap::new(),
                approvals: BTreeMap::new(),
            });
        for (key, change) in &e.keys {
            if doc.values.get(key).unwrap_or(&Value::Null) != &change.before {
                return Err("history_before_mismatch");
            }
            if change.after.is_null() {
                doc.values.remove(key);
                doc.approvals.remove(key);
            } else {
                doc.values.insert(key.clone(), change.after.clone());
                if let Some(id) = &e.approval_id {
                    doc.approvals.insert(key.clone(), id.clone());
                } else {
                    doc.approvals.remove(key);
                }
            }
        }
        e.verify_values(&json!(doc.values))
            .map_err(|_| "history_redacted_or_incomplete")?;
        doc.revision = e.rev;
        doc.updated = e.time;
        doc.sha256 = e.file_sha256.clone();
    }
    let domain_doc = scopes.remove(&None);
    let session_doc = scopes.remove(&Some(session.to_string()));
    let actual = domain_doc
        .as_ref()
        .map_or(0, |v| v.revision)
        .max(session_doc.as_ref().map_or(0, |v| v.revision));
    if actual != revision {
        return Err("historical_scope_revision_mismatch");
    }
    Ok(crate::live_inspection::Inspection {
        domain: domain_doc,
        session: session_doc,
        revision,
    })
}
