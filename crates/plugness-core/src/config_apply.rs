//! `plugness plan` and `plugness apply`. A plan never writes. An apply measures
//! the host like a run does; only that fresh evidence authorizes the writes.
pub use crate::config_ready::execute_ready;
use crate::{
    clock::Clock,
    config_plan::{Output, Request},
    config_ready::failure,
};
use plugness_types::{Level, Sha256};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write as _};

pub struct Options {
    pub confirmed: bool,
    pub dry_run: bool,
}
/// An accepted configuration and the Blueprints that this host runs.
struct Accepted {
    document: Value,
    digest: Sha256,
    names: Vec<String>,
}
fn classify(_: &str, bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0)
}
fn accepted(request: &Request<'_>) -> Result<Accepted, Output> {
    let manifest = crate::manifest_load::load(request.bundle_root, request.host)
        .map_err(|error| crate::config_plan::manifest_error(error, request.host))?;
    let checked = crate::config_publish::check(
        crate::config_load::Request {
            project_root: request.project_root,
            source: crate::config_load::Source::Frontend {
                explicit: None,
                lock_path: &request.bundle_root.join("frontends.lock"),
                search_directories: request.search_directories,
                reproduce: false,
            },
            core_version: request.core_version,
            compile_options: json!({"selector":{"domain":request.domain,"blueprint":request.blueprint},"args":{"set":request.set}}),
            limits: Default::default(),
            max_source_bytes: plugness_ir::document::MAX_IR_BYTES as u64,
        }
        .with_ir(request.direct_ir),
        &manifest.manifest.profile.tools,
        &Default::default(),
        Some(&manifest.manifest.extractors),
        crate::extension_code::Limits {
            max_entries: 10000,
            max_bytes: 64 * 1024 * 1024,
        },
        classify,
    )
    .map_err(|error| {
        let error = crate::cli_failure::from_error(&error, "frontend");
        Output {
            exit_code: error.exit_code,
            data: json!({"reason":error.reason,"details":error.details}),
            diagnostics: error.diagnostics,
            text: error.reason.into(),
        }
    })?;
    let checked = match checked {
        crate::config_publish::Check::Ready(checked) => checked,
        crate::config_publish::Check::Rejected(report)
        | crate::config_publish::Check::Pending(report) => {
            return Err(Output {
                exit_code: 3,
                data: json!({"reason":"configuration_not_accepted","pending_rules":report.configuration.pending_rule_ids}),
                diagnostics: report
                    .configuration
                    .frontend_diagnostics
                    .into_iter()
                    .chain(report.configuration.diagnostics.iter().map(|d| d.to_json()))
                    .collect(),
                text: "The configuration was not accepted.".into(),
            });
        }
    };
    let document = checked.document().clone();
    let all: Vec<String> = document["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["kind"] == "Blueprint")
        .filter_map(|r| r["name"].as_str().map(str::to_owned))
        .collect();
    let names: Vec<String> = match request.blueprint {
        Some(name) => all.into_iter().filter(|n| n == name).collect(),
        None => {
            // A model of the other vendor runs here only by explicit choice.
            let own: Vec<String> = all
                .iter()
                .filter(|name| {
                    crate::host_select::for_blueprint(&document, name)
                        .is_none_or(|host| host == request.host)
                })
                .cloned()
                .collect();
            if own.is_empty() { all } else { own }
        }
    };
    if names.is_empty() {
        return Err(failure("blueprint_not_found"));
    }
    Ok(Accepted {
        document,
        digest: checked.digest().clone(),
        names,
    })
}
fn required(document: &Value, name: &str) -> Result<BTreeMap<String, Level>, Output> {
    Ok(plugness_ir::capability::required_levels(document, name)
        .map_err(|_| failure("native_required_levels_invalid"))?
        .into_iter()
        .filter_map(|(component, level)| level.map(|level| (component.to_owned(), level)))
        .collect())
}
/// The best level that this host can reach for a Blueprint, and by what means.
/// `declared` is the host manifest's own limit; no mechanism counts above it.
fn achievable(
    host: &str,
    declared: &BTreeMap<String, Level>,
    document: &Value,
    name: &str,
) -> Result<[(&'static str, Level, &'static str); 3], &'static str> {
    let spec = crate::knowledge_index::resource(document, "Blueprint", name)?;
    let contained = if host == "claude" {
        crate::claude_launch::Profile::select(document, name)?;
        true
    } else {
        // Core runs these in its own Windows sandbox, whose level is not measured.
        !crate::codex_tools::wanted(spec)?
            .iter()
            .any(|tool| crate::codex_tools::COMMANDS.contains(&tool.as_str()))
    };
    let process = if contained {
        (Level::L3, "container")
    } else {
        (Level::L1, "host settings")
    };
    Ok([
        ("FNC", process.0, process.1),
        ("EGR", process.0, process.1),
        ("POL", Level::L2, "decided by Plugness"),
    ]
    .map(|(component, level, mode)| match declared.get(component) {
        Some(limit) if *limit < level => (component, *limit, "limit of the host manifest"),
        _ => (component, level, mode),
    }))
}
fn files_text(files: &Value) -> String {
    let mut out = String::new();
    for file in files.as_array().into_iter().flatten() {
        let word = |key: &str| file[key].as_str().unwrap_or("-").to_owned();
        let _ = writeln!(out, "  {:<9}  {}", word("action"), word("path"));
    }
    out
}
/// Nothing is measured and nothing is written.
pub fn plan(request: Request<'_>) -> Output {
    let found = match accepted(&request) {
        Ok(found) => found,
        Err(output) => return output,
    };
    assess(request, &found)
}
fn assess(request: Request<'_>, found: &Accepted) -> Output {
    let mut rows = Vec::new();
    let mut below = Vec::new();
    let mut text = format!(
        "Snapshot  sha256:{}\nHost      {}\n",
        found.digest.as_str(),
        request.host
    );
    let mut output = crate::config_plan::inspect(Request { blueprint: Some(&found.names[0]), ..request });
    if !output.data["inspection"].is_object() {
        return output;
    }
    let declared = match crate::manifest_load::load(request.bundle_root, request.host) {
        Ok(loaded) => loaded.manifest.profile.achievable,
        Err(error) => return crate::config_plan::manifest_error(error, request.host),
    };
    for name in &found.names {
        let levels = match required(&found.document, name) {
            Ok(levels) => levels,
            Err(output) => return output,
        };
        let reach = match achievable(request.host, &declared, &found.document, name) {
            Ok(reach) => reach,
            Err(reason) => {
                let mut output = failure(reason);
                output.data["blueprint"] = json!(name);
                output.text = format!("Blueprint {name} cannot run on {}: {reason}", request.host);
                return output;
            }
        };
        let _ = writeln!(text, "\n{name}");
        for (component, level, mode) in reach {
            let label = match component {
                "EGR" => "egress",
                "FNC" => "fence",
                _ => "policy",
            };
            let needed = levels.get(component).copied();
            let enough = needed.is_none_or(|needed| needed <= level);
            if !enough {
                below.push(format!("{name}: {label} {level:?} < {:?}", needed.unwrap_or(level)));
            }
            let shown = needed.map_or("none".into(), |needed| format!("{needed:?}"));
            rows.push(json!({"blueprint":name,"component":component,"required":needed.map(|l|format!("{l:?}")),
                "achievable":format!("{level:?}"),"mode":mode,"status":if enough {"ok"} else {"below_required"}}));
            let _ = writeln!(
                text,
                "  {label:<7} required {shown:<4}  achievable {level:?} ({mode})  {}",
                if enough { "ok" } else { "FAIL" }
            );
        }
        let tools: Vec<_> = output.data["inspection"]["tool_inventory"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["blueprint"] == name.as_str())
            .flat_map(|row| row["grants"].as_array().cloned().unwrap_or_default())
            .filter_map(|grant| grant["tool"].as_str().map(str::to_owned))
            .collect();
        if !tools.is_empty() {
            let _ = writeln!(text, "  Plugness tools  {}", tools.join(", "));
        }
    }
    let files = match proposal(&request, found) {
        Ok(files) => files,
        Err(output) => return output,
    };
    let _ = write!(text, "\nFiles that apply writes:\n{}", files_text(&files));
    output.data["snapshot_id"] = json!(format!("sha256:{}", found.digest.as_str()));
    output.data["host"] = json!(request.host);
    output.data["components"] = json!(rows);
    output.data["files"] = files;
    let mut program = None;
    let mut secrets = Vec::new();
    for name in &found.names {
        program = program.or_else(|| {
            crate::connector_gateway::missing_program(request.project_root, &found.document, name)
        });
    }
    let unready = crate::external_backend::ready(request.project_root, &found.document).err();
    if let Some(message) = &unready {
        let _ = writeln!(text, "\nA run cannot start yet: {message}");
    }
    // An adapter that is not admitted yet cannot say which secrets it knows.
    let external = crate::external_backend::project(&found.document)
        .is_some_and(|project| project["backends"]["secret"].get("extension").is_some());
    if unready.is_none() || !external {
        for name in &found.names {
            for (secret, connector) in
                crate::credential_broker::unknown(request.project_root, &found.document, name)
            {
                secrets.push(format!("{name}: secret://{secret} of connector {connector}"));
                output.diagnostics.push(unknown_secret(found, name, &connector, &secret));
            }
        }
    }
    let rejected = output.data["reason"] == "host_capability_rejected";
    if rejected && below.is_empty() {
        let codes: Vec<_> = output
            .diagnostics
            .iter()
            .filter(|item| item["severity"] == "error")
            .filter_map(|item| item["code"].as_str())
            .collect();
        output.exit_code = 4;
        let _ = write!(text, "Result: this host cannot run the configuration: {}", codes.join(", "));
    } else if !below.is_empty() {
        output.exit_code = 4;
        output.data["reason"] = json!("required_level_not_achievable");
        output.data["code"] = json!("PLG-7001");
        let _ = write!(text, "Result: PLG-7001 not achievable on this host: {}", below.join("; "));
    } else if !secrets.is_empty() {
        output.exit_code = 3;
        output.data["reason"] = json!("secret_unknown");
        output.data["code"] = json!("PLG-4006");
        let _ = write!(
            text,
            "Result: PLG-4006 the secret store does not know: {}",
            secrets.join("; ")
        );
    } else if let Some(message) = program {
        output.exit_code = 4;
        output.data["reason"] = json!("connector_program_missing");
        output.data["message"] = json!(message);
        let _ = write!(text, "Result: {message}");
    } else {
        output.exit_code = 0;
        output.data["reason"] = json!("planned");
        let _ = write!(
            text,
            "Result: OK. Measure this host with: plugness doctor --host {} --probe",
            request.host
        );
    }
    output.text = text;
    output
}
fn unknown_secret(found: &Accepted, blueprint: &str, connector: &str, secret: &str) -> Value {
    let reference = format!("secret://{secret}");
    let diagnostic = plugness_ir::diagnostic::Diagnostic::from_catalog(
        "PLG-4006",
        "core",
        &BTreeMap::from([("ref", reference.as_str()), ("connector", connector)]),
    )
    .expect("fixed catalog arguments");
    let resource = found.document["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == blueprint);
    match resource {
        Some(resource) => diagnostic.at_resource(resource, &format!("spec.secrets.{connector}")),
        None => diagnostic,
    }
    .to_json()
}
fn proposal(request: &Request<'_>, found: &Accepted) -> Result<Value, Output> {
    let root = request
        .project_root
        .canonicalize()
        .map_err(|_| failure("project_unavailable"))?;
    let loaded = crate::manifest_load::load(request.bundle_root, request.host)
        .map_err(|error| crate::config_plan::manifest_error(error, request.host))?;
    let mut options = None;
    if request.host == "codex" {
        let mut report = plugness_ir::codex_options::assess(&found.document, Some(&found.names[0]))
            .map_err(failure)?;
        crate::config_ready::qualify_codex_options(&mut report)?;
        options = Some(report);
    }
    let (_, mut files, _, _) = crate::config_ready::prepare_targets(
        request,
        &root,
        &loaded,
        &found.digest,
        options.as_ref(),
        &core(request),
    )?;
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(json!(files))
}
fn core(request: &Request<'_>) -> std::path::PathBuf {
    request
        .bundle_root
        .join(if cfg!(windows) { "plugness.exe" } else { "plugness" })
}
/// Measures every Blueprint of this host, then writes the managed files and
/// publishes the configuration. One Blueprint that cannot run stops all of it.
pub fn apply(
    request: Request<'_>,
    mut options: Options,
    confirm: &mut dyn FnMut(&str) -> bool,
) -> Output {
    let found = match accepted(&request) {
        Ok(found) => found,
        Err(output) => return output,
    };
    // What a plan already refuses needs no measurement.
    let mut planned = assess(request, &found);
    if [3, 4].contains(&planned.exit_code) {
        planned.data["apply"] = json!({"confirmed":options.confirmed,"dry_run":options.dry_run,"written":false});
        planned.text.push_str("\nNothing was written.");
        return planned;
    }
    let mut measured = Vec::new();
    for name in &found.names {
        match evidence(&request, &found, name) {
            Ok(evidence) => measured.push((name, evidence)),
            Err(mut output) => {
                output.data["blueprint"] = json!(name);
                output.data["apply"] = json!({"confirmed":options.confirmed,"dry_run":options.dry_run,"written":false});
                output.text = format!("{name}: {} Nothing was written.", output.text);
                return output;
            }
        }
    }
    if !options.dry_run && !options.confirmed {
        let files = match proposal(&request, &found) {
            Ok(files) => files,
            Err(output) => return output,
        };
        options.confirmed = confirm(&format!(
            "Host {}, snapshot sha256:{}\n{}",
            request.host,
            found.digest.as_str(),
            files_text(&files)
        ));
    }
    let _starting = match crate::apply_lock::starting(request.project_root) {
        Ok(guard) => guard,
        Err(reason) => return failure(reason),
    };
    let now = match crate::clock::SystemClock.now_ms() {
        Ok(now) => now,
        Err(reason) => return failure(reason),
    };
    let mut first = None;
    for (name, evidence) in &measured {
        let each = Request { blueprint: Some(name), ..request };
        match crate::config_ready::prepare_measured(each, evidence, &core(&request), now as u64) {
            Ok(ready) => {
                first.get_or_insert(ready);
            }
            Err(mut output) => {
                output.data["blueprint"] = json!(name);
                output.text = format!("{name}: {} Nothing was written.", output.text);
                return output;
            }
        }
    }
    let Some(ready) = first else {
        return failure("blueprint_not_found");
    };
    let files = ready.output().data["plan"]["files"].clone();
    let (dry_run, confirmed) = (options.dry_run, options.confirmed);
    let mut output = execute_ready(ready, options, &crate::native_builtin::timestamp(now), now as u64);
    output.data["blueprints"] = json!(found.names);
    let list = format!("Snapshot sha256:{}\n{}", found.digest.as_str(), files_text(&files));
    if dry_run {
        output.text = format!("{list}Nothing was written (--dry-run).");
    } else if !confirmed {
        output.text = format!("{list}Nothing was written. Run the command again with --yes to write these files.");
    } else if output.exit_code == 0 {
        output.text = format!("{list}Applied to {}.", request.host);
    }
    output
}
fn evidence(
    request: &Request<'_>,
    found: &Accepted,
    name: &str,
) -> Result<crate::host_probe::HostEvidence, Output> {
    let manifest = crate::manifest_load::load(request.bundle_root, request.host)
        .map_err(|error| crate::config_plan::manifest_error(error, request.host))?;
    let host = crate::host_launcher::prepare(
        &manifest.manifest,
        &[],
        request.search_directories,
        &request.project_root.join(".plugness/generated/bin"),
        request.project_root,
    )
    .map_err(|error| {
        let mut output = failure(error.reason);
        output.exit_code = error.exit_code;
        if !error.message.is_empty() {
            output.data["message"] = json!(error.message);
            output.text = error.message;
        }
        output
    })?;
    if let Some(message) =
        crate::connector_gateway::missing_program(request.project_root, &found.document, name)
    {
        let mut output = failure("connector_program_missing");
        output.data["message"] = json!(message);
        output.text = message;
        return Err(output);
    }
    let blueprint: plugness_types::Name = name.parse().map_err(|_| failure("run_blueprint_invalid"))?;
    let spec = crate::knowledge_index::resource(&found.document, "Blueprint", name).map_err(failure)?;
    let domain = request
        .domain
        .or(spec["domains"][0].as_str())
        .ok_or_else(|| failure("domain_required"))?;
    let candidate = crate::native_launcher::Candidate {
        request: crate::config_run::Request {
            project_root: request.project_root,
            direct_ir: request.direct_ir,
            bundle_root: request.bundle_root,
            search_directories: request.search_directories,
            host: request.host,
            domain,
            blueprint: Some(name),
            brief_file: None,
            golden: None,
            set: request.set,
            timeout: std::time::Duration::from_secs(60),
            host_args: &[],
            core_version: request.core_version,
            work: None,
        },
        document: found.document.clone(),
        snapshot: found.digest.clone(),
        manifest,
        host,
        brief: blueprint.clone(),
        blueprint,
    };
    crate::native_builtin::evidence(&candidate)
}
