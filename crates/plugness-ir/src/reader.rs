//! Pure Reader projections. No filesystem, process, socket or tool execution.
//! Only candidate indexing is cached; conditions and caller-filtered data are
//! evaluated on every request. Authentication and source preparation are callers.
use crate::index::SnapshotIndex;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock},
};

const MAX_INDEXES: usize = 16;
type IndexCache = BTreeMap<String, Arc<SnapshotIndex>>;
static INDEXES: OnceLock<Mutex<IndexCache>> = OnceLock::new();
fn candidate_index(ir: &Value) -> Result<Arc<SnapshotIndex>, &'static str> {
    let candidate = crate::snapshot::candidate(ir).map_err(|_| "snapshot_invalid")?;
    let key = format!(
        "{}:{}:reader-resolver-v1",
        candidate.id,
        plugness_types::IR_VERSION
    );
    let mut cache = INDEXES
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "index_unavailable")?;
    if let Some(index) = cache.get(&key) {
        return Ok(Arc::clone(index));
    }
    let index = Arc::new(
        SnapshotIndex::from_bytes(
            &candidate.bytes,
            candidate
                .id
                .strip_prefix("sha256:")
                .unwrap_or(&candidate.id),
        )
        .map_err(|_| "index_invalid")?,
    );
    if cache.len() >= MAX_INDEXES {
        cache.clear();
    }
    cache.insert(key, Arc::clone(&index));
    Ok(index)
}

pub fn read_error(snapshot: &str, cause: &str) -> Value {
    let code = match cause {
        "absent" => "PLG-9053",
        "config_error" => "PLG-9054",
        "access_denied" => "PLG-9055",
        _ => "PLG-9056",
    };
    json!({"status":"error","cause":cause,"error":{"cause":cause,"code":code,"message":cause},"snapshot_id":if snapshot.starts_with("sha256:"){snapshot.to_owned()}else{format!("sha256:{snapshot}")},"complete":true,"cursor":null,"next_cursor":null,"diagnostics":[],"runtime_application":"not_checked","result":{}})
}
/// Accept the A3 spelling alongside the canonical C wire spelling. Conflicting
/// aliases never pick one value silently; authentication still belongs to caller.
pub fn normalize_request(request: &Value) -> Result<Value, &'static str> {
    let mut result = request.as_object().ok_or("config_error")?.clone();
    if let Some(context) = result.remove("context") {
        if !context.is_object() || result.get("task_conditions").is_some_and(|v| v != &context) {
            return Err("config_error");
        }
        result.insert("task_conditions".into(), context);
    }
    if let Some(config) = result.remove("config") {
        let config = config.as_str().ok_or("config_error")?;
        let (key, value) = if let Some(attempt) = config.strip_prefix("attempt:") {
            if attempt.is_empty() || result.contains_key("snapshot") {
                return Err("config_error");
            }
            ("attempt_id", json!(attempt))
        } else {
            if result.contains_key("attempt_id")
                || (config != "latest"
                    && config
                        .strip_prefix("sha256:")
                        .unwrap_or(config)
                        .parse::<plugness_types::Sha256>()
                        .is_err())
            {
                return Err("config_error");
            }
            ("snapshot", json!(config))
        };
        if result.get(key).is_some_and(|v| v != &value) {
            return Err("config_error");
        }
        result.insert(key.into(), value);
    }
    Ok(Value::Object(result))
}
pub fn query(ir: &Value, record: &Value, p: &Value, blueprints: &Value, revision: u64) -> Value {
    let mut result = query_impl(ir, record, p, blueprints, revision);
    mask_secret_keys(&mut result);
    result
}
fn mask_secret_keys(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            let condition_descriptor = fields.contains_key("expected_type");
            for (key, value) in fields {
                if !(condition_descriptor && key == "key")
                    && ["password", "token", "secret", "key"]
                        .contains(&key.to_ascii_lowercase().as_str())
                    && !value.as_str().is_some_and(|s| s.starts_with("secret://"))
                    && !value.is_null()
                {
                    *value = json!("[REDACTED]");
                } else {
                    mask_secret_keys(value);
                }
            }
        }
        Value::Array(items) => {
            for value in items {
                mask_secret_keys(value);
            }
        }
        _ => {}
    }
}
fn query_impl(ir: &Value, record: &Value, p: &Value, blueprints: &Value, revision: u64) -> Value {
    let Ok(normalized) = normalize_request(p) else {
        return read_error(record["snapshot_id"].as_str().unwrap_or(""), "config_error");
    };
    let p = &normalized;
    let operation = p["operation"].as_str().unwrap_or("");
    let resources = ir["resources"].as_array().unwrap();
    let blueprint = p["role"]
        .as_str()
        .or(record["blueprint"].as_str())
        .unwrap_or("");
    let snapshot = record["snapshot_id"].as_str().unwrap_or("");
    if ["task_conditions", "filter"]
        .iter()
        .any(|key| p.get(key).is_some_and(|v| !v.is_object()))
        || p.get("include").is_some_and(|v| {
            v.as_array()
                .is_none_or(|items| items.iter().any(|v| !v.is_string()))
        })
        || [
            "role",
            "phase",
            "rule_id",
            "key_path",
            "attempt_id",
            "kind",
            "cursor",
        ]
        .iter()
        .any(|key| p.get(key).is_some_and(|v| !v.is_string()))
        || matches!(operation, "role" | "effective_config")
            && p["role"].as_str().is_none_or(str::is_empty)
    {
        return read_error(snapshot, "config_error");
    }
    if p.get("cursor").is_some() && operation != "list" {
        return read_error(snapshot, "reader_failure");
    }
    let limit = match p.get("limit") {
        None => 50,
        Some(value) => match value.as_u64().filter(|n| (1..=500).contains(n)) {
            Some(n) if operation == "list" => n as usize,
            _ => return read_error(snapshot, "config_error"),
        },
    };
    let mut cursor = Value::Null;
    let result = match operation {
        "effective_config" | "role" => {
            if blueprints[blueprint].is_null() {
                return read_error(snapshot, "absent");
            }
            let mut result = json!({"role":blueprint,"configuration":blueprints[blueprint],"live_revision":revision});
            if operation == "effective_config" {
                let Ok(index) = candidate_index(ir) else {
                    return read_error(snapshot, "config_error");
                };
                let Some(rules) = index.policy_rules(blueprint, None) else {
                    return read_error(snapshot, "absent");
                };
                let input = p.get("task_conditions").unwrap_or(&Value::Null);
                let mut evaluated = Vec::new();
                for item in rules {
                    let mut missing = Vec::new();
                    let evaluation = if let Some(condition) = item.rule.get("match") {
                        missing_conditions(condition, input, &mut missing);
                        if missing.is_empty() {
                            match crate::policy_condition::evaluate(condition, input, None) {
                                Ok(crate::policy_condition::Truth::True) => "matched",
                                Ok(crate::policy_condition::Truth::False) => "not_matched",
                                Ok(crate::policy_condition::Truth::Unknown) => "pending",
                                Err(_) => return read_error(snapshot, "config_error"),
                            }
                        } else {
                            "pending"
                        }
                    } else {
                        "matched"
                    };
                    evaluated.push(json!({"id":item.rule["id"],"kind":item.owner_kind,"name":item.owner_name,"rule":item.rule,"declared_effects":item.rule["decide"],"source":{"kind":item.owner_kind,"name":item.owner_name},"evaluation":evaluation,"unresolved_conditions":missing}));
                }
                result["rules"] = json!(evaluated);
            }
            result
        }
        "provenance" => {
            if p.get("rule_id").is_none() && p.get("key_path").is_none() {
                return read_error(snapshot, "config_error");
            }
            if p.get("rule_id").is_some() && p.get("key_path").is_some() {
                return read_error(snapshot, "config_error");
            }
            let mut entries = Vec::new();
            for resource in resources {
                let key = if let Some(id) = p["rule_id"].as_str() {
                    let (rules, prefix) = if resource["kind"] == "Policy" {
                        (&resource["spec"]["rules"], "spec.rules")
                    } else if resource["kind"] == "Project" {
                        (
                            &resource["spec"]["limits"]["deny_rules"],
                            "spec.limits.deny_rules",
                        )
                    } else {
                        continue;
                    };
                    let Some(position) = rules
                        .as_array()
                        .and_then(|rules| rules.iter().position(|rule| rule["id"] == id))
                    else {
                        continue;
                    };
                    format!("{prefix}[{position}]")
                } else {
                    let Some(key) = p["key_path"].as_str() else {
                        return read_error(snapshot, "config_error");
                    };
                    let Some((target, key)) = key.split_once(':') else {
                        return read_error(snapshot, "config_error");
                    };
                    if target
                        != format!(
                            "{}/{}",
                            resource["kind"].as_str().unwrap_or(""),
                            resource["name"].as_str().unwrap_or("")
                        )
                    {
                        continue;
                    }
                    let Some(schema) = resource["kind"]
                        .as_str()
                        .and_then(crate::schema::resource_schema)
                    else {
                        continue;
                    };
                    if schema.value_at_path(&resource["spec"], key).is_none() {
                        continue;
                    }
                    key.to_owned()
                };
                if let Some(origin) = origin_at(&resource["origin"], &key) {
                    entries.push(json!({"kind":resource["kind"],"name":resource["name"],"key_path":key,"origin":origin}));
                }
            }
            if entries.is_empty() {
                return read_error(snapshot, "absent");
            }
            json!({"entries":entries})
        }
        "diagnostics" => json!({"diagnostics":[]}),
        "run_config" => {
            if record.get("session_id").is_none() {
                return read_error(snapshot, "absent");
            }
            json!({"run":record,"configuration":blueprints[record["blueprint"].as_str().unwrap_or("")],"effective_live":resources.iter().map(|r|json!({"kind":r["kind"],"name":r["name"],"values":r["spec"]})).collect::<Vec<_>>(),"live_revision":revision,"fingerprint":record["fingerprint"]})
        }
        "list" => {
            let binding=crate::canonical::sha256_hex(&crate::canonical::to_vec(&json!({"snapshot":snapshot,"kind":p["kind"],"filter":p["filter"],"visible":resources.iter().map(|r|json!([r["kind"],r["name"]])).collect::<Vec<_>>()})).unwrap());
            let offset = if let Some(token) = p.get("cursor") {
                let Some((hash, offset)) = token.as_str().and_then(|s| s.split_once(':')) else {
                    return read_error(snapshot, "reader_failure");
                };
                if hash != binding {
                    return read_error(snapshot, "reader_failure");
                }
                let Ok(offset) = offset.parse::<usize>() else {
                    return read_error(snapshot, "reader_failure");
                };
                offset
            } else {
                0
            };
            let mut items = resources
                .iter()
                .filter(|r| p.get("kind").is_none_or(|k| r["kind"] == *k))
                .filter(|r| {
                    p.get("filter")
                        .and_then(Value::as_object)
                        .is_none_or(|f| f.iter().all(|(k, v)| r.get(k) == Some(v)))
                })
                .map(|r| json!({"kind":r["kind"],"name":r["name"]}))
                .collect::<Vec<_>>();
            items.sort_by_key(|r| {
                (
                    r["kind"].as_str().unwrap_or("").to_owned(),
                    r["name"].as_str().unwrap_or("").to_owned(),
                )
            });
            if offset > items.len() {
                return read_error(snapshot, "reader_failure");
            }
            let end = offset.saturating_add(limit).min(items.len());
            if end < items.len() {
                cursor = json!(format!("{binding}:{end}"));
            }
            json!({"items":&items[offset..end]})
        }
        _ => return read_error(snapshot, "config_error"),
    };
    json!({"status":if cursor.is_null(){"ok"}else{"partial"},"cause":null,"snapshot_id":if snapshot.starts_with("sha256:"){snapshot.to_owned()}else{format!("sha256:{snapshot}")},"complete":cursor.is_null(),"cursor":cursor,"next_cursor":cursor,"frontend":ir["frontend"]["name"],"diagnostics":[],"runtime_application":"not_checked","result":result})
}
fn missing_conditions(condition: &Value, input: &Value, missing: &mut Vec<Value>) {
    if let Some(arg) = condition.get("arg") {
        if let Some(pointer) = arg["pointer"].as_str() {
            if input.pointer(pointer).is_none() {
                missing.push(json!({"key":pointer,"expected_type":"value"}));
            }
        }
    }
    for capability in ["argv", "url", "path"] {
        if condition.get(capability).is_some() {
            missing.push(json!({"capability":capability}));
        }
    }
    if let Some(not) = condition.get("not") {
        missing_conditions(not, input, missing);
    }
    for key in ["all", "any"] {
        for child in condition[key].as_array().into_iter().flatten() {
            missing_conditions(child, input, missing);
        }
    }
}
fn origin_at<'a>(origins: &'a Value, key: &str) -> Option<&'a Value> {
    let object = origins.as_object()?;
    object
        .iter()
        .filter(|(path, _)| {
            key == path.as_str()
                || key
                    .strip_prefix(path.as_str())
                    .is_some_and(|tail| tail.starts_with('.') || tail.starts_with('['))
        })
        .max_by_key(|(path, _)| path.len())
        .map(|(_, origin)| origin)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Value {
        json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"p","spec":{"domains":[{"id":"d"}],"classes":{"standard":{"model":"m","max_turns":4}},"limits":{"deny_rules":[{"id":"protected","tool":"Read","decide":"deny","match":{"arg":{"pointer":"/blocked","equals":true}}}]}},"origin":{"spec":{"source":"project.yaml","keyPath":"spec","layer":"project"}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","domains":["d"],"class":"standard","tools":["Read"],"policy":["p"]},"origin":{"spec":{"source":"worker.yaml","keyPath":"spec","layer":"project"}}},
            {"kind":"Policy","name":"p","spec":{"rules":[{"id":"read","tool":"Read","decide":"allow","match":{"arg":{"pointer":"/path","equals":"ok"}}}]},"origin":{"spec":{"source":"policy.yaml","keyPath":"spec","layer":"project"},"spec.rules[0]":{"source":"specific.yaml","keyPath":"rules[0]","layer":"project"}}}
        ]})
    }

    #[test]
    fn aliases_preserve_results_and_reject_conflicts() {
        let ir = fixture();
        let record = json!({"snapshot_id":"a".repeat(64),"blueprint":"worker"});
        let bp = json!({"worker":ir["resources"][1]["spec"]});
        let canonical = json!({"operation":"effective_config","role":"worker","snapshot":"latest","task_conditions":{"path":"ok"}});
        let alias = json!({"operation":"effective_config","role":"worker","config":"latest","context":{"path":"ok"}});
        assert_eq!(
            query(&ir, &record, &canonical, &bp, 0),
            query(&ir, &record, &alias, &bp, 0)
        );
        for invalid in [
            json!({"config":"latest","snapshot":"bad"}),
            json!({"config":"attempt:a","snapshot":"latest"}),
            json!({"config":"latest","attempt_id":"a"}),
            json!({"context":{},"task_conditions":{"x":1}}),
            json!({"config":"bad"}),
        ] {
            assert!(normalize_request(&invalid).is_err());
        }
        assert_eq!(
            normalize_request(&json!({"config":"attempt:a"})).unwrap(),
            json!({"attempt_id":"a"})
        );
    }
    #[test]
    fn mask_preserves_references_and_unresolved_condition_keys() {
        let mut value = json!({"password":"clear","nested":{"TOKEN":"clear","secret":"secret://vault/name","key":"clear"},"unresolved_conditions":[{"key":"/path","expected_type":"value"}]});
        mask_secret_keys(&mut value);
        assert_eq!(value["password"], "[REDACTED]");
        assert_eq!(value["nested"]["TOKEN"], "[REDACTED]");
        assert_eq!(value["nested"]["secret"], "secret://vault/name");
        assert_eq!(value["nested"]["key"], "[REDACTED]");
        assert_eq!(value["unresolved_conditions"][0]["key"], "/path");
        let ir = fixture();
        let bp = json!({"worker":ir["resources"][1]["spec"]});
        let output = query(
            &ir,
            &json!({"snapshot_id":"a".repeat(64),"blueprint":"worker"}),
            &json!({"operation":"effective_config","role":"worker"}),
            &bp,
            0,
        );
        assert_eq!(
            output["result"]["rules"][1]["unresolved_conditions"][0]["key"], "/path",
            "{output}"
        );
    }
    #[test]
    fn explicit_page_limit_and_cursor_are_bound_to_snapshot() {
        let ir = fixture();
        let record = json!({"snapshot_id":"a".repeat(64)});
        let first = query(
            &ir,
            &record,
            &json!({"operation":"list","limit":1}),
            &json!({}),
            0,
        );
        assert_eq!(first["status"], "partial");
        assert_eq!(first["cursor"], first["next_cursor"]);
        assert_eq!(first["result"]["items"].as_array().unwrap().len(), 1);
        let second = query(
            &ir,
            &record,
            &json!({"operation":"list","limit":2,"cursor":first["next_cursor"]}),
            &json!({}),
            0,
        );
        assert_eq!(second["status"], "ok");
        assert_eq!(second["result"]["items"].as_array().unwrap().len(), 2);
        for limit in [json!(0), json!(501), json!(-1), json!(1.5), json!("2")] {
            assert_eq!(
                query(
                    &ir,
                    &record,
                    &json!({"operation":"list","limit":limit}),
                    &json!({}),
                    0
                )["cause"],
                "config_error"
            );
        }
        assert_eq!(
            query(
                &ir,
                &json!({"snapshot_id":"b".repeat(64)}),
                &json!({"operation":"list","cursor":first["cursor"]}),
                &json!({}),
                0
            )["cause"],
            "reader_failure"
        );
    }

    // verifies: DR-RDR-02 DR-RDR-04 DR-RDR-07 DR-RDR-18
    #[test]
    fn cached_candidates_keep_per_request_conditions_and_snapshot_isolation() {
        let ir = fixture();
        let index = candidate_index(&ir).unwrap();
        assert!(Arc::ptr_eq(&index, &candidate_index(&ir).unwrap()));
        let bp = json!({"worker":ir["resources"][1]["spec"]});
        let record = json!({"snapshot_id":"a".repeat(64),"blueprint":"worker"});
        let a = query(
            &ir,
            &record,
            &json!({"operation":"effective_config","role":"worker","task_conditions":{"path":"ok"}}),
            &bp,
            0,
        );
        let b = query(
            &ir,
            &record,
            &json!({"operation":"effective_config","role":"worker","task_conditions":{"path":"no"}}),
            &bp,
            0,
        );
        assert_eq!(a["result"]["rules"][1]["evaluation"], "matched");
        assert_eq!(b["result"]["rules"][1]["evaluation"], "not_matched");
        let mut changed = ir.clone();
        changed["resources"][2]["spec"]["rules"][0]["decide"] = json!("deny");
        assert!(!Arc::ptr_eq(&index, &candidate_index(&changed).unwrap()));
        for operation in [
            "role",
            "effective_config",
            "list",
            "diagnostics",
            "provenance",
            "run_config",
        ] {
            let _ = query(
                &ir,
                &record,
                &json!({"operation":operation,"role":"worker","rule_id":"read"}),
                &bp,
                0,
            );
        }
    }
}
