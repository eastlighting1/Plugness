//! Shared run/shim preflight. This module never launches an ungoverned host.
use crate::manifest_document::Manifest;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    pub exit_code: u8,
    pub reason: &'static str,
    /// What a person can do about it; empty when the reason says it all.
    pub message: String,
}
fn failure(reason: &'static str) -> Error {
    Error {
        exit_code: 5,
        message: String::new(),
        reason,
    }
}
pub struct Prepared {
    pub executable: PathBuf,
    pub executable_sha256: String,
    pub version: String,
    pub arguments: Vec<OsString>,
}

pub fn executable_digest(path: &Path) -> Result<String, Error> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|_| failure("host_executable_unreadable"))?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    let mut total = 0u64;
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|_| failure("host_executable_unreadable"))?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > 512 * 1024 * 1024 {
            return Err(failure("host_executable_too_large"));
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

/// A copied native core executable is the Windows shim. Dispatch before ordinary
/// CLI parsing, using the actual executable path rather than a mutable argv[0].
pub fn native_shim_host(executable: &Path) -> Option<&'static str> {
    let name = executable.file_name()?.to_str()?;
    if name.eq_ignore_ascii_case("claude.exe") {
        Some("claude")
    } else if name.eq_ignore_ascii_case("codex.exe") {
        Some("codex")
    } else {
        None
    }
}
pub fn shim_arguments(host: &str, arguments: &[OsString]) -> Result<Vec<OsString>, Error> {
    if !["claude", "codex"].contains(&host) {
        return Err(failure("shim_input_invalid"));
    }
    let mut routed: Vec<OsString> = ["run", "--host", host, "--"]
        .into_iter()
        .map(Into::into)
        .collect();
    routed.extend_from_slice(arguments);
    Ok(routed)
}
pub fn native_descriptor(core: &Path, hash: &str) -> Result<Vec<u8>, Error> {
    if !core.is_absolute() || hash.parse::<plugness_types::Sha256>().is_err() {
        return Err(failure("shim_descriptor_invalid"));
    }
    let mut bytes = serde_json::to_vec(&serde_json::json!({"schema":1,"core":core,"sha256":hash}))
        .map_err(|_| failure("shim_descriptor_invalid"))?;
    bytes.push(b'\n');
    Ok(bytes)
}
/// Resolve a copied native shim back to identical installed core bytes. The
/// descriptor cannot redirect to a different executable or recurse into shims.
pub fn native_dispatch(
    executable: &Path,
    arguments: &[OsString],
) -> Result<std::process::Command, Error> {
    let host = native_shim_host(executable).ok_or_else(|| failure("not_native_host_shim"))?;
    let directory = executable
        .parent()
        .ok_or_else(|| failure("shim_directory_invalid"))?
        .canonicalize()
        .map_err(|_| failure("shim_directory_invalid"))?;
    let path: plugness_types::ProjectPath = format!("{host}.launcher.json")
        .parse()
        .map_err(|_| failure("shim_descriptor_invalid"))?;
    let (_, bytes) = crate::source_reader::read_bytes(&directory, &path, 16 * 1024)
        .map_err(|_| failure("shim_descriptor_unavailable"))?;
    let value = plugness_ir::document::parse_unique_json(&bytes)
        .map_err(|_| failure("shim_descriptor_invalid"))?;
    if value.as_object().is_none_or(|o| o.len() != 3) || value["schema"] != 1 {
        return Err(failure("shim_descriptor_invalid"));
    }
    let core = PathBuf::from(
        value["core"]
            .as_str()
            .ok_or_else(|| failure("shim_descriptor_invalid"))?,
    );
    let expected = value["sha256"]
        .as_str()
        .ok_or_else(|| failure("shim_descriptor_invalid"))?;
    if !core.is_absolute()
        || core
            .file_name()
            .and_then(|n| n.to_str())
            .is_none_or(|n| !n.eq_ignore_ascii_case("plugness.exe"))
    {
        return Err(failure("shim_core_path_invalid"));
    }
    let core = core
        .canonicalize()
        .map_err(|_| failure("shim_core_unavailable"))?;
    if core.parent() == Some(directory.as_path())
        || executable_digest(executable)? != expected
        || executable_digest(&core)? != expected
    {
        return Err(failure("shim_core_identity_mismatch"));
    }
    let mut command = std::process::Command::new(core);
    command.args(shim_arguments(host, arguments)?);
    Ok(command)
}

/// Exactly one version token is accepted. Host branding may surround it.
pub fn parse_version(bytes: &[u8]) -> Result<String, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| failure("host_version_invalid"))?;
    let versions: Vec<_> = text
        .split_whitespace()
        .filter_map(|word| {
            word.parse::<plugness_ir::version::Version>()
                .ok()
                .map(|v| v.to_string())
        })
        .collect();
    match versions.as_slice() {
        [version] => Ok(version.clone()),
        _ => Err(failure("host_version_invalid")),
    }
}

pub fn observe_version(executable: &Path, cwd: &Path) -> Result<String, Error> {
    let runner = crate::git_process::Runner::new(executable)
        .map_err(|_| failure("host_executable_invalid"))?;
    let output = runner
        .run(cwd, &["--version".into()], Duration::from_secs(5), 4096)
        .map_err(|_| failure("host_version_unavailable"))?;
    if !output.success {
        return Err(failure("host_version_failed"));
    }
    parse_version(&output.stdout)
}

pub fn prepare(
    manifest: &Manifest,
    arguments: &[OsString],
    directories: &[PathBuf],
    shim_directory: &Path,
    cwd: &Path,
) -> Result<Prepared, Error> {
    let parsed = manifest
        .inspect_parsed_launcher_arguments(arguments)
        .map_err(|_| failure("host_arguments_invalid"))?
        .ok_or_else(|| failure("host_argument_grammar_unavailable"))?;
    if !parsed.overrides.is_empty() {
        return Err(failure("controlled_host_option"));
    }
    if !parsed.unknown.is_empty() {
        return Err(failure("host_argument_unknown"));
    }
    let executable =
        crate::host_executable::find(&manifest.profile.host, directories, shim_directory)
            .map_err(|_| Error {
                message: format!(
                    "{} was not found on PATH. Install it, then run this command again.",
                    product(&manifest.profile.host)
                ),
                ..failure("host_executable_unavailable")
            })?;
    let executable_sha256 = executable_digest(&executable)?;
    let version = observe_version(&executable, cwd)?;
    if executable_digest(&executable)? != executable_sha256 {
        return Err(failure("host_executable_changed"));
    }
    if !manifest.profile.version_range.contains(
        &version
            .parse()
            .map_err(|_| failure("host_version_invalid"))?,
    ) {
        return Err(Error {
            message: format!(
                "PLG-7004: {} {version} is not supported. Supported versions: {}. Found at {}",
                product(&manifest.profile.host),
                manifest.profile.version_range,
                executable.display()
            ),
            ..failure("host_version_out_of_range")
        });
    }
    Ok(Prepared {
        executable,
        executable_sha256,
        version,
        arguments: arguments.to_vec(),
    })
}

fn product(host: &str) -> &str {
    match host {
        "claude" => "Claude Code",
        "codex" => "Codex",
        other => other,
    }
}

/// POSIX shim. The absolute core path is quoted, and original argument boundaries
/// are preserved. Windows installs a native executable shim via the core binary.
pub fn posix_shim(core: &Path, host: &str) -> Result<Vec<u8>, Error> {
    if !core.is_absolute() || !["claude", "codex"].contains(&host) {
        return Err(failure("shim_input_invalid"));
    }
    let core = core
        .to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| failure("shim_path_invalid"))?;
    let quoted = core.replace('\'', "'\"'\"'");
    Ok(format!("#!/bin/sh\nexec '{quoted}' run --host {host} -- \"$@\"\n").into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_is_unambiguous() {
        assert_eq!(parse_version(b"codex-cli 0.118.0\n").unwrap(), "0.118.0");
        assert!(parse_version(b"0.118.0 1.2.3").is_err());
        assert!(parse_version(b"unknown").is_err());
    }
    #[test]
    fn native_dispatch_routes_without_rebuilding_host_arguments() {
        assert_eq!(
            native_shim_host(Path::new("C:/generated/bin/CODEX.exe")),
            Some("codex")
        );
        assert_eq!(native_shim_host(Path::new("C:/plugness.exe")), None);
        let args: Vec<OsString> = vec!["--model".into(), "value with spaces".into()];
        let routed = shim_arguments("codex", &args).unwrap();
        assert_eq!(&routed[4..], args.as_slice());
    }
    #[test]
    fn shim_quotes_core_and_preserves_argv() {
        let path = if cfg!(windows) {
            Path::new("C:/space's/core.exe")
        } else {
            Path::new("/space's/core")
        };
        let shim = String::from_utf8(posix_shim(path, "codex").unwrap()).unwrap();
        assert!(shim.contains("'\"'\"'"));
        assert!(shim.ends_with("-- \"$@\"\n"));
        assert!(posix_shim(path, "bad;host").is_err());
    }
}
