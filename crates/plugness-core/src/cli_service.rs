//! CLI syntax maps directly to the shared operation catalogue.
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, ffi::OsString, path::PathBuf};
pub struct Request {
    pub root: Option<PathBuf>,
    pub domain: Option<String>,
    pub json: bool,
    pub method: String,
    pub params: Value,
}
pub fn execute(request: Request) -> crate::cli_output::Output {
    use crate::clock::Clock;
    let run = || -> Result<Value, (u8, String)> {
        let cwd = std::env::current_dir().map_err(|_| (1, "working_directory".into()))?;
        let environment = std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from);
        let root = crate::cli_operation::project_root(
            &cwd,
            request.root.as_deref(),
            environment.as_deref(),
        )
        .map_err(|e| (2, e.into()))?;
        let domain = resolve_domain(&root, request.domain.as_deref()).map_err(|e| (2, e.into()))?;
        let clock = crate::clock::ProcessClock::from_environment()
            .and_then(|c| c.now_ms())
            .map_err(|e| (1, e.into()))?;
        if request.method == "serve.start" {
            use std::io::Write;
            let signal = plugness_platform::ConsoleShutdown::install()
                .map_err(|_| (1, "shutdown_handler_unavailable".into()))?;
            let host = request.params["host"].as_str();
            if host.is_some_and(|host| !matches!(host, "claude" | "codex")) {
                return Err((2, "invalid host".into()));
            }
            crate::service_api::serve_with_workers(
                &root,
                &domain,
                signal.flag(),
                host,
                |endpoint, pid| {
                    let data = json!({"started":true,"pid":pid,"endpoint":endpoint});
                    let text = if request.json {
                        crate::service_api::ok(data).to_string()
                    } else {
                        format!("Plugness daemon {pid}: {endpoint}")
                    };
                    let _ = writeln!(std::io::stdout(), "{text}");
                    let _ = std::io::stdout().flush();
                },
            )
            .map_err(|e| (1, e.message))?;
            return Ok(Value::Null);
        }
        if request.method == "mcp" {
            let session =
                std::env::var("PLUGNESS_SESSION").map_err(|_| (3, "session_required".into()))?;
            crate::mcp_server::stdio_with_tools_only(&root, &domain, &session, request.params["tools_only"] == true).map_err(|e| (3, e.message))?;
            return Ok(Value::Null);
        }
        // A session belongs to the process that starts it, also next to a daemon.
        if request.method == "session.resume" {
            return crate::service_api::local_call(&root, &domain, &request.method, &request.params, clock)
                .map_err(|e| (rpc_exit_code(&request.method, &e), e.message));
        }
        if let Some(response) =
            crate::ipc_client::call_if_running(&root, &domain, &request.method, &request.params)
                .map_err(|e| (rpc_exit_code(&request.method, &e), e.message))?
        {
            return Ok(response);
        }
        crate::service_api::local_call(&root, &domain, &request.method, &request.params, clock)
            .map_err(|e| (rpc_exit_code(&request.method, &e), e.message))
    };
    let (code, envelope) = match run() {
        Ok(v) => {
            let code = exit_code(&request.method, &v);
            (code, v)
        }
        Err((code, reason)) => (
            code,
            json!({"schema":1,"status":"error","data":{"reason":reason},"diagnostics":[]}),
        ),
    };
    if matches!(request.method.as_str(), "serve.start" | "mcp") {
        return crate::cli_output::Output {
            exit_code: code,
            stdout: String::new(),
            stderr: if code == 0 {
                String::new()
            } else {
                format!(
                    "{}\n",
                    envelope["data"]["reason"]
                        .as_str()
                        .unwrap_or("service_failed")
                )
            },
        };
    }
    crate::cli_output::Output {
        exit_code: code,
        stdout: if request.json {
            format!("{envelope}\n")
        } else if let Some(table) = match request.method.as_str() {
            "ledger.list" => task_table(&envelope["data"]),
            "approval.list" => crate::trail_text::approvals(&envelope["data"]),
            "ledger.show" => crate::trail_text::task(&envelope["data"]),
            _ => None,
        } {
            table
        } else {
            format!(
                "{}\n",
                serde_json::to_string_pretty(&envelope["data"]).unwrap_or_default()
            )
        },
        stderr: String::new(),
    }
}
/// `ledger ls` for people. `--json` keeps every field.
fn task_table(data: &Value) -> Option<String> {
    let mut rows = vec![["TASK", "TYPE", "HANDLE", "STATE", "ATTEMPT", "COST"].map(str::to_owned)];
    for task in data["tasks"].as_array()? {
        let text = |key: &str| task[key].as_str().unwrap_or("-").to_owned();
        let cost = task["cost_usd"].as_str().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let state = match task["reason"].as_str() {
            Some(reason) => format!("{} ({reason})", text("state")),
            None => text("state"),
        };
        let owner = task["handle"].as_str().or(task["blueprint"].as_str()).unwrap_or("-");
        rows.push([text("task_id"), text("task_type"), owner.to_owned(), state, task["attempt_count"].to_string(), format!("${cost:.2}")]);
    }
    let width: Vec<usize> = (0..6).map(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0)).collect();
    let mut out = String::new();
    for row in &rows {
        let line: Vec<String> = row.iter().zip(&width).map(|(cell, w)| format!("{cell:<w$}")).collect();
        out.push_str(line.join("  ").trim_end());
        out.push('\n');
    }
    if data["complete"] == false {
        out.push_str(&format!("More tasks: --cursor {}\n", data["cursor"].as_str().unwrap_or_default()));
    }
    Some(out)
}
pub fn resolve_domain(
    root: &std::path::Path,
    explicit: Option<&str>,
) -> Result<plugness_types::DomainId, &'static str> {
    if let Some(value) = explicit
        .map(str::to_string)
        .or_else(|| std::env::var("PLUGNESS_DOMAIN").ok())
    {
        return value.parse().map_err(|_| "invalid_domain");
    }
    let ir = crate::development_ops::document(root)?;
    let project = ir["resources"]
        .as_array()
        .and_then(|r| r.iter().find(|r| r["kind"] == "Project"))
        .ok_or("project_absent")?;
    project["spec"]["default_domain"]
        .as_str()
        .ok_or("domain_required")?
        .parse()
        .map_err(|_| "invalid_domain")
}
fn rpc_exit_code(method: &str, error: &plugness_ir::ipc_wire::RpcError) -> u8 {
    if error.code == -32602 {
        2
    } else if method == "knowledge.build"
        && matches!(
            error.message.as_str(),
            "configuration_invalid" | "configuration_unstable"
        )
    {
        3
    } else {
        1
    }
}
fn exit_code(method: &str, envelope: &Value) -> u8 {
    if method == "reader.query" && envelope["data"]["status"] == "error" {
        return if envelope["data"]["cause"] == "config_error" {
            3
        } else {
            1
        };
    }
    if envelope["status"] == "error" {
        if method == "knowledge.build"
            && matches!(
                envelope["data"]["reason"].as_str(),
                Some(
                    "resource_missing"
                        | "invalid_sources"
                        | "invalid_chunking"
                        | "invalid_source"
                        | "source_outside_root"
                        | "source_symlink"
                )
            )
        {
            return 3;
        }
        return if method.starts_with("live.") || method == "control.send" {
            3
        } else {
            1
        };
    }
    if matches!(method, "backend.test" | "ext.test") && envelope["data"]["passed"] != true {
        return 1;
    }
    if method == "trail.replay"
        && envelope["data"]["mismatches"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    {
        return 1;
    }
    if method == "task.collect" && envelope["data"]["state"] == "failed" {
        return 7;
    }
    0
}
pub fn parse(args: &[OsString]) -> Option<Result<Request, &'static str>> {
    let names = [
        "read",
        "serve",
        "mcp",
        "live",
        "control",
        "approve",
        "deny",
        "ledger",
        "task",
        "hub",
        "cache",
        "backend",
        "ext",
        "conformance",
        "pack",
        "explain",
        "run",
        "trail",
        "knowledge",
        "watch",
    ];
    let mut first = 0;
    while first < args.len() {
        match args[first].to_str()? {
            "--root" | "--domain" => first += 2,
            "--json" => first += 1,
            s if s.starts_with("--root=") || s.starts_with("--domain=") => first += 1,
            _ => break,
        }
    }
    if !args
        .get(first)
        .and_then(|s| s.to_str())
        .is_some_and(|s| names.contains(&s))
    {
        return None;
    }
    if args[first] == "pack" && args.get(first + 1).is_some_and(|s| s == "lock") {
        return None;
    }
    if args[first] == "explain" && !args.iter().any(|s| s == "--compile" || s == "--rule") {
        return None;
    }
    if args[first] == "run" && !args.iter().any(|s| s == "--resume") {
        return None;
    }
    if args[first] == "trail" && args.get(first + 1).is_none_or(|s| s != "replay") {
        return None;
    }
    Some(parse_known(args))
}
fn parse_known(args: &[OsString]) -> Result<Request, &'static str> {
    let mut positional = Vec::new();
    let mut flags: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut root = None;
    let mut domain = None;
    let mut json_mode = false;
    let mut i = 0;
    while i < args.len() {
        let text = args[i].to_str().ok_or("UTF-8 argument required")?;
        if let Some(option) = text
            .strip_prefix("--")
            .or_else(|| (text == "-k").then_some("k"))
        {
            let (key, inline) = option
                .split_once('=')
                .map_or((option, None), |(k, v)| (k, Some(v)));
            if key == "json" {
                if inline.is_some() || json_mode {
                    return Err("duplicate flag");
                }
                json_mode = true;
            } else if ["list", "dry-run", "no-normalize", "compile", "tools-only"].contains(&key) {
                if inline.is_some() || flags.insert(key.into(), vec!["true".into()]).is_some() {
                    return Err("duplicate flag");
                }
            } else {
                let value = if let Some(v) = inline {
                    v.to_string()
                } else {
                    i += 1;
                    args.get(i)
                        .and_then(|v| v.to_str())
                        .filter(|v| !v.starts_with("--"))
                        .ok_or("missing option value")?
                        .to_string()
                };
                if value.is_empty() {
                    return Err("empty option value");
                }
                match key {
                    "root" => {
                        if root.replace(PathBuf::from(value)).is_some() {
                            return Err("duplicate root");
                        }
                    }
                    "domain" => {
                        if domain.replace(value).is_some() {
                            return Err("duplicate domain");
                        }
                    }
                    _ => flags.entry(key.into()).or_default().push(value),
                }
            }
        } else {
            positional.push(text.to_string());
        }
        i += 1;
    }
    let cmd = positional.first().ok_or("command required")?.as_str();
    let sub = positional.get(1).map(String::as_str).unwrap_or("");
    let mut p = Map::new();
    let (method, allowed, count) = match (cmd, sub) {
        ("serve", "") => ("serve.start", "host", 1),
        ("mcp", "") => ("mcp", "tools-only", 1),
        ("pack", "list") => ("pack.list", "", 2),
        ("pack", "show" | "eject") => {
            put_pos(&mut p, "name", &positional, 2)?;
            (
                if sub == "show" {
                    "pack.show"
                } else {
                    "pack.eject"
                },
                "version",
                3,
            )
        }
        ("explain", "") => ("config.explain", "rule session compile", 1),
        ("run", "") => ("session.resume", "resume timeout", 1),
        ("trail", "replay") => {
            put_pos(&mut p, "session", &positional, 2)?;
            ("trail.replay", "", 3)
        }
        ("read", op)
            if [
                "role",
                "effective_config",
                "provenance",
                "run_config",
                "diagnostics",
                "list",
            ]
            .contains(&op) =>
        {
            p.insert("operation".into(), json!(op));
            (
                "reader.query",
                "role phase condition context include rule key attempt kind filter cursor snapshot config limit params",
                2,
            )
        }
        ("live", "get") => ("live.get", "scope id", 2),
        ("live", "history") => ("live.history", "scope id from limit", 2),
        ("live", "set") => {
            put_pos(&mut p, "key_path", &positional, 2)?;
            p.insert(
                "value".into(),
                parse_json(positional.get(3).ok_or("value required")?)?,
            );
            ("live.set", "scope id approval", 4)
        }
        ("control", op) if ["stop", "pause", "resume", "steer", "change-class"].contains(&op) => {
            p.insert("command".into(), json!(op));
            put_pos(&mut p, "session", &positional, 2)?;
            let count = if op == "steer" || op == "change-class" {
                put_pos(
                    &mut p,
                    if op == "steer" { "text" } else { "class" },
                    &positional,
                    3,
                )?;
                4
            } else {
                3
            };
            ("control.send", "clear-steer", count)
        }
        ("approve", _) if flags.contains_key("list") => ("approval.list", "list session", 1),
        ("approve" | "deny", _) => {
            put_pos(&mut p, "request_id", &positional, 1)?;
            p.insert(
                "decision".into(),
                json!(if cmd == "approve" { "approve" } else { "deny" }),
            );
            ("approval.decide", if cmd == "approve" { "reason blueprint" } else { "reason" }, 2)
        }
        ("ledger", "ls") => ("ledger.list", "state parent limit cursor", 2),
        ("ledger", "show") => {
            put_pos(&mut p, "task_id", &positional, 2)?;
            ("ledger.show", "", 3)
        }
        ("task", "delegate") => (
            "task.delegate",
            "blueprint task-type goal input done scope budget base-commit",
            2,
        ),
        ("task", "submit") => (
            "task.submit",
            "text task-type input done scope base-commit",
            2,
        ),
        ("task", "collect" | "cancel" | "accept" | "changes") => {
            put_pos(&mut p, "task_id", &positional, 2)?;
            match sub {
                "collect" => ("task.collect", "", 3),
                "cancel" => ("task.cancel", "", 3),
                "accept" => ("task.accept", "attempt rationale", 3),
                _ => ("task.request_changes", "mode changes", 3),
            }
        }
        ("hub", "send") => ("hub.send", "to type payload payload-file task", 2),
        ("cache", "purge") => ("cache.purge", "blueprint older-than", 2),
        ("knowledge", "build") => {
            if positional.len() == 3 {
                put_pos(&mut p, "name", &positional, 2)?;
            }
            (
                "knowledge.build",
                "",
                if positional.len() == 3 { 3 } else { 2 },
            )
        }
        ("knowledge", "search") => {
            put_pos(&mut p, "query", &positional, 2)?;
            ("knowledge.search", "k index-version session", 3)
        }
        ("watch", "") => ("watch.metrics", "name window", 1),
        ("conformance", "call") => {
            put_pos(&mut p, "operation", &positional, 2)?;
            (
                "conformance.call",
                "params params-file clock no-normalize",
                3,
            )
        }
        ("conformance", "bless") => {
            if positional.len() < 3 {
                return Err("vector file required");
            }
            p.insert("paths".into(), json!(&positional[2..]));
            ("conformance.bless", "reason dry-run", positional.len())
        }
        ("backend" | "ext", "test") => {
            put_pos(&mut p, "name", &positional, 2)?;
            (
                if cmd == "backend" {
                    "backend.test"
                } else {
                    "ext.test"
                },
                if cmd == "backend" { "interface" } else { "" },
                3,
            )
        }
        _ => return Err("unknown command"),
    };
    if positional.len() != count {
        return Err("unexpected positional argument");
    }
    for (key, values) in flags {
        if !allowed.split_whitespace().any(|v| v == key) {
            return Err("unknown option");
        }
        if key == "list" {
            continue;
        }
        let name = match key.as_str() {
            "rule" if cmd != "explain" => "rule_id",
            "resume" => "session_id",
            "key" => "key_path",
            "attempt" => "attempt_id",
            "parent" => "parent_task_id",
            "task" => "task_id",
            "from" => "from_revision",
            "approval" => "approval_id",
            other => other,
        };
        let name = name.replace('-', "_");
        let value = if ["input", "done", "include"].contains(&key.as_str())
            || (cmd == "watch" && key == "name")
        {
            json!(values)
        } else if ["condition", "filter"].contains(&key.as_str()) {
            let mut object = Map::new();
            for v in values {
                let (k, v) = v.split_once('=').ok_or("expected key=value")?;
                if object
                    .insert(k.into(), serde_json::from_str(v).unwrap_or(json!(v)))
                    .is_some()
                {
                    return Err("duplicate key");
                }
            }
            Value::Object(object)
        } else {
            if values.len() != 1 {
                return Err("duplicate option");
            }
            let value = &values[0];
            if ["limit", "from", "version", "k"].contains(&key.as_str()) {
                json!(value.parse::<u64>().map_err(|_| "integer required")?)
            } else if key == "dry-run" || key == "compile" || key == "tools-only" {
                json!(true)
            } else if key == "no-normalize" {
                json!(false)
            } else if ["scope", "budget", "payload", "changes", "params", "context"]
                .contains(&key.as_str())
                && !(cmd == "live" && key == "scope")
            {
                parse_json(value)?
            } else if ["payload-file", "params-file"].contains(&key.as_str()) {
                let bytes = read_json_file(value)?;
                plugness_ir::document::parse_unique_json(&bytes).map_err(|_| "invalid file JSON")?
            } else {
                json!(value)
            }
        };
        let name = match key.as_str() {
            "name" if cmd == "watch" => "names",
            "condition" => "task_conditions",
            "payload-file" => "payload",
            "params-file" => "params",
            "no-normalize" => "normalize",
            _ => &name,
        };
        if p.insert(name.into(), value).is_some() {
            return Err("duplicate parameter");
        }
    }
    if method == "reader.query" {
        if let Some(extra) = p.remove("params") {
            let extra = extra.as_object().ok_or("reader params must be an object")?;
            for (key, value) in extra {
                if p.insert(key.clone(), value.clone()).is_some() {
                    return Err("duplicate parameter");
                }
            }
        }
    }
    if method == "cache.purge" {
        p = Map::from_iter([("scope".into(), Value::Object(p))]);
    }
    if let Some(ref d) = domain {
        p.insert("domain".into(), json!(d));
    }
    Ok(Request {
        root,
        domain,
        json: json_mode,
        method: method.into(),
        params: Value::Object(p),
    })
}
fn put_pos(
    p: &mut Map<String, Value>,
    key: &str,
    words: &[String],
    index: usize,
) -> Result<(), &'static str> {
    p.insert(
        key.into(),
        json!(words.get(index).ok_or("missing argument")?),
    );
    Ok(())
}
fn parse_json(text: &str) -> Result<Value, &'static str> {
    let bytes = if let Some(path) = text.strip_prefix('@') {
        read_json_file(path)?
    } else {
        text.as_bytes().to_vec()
    };
    plugness_ir::document::parse_unique_json(&bytes).map_err(|_| "invalid JSON")
}
fn read_json_file(path: &str) -> Result<Vec<u8>, &'static str> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|_| "JSON file unavailable")?;
    if !file
        .metadata()
        .map_err(|_| "JSON file unavailable")?
        .is_file()
    {
        return Err("JSON source must be a file");
    }
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "JSON file unavailable")?;
    if bytes.len() > 1024 * 1024 {
        return Err("JSON file too large");
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mcp_tools_only_is_explicit_boolean_and_cannot_leak_to_other_commands() {
        let request = parse(&args(&["mcp", "--tools-only"])).unwrap().unwrap();
        assert_eq!(request.method, "mcp");
        assert_eq!(request.params, json!({"tools_only":true}));
        assert_eq!(parse(&args(&["mcp"])).unwrap().unwrap().params, json!({}));
        for words in [vec!["mcp","--tools-only","--tools-only"], vec!["mcp","--tools-only=false"], vec!["serve","--tools-only"]] {
            assert!(parse(&args(&words)).unwrap().is_err());
        }
    }
    fn args(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }
    #[test]
    fn knowledge_and_watch_cli_contract() {
        let search = parse(&args(&[
            "knowledge",
            "search",
            "two words",
            "-k",
            "7",
            "--index-version",
            "v1",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(
            search.params,
            json!({"query":"two words","k":7,"index_version":"v1"})
        );
        let watch = parse(&args(&[
            "watch", "--name", "cost", "--name", "turns", "--window", "15m",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(
            watch.params,
            json!({"names":["cost","turns"],"window":"15m"})
        );
        for words in [
            vec!["knowledge", "build", "one", "two"],
            vec!["knowledge", "search"],
            vec!["knowledge", "search", "q", "-k", "-1"],
            vec!["knowledge", "search", "q", "-k", "2", "--k", "3"],
            vec!["watch", "--window", "1m", "--window", "2m"],
        ] {
            assert!(parse(&args(&words)).unwrap().is_err());
        }
    }
    #[test]
    fn exact_operation_mapping_and_rejection() {
        let request = parse(&args(&[
            "--domain",
            "d",
            "live",
            "set",
            "control.stop",
            "true",
            "--scope",
            "session",
            "--id",
            "s",
            "--json",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(request.method, "live.set");
        assert_eq!(
            request.params,
            json!({"key_path":"control.stop","value":true,"scope":"session","id":"s","domain":"d"})
        );
        for a in [
            vec!["serve", "extra"],
            vec!["task", "accept", "t", "--unknown", "x"],
            vec!["live", "set", "k", "{\"x\":1,\"x\":2}"],
        ] {
            assert!(parse(&args(&a)).unwrap().is_err());
        }
        assert!(parse(&args(&["validate", "--json"])).is_none());
    }
    #[test]
    fn conformance_pack_resume_and_explanation_routes() {
        for (words, method, params) in [
            (
                vec![
                    "conformance",
                    "call",
                    "ledger.list",
                    "--params",
                    "{}",
                    "--no-normalize",
                ],
                "conformance.call",
                json!({"operation":"ledger.list","params":{},"normalize":false}),
            ),
            (
                vec![
                    "conformance",
                    "bless",
                    "a.json",
                    "b.json",
                    "--reason",
                    "refresh",
                    "--dry-run",
                ],
                "conformance.bless",
                json!({"paths":["a.json","b.json"],"reason":"refresh","dry_run":true}),
            ),
            (
                vec!["pack", "show", "starter", "--version", "2"],
                "pack.show",
                json!({"name":"starter","version":2}),
            ),
            (
                vec!["run", "--resume", "session-1"],
                "session.resume",
                json!({"session_id":"session-1"}),
            ),
            (
                vec!["explain", "--rule", "base/read", "--session", "s"],
                "config.explain",
                json!({"rule":"base/read","session":"s"}),
            ),
        ] {
            let r = parse(&args(&words)).unwrap().unwrap();
            assert_eq!(r.method, method);
            assert_eq!(r.params, params);
        }
        assert!(parse(&args(&["pack", "lock"])).is_none());
        assert!(parse(&args(&["run", "main", "--brief", "brief.md"])).is_none());
    }
}
