//! Synthetic stdio peer for protocol tests; does not run Codex or contact a model.
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

fn receive(reader: &mut impl BufRead) -> Value {
    let mut line = String::new();
    assert!(reader.read_line(&mut line).unwrap() > 0);
    let value: Value = serde_json::from_str(&line).unwrap();
    assert!(value.get("jsonrpc").is_none());
    value
}
fn send(writer: &mut impl Write, value: Value) {
    serde_json::to_writer(&mut *writer, &value).unwrap();
    writer.write_all(b"\n").unwrap();
    writer.flush().unwrap();
}
fn main() {
    if std::env::args().nth(1).as_deref()==Some("--version") {println!("codex 0.118.0");return;}
    match std::env::args().nth(1).as_deref() {
        Some("hold-pipes") => {
            std::thread::sleep(std::time::Duration::from_millis(500));
            return;
        }
        Some("descendant-pipes") => {
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command.arg("hold-pipes");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x0800_0000);
            }
            let mut descendant = command.spawn().unwrap();
            send(
                &mut io::stdout().lock(),
                json!({"method":"fixture/descendant_started","params":{}}),
            );
            let _ = descendant.wait();
            return;
        }
        Some("silent") => loop {
            std::thread::park();
        },
        Some("floodstderr") => {
            // Larger than a pipe buffer: a missing stderr drainer deadlocks.
            let mut stderr = io::stderr().lock();
            stderr.write_all(&vec![b'x'; 128 * 1024]).unwrap();
            stderr.flush().unwrap();
        }
        Some("malformed") => {
            io::stdout().write_all(b"not-json\n").unwrap();
            io::stdout().flush().unwrap();
            return;
        }
        Some("partial") => {
            io::stdout().write_all(b"{\"id\":1").unwrap();
            io::stdout().flush().unwrap();
            return;
        }
        None
        | Some("notification-drip")
        | Some("approval-bridge")
        | Some("session-flow")
        | Some("managed-flow")
        | Some("managed-options")
        | Some("fault-recovery")
        | Some("doctor-probe") => (),
        Some("identity-check") => {
            let expected: Value = serde_json::from_str(&std::env::args().nth(2).unwrap()).unwrap();
            for key in ["PLUGNESS_ROOT", "PLUGNESS_DOMAIN", "PLUGNESS_SESSION"] {
                assert_eq!(std::env::var(key).unwrap(), expected[key].as_str().unwrap());
            }
            for key in ["CODEX_HOME", "HOME", "USERPROFILE"] {
                if let Some(home) = expected.get("managed_home").and_then(Value::as_str) {
                    assert_eq!(std::env::var(key).unwrap(), home);
                }
            }
            if let Some(base) = expected.get("native_gateway").and_then(Value::as_str) {
                let args: Vec<_> = std::env::args().skip(3).collect();
                for setting in ["model_provider=\"openai\"".to_owned(),
                    format!("openai_base_url={}", serde_json::to_string(base).unwrap()),
                    "features.enable_request_compression=false".to_owned(),
                    "features.shell_tool=false".to_owned(),
                    "features.unified_exec=false".to_owned()] {
                    assert!(args.windows(2).any(|pair| pair[0] == "-c" && pair[1] == setting));
                }
            }
            assert!(std::env::var("PLUGNESS_AGENT_TOKEN").is_err());
        }
        Some("app-server") => (),
        Some(_) => panic!("unknown synthetic fixture mode"),
    }
    let mut reader = io::stdin().lock();
    let mut writer = io::stdout().lock();
    let initialize = receive(&mut reader);
    if std::env::args().nth(1).as_deref() == Some("notification-drip") {
        for _ in 0..8 {
            send(
                &mut writer,
                json!({"method":"fixture/progress","params":{}}),
            );
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
    }
    assert_eq!(initialize["method"], "initialize");
    assert_eq!(
        initialize["params"]["clientInfo"]["name"],
        if matches!(
            std::env::args().nth(1).as_deref(),
            Some("app-server" | "managed-flow" | "managed-options" | "doctor-probe" | "identity-check")
        ) {
            "plugness"
        } else {
            "fixture-client"
        }
    );
    assert_eq!(
        initialize["params"]["capabilities"]["experimentalApi"],
        std::env::args().any(|arg| arg.starts_with("openai_base_url="))
    );
    send(
        &mut writer,
        json!({"id":initialize["id"],"result":{
            "codexHome":std::env::temp_dir().to_str().unwrap(),
            "platformFamily":"fixture", "platformOs":"fixture", "userAgent":"synthetic-codex-test"
        }}),
    );
    let initialized = receive(&mut reader);
    assert_eq!(initialized, json!({"method":"initialized","params":{}}));
    if std::env::args().nth(1).as_deref()==Some("doctor-probe") || (std::env::args().nth(1).as_deref()==Some("app-server") && std::env::current_dir().unwrap().parent().and_then(|p|p.file_name()).is_some_and(|s|s.to_string_lossy().starts_with("plugness-doctor-"))) {
        let request=receive(&mut reader);assert_eq!(request["method"],"command/exec");
        assert_eq!(request["params"]["sandboxPolicy"],json!({"type":"readOnly","networkAccess":false}));
        let mode=std::env::args().nth(2).unwrap_or_else(||"deny".into());
        if mode=="rpcerror" {send(&mut writer,json!({"id":request["id"],"error":{"code":-32601,"message":"unsupported"}}));}
        else if mode=="deny-all" {send(&mut writer,json!({"id":request["id"],"result":{"exitCode":1,"stdout":"","stderr":"sandbox initialization failed"}}));}
        else {
            let args=request["params"]["command"].as_array().unwrap();
            let output=std::process::Command::new(args[0].as_str().unwrap()).args(args[1..].iter().map(|a|a.as_str().unwrap())).output().unwrap();
            assert!(output.status.success());
            send(&mut writer,json!({"id":request["id"],"result":{"exitCode":0,"stdout":String::from_utf8(output.stdout).unwrap(),"stderr":""}}));
            let request=receive(&mut reader);assert_eq!(request["method"],"command/exec");
            assert_eq!(request["params"]["sandboxPolicy"],json!({"type":"readOnly","networkAccess":false}));
            if mode=="bypass" || mode=="lie" {
                let args=request["params"]["command"].as_array().unwrap();
                let mut command=std::process::Command::new(args[0].as_str().unwrap());
                command.args(args[1..].iter().map(|a|a.as_str().unwrap())).current_dir(request["params"]["cwd"].as_str().unwrap());
                assert!(command.output().unwrap().status.success());
            }
            send(&mut writer,json!({"id":request["id"],"result":{"exitCode":if mode=="bypass" {0}else{1},"stdout":"","stderr":"fixture"}}));
        }
        let mut line=String::new();assert_eq!(reader.read_line(&mut line).unwrap(),0,"doctor must not send model turn");return;
    }
    if std::env::args().nth(1).as_deref()==Some("fault-recovery") {
        let script:Value=serde_json::from_str(&std::env::args().nth(2).unwrap()).unwrap();
        match script["phase"].as_str().unwrap(){
            "stop"|"write"=>{
                send(&mut writer,json!({"method":"turn/started","params":{"threadId":"thread-fault","turn":{"id":"turn-fault","status":"inProgress","items":[]}}}));
                if script["phase"]=="stop" {
                    let request=receive(&mut reader);assert_eq!(request["method"],"turn/interrupt");send(&mut writer,json!({"id":request["id"],"result":{}}));
                }else{
                    send(&mut writer,json!({"method":"item/started","params":{"threadId":"thread-fault","turnId":"turn-fault","item":{"id":"write-fault","type":"fileChange","status":"inProgress"}}}));
                    let path=script["effect"].as_str().unwrap();let mut file=std::fs::OpenOptions::new().create_new(true).write(true).open(path).unwrap();file.write_all(b"one external effect").unwrap();file.sync_all().unwrap();
                }
                return;
            }
            "read"=>{let request=receive(&mut reader);assert_eq!(request["method"],"thread/read");assert_eq!(request["params"],json!({"threadId":"thread-fault","includeTurns":true}));send(&mut writer,json!({"id":request["id"],"result":script["result"]}));let mut line=String::new();assert_eq!(reader.read_line(&mut line).unwrap(),0,"recovery must not emit an action");return;}
            _=>panic!("bad recovery phase")
        }
    }
    if std::env::args().nth(1).as_deref() == Some("managed-options") {
        let tools:Value=serde_json::from_str(&std::env::args().nth(2).unwrap()).unwrap();
        let trace=std::path::PathBuf::from(std::env::args().nth(3).unwrap());
        send(&mut writer,json!({"method":"fixture/inventory","params":{"tools":tools}}));
        let thread=receive(&mut reader);assert_eq!(thread["method"],"thread/start");let cwd=&thread["params"]["cwd"];
        send(&mut writer,json!({"id":thread["id"],"result":{"thread":{"id":"options-thread","cliVersion":"0.118.0","createdAt":1,"updatedAt":1,"cwd":cwd,"ephemeral":false,"modelProvider":"fixture","preview":"","source":"appServer","status":{"type":"idle","activeFlags":[]},"turns":[]},"cwd":cwd,"model":thread["params"]["model"],"modelProvider":"fixture","approvalPolicy":"untrusted","approvalsReviewer":"user","sandbox":{"type":"readOnly","networkAccess":false}}}));
        let mut observations=Vec::new();
        for index in 1..=2 {
            let turn=receive(&mut reader);assert_eq!(turn["method"],"turn/start");observations.push(turn["params"].clone());
            std::fs::write(&trace,serde_json::to_vec(&observations).unwrap()).unwrap();
            let id=format!("options-turn-{index}");let value=json!({"id":id,"items":[],"status":"inProgress"});
            send(&mut writer,json!({"id":turn["id"],"result":{"turn":value}}));
            send(&mut writer,json!({"method":"turn/started","params":{"threadId":"options-thread","turn":value}}));
            send(&mut writer,json!({"method":"thread/compacted","params":{"threadId":"options-thread"}}));
            let steer=receive(&mut reader);assert_eq!(steer["method"],"turn/steer");assert_eq!(steer["params"]["expectedTurnId"],id);
            send(&mut writer,json!({"id":steer["id"],"result":{"turnId":id}}));
            send(&mut writer,json!({"method":"item/completed","params":{"threadId":"options-thread","turnId":id,"item":{"id":format!("answer-{index}"),"type":"agentMessage","text":"{\"ok\":true}"}}}));
            send(&mut writer,json!({"method":"turn/completed","params":{"threadId":"options-thread","turn":{"id":id,"items":[],"status":"completed"}}}));
        }
        // Any third turn would violate the tightened cap. EOF/termination is expected.
        let mut line=String::new();assert_eq!(reader.read_line(&mut line).unwrap(),0,"unexpected third turn");return;
    }
    if std::env::args().nth(1).as_deref() == Some("managed-flow") {
        let tools: Value = serde_json::from_str(&std::env::args().nth(2).unwrap()).unwrap();
        send(
            &mut writer,
            json!({"method":"fixture/inventory","params":{"tools":tools}}),
        );
        let thread = receive(&mut reader);
        assert_eq!(thread["method"], "thread/start");
        let cwd = &thread["params"]["cwd"];
        send(
            &mut writer,
            json!({"id":thread["id"],"result":{"thread":{"id":"managed-thread","cliVersion":"0.118.0","createdAt":1,"updatedAt":1,"cwd":cwd,"ephemeral":false,"modelProvider":"fixture","preview":"","source":"appServer","status":{"type":"idle","activeFlags":[]},"turns":[]},"cwd":cwd,"model":thread["params"]["model"],"modelProvider":"fixture","approvalPolicy":"untrusted","approvalsReviewer":"user","sandbox":{"type":"readOnly","networkAccess":false}}}),
        );
        let turn = receive(&mut reader);
        assert_eq!(turn["method"], "turn/start");
        assert_eq!(turn["params"]["model"], "model");
        let value = json!({"id":"managed-turn","items":[],"status":"inProgress"});
        send(
            &mut writer,
            json!({"id":turn["id"],"result":{"turn":value}}),
        );
        send(
            &mut writer,
            json!({"method":"turn/started","params":{"threadId":"managed-thread","turn":value}}),
        );
        send(
            &mut writer,
            json!({"method":"thread/compacted","params":{"threadId":"managed-thread"}}),
        );
        let steer = receive(&mut reader);
        assert_eq!(steer["method"], "turn/steer");
        assert_eq!(steer["params"]["expectedTurnId"], "managed-turn");
        send(
            &mut writer,
            json!({"id":steer["id"],"result":{"turnId":"managed-turn"}}),
        );
        send(
            &mut writer,
            json!({"method":"item/completed","params":{"threadId":"managed-thread","turnId":"managed-turn","item":{"id":"answer","type":"agentMessage","text":"{\"ok\":true}"}}}),
        );
        send(
            &mut writer,
            json!({"method":"turn/completed","params":{"threadId":"managed-thread","turn":{"id":"managed-turn","items":[],"status":"completed"}}}),
        );
        loop {
            std::thread::park();
        }
    }
    if std::env::args().nth(1).as_deref() == Some("session-flow") {
        session_flow(&mut reader, &mut writer);
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("approval-bridge") {
        let params: Value = serde_json::from_str(
            &std::env::var("PLUGNESS_FIXTURE_APPROVAL_PARAMS").expect("fixture approval params"),
        )
        .unwrap();
        assert!(params.is_object());
        let method = std::env::var("PLUGNESS_FIXTURE_APPROVAL_METHOD")
            .unwrap_or_else(|_| "item/commandExecution/requestApproval".into());
        let expected =
            std::env::var("PLUGNESS_FIXTURE_EXPECT_DECISION").unwrap_or_else(|_| "accept".into());
        send(
            &mut writer,
            json!({"id":"fixture-approval","method":method,"params":params}),
        );
        if std::env::var("PLUGNESS_FIXTURE_CANCEL_BEFORE_RESPONSE").as_deref() == Ok("1") {
            send(
                &mut writer,
                json!({"method":"serverRequest/resolved","params":{
                    "threadId":params["threadId"],"requestId":"fixture-approval"
                }}),
            );
            // No response is consumed after cancellation; the parent must close.
            loop {
                std::thread::park();
            }
        }
        let answer = receive(&mut reader);
        assert_eq!(
            answer,
            json!({"id":"fixture-approval","result":{"decision":expected}})
        );
        send(
            &mut writer,
            json!({"method":"serverRequest/resolved","params":{
                "threadId":params["threadId"],"requestId":"fixture-approval"
            }}),
        );
        send(
            &mut writer,
            json!({"method":"fixture/complete","params":{}}),
        );
        return;
    }
    let models = receive(&mut reader);
    assert_eq!(models["method"], "model/list");
    send(
        &mut writer,
        json!({"id":models["id"],"result":{"data":[],"nextCursor":null}}),
    );
    send(
        &mut writer,
        json!({"method":"fixture/notification","params":{"synthetic":true}}),
    );
    send(
        &mut writer,
        json!({"id":"fixture-server-01","method":"item/commandExecution/requestApproval","params":{"command":"fixture-only"}}),
    );
    let answer = receive(&mut reader);
    assert_eq!(
        answer,
        json!({"id":"fixture-server-01","result":{"decision":"decline"}})
    );
    send(
        &mut writer,
        json!({"method":"fixture/complete","params":{}}),
    );
}

fn session_flow(reader: &mut impl BufRead, writer: &mut impl Write) {
    let scenario = std::env::var("PLUGNESS_FIXTURE_SESSION_SCENARIO").unwrap();
    let thread = receive(reader);
    assert!(matches!(
        thread["method"].as_str(),
        Some("thread/start" | "thread/resume")
    ));
    let dynamic=thread["params"]["dynamicTools"].is_array();
    assert_eq!(thread["params"]["approvalPolicy"], if dynamic {"never"}else{"untrusted"});
    let instructions=thread["params"]["developerInstructions"].as_str().expect("pinned Blueprint instructions on wire");
    assert!(instructions.starts_with("Work"));
    if dynamic {
        assert!(instructions.contains("Core checks the admitted Tool Port, Policy, Fence, and audit before any effect"));
        assert!(instructions.contains("Respect denials; never bypass them"));
    }
    assert!(instructions.contains("pinned Check JSON schema exactly"));
    assert_eq!(thread["params"]["approvalsReviewer"], "user");
    assert_eq!(thread["params"]["sandbox"], "read-only");
    let cwd = thread["params"]["cwd"].clone();
    let approval = |thread_id: &str, turn_id: &str| json!({"id":"session-approval","method":"item/commandExecution/requestApproval","params":{"threadId":thread_id,"turnId":turn_id,"itemId":"fixture-item","command":"pwd","cwd":cwd}});
    if scenario == "premature" {
        send(writer, approval("fixture-thread", "fixture-turn"));
        loop {
            std::thread::park();
        }
    }
    let response = json!({"thread":{"id":"fixture-thread","cliVersion":"0.118.0","createdAt":1,"updatedAt":1,"cwd":cwd,"ephemeral":false,"modelProvider":"fixture","preview":"","source":"appServer","status":{"type":if scenario == "active-resume" {"active"} else {"idle"},"activeFlags":[]},"turns":[]},"cwd":cwd,"model":thread["params"]["model"],"modelProvider":"fixture","approvalPolicy":if scenario == "relaxed-policy" {"never"} else {"untrusted"},"approvalsReviewer":"user","sandbox":{"type":"readOnly","networkAccess":false}});
    let mut response = response;
    if dynamic {response["approvalPolicy"]=json!("never");}
    if scenario == "history-resume" {
        response["thread"]["turns"] =
            json!([{ "id":"prior-turn","status":"completed","items":[] }]);
    }
    if scenario == "wrong-resume" {
        response["thread"]["id"] = json!("wrong-thread");
    }
    send(writer, json!({"id":thread["id"],"result":response}));
    if matches!(
        scenario.as_str(),
        "relaxed-policy" | "active-resume" | "wrong-resume"
    ) {
        loop {
            std::thread::park();
        }
    }
    let turn = receive(reader);
    assert_eq!(turn["method"], "turn/start");
    assert_eq!(turn["params"]["threadId"], "fixture-thread");
    assert_eq!(turn["params"]["outputSchema"],json!({"type":"object","properties":{"summary":{"type":"string"}},"required":["summary"],"additionalProperties":false}));
    let value = json!({"id":"fixture-turn","items":[],"status":"inProgress"});
    let started =
        json!({"method":"turn/started","params":{"threadId":"fixture-thread","turn":value}});
    let mut response = json!({"id":turn["id"],"result":{"turn":value}});
    if scenario == "conflicting-turn-response" {
        response["result"]["turn"]["id"] = json!("wrong-turn");
    }
    if scenario == "response-first" {
        send(writer, response);
        send(writer, started);
    } else {
        send(writer, started);
        send(writer, response);
    }
    let completed = json!({"method":"turn/completed","params":{"threadId":"fixture-thread","turn":{"id":"fixture-turn","items":[],"status":"completed"}}});
    if matches!(scenario.as_str(), "dynamic-read-content" | "dynamic-read-structured") {
        let definitions = thread["params"]["dynamicTools"].as_array().unwrap();
        assert_eq!(definitions.len(), 1, "only the admitted Read tool may be registered");
        assert_eq!(definitions[0]["type"], "function");
        assert_eq!(definitions[0]["name"], "Read");
        assert_eq!(definitions[0]["inputSchema"]["required"], json!(["path"]));
        let structured = scenario == "dynamic-read-structured";
        send(writer, json!({"id":"dynamic-read","method":"item/tool/call","params":{
            "threadId":"fixture-thread","turnId":"fixture-turn","callId":"dynamic-call-1",
            "tool":"Read","arguments":{"path":"src/main.rs"},"namespace":null,
            "supportedResultFormat":if structured {json!("structuredContent")} else {Value::Null}
        }}));
        let result = receive(reader);
        assert_eq!(result["id"], "dynamic-read");
        assert!(result.get("error").is_none());
        let payload = json!({"content":"synthetic file content","sha256":"a".repeat(64)});
        let expected = if structured {
            json!({"structuredContent":payload,"success":true})
        } else {
            json!({"contentItems":[{"type":"inputText","text":payload.to_string()}],"success":true})
        };
        assert_eq!(result["result"], expected);
        send(writer, completed);
        send(writer, json!({"method":"fixture/dynamicReplyVerified","params":{}}));
        loop { std::thread::park(); }
    }
    if scenario == "stop-grace" {
        let interrupt = receive(reader);
        assert_eq!(interrupt["method"], "turn/interrupt");
        assert_eq!(interrupt["params"]["turnId"], "fixture-turn");
        send(writer, approval("fixture-thread", "fixture-turn"));
        let refused = receive(reader);
        assert_eq!(refused["result"]["decision"], "decline");
        send(writer, json!({"method":"fixture/stopRefused","params":{}}));
        loop {
            std::thread::park();
        }
    }
    if scenario == "two-turns" {
        send(writer, completed);
        let next = receive(reader);
        assert_eq!(next["method"], "turn/start");
        let value = json!({"id":"fixture-turn-2","items":[],"status":"inProgress"});
        send(
            writer,
            json!({"method":"turn/started","params":{"threadId":"fixture-thread","turn":value}}),
        );
        send(writer, json!({"id":next["id"],"result":{"turn":value}}));
        send(writer, approval("fixture-thread", "fixture-turn-2"));
        loop {
            std::thread::park();
        }
    }
    if scenario == "terminal-before-callback" {
        send(writer, completed.clone());
    }
    send(
        writer,
        approval(
            if scenario == "wrong-thread" {
                "wrong-thread"
            } else {
                "fixture-thread"
            },
            if scenario == "wrong-turn" {
                "wrong-turn"
            } else {
                "fixture-turn"
            },
        ),
    );
    if scenario == "pending-then-terminal" {
        send(writer, completed);
    }
    loop {
        std::thread::park();
    }
}
