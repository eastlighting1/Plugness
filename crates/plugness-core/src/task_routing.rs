//! Intent Router: a request without a chosen Blueprint. The rules decide first,
//! then the model of the configured Class, and last a person.
use crate::{multiagent::service, session_store::Error, sqlite_store::Store};
use plugness_types::DomainId;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

const DEFAULT_CRITERION: &str = "The request is answered and the Check of the Blueprint passes";

/// `{text, task_type?, task?}`. `task` holds the same fields as a delegation,
/// which may also stand beside the text; its goal is the text unless it names one.
fn request(p: &Value) -> Result<Value, Error> {
    let object = p.as_object().ok_or(Error::InvalidInput)?;
    if object.keys().any(|key| {
        !matches!(
            key.as_str(),
            "text"
                | "task_type"
                | "task"
                | "input"
                | "inputs"
                | "done"
                | "done_criteria"
                | "scope"
                | "base_commit"
                | "domain"
        )
    }) {
        return Err(Error::InvalidInput);
    }
    let mut task = match p.get("task") {
        None => json!({}),
        Some(task) if task.is_object() => task.clone(),
        Some(_) => return Err(Error::InvalidInput),
    };
    let fields = task.as_object_mut().expect("checked above");
    for (from, to) in [
        ("input", "inputs"),
        ("inputs", "inputs"),
        ("done", "done_criteria"),
        ("done_criteria", "done_criteria"),
        ("scope", "scope"),
        ("base_commit", "base_commit"),
    ] {
        if let Some(value) = p.get(from) {
            if fields.insert(to.into(), value.clone()).is_some() {
                return Err(Error::InvalidInput);
            }
        }
    }
    let text = match p.get("text") {
        Some(text) => text.as_str(),
        None => fields.get("goal").and_then(Value::as_str),
    }
    .filter(|text| !text.trim().is_empty() && text.len() <= 256 * 1024)
    .ok_or(Error::InvalidInput)?
    .to_owned();
    for (key, value) in [
        ("goal", json!(text)),
        ("inputs", json!([])),
        ("done_criteria", json!([DEFAULT_CRITERION])),
        ("scope", json!({})),
        ("base_commit", json!("HEAD")),
    ] {
        fields.entry(key).or_insert(value);
    }
    let mut request = json!({"text":text});
    if let Some(kind) = service::request_task_type(p)? {
        request["task_type"] = json!(kind);
    }
    request["task"] = task;
    // A contract that no Blueprint could take is refused before any routing.
    service::delegation_brief("-", &contract(&request)?)?;
    Ok(request)
}
/// The task contract of a routed request.
pub(crate) fn contract(request: &Value) -> Result<Value, Error> {
    let text = request["text"].as_str().ok_or(Error::InvalidInput)?;
    let default = json!({"goal":text,"inputs":[],"done_criteria":[DEFAULT_CRITERION],
        "scope":{},"base_commit":"HEAD"});
    let task = request.get("task").unwrap_or(&default);
    service::typed_contract(task, service::request_task_type(request)?)
}
/// What an operator sees of a request that waits for a person.
pub(crate) fn summary(connection: &Connection, domain: &DomainId, id: &str) -> Option<String> {
    let (request, candidates): (String, String) = connection
        .query_row(
            "SELECT request,candidates FROM route_requests WHERE domain=?1 AND approval_id=?2",
            params![domain.as_str(), id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()??;
    let request: Value = serde_json::from_str(&request).ok()?;
    let candidates: Vec<String> = serde_json::from_str(&candidates).ok()?;
    let line: String = request["text"]
        .as_str()?
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect();
    Some(format!("{line} (choose: {})", candidates.join(", ")))
}
impl Store {
    /// The Blueprints that an operator can choose, if `id` is a routing request.
    pub fn route_candidates(&self, domain: &DomainId, id: &str) -> Option<Value> {
        let raw: String = self
            .connection
            .query_row(
                "SELECT candidates FROM route_requests WHERE domain=?1 AND approval_id=?2",
                params![domain.as_str(), id],
                |r| r.get(0),
            )
            .optional()
            .ok()??;
        serde_json::from_str(&raw).ok()
    }
}
fn spec<'a>(document: &'a Value, kind: &str, name: Option<&str>) -> Option<&'a Value> {
    document["resources"]
        .as_array()?
        .iter()
        .find(|r| r["kind"] == kind && name.is_none_or(|n| r["name"] == n))
        .map(|r| &r["spec"])
}
/// Asks the model only for a request that no rule matches. Every failure is
/// an answer outside the list: the request then goes to a person.
fn classify(
    root: &Path,
    document: &Value,
    routes: &Value,
    text: &str,
) -> Result<Option<String>, &'static str> {
    let settings = &routes["intent"]["classify"];
    let choices: Vec<(String, String)> = settings["choices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|name| {
            let purpose = spec(document, "Blueprint", Some(name))
                .and_then(|s| s["purpose"].as_str())
                .unwrap_or_default();
            (name.to_owned(), purpose.to_owned())
        })
        .collect();
    let class = settings["class"].as_str().unwrap_or("standard");
    let class = &spec(document, "Project", None).ok_or("project_missing")?["classes"][class];
    let executable = std::env::current_exe().map_err(|_| "installation_unavailable")?;
    crate::model_choice::Question {
        root,
        bundle: executable.parent().ok_or("installation_unavailable")?,
        model: class["model"].as_str().ok_or("class_model_missing")?,
        effort: class["effort"].as_str(),
        choices: &choices,
        text,
        timeout: Duration::from_secs(120),
    }
    .ask()
}
pub fn submit(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    p: &Value,
    clock: i64,
) -> Result<Value, Error> {
    let request = request(p)?;
    let snapshot = match crate::active_reference::read(root)
        .map_err(|_| Error::Rejected("snapshot_unavailable"))?
    {
        Some(active) => active,
        None => crate::development_ops::activate(root).map_err(Error::Rejected)?,
    };
    let document = crate::snapshot_store::load_artifacts(root, &snapshot)
        .map_err(|_| Error::Rejected("snapshot_unavailable"))?;
    let resources = document["resources"]
        .as_array()
        .ok_or(Error::Rejected("snapshot_unavailable"))?;
    let names: Vec<plugness_types::Name> = resources
        .iter()
        .filter(|r| r["kind"] == "Routes" && r["spec"]["intent"].is_object())
        .filter_map(|r| r["name"].as_str()?.parse().ok())
        .collect();
    let routes = match names.as_slice() {
        [] => return Err(Error::Rejected("routes_not_configured")),
        // Read for every request, so a changed rule holds from the next one.
        [name] => crate::service_api::effective_resource(root, domain, &snapshot, "Routes", name)
            .map_err(|_| Error::Rejected("routes_unavailable"))?,
        _ => return Err(Error::Rejected("ambiguous_routes")),
    };
    let eligible: Vec<String> = resources
        .iter()
        .filter(|r| {
            r["kind"] == "Blueprint"
                && r["spec"]["domains"]
                    .as_array()
                    .is_some_and(|all| all.iter().any(|d| d == domain.as_str()))
        })
        .filter_map(|r| r["name"].as_str().map(str::to_owned))
        .collect();
    let text = request["text"].as_str().unwrap_or_default();
    let ruled = crate::multiagent::route(&routes, request["task_type"].as_str(), text, None)?;
    let model = ruled["blueprint"].is_null() && routes["intent"]["classify"]["enabled"] == true;
    let (classified, problem) = match model.then(|| classify(root, &document, &routes, text)) {
        None => (None, None),
        Some(Ok(Some(name))) => (Some(name), None),
        Some(Ok(None)) => (None, Some("answer_outside_choices")),
        Some(Err(reason)) => (None, Some(reason)),
    };
    // The model may have taken a while.
    let clock = crate::ipc_runtime::unix_millis().map_or(clock, |now| now.max(clock));
    let timeout = spec(&document, "Project", None)
        .and_then(|s| s["approvals"]["timeout"].as_str())
        .and_then(|v| v.parse::<plugness_types::Duration>().ok())
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(15 * 60 * 1000);
    let mut result = store.route_request(
        domain,
        &routes,
        snapshot.as_str(),
        &request,
        classified.as_deref(),
        &eligible,
        clock,
        timeout,
    )?;
    if let Some(reason) = problem {
        result["classification"] = json!(reason);
    }
    let Some(blueprint) = result["blueprint"].as_str().map(str::to_owned) else {
        return Ok(result);
    };
    let contract = contract(&request)?;
    if let Some(hit) = crate::multiagent::cache::intake(
        root, store, domain, &snapshot, &document, &blueprint, &contract, clock,
    ) {
        result["routing"] = json!("cached");
        for (key, value) in hit.as_object().into_iter().flatten() {
            result[key] = value.clone();
        }
        return Ok(result);
    }
    let tx = store
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let task = service::queue_in(&tx, domain, &blueprint, &contract, "router", clock)?;
    tx.commit()?;
    result["routing"] = json!("assigned");
    result["task_id"] = json!(task);
    result["state"] = json!("queued");
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_request_becomes_a_complete_contract() {
        let short = request(&json!({"text":"Where is the guide?"})).unwrap();
        assert_eq!(contract(&short).unwrap()["goal"], "Where is the guide?");
        let full = request(&json!({"text":"a","task_type":"bugfix",
            "task":{"goal":"b","done_criteria":["c"]}}))
        .unwrap();
        let body = contract(&full).unwrap();
        assert_eq!(body["goal"], "b");
        assert_eq!(body["task_type"], "bugfix");
        assert_eq!(body["base_commit"], "HEAD");
        for wrong in [
            json!({}),
            json!({"text":" "}),
            json!({"text":"a","blueprint":"b"}),
            json!({"text":"a","task":{"done_criteria":[]}}),
        ] {
            assert!(request(&wrong).is_err(), "{wrong}");
        }
    }
}
