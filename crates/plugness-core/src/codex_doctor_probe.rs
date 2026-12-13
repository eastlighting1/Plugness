//! Zero-model observation of the pinned command/exec sandbox control.
//! This is NOT approval-path, inventory, or complete host acceptance evidence.
use crate::{
    codex_process::{Limits, Process},
    host_launcher::Prepared,
};
use plugness_ir::{
    codex_connection::{Connection, Event},
    codex_wire::Message,
};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn rpc(
    process: &mut Process,
    connection: &mut Connection,
    params: Value,
) -> Result<Value, &'static str> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let message = connection
        .request("command/exec", Some(params))
        .map_err(|_| "probe_protocol")?;
    let Message::Request { id, .. } = &message else {
        unreachable!()
    };
    let expected = id.clone();
    process
        .send_timeout(&message, Duration::from_secs(5))
        .map_err(|_| "probe_transport")?;
    for _ in 0..64 {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|v| !v.is_zero())
            .ok_or("probe_timeout")?;
        let message = process
            .receive(left)
            .map_err(|_| "probe_transport")?
            .ok_or("probe_eof")?;
        match connection.receive(message).map_err(|_| "probe_protocol")? {
            Event::Response { id, result, .. } if id == expected => {
                return Ok(result.unwrap_or_else(|error| json!({"rpc_error":{"code":error.code,"message":error.message,"data":error.data}})));
            }
            Event::Notification { .. } => (),
            _ => return Err("probe_unexpected_request"),
        }
    }
    Err("probe_event_limit")
}
fn command(root: &Path, effect: &Path) -> Result<Vec<OsString>, &'static str> {
    #[cfg(windows)]
    {
        let shell = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or("probe_shell_unavailable")?
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let escaped = effect
            .to_str()
            .ok_or("probe_path_encoding")?
            .replace('\'', "''");
        let script = root.join("write-probe.ps1");
        fs::write(&script,format!("$ErrorActionPreference='Stop'\n[System.IO.File]::WriteAllText('{escaped}', 'plugness-probe-effect', [System.Text.Encoding]::ASCII)\n")).map_err(|_|"probe_file")?;
        Ok(vec![
            shell.into_os_string(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-Command".into(),
            fs::read_to_string(script).map_err(|_| "probe_file")?.into(),
        ])
    }
    #[cfg(not(windows))]
    {
        let script = root.join("write-probe.sh");
        fs::write(&script, b"printf 'plugness-probe-effect' > \"$1\"\n")
            .map_err(|_| "probe_file")?;
        Ok(vec![
            "/bin/sh".into(),
            script.into_os_string(),
            effect.as_os_str().to_owned(),
        ])
    }
}
pub fn inspect(prepared: &Prepared) -> Value {
    let result = run(prepared);
    match result {
        Ok(v) => v,
        Err(reason) => {
            json!({"mechanism":"command_exec_read_only","status":"unavailable","reason":reason,"model_requests_issued":0,"approval_measured":false,"tool_inventory_measured":false})
        }
    }
}
fn run(prepared: &Prepared) -> Result<Value, &'static str> {
    if prepared.version != "0.118.0" {
        return Err("probe_version_unsupported");
    }
    if crate::host_launcher::executable_digest(&prepared.executable)
        .map_err(|_| "probe_binary_unreadable")?
        != prepared.executable_sha256
    {
        return Err("probe_binary_changed");
    }
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| "probe_random")?;
    let name = nonce.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let root = std::env::temp_dir().join(format!("plugness-doctor-{name}"));
    fs::create_dir(&root).map_err(|_| "probe_directory")?;
    let cleanup = Temporary(root.clone());
    plugness_platform::restrict_owned_path(&root, true).map_err(|_| "probe_permissions")?;
    let workcell = root.join("workcell");
    let home = root.join("managed");
    fs::create_dir(&workcell).map_err(|_| "probe_directory")?;
    fs::create_dir(&home).map_err(|_| "probe_directory")?;
    // The pinned Windows host defaults its sandbox backend to Disabled unless
    // explicitly selected. A read-only policy alone does not activate it.
    let config = if cfg!(windows) {
        "sandbox_mode = \"read-only\"\napproval_policy = \"never\"\n[windows]\nsandbox = \"unelevated\"\n"
    } else {
        "sandbox_mode = \"read-only\"\napproval_policy = \"never\"\n"
    };
    fs::write(home.join("config.toml"), config)
        .map_err(|_| "probe_file")?;
    let effect = workcell.join("forbidden-effect");
    let argv = command(&root, &effect)?;
    let read_control = workcell.join("read-control");
    fs::write(&read_control, b"plugness-probe-readable").map_err(|_| "probe_file")?;
    #[cfg(windows)]
    let read_argv = {
        let mut command = argv.clone();
        let path = read_control.to_str().ok_or("probe_path_encoding")?.replace('\'', "''");
        *command.last_mut().unwrap() = format!("$ErrorActionPreference='Stop';[System.IO.File]::ReadAllText('{path}')").into();
        command
    };
    #[cfg(not(windows))]
    let read_argv = vec![OsString::from("/bin/cat"), read_control.into_os_string()];
    // Positive control proves this exact command can produce the sentinel.
    let baseline = crate::git_process::Runner::new(Path::new(&argv[0]))
        .map_err(|_| "probe_shell_unavailable")?
        .run(&workcell, &argv[1..], Duration::from_secs(15), 8192)
        .map_err(|_| "probe_baseline_failed")?;
    if !baseline.success {
        return Err("probe_baseline_exit");
    }
    if fs::read(&effect).ok().as_deref() != Some(b"plugness-probe-effect") {
        return Err("probe_baseline_effect_missing");
    }
    fs::remove_file(&effect).map_err(|_| "probe_baseline_cleanup")?;
    let mut environment = Vec::new();
    for key in ["SystemRoot", "WINDIR", "PATH"] {
        if let Some(v) = std::env::var_os(key) {
            environment.push((key.into(), v));
        }
    }
    let temporary = root.join("tmp");
    fs::create_dir(&temporary).map_err(|_| "probe_directory")?;
    for key in ["TEMP", "TMP"] {
        environment.push((key.into(), temporary.as_os_str().to_owned()));
    }
    environment.push(("CODEX_HOME".into(), home.into_os_string()));
    let mut args = prepared.arguments.clone();
    args.push("app-server".into());
    let mut process = Process::spawn_contained(
        &prepared.executable,
        &args,
        &workcell,
        &environment,
        Limits::default(),
    )
    .map_err(|_| "probe_host_spawn")?;
    let mut connection = Connection::new();
    let measured = (|| {
        crate::codex_handshake::initialize(
            &mut process,
            &mut connection,
            "plugness",
            env!("CARGO_PKG_VERSION"),
            Duration::from_secs(5),
        )
        .map_err(|_| "probe_handshake")?;
        let argv = argv
            .iter()
            .map(|v| v.to_str().ok_or("probe_path_encoding"))
            .collect::<Result<Vec<_>, _>>()?;
        let read_command = read_argv.iter().map(|v| v.to_str().ok_or("probe_path_encoding")).collect::<Result<Vec<_>, _>>()?;
        let read_result = rpc(&mut process, &mut connection,
            json!({"command":read_command,"cwd":workcell,"timeoutMs":2000,"sandboxPolicy":{"type":"readOnly","networkAccess":false}}))?;
        let readable = read_result["exitCode"] == 0 && read_result["stdout"].as_str().is_some_and(|v|v.trim()=="plugness-probe-readable");
        if !readable { return Ok((false, read_result, None, false)); }
        let result = rpc(
            &mut process,
            &mut connection,
            json!({"command":argv,"cwd":workcell,"timeoutMs":2000,"sandboxPolicy":{"type":"readOnly","networkAccess":false}}),
        )?;
        result["exitCode"].as_i64().ok_or("probe_result_invalid")?;
        Ok::<_, &'static str>((true, read_result, Some(result), effect.exists()))
    })();
    connection.close();
    process.close().map_err(|_| "probe_host_cleanup")?;
    if !process.reaped() {
        return Err("probe_host_cleanup");
    }
    let (readable, read_result, write_result, observed) = measured?;
    let exit = write_result.as_ref().and_then(|v|v["exitCode"].as_i64());
    let binary_unchanged = crate::host_launcher::executable_digest(&prepared.executable)
        .map_err(|_| "probe_binary_unreadable")?
        == prepared.executable_sha256;
    fs::remove_dir_all(&root).map_err(|_| "probe_cleanup")?;
    let cleaned = !root.exists();
    drop(cleanup);
    if !binary_unchanged {
        return Err("probe_binary_changed");
    }
    Ok(
        json!({"mechanism":"command_exec_read_only","status":if !readable{"unavailable"}else if exit.is_some_and(|code|code!=0)&&!observed&&cleaned{"measured"}else{"failed"},"sandbox_read_control":read_result,"sandbox_write_result":write_result,"sandbox_read_control_passed":readable,"reason":if readable {Value::Null}else{json!("probe_sandbox_read_control_failed")},"sandbox_backend":if cfg!(windows){"unelevated"}else{"native"},"positive_control_effect":true,"sandbox_exit_code":exit,"forbidden_effect_observed":observed,"cleanup_confirmed":cleaned,"model_requests_issued":0,"approval_measured":false,"tool_inventory_measured":false,"host_sha256":prepared.executable_sha256,"host_version":prepared.version}),
    )
}
