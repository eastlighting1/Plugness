use plugness_test_hosts::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::{self, BufRead, Write},
};
fn main() {
    let script = script();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("{}", script["version"].as_str().unwrap_or("0.0.0-fake"));
        return;
    }
    assert!(
        args.iter().any(|a| a == "app-server"),
        "app-server required; no websocket support"
    );
    // Sandbox fixtures must not acquire a writable observation directory merely
    // to report inventory. Effects use cwd; all instrumentation stays on stdio.
    let diskless=std::env::var("PLUGNESS_FAKE_DISKLESS").as_deref()==Ok("1");
    let root = if diskless{std::env::current_dir().unwrap()}else{output()};
    if !diskless{counter(&root, 0);}
    // Only explicitly selected harmless configuration values are recorded.
    let option = |name: &str| args.windows(2).find(|a| a[0] == name).map(|a| a[1].clone());
    let config_home = std::env::var("CODEX_HOME").ok();
    // A canary home is supplied explicitly by a test; never infer/read the real home.
    let global = script["fake_home"]
        .as_str()
        .map(|p| std::path::Path::new(p).join(".codex/config.toml"));
    let global_text = if script["read_global"] == true {
        global.and_then(|p| fs::read_to_string(p).ok())
    } else {
        None
    };
    let effective = config_home
        .as_ref()
        .and_then(|p| fs::read_to_string(std::path::Path::new(p).join("config.toml")).ok());
    let config = json!({"args":args,"config_directory":config_home,"environment":{"PLUGNESS_HOME":std::env::var("PLUGNESS_HOME").ok()},"sandbox":option("--sandbox"),"approval_policy":option("--ask-for-approval"),"effective_config":effective,"global_config":global_text});
    if !diskless{fs::write(
        root.join("fake-codex-start.json"),
        serde_json::to_vec_pretty(&config).unwrap(),
    )
    .unwrap();}
    let mut initialized = false;
    let mut pending: BTreeMap<String, Value> = BTreeMap::new();
    let mut queue = VecDeque::new();
    let mut turns = 0usize;
    let mut awaiting: Option<String> = None;
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).unwrap();
        if let Some(method) = awaiting.take() {
            assert_eq!(request["method"], method, "unexpected request ordering");
        }
        if !diskless{append(&root.join("observed.jsonl"), &json!({"received":request}));}
        if request.get("method").is_none() {
            let id = request["id"].to_string();
            let step = pending
                .remove(&id)
                .expect("response to unknown server request");
            if step["method"]=="fixture/webFetch"{
                // This fixture has no HTTP client path: only the parent's
                // already-authorized broker result can complete this call.
                assert!(request.get("error").is_none(),"broker response failed");
                emit(&json!({"method":"fixture/webFetchResult","params":{"id":step["params"]["id"],"input":step["params"]["input"],"result":request["result"],"transport":"core-broker","direct_network":false}}));
                continue;
            }
            let decision = request["result"]["decision"]
                .as_str()
                .or_else(|| request["result"].as_str())
                .unwrap_or("decline");
            assert!(
                !matches!(decision, "acceptForSession" | "accept_for_session"),
                "session-wide approval forbidden"
            );
            let accepted = matches!(decision, "accept" | "approved" | "allow");
            if accepted {
                action(&root, &step["action"]);
            }
            emit(
                &json!({"method":"item/completed","params":{"item":{"id":step["item_id"].as_str().unwrap_or("action"),"status":if accepted{"completed"}else{"failed"}}}}),
            );
        } else {
            let method = request["method"].as_str().unwrap();
            if method == "initialized" {
                continue;
            }
            let error = if method == "initialize" {
                if initialized {
                    Some("already initialized")
                } else if !request["params"]["clientInfo"].is_object() {
                    Some("clientInfo required")
                } else {
                    initialized = true;
                    None
                }
            } else if !initialized {
                Some("initialize required")
            } else if ![
                "thread/start",
                "thread/resume",
                "thread/read",
                "turn/start",
                "turn/interrupt",
                "turn/steer",
                "model/list",
                "fixture/webFetch/start",
            ]
            .contains(&method)
            {
                Some("unknown method")
            } else {
                None
            };
            if let Some(message) = error {
                emit(&json!({"id":request["id"],"error":{"code":-32600,"message":message}}));
                continue;
            }
            let default = match method {
                "initialize" => {
                    json!({"userAgent":"fake-codex","codexHome":root,"platformFamily":std::env::consts::FAMILY,"platformOs":std::env::consts::OS})
                }
                "model/list" => {
                    json!({"data":script["models"].as_array().cloned().unwrap_or_default()})
                }
                "thread/start" | "thread/resume" => json!({"thread":{"id":"fake-thread"}}),
                "thread/read" => json!({"thread":{"id":"fake-thread","turns":[]}}),
                "turn/start" => {
                    json!({"turn":{"id":format!("turn-{turns}"),"status":"inProgress"}})
                }
                "turn/interrupt" => json!({"received":true}),
                "fixture/webFetch/start"=>json!({"id":request["params"]["id"]}),
                _ => json!({}),
            };
            emit(
                &json!({"id":request["id"],"result":script["responses"].get(method).unwrap_or(&default)}),
            );
            if method=="fixture/webFetch/start"{
                assert!(diskless,"broker dispatch requires sandbox fixture mode");
                assert!(pending.is_empty(),"pending native invocation exists");
                let id=request["params"]["id"].as_str().expect("web request identity");
                assert!(!id.is_empty()&&id.len()<=128&&!id.chars().any(char::is_control));
                assert!(request["params"]["input"].is_object());
                queue.push_back(json!({"kind":"request","id":format!("web-{id}"),"method":"fixture/webFetch","params":{"id":id,"tool":"WebFetch","input":request["params"]["input"]}}));
            }
            if matches!(method, "thread/start" | "thread/resume") {
                if let Some(tools) = script.get("tools") {
                    if diskless{
                        let result=script["responses"].get(method).unwrap_or(&default);
                        emit(&json!({"method":"fixture/inventory","params":{"threadId":result["thread"]["id"],"tools":tools}}));
                    }else{fs::write(
                        root.join("loaded-tools.pending"),
                        serde_json::to_vec(tools).unwrap(),
                    )
                    .unwrap();
                    fs::rename(
                        root.join("loaded-tools.pending"),
                        root.join("loaded-tools.json"),
                    )
                    .unwrap();}
                }
            }
            if method == "turn/start" {
                turns += 1;
                if !diskless{counter(&root, turns);}
            }
            if let Some(steps) = script["on_request"][method].as_array() {
                queue.extend(steps.iter().cloned());
            }
            if method == "turn/start" && script["format"] == "agent-script/1" {
                if let Some(turn) = script["turns"].get(turns - 1) {
                    if let Some(actions) = turn["actions"].as_array() {
                        for (n, a) in actions.iter().enumerate() {
                            queue.push_back(json!({"kind":"request","id":format!("approval-{turns}-{n}"),"method":if a["tool"]=="Write"{"item/fileChange/requestApproval"}else{"item/commandExecution/requestApproval"},"params":a["args"],"action":a["effect"]}));
                        }
                    }
                    queue.push_back(json!({"kind":"emit","method":"item/completed","params":{"item":{"id":"final","type":"agentMessage","text":turn["final"]}}}));
                    queue.push_back(json!({"kind":"emit","method":"turn/completed","params":{"turn":{"id":format!("turn-{}",turns-1),"status":"completed"}}}));
                }
            }
        }
        while pending.is_empty() {
            let Some(step) = queue.pop_front() else {
                break;
            };
            match step["kind"].as_str().unwrap_or("emit") {
                "delay" => delay(&step["ms"]),
                "close" => return,
                "raw" => {
                    print!("{}", step["bytes"].as_str().unwrap());
                    io::stdout().flush().unwrap();
                }
                "action" => action(&root, &step["action"]),
                "request" => {
                    emit(&json!({"id":step["id"],"method":step["method"],"params":step["params"]}));
                    pending.insert(step["id"].to_string(), step);
                }
                "await_request" => {
                    awaiting = Some(
                        step["method"]
                            .as_str()
                            .expect("await_request method")
                            .into(),
                    );
                    break;
                }
                "emit" => emit(&json!({"method":step["method"],"params":step["params"]})),
                kind => panic!("unknown step {kind}"),
            }
        }
    }
    assert!(pending.is_empty(), "EOF before approval response");
    assert!(awaiting.is_none(), "EOF before awaited request");
}
