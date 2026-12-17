//! Tools that Core runs for a Codex session. Codex receives them as dynamic
//! functions: it asks, Core decides, records and acts. Codex's own shell and
//! editing tools stay off, so nothing reaches the Workcell past this module.
use crate::{
    codex_dynamic_call::Call, codex_file_tools, decision_record::Context,
    fence_host_inputs::Runtime, pinned_decision::Admitted, service_agent_gate as gate,
    sqlite_store::Store,
};
use plugness_ir::{codex_wire::Id, tool_fence::Network};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

#[cfg(windows)]
use std::{sync::Mutex, time::Instant};

const WEB: &str = "WebFetch";
#[cfg(windows)]
pub(crate) const COMMANDS: [&str; 2] = ["PowerShell", "cmd"];
/// Without a command sandbox of this platform there is no command tool.
#[cfg(not(windows))]
pub(crate) const COMMANDS: [&str; 0] = [];
const WEB_TIMEOUT: Duration = Duration::from_secs(30);
const WEB_CHARS: usize = 100_000;
#[cfg(windows)]
const COMMAND_CHARS: usize = 30_000;

fn host_tool(name: &str) -> bool {
    name == WEB || codex_file_tools::TOOLS.contains(&name) || COMMANDS.contains(&name)
}
/// Some models receive every function inside this one namespace.
pub(crate) fn plain(endpoint: &str) -> &str {
    endpoint.strip_prefix("functions.").unwrap_or(endpoint)
}
/// Codex's own question to the user. It is no file or service authority.
pub(crate) fn control(endpoint: &str) -> bool {
    matches!(
        endpoint,
        "request_user_input" | "functions.request_user_input" | "message_user.request_user_input"
    )
}
/// The configured name of a function that Codex was offered.
pub(crate) fn declared(blueprint: &Value, name: &str) -> Option<String> {
    let name = plain(name);
    if host_tool(name) || plugness_ir::tool_exposure::MCP_TOOLS.contains(&name) {
        return Some(name.into());
    }
    crate::connector_service::declared_name(blueprint, name).map(str::to_owned)
}
/// The tools of a Blueprint that need a function here, as configured.
pub(crate) fn wanted(blueprint: &Value) -> Result<BTreeSet<String>, &'static str> {
    blueprint["tools"]
        .as_array()
        .ok_or("codex_blueprint_tools")?
        .iter()
        .map(|tool| tool.as_str().ok_or("codex_blueprint_tools"))
        // Plugness services have their own rules of exposure.
        .filter(|tool| !matches!(tool, Ok(name) if plugness_ir::tool_exposure::MCP_TOOLS.contains(name)))
        .map(|tool| {
            let tool = tool?;
            if host_tool(tool) || crate::connector_service::wire_name(tool).is_some() {
                Ok(tool.to_owned())
            } else {
                Err("codex_native_tool_unsupported")
            }
        })
        .collect()
}
pub(crate) fn web_definition() -> Value {
    json!({"type":"function","name":WEB,"description":"Read one web page or text resource over HTTP(S) with a GET request. Only addresses that the project's Egress allows can be reached. Page text is returned without markup. A redirect is reported, not followed: call again with the new address.","inputSchema":{"type":"object","properties":{"url":{"type":"string"}},"required":["url"],"additionalProperties":false}})
}
/// What Codex is told about the tools of one Blueprint.
pub(crate) fn definitions(
    root: &Path,
    document: &Value,
    blueprint: &Value,
) -> Result<Vec<Value>, &'static str> {
    let wanted = wanted(blueprint)?;
    let mut found = codex_file_tools::definitions()
        .as_array()
        .into_iter()
        .flatten()
        .cloned()
        .chain([web_definition()])
        .chain(COMMANDS.iter().map(|name| json!({"type":"function","name":name,
            "description":format!("Run one {} command in the current Workcell, inside a sandbox that has no network and can change only what the Fence allows. Returns the exit code and the output. {}", if *name == "cmd" { "Windows cmd.exe" } else { "Windows PowerShell" }, if *name == "cmd" { "`dir` cannot read the hidden drive here; list files with `for %f in (*) do @echo %f`." } else { "It starts in `Workcell:\\`, the drive of the Workcell. Use relative paths. Join commands with `;`, not `&&`." }),
            "inputSchema":{"type":"object","properties":{"command":{"type":"string"},"timeout_seconds":{"type":"integer","minimum":1,"maximum":600}},"required":["command"],"additionalProperties":false}})))
        .filter(|tool| tool["name"].as_str().is_some_and(|name| wanted.contains(name)))
        .collect::<Vec<_>>();
    for tool in crate::connector_service::tools(root, document, blueprint)? {
        found.push(json!({"type":"function","name":tool["name"],
            "description":tool["description"].as_str().filter(|text| !text.trim().is_empty())
                .unwrap_or("A connected external system of this project."),
            "inputSchema":tool["inputSchema"]}));
    }
    let named = found
        .iter()
        .filter_map(|tool| declared(blueprint, tool["name"].as_str()?))
        .collect::<BTreeSet<_>>();
    if named != wanted {
        return Err("codex_tool_definition_missing");
    }
    Ok(found)
}

/// Everything one call needs. Calls run beside the session loop, so a person
/// may take time to answer an `ask` while pause and stop keep working.
pub(crate) struct Tools {
    pub root: PathBuf,
    pub admitted: Arc<Admitted>,
    pub context: Context,
    pub reach: Option<crate::session_network::Reach>,
    /// The session's egress proxy, if its Blueprint names an Egress.
    pub proxy: Option<String>,
    closed: AtomicBool,
    #[cfg(windows)]
    command: Mutex<()>,
}
pub(crate) type Answer = Result<Value, &'static str>;
pub(crate) struct Running {
    pub id: Id,
    pub answer: mpsc::Receiver<Answer>,
}
impl Tools {
    pub fn new(
        root: PathBuf,
        admitted: Arc<Admitted>,
        context: Context,
        reach: Option<crate::session_network::Reach>,
        proxy: Option<String>,
    ) -> Self {
        Self {
            root,
            admitted,
            context,
            reach,
            proxy,
            closed: AtomicBool::new(false),
            #[cfg(windows)]
            command: Mutex::new(()),
        }
    }
    /// No call may start an effect after its session ended.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }
    fn open(&self) -> Result<(), &'static str> {
        if self.closed.load(Ordering::Acquire) {
            return Err("session_ended");
        }
        Ok(())
    }
    pub fn start(self: &Arc<Self>, id: Id, call: Call, clock: i64) -> Result<Running, &'static str> {
        let (sender, answer) = mpsc::sync_channel(1);
        let tools = self.clone();
        std::thread::Builder::new()
            .name("plugness-codex-tool".into())
            .spawn(move || {
                // This thread serves one call of one session.
                gate::hold_this_thread();
                let _ = sender.send(tools.execute(&call, clock));
            })
            .map_err(|_| "dynamic_tool_thread")?;
        Ok(Running { id, answer })
    }
    fn execute(&self, call: &Call, clock: i64) -> Answer {
        self.open()?;
        let mut store = Store::open(&self.root, &self.context.domain, Default::default())
            .map_err(|_| "store_unavailable")?;
        let name = call.tool.as_str();
        if codex_file_tools::TOOLS.contains(&name) {
            let mut arguments = call.arguments.clone();
            if let Some(path) = arguments["path"].as_str() {
                let path = crate::claude_file_tool::relative(path, self.admitted.workcell());
                if matches!(path.as_str(), "" | ".") {
                    arguments.as_object_mut().ok_or("file_tool_arguments")?.remove("path");
                } else {
                    arguments["path"] = json!(path);
                }
            }
            return codex_file_tools::execute_while(
                &self.admitted, &mut store, &self.context, name, &arguments, clock, &|| self.open(),
            );
        }
        if name == WEB {
            return self.web(&mut store, &call.arguments, clock, true);
        }
        if COMMANDS.contains(&name) {
            return self.command(&mut store, name, &call.arguments, clock);
        }
        // Services and Connectors check the running session themselves: token,
        // schema, role, Policy and, for a Connector, its Egress.
        crate::codex_service_tools::execute(
            &self.root, &self.context.domain, &self.context.session, name, &call.arguments, clock,
        )
    }
    fn permit(
        &self,
        store: &mut Store,
        tool: &str,
        arguments: &Value,
        clock: i64,
        hold: bool,
        runtime: &dyn Fn() -> Result<Runtime, &'static str>,
    ) -> Result<gate::Permit, &'static str> {
        let mut context = self.context.clone();
        context.tool = tool.into();
        context.phase = "pre_tool".into();
        context.tool_input = arguments.clone();
        let mode = self.admitted.decision_payload_storage()?;
        gate::permit(&self.admitted, store, &context, None, &|| {
            self.open()?;
            runtime()
        }, mode, clock, hold)
    }
    fn deliver(&self, store: &mut Store, tool: &str, reference: &str, text: &str, clock: i64) -> Answer {
        let inspected = self.admitted.pinned().inspect_external_input(
            store, text.as_bytes(), plugness_ir::input_shield::Source::Tool(tool), reference,
            "text/plain", clock, &[],
        )?;
        Ok(json!(inspected.delivery))
    }
    pub(crate) fn web(&self, store: &mut Store, arguments: &Value, clock: i64, hold: bool) -> Answer {
        let object = arguments.as_object().filter(|o| o.len() == 1).ok_or("web_arguments")?;
        let url = object.get("url").and_then(Value::as_str).filter(|url| url.len() <= 8192).ok_or("web_arguments")?;
        let parsed = url::Url::parse(url).map_err(|_| "web_url_invalid")?;
        if !matches!(parsed.scheme(), "http" | "https") || !parsed.username().is_empty() || parsed.password().is_some() {
            return Err("web_url_invalid");
        }
        let permit = self.permit(store, WEB, arguments, clock, hold, &|| {
            Ok(Runtime {
                network: match &self.reach {
                    Some(reach) if reach.allows(url)? => Network::ProxyAllowed,
                    Some(_) => Network::ProxyDenied,
                    None => Network::Direct,
                },
                exec_filesystem_enforced: false,
                exec_network_enforced: false,
            })
        })?;
        let proxy = self.proxy.as_deref().ok_or("egress_missing")?;
        let page = crate::connector_http::page(&self.root, url, proxy, WEB_TIMEOUT)?;
        let text = if page.media.contains("html") { text_of_html(&page.body) } else { page.body };
        let (text, cut) = shorten(&text, WEB_CHARS);
        let content = self.deliver(store, WEB, url, &text, permit.clock)?;
        let mut result = json!({"url":url,"status":page.status,"content":content,"truncated":cut});
        if let Some(target) = page.redirect {
            result["redirect"] = json!(target);
        }
        Ok(result)
    }
    #[cfg(not(windows))]
    fn command(&self, _: &mut Store, _: &str, _: &Value, _: i64) -> Answer {
        Err("command_sandbox_unavailable")
    }
    #[cfg(windows)]
    fn command(&self, store: &mut Store, tool: &str, arguments: &Value, clock: i64) -> Answer {
        let object = arguments.as_object().ok_or("command_arguments")?;
        if object.keys().any(|key| !matches!(key.as_str(), "command" | "timeout_seconds")) {
            return Err("command_arguments");
        }
        let command = object.get("command").and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty() && text.len() <= 16_384 && !text.contains('\0'))
            .ok_or("command_arguments")?;
        let timeout = match object.get("timeout_seconds") {
            None | Some(Value::Null) => 120,
            Some(value) => value.as_u64().filter(|s| (1..=600).contains(s)).ok_or("command_arguments")?,
        };
        // Two commands at once would change the same access rights.
        let _one = self.command.lock().map_err(|_| "command_unavailable")?;
        // The sandbox below is the only way in which this command ever starts.
        let permit = self.permit(store, tool, arguments, clock, true, &|| {
            Ok(Runtime { network: Network::None, exec_filesystem_enforced: true, exec_network_enforced: true })
        })?;
        let workcell = self.admitted.workcell();
        let system = PathBuf::from(std::env::var_os("SystemRoot").ok_or("command_unavailable")?);
        let (program, args): (PathBuf, Vec<std::ffi::OsString>) = if tool == "cmd" {
            (system.join(r"System32\cmd.exe"), shell_arguments(command))
        } else {
            (system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"), powershell_arguments(command))
        };
        let writable = self.admitted.writable()?;
        let sandbox = crate::output_check_command::appcontainer::AppContainer::new(&self.root, workcell, &writable)
            .map_err(|_| "command_sandbox_unavailable")?;
        let environment = command_environment(&system);
        let (code, output, cut) = run(sandbox, &program, &args, workcell, &environment, Duration::from_secs(timeout), &|| {
            // A stop must not wait for the command to finish.
            self.open()?;
            self.admitted.approval_timeout_ms().map(|_| ())
        })?;
        let content = self.deliver(store, tool, "command output", &output, permit.clock)?;
        Ok(json!({"exit_code":code,"content":content,"truncated":cut}))
    }
}

/// Runs one program in its sandbox and returns what it printed.
#[cfg(windows)]
fn run(
    mut sandbox: impl crate::output_check_command::Sandbox,
    program: &Path,
    args: &[std::ffi::OsString],
    cwd: &Path,
    environment: &[(std::ffi::OsString, std::ffi::OsString)],
    timeout: Duration,
    proceed: &dyn Fn() -> Result<(), &'static str>,
) -> Result<(i32, String, bool), &'static str> {
    use std::io::Read;
    // cmd refuses a directory in the verbatim form and would use another one.
    let cwd = crate::agent_auth::native_path(cwd);
    let mut child = sandbox.spawn(program, args, cwd, environment).map_err(|_| "command_sandbox_unavailable")?;
    drop(child.stdin.take());
    let output = Arc::new(Mutex::new((Vec::<u8>::new(), false)));
    let readers = [
        child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|mut source| {
        let output = output.clone();
        std::thread::spawn(move || {
            let mut bytes = [0u8; 8192];
            while let Ok(count) = source.read(&mut bytes) {
                if count == 0 { break; }
                let Ok(mut output) = output.lock() else { break };
                let room = (4 * COMMAND_CHARS).saturating_sub(output.0.len()).min(count);
                output.0.extend_from_slice(&bytes[..room]);
                output.1 |= room < count;
            }
        })
    })
    .collect::<Vec<_>>();
    let end = Instant::now() + timeout;
    let mut looked = Instant::now();
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code().ok_or("command_signal"),
            Ok(None) => (),
            Err(_) => break Err("command_unavailable"),
        }
        if looked.elapsed() > Duration::from_millis(300) {
            looked = Instant::now();
            if let Err(reason) = proceed() { break Err(reason); }
        }
        if Instant::now() >= end { break Err("command_timeout"); }
        std::thread::sleep(Duration::from_millis(20));
    };
    // Descendants of the command end with it.
    let _ = child.kill();
    let end = Instant::now() + Duration::from_secs(5);
    while child.try_wait().is_ok_and(|status| status.is_none()) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(child);
    while readers.iter().any(|reader| !reader.is_finished()) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    let code = result?;
    let output = output.lock().map_err(|_| "command_unavailable")?;
    let (text, cut) = shorten(&plugness_platform::console_text(&output.0), COMMAND_CHARS);
    Ok((code, text, cut || output.1))
}
#[cfg(windows)]
fn command_environment(system: &Path) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    ["SystemRoot", "WINDIR"].into_iter()
        .map(|key| (key.into(), system.as_os_str().to_owned()))
        // Programs that the sandbox may read are found by name as usual.
        .chain([
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_else(|| system.join("System32").into_os_string())),
            ("PSModulePath".into(), system.join(r"System32\WindowsPowerShell\v1.0\Modules").into_os_string()),
            ("PATHEXT".into(), ".COM;.EXE;.BAT;.CMD".into()),
        ])
        .collect()
}
/// Runs before every PowerShell command. The sandbox can hide all drives, and
/// PowerShell then finds no module by path. The assemblies of its basic commands
/// load by name instead. PowerShell also looks at every parent of a directory
/// before it enters it, so a drive of its own starts at the Workcell. The
/// command does not run when any of this fails.
#[cfg(windows)]
const POWERSHELL_START: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8;$ProgressPreference='SilentlyContinue';\
try{\
'Management','Utility'|ForEach-Object{Import-Module -Assembly ([Reflection.Assembly]::Load(\"Microsoft.PowerShell.Commands.$_, Version=3.0.0.0, Culture=neutral, PublicKeyToken=31bf3856ad364e35\")) -ErrorAction Stop};\
$null=New-PSDrive -Name Workcell -PSProvider FileSystem -Scope Global -Root ([Environment]::CurrentDirectory) -ErrorAction Stop;\
Set-Location Workcell:\\ -ErrorAction Stop\
}catch{[Console]::Error.WriteLine(\"PowerShell could not start in the sandbox: $_\");exit 1}";
#[cfg(windows)]
fn powershell_arguments(command: &str) -> Vec<std::ffi::OsString> {
    let script = format!("{POWERSHELL_START}\n{command}");
    ["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"].into_iter().map(Into::into).chain([script.into()]).collect()
}
#[cfg(windows)]
fn shell_arguments(command: &str) -> Vec<std::ffi::OsString> {
    vec!["/d".into(), "/s".into(), "/c".into(), command.into()]
}
fn shorten(text: &str, limit: usize) -> (String, bool) {
    match text.char_indices().nth(limit) {
        Some((end, _)) => (text[..end].into(), true),
        None => (text.into(), false),
    }
}
/// The readable text of a page. A model needs the words, not the markup; what
/// looks like an instruction in them still passes the Input Shield.
fn text_of_html(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::new();
    let mut at = 0;
    while let Some(open) = lower[at..].find('<').map(|i| at + i) {
        out.push_str(&html[at..open]);
        let rest = &lower[open..];
        let hidden = ["script", "style", "noscript", "template"].into_iter().find(|name| {
            rest[1..].starts_with(name)
                && !rest[1 + name.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
        });
        let end = if rest.starts_with("<!--") {
            rest.find("-->").map(|i| i + 3)
        } else if let Some(name) = hidden {
            rest.find(&format!("</{name}")).and_then(|i| rest[i..].find('>').map(|j| i + j + 1))
        } else {
            if ["<p", "<br", "<div", "<li", "<h", "<tr", "</p", "</div", "</tr", "<pre", "</h"]
                .iter().any(|tag| rest.starts_with(tag)) {
                out.push('\n');
            } else if rest.starts_with("</td") || rest.starts_with("</th") {
                out.push(' ');
            }
            rest.find('>').map(|i| i + 1)
        };
        let Some(end) = end else { at = html.len(); break };
        at = open + end;
    }
    out.push_str(&html[at..]);
    let text = [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")]
        .into_iter().fold(out, |text, (from, to)| text.replace(from, to));
    let mut lines = Vec::new();
    for line in text.lines().map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")) {
        if !line.is_empty() || lines.last().is_some_and(|last: &String| !last.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_map_to_the_configured_tools_and_nothing_else() {
        let blueprint = json!({"tools":["Read","orders.get_order","plugness_delegate"]});
        for (wire, expected) in [
            ("Read", Some("Read")),
            ("functions.Read", Some("Read")),
            ("orders__get_order", Some("orders.get_order")),
            ("plugness_status", Some("plugness_status")),
            ("orders__refund", None),
            ("exec_command", None),
            ("functions.exec", None),
            ("mcp__plugness__Read", None),
        ] {
            assert_eq!(declared(&blueprint, wire).as_deref(), expected, "{wire}");
        }
        assert_eq!(wanted(&blueprint).unwrap(), ["Read", "orders.get_order"].map(String::from).into());
        assert!(wanted(&json!({"tools":["Bash"]})).is_err());
        assert!(control("message_user.request_user_input") && !control("message_user.other"));
    }
    #[test]
    fn page_text_keeps_words_and_drops_code() {
        let html = "<html><head><style>p{}</style><script>steal()</script></head><body><h1>Rate</h1><p>3 &lt; 4 &amp; <b>bold</b></p><!-- hidden --><table><tr><td>a</td><td>b</td></tr></table></body>";
        assert_eq!(text_of_html(html), "Rate\n\n3 < 4 & bold\n\na b");
        assert_eq!(text_of_html("plain <script>never closed"), "plain");
    }
    #[cfg(windows)]
    #[test]
    fn sandboxed_commands_return_output_and_write_only_where_allowed() {
        let root = std::env::temp_dir().canonicalize().unwrap()
            .join(format!("plugness-codex-command-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
        let _cleanup = Cleanup(root.clone());
        let workcell = root.join("cell");
        std::fs::create_dir(&workcell).unwrap();
        crate::private_state::directory(&root, ".plugness/state").unwrap();
        std::fs::write(workcell.join("a.txt"), "hello").unwrap();
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let environment = command_environment(&system);
        let start = |writable: &[plugness_types::ProjectPath], command: &str| run(
            crate::output_check_command::appcontainer::AppContainer::new(&root, &workcell, writable).unwrap(),
            &system.join(r"System32\cmd.exe"), &shell_arguments(command),
            &workcell, &environment, Duration::from_secs(60), &|| Ok(())).unwrap();
        let (code, output, _) = start(&[], "type a.txt");
        assert_eq!((code, output.trim()), (0, "hello"));
        std::fs::write(workcell.join("한글.txt"), "x").unwrap();
        // `dir` asks for the drive, which the sandbox hides. `for` does not.
        use std::os::windows::process::CommandExt;
        // cmd may replace characters outside the system OEM code page before
        // writing to a pipe. Compare against native cmd on this runner.
        let listing = "for %f in (*) do @echo %f";
        let native = std::process::Command::new(system.join(r"System32\cmd.exe"))
            .args(shell_arguments(listing))
            .current_dir(&workcell)
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output().unwrap();
        assert!(native.status.success());
        let (code, names, _) = start(&[], listing);
        assert_eq!(code, 0);
        assert!(names.lines().any(|name| name == "a.txt"));
        assert_eq!(names.lines().count(), 2);
        assert_eq!(names, plugness_platform::console_text(&native.stdout));
        assert!(start(&[], "findstr /s hello *.txt").1.contains("a.txt:hello"));
        let shell = |writable: &[plugness_types::ProjectPath], command: &str| run(
            crate::output_check_command::appcontainer::AppContainer::new(&root, &workcell, writable).unwrap(),
            &system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"), &powershell_arguments(command),
            &workcell, &environment, Duration::from_secs(60), &|| Ok(())).unwrap();
        let (code, output, _) = shell(&[], "Get-ChildItem -Name; Get-Content a.txt; cmd /c cd; 'say \"hi  there\"'");
        let lines: Vec<_> = output.lines().collect();
        assert_eq!((code, lines.len()), (0, 5), "{output}");
        assert_eq!(lines[..3], ["a.txt", "한글.txt", "hello"]);
        assert!(lines[3].ends_with(r"\cell"));
        assert_eq!(lines[4], "say \"hi  there\"");
        // The basic commands do not depend on a module path that the sandbox may hide.
        let (code, output, _) = shell(&[], "$PSModuleAutoLoadingPreference='None'; Get-Content a.txt | Select-String hell");
        assert_eq!((code, output.trim()), (0, "hello"));
        assert!(!shell(&[], "'x' > c.txt; Test-Path c.txt").1.contains("True"));
        assert!(shell(&[".".parse().unwrap()], "'x' > c.txt; Test-Path c.txt").1.contains("True"));
        assert!(start(&[], "echo \"two  words\"").1.contains("two  words"));
        assert_ne!(start(&[], "echo x> b.txt").0, 0);
        assert!(!workcell.join("b.txt").exists());
        assert_eq!(start(&[".".parse().unwrap()], "echo x> b.txt").0, 0);
        assert!(workcell.join("b.txt").exists());
        assert_ne!(start(&[".".parse().unwrap()], "echo x> ..\\outside.txt").0, 0);
        assert!(!root.join("outside.txt").exists());
    }
}
