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
    let native_inventory=if request.probe&&request.host=="claude"&&in_range {
        match (crate::host_launcher::executable_digest(&executable),crate::active_reference::read(request.project_root)) {
            (Ok(hash),Ok(Some(snapshot)))=>{
                let host=crate::host_launcher::Prepared{executable:executable.clone(),executable_sha256:hash,version:version.clone(),arguments:vec![]};
                match crate::claude_inventory::observe(&host,&manifest,&snapshot,&request.project_root.join(".plugness/state/check-sandboxes"),std::time::Duration::from_secs(10)){
                    Ok(observed)=>observed.report(),Err(reason)=>json!({"status":"unavailable","reason":reason,"approval_measured":false})
                }
            },_=>json!({"status":"unavailable","reason":"inventory_bound_snapshot_unavailable","approval_measured":false})
        }
    }else{json!({"status":"unavailable","reason":"inventory_adapter_not_selected"})};
    let profile = &manifest.manifest.profile;
    let rows:Vec<_> = profile.achievable.iter().map(|(component,level)| {
        let mechanisms = profile.mechanisms.as_ref().and_then(|m|m.get(component)).cloned().unwrap_or_default();
        json!({"component":component,"declared_level":format!("{level:?}"),"measured_level":null,
            "status":"failing","mechanisms":mechanisms.into_iter().map(|name|json!({"mechanism":name,"state":"declared_only","reason":"trusted_probe_adapter_unavailable"})).collect::<Vec<_>>()})
    }).collect();
    Output {exit_code:if in_range {4} else {5},data:json!({"host":request.host,"executable":executable,"observed_version":version,
        "version_in_range":in_range,"manifest_version":profile.manifest_version,"manifest_sha256":manifest.sha256.as_str(),
        "native_probe":native_probe,"native_inventory":native_inventory,"probe_requested":request.probe,"model_requests_issued":0,"network_observation":"unavailable","components":rows,
        "diagnostics":[{"code":"PLG7010","reason":"trusted_probe_adapter_unavailable"}],
        "unmanaged_session_scan":{"status":"unavailable","reason":"host_session_discovery_adapter_unavailable"},
        "residual_risk":[{"risk":"self_approval","reason":"operator_boundary_not_measured"}]}),
        text:"Host version observed; enforcement controls remain unavailable until trusted probes pass.".into()}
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
