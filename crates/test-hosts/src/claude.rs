use plugness_test_hosts::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
fn hook(root: &Path, step: &Value) -> Value {
    let event = step["event"].as_str().unwrap();
    let hook =
        std::env::var_os("PLUGNESS_FAKE_HOOK").expect("PLUGNESS_FAKE_HOOK executable required");
    let mut child = Command::new(hook)
        .args(["hook", "claude", event])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let payload = if let Some(file) = step["payload_file"].as_str() {
        fs::read(file).unwrap()
    } else if let Some(raw) = step["raw"].as_str() {
        raw.as_bytes().to_vec()
    } else if step["oversize"] == true {
        vec![b'x'; 8 * 1024 * 1024 + 1]
    } else {
        serde_json::to_vec(&step["payload"]).unwrap()
    };
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&payload);
    });
    let mut stdout = child.stdout.take().unwrap();
    let out = std::thread::spawn(move || {
        let mut v = Vec::new();
        stdout.read_to_end(&mut v).unwrap();
        v
    });
    let mut stderr = child.stderr.take().unwrap();
    let err = std::thread::spawn(move || {
        let mut v = Vec::new();
        stderr.read_to_end(&mut v).unwrap();
        v
    });
    let begin = Instant::now();
    let limit = Duration::from_millis(step["timeout_ms"].as_u64().unwrap_or(3000));
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if begin.elapsed() > limit {
            timed_out = true;
            child.kill().unwrap();
            break child.wait().unwrap();
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    writer.join().unwrap();
    let bytes = out.join().unwrap();
    let errors = err.join().unwrap();
    let parsed: Option<Value> = serde_json::from_slice(&bytes).ok();
    let class = if timed_out || !status.success() {
        "deny"
    } else if let Some(parsed) = parsed.as_ref() {
        parsed["hookSpecificOutput"]["permissionDecision"]
            .as_str()
            .or_else(|| parsed["decision"].as_str())
            .unwrap_or("allow")
    } else {
        "deny"
    };
    if let Some(expected) = step["expect"].as_str() {
        assert!(
            expected == "any" || expected == class,
            "{event}: expected {expected}, got {class}"
        );
    }
    json!({"event":event,"class":class,"timed_out":timed_out,"exit_code":status.code(),"output":parsed,"stdout":String::from_utf8_lossy(&bytes),"stderr":String::from_utf8_lossy(&errors)})
}
fn main() {
    let script = script();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("{}", script["version"].as_str().unwrap_or("0.0.0-fake"));
        return;
    }
    assert!(
        args.iter()
            .any(|a| ["hook-caller", "driver-child"].contains(&a.as_str())),
        "hook-caller or driver-child required"
    );
    let root = output();
    if let Some(tools) = script.get("tools") {
        fs::write(
            root.join("loaded-tools.pending"),
            serde_json::to_vec(tools).unwrap(),
        )
        .unwrap();
        fs::rename(
            root.join("loaded-tools.pending"),
            root.join("loaded-tools.json"),
        )
        .unwrap();
    }
    counter(&root, 0);
    let mut context = String::new();
    let mut requests = 0usize;
    let mut steps = script["steps"].as_array().cloned().unwrap_or_default();
    if script["format"] == "agent-script/1" {
        for turn in script["turns"].as_array().unwrap() {
            steps.push(json!({"event":"user_prompt","payload":{"prompt":turn["prompt"]}}));
            if let Some(actions) = turn["actions"].as_array() {
                for a in actions {
                    steps.push(json!({"event":"tool_call","payload":{"tool_name":a["tool"],"tool_input":a["args"]},"effect":a["effect"]}));
                }
            }
            steps.push(json!({"event":"stop","payload":{"message":turn["final"]}}));
        }
    }
    for step in steps {
        delay(&step["after_ms"]);
        match step["event"].as_str().unwrap() {
            "sleep" => {
                delay(&step["ms"]);
                continue;
            }
            "crash" => std::process::exit(1),
            "exit" => return,
            "raw" => {
                print!("{}", step["bytes"].as_str().unwrap());
                std::io::stdout().flush().unwrap();
                continue;
            }
            "user_prompt" => {
                requests += 1;
                counter(&root, requests);
            }
            "compaction" => context.clear(),
            _ => {}
        }
        let parallel = step["parallel"].as_u64().unwrap_or(1);
        let results = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..parallel)
                .map(|_| scope.spawn(|| hook(&root, &step)))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .collect::<Vec<_>>()
        });
        for result in results {
            if result["class"] == "allow" {
                action(&root, &step["effect"]);
            }
            if let Some(block) =
                result["output"]["hookSpecificOutput"]["additionalContext"].as_str()
            {
                if !context.contains(block) {
                    context.push_str(block);
                    context.push('\n');
                }
            }
            append(&root.join("observed.jsonl"), &result);
        }
        fs::write(root.join("context.txt"), &context).unwrap();
    }
}
