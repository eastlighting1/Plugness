//! Golden and conversion operations over checked IR and locked frontend binaries.
use crate::{
    cli_failure::Failure, config_load, config_publish, frontend_discovery, frontend_launch,
    frontend_lock::Lock, frontend_process::Process, golden_image,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
pub struct Context<'a> {
    pub root: &'a Path,
    pub bundle: &'a Path,
    pub directories: &'a [PathBuf],
}
pub enum Operation {
    Freeze { out: Option<String> },
    Verify { id: String },
    Convert { frontend: String, out: String },
    Diff { left: String, right: String },
}
pub struct Report {
    pub diagnostics: Vec<Value>,
    pub exit_code: u8,
    pub data: Value,
}
fn fail(exit_code: u8, reason: &'static str) -> Failure {
    Failure {
        exit_code,
        reason,
        diagnostics: vec![],
        details: json!({}),
    }
}
fn classify(_: &str, b: &[u8]) -> bool {
    std::str::from_utf8(b).is_ok() && !b.contains(&0)
}
pub(crate) fn checked(
    context: &Context<'_>,
    root: &Path,
    explicit: Option<&str>,
) -> Result<Box<config_publish::Checked>, Failure> {
    let (tools, extractors) = crate::manifest_load::authoring(context.bundle)
        .ok()
        .flatten()
        .ok_or_else(|| fail(3, "host_manifest_unavailable"))?;
    match config_publish::check(
        config_load::Request {
            project_root: root,
            source: config_load::Source::Frontend {
                explicit,
                lock_path: &context.bundle.join("frontends.lock"),
                search_directories: context.directories,
                reproduce: false,
            },
            core_version: env!("CARGO_PKG_VERSION"),
            compile_options: json!({}),
            limits: Default::default(),
            max_source_bytes: plugness_ir::document::MAX_IR_BYTES as u64,
        },
        &tools,
        &Default::default(),
        Some(&extractors),
        crate::extension_code::Limits {
            max_entries: 10000,
            max_bytes: 64 * 1024 * 1024,
        },
        classify,
    )
    .map_err(|e| crate::cli_failure::from_error(&e, explicit.unwrap_or("frontend")))?
    {
        config_publish::Check::Ready(value) => Ok(value),
        config_publish::Check::Rejected(report) | config_publish::Check::Pending(report) => {
            Err(Failure {
                exit_code: 3,
                reason: "configuration_not_accepted",
                diagnostics: report
                    .configuration
                    .frontend_diagnostics
                    .into_iter()
                    .chain(report.configuration.diagnostics.iter().map(|d| d.to_json()))
                    .collect(),
                details: json!({"pending_rules":report.configuration.pending_rule_ids}),
            })
        }
    }
}
fn process(context: &Context<'_>, name: &str) -> Result<Process, Failure> {
    let platform =
        frontend_launch::platform().map_err(|_| fail(1, "frontend_platform_unsupported"))?;
    let lock = Lock::load(&context.bundle.join("frontends.lock"))
        .map_err(|_| fail(3, "frontend_lock_unavailable"))?;
    let installed =
        frontend_discovery::installed_for(&lock, platform, context.directories, Some(name))
            .map_err(|_| fail(3, "frontend_inventory_unavailable"))?;
    // Export consumes IR: the destination entry file does not exist yet.
    // Select the locked installation, then verify identity and handshake.
    if installed.len() != 1 {
        return Err(fail(3, "frontend_selection_invalid"));
    }
    let selected = &installed[0];
    let mut process = Process::spawn(
        selected.entry,
        &selected.executable,
        context.root,
        Default::default(),
    )
    .map_err(|e| process_error(name, "handshake", &e))?;
    process
        .handshake(env!("CARGO_PKG_VERSION"))
        .map_err(|e| process_error(name, "handshake", &e))?;
    Ok(process)
}
fn process_error(name: &str, method: &str, e: &crate::frontend_process::Error) -> Failure {
    let contract = match e {
        crate::frontend_process::Error::ResultProtocol(reason) => Some(*reason),
        _ => None,
    };
    let e = crate::frontend_diagnostic::operation(name, method, e, None);
    Failure {
        exit_code: e.exit_code,
        reason: e.reason,
        diagnostics: vec![e.diagnostic.to_json()],
        details: json!({"cleanup_failed":e.cleanup_failed,"contract":contract}),
    }
}
fn local_path(value: &str) -> Result<plugness_types::ProjectPath, Failure> {
    value
        .parse()
        .map_err(|_| fail(2, "destination_must_be_project_relative"))
}
pub fn image(context: &Context<'_>, id: &str) -> Result<golden_image::Image, Failure> {
    let named = format!("sha256:{id}");
    let id = if id.parse::<plugness_types::Sha256>().is_ok() { named.as_str() } else { id };
    let (path, expected) = if let Some(hash) = id.strip_prefix("sha256:") {
        hash.parse::<plugness_types::Sha256>()
            .map_err(|_| fail(2, "invalid_golden_id"))?;
        (format!(".plugness/golden/{hash}.json"), Some(id))
    } else {
        (id.to_owned(), None)
    };
    let path = local_path(&path)?;
    let bytes = crate::apply_backup::observe(context.root, &path, golden_image::MAX_BYTES as u64)
        .map_err(|_| fail(3, "golden_read_failed"))?
        .ok_or_else(|| fail(1, "golden_not_found"))?;
    let image = golden_image::read(&bytes).map_err(|error| {
        let mut failure=fail(3,"golden_integrity_failed");
        let missing=match error{golden_image::Error::Invalid(reason)=>reason,_=>"unreadable_content"};
        failure.diagnostics.push(plugness_ir::diagnostic::Diagnostic::from_catalog("PLG-8202","core",&std::collections::BTreeMap::from([("id",id),("missing",missing)])).unwrap().to_json());failure
    })?;
    if expected.is_some_and(|e| e != image.id) {
        return Err(fail(3, "golden_identity_mismatch"));
    }
    Ok(image)
}
pub fn run(context: Context<'_>, operation: Operation) -> Result<Report, Failure> {
    let root = context
        .root
        .canonicalize()
        .map_err(|_| fail(3, "project_root_unavailable"))?;
    let bundle = context
        .bundle
        .canonicalize()
        .map_err(|_| fail(3, "installation_directory_unavailable"))?;
    let context = Context {
        root: &root,
        bundle: &bundle,
        directories: context.directories,
    };
    if let Operation::Diff { left, right } = &operation {
        let a = diff_document(&context, left)?;
        let b = diff_document(&context, right)?;
        let changes = diff_resources(&a, &b);
        return Ok(Report {
            diagnostics: vec![],
            exit_code: 0,
            data: json!({"changes":changes,"equal":changes.is_empty()}),
        });
    }
    let source = checked(&context, context.root, None)?;
    match operation {
        Operation::Verify { id } => {
            let image = image(&context, &id)?;
            source
                .recheck(classify)
                .map_err(|_| fail(3, "source_changed"))?;
            let equal = golden_image::verify(&image, source.document())
                .map_err(|_| fail(3, "golden_verification_failed"))?;
            Ok(Report {
                diagnostics: if equal {vec![]} else {vec![plugness_ir::diagnostic::Diagnostic::from_catalog("PLG-8201","core",&std::collections::BTreeMap::from([("id",image.id.as_str())])).unwrap().to_json()]},
                exit_code: if equal { 0 } else { 10 },
                data: json!({"golden_id":image.id,"equal":equal,"snapshot_id":format!("sha256:{}",source.digest().as_str())}),
            })
        }
        Operation::Convert { frontend, out } => {
            let out = local_path(&out)?;
            if out.as_str() == "." {
                return Err(fail(1, "conversion_output_not_empty"));
            }
            let mut process = process(&context, &frontend)?;
            let exported = process.file_operation(
                crate::frontend_files::Operation::Export,
                json!({"ir":source.document()}),
            );
            let shutdown = process.shutdown();
            let files = exported.map_err(|e| process_error(&frontend, "export", &e))?;
            shutdown.map_err(|e| process_error(&frontend, "shutdown", &e))?;
            source
                .recheck(classify)
                .map_err(|_| fail(3, "source_changed"))?;
            let destination = crate::apply_backup::parents(context.root, out.as_str(), true)
                .map_err(|_| fail(3, "conversion_output_unsafe"))?;
            let report = crate::config_convert::publish_and_verify(
                source.document(),
                &destination,
                &files,
                golden_image::MAX_BYTES as u64,
                |root| {
                    let result = checked(&context, root, Some(&frontend))
                        .map_err(|e| e.reason.to_owned())?;
                    result
                        .recheck(classify)
                        .map_err(|_| "converted_source_changed".to_owned())?;
                    Ok(result.document().clone())
                },
            )
            .map_err(|e| match e {
                crate::config_convert::Error::NonemptyOutput => {
                    fail(1, "conversion_output_not_empty")
                }
                _ => fail(3, "conversion_roundtrip_failed"),
            })?;
            Ok(Report {
                diagnostics: vec![],
                exit_code: 0,
                data: json!({"snapshot_id":report.snapshot_id,"roundtrip_verified":report.roundtrip_verified,"files":report.files}),
            })
        }
        Operation::Freeze { out } => {
            let pack_lock_path = local_path(".plugness/packs.lock")?;
            let pack_lock_bytes = crate::apply_backup::observe(
                context.root,
                &pack_lock_path,
                golden_image::MAX_BYTES as u64,
            )
            .map_err(|_| fail(3, "pack_lock_unavailable"))?;
            let name = source.document()["frontend"]["name"]
                .as_str()
                .ok_or_else(|| fail(3, "frontend_identity_invalid"))?;
            let mut process = process(&context, name)?;
            let gathered = (|| {
                let mut packs = Vec::new();
                let mut entries = Vec::new();
                for input in source.document()["inputs"]
                    .as_array()
                    .ok_or_else(|| fail(3, "invalid_inputs"))?
                {
                    let Some(reference) = input["path"]
                        .as_str()
                        .and_then(|p| p.strip_prefix("plugness:pack/"))
                    else {
                        continue;
                    };
                    let (name, version) = reference
                        .rsplit_once('@')
                        .ok_or_else(|| fail(3, "invalid_pack_input"))?;
                    let version = version
                        .parse::<u64>()
                        .map_err(|_| fail(3, "invalid_pack_input"))?;
                    let shown = process
                        .inspect_operation(
                            crate::frontend_inspect::Operation::PacksShow,
                            json!({"name":name,"version":version}),
                        )
                        .map_err(|e| process_error(name, "packs.show", &e))?;
                    if source.document()["frontend"]["name"] == "onto" {
                        let content = shown["files"]
                            .as_array()
                            .and_then(|files| files.iter().find(|f| f["path"] == "profile.ttl"))
                            .and_then(|f| f["content"].as_str())
                            .ok_or_else(|| fail(3, "profile_content_missing"))?;
                        packs.push(json!({"format":"ontology-profile","name":name,"version":version,"content":content}));
                    } else {
                        let metadata = shown["files"]
                            .as_array()
                            .and_then(|files| files.iter().find(|f| f["path"] == "pack.meta.yaml"))
                            .and_then(|f| f["content"].as_str())
                            .ok_or_else(|| fail(3, "pack_metadata_missing"))?;
                        let metadata = crate::manifest_yaml::decode(metadata.as_bytes())
                            .map_err(|_| fail(3, "pack_metadata_invalid"))?;
                        packs.push(json!({"name":name,"version":version,"scope":metadata["scope"],"uses":metadata.get("uses").cloned().unwrap_or(json!([])),"files":shown["files"]}));
                    }
                    entries.push(
                        json!({"name":name,"version":version,"contentSha256":input["sha256"]}),
                    );
                }
                let lock = match &pack_lock_bytes {
                    Some(bytes) => crate::manifest_yaml::decode(bytes)
                        .map_err(|_| fail(3, "pack_lock_invalid"))?,
                    None if entries.is_empty() => json!({"lockVersion":1,"packs":[]}),
                    None => return Err(fail(3, "pack_lock_required")),
                };
                Ok::<_, Failure>((packs, lock))
            })();
            let shutdown = process.shutdown();
            let (packs, packs_lock) = gathered?;
            shutdown.map_err(|e| process_error(name, "shutdown", &e))?;
            let bytes = crate::apply_backup::observe(
                context.bundle,
                &"frontends.lock".parse().unwrap(),
                golden_image::MAX_BYTES as u64,
            )
            .map_err(|_| fail(3, "frontend_lock_unavailable"))?
            .ok_or_else(|| fail(3, "frontend_lock_unavailable"))?;
            let frontends = if bytes.as_slice() == crate::frontend_lock::SPLIT_LOCK {
                Lock::load(&context.bundle.join("frontends.lock"))
                    .map_err(|_| fail(3, "frontend_lock_invalid"))?
                    .snapshot()
            } else {
                plugness_ir::document::parse(&bytes)
                    .map_err(|_| fail(3, "frontend_lock_invalid"))?
            };
            let mut versions = Vec::new();
            for host in ["claude", "codex"] {
                let loaded = crate::manifest_load::load(context.bundle, host)
                    .map_err(|_| fail(3, "host_manifest_unavailable"))?;
                versions.push(format!(
                    "{host}:{}",
                    loaded.manifest.profile.manifest_version
                ));
            }
            let image = golden_image::build(
                source.document().clone(),
                packs_lock,
                frontends,
                versions.join(";"),
                packs,
            )
            .map_err(|_| fail(3, "golden_build_failed"))?;
            source
                .recheck(classify)
                .map_err(|_| fail(3, "source_changed"))?;
            if crate::apply_backup::observe(
                context.root,
                &pack_lock_path,
                golden_image::MAX_BYTES as u64,
            )
            .map_err(|_| fail(3, "pack_lock_unavailable"))?
                != pack_lock_bytes
            {
                return Err(fail(3, "pack_lock_changed"));
            }
            let path = if let Some(out) = out {
                let out = local_path(&out)?;
                let parent = crate::apply_backup::parents(context.root, out.as_str(), true)
                    .map_err(|_| fail(3, "golden_destination_unsafe"))?;
                let path = parent.join(format!("{}.json", image.id.trim_start_matches("sha256:")));
                crate::atomic_file::write_immutable(&path, &image.bytes)
                    .map_err(|_| fail(3, "golden_publish_failed"))?;
                path
            } else {
                golden_image::publish(context.root, &image)
                    .map_err(|_| fail(3, "golden_publish_failed"))?
            };
            Ok(Report {
                diagnostics: vec![],
                exit_code: 0,
                data: json!({"golden_id":image.id,"snapshot_id":image.value["snapshotId"],"path":path.strip_prefix(context.root).ok().map(|p|p.to_string_lossy().replace('\\',"/"))}),
            })
        }
        Operation::Diff { .. } => unreachable!(),
    }
}
fn diff_document(context: &Context<'_>, input: &str) -> Result<Value, Failure> {
    match image(context, input) {
        Ok(image) => return Ok(image.value["ir"].clone()),
        Err(error)
            if error.reason == "golden_not_found"
                && input
                    .trim_start_matches("sha256:")
                    .parse::<plugness_types::Sha256>()
                    .is_ok() => {}
        Err(error) => return Err(error),
    }
    let hash = input.trim_start_matches("sha256:");
    let read = |suffix: &str| -> Result<Vec<u8>, Failure> {
        let path = local_path(&format!(".plugness/state/snapshots/{hash}.{suffix}"))?;
        crate::apply_backup::observe(context.root, &path, golden_image::MAX_BYTES as u64)
            .map_err(|_| fail(3, "snapshot_read_failed"))?
            .ok_or_else(|| fail(1, "snapshot_not_found"))
    };
    plugness_ir::snapshot::restore_with_sidecar(&read("json")?, &read("origin.json")?, hash)
        .map_err(|_| fail(3, "snapshot_integrity_failed"))
}
/// `{kind, name, key_path, change, before, after}` of each difference. Where a
/// value was written (`origin`) is not a difference.
fn diff_resources(a: &Value, b: &Value) -> Vec<Value> {
    let index = |document: &Value| -> BTreeMap<(String, String), Value> {
        document["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|resource| {
                let part = |key: &str| resource[key].as_str().unwrap_or_default().to_owned();
                ((part("kind"), part("name")), resource["spec"].clone())
            })
            .collect()
    };
    let (a, b) = (index(a), index(b));
    let mut changes = Vec::new();
    for id in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        diff_values(id, "spec", a.get(id), b.get(id), &mut changes);
    }
    changes
}
fn diff_values(
    id: &(String, String),
    path: &str,
    a: Option<&Value>,
    b: Option<&Value>,
    out: &mut Vec<Value>,
) {
    if a == b {
        return;
    }
    if let (Some(Value::Object(a)), Some(Value::Object(b))) = (a, b) {
        for key in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
            diff_values(id, &format!("{path}.{key}"), a.get(key), b.get(key), out);
        }
        return;
    }
    let change = match (a, b) {
        (None, _) => "added",
        (_, None) => "removed",
        _ => "changed",
    };
    out.push(json!({"kind":id.0,"name":id.1,"key_path":path,"change":change,"before":a,"after":b}));
}
#[cfg(test)]
mod diff_tests {
    use super::*;
    #[test]
    fn a_difference_names_the_resource_and_the_field() {
        let a = json!({"resources":[
            {"kind":"Policy","name":"p","origin":{"x":1},"spec":{"rules":[1]}},
            {"kind":"Project","name":"demo","origin":{"x":1},"spec":{"classes":{"standard":{"max_turns":20}}}}]});
        let b = json!({"resources":[
            {"kind":"Project","name":"demo","origin":{"x":2},"spec":{"classes":{"standard":{"max_turns":17}},"default_domain":"ops"}}]});
        assert_eq!(
            diff_resources(&a, &b),
            [
                json!({"kind":"Policy","name":"p","key_path":"spec","change":"removed","before":{"rules":[1]},"after":null}),
                json!({"kind":"Project","name":"demo","key_path":"spec.classes.standard.max_turns","change":"changed","before":20,"after":17}),
                json!({"kind":"Project","name":"demo","key_path":"spec.default_domain","change":"added","before":null,"after":"ops"}),
            ]
        );
        assert!(diff_resources(&a, &a).is_empty());
    }
}
