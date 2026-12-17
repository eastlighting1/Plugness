//! Deterministic native stream-json host, never vendor acceptance evidence.
use serde_json::{Value, json};
use std::io::{BufRead, Write};
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let tools: Value = serde_json::from_str(&args[1]).unwrap();
    let path = &args[2];
    let mode = &args[3];
    let mut trace = Vec::new();
    let mut model = "model".to_string();
    let mut effort = Value::Null;
    let send = |value: Value| {
        println!("{value}");
        std::io::stdout().flush().unwrap();
    };
    for line in std::io::stdin().lock().lines() {
        let value: Value = serde_json::from_str(&line.unwrap()).unwrap();
        trace.push(value.clone());
        std::fs::write(path, serde_json::to_vec(&trace).unwrap()).unwrap();
        match value["type"].as_str() {
            Some("control_request") => match value["request"]["subtype"].as_str() {
                Some("initialize") => send(
                    json!({"type":"system","subtype":"init","claude_code_version":"fixture","session_id":"host-session","model":model,"tools":tools}),
                ),
                Some("set_model") => {
                    if mode == "timeout" {
                        continue;
                    }
                    let id = if mode == "stale" {
                        json!("stale")
                    } else {
                        value["request_id"].clone()
                    };
                    if mode != "reject" {
                        model = value["request"]["model"].as_str().unwrap().into();
                    }
                    send(
                        json!({"type":"control_response","response":{"subtype":if mode=="reject"{"error"}else{"success"},"request_id":id}}),
                    );
                }
                Some("apply_flag_settings") => {
                    // `ignored-effort` acknowledges the setting but keeps its value.
                    if mode != "ignored-effort" {
                        effort = value["request"]["settings"]["effortLevel"].clone();
                    }
                    send(
                        json!({"type":"control_response","response":{"subtype":if mode=="reject-effort"{"error"}else{"success"},"request_id":value["request_id"]}}),
                    );
                }
                Some("get_settings") => send(
                    json!({"type":"control_response","response":{"subtype":"success","request_id":value["request_id"],"response":{"applied":{"model":model,"effort":effort}}}}),
                ),
                _ => panic!("unknown request"),
            },
            Some("user") => {
                let root = std::env::var("PLUGNESS_ROOT").unwrap();
                let db = rusqlite::Connection::open(
                    std::path::Path::new(&root).join(plugness_core::sqlite_store::PATH),
                )
                .unwrap();
                let rev:i64=db.query_row("SELECT coalesce(max(json_extract(payload,'$.revision')),-1) FROM trail WHERE type='config_applied'",[],|r|r.get(0)).unwrap();
                send(
                    json!({"type":"result","subtype":"success","is_error":false,"usage":{"input_tokens":1,"output_tokens":1},"result":json!({"model":model,"audit_revision_before_input":rev}).to_string()}),
                );
            }
            _ => panic!("unexpected input"),
        }
    }
}
