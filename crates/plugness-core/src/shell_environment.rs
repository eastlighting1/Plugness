//! Read-only shell environment rendering. Never prints inherited secret values.
use serde_json::{Value, json};
use std::path::Path;
pub fn render(root: &Path, host: &str, shell: &str) -> Result<(Value, String), &'static str> {
    if !["claude", "codex"].contains(&host) || !["sh", "powershell", "cmd"].contains(&shell) {
        return Err("invalid_shell_environment_arguments");
    }
    let root = root
        .canonicalize()
        .map_err(|_| "project_root_unavailable")?;
    let path = root.join(".plugness/generated/bin");
    let shim = path.join(if cfg!(windows) {
        format!("{host}.exe")
    } else {
        host.into()
    });
    if !shim.is_file() {
        return Err("host_launcher_missing");
    }
    let path = path
        .to_str()
        .ok_or("non_unicode_project_path")?
        .trim_start_matches("\\\\?\\");
    if path.chars().any(char::is_control) {
        return Err("invalid_shell_path");
    }
    let text = match shell {
        "sh" => format!(
            "export PATH='{}':\"$PATH\"\n",
            path.replace('\'', "'\"'\"'")
        ),
        "powershell" => format!(
            "$env:PATH = '{}' + [IO.Path]::PathSeparator + $env:PATH\n",
            path.replace('\'', "''")
        ),
        "cmd" => {
            // cmd expansion and delayed expansion are not neutralizable by
            // quotes alone; refuse rather than print executable interpolation.
            if path.contains(['%', '!', '"', '^', '&', '|', '<', '>']) {
                return Err("path_not_representable_in_cmd");
            }
            format!("set \"PATH={path};%PATH%\"\n")
        }
        _ => unreachable!(),
    };
    Ok((
        json!({"shell":shell,"variables":{"PATH":path},"unset":[],"path_operation":"prepend","host":host}),
        text,
    ))
}
