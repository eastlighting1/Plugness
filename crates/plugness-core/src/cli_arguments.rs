//! CLI syntax only (IF-CLI-02/03/07, IF-CLI-14/15/16/17/18). No environment or I/O.
//! Unsupported commands are explicit usage errors until their operations exist.
use std::{ffi::OsString, path::PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    pub root: Option<PathBuf>,
    pub domain: Option<String>,
    pub json: bool,
    pub command: Command,
    pub direct_ir: Option<PathBuf>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Init {
        frontend: Option<String>,
        preset: String,
        force: bool,
    },
    Format {
        files: Vec<String>,
        check: bool,
        yes: bool,
    },
    Migrate {
        files: Vec<String>,
        target: String,
        write: bool,
        yes: bool,
    },
    SchemaExport,
    Freeze {
        out: Option<String>,
    },
    GoldenVerify {
        id: String,
    },
    Convert {
        frontend: String,
        out: String,
    },
    Diff {
        left: String,
        right: String,
    },
    Doctor {
        host: Option<String>,
        probe: bool,
        require: Option<plugness_types::Level>,
    },
    Run {
        blueprint: Option<String>,
        brief: Option<PathBuf>,
        /// Without it the model of the Blueprint's Class decides.
        host: Option<String>,
        golden: Option<String>,
        set: Vec<String>,
        timeout: Option<plugness_types::Duration>,
        host_args: Vec<OsString>,
    },
    ShellEnv {
        host: String,
        shell: String,
    },
    PackLock {
        check: bool,
    },
    Validate {
        frontend: Option<String>,
        ir: Option<PathBuf>,
        reproduce: bool,
        set: Vec<String>,
        blueprint: Option<String>,
    },
    Explain {
        code: String,
    },
    Plan {
        host: String,
        blueprint: Option<String>,
        set: Vec<String>,
    },
    Apply {
        host: String,
        blueprint: Option<String>,
        yes: bool,
        dry_run: bool,
    },
    Drift {
        host: Option<String>,
    },
    TrailVerify {
        head: Option<plugness_types::Sha256>,
    },
    TrailQuery {
        kind: Option<String>,
        session: Option<String>,
        task: Option<String>,
        from_seq: u64,
        limit: u32,
    },
    Help,
    Version,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub reason: &'static str,
}
fn usage(reason: &'static str) -> Usage {
    Usage { reason }
}
fn once<T>(slot: &mut Option<T>, value: T) -> Result<(), Usage> {
    if slot.replace(value).is_some() {
        Err(usage("option supplied more than once"))
    } else {
        Ok(())
    }
}
fn switch(slot: &mut bool, inline: Option<&str>) -> Result<(), Usage> {
    if inline.is_some() {
        return Err(usage("flag does not take a value"));
    }
    if *slot {
        return Err(usage("flag supplied more than once"));
    }
    *slot = true;
    Ok(())
}
fn value(args: &[OsString], index: &mut usize, inline: Option<&str>) -> Result<OsString, Usage> {
    let value = if let Some(inline) = inline {
        OsString::from(inline)
    } else {
        *index += 1;
        let next = args
            .get(*index)
            .ok_or_else(|| usage("option value missing"))?;
        if next.to_str().is_some_and(|text| text.starts_with('-')) {
            return Err(usage("option value missing"));
        }
        next.clone()
    };
    if value.is_empty() {
        return Err(usage("option value empty"));
    }
    Ok(value)
}
fn text(value: OsString) -> Result<String, Usage> {
    value
        .into_string()
        .map_err(|_| usage("option value must be UTF-8"))
}
fn frontend_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Parse arguments after the executable name. Path-valued arguments preserve
/// native OS strings; selector/operation text must be UTF-8. No flag is ignored.
pub fn parse<S: Into<OsString>>(arguments: impl IntoIterator<Item = S>) -> Result<Args, Usage> {
    let args: Vec<OsString> = arguments.into_iter().map(Into::into).collect();
    let (mut root, mut domain, mut frontend, mut ir, mut blueprint, mut code) =
        (None, None, None, None, None, None);
    let mut host = None;
    let (mut preset, mut target) = (None, None);
    let (mut force, mut write) = (false, false);
    let mut files = Vec::new();
    let (mut out, mut require) = (None, None);
    let mut probe = false;
    let mut operands = Vec::new();
    let (mut brief, mut golden, mut timeout, mut shell) = (None, None, None, None);
    let mut host_args = Vec::new();
    let mut head = None;
    let (mut kind, mut session, mut task, mut from_seq, mut limit) = (None, None, None, None, None);
    let (mut json, mut help, mut version, mut reproduce) = (false, false, false, false);
    let (mut yes, mut dry_run, mut check) = (false, false, false);
    let mut overrides = Vec::new();
    let mut command = None;
    let mut options = true;
    let mut index = 0;
    while index < args.len() {
        let argument = args[index]
            .to_str()
            .ok_or_else(|| usage("command or option must be UTF-8"))?;
        if options && argument == "--" {
            if command == Some("run") {
                host_args.extend_from_slice(&args[index + 1..]);
                break;
            }
            options = false;
            index += 1;
            continue;
        }
        if options && argument.starts_with('-') {
            let (flag, inline) = argument
                .split_once('=')
                .map_or((argument, None), |(flag, value)| (flag, Some(value)));
            match flag {
                "--brief" if command == Some("run") => {
                    once(&mut brief, PathBuf::from(value(&args, &mut index, inline)?))?
                }
                "--golden" if command == Some("run") => {
                    once(&mut golden, text(value(&args, &mut index, inline)?)?)?
                }
                "--timeout" if command == Some("run") => once(
                    &mut timeout,
                    text(value(&args, &mut index, inline)?)?
                        .parse()
                        .map_err(|_| usage("invalid timeout"))?,
                )?,
                "--shell" if command == Some("shell-env") => {
                    let name = text(value(&args, &mut index, inline)?)?;
                    if !["sh", "powershell", "cmd"].contains(&name.as_str()) {
                        return Err(usage("invalid shell"));
                    }
                    once(&mut shell, name)?;
                }
                "--root" => once(&mut root, PathBuf::from(value(&args, &mut index, inline)?))?,
                "--domain" => {
                    let domain_value = text(value(&args, &mut index, inline)?)?;
                    domain_value
                        .parse::<plugness_types::DomainId>()
                        .map_err(|_| usage("invalid domain"))?;
                    once(&mut domain, domain_value)?;
                }
                "--json" => switch(&mut json, inline)?,
                "--check" if matches!(command, Some("pack lock" | "fmt")) => {
                    switch(&mut check, inline)?
                }
                "--force" if command == Some("init") => switch(&mut force, inline)?,
                "--write" if command == Some("migrate") => switch(&mut write, inline)?,
                "--preset" if command == Some("init") => {
                    once(&mut preset, text(value(&args, &mut index, inline)?)?)?
                }
                "--to" if matches!(command, Some("migrate" | "convert")) => {
                    once(&mut target, text(value(&args, &mut index, inline)?)?)?
                }
                "--out" if matches!(command, Some("freeze" | "convert")) => {
                    once(&mut out, text(value(&args, &mut index, inline)?)?)?
                }
                "--probe" if command == Some("doctor") => switch(&mut probe, inline)?,
                "--require" if command == Some("doctor") => {
                    let level = text(value(&args, &mut index, inline)?)?;
                    let level = match level.as_str() {
                        "L1" => plugness_types::Level::L1,
                        "L2" => plugness_types::Level::L2,
                        "L3" => plugness_types::Level::L3,
                        _ => return Err(usage("invalid required level")),
                    };
                    once(&mut require, level)?;
                }
                "--frontend" if command == Some("init") => {
                    let name = text(value(&args, &mut index, inline)?)?;
                    if !frontend_name(&name) || name == "ir" {
                        return Err(usage("invalid frontend name"));
                    }
                    once(&mut frontend, name)?;
                }
                "--help" => switch(&mut help, inline)?,
                "--version" => switch(&mut version, inline)?,
                "--head" if command == Some("trail verify") => {
                    let supplied = text(value(&args, &mut index, inline)?)?;
                    let hash = supplied
                        .strip_prefix("sha256:")
                        .ok_or_else(|| usage("invalid head hash"))?
                        .parse::<plugness_types::Sha256>()
                        .map_err(|_| usage("invalid head hash"))?;
                    once(&mut head, hash)?;
                }
                "--type" if command == Some("trail query") => {
                    let supplied = text(value(&args, &mut index, inline)?)?;
                    if !plugness_ir::trail_record::valid_kind(&supplied) {
                        return Err(usage("invalid Trail record type"));
                    }
                    once(&mut kind, supplied)?;
                }
                "--session" | "--task" if command == Some("trail query") => {
                    let supplied = text(value(&args, &mut index, inline)?)?;
                    if supplied.chars().any(char::is_control) {
                        return Err(usage("invalid Trail record selector"));
                    }
                    once(
                        if flag == "--session" {
                            &mut session
                        } else {
                            &mut task
                        },
                        supplied,
                    )?;
                }
                "--from-seq" | "--limit" if command == Some("trail query") => {
                    let supplied = text(value(&args, &mut index, inline)?)?;
                    if !supplied.bytes().all(|byte| byte.is_ascii_digit()) {
                        return Err(usage("invalid Trail query number"));
                    }
                    let number = supplied
                        .parse::<u64>()
                        .map_err(|_| usage("invalid Trail query number"))?;
                    if flag == "--from-seq" {
                        if !(1..=plugness_ir::canonical::MAX_SAFE_INTEGER as u64).contains(&number)
                        {
                            return Err(usage("invalid Trail starting sequence"));
                        }
                        once(&mut from_seq, number)?;
                    } else {
                        if !(1..=1000).contains(&number) {
                            return Err(usage("invalid Trail query limit"));
                        }
                        once(&mut limit, number as u32)?;
                    }
                }
                "--host"
                    if matches!(command, Some("plan" | "apply" | "drift" | "doctor" | "run")) =>
                {
                    let name = text(value(&args, &mut index, inline)?)?;
                    if !["claude", "codex"].contains(&name.as_str()) {
                        return Err(usage("invalid host"));
                    }
                    once(&mut host, name)?;
                }
                "--blueprint" if matches!(command, Some("validate" | "plan" | "apply")) => {
                    let name = text(value(&args, &mut index, inline)?)?;
                    name.parse::<plugness_types::Name>()
                        .map_err(|_| usage("invalid Blueprint name"))?;
                    once(&mut blueprint, name)?;
                }
                "--set" if matches!(command, Some("validate" | "plan" | "run")) => {
                    let argument = text(value(&args, &mut index, inline)?)?;
                    crate::frontend_compile_params::SetArgument::parse(&argument)
                        .map_err(|_| usage("invalid set argument"))?;
                    overrides.push(argument);
                }
                "--yes" if matches!(command, Some("apply" | "fmt" | "migrate")) => {
                    switch(&mut yes, inline)?
                }
                "--dry-run" if command == Some("apply") => switch(&mut dry_run, inline)?,
                "--ir" if matches!(command, Some("plan" | "apply" | "run")) => {
                    once(&mut ir, PathBuf::from(value(&args, &mut index, inline)?))?;
                }
                "--frontend" | "--ir" | "--reproduce" if command == Some("validate") => {
                    match flag {
                        "--frontend" => {
                            let name = text(value(&args, &mut index, inline)?)?;
                            if !frontend_name(&name) {
                                return Err(usage("invalid frontend name"));
                            }
                            once(&mut frontend, name)?;
                        }
                        "--ir" => once(&mut ir, PathBuf::from(value(&args, &mut index, inline)?))?,
                        "--reproduce" => switch(&mut reproduce, inline)?,
                        _ => unreachable!(),
                    }
                }
                _ => return Err(usage("unknown or unsupported option")),
            }
        } else if command.is_none() {
            command = Some(match argument {
                "validate" => "validate",
                "plan" => "plan",
                "apply" => "apply",
                "drift" => "drift",
                "explain" => "explain",
                "trail" => "trail",
                "pack" => "pack",
                "init" => "init",
                "fmt" => "fmt",
                "migrate" => "migrate",
                "schema" => "schema",
                "freeze" => "freeze",
                "golden" => "golden",
                "convert" => "convert",
                "diff" => "diff",
                "doctor" => "doctor",
                "run" => "run",
                "shell-env" => "shell-env",
                _ => return Err(usage("unknown or unsupported command")),
            });
        } else if command == Some("run") && blueprint.is_none() {
            argument
                .parse::<plugness_types::Name>()
                .map_err(|_| usage("invalid Blueprint"))?;
            blueprint = Some(argument.into());
        } else if command == Some("shell-env") && host.is_none() {
            if !["claude", "codex"].contains(&argument) {
                return Err(usage("invalid host"));
            }
            host = Some(argument.into());
        } else if command == Some("golden") && argument == "verify" {
            command = Some("golden verify");
        } else if matches!(command, Some("diff" | "golden verify")) {
            operands.push(argument.to_owned());
        } else if command == Some("schema") && argument == "export" {
            command = Some("schema export");
        } else if matches!(command, Some("fmt" | "migrate")) {
            argument
                .parse::<plugness_types::ProjectPath>()
                .map_err(|_| usage("invalid source path"))?;
            if argument == "." || files.iter().any(|p| p == argument) {
                return Err(usage("invalid or duplicate source path"));
            }
            files.push(argument.to_owned());
        } else if command == Some("pack") && argument == "lock" {
            command = Some("pack lock");
        } else if command == Some("trail") && argument == "verify" {
            command = Some("trail verify");
        } else if command == Some("trail") && argument == "query" {
            command = Some("trail query");
        } else if command == Some("explain") && code.is_none() {
            if argument.len() != 8
                || !argument.starts_with("PLG-")
                || !argument.as_bytes()[4..].iter().all(u8::is_ascii_digit)
            {
                return Err(usage("explain requires a PLG-nnnn code"));
            }
            code = Some(argument.to_owned());
        } else {
            return Err(usage("unexpected positional argument"));
        }
        index += 1;
    }
    if help && version {
        return Err(usage("help and version are mutually exclusive"));
    }
    if command != Some("validate") && ir.is_some() && (!overrides.is_empty() || golden.is_some()) {
        return Err(usage("direct IR cannot use overrides, golden images or reproduction"));
    }
    let direct_ir = if command == Some("validate") {
        if ir.is_some() && frontend.is_none() {
            frontend = Some("ir".into());
        }
        None
    } else {
        ir.take()
    };
    let command = if help || args.is_empty() {
        Command::Help
    } else if version {
        Command::Version
    } else {
        match command {
            Some("init") => Command::Init {
                frontend,
                preset: preset.unwrap_or_else(|| "starter".into()),
                force,
            },
            Some("fmt") => Command::Format { files, check, yes },
            Some("migrate") => Command::Migrate {
                files,
                target: target.unwrap_or_else(|| "plugness/v1alpha1".into()),
                write,
                yes,
            },
            Some("schema export") => Command::SchemaExport,
            Some("freeze") => Command::Freeze { out },
            Some("golden verify") if operands.len() == 1 => Command::GoldenVerify {
                id: operands.remove(0),
            },
            Some("diff") if operands.len() == 2 => Command::Diff {
                left: operands.remove(0),
                right: operands.remove(0),
            },
            Some("convert") => {
                let frontend = target.ok_or_else(|| usage("destination frontend missing"))?;
                if !frontend_name(&frontend) || frontend == "ir" {
                    return Err(usage("invalid destination frontend"));
                }
                Command::Convert {
                    frontend,
                    out: out.ok_or_else(|| usage("destination missing"))?,
                }
            }
            Some("doctor") => Command::Doctor {
                host,
                probe,
                require,
            },
            Some("run") => {
                if blueprint.is_some() != brief.is_some() {
                    return Err(usage("run requires Blueprint and Brief together"));
                }
                if blueprint.is_none() && host.is_none() {
                    return Err(usage("run requires a Blueprint or launcher host"));
                }
                if golden.is_some() && !overrides.is_empty() {
                    return Err(usage("golden configuration cannot be overridden"));
                }
                Command::Run {
                    blueprint,
                    brief,
                    host,
                    golden,
                    set: overrides,
                    timeout,
                    host_args,
                }
            }
            Some("shell-env") => Command::ShellEnv {
                host: host.ok_or_else(|| usage("shell-env host missing"))?,
                shell: shell.unwrap_or_else(|| {
                    if cfg!(windows) {
                        "powershell".into()
                    } else {
                        "sh".into()
                    }
                }),
            },
            Some("pack lock") => Command::PackLock { check },
            Some("validate") => {
                if (frontend.as_deref() == Some("ir")) != ir.is_some() {
                    return Err(usage("--frontend ir and --ir must be supplied together"));
                }
                Command::Validate {
                    frontend,
                    ir,
                    reproduce,
                    set: overrides,
                    blueprint,
                }
            }
            Some("explain") => Command::Explain {
                code: code.ok_or_else(|| usage("explain code missing"))?,
            },
            Some("plan") => Command::Plan {
                host: host.ok_or_else(|| usage("plan host missing"))?,
                blueprint,
                set: overrides,
            },
            Some("apply") => Command::Apply {
                host: host.ok_or_else(|| usage("apply host missing"))?,
                blueprint,
                yes,
                dry_run,
            },
            Some("drift") => Command::Drift { host },
            Some("trail verify") => Command::TrailVerify { head },
            Some("trail query") => Command::TrailQuery {
                kind,
                session,
                task,
                from_seq: from_seq.unwrap_or(1),
                limit: limit.unwrap_or(100),
            },
            _ => return Err(usage("command missing")),
        }
    };
    Ok(Args {
        direct_ir,
        root,
        domain,
        json,
        command,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn m3_tools_golden_and_launcher_arguments_are_closed_and_preserved() {
        assert!(matches!(
            parse(["fmt", "a.yaml", "--check"]).unwrap().command,
            Command::Format { check: true, .. }
        ));
        assert!(matches!(
            parse(["schema", "export"]).unwrap().command,
            Command::SchemaExport
        ));
        assert!(matches!(
            parse(["migrate", "--to=plugness/v1alpha1", "--write", "--yes"])
                .unwrap()
                .command,
            Command::Migrate {
                write: true,
                yes: true,
                ..
            }
        ));
        assert!(matches!(
            parse(["convert", "--to=onto", "--out=expanded"])
                .unwrap()
                .command,
            Command::Convert { .. }
        ));
        assert!(matches!(
            parse(["doctor", "--probe", "--require=L2"])
                .unwrap()
                .command,
            Command::Doctor {
                probe: true,
                require: Some(plugness_types::Level::L2),
                ..
            }
        ));
        let launch = parse([
            "run",
            "--host=codex",
            "--",
            "--model",
            "m",
            "prompt with spaces",
        ])
        .unwrap();
        let Command::Run { host_args, .. } = launch.command else {
            panic!("run");
        };
        assert_eq!(
            host_args,
            vec![
                OsString::from("--model"),
                "m".into(),
                "prompt with spaces".into()
            ]
        );
        for args in [
            vec!["schema"],
            vec!["golden", "verify"],
            vec!["diff", "a"],
            vec!["diff", "a", "b", "c"],
            vec!["convert", "--to=ir", "--out=x"],
            vec!["fmt", "../escape"],
            vec!["fmt", "a.yaml", "a.yaml"],
            vec!["migrate", "--force"],
            vec!["doctor", "--require=L4"],
            vec!["run", "worker"],
            vec!["run", "--brief=job.yaml"],
            vec!["shell-env", "codex", "--shell=unknown"],
        ] {
            assert!(parse(args.clone()).is_err(), "{args:?}");
        }
    }
    #[test]
    fn pack_lock_flags_are_closed_and_check_is_explicit() {
        assert_eq!(
            parse(["pack", "lock"]).unwrap().command,
            Command::PackLock { check: false }
        );
        assert_eq!(
            parse(["pack", "lock", "--check", "--json"])
                .unwrap()
                .command,
            Command::PackLock { check: true }
        );
        for args in [
            vec!["pack"],
            vec!["pack", "show"],
            vec!["pack", "lock", "--check=true"],
            vec!["pack", "lock", "--check", "--check"],
            vec!["pack", "lock", "--write"],
        ] {
            assert!(parse(args).is_err());
        }
    }
    #[test]
    fn trail_query_defaults_and_filters_are_typed_and_preserved() {
        let defaults = parse(["trail", "query"]).unwrap();
        assert_eq!(defaults.domain, None); // The operation resolves environment context.
        assert_eq!(
            defaults.command,
            Command::TrailQuery {
                kind: None,
                session: None,
                task: None,
                from_seq: 1,
                limit: 100,
            }
        );
        let filtered = parse([
            "--root=workspace",
            "trail",
            "--domain=team",
            "query",
            "--type=decision",
            "--session",
            "session-1",
            "--task=task-2",
            "--from-seq",
            "42",
            "--limit=1000",
            "--json",
        ])
        .unwrap();
        assert_eq!(filtered.domain.as_deref(), Some("team"));
        assert!(filtered.json);
        assert_eq!(
            filtered.command,
            Command::TrailQuery {
                kind: Some("decision".into()),
                session: Some("session-1".into()),
                task: Some("task-2".into()),
                from_seq: 42,
                limit: 1000,
            }
        );
        assert_eq!(
            parse(["trail", "query", "--help"]).unwrap().command,
            Command::Help
        );
        assert!(parse(["trail", "query", "--from-seq=9007199254740991", "--limit=1"]).is_ok());
    }
    #[test]
    fn trail_query_rejects_bad_ranges_duplicates_and_unrelated_options() {
        for arguments in [
            vec!["trail", "query", "extra"],
            vec!["trail", "query", "--type=unknown"],
            vec!["trail", "query", "--type=Decision"],
            vec!["trail", "query", "--type=decision", "--type=decision"],
            vec!["trail", "query", "--session="],
            vec!["trail", "query", "--session=line\nbreak"],
            vec!["trail", "query", "--task=bad\tvalue"],
            vec!["trail", "query", "--session=a", "--session=b"],
            vec!["trail", "query", "--task=a", "--task=b"],
            vec!["trail", "query", "--from-seq=0"],
            vec!["trail", "query", "--from-seq=-1"],
            vec!["trail", "query", "--from-seq=+1"],
            vec!["trail", "query", "--from-seq=1.0"],
            vec!["trail", "query", "--from-seq=9007199254740992"],
            vec!["trail", "query", "--from-seq=18446744073709551616"],
            vec!["trail", "query", "--from-seq=1", "--from-seq=2"],
            vec!["trail", "query", "--limit=0"],
            vec!["trail", "query", "--limit=1001"],
            vec!["trail", "query", "--limit=1", "--limit=2"],
            vec!["trail", "query", "--limit"],
            vec!["trail", "query", "--attempt=a"],
            vec!["trail", "query", "--all"],
            vec!["trail", "query", "--head=sha256:bad"],
            vec!["trail", "query", "--host=claude"],
            vec!["trail", "query", "--yes"],
            vec!["trail", "--limit=1", "query"],
            vec!["validate", "--limit=1"],
        ] {
            assert!(parse(arguments.clone()).is_err(), "{arguments:?}");
        }
    }
    #[test]
    fn trail_verify_defaults_to_all_domains_and_accepts_wire_hash() {
        let all = parse(["trail", "verify"]).unwrap();
        assert_eq!(all.domain, None);
        assert_eq!(all.command, Command::TrailVerify { head: None });
        let hex = "a".repeat(64);
        for inline in [false, true] {
            let mut arguments = vec![
                "--root=workspace".to_owned(),
                "trail".into(),
                "--domain=team".into(),
                "verify".into(),
                "--json".into(),
            ];
            if inline {
                arguments.push(format!("--head=sha256:{hex}"));
            } else {
                arguments.extend(["--head".into(), format!("sha256:{hex}")]);
            }
            let actual = parse(arguments).unwrap();
            assert_eq!(actual.root, Some(PathBuf::from("workspace")));
            assert_eq!(actual.domain.as_deref(), Some("team"));
            assert!(actual.json);
            assert_eq!(
                actual.command,
                Command::TrailVerify {
                    head: Some(hex.parse().unwrap())
                }
            );
        }
        assert_eq!(
            parse(["trail", "verify", "--help"]).unwrap().command,
            Command::Help
        );
    }
    #[test]
    fn trail_verify_rejects_bad_subcommands_hashes_duplicates_and_other_flags() {
        let head = format!("--head=sha256:{}", "a".repeat(64));
        let bare = format!("--head={}", "a".repeat(64));
        let uppercase = format!("--head=sha256:{}", "A".repeat(64));
        for arguments in [
            vec!["trail"],
            vec!["trail", "unknown"],
            vec!["trail", "replay"],
            vec!["trail", "verify", "verify"],
            vec!["trail", "verify", "extra"],
            vec!["trail", "verify", "--head"],
            vec!["trail", "verify", "--head="],
            vec!["trail", "verify", "--head=sha256:abc"],
            vec!["trail", "verify", &bare],
            vec!["trail", "verify", &uppercase],
            vec!["trail", "verify", &head, &head],
            vec!["trail", &head, "verify"],
            vec!["trail", "verify", "--domain=a", "--domain=b"],
            vec!["trail", "verify", "--all"],
            vec!["trail", "verify", "--expected-head=x"],
            vec!["trail", "verify", "--host=claude"],
            vec!["trail", "verify", "--limit=10"],
            vec!["trail", "verify", "--yes"],
            vec!["trail", "verify", "--dry-run"],
            vec!["trail", "verify", "--frontend=ir"],
            vec!["validate", &head],
        ] {
            assert!(parse(arguments.clone()).is_err(), "{arguments:?}");
        }
    }
    #[test]
    fn apply_preserves_globals_selectors_and_confirmation_flags() {
        for host in ["claude", "codex"] {
            let actual = parse([
                "--root=workspace",
                "--domain=team",
                "apply",
                "--host",
                host,
                "--blueprint=worker",
                "--yes",
                "--dry-run",
                "--json",
            ])
            .unwrap();
            assert_eq!(actual.root, Some(PathBuf::from("workspace")));
            assert_eq!(actual.domain.as_deref(), Some("team"));
            assert!(actual.json);
            assert_eq!(
                actual.command,
                Command::Apply {
                    host: host.into(),
                    blueprint: Some("worker".into()),
                    yes: true,
                    dry_run: true
                }
            );
        }
        assert_eq!(
            parse(["apply", "--host=codex"]).unwrap().command,
            Command::Apply {
                host: "codex".into(),
                blueprint: None,
                yes: false,
                dry_run: false
            }
        );
        assert_eq!(parse(["apply", "--help"]).unwrap().command, Command::Help);
        assert_eq!(
            parse(["apply", "--version"]).unwrap().command,
            Command::Version
        );
    }
    #[test]
    fn apply_rejects_missing_repeated_and_unrelated_options() {
        for args in [
            vec!["apply"],
            vec!["apply", "--host"],
            vec!["apply", "--host="],
            vec!["apply", "--host=other"],
            vec!["apply", "--host=Claude"],
            vec!["apply", "--host=claude", "--host=codex"],
            vec!["apply", "--host=claude", "--blueprint=a", "--blueprint=b"],
            vec!["apply", "--host=claude", "--blueprint=BAD"],
            vec!["apply", "--host=claude", "--yes", "--yes"],
            vec!["apply", "--host=claude", "--dry-run", "--dry-run"],
            vec!["apply", "--host=claude", "--yes=true"],
            vec!["apply", "--host=claude", "--dry-run=false"],
            vec!["apply", "--host=claude", "--set=spec.instructions=work"],
            vec!["apply", "--host=claude", "--frontend=yaml"],
            vec!["apply", "--host=claude", "--ir=config.json", "--ir=x"],
            vec!["apply", "--host=claude", "--reproduce"],
            vec!["apply", "--host=claude", "worker"],
            vec!["--yes", "apply", "--host=claude"],
            vec!["plan", "--host=claude", "--yes"],
            vec!["validate", "--dry-run"],
        ] {
            assert!(parse(args.clone()).is_err(), "{args:?}");
        }
    }
    #[test]
    fn drift_keeps_optional_host_and_rejects_unrelated_options() {
        assert_eq!(
            parse(["drift"]).unwrap().command,
            Command::Drift { host: None }
        );
        for host in ["claude", "codex"] {
            let args = parse([
                "--root",
                "workspace",
                "--domain=team",
                "drift",
                "--host",
                host,
                "--json",
            ])
            .unwrap();
            assert_eq!(
                args.command,
                Command::Drift {
                    host: Some(host.into())
                }
            );
            assert_eq!(args.root, Some(PathBuf::from("workspace")));
            assert_eq!(args.domain.as_deref(), Some("team"));
            assert!(args.json);
            assert_eq!(
                parse(["drift", &format!("--host={host}")]).unwrap().command,
                Command::Drift {
                    host: Some(host.into())
                }
            );
        }
        for args in [
            vec!["drift", "--host"],
            vec!["drift", "--host="],
            vec!["drift", "--host", "other"],
            vec!["drift", "--host", "claude", "--host", "codex"],
            vec!["drift", "--blueprint", "worker"],
            vec!["drift", "--set", "spec.instructions=work"],
            vec!["drift", "--frontend", "ir"],
            vec!["drift", "--ir", "config.json"],
            vec!["drift", "--reproduce"],
            vec!["drift", "worker"],
            vec!["--host", "claude", "drift"],
        ] {
            assert!(parse(args.clone()).is_err(), "{args:?}");
        }
        assert_eq!(parse(["drift", "--help"]).unwrap().command, Command::Help);
        assert_eq!(
            parse(["drift", "--version"]).unwrap().command,
            Command::Version
        );
    }
    #[test]
    fn plan_requires_host_and_preserves_selectors_and_override_order() {
        for host in ["claude", "codex"] {
            let actual = parse([
                "--root=workspace",
                "--domain=team",
                "plan",
                "--host",
                host,
                "--set=Blueprint/worker:spec.instructions=first",
                "--blueprint=worker",
                "--json",
                "--set",
                "Blueprint/worker:spec.instructions=last=value",
            ])
            .unwrap();
            assert_eq!(actual.root, Some(PathBuf::from("workspace")));
            assert_eq!(actual.domain.as_deref(), Some("team"));
            assert!(actual.json);
            assert_eq!(
                actual.command,
                Command::Plan {
                    host: host.into(),
                    blueprint: Some("worker".into()),
                    set: vec![
                        "Blueprint/worker:spec.instructions=first".into(),
                        "Blueprint/worker:spec.instructions=last=value".into()
                    ],
                }
            );
        }
        assert_eq!(
            parse(["plan", "--host=codex"]).unwrap().command,
            Command::Plan {
                host: "codex".into(),
                blueprint: None,
                set: vec![]
            }
        );
        for args in [
            vec!["plan"],
            vec!["plan", "--host"],
            vec!["plan", "--host="],
            vec!["plan", "--host=Claude"],
            vec!["plan", "--host=other"],
            vec!["plan", "--host=claude", "--host=codex"],
            vec!["plan", "--host=claude", "--blueprint=a", "--blueprint=b"],
            vec!["plan", "--host=claude", "--frontend=yaml"],
            vec!["plan", "--host=claude", "--ir=config.json", "--ir=x"],
            vec!["plan", "--host=claude", "--reproduce"],
            vec!["plan", "--host=claude", "--set=invalid"],
            vec!["validate", "--host=claude"],
            vec!["--host=claude", "plan"],
        ] {
            assert!(parse(args.clone()).is_err(), "{args:?}");
        }
        assert_eq!(parse(["plan", "--help"]).unwrap().command, Command::Help);
        assert_eq!(
            parse(["plan", "--version"]).unwrap().command,
            Command::Version
        );
    }
    #[test]
    fn global_order_and_repeated_overrides_are_preserved() {
        let actual = parse([
            "--root",
            "project with spaces",
            "--json",
            "validate",
            "--frontend=yaml",
            "--domain",
            "default",
            "--set",
            "Blueprint/worker:spec.instructions=a=b",
            "--set=Blueprint/worker:spec.instructions=second",
            "--blueprint=worker",
            "--reproduce",
        ])
        .unwrap();
        assert_eq!(actual.root, Some(PathBuf::from("project with spaces")));
        assert_eq!(actual.domain.as_deref(), Some("default"));
        assert!(actual.json);
        let Command::Validate {
            frontend,
            ir,
            reproduce,
            set,
            blueprint,
        } = actual.command
        else {
            panic!("validate expected");
        };
        assert_eq!(frontend.as_deref(), Some("yaml"));
        assert_eq!(ir, None);
        assert!(reproduce);
        assert_eq!(blueprint.as_deref(), Some("worker"));
        assert_eq!(
            set,
            [
                "Blueprint/worker:spec.instructions=a=b",
                "Blueprint/worker:spec.instructions=second"
            ]
        );
    }
    #[test]
    fn direct_ir_routes_and_conflicts() {
        for args in [
            vec!["plan", "--host=codex", "--ir=config.json"],
            vec!["apply", "--host=codex", "--ir", "config.json"],
            vec!["run", "worker", "--brief=b.json", "--ir=config.json"],
        ] {
            assert_eq!(parse(args).unwrap().direct_ir, Some(PathBuf::from("config.json")));
        }
        assert!(parse(["validate", "--ir=config.json"]).is_ok());
        assert!(parse(["plan", "--host=codex", "--ir=x", "--set=a=b"]).is_err());
        assert!(parse(["run", "--host=codex", "--ir=x", "--golden=y"]).is_err());
    }
    #[test]
    fn usage_failures_are_explicit_and_never_echo_values() {
        for args in [
            vec!["validate", "--ir=x", "--ir=y"],
            vec!["validate", "--frontend=ir"],
            vec!["validate", "--frontend=yaml", "--ir=x"],
            vec!["validate", "--json", "--json"],
            vec!["validate", "--root=a", "--root=b"],
            vec!["validate", "--reproduce=true"],
            vec!["validate", "--set=secret-value"],
            vec!["validate", "--blueprint="],
            vec!["validate", "--frontend", "--json"],
            vec!["explain"],
            vec!["explain", "PLG-12"],
            vec!["explain", "PLG-3001", "extra"],
            vec!["plan"],
            vec!["--project-root=x", "validate"],
            vec!["--help", "--version"],
            vec!["validate", "--domain=BAD"],
            vec!["validate", "--frontend=Bad"],
        ] {
            let error = parse(args).unwrap_err();
            assert!(!format!("{error:?}").contains("secret-value"));
        }
    }
    #[test]
    fn help_version_and_code_syntax_do_not_require_project_context() {
        assert_eq!(parse(Vec::<String>::new()).unwrap().command, Command::Help);
        assert_eq!(
            parse(["validate", "--help"]).unwrap().command,
            Command::Help
        );
        assert_eq!(
            parse(["--json", "--version"]).unwrap().command,
            Command::Version
        );
        assert_eq!(
            parse(["explain", "PLG-9999", "--json"]).unwrap().command,
            Command::Explain {
                code: "PLG-9999".into()
            }
        );
        assert_eq!(
            parse(["validate"]).unwrap().command,
            Command::Validate {
                frontend: None,
                ir: None,
                reproduce: false,
                set: vec![],
                blueprint: None
            }
        );
    }
}
