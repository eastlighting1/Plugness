use plugness_platform::SpawnAlone;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
fn main() {
    if std::env::args().nth(1).as_deref()==Some("--network-control-server") {
        let listener=std::net::TcpListener::bind("0.0.0.0:39871").unwrap();println!("NETWORK_CONTROL_READY");io::stdout().flush().unwrap();
        for stream in listener.incoming(){drop(stream.unwrap());}return;
    }
    if std::env::args().nth(1).as_deref() == Some("--hold-pipes") {
        std::fs::write("fake-descendant-started", std::process::id().to_string()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1200));
        std::fs::write("fake-descendant-finished", "done").unwrap();
        return;
    }
    let fixture:Value=std::fs::read("fake-mode.json").ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let selected=fixture["mode"].as_str().map(str::to_owned).unwrap_or_else(||std::fs::read_to_string("fake-mode.txt").unwrap_or_default());
    let mode=match selected.as_str(){"wrong-protocol"=>"handshake-protocol","bad-json"=>"wire-banner",_=>selected.as_str()}.to_owned();
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let method = request["method"].as_str().unwrap();
        if mode == "inherited-pipes" && method == "compile" {
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .arg("--hold-pipes")
                .stdin(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x08000000);
            }
            // Normally reap; the timeout regression terminates the whole group
            // while this parent and its pipe-inheriting child are still alive.
            command.spawn_alone().unwrap().wait().unwrap();
            return;
        }
        if mode == "files-method-missing" && method == "fmt" {
            println!(
                "{}",
                json!({"jsonrpc":"2.0","id":request["id"],"error":{"code":-32601,"message":"missing","data":{"reason":"method_not_found"}}})
            );
            io::stdout().flush().unwrap();
            continue;
        }
        if mode == "files-slow-export" && method == "export" {
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        if method == "compile" && mode.starts_with("wire-") {
            match mode.as_str() {
                "wire-banner" => println!("not a protocol response"),
                "wire-id" => println!("{}", json!({"jsonrpc":"2.0","id":99999,"result":{}})),
                "wire-duplicate" => println!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{{}},\"result\":{{}}}}",
                    request["id"]
                ),
                "wire-batch" => println!("[]"),
                "wire-header" => println!("{}", json!({"id":request["id"],"result":{}})),
                "wire-notification" => println!(
                    "{}",
                    json!({"jsonrpc":"2.0","method":"progress","params":{}})
                ),
                "wire-utf8" => io::stdout().write_all(b"\xff\n").unwrap(),
                "wire-partial" => {
                    print!("{{\"jsonrpc\":\"2.0\"");
                    io::stdout().flush().unwrap();
                    return;
                }
                "wire-eof" => return,
                _ => unreachable!(),
            }
            io::stdout().flush().unwrap();
            continue;
        }
        if mode == "remote-error" && method == "compile" {
            println!(
                "{}",
                json!({"jsonrpc":"2.0","id":request["id"],"error":{"code":-32602,"message":"fixture invalid params","data":{"reason":"invalid_fixture"}}})
            );
            io::stdout().flush().unwrap();
            continue;
        }
        if mode == "slow-detect" && method == "detect" {
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        if method == "compile" && std::path::Path::new("fake-log-compile.txt").exists() {
            std::fs::write(
                "fake-compile.json",
                serde_json::to_vec(&request["params"]).unwrap(),
            )
            .unwrap();
        }
        if std::path::Path::new("fake-log-methods.txt").exists() {
            let mut log = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open("fake-methods.log")
                .unwrap();
            writeln!(log, "{method}").unwrap();
        }
        if mode == "inspect-unknown-code" && method == "explain" {
            println!(
                "{}",
                json!({"jsonrpc":"2.0","id":request["id"],"error":{"code":-32602,"message":"untrusted remote text","data":{"reason":"unknown_code"}}})
            );
            io::stdout().flush().unwrap();
            continue;
        }
        if mode=="crash" && method=="compile"{std::process::exit(1);}
        if mode=="network" && method=="compile"{
            let endpoint:std::net::SocketAddr=fixture["endpoint"].as_str().expect("network control endpoint").parse().unwrap();
            let connected=std::net::TcpStream::connect_timeout(&endpoint,std::time::Duration::from_secs(2)).is_ok();
            std::fs::write("network-attempt.json",json!({"attempted":true,"connected":connected,"endpoint":endpoint.to_string()}).to_string()).unwrap();
        }
        if mode == "slow" && method == "compile" {
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        if mode == "logs" {
            io::stderr().write_all(&vec![b'x'; 65536]).unwrap();
        }
        if mode == "oversize" && method == "compile" {
            println!("{}", "x".repeat(8192));
            continue;
        }
        let mut result = if method == "handshake" {
            let capabilities = if mode.starts_with("inspect") {
                vec!["schema", "explain", "packs.list", "packs.show", "query"]
            } else if mode.starts_with("files") {
                vec!["init", "fmt", "migrate", "packs.eject", "export"]
            } else {
                vec![]
            };
            json!({"name":"fake","version":"0.1.0","protocol":1,"irVersion":plugness_types::IR_VERSION,"irVersions":[plugness_types::IR_VERSION],"capabilities":capabilities})
        } else if method == "compile" && mode.starts_with("diagnostic-") {
            let code = if mode == "diagnostic-forbidden" {
                "PLG-6001"
            } else {
                "PLG-3104"
            };
            json!({"ir":null,"diagnostics":[{"code":code,"severity":"error","message":"fixture compilation failed","file":null,"line":null,"column":null,"more":format!("plugness explain {code}")}]})
        } else if method == "detect" {
            if mode == "no-entry" {
                json!({"entry":null})
            } else {
                json!({"entry":"config.json"})
            }
        } else if mode.starts_with("inspect") {
            if mode == "inspect-bad" {
                json!({})
            } else {
                match method {
                    "schema" => {
                        json!({"schemas":[{"kind":"Project","file":"project.json","schema":{}}]})
                    }
                    "explain" => {
                        json!({"code":request["params"]["code"],"cause":"cause","resolution":"fix","example":""})
                    }
                    "packs.list" => json!({"packs":[]}),
                    "packs.show" => {
                        json!({"name":request["params"]["name"],"version":1,"contentSha256":"a".repeat(64),"files":[]})
                    }
                    _ => {
                        json!({"variables":[],"rows":[],"boolean":true,"truncated":false,"diagnostics":[]})
                    }
                }
            }
        } else if mode.starts_with("files") {
            let path = if mode == "files-bad" {
                "../escape"
            } else {
                "config.yaml"
            };
            match method {
                "fmt" => {
                    json!({"changes":[{"path":path,"changed":false,"content":null}],"diagnostics":[]})
                }
                "migrate" => {
                    json!({"plan":[{"path":path,"summary":"upgrade","content":"new"}],"diagnostics":[]})
                }
                _ => json!({"files":[{"path":path,"content":"new"}],"diagnostics":[]}),
            }
        } else if [
            "ir",
            "wrong-ir-version",
            "reads-outside",
            "two-detect",
            "network",
            "bad-ir",
            "nondeterministic",
            "stale-input",
            "missing-input",
            "plan-ir",
            "plan-shortfall",
            "plan-class-error",
            "plan-read-only",
            "plan-heterogeneous",
            "plan-manifest-change",
            "plan-connector",
            "plan-volatile",
        ]
        .contains(&mode.as_str())
        {
            let mut ir = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"fake","version":"0.1.0","binarySha256":"untrusted"},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}},"origin":{"spec":{"layer":"project","source":"config.json"}}}]});
            use sha2::Digest;
            ir["inputs"] = json!([{"path":"fake-mode.txt","sha256":format!("{:x}", sha2::Sha256::digest(mode.as_bytes()))}]);
            if mode == "stale-input" {
                std::fs::write("fake-mode.txt", "changed after compilation").unwrap();
            }
            if mode == "missing-input" {
                std::fs::remove_file("fake-mode.txt").unwrap();
            }
            if mode=="wrong-ir-version"{ir["irVersion"]=json!("999.0");}
            if mode=="reads-outside"{ir["inputs"][0]["path"]=json!("../outside.yaml");}
            if mode == "bad-ir" {
                ir["resources"][0]["spec"]["unknown"] = json!(true);
            }
            if mode == "nondeterministic" {
                ir["resources"][0]["spec"]["classes"]["standard"]["model"] =
                    json!(format!("process-{}", std::process::id()));
            }
            if mode.starts_with("plan-") {
                if mode == "plan-manifest-change" && method == "compile" {
                    let exe = std::env::current_exe().unwrap();
                    let manifest = exe.parent().unwrap().join("hosts/claude.yaml");
                    let mut file = std::fs::OpenOptions::new()
                        .append(true)
                        .open(manifest)
                        .unwrap();
                    writeln!(file, "# changed during fixture compilation").unwrap();
                }
                ir["resources"].as_array_mut().unwrap().push(json!({"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[],"shield":[]},"origin":{"spec":{"layer":"project","source":"config.json"}}}));
                if mode == "plan-shortfall" {
                    ir["resources"][1]["spec"]["requires"] = json!({"fence":"L3"});
                }
                if mode == "plan-read-only" || mode == "plan-heterogeneous" {
                    ir["resources"][1]["spec"]["fence"] =
                        json!({"fs":"read_only","net":"off","shell":"off"});
                }
                if mode == "plan-heterogeneous" {
                    ir["resources"].as_array_mut().unwrap().push(json!({"kind":"Blueprint","name":"writer","spec":{"instructions":"Write","tools":[],"shield":[]},"origin":{"spec":{"layer":"project","source":"config.json"}}}));
                }
                if mode == "plan-connector" {
                    ir["resources"][1]["spec"]["tools"] = json!(["devtools.hello"]);
                    ir["resources"][1]["spec"]["secrets"] =
                        json!({"devtools":["secret://plan_test_token"]});
                    ir["resources"].as_array_mut().unwrap().push(json!({"kind":"Connector","name":"devtools","spec":{"type":"command","tools":[{"name":"hello","description":"Hello","argv":["plugness-no-such-program"],"input":{"type":"object","properties":{},"additionalProperties":false},"output":"text","returns":["output"]}]},"origin":{"spec":{"layer":"project","source":"config.json"}}}));
                }
                if mode == "plan-volatile" {
                    ir["resources"][1]["spec"]["instructions"] =
                        json!("Started at 2026-11-05T09:00:00Z");
                }
                if mode == "plan-class-error" {
                    ir["resources"][0]["spec"]["classes"]["standard"]["effort"] = json!("ultra");
                }
            }
            json!({"ir":ir,"diagnostics":[]})
        } else {
            json!({"cwd":std::env::current_dir().unwrap(),"environment":std::env::vars().collect::<std::collections::BTreeMap<_,_>>()})
        };
        if method == "handshake" {
            if mode=="two-detect" && std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy().ends_with("other"){result["name"]=json!("other");}
            match mode.as_str() {
                "handshake-name" => result["name"] = json!("other"),
                "handshake-version" => result["version"] = json!("0.2.0"),
                "handshake-protocol" => result["protocol"] = json!(2),
                "handshake-ir" => {
                    result["irVersion"] = json!("unsupported");
                    result["irVersions"] = json!(["unsupported"]);
                }
                "handshake-capability" => result["capabilities"] = json!(["unknown"]),
                _ => (),
            }
        }
        println!(
            "{}",
            json!({"jsonrpc":"2.0","id":request["id"],"result":result})
        );
        io::stdout().flush().unwrap();
    }
    if mode == "hang-exit" {
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    if mode == "exit-failure" {
        std::process::exit(7);
    }
}
