//! Host diagnostics distinguish declarations from observed executable versions
//! and control measurements. Merely requesting a probe never certifies a host.
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
pub struct Request<'a> {
    pub project_root: &'a Path,
    pub bundle_root: &'a Path,
    pub search_directories: &'a [PathBuf],
    pub host: &'a str,
    pub probe: bool,
    pub domain: &'a str,
    /// The level that EGR and FNC must reach for every Blueprint.
    pub require: Option<plugness_types::Level>,
}
pub struct Output {
    pub exit_code: u8,
    pub data: Value,
    pub text: String,
}
pub fn inspect_with_probe_cache(
    request: Request<'_>,
    evidence: &crate::host_probe::HostEvidence,
    now: u64,
    require: Option<plugness_types::Level>,
) -> Output {
    let root = request.project_root.to_owned();
    let mut output = inspect(request);
    if output.exit_code == 5
        || evidence.recheck(now).is_err()
        || output.data["host"] != evidence.host
        || output.data["observed_version"] != evidence.version
        || output.data["manifest_sha256"] != evidence.manifest_sha256
    {
        return output;
    }
    let found = output.data["executable"]
        .as_str()
        .and_then(|p| Path::new(p).canonicalize().ok());
    if found != evidence.executable.canonicalize().ok() {
        return output;
    }
    let current = match crate::snapshot_publication::read_current(&root) {
        Ok(Some(c)) if c.digest.as_str() == evidence.snapshot_sha256 => c,
        _ => return output,
    };
    match crate::source_reader::check_compiled_inputs(
        &root,
        &current.document["inputs"],
        plugness_ir::document::MAX_IR_BYTES as u64,
    ) {
        Ok(s) if s.changes.is_empty() && s.failures.is_empty() => (),
        _ => return output,
    }
    let rows:Vec<_>=evidence.levels.iter().map(|(component,level)|json!({
        "component":component,"declared_level":output.data["components"].as_array().and_then(|rows|rows.iter().find(|r|r["component"]==component.as_str())).map(|r|r["declared_level"].clone()),"measured_level":format!("{level:?}"),"status":if require.is_some_and(|r|*level<r){"failing"}else{"passing"},
        "mechanisms":evidence.mechanisms.get(component).into_iter().flatten().map(|m|json!({"mechanism":m.name,"state":match m.probe{plugness_ir::capability::ProbeResult::Passed=>"measured",plugness_ir::capability::ProbeResult::Failed=>"failed",plugness_ir::capability::ProbeResult::Unknown=>"declared_only"}})).collect::<Vec<_>>()
    })).collect();
    output.exit_code = if evidence
        .levels
        .values()
        .any(|l| require.is_some_and(|r| *l < r))
    {
        4
    } else {
        0
    };
    output.data["components"] = json!(rows);
    output.data["diagnostics"] = if output.exit_code == 4 {
        json!([{"code":"PLG7010","reason":"required_host_level_unavailable"}])
    } else {
        json!([])
    };
    output.data["probe_expires_at"] = json!(evidence.expires_at);
    output.text =
        "Host diagnostics use fresh binary/configuration-bound probe observations.".into();
    output
}
const LEVELS: [(&str, &str); 3] = [("EGR", "egress"), ("FNC", "fence"), ("POL", "policy")];
/// The configuration in force, or the files of a Project that never ran.
fn configuration(root: &Path) -> Option<(Value, plugness_types::Sha256)> {
    if let Ok(Some(active)) = crate::active_reference::read(root) {
        let document = crate::snapshot_store::load_artifacts(root, &active).ok()?;
        return Some((document, active));
    }
    let document = crate::development_ops::files(root).ok()?;
    let id = plugness_ir::snapshot::candidate(&document).ok()?.id;
    Some((document, id.strip_prefix("sha256:")?.parse().ok()?))
}
/// The hosts that the Blueprints of this Project need, or all of them when the
/// configuration does not say.
pub fn needed(root: &Path) -> Vec<&'static str> {
    let both = vec!["claude", "codex"];
    let Some((document, _)) = configuration(root) else {
        return both;
    };
    let mut found = Vec::new();
    for row in document["resources"].as_array().into_iter().flatten().filter(|r| r["kind"] == "Blueprint") {
        match crate::host_select::for_blueprint(&document, row["name"].as_str().unwrap_or_default()) {
            Some(host) if !found.contains(&host) => found.push(host),
            Some(_) => (),
            None => return both,
        }
    }
    if found.is_empty() { both } else { found }
}
/// The check that a run of this Blueprint makes before it starts, without a
/// model request. Each launch profile, and so the evidence, is its own.
fn qualify(
    request: &Request<'_>,
    host: &crate::host_launcher::Prepared,
    document: &Value,
    snapshot: &plugness_types::Sha256,
) -> Value {
    let all: Vec<&str> = document["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["kind"] == "Blueprint")
        .filter_map(|r| r["name"].as_str())
        .collect();
    // A Blueprint whose model belongs to the other host runs here only when
    // the operator names this host. Then it is measured if no other one is.
    let mut names = all.clone();
    names.retain(|name| {
        crate::host_select::for_blueprint(document, name).is_none_or(|h| h == request.host)
    });
    if names.is_empty() {
        names = all;
    }
    let rows: Vec<Value> = names
        .iter()
        .take(16)
        .map(|name| {
            let mut row = blueprint(request, host, document, snapshot, name);
            row["blueprint"] = json!(name);
            row
        })
        .collect();
    let passed = !rows.is_empty() && rows.iter().all(|row| row["status"] == "qualified");
    json!({"status":if passed {"qualified"} else {"unavailable"},"snapshot":format!("sha256:{}", snapshot.as_str()),
        "blueprints":rows,"not_measured":names.iter().skip(16).collect::<Vec<_>>(),
        "reason":if names.is_empty() {json!("no_blueprint_for_host")} else {Value::Null}})
}
fn blueprint(
    request: &Request<'_>,
    host: &crate::host_launcher::Prepared,
    document: &Value,
    snapshot: &plugness_types::Sha256,
    name: &str,
) -> Value {
    let unavailable = |reason: &str, needed: &std::collections::BTreeMap<String, plugness_types::Level>| {
        json!({"status":"unavailable","reason":reason,"required_levels":shown(needed),
            "advice":crate::claude_container::advice(reason, request.host)})
    };
    let mut needed: std::collections::BTreeMap<String, plugness_types::Level> =
        match plugness_ir::capability::required_levels(document, name) {
            Ok(levels) => levels
                .into_iter()
                .filter_map(|(name, level)| level.map(|level| (name.to_owned(), level)))
                .collect(),
            Err(_) => return unavailable("native_required_levels_invalid", &Default::default()),
        };
    if let Some(level) = request.require {
        for component in ["EGR", "FNC"] {
            let entry = needed.entry(component.into()).or_insert(level);
            *entry = (*entry).max(level);
        }
    }
    let Ok(manifest) = crate::manifest_load::load(request.bundle_root, request.host) else {
        return unavailable("host_manifest_unavailable", &needed);
    };
    let measured = if request.host == "claude" {
        crate::claude_launch::Profile::select(document, name).and_then(|profile| {
            let (container, refused) = contained(crate::claude_container::select(&profile, &needed));
            let seen = crate::claude_inventory::observe(
                host, &manifest, snapshot, &profile, container.as_ref(),
                std::time::Duration::from_secs(60),
            )?;
            Ok((seen.report(), container.is_some(), refused))
        })
    } else {
        codex(request, host, document, snapshot, name, &needed, manifest)
    };
    let (mut row, container, refused) = match measured {
        Ok(found) => found,
        Err(reason) => return unavailable(reason, &needed),
    };
    let os = if container { plugness_types::Level::L3 } else { plugness_types::Level::L1 };
    let levels = std::collections::BTreeMap::from([
        ("EGR", os),
        ("FNC", os),
        ("POL", plugness_types::Level::L2),
    ]);
    let below = needed.iter().any(|(component, level)| levels.get(component.as_str()).is_none_or(|l| l < level));
    row["host"] = json!(request.host);
    row["mechanism"] = json!(if container { "container" } else { "permission_callback" });
    row["measured_levels"] = json!(levels.iter().map(|(k, v)| (k.to_string(), json!(format!("{v:?}")))).collect::<serde_json::Map<_, _>>());
    row["required_levels"] = shown(&needed);
    row["status"] = json!(if below || refused.is_some() { "below_required" } else { "qualified" });
    if let Some(reason) = refused {
        row["reason"] = json!(reason);
        row["advice"] = json!(crate::claude_container::advice(reason, request.host));
    }
    row
}
fn shown(levels: &std::collections::BTreeMap<String, plugness_types::Level>) -> Value {
    Value::Object(levels.iter().map(|(k, v)| (k.clone(), json!(format!("{v:?}")))).collect())
}
/// Without a usable container the host itself is still measured.
fn contained(
    selected: Result<Option<crate::claude_container::Engine>, &'static str>,
) -> (Option<crate::claude_container::Engine>, Option<&'static str>) {
    match selected {
        Ok(engine) => (engine, None),
        Err(reason) => (None, Some(reason)),
    }
}
#[allow(clippy::too_many_arguments)]
fn codex(
    request: &Request<'_>,
    host: &crate::host_launcher::Prepared,
    document: &Value,
    snapshot: &plugness_types::Sha256,
    name: &str,
    needed: &std::collections::BTreeMap<String, plugness_types::Level>,
    manifest: crate::manifest_load::Loaded,
) -> Result<(Value, bool, Option<&'static str>), &'static str> {
    let spec = crate::knowledge_index::resource(document, "Blueprint", name)?;
    let wanted = crate::codex_tools::wanted(spec)?;
    let (mut container, mut refused) = contained(crate::claude_container::select_codex(needed));
    // Core runs these in its own Windows sandbox, whose level is not measured.
    if container.is_some() && wanted.iter().any(|tool| crate::codex_tools::COMMANDS.contains(&tool.as_str())) {
        (container, refused) = (None, Some("codex_container_shell_unmeasured"));
    }
    let blueprint: plugness_types::Name = name.parse().map_err(|_| "codex_blueprint_missing")?;
    let candidate = crate::native_launcher::Candidate {
        request: crate::config_run::Request {
            project_root: request.project_root,
            direct_ir: None,
            bundle_root: request.bundle_root,
            search_directories: request.search_directories,
            host: "codex",
            domain: request.domain,
            blueprint: Some(name),
            brief_file: None,
            golden: None,
            set: &[],
            timeout: std::time::Duration::from_secs(60),
            host_args: &[],
            core_version: env!("CARGO_PKG_VERSION"),
            work: None,
        },
        document: document.clone(),
        snapshot: snapshot.clone(),
        manifest,
        host: crate::host_launcher::Prepared {
            executable: host.executable.clone(),
            executable_sha256: host.executable_sha256.clone(),
            version: host.version.clone(),
            arguments: vec![],
        },
        brief: blueprint.clone(),
        blueprint,
    };
    let seen = crate::codex_native_runtime::qualify(&candidate, container.as_ref())?;
    if !seen.has_tools(&wanted) {
        return Err("codex_qualification_tool_mismatch");
    }
    let row = json!({"version":host.version,"tools":wanted,"container_image":container.as_ref().map(|c|c.image().to_owned()),
        "operating_system_isolation_measured":container.is_some(),"upstream_requests_forwarded":0});
    Ok((row, container.is_some(), refused))
}
/// One readable line for each component of each Blueprint.
pub fn summary(data: &Value) -> String {
    let word = |value: &Value| value.as_str().unwrap_or("none").to_owned();
    let mut lines = vec![format!(
        "host {} {} ({})",
        word(&data["host"]),
        word(&data["observed_version"]),
        if data["version_in_range"] == true { "supported version" } else { "outside the supported versions" }
    )];
    if data["probe_requested"] != true {
        lines.push("  nothing was measured; add --probe".into());
    }
    for row in data["native_inventory"]["blueprints"].as_array().into_iter().flatten() {
        lines.push(format!("  {}", word(&row["blueprint"])));
        if row["measured_levels"].is_object() {
            for (component, label) in LEVELS {
                let (measured, required) =
                    (word(&row["measured_levels"][component]), word(&row["required_levels"][component]));
                let passed = required == "none" || measured >= required;
                let how = match (component, row["mechanism"] == "container") {
                    ("POL", _) => "decided by Plugness",
                    (_, true) => "container",
                    _ => "permission callback only",
                };
                lines.push(format!(
                    "    {label:<7} measured {measured} ({how})   required {required:<4}   {}",
                    if passed { "ok" } else { "FAIL" }
                ));
            }
        } else {
            lines.push(format!("    not measured: {}   FAIL", word(&row["reason"])));
        }
        if let Some(advice) = row["advice"].as_str() {
            lines.push(format!("            hint: {advice}"));
        }
    }
    if let Some(reason) = data["native_inventory"]["reason"].as_str().filter(|_| data["probe_requested"] == true) {
        lines.push(format!("  not measured: {reason}"));
    }
    if let Some(snapshot) = data["native_inventory"]["snapshot"].as_str() {
        lines.push(format!("  config  {snapshot}"));
    }
    lines.join("\n")
}
/// Extension code runs with the rights of Plugness and without a sandbox, so
/// its exact identity is part of every diagnosis.
pub fn extensions(root: &Path) -> Value {
    let Some((document, _)) = configuration(root) else {
        return json!({"status":"unknown","reason":"configuration_unavailable","entries":[]});
    };
    let Ok(report) = crate::extension_code::inspect(
        root,
        &document,
        crate::extension_code::Limits { max_entries: 10000, max_bytes: 64 * 1024 * 1024 },
        |_, bytes| std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0),
    ) else {
        return json!({"status":"failing","reason":"extension_code_unreadable","entries":[]});
    };
    let mut failing = false;
    let entries: Vec<Value> = document["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["kind"] == "Extension")
        .map(|r| {
            let name = r["name"].as_str().unwrap_or_default();
            let pinned = r["spec"]["code_sha256"].as_str();
            let found = report.hashes.get(name).map(|hash| hash.sha256.clone());
            let state = match (&found, pinned) {
                (None, _) => "unreadable",
                (Some(found), Some(pinned)) if pinned.trim_start_matches("sha256:") != found => "code_changed",
                _ => "ok",
            };
            failing |= state != "ok";
            json!({"name":name,"type":r["spec"]["type"],"code_sha256":found,"pinned_sha256":pinned,"state":state,"sandbox":false})
        })
        .collect();
    json!({"status":if failing {"failing"} else {"ok"},"entries":entries})
}
pub fn inspect(request: Request<'_>) -> Output {
    let failure = |reason: &'static str, exit_code| Output {
        exit_code,
        data: json!({"reason":reason}),
        text: reason.into(),
    };
    let manifest = match crate::manifest_load::load(request.bundle_root, request.host) {
        Ok(m) => m,
        Err(_) => return failure("host_manifest_unavailable", 4),
    };
    let executable = match crate::host_executable::find(
        request.host,
        request.search_directories,
        &request.project_root.join(".plugness/generated/bin"),
    ) {
        Ok(p) => p,
        Err(_) => return failure("host_executable_unavailable", 5),
    };
    let version = match crate::host_launcher::observe_version(&executable, request.project_root) {
        Ok(v) => v,
        Err(e) => return failure(e.reason, e.exit_code),
    };
    let in_range = version
        .parse()
        .is_ok_and(|v| manifest.manifest.profile.version_range.contains(&v));
    let native_probe = if request.probe && request.host == "codex" && in_range {
        match crate::host_launcher::executable_digest(&executable) {
            Ok(digest) => crate::codex_doctor_probe::inspect(&crate::host_launcher::Prepared {
                executable: executable.clone(),
                executable_sha256: digest,
                version: version.clone(),
                arguments: vec![],
            }),
            Err(_) => json!({"status":"unavailable","reason":"probe_binary_unreadable"}),
        }
    } else {
        json!({"status":"unavailable","reason":if request.probe {"probe_adapter_unsupported"} else {"probe_not_requested"}})
    };
    let native_inventory = if request.probe && in_range {
        match (
            crate::host_launcher::executable_digest(&executable),
            configuration(request.project_root),
        ) {
            (Ok(digest), Some((document, snapshot))) => qualify(
                &request,
                &crate::host_launcher::Prepared {
                    executable: executable.clone(),
                    executable_sha256: digest,
                    version: version.clone(),
                    arguments: vec![],
                },
                &document,
                &snapshot,
            ),
            _ => json!({"status":"unavailable","reason":"configuration_unavailable"}),
        }
    } else {
        json!({"status":"unavailable","reason":"inventory_adapter_not_selected"})
    };
    let profile = &manifest.manifest.profile;
    let blueprints: Vec<&Value> =
        native_inventory["blueprints"].as_array().into_iter().flatten().collect();
    let complete = !blueprints.is_empty()
        && blueprints.iter().all(|row| row["measured_levels"].is_object());
    let passed = native_inventory["status"] == "qualified";
    // The weakest Blueprint speaks for the host.
    let weakest = |component: &str, field: &str, low: bool| {
        let all = blueprints.iter().filter_map(|row| row[field][component].as_str());
        if low { all.min() } else { all.max() }.map(str::to_owned)
    };
    let rows:Vec<_> = profile.achievable.iter().map(|(component,level)| {
        let mechanisms = profile.mechanisms.as_ref().and_then(|m|m.get(component)).cloned().unwrap_or_default();
        let measured = complete.then(|| weakest(component, "measured_levels", true)).flatten();
        let below = blueprints.iter().any(|row| {
            row["required_levels"][component].as_str().is_some_and(|required| row["measured_levels"][component].as_str().is_none_or(|l| l < required))
        });
        let used = |name: &str| blueprints.iter().any(|row| row["mechanism"] == name);
        json!({"component":component,"declared_level":format!("{level:?}"),"measured_level":measured,
            "required_level":weakest(component, "required_levels", false),
            "status":if measured.is_some() && !below {"passing"} else {"failing"},"mechanisms":mechanisms.into_iter().map(|name|
                if complete && used(&name) {json!({"mechanism":name,"state":"measured"})}
                else {json!({"mechanism":name,"state":"declared_only","reason":if request.probe {"not_used_by_this_configuration"} else {"probe_not_requested"}})}).collect::<Vec<_>>()})
    }).collect();
    let diagnostics = if complete && passed {
        json!([])
    } else if complete {
        json!([{"code":"PLG7010","reason":"required_host_level_unavailable"}])
    } else {
        json!([{"code":"PLG7010","reason":"trusted_probe_adapter_unavailable"}])
    };
    let data = json!({"host":request.host,"executable":executable,"observed_version":version,
        "version_in_range":in_range,"manifest_version":profile.manifest_version,"manifest_sha256":manifest.sha256.as_str(),
        "native_probe":native_probe,"native_inventory":native_inventory,"probe_requested":request.probe,"model_requests_issued":0,"network_observation":"unavailable","components":rows,
        "diagnostics":diagnostics,
        "unmanaged_session_scan":{"status":"unavailable","reason":"host_session_discovery_adapter_unavailable"},
        "residual_risk":[{"risk":"self_approval","reason":"operator_boundary_not_measured"}]});
    let text = summary(&data);
    Output { exit_code: if !in_range { 5 } else if passed { 0 } else { 4 }, data, text }
}

/// Session discovery adapters supply exact host-native identifiers; matching
/// requires an attach record for that host and identifier. This is detection,
/// never a claim that unwrapped sessions have been prevented.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SessionIdentity {
    pub host: String,
    pub native_id: String,
}

/// Read explicitly discovered session files using the versioned adapter's JSON
/// pointer. No hard-coded vendor directory or guessed session schema is used.
/// JSONL adapters may supply files whose first record contains session identity.
pub fn observe_session_files(
    root: &Path,
    host: &str,
    files: &[plugness_types::ProjectPath],
    id_pointer: &str,
) -> Result<BTreeSet<SessionIdentity>, &'static str> {
    if !["claude", "codex"].contains(&host) || !id_pointer.starts_with('/') || files.len() > 10_000
    {
        return Err("session_discovery_invalid");
    }
    let mut observed = BTreeSet::new();
    for path in files {
        let (record, bytes) = crate::source_reader::read_bytes(root, path, 1024 * 1024)
            .map_err(|_| "session_file_unreadable")?;
        if record.before.size != record.after.size
            || record.before.mtime_ms != record.after.mtime_ms
        {
            return Err("session_file_changed");
        }
        let bytes = bytes
            .split(|b| *b == b'\n')
            .next()
            .ok_or("session_file_empty")?;
        let value =
            plugness_ir::document::parse_unique_json(bytes).map_err(|_| "session_file_invalid")?;
        let id = value
            .pointer(id_pointer)
            .and_then(Value::as_str)
            .filter(|id| {
                !id.is_empty()
                    && id.len() <= 128
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
            })
            .ok_or("session_identity_invalid")?;
        observed.insert(SessionIdentity {
            host: host.into(),
            native_id: id.into(),
        });
    }
    Ok(observed)
}

pub fn record_unmanaged(
    store: &mut crate::sqlite_store::Store,
    domain: &plugness_types::DomainId,
    session: &SessionIdentity,
    clock: i64,
) -> Result<Value, crate::sqlite_store::Error> {
    store.append_event_with_secrets(domain,plugness_ir::trail_record::Event {
        kind:"unmanaged_session".into(),time:clock,session:None,task:None,attempt:None,
        actor:"plugness".into(),live_revision:0,
        payload:json!({"host":session.host,"native_session":session.native_id,"guarantee":"detection"}),
    },&[],crate::trail_store::PayloadStorage::Full)
}
pub fn unmanaged_sessions(
    observed: impl IntoIterator<Item = SessionIdentity>,
    attached: &BTreeSet<SessionIdentity>,
) -> Vec<Value> {
    observed.into_iter().collect::<BTreeSet<_>>().difference(attached)
        .map(|s| json!({"host":s.host,"session":s.native_id,"status":"unmanaged_session","guarantee":"detection"})).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_manifests_are_parseable_declarations_without_measured_claims() {
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for host in ["claude", "codex"] {
            let loaded = crate::manifest_load::load(&bundle, host).unwrap();
            assert!(loaded.manifest.profile.class_support.is_none());
            // Normative authoring vocabulary is a declaration; class support
            // and driver-loaded inventory remain independently unmeasured.
            assert!(
                loaded
                    .manifest
                    .profile
                    .tools
                    .iter()
                    .any(|tool| tool == "Read")
            );
            assert!(
                loaded
                    .manifest
                    .inspect_parsed_launcher_arguments(&[])
                    .unwrap()
                    .is_some()
            );
            assert!(
                loaded
                    .manifest
                    .inspect_parsed_launcher_arguments(&["--model".into(), "override".into()])
                    .unwrap()
                    .unwrap()
                    .overrides
                    .len()
                    == 1
            );
        }
    }
    #[test]
    fn native_session_file_without_attachment_is_detected() {
        let root = std::env::temp_dir().join(format!("plugness-unmanaged-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        std::fs::write(
            root.join("session.jsonl"),
            b"{\"fixture\":{\"id\":\"native-123\"}}\n{\"event\":\"turn\"}\n",
        )
        .unwrap();
        let observed = observe_session_files(
            &root,
            "codex",
            &["session.jsonl".parse().unwrap()],
            "/fixture/id",
        )
        .unwrap();
        let report = unmanaged_sessions(observed.clone(), &BTreeSet::new());
        assert_eq!(report[0]["session"], "native-123");
        assert!(unmanaged_sessions(observed.clone(), &observed).is_empty());
        assert!(
            observe_session_files(
                &root,
                "codex",
                &["session.jsonl".parse().unwrap()],
                "/guessed/id"
            )
            .is_err()
        );
    }
    #[test]
    fn attachment_is_host_specific_and_duplicates_are_collapsed() {
        let codex = SessionIdentity {
            host: "codex".into(),
            native_id: "native-1".into(),
        };
        let claude = SessionIdentity {
            host: "claude".into(),
            native_id: "native-1".into(),
        };
        let found = unmanaged_sessions(
            [codex.clone(), codex.clone(), claude.clone()],
            &BTreeSet::from([claude]),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["host"], "codex");
        assert_eq!(found[0]["guarantee"], "detection");
    }
}
