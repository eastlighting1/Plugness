use serde_json::{Value, json};
use std::io::{BufRead, Write};
fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else {
            break;
        };
        let request: Value = serde_json::from_str(&line).unwrap();
        if mode == "stall-witness" {
            let root = std::env::current_dir().unwrap();
            std::fs::write(
                root.join("extension-stall.pid"),
                std::process::id().to_string(),
            )
            .unwrap();
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
        if mode == "stall" {
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
        if mode == "missing" && request["method"] != "handshake" { continue; }
        if mode == "exit" {
            std::process::exit(1);
        }
        let mut response = if request["method"] == "handshake" {
            json!({"protocol":if mode=="bad-protocol"{2}else{1},"name":"fixture"})
        } else {
            json!({"decision":if mode=="deny"{"deny"}else if mode=="ask"{"ask"}else{"allow"},"reason":"fixture"})
        };
        if mode == "malformed" {
            response["extra"] = json!(true);
        }
        if request["jsonrpc"] == "2.0" {
            response = json!({"jsonrpc":"2.0","id":request["id"],"result":response});
        }
        println!("{response}");
        if mode == "extra" {
            println!("{{}}");
        }
        std::io::stdout().flush().unwrap();
        if request["jsonrpc"] != "2.0" {
            break;
        }
    }
}
