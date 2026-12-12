//! Shared daemon/CLI Watch cycle using the applied immutable resource and verified Live thresholds.
use crate::{backend::Adapter, sqlite_store::Store};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};
pub fn tick(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    now: i64,
) -> Result<(), &'static str> {
    tick_inner(root, store, domain, now, false)
}
pub fn tick_for_query(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    now: i64,
) -> Result<(), &'static str> {
    tick_inner(root, store, domain, now, true)
}
fn tick_inner(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    now: i64,
    query: bool,
) -> Result<(), &'static str> {
    crate::watch::collect(root, store, domain, now)?;
    let Some(digest) = crate::active_reference::read(root).map_err(|_| "snapshot_invalid")? else {
        return Ok(());
    };
    let ir =
        crate::snapshot_store::load_artifacts(root, &digest).map_err(|_| "snapshot_invalid")?;
    let resources = ir["resources"].as_array().ok_or("snapshot_invalid")?;
    let watches: Vec<_> = resources.iter().filter(|r| r["kind"] == "Watch").collect();
    if watches.is_empty() {
        return Ok(());
    }
    let name = "watch-runtime".parse().unwrap();
    let captured = crate::live_capture::capture(root, domain, &name).map_err(|_| "live_corrupt")?;
    let inspected =
        crate::live_inspection::inspect(&captured, domain, &name).map_err(|_| "live_corrupt")?;
    let schema = plugness_ir::schema::resource_schema("Watch").ok_or("watch_schema_missing")?;
    let project = resources
        .iter()
        .find(|r| r["kind"] == "Project")
        .map(|r| &r["spec"])
        .ok_or("project_missing")?;
    let mut notifier = notifier(root, domain, project, query).ok();
    for watch in watches {
        let prefix = format!(
            "Watch/{}:",
            watch["name"].as_str().ok_or("snapshot_invalid")?
        );
        let values: BTreeMap<String, Value> = inspected
            .domain
            .as_ref()
            .map(|d| {
                d.values
                    .iter()
                    .filter_map(|(k, v)| k.strip_prefix(&prefix).map(|k| (k.to_owned(), v.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let effective = schema
            .apply_live_values(&watch["spec"], &values)
            .map_err(|_| "live_invalid")?;
        let alarms = effective["alarms"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        crate::watch::evaluate(store, domain, alarms, now, |event| {
            let Some(notifier) = notifier.as_mut() else {
                return false;
            };
            let notification = json!({"id":format!("alarm:{}:{}",event["alarm_id"].as_str().unwrap_or(""),event["time"]),"kind":"alarm","session":"watch-runtime","summary":format!("Alarm {} {} (value {}, threshold {})",event["alarm_id"],event["state"],event["value"],event["threshold"]),"expires":event["time"].as_i64().unwrap_or(now).saturating_add(60000),"ref":event});
            notifier
                .call(
                    domain,
                    "notify",
                    &json!({"notification":notification}),
                    Instant::now() + Duration::from_millis(500),
                )
                .is_ok_and(|v| v["delivered"] == true)
        })?;
        let export = &effective["export"]["otlp"];
        if export["enabled"] == true {
            let interval = export["interval"]
                .as_str()
                .unwrap_or("1m")
                .parse::<plugness_types::Duration>()
                .map_err(|_| "invalid_export_configuration")?
                .as_millis() as i64;
            let last:i64=store.connection.query_row("SELECT value FROM watch_bookkeeping WHERE domain=?1 AND key='last_export_attempt'",[domain.as_str()],|r|r.get(0)).optional().map_err(|_|"reader_failure")?.unwrap_or(-interval);
            if now.saturating_sub(last) >= interval {
                store.connection.execute("INSERT INTO watch_bookkeeping(domain,key,value) VALUES(?1,'last_export_attempt',?2) ON CONFLICT(domain,key) DO UPDATE SET value=excluded.value",params![domain.as_str(),now]).map_err(|_|"store_failed")?;
                // Export failure is observational only. The exporter retains pending rows.
                let _ = crate::watch_otlp::export_for_project(
                    root, store, domain, project, export, now,
                );
            }
        }
    }
    Ok(())
}
fn notifier(
    root: &Path,
    d: &DomainId,
    project: &Value,
    query: bool,
) -> Result<crate::backend_notifier::Notifier, &'static str> {
    let store = Store::open(root, d, Default::default()).map_err(|_| "notifier_unavailable")?;
    match project["approvals"]["notify"].as_str().unwrap_or("stdout") {
        "stdout" if query => {
            struct Stderr;
            impl crate::backend_notifier::Delivery for Stderr {
                fn deliver(&mut self, line: &[u8], deadline: Instant) -> std::io::Result<()> {
                    use std::io::Write;
                    if Instant::now() >= deadline {
                        return Err(std::io::ErrorKind::TimedOut.into());
                    }
                    let mut output = std::io::stderr().lock();
                    output.write_all(line)?;
                    output.flush()
                }
            }
            Ok(crate::backend_notifier::Notifier::with_delivery(
                store,
                vec![],
                Box::new(Stderr),
            ))
        }
        "stdout" => Ok(crate::backend_notifier::Notifier::stdout(store, vec![])),
        "file" => {
            let target = project["approvals"]["notify_target"]
                .as_str()
                .ok_or("notifier_unavailable")?;
            let relative: plugness_types::ProjectPath =
                target.parse().map_err(|_| "notifier_unavailable")?;
            crate::backend_notifier::Notifier::file(store, vec![], &root.join(relative.as_str()))
                .map_err(|_| "notifier_unavailable")
        }
        "webhook" => {
            struct Webhook {
                root: std::path::PathBuf,
                url: String,
            }
            impl crate::backend_notifier::Delivery for Webhook {
                fn deliver(&mut self, line: &[u8], deadline: Instant) -> std::io::Result<()> {
                    let body: Value = serde_json::from_slice(line)
                        .map_err(|_| std::io::ErrorKind::InvalidData)?;
                    crate::connector_http::request(&self.root,&json!({"url":self.url,"method":"POST","proxy":"","body":body,"status_probe":true}),deadline.saturating_duration_since(Instant::now())).map(|_|()).map_err(|_|std::io::ErrorKind::ConnectionAborted.into())
                }
            }
            let url = project["approvals"]["notify_target"]
                .as_str()
                .ok_or("notifier_unavailable")?;
            Ok(crate::backend_notifier::Notifier::with_delivery(
                store,
                vec![],
                Box::new(Webhook {
                    root: root.to_path_buf(),
                    url: url.into(),
                }),
            ))
        }
        _ => Err("notifier_unavailable"),
    }
}
