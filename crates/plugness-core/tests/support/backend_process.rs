use serde_json::{Value, json};
use std::io::{BufRead, Write};
fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let mut output = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else {
            break;
        };
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            break;
        };
        let method = request["method"].as_str().unwrap_or("");
        let result = if method == "handshake" {
            json!({"protocol":if mode=="bad-protocol"{2}else{1},"interface":"CacheStore","name":"fixture","version":"1","capabilities":[]})
        } else if method == "CacheStore.put" {
            std::fs::write(
                "backend-fixture.json",
                serde_json::to_vec(&request["params"]["value"]).unwrap(),
            )
            .unwrap();
            json!({"ok":true})
        } else if method == "CacheStore.get" {
            let bytes = std::fs::read("backend-fixture.json").unwrap();
            json!({"value":serde_json::from_slice::<Value>(&bytes).unwrap()})
        } else {
            if mode == "stall" {
                std::thread::sleep(std::time::Duration::from_secs(10));
            }
            json!({"entries":0,"bytes":0,"domain":request["params"]["domain"]})
        };
        let response = if mode == "error" && method != "handshake" {
            json!({"jsonrpc":"2.0","id":request["id"],"error":{"code":-32000,"message":"sentinel-super-secret","data":{"reason":"sentinel-super-secret"}}})
        } else {
            json!({"jsonrpc":"2.0","id":request["id"],"result":result})
        };
        writeln!(output, "{response}").unwrap();
        output.flush().unwrap();
    }
}
