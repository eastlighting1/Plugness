//! MCP protocol adapter. Tool exposure and all effects stay in the Rust core.
use crate::service_api::{protocol, strict, text};
use plugness_ir::{
    ipc_wire::RpcError,
    tool_exposure::{BlueprintExposure, Session},
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
pub struct Server {
    initialized: bool,
    ready: bool,
    granted: BTreeSet<String>,
    connectors: Vec<Value>,
    files: Vec<Value>,
    tools_only: bool,
}
impl Server {
    pub fn new(blueprint: &Value, session: Session) -> Result<Self, &'static str> {
        Self::for_document(&Value::Null, blueprint, session)
    }
    pub fn for_document(
        document: &Value,
        blueprint: &Value,
        session: Session,
    ) -> Result<Self, &'static str> {
        Ok(Self {
            initialized: false,
            ready: false,
            connectors: Vec::new(),
            files: Vec::new(),
            tools_only: false,
            granted: BlueprintExposure::from_spec(blueprint)?
                .with_document(document)
                .for_session(session)
                .plugness_tools
                .into_iter()
                .collect(),
        })
    }
    /// A narrower transport surface for hosts whose generic resource tools
    /// would otherwise escape the declared Tool Port. Authority is unchanged.
    pub fn with_tools_only(mut self) -> Result<Self, &'static str> {
        if self.initialized { return Err("mcp_surface_immutable"); }
        self.tools_only = true;
        Ok(self)
    }
    pub fn tools(&self) -> Value {
        let all: Vec<Value> =
            serde_json::from_str(include_str!("../../../spec/api/mcp-tools.json"))
                .expect("checked MCP schemas");
        json!(
            all.into_iter()
                .filter(|t| self.granted.contains(t["name"].as_str().unwrap()))
                .chain(self.connectors.iter().chain(&self.files).cloned())
                .collect::<Vec<_>>()
        )
    }
    /// A file tool that the host itself does not have.
    fn attach_file_tool(&mut self, tool: Value) -> Result<(), &'static str> {
        let name = tool["name"].as_str().ok_or("file_tool_invalid")?;
        if self.initialized || !self.granted.insert(name.into()) {
            return Err("tool_inventory_immutable");
        }
        self.files.push(tool);
        Ok(())
    }
    pub fn attach_connectors(&mut self, tools: Vec<Value>) -> Result<(), &'static str> {
        if self.initialized {
            return Err("tool_inventory_immutable");
        }
        for tool in &tools {
            let name = tool["name"].as_str().ok_or("connector_invalid")?;
            if !name.contains("__") || !self.granted.insert(name.into()) {
                return Err("connector_collision");
            }
        }
        self.connectors = tools;
        Ok(())
    }
    /// The callback must use an authenticated session-bound IPC connection.
    pub fn request(
        &mut self,
        method: &str,
        params: &Value,
        mut call: impl FnMut(&str, &Value) -> Result<Value, RpcError>,
    ) -> Result<Value, RpcError> {
        // MCP reserves `_meta` on every request. It carries no authority here.
        let mut params = std::borrow::Cow::Borrowed(params);
        if params.get("_meta").is_some_and(Value::is_object) {
            if let Some(members) = params.to_mut().as_object_mut() {
                members.remove("_meta");
            }
        }
        let params = params.as_ref();
        if method == "initialize" {
            if self.initialized {
                return Err(protocol(-32600, "already_initialized"));
            }
            strict(
                params,
                &["protocolVersion", "capabilities", "clientInfo"],
                &["protocolVersion", "capabilities", "clientInfo"],
            )?;
            if !params["capabilities"].is_object() || !params["clientInfo"].is_object() {
                return Err(protocol(-32602, "invalid_params"));
            }
            let version = text(params, "protocolVersion")?;
            // MCP lifecycle: a server answers an unknown version with one that
            // it supports, and the client decides whether to continue.
            let version = match version {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => version,
                _ => "2025-06-18",
            };
            self.initialized = true;
            let capabilities = if self.tools_only { json!({"tools":{"listChanged":false}}) }
                else { json!({"tools":{"listChanged":false},"resources":{"subscribe":false,"listChanged":false}}) };
            return Ok(
                json!({"protocolVersion":version,"capabilities":capabilities,"serverInfo":{"name":"plugness","version":env!("CARGO_PKG_VERSION")}}),
            );
        }
        if method == "notifications/initialized" {
            if !self.initialized {
                return Err(protocol(-32010, "not_initialized"));
            }
            self.ready = true;
            return Ok(Value::Null);
        }
        if !self.ready {
            return Err(protocol(-32010, "not_initialized"));
        }
        if self.tools_only && method.starts_with("resources/") {
            return Err(protocol(-32601, "method_not_found"));
        }
        match method {
            "ping" => Ok(json!({})),
            "resources/list" => {
                strict(params, &[], &[])?;
                Ok(json!({"resources":[{"uri":"plugness://directive","name":"Plugness directive","mimeType":"text/plain"}]}))
            }
            "resources/read" => {
                strict(params, &["uri"], &["uri"])?;
                if text(params, "uri")? != "plugness://directive" {
                    return Err(protocol(-32602, "resource_not_found"));
                }
                let resource = call("context.directive", &json!({}))?;
                let block = resource["text"].as_str().ok_or_else(|| protocol(-32603, "directive_unavailable"))?;
                Ok(json!({"contents":[{"uri":"plugness://directive","mimeType":"text/plain","text":block}]}))
            }
            "tools/list" => {
                strict(params, &[], &[])?;
                Ok(json!({"tools":self.tools()}))
            }
            "tools/call" => {
                strict(params, &["name", "arguments"], &["name"])?;
                let name = text(params, "name")?;
                if !self.granted.contains(name) {
                    return Ok(tool_error("not_authorized"));
                }
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let tools = self.tools();
                let schema = &tools
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|t| t["name"] == name)
                    .unwrap()["inputSchema"];
                if !crate::output_check::schema::bounded(&args)
                    || crate::output_check::schema::validate(schema, &args)
                        .map_or(true, |e| !e.is_empty())
                {
                    return Ok(tool_error("invalid_input"));
                }
                if name == "plugness_note_append"
                    && args["text"].as_str().is_none_or(|s| s.len() > 65536)
                {
                    return Ok(tool_error("invalid_input"));
                }
                let served = |tools: &[Value]| tools.iter().any(|t| t["name"] == name);
                if served(&self.connectors) || served(&self.files) {
                    let method = if served(&self.files) { "file.call" } else { "connector.call" };
                    let result = call(method, &json!({"name":name,"input":args}))?;
                    return Ok(
                        json!({"isError":result["status"]=="error","content":[{"type":"text","text":result.to_string()}],"structuredContent":result}),
                    );
                }
                let method =
                    operation(name, &args).ok_or_else(|| protocol(-32601, "method_not_found"))?;
                let result = call(method, &args)?;
                let is_error = result["status"] == "error";
                Ok(
                    json!({"isError":is_error,"content":[{"type":"text","text":serde_json::to_string(&result).map_err(|_|protocol(-32603,"encode_failed"))?}],"structuredContent":result}),
                )
            }
            _ => Err(protocol(-32601, "method_not_found")),
        }
    }
}
pub fn operation(name: &str, args: &Value) -> Option<&'static str> {
    Some(match name {
        "plugness_delegate" => "task.delegate",
        "plugness_status" => {
            if args.get("task_id").is_some() {
                "ledger.show"
            } else {
                "ledger.list"
            }
        }
        "plugness_collect" => "task.collect",
        "plugness_accept" => "task.accept",
        "plugness_request_changes" => "task.request_changes",
        "plugness_cancel" => "task.cancel",
        "plugness_control" => "task.control",
        "plugness_report_done" => "task.report_done",
        "plugness_read" => "reader.query",
        "plugness_hub_send" => "hub.send",
        "plugness_link" => "link.call",
        "plugness_knowledge_search" => "knowledge.search",
        "plugness_note_append" => "note.append",
        _ => return None,
    })
}
fn tool_error(reason: &str) -> Value {
    json!({"isError":true,"content":[{"type":"text","text":serde_json::to_string(&json!({"error":{"reason":reason}})).unwrap()}]})
}
/// Stdio gateway bound to the immutable session record and its private token.
/// It exposes no operator methods and uses the same service dispatcher as IPC.
pub fn stdio(
    root: &std::path::Path,
    domain: &plugness_types::DomainId,
    session: &str,
) -> Result<(), RpcError> {
    stdio_with_tools_only(root, domain, session, false)
}
pub fn stdio_with_tools_only(
    root: &std::path::Path,
    domain: &plugness_types::DomainId,
    session: &str,
    tools_only: bool,
) -> Result<(), RpcError> {
    use std::io::{BufRead, Read, Write};
    let name: plugness_types::Name = session
        .parse()
        .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
    let record = crate::session_record::read(root, domain, &name)
        .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
    let registry = std::sync::Arc::new(crate::agent_auth::Registry::for_project(root, domain));
    let authority = crate::operator_auth::Authority::generate()
        .map_err(|_| protocol(-32603, "authority_unavailable"))?;
    let mut gate =
        crate::ipc_hello::Gate::new(&authority, "mcp-stdio".into()).with_agents(registry.clone());
    let private = plugness_platform::PrivateDirectory::open(crate::agent_auth::native_path(
        &root.join(format!(".plugness/state/sessions/{session}")),
    ))
    .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
    let mut token = zeroize::Zeroizing::new(Vec::new());
    private
        .open_file("agent.token")
        .map_err(|_| protocol(-32012, "ipc_unauthorized"))?
        .take(65)
        .read_to_end(&mut token)
        .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
    if token.len() != 64 {
        return Err(protocol(-32012, "ipc_unauthorized"));
    }
    registry.authenticate_inventory(session, std::str::from_utf8(&token).map_err(|_|protocol(-32012,"ipc_unauthorized"))?)
        .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
    if let Ok(token) = std::str::from_utf8(&token) {
        crate::claude_credentials::connect(root, session, token);
    }
    let mut call_authenticated = false;
    let digest = record["snapshot_id"]
        .as_str()
        .ok_or_else(|| protocol(-32603, "snapshot_missing"))?
        .parse()
        .map_err(|_| protocol(-32603, "snapshot_missing"))?;
    let ir = crate::session_snapshot::load_record(root, &record, &digest)
        .map_err(|_| protocol(-32603, "snapshot_unavailable"))?;
    let blueprint = ir["resources"]
        .as_array()
        .and_then(|r| {
            r.iter()
                .find(|r| r["kind"] == "Blueprint" && r["name"] == record["blueprint"])
        })
        .map(|r| &r["spec"])
        .ok_or_else(|| protocol(-32603, "blueprint_missing"))?;
    let mut store = crate::sqlite_store::Store::open(root, domain, Default::default())
        .map_err(|_| protocol(-32603, "store_unavailable"))?;
    let parent: Option<String> = store
        .connection
        .query_row(
            "SELECT parent_task_id FROM tasks WHERE domain=?1 AND task_id=?2",
            rusqlite::params![domain.as_str(), record["task_id"].as_str()],
            |r| r.get(0),
        )
        .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
    let mut server = Server::for_document(
        &ir,
        blueprint,
        Session {
            role: if parent.is_some() {
                plugness_ir::tool_exposure::Role::Sub
            } else {
                plugness_ir::tool_exposure::Role::Main
            },
            task_bound: true,
        },
    )
    .map_err(|_| protocol(-32603, "blueprint_invalid"))?;
    if tools_only {
        server = server.with_tools_only().map_err(|_| protocol(-32603, "mcp_surface_invalid"))?;
    }
    server
        .attach_connectors(
            crate::connector_service::tools(root, &ir, blueprint)
                .map_err(|_| protocol(-32603, "connector_invalid"))?,
        )
        .map_err(|_| protocol(-32603, "connector_invalid"))?;
    for name in crate::claude_file_tool::SERVED {
        if record["host"] == "claude"
            && blueprint["tools"].as_array().is_some_and(|tools| tools.iter().any(|t| t == name))
        {
            server
                .attach_file_tool(crate::claude_file_tool::definition(name))
                .map_err(|_| protocol(-32603, "file_tool_invalid"))?;
        }
    }
    // This process serves one session and one call at a time.
    crate::service_agent_gate::hold_calls_for_approval();
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    loop {
        let mut bytes = Vec::new();
        let n = input
            .by_ref()
            .take((plugness_ir::ipc_wire::MAX_LINE_BYTES + 1) as u64)
            .read_until(b'\n', &mut bytes)
            .map_err(|_| protocol(-32603, "stdio_read_failed"))?;
        if n == 0 {
            break;
        }
        if n > plugness_ir::ipc_wire::MAX_LINE_BYTES {
            return Err(protocol(-32600, "line_too_long"));
        }
        let message = match plugness_ir::ipc_wire::parse_line(&bytes) {
            Ok(plugness_ir::ipc_wire::Frame::Single(m)) => m,
            _ => {
                let error = plugness_ir::ipc_wire::Message::Response {
                    id: plugness_ir::ipc_wire::Id::Null,
                    result: Err(protocol(-32700, "parse_error")),
                };
                output
                    .write_all(
                        &plugness_ir::ipc_wire::encode_line(&error)
                            .map_err(|_| protocol(-32603, "encode_failed"))?,
                    )
                    .map_err(|_| protocol(-32603, "stdio_write_failed"))?;
                output
                    .flush()
                    .map_err(|_| protocol(-32603, "stdio_write_failed"))?;
                continue;
            }
        };
        let (id, method, params) = match message {
            plugness_ir::ipc_wire::Message::Request { id, method, params } => {
                (Some(id), method, params)
            }
            plugness_ir::ipc_wire::Message::Notification { method, params } => {
                (None, method, params)
            }
            _ => return Err(protocol(-32600, "invalid_request")),
        };
        let clock =
            crate::ipc_runtime::unix_millis().map_err(|_| protocol(-32603, "clock_unavailable"))?;
        let mut service = crate::service_api::Service {
            root,
            domain,
            store: &mut store,
            clock,
            secrets: &[],
        };
        // Inventory is available to this bound startup attempt, but no service
        // call is authorized until the ordinary running-session gate succeeds.
        registry.authenticate_inventory(session, std::str::from_utf8(&token).map_err(|_|protocol(-32012,"ipc_unauthorized"))?)
            .map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
        let result = server.request(&method, params.as_ref().unwrap_or(&json!({})), |m, p| {
            if !call_authenticated {
                // The IPC hello timeout starts when call authentication begins,
                // not while Codex is still preparing its tool inventory.
                gate = crate::ipc_hello::Gate::new(&authority, "mcp-stdio".into()).with_agents(registry.clone());
                let mut hello = json!({"protocol":1,"role":"agent","session":session,"token":std::str::from_utf8(&token).map_err(|_|protocol(-32012,"ipc_unauthorized"))?,"client":{"name":"plugness-mcp","version":env!("CARGO_PKG_VERSION"),"language":"rust"}});
                let auth = gate.receive("ipc.hello", Some(&hello), false);
                if let Value::String(s) = &mut hello["token"] {
                    use zeroize::Zeroize;
                    s.zeroize();
                }
                auth.map_err(|_| protocol(-32012, "ipc_unauthorized"))?;
                call_authenticated = true;
            }
            let mut p = p.clone();
            if matches!(
                m,
                "task.delegate"
                    | "task.collect"
                    | "task.accept"
                    | "task.request_changes"
                    | "task.cancel"
                    | "task.control"
            ) {
                p["epoch"] = json!(
                    gate.agent_identity()
                        .map_err(|_| protocol(-32012, "ipc_unauthorized"))?
                        .epoch
                );
            }
            service.call(&gate, m, &p)
        });
        if let Some(id) = id {
            let response = plugness_ir::ipc_wire::Message::Response { id, result };
            output
                .write_all(
                    &plugness_ir::ipc_wire::encode_line(&response)
                        .map_err(|_| protocol(-32603, "encode_failed"))?,
                )
                .map_err(|_| protocol(-32603, "stdio_write_failed"))?;
            output
                .flush()
                .map_err(|_| protocol(-32603, "stdio_write_failed"))?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tools_only_surface_preserves_tool_authority_and_disables_resources() {
        let bp = json!({"tools":[],"instructions":"worker","shield":[]});
        let session = Session { role:plugness_ir::tool_exposure::Role::Main, task_bound:true };
        let normal = Server::new(&bp, session).unwrap();
        let mut server = Server::new(&bp, session).unwrap().with_tools_only().unwrap();
        assert_eq!(server.tools(), normal.tools());
        let init = server.request("initialize", &json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}), |_,_|panic!()).unwrap();
        assert!(init["capabilities"].get("tools").is_some());
        assert!(init["capabilities"].get("resources").is_none());
        server.request("notifications/initialized", &json!({}), |_,_|panic!()).unwrap();
        for (method, params) in [("resources/list",json!({})), ("resources/read",json!({"uri":"plugness://directive"})), ("resources/templates/list",json!({}))] {
            assert_eq!(server.request(method,&params,|_,_|panic!("resource reached service")).unwrap_err().code,-32601);
        }
        assert_eq!(server.request("tools/list",&json!({}),|_,_|panic!()).unwrap()["tools"],normal.tools());
        assert!(server.with_tools_only().is_err());
    }
    #[test]
    fn newer_clients_negotiate_a_supported_version_and_may_send_metadata() {
        let bp = json!({"tools":[],"instructions":"worker","shield":[]});
        let session = Session { role:plugness_ir::tool_exposure::Role::Main, task_bound:true };
        for (requested, answered) in [("2024-11-05","2024-11-05"), ("2025-11-25","2025-06-18")] {
            let mut server = Server::new(&bp, session).unwrap();
            let init = server.request("initialize", &json!({"protocolVersion":requested,"capabilities":{},"clientInfo":{"name":"test","version":"1"}}), |_,_|panic!()).unwrap();
            assert_eq!(init["protocolVersion"], answered);
            server.request("notifications/initialized", &json!({}), |_,_|panic!()).unwrap();
            let result = server.request("tools/call", &json!({"name":"plugness_status","arguments":{},"_meta":{"progressToken":1}}), |method,params|{
                assert_eq!((method,params), ("ledger.list",&json!({})));
                Ok(json!({"status":"ok"}))
            }).unwrap();
            assert_eq!(result["isError"], false);
            assert!(server.request("tools/call", &json!({"name":"plugness_status","extra":1}), |_,_|panic!()).is_err());
        }
    }
    #[test]
    fn exact_schema_catalog_and_role_exposure_are_enforced_at_call_time() {
        let bp = json!({"tools":[],"instructions":"worker","shield":[]});
        let mut server = Server::new(
            &bp,
            Session {
                role: plugness_ir::tool_exposure::Role::Sub,
                task_bound: true,
            },
        )
        .ok()
        .unwrap();
        assert_eq!(
            server
                .request("tools/list", &json!({}), |_, _| panic!())
                .unwrap_err()
                .code,
            -32010
        );
        server.request("initialize",&json!({"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1"}}),|_,_|panic!()).ok().unwrap();
        server
            .request("notifications/initialized", &json!({}), |_, _| panic!())
            .ok()
            .unwrap();
        assert_eq!(server.request("resources/list", &json!({}), |_, _| panic!()).unwrap()["resources"][0]["uri"], "plugness://directive");
        for params in [json!({"uri":"file:///secret"}), json!({"uri":"plugness://directive","session":"other"})] {
            assert!(server.request("resources/read", &params, |_, _| panic!("invalid URI/scope reached service")).is_err());
        }
        let resource = server.request("resources/read", &json!({"uri":"plugness://directive"}), |method, params| {
            assert_eq!(method, "context.directive");
            assert_eq!(params, &json!({}));
            Ok(json!({"text":"audited directive","revision":3,"trail_seq":12}))
        }).unwrap();
        assert_eq!(resource["contents"][0]["text"], "audited directive");
        let catalog: Vec<Value> =
            serde_json::from_str(include_str!("../../../spec/api/mcp-tools.json"))
                .ok()
                .unwrap();
        assert_eq!(catalog.len(), plugness_ir::tool_exposure::MCP_TOOLS.len());
        assert!(
            catalog
                .iter()
                .all(|v| v["inputSchema"]["additionalProperties"] == false)
        );
        assert_eq!(
            server
                .request(
                    "tools/call",
                    &json!({"name":"plugness_delegate","arguments":{}}),
                    |_, _| panic!()
                )
                .ok()
                .unwrap()["isError"],
            true
        );
        assert_eq!(
            server
                .request(
                    "tools/call",
                    &json!({"name":"plugness_read","arguments":{"operation":"list","epoch":999}}),
                    |_, _| panic!()
                )
                .ok()
                .unwrap()["isError"],
            true
        );
        let response = server
            .request(
                "tools/call",
                &json!({"name":"plugness_read","arguments":{"operation":"list"}}),
                |method, p| {
                    assert_eq!(method, "reader.query");
                    assert_eq!(p["operation"], "list");
                    Ok(crate::service_api::ok(json!({"items":[]})))
                },
            )
            .ok()
            .unwrap();
        assert_eq!(response["isError"], false);
    }
}
