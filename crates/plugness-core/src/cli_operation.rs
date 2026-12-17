//! CLI adapter over configuration operations; unsupported evidence is explicit.
use crate::{
    cli_arguments::{self, Command},
    cli_output::{self, Output},
    config_load, config_publish,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    path::{Path, PathBuf},
};

/// The reason comes first: the list of commands alone does not say what is wrong.
fn explained(json_mode: bool, reason: &str) -> Output {
    let mut output = cli_output::usage(json_mode, SYNOPSIS);
    output.stderr = format!("error: {reason}\n{}", output.stderr);
    output
}
fn no_project(json_mode: bool) -> Output {
    explained(
        json_mode,
        "no Plugness project in this directory or above it; go to the project, name it with --root DIR, or create one with `plugness init`",
    )
}
pub const SYNOPSIS: &str = r#"Usage: plugness [--root DIR] [--json] [--domain ID] COMMAND
  init [--frontend NAME] [--preset NAME] [--force]
  validate [--frontend NAME] [--ir FILE] [--reproduce] [--set KEY=VALUE]... [--blueprint NAME]
  plan --host claude|codex [--ir FILE] [--blueprint NAME] [--set KEY=VALUE]...
  apply --host claude|codex [--ir FILE] [--blueprint NAME] [--yes] [--dry-run]
  drift [--host claude|codex]
  fmt [FILE...] [--check] [--yes]
  migrate [FILE...] [--to VERSION] [--write] [--yes]
  schema export
  freeze [--out DIR]
  golden verify ID
  diff A B
  convert --to FRONTEND --out DIR
  doctor [--host claude|codex] [--probe] [--require L1|L2|L3]
  run BLUEPRINT --brief FILE [--host claude|codex] [--golden ID | --ir FILE] [--set KEY=VALUE]... [--timeout DURATION]
  shell-env claude|codex [--shell sh|powershell|cmd]
  trail verify [--domain ID] [--head sha256:HASH]
  trail query --domain ID [--type TYPE] [--session ID] [--task ID] [--from-seq N] [--limit N]
  trail replay SESSION
  pack lock [--check]
  pack list | pack show NAME [--version N] | pack eject NAME [--version N]
  explain PLG-nnnn
  explain --rule RULE --session SESSION | explain --compile
  run --resume SESSION [--timeout DURATION]
  serve [--host claude|codex] | mcp
  read role|effective_config|run_config|provenance|diagnostics|list [--role NAME] [--snapshot HASH] [--key PATH] [--kind KIND] [--phase PHASE]
  live get [--scope SCOPE] [--id ID] | live set PATH JSON [--scope SCOPE] [--id ID] | live history [--scope SCOPE] [--id ID] [--limit N]
  control stop|pause SESSION | control resume SESSION [--clear-steer ID] | control steer|change-class SESSION VALUE
  approve REQUEST [--reason TEXT] [--blueprint NAME] | approve --list | deny REQUEST [--reason TEXT]
  ledger ls [--state STATE] [--parent TASK] [--limit N] [--cursor CURSOR] | ledger show TASK
  task submit --text TEXT [--task-type TYPE] [--input PATH]... [--done TEXT]... [--scope JSON] [--base-commit REV]
  task delegate --blueprint NAME --task-type TYPE --goal TEXT [--input PATH]... [--done TEXT]... [--scope JSON] [--budget JSON] [--base-commit REV]
  task collect|cancel TASK | task accept TASK --attempt ID --rationale TEXT | task changes TASK --mode MODE --changes JSON
  hub send --to HANDLE --type TYPE --payload JSON|--payload-file FILE [--task TASK]
  cache purge [--blueprint NAME] [--older-than DURATION]
  knowledge build [NAME] | knowledge search QUERY [-k N] [--index-version VERSION]
  watch [--name METRIC]... [--window DURATION]
  backend test NAME [--interface INTERFACE] | ext test NAME
  conformance call OPERATION --params JSON [--clock TIME] [--no-normalize]
  conformance bless FILE... --reason TEXT [--dry-run]
  --help | --version"#;
fn output(json_mode: bool, exit: u8, data: Value, diagnostics: Vec<Value>, text: &str) -> Output {
    cli_output::render(json_mode, exit, data, diagnostics, text).unwrap_or_else(|reason| Output {
        exit_code: 1,
        stdout: if json_mode {
            "{\"schema\":1,\"status\":\"error\",\"data\":{},\"diagnostics\":[]}\n".into()
        } else {
            String::new()
        },
        stderr: format!("output rendering failed: {reason}\n"),
    })
}
/// What `fmt`, `migrate`, `schema export`, `freeze`, `golden verify`, `diff`
/// and `convert` did, for people.
fn operation_text(data: &Value) -> String {
    let text = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    let mut lines = Vec::new();
    if let Some(id) = data["golden_id"].as_str() {
        lines.push(format!("Golden {id}"));
    }
    if let Some(id) = data["snapshot_id"].as_str() {
        lines.push(format!("Snapshot {id}"));
    }
    if let Some(path) = data["path"].as_str() {
        lines.push(format!("Written to {path}"));
    }
    for change in data["changes"].as_array().into_iter().flatten() {
        let name = format!("{}/{}", text(&change["kind"]), text(&change["name"]));
        match change["change"].as_str() {
            Some("changed") => {
                lines.push(format!("  changed  {name} {}", text(&change["key_path"])));
                match (change["before"].as_array(), change["after"].as_array()) {
                    // Of two lists, only the entries that differ.
                    (Some(before), Some(after)) => {
                        let (before, after) = (
                            before.iter().filter(|v| !after.contains(v)).collect::<Vec<_>>(),
                            after.iter().filter(|v| !before.contains(v)).collect::<Vec<_>>(),
                        );
                        if before.is_empty() && after.is_empty() {
                            lines.push("             (other order or number of entries)".into());
                        }
                        lines.extend(before.iter().map(|v| format!("           - {v}")));
                        lines.extend(after.iter().map(|v| format!("           + {v}")));
                    }
                    _ => {
                        lines.push(format!("           - {}", change["before"]));
                        lines.push(format!("           + {}", change["after"]));
                    }
                }
            }
            Some(kind) if change["key_path"] == "spec" => lines.push(format!("  {kind:<7}  {name}")),
            Some(kind) => {
                let value = if kind == "added" { &change["after"] } else { &change["before"] };
                lines.push(format!("  {kind:<7}  {name} {} {value}", text(&change["key_path"])));
            }
            None => {}
        }
    }
    match data["equal"].as_bool() {
        Some(true) => lines.push("No difference.".into()),
        Some(false) => lines.push("The configuration is different.".into()),
        None => {}
    }
    for file in data["files"].as_array().into_iter().flatten() {
        if let Some(path) = file.as_str() {
            lines.push(format!("  {path}"));
            continue;
        }
        let state = match (file["state"].as_str(), file["changed"].as_bool()) {
            (Some("unchanged"), _) | (None, Some(false) | None) => continue,
            (Some(state), _) => state,
            (None, Some(true)) => "would change",
        };
        lines.push(format!("  {state:<12}  {}", text(&file["path"])));
    }
    if data["changed_paths"].as_array().is_some_and(Vec::is_empty) {
        lines.push("All files are up to date.".into());
    }
    if let Some(path) = data["backup"].as_str() {
        lines.push(format!("Backup: {path}"));
    }
    if lines.is_empty() {
        lines.push("Done.".into());
    }
    lines.join("\n")
}
fn failure(json_mode: bool, exit: u8, reason: &str) -> Output {
    output(json_mode, exit, json!({"reason":reason}), vec![], reason)
}
fn ir_source(root: &std::path::Path, ir: Option<PathBuf>) -> Result<Option<plugness_types::ProjectPath>, u8> {
    match ir {
        Some(path) => {
            let path = if path.is_absolute() {
                let canonical = match path.canonicalize() {
                    Ok(path) => path,
                    Err(_) => return Err(3),
                };
                match canonical.strip_prefix(&root) {
                    Ok(path) => path.to_owned(),
                    Err(_) => return Err(2),
                }
            } else {
                path
            };
            match path
                .to_str()
                .map(|text| text.replace('\\', "/"))
                .and_then(|text| text.parse::<plugness_types::ProjectPath>().ok())
            {
                Some(path) => Ok(Some(path)),
                None => return Err(2),
            }
        }
        None => Ok(None),
    }
}

/// Explicit roots override environment, then nearest entry-file directory wins.
pub fn project_root(
    cwd: &Path,
    explicit: Option<&Path>,
    environment: Option<&Path>,
) -> Result<PathBuf, &'static str> {
    if let Some(root) = explicit.or(environment) {
        let root = if root.is_absolute() {
            root.to_owned()
        } else {
            cwd.join(root)
        };
        let root = root
            .canonicalize()
            .map_err(|_| "project root unavailable")?;
        return root
            .is_dir()
            .then_some(root)
            .ok_or("project root is not a directory");
    }
    for directory in cwd.ancestors() {
        if ["plugness.yaml", "plugness.onto.ttl"]
            .iter()
            .any(|name| directory.join(name).is_file())
        {
            return directory
                .canonicalize()
                .map_err(|_| "project root unavailable");
        }
    }
    Err("project root not found; use --root")
}
fn needs_host_inventory(item: &plugness_ir::diagnostic::Diagnostic) -> bool {
    use plugness_ir::key_path::Segment;
    if item.code != "PLG-4001"
        || item
            .resource
            .as_ref()
            .is_none_or(|resource| resource["kind"] != "Blueprint")
    {
        return false;
    }
    let Some(path) = item
        .key_path
        .as_deref()
        .and_then(|path| plugness_ir::key_path::parse(path).ok())
    else {
        return false;
    };
    matches!(path.as_slice(), [Segment::Key(spec), Segment::Key(tools), Segment::Selector(name)]
        if spec == "spec" && tools == "tools" && !name.contains('.'))
}
fn diagnostics(report: &crate::config_prepare::Report, known_tools: bool) -> Vec<Value> {
    report
        .configuration
        .frontend_diagnostics
        .iter()
        .cloned()
        .chain(
            report
                .configuration
                .diagnostics
                .iter()
                .filter(|item| known_tools || !needs_host_inventory(item))
                .map(|item| item.to_json()),
        )
        .collect()
}
pub fn run(arguments: impl IntoIterator<Item = OsString>) -> Output {
    run_with_launcher(arguments, &mut crate::config_launcher::Native)
}
/// Compiled adapter injection; never selected by untrusted command-line data.
pub fn run_with_launcher(
    arguments: impl IntoIterator<Item = OsString>,
    launcher: &mut dyn crate::config_launcher::TrustedLauncher,
) -> Output {
    let arguments: Vec<_> = arguments.into_iter().collect();
    let json_mode = arguments.iter().any(|arg| arg == "--json");
    if arguments.iter().any(|arg| arg == "--help" || arg == "-h") {
        return output(json_mode, 0, json!({"synopsis":SYNOPSIS}), vec![], SYNOPSIS);
    }
    if let Some(request) = crate::cli_service::parse(&arguments) {
        return match request {
            Ok(request) => crate::cli_service::execute(request),
            Err(reason) => {
                let mut result = failure(json_mode, 2, reason);
                result.stderr.push_str(SYNOPSIS);
                result.stderr.push('\n');
                result
            }
        };
    }
    let mut args = match cli_arguments::parse(arguments) {
        Ok(args) => args,
        Err(error) => return explained(json_mode, error.reason),
    };
    // A direct IR project need not have a YAML or Turtle root marker.
    if args.root.is_none() && std::env::var_os("PLUGNESS_ROOT").is_none()
        && (args.direct_ir.is_some() || matches!(args.command, Command::Validate { ir: Some(_), .. }))
    {
        args.root = Some(PathBuf::from("."));
    }
    let (command, apply) = match args.command {
        Command::Apply {
            host,
            blueprint,
            yes,
            dry_run,
        } => (
            Command::Plan {
                host,
                blueprint,
                set: Vec::new(),
            },
            Some(crate::config_apply::Options {
                confirmed: yes,
                dry_run,
            }),
        ),
        command => (command, None),
    };
    match command {
        Command::ShellEnv { host, shell } => {
            let cwd = match std::env::current_dir() {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                Ok(v) => v,
                Err(_) => return no_project(args.json),
            };
            match crate::shell_environment::render(&root, &host, &shell) {
                Ok((data, text)) => output(args.json, 0, data, vec![], &text),
                Err(reason) => failure(args.json, 5, reason),
            }
        }
        Command::Run {
            blueprint,
            brief,
            host,
            golden,
            set,
            timeout,
            host_args,
        } => {
            let cwd = match std::env::current_dir() {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                Ok(v) => v,
                Err(_) => return no_project(args.json),
            };
            let ir_path = match ir_source(&root, args.direct_ir) {
                Ok(path) => path,
                Err(3) => return failure(args.json, 3, "IR file unavailable"),
                Err(_) => return cli_output::usage(args.json, SYNOPSIS),
            };
            let executable = match std::env::current_exe() {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "installation directory unavailable"),
            };
            let Some(bundle) = executable.parent() else {
                return failure(args.json, 1, "installation directory unavailable");
            };
            let path = std::env::var_os("PATH");
            let directories = match crate::frontend_paths::directories(
                &cwd,
                &[bundle.to_owned()],
                path.as_deref(),
            ) {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "frontend search path invalid"),
            };
            let domain = run_domain(&root, args.domain.as_deref());
            let host = host.unwrap_or_else(|| {
                crate::host_select::for_run(&crate::host_select::Source {
                    root: &root,
                    bundle,
                    directories: &directories,
                    domain: &domain,
                    blueprint: blueprint.as_deref(),
                    set: &set,
                    direct_ir: ir_path.as_ref(),
                    golden: golden.as_deref(),
                })
                .unwrap_or("claude")
                .into()
            });
            let report = crate::config_launcher::run(
                crate::config_run::Request {
                    direct_ir: ir_path.as_ref(),
                    project_root: &root,
                    bundle_root: bundle,
                    search_directories: &directories,
                    host: &host,
                    domain: &domain,
                    blueprint: blueprint.as_deref(),
                    brief_file: brief.as_deref(),
                    golden: golden.as_deref(),
                    set: &set,
                    timeout: timeout.map_or(std::time::Duration::from_secs(86400), |d| {
                        std::time::Duration::from_millis(d.as_millis())
                    }),
                    host_args: &host_args,
                    core_version: env!("CARGO_PKG_VERSION"),
                    work: None,
                },
                launcher,
            );
            output(
                args.json,
                report.exit_code,
                report.data,
                report.diagnostics,
                &report.text,
            )
        }
        Command::Freeze { .. }
        | Command::GoldenVerify { .. }
        | Command::Convert { .. }
        | Command::Diff { .. }
        | Command::Doctor { .. } => {
            let cwd = match std::env::current_dir() {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                Ok(v) => v,
                Err(_) => return no_project(args.json),
            };
            let executable = match std::env::current_exe() {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "installation directory unavailable"),
            };
            let Some(bundle) = executable.parent() else {
                return failure(args.json, 1, "installation directory unavailable");
            };
            let path = std::env::var_os("PATH");
            let directories = match crate::frontend_paths::directories(
                &cwd,
                &[bundle.to_owned()],
                path.as_deref(),
            ) {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "frontend search path invalid"),
            };
            if let Command::Doctor {
                host,
                probe,
                require,
            } = command
            {
                let hosts: Vec<_> = host
                    .as_deref()
                    .map_or_else(|| crate::host_doctor::needed(&root), |h| vec![h]);
                let domain = run_domain(&root, args.domain.as_deref());
                let extensions = crate::host_doctor::extensions(&root);
                let reports: Vec<_> = hosts
                    .into_iter()
                    .map(|host| {
                        crate::host_doctor::inspect(crate::host_doctor::Request {
                            project_root: &root,
                            bundle_root: bundle,
                            search_directories: &directories,
                            host,
                            probe,
                            domain: &domain,
                            require,
                        })
                    })
                    .collect();
                let health = match domain.parse() {
                    Ok(domain) => crate::trail_health::inspect(&root, &domain),
                    Err(_) => {
                        json!({"state":"unknown","trail_unavailable":null,"reason":"invalid_domain"})
                    }
                };
                let frontend_health = crate::frontend_doctor::inspect(&root, bundle, &directories);
                let exit = reports.iter().map(|r| r.exit_code).max().unwrap_or(4).max(
                    if health["trail_unavailable"] == true
                        || frontend_health["compatible"] != true
                        || extensions["status"] == "failing"
                    {
                        4
                    } else {
                        0
                    },
                );
                let mut lines: Vec<String> = reports.iter().map(|r| r.text.clone()).collect();
                for entry in extensions["entries"].as_array().into_iter().flatten() {
                    lines.push(format!(
                        "extension {} {} ({}; runs without a sandbox)",
                        entry["name"].as_str().unwrap_or_default(),
                        entry["code_sha256"].as_str().map_or("unreadable".into(), |h| format!("sha256:{h}")),
                        entry["state"].as_str().unwrap_or_default()
                    ));
                }
                lines.push(format!(
                    "frontends {}",
                    if frontend_health["compatible"] == true { "ok" } else { "FAIL" }
                ));
                lines.push(format!("trail {}", health["state"].as_str().unwrap_or("unknown")));
                let text = lines.join("\n");
                return output(
                    args.json,
                    exit,
                    json!({"hosts":reports.into_iter().map(|r|r.data).collect::<Vec<_>>(),"required_level":require.map(|r|format!("{r:?}")),"failpoints":crate::failpoints::enabled(),"test_support":crate::clock::test_support(),"trail_health":health,"frontends":frontend_health,"extensions":extensions}),
                    vec![],
                    &text,
                );
            }
            let operation = match command {
                Command::Freeze { out } => crate::config_golden::Operation::Freeze { out },
                Command::GoldenVerify { id } => crate::config_golden::Operation::Verify { id },
                Command::Convert { frontend, out } => {
                    crate::config_golden::Operation::Convert { frontend, out }
                }
                Command::Diff { left, right } => {
                    crate::config_golden::Operation::Diff { left, right }
                }
                _ => unreachable!(),
            };
            match crate::config_golden::run(
                crate::config_golden::Context {
                    root: &root,
                    bundle,
                    directories: &directories,
                },
                operation,
            ) {
                Ok(report) => {
                    let text = operation_text(&report.data);
                    output(
                        args.json,
                        report.exit_code,
                        report.data,
                        report.diagnostics,
                        &text,
                    )
                }
                Err(error) => output(
                    args.json,
                    error.exit_code,
                    json!({"reason":error.reason,"details":error.details}),
                    error.diagnostics,
                    error.reason,
                ),
            }
        }
        Command::Init { .. }
        | Command::Format { .. }
        | Command::Migrate { .. }
        | Command::SchemaExport => {
            let initializing = matches!(command, Command::Init { .. });
            let operation = match command {
                Command::Init {
                    frontend,
                    preset,
                    force,
                } => crate::config_tools::Operation::Init {
                    frontend,
                    preset,
                    force,
                },
                Command::Format { files, check, yes } => crate::config_tools::Operation::Format {
                    files,
                    check,
                    confirmed: yes,
                },
                Command::Migrate {
                    files,
                    target,
                    write,
                    yes,
                } => crate::config_tools::Operation::Migrate {
                    files,
                    target,
                    write,
                    confirmed: yes,
                },
                Command::SchemaExport => crate::config_tools::Operation::Schema,
                _ => unreachable!(),
            };
            let cwd = match std::env::current_dir() {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let explicit = args.root.as_deref().or_else(|| {
                if initializing && env_root.is_none() {
                    Some(cwd.as_path())
                } else {
                    None
                }
            });
            let root = match project_root(&cwd, explicit, env_root.as_deref()) {
                Ok(v) => v,
                Err(_) => return no_project(args.json),
            };
            let executable = match std::env::current_exe() {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "installation directory unavailable"),
            };
            let Some(bundle) = executable.parent() else {
                return failure(args.json, 1, "installation directory unavailable");
            };
            let path = std::env::var_os("PATH");
            let directories = match crate::frontend_paths::directories(
                &cwd,
                &[bundle.to_owned()],
                path.as_deref(),
            ) {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "frontend search path invalid"),
            };
            match crate::config_tools::run_with_confirmation(
                crate::config_explain::Frontend {
                    project_root: &root,
                    lock_path: &bundle.join("frontends.lock"),
                    search_directories: &directories,
                    core_version: env!("CARGO_PKG_VERSION"),
                    limits: crate::frontend_process::Limits::default(),
                },
                operation,
                &|paths| {
                    use std::io::{IsTerminal, Write};
                    if args.json
                        || !std::io::stdin().is_terminal()
                        || !std::io::stderr().is_terminal()
                    {
                        return false;
                    }
                    let mut stderr = std::io::stderr().lock();
                    for path in paths {
                        if writeln!(stderr, "  {path}").is_err() {
                            return false;
                        }
                    }
                    if write!(stderr, "Back up and update these files? [y/N] ").is_err()
                        || stderr.flush().is_err()
                    {
                        return false;
                    }
                    let mut answer = String::new();
                    std::io::stdin().read_line(&mut answer).is_ok()
                        && matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
                },
            ) {
                Ok(report) => {
                    let text = operation_text(&report.data);
                    output(
                        args.json,
                        report.exit_code,
                        report.data,
                        report.diagnostics,
                        &text,
                    )
                }
                Err(error) => output(
                    args.json,
                    error.exit_code,
                    json!({"reason":error.reason,"details":error.details}),
                    error.diagnostics,
                    error.reason,
                ),
            }
        }
        Command::PackLock { check } => {
            let cwd = match std::env::current_dir() {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                Ok(v) => v,
                Err(_) => return no_project(args.json),
            };
            let executable = match std::env::current_exe() {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "installation directory unavailable"),
            };
            let Some(bundle) = executable.parent() else {
                return failure(args.json, 1, "installation directory unavailable");
            };
            let path = std::env::var_os("PATH");
            let directories = match crate::frontend_paths::directories(
                &cwd,
                &[bundle.to_owned()],
                path.as_deref(),
            ) {
                Ok(v) => v,
                Err(_) => return failure(args.json, 1, "frontend search path invalid"),
            };
            match crate::pack_lock::refresh(
                crate::config_explain::Frontend {
                    project_root: &root,
                    lock_path: &bundle.join("frontends.lock"),
                    search_directories: &directories,
                    core_version: env!("CARGO_PKG_VERSION"),
                    limits: crate::frontend_process::Limits::default(),
                },
                check,
            ) {
                Ok(report) => output(
                    args.json,
                    report.exit_code,
                    report.data,
                    vec![],
                    if report.exit_code == 10 {
                        "Pack lock differs."
                    } else {
                        "Pack lock is current."
                    },
                ),
                Err(error) => output(
                    args.json,
                    error.exit_code,
                    json!({"reason":error.reason,"details":error.details}),
                    error.diagnostics,
                    error.reason,
                ),
            }
        }
        Command::Apply { .. } => unreachable!("apply mapped to shared preparation context"),
        Command::Help => output(args.json, 0, json!({"synopsis":SYNOPSIS}), vec![], SYNOPSIS),
        Command::Version => output(
            args.json,
            0,
            json!({"version":env!("CARGO_PKG_VERSION")}),
            vec![],
            env!("CARGO_PKG_VERSION"),
        ),
        Command::Explain { code } => {
            let mut result = crate::config_explain::explain(&code, None);
            if result
                .as_ref()
                .is_err_and(|error| error.reason == "frontend_context_required")
            {
                let cwd = match std::env::current_dir() {
                    Ok(path) => path,
                    Err(_) => return failure(args.json, 1, "working directory unavailable"),
                };
                let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
                let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                    Ok(root) => root,
                    Err(_) => return no_project(args.json),
                };
                let executable = match std::env::current_exe() {
                    Ok(path) => path,
                    Err(_) => return failure(args.json, 1, "installation directory unavailable"),
                };
                let Some(bundle) = executable.parent() else {
                    return failure(args.json, 1, "installation directory unavailable");
                };
                let path = std::env::var_os("PATH");
                let directories = match crate::frontend_paths::directories(
                    &cwd,
                    &[bundle.to_owned()],
                    path.as_deref(),
                ) {
                    Ok(value) => value,
                    Err(_) => return failure(args.json, 1, "frontend search path invalid"),
                };
                result = crate::config_explain::explain(
                    &code,
                    Some(crate::config_explain::Frontend {
                        project_root: &root,
                        lock_path: &bundle.join("frontends.lock"),
                        search_directories: &directories,
                        core_version: env!("CARGO_PKG_VERSION"),
                        limits: crate::frontend_process::Limits::default(),
                    }),
                );
            }
            match result {
                Ok(data) => {
                    let text = format!(
                        "{}\nCause: {}\nResolution: {}\nExample: {}",
                        data["code"].as_str().unwrap_or_default(),
                        data["cause"].as_str().unwrap_or_default(),
                        data["resolution"].as_str().unwrap_or_default(),
                        data["example"].as_str().unwrap_or_default()
                    );
                    output(args.json, 0, data, vec![], &text)
                }
                Err(error) => output(
                    args.json,
                    error.exit_code,
                    json!({"reason":error.reason,"details":error.details}),
                    error.diagnostics,
                    error.reason,
                ),
            }
        }
        Command::TrailQuery {
            kind,
            session,
            task,
            from_seq,
            limit,
        } => {
            let cwd = match std::env::current_dir() {
                Ok(path) => path,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                Ok(root) => root,
                Err(_) => return no_project(args.json),
            };
            let selected = args
                .domain
                .map(OsString::from)
                .or_else(|| std::env::var_os("PLUGNESS_DOMAIN"));
            let domain = match selected
                .as_ref()
                .and_then(|value| value.to_str())
                .and_then(|text| text.parse::<plugness_types::DomainId>().ok())
            {
                Some(domain) => domain,
                None => return cli_output::usage(args.json, SYNOPSIS),
            };
            let query = crate::trail_store::Query {
                kind,
                session,
                task,
                attempt: None,
                from_seq,
                limit,
            };
            let result = crate::sqlite_store::Store::open_readonly(
                &root,
                &domain,
                crate::sqlite_store::Options::default(),
            )
            .and_then(|mut store| store.query_trail(&domain, &query));
            match result {
                Ok(page) => {
                    let mut text = crate::trail_text::records(&page.records);
                    if !page.complete {
                        text.push_str("\nMore records available; continue from the last seq + 1.");
                    }
                    output(args.json, 0, page.to_value(), vec![], &text)
                }
                Err(_) => failure(
                    args.json,
                    1,
                    "trail query failed: database unavailable or invalid records",
                ),
            }
        }
        Command::TrailVerify { head } => {
            let cwd = match std::env::current_dir() {
                Ok(path) => path,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                Ok(root) => root,
                Err(_) => return no_project(args.json),
            };
            let selected = args
                .domain
                .map(OsString::from)
                .or_else(|| std::env::var_os("PLUGNESS_DOMAIN"));
            let domain = match selected {
                Some(value) => match value
                    .to_str()
                    .and_then(|text| text.parse::<plugness_types::DomainId>().ok())
                {
                    Some(domain) => Some(domain),
                    None => return cli_output::usage(args.json, SYNOPSIS),
                },
                None => None,
            };
            match crate::trail_verify::inspect(&root, domain.as_ref(), head.as_ref()) {
                Ok(data) => {
                    let ok = data["ok"] == true;
                    let text = crate::trail_text::chains(data["domains"].as_array().unwrap());
                    let text = if text.is_empty() {
                        if ok {
                            "no stored Trail domains"
                        } else {
                            "no stored Trail head to compare"
                        }
                    } else {
                        &text
                    };
                    output(args.json, u8::from(!ok), data, vec![], text)
                }
                Err(crate::sqlite_store::Error::RecordLimit) => {
                    failure(args.json, 1, "trail verification resource limit exceeded")
                }
                Err(_) => failure(args.json, 1, "trail database unavailable or invalid"),
            }
        }
        Command::Drift { host } => {
            let cwd = match std::env::current_dir() {
                Ok(path) => path,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                Ok(root) => root,
                Err(_) => return no_project(args.json),
            };
            let result = crate::config_drift::inspect(&root, host.as_deref());
            output(
                args.json,
                result.exit_code,
                result.data,
                result.diagnostics,
                &result.text,
            )
        }
        Command::Plan {
            host,
            blueprint,
            set,
        } => {
            let cwd = match std::env::current_dir() {
                Ok(path) => path,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                Ok(root) => root,
                Err(_) => return no_project(args.json),
            };
            let domain = match args.domain {
                Some(value) => Some(value),
                None => match std::env::var_os("PLUGNESS_DOMAIN") {
                    Some(value) => match value.into_string() {
                        Ok(value) => Some(value),
                        Err(_) => return cli_output::usage(args.json, SYNOPSIS),
                    },
                    None => None,
                },
            };
            if domain
                .as_ref()
                .is_some_and(|value| value.parse::<plugness_types::DomainId>().is_err())
            {
                return cli_output::usage(args.json, SYNOPSIS);
            }
            let ir_path = match ir_source(&root, args.direct_ir) {
                Ok(path) => path,
                Err(3) => return failure(args.json, 3, "IR file unavailable"),
                Err(_) => return cli_output::usage(args.json, SYNOPSIS),
            };
            let executable = match std::env::current_exe() {
                Ok(path) => path,
                Err(_) => return failure(args.json, 1, "installation directory unavailable"),
            };
            let Some(bundle) = executable.parent() else {
                return failure(args.json, 1, "installation directory unavailable");
            };
            let path = std::env::var_os("PATH");
            let directories = match crate::frontend_paths::directories(
                &cwd,
                &[bundle.to_owned()],
                path.as_deref(),
            ) {
                Ok(value) => value,
                Err(_) => return failure(args.json, 1, "frontend search path invalid"),
            };
            let request = crate::config_plan::Request {
                direct_ir: ir_path.as_ref(),
                project_root: &root,
                bundle_root: bundle,
                search_directories: &directories,
                host: &host,
                blueprint: blueprint.as_deref(),
                domain: domain.as_deref(),
                set: &set,
                core_version: env!("CARGO_PKG_VERSION"),
            };
            let result = match apply {
                Some(options) => crate::config_apply::apply(request, options, &mut |proposal| {
                    use std::io::{IsTerminal, Write};
                    if args.json
                        || !std::io::stdin().is_terminal()
                        || !std::io::stderr().is_terminal()
                    {
                        return false;
                    }
                    eprint!("{proposal}Write these files? [y/N] ");
                    let _ = std::io::stderr().flush();
                    let mut answer = String::new();
                    std::io::stdin().read_line(&mut answer).is_ok()
                        && matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
                }),
                None => crate::config_apply::plan(request),
            };
            output(
                args.json,
                result.exit_code,
                result.data,
                result.diagnostics,
                &result.text,
            )
        }
        Command::Validate {
            frontend,
            ir,
            reproduce,
            set,
            blueprint,
        } => {
            let cwd = match std::env::current_dir() {
                Ok(path) => path,
                Err(_) => return failure(args.json, 1, "working directory unavailable"),
            };
            let env_root = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
            let root = match project_root(&cwd, args.root.as_deref(), env_root.as_deref()) {
                Ok(root) => root,
                Err(_) => return no_project(args.json),
            };
            let domain = match args.domain {
                Some(value) => Some(value),
                None => match std::env::var_os("PLUGNESS_DOMAIN") {
                    Some(value) => match value.into_string() {
                        Ok(value) => Some(value),
                        Err(_) => return cli_output::usage(args.json, SYNOPSIS),
                    },
                    None => None,
                },
            };
            if domain
                .as_ref()
                .is_some_and(|value| value.parse::<plugness_types::DomainId>().is_err())
            {
                return cli_output::usage(args.json, SYNOPSIS);
            }
            if frontend.as_deref() == Some("ir")
                && (reproduce || !set.is_empty() || blueprint.is_some() || domain.is_some())
            {
                return failure(
                    args.json,
                    1,
                    "direct IR selection, overrides and reproduction are not implemented",
                );
            }
            let executable = match std::env::current_exe() {
                Ok(path) => path,
                Err(_) => return failure(args.json, 1, "installation directory unavailable"),
            };
            let Some(bundle) = executable.parent() else {
                return failure(args.json, 1, "installation directory unavailable");
            };
            let (tools, extractors, known_tools) = match crate::manifest_load::authoring(bundle) {
                Ok(Some((tools, extractors))) => (tools, Some(extractors), true),
                Ok(None) => (BTreeSet::new(), None, false),
                Err(_) => return failure(args.json, 3, "bundled host manifest invalid"),
            };
            let ir_path = match ir_source(&root, ir) {
                Ok(path) => path,
                Err(3) => return failure(args.json, 3, "IR file unavailable"),
                Err(_) => return cli_output::usage(args.json, SYNOPSIS),
            };
            let path = std::env::var_os("PATH");
            let directories = match crate::frontend_paths::directories(
                &cwd,
                &[bundle.to_owned()],
                path.as_deref(),
            ) {
                Ok(value) => value,
                Err(_) => return failure(args.json, 1, "frontend search path invalid"),
            };
            let lock = bundle.join("frontends.lock");
            let source = if let Some(path) = &ir_path {
                config_load::Source::DirectIr(path)
            } else {
                config_load::Source::Frontend {
                    explicit: frontend.as_deref(),
                    lock_path: &lock,
                    search_directories: &directories,
                    reproduce,
                }
            };
            let options = if ir_path.is_some() {
                json!({})
            } else {
                json!({"selector":{"domain":domain,"blueprint":blueprint},"args":{"set":set}})
            };
            let result = config_publish::check(
                config_load::Request {
                    project_root: &root,
                    source,
                    core_version: env!("CARGO_PKG_VERSION"),
                    compile_options: options,
                    limits: crate::frontend_process::Limits::default(),
                    max_source_bytes: plugness_ir::document::MAX_IR_BYTES as u64,
                },
                &tools,
                &plugness_ir::semantic::ToolClasses::default(),
                extractors.as_ref(),
                crate::extension_code::Limits {
                    max_entries: 10000,
                    max_bytes: 64 * 1024 * 1024,
                },
                |_, bytes| std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0),
            );
            match result {
                Ok(config_publish::Check::Ready(checked)) => {
                    let data = checked.validation_data();
                    output(
                        args.json,
                        0,
                        data.clone(),
                        diagnostics(checked.report(), known_tools),
                        &format!("Snapshot {}", data["snapshot_id"].as_str().unwrap()),
                    )
                }
                Ok(config_publish::Check::Rejected(report)) => {
                    let diagnostics = diagnostics(&report, known_tools);
                    let missing_tools = !known_tools
                        && report
                            .configuration
                            .diagnostics
                            .iter()
                            .any(needs_host_inventory);
                    let exit = if missing_tools
                        && !diagnostics.iter().any(|item| item["severity"] == "error")
                    {
                        1
                    } else {
                        3
                    };
                    output(
                        args.json,
                        exit,
                        json!({"reason":if exit==1 {"host tool inventory unavailable"}else{"configuration rejected"},
                        "reproduced":report.reproduced,"source_changes":report.configuration.source_changes,"source_read_failures":report.configuration.source_read_failures,
                        "pending_diagnostics":report.configuration.pending.iter().map(|item|json!({"code":item.code,"path":item.path,"reason":item.reason})).collect::<Vec<_>>()}),
                        diagnostics,
                        "Configuration validation failed",
                    )
                }
                Ok(config_publish::Check::Pending(report)) => output(
                    args.json,
                    1,
                    json!({"reason":"validation evidence incomplete","reproduced":report.reproduced,"pending_rules":report.configuration.pending_rule_ids,
                    "pending_diagnostics":report.configuration.pending.iter().map(|item|json!({"code":item.code,"path":item.path,"reason":item.reason})).collect::<Vec<_>>()}),
                    diagnostics(&report, known_tools),
                    "Validation evidence incomplete",
                ),
                Err(error) => {
                    let failure = crate::cli_failure::from_error(
                        &error,
                        frontend.as_deref().unwrap_or("frontend"),
                    );
                    output(
                        args.json,
                        failure.exit_code,
                        json!({"reason":failure.reason,"details":failure.details}),
                        failure.diagnostics,
                        failure.reason,
                    )
                }
            }
        }
    }
}

/// `--domain`, then PLUGNESS_DOMAIN, then the Project's default Domain. When the
/// configuration cannot answer, the command itself reports what is wrong with it.
fn run_domain(root: &std::path::Path, explicit: Option<&str>) -> String {
    match explicit {
        Some(domain) => domain.into(),
        None => crate::cli_service::resolve_domain(root, None)
            .map_or_else(|_| "default".into(), |domain| domain.as_str().into()),
    }
}
#[cfg(test)]
mod operation_text_tests {
    use super::*;
    #[test]
    fn people_see_what_an_operation_found_and_wrote() {
        assert_eq!(
            operation_text(&json!({"changed_paths":["a.yaml"],"files":[
                {"changed":true,"path":"a.yaml","summary":null},
                {"changed":false,"path":"b.yaml","summary":null}],"written":false})),
            "  would change  a.yaml"
        );
        assert_eq!(
            operation_text(&json!({"changed_paths":[],"files":[],"written":false})),
            "All files are up to date."
        );
        assert_eq!(
            operation_text(&json!({"golden_id":"sha256:ab","snapshot_id":"sha256:cd","path":"g.json"})),
            "Golden sha256:ab\nSnapshot sha256:cd\nWritten to g.json"
        );
        assert_eq!(
            operation_text(&json!({"equal":false,"changes":[
                {"kind":"Project","name":"demo","key_path":"spec.x","change":"changed","before":1,"after":2},
                {"kind":"Policy","name":"p","key_path":"spec.rules","change":"changed","before":["a","b"],"after":["b","c"]},
                {"kind":"Policy","name":"q","key_path":"spec","change":"removed","before":{},"after":null}]})),
            "  changed  Project/demo spec.x\n           - 1\n           + 2\n  changed  Policy/p spec.rules\n           - \"a\"\n           + \"c\"\n  removed  Policy/q\nThe configuration is different."
        );
    }
}
