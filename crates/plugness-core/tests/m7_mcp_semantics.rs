use plugness_core::mcp_server::Server;
use plugness_ir::tool_exposure::{Role, Session};
use serde_json::{Value, json};
fn ready(role: Role, delegates: bool) -> Server {
    let mut bp = json!({"tools":["Read"],"instructions":"Review"});
    if delegates {
        bp["delegate"] = json!([{"to":"worker","tools":["Read"]}]);
    }
    let mut server = Server::new(
        &bp,
        Session {
            role,
            task_bound: false,
        },
    )
    .unwrap();
    server.request("initialize",&json!({"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"m7","version":"1"}}),|_,_|panic!("no dispatch")).ok().unwrap();
    server
        .request("notifications/initialized", &json!({}), |_, _| {
            panic!("no dispatch")
        })
        .ok()
        .unwrap();
    server
}
fn reason(response: &Value) -> String {
    serde_json::from_str::<Value>(response["content"][0]["text"].as_str().unwrap()).unwrap()["error"]["reason"].as_str().unwrap().to_owned()
}
// verifies: IF-MCP-03
// case-scope: TC-PHI-003 TC-PHI-043; actual MCP protocol adapter and authorization, not Trail side effects.
#[test]
fn operator_tools_and_subagent_delegation_never_dispatch() {
    for role in [Role::Main, Role::Sub] {
        let mut server = ready(role, true);
        for name in [
            "plugness_live_set",
            "plugness_approve",
            "plugness_apply",
            "plugness_control",
        ] {
            let response = server
                .request(
                    "tools/call",
                    &json!({"name":name,"arguments":{}}),
                    |_, _| panic!("operator request dispatched"),
                )
                .ok()
                .unwrap();
            assert_eq!(reason(&response), "not_authorized");
        }
        if role == Role::Sub {
            let response=server.request("tools/call",&json!({"name":"plugness_delegate","arguments":{"blueprint":"worker","task":{"goal":"review","done_criteria":["report"]}}}),|_,_|panic!("subagent delegated")).ok().unwrap();
            assert_eq!(reason(&response), "not_authorized");
        }
    }
}
// verifies: IF-MCP-07
// case-scope: TC-PHI-107; actual MCP invalid-key contract; paired with terminology document inspection.
#[test]
fn acceptance_criteria_is_not_a_delegation_field() {
    let mut server = ready(Role::Main, true);
    for nested in [false, true] {
        let mut args =
            json!({"blueprint":"worker","task":{"goal":"review","done_criteria":["report"]}});
        if nested {
            args["task"]["acceptance_criteria"] = json!(["AC-DOM-1"]);
        } else {
            args["acceptance_criteria"] = json!(["AC-DOM-1"]);
        }
        let response = server
            .request(
                "tools/call",
                &json!({"name":"plugness_delegate","arguments":args}),
                |_, _| panic!("invalid field dispatched"),
            )
            .ok()
            .unwrap();
        assert_eq!(reason(&response), "invalid_input");
    }
    let response=server.request("tools/call",&json!({"name":"plugness_delegate","arguments":{"blueprint":"worker","task":{"goal":"review","done_criteria":["report"]}}}),|method,args| {assert_eq!(method,"task.delegate");assert_eq!(args["task"]["done_criteria"],json!(["report"]));Ok(json!({"status":"ok","data":{}}))}).ok().unwrap();
    assert_eq!(response["isError"], false);
}
