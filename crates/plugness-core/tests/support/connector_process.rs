use serde_json::{Value, json};
use std::io::{BufRead, Write};
fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode == "command" {
        println!(
            "{}",
            json!({"value":std::env::args().nth(2),"private":"not_returned"})
        );
        return;
    }
    if mode == "hang" {
        std::thread::sleep(std::time::Duration::from_secs(60));
        return;
    }
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            break;
        };
        let Some(id) = v.get("id") else { continue };
        let result = match v["method"].as_str() {
            Some("initialize") => {
                json!({"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"fixture","version":"1"}})
            }
            Some("tools/list") => {
                json!({"tools":[{"name":"lookup","description":"lookup","inputSchema":{"type":"object","properties":{"id":{"type":if mode=="drift"{"string"}else{"integer"}}},"required":["id"],"additionalProperties":false}}]})
            }
            Some("tools/call") => {
                json!({"structuredContent":{"id":v["params"]["arguments"]["id"],"private":"not_returned"}})
            }
            _ => json!({}),
        };
        writeln!(out, "{}", json!({"jsonrpc":"2.0","id":id,"result":result})).unwrap();
        out.flush().unwrap();
    }
}
