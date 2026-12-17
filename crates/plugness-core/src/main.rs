use std::io::Write;
fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.len()==1 && arguments[0]=="--internal-task-worker" {
        use std::io::Read;
        let mut input = Vec::new();
        let read = std::io::stdin().take(1024 * 1024).read_to_end(&mut input);
        let out = plugness_core::task_work::worker(if read.is_ok() { &input } else { &[] });
        let _ = writeln!(std::io::stdout(), "{}", serde_json::json!({"data":out.data,"diagnostics":out.diagnostics,"text":out.text}));
        std::process::exit(i32::from(out.exit_code));
    }
    if arguments.len()==1 && arguments[0]=="--internal-session" {
        use std::io::Read;
        let mut input = Vec::new();
        let read = std::io::stdin().take(1024 * 1024).read_to_end(&mut input);
        let out = plugness_core::session_launch::child(if read.is_ok() { &input } else { &[] });
        let _ = std::io::stdout().write_all(out.stdout.as_bytes());
        std::process::exit(i32::from(out.exit_code));
    }
    if arguments.len()==1 && arguments[0]=="--internal-egress-worker" {
        std::process::exit(if plugness_core::egress_runtime::worker_main().is_ok(){0}else{1});
    }
    if arguments
        .first()
        .is_some_and(|a| a == "--internal-ledger-conformance-hold")
    {
        let result = if arguments.len() == 3 {
            arguments[2]
                .to_str()
                .ok_or("fault_nonce".to_string())
                .and_then(|nonce| {
                    plugness_core::multiagent::ledger_suite::crash_worker(
                        std::path::Path::new(&arguments[1]),
                        nonce,
                    )
                })
        } else {
            Err("fault_arguments".to_string())
        };
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    if arguments
        .first()
        .is_some_and(|a| a == "--internal-backend-conformance")
    {
        let result = if arguments.len() == 3 {
            arguments[2]
                .to_str()
                .ok_or("fault_operation")
                .and_then(|op| {
                    plugness_core::backend_fault::worker(std::path::Path::new(&arguments[1]), op)
                })
        } else {
            Err("fault_arguments")
        };
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    if let Ok(executable) = std::env::current_exe() {
        if plugness_core::host_launcher::native_shim_host(&executable).is_some() {
            match plugness_core::host_launcher::native_dispatch(&executable, &arguments) {
                Ok(mut command) => match command.status() {
                    Ok(status) => std::process::exit(status.code().unwrap_or(5)),
                    Err(_) => {
                        eprintln!("host shim core launch failed");
                        std::process::exit(5);
                    }
                },
                Err(error) => {
                    eprintln!("{}", error.reason);
                    std::process::exit(i32::from(error.exit_code));
                }
            }
        }
    }
    if plugness_core::claude_hook_runtime::is_hook(&arguments) {
        // One hook invocation is one process. A stalled stdin/backend cannot
        // outlive the hook budget and accidentally default to permission.
        if std::thread::Builder::new()
            .name("hook-watchdog".into())
            .spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(1900));
                let reply=plugness_core::claude_hook_runtime::deny("hook_timeout");
                if let Ok(bytes)=serde_json::to_vec(&reply.value){let mut output=std::io::stdout().lock();let _=output.write_all(&bytes);let _=output.flush();}
                eprintln!("PLG-9001 hook_timeout");
                std::process::exit(2);
            })
            .is_err()
        {
            std::process::exit(2);
        }
        use std::io::Read;
        let mut bytes = Vec::new();
        let read = std::io::stdin()
            .take(plugness_core::claude_hook_runtime::MAX_PAYLOAD as u64 + 1)
            .read_to_end(&mut bytes);
        let reply = if read.is_err() {
            plugness_core::claude_hook_runtime::deny("hook_input_failed")
        } else if bytes.len() > plugness_core::claude_hook_runtime::MAX_PAYLOAD {
            plugness_core::claude_hook_runtime::deny("hook_payload_too_large")
        } else {
            std::panic::catch_unwind(|| {
                plugness_core::claude_hook_runtime::command(&arguments, &bytes)
            })
            .unwrap_or_else(|_| plugness_core::claude_hook_runtime::deny("hook_internal_failure"))
        };
        let bytes = serde_json::to_vec(&reply.value).unwrap_or_default();
        let _ = std::io::stdout().lock().write_all(&bytes);
        std::process::exit(i32::from(reply.exit_code));
    }
    let output = plugness_core::cli_operation::run(arguments);
    if std::io::stdout()
        .lock()
        .write_all(output.stdout.as_bytes())
        .is_err()
        || std::io::stderr()
            .lock()
            .write_all(output.stderr.as_bytes())
            .is_err()
    {
        std::process::exit(1);
    }
    std::process::exit(i32::from(output.exit_code));
}
