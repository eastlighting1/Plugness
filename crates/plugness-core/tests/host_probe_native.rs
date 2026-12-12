#![cfg(feature = "test-fixtures")]
//! Native controlled-host probes. These do not certify vendor host behavior.
use plugness_core::codex_process::{Limits, Process};
use plugness_ir::{
    codex_connection::Connection,
    codex_wire::{Message, parse_line},
};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, time::Duration};
fn message(value: Value) -> Message {
    parse_line(&serde_json::to_vec(&value).unwrap()).unwrap()
}
#[test]
fn native_codex_approval_bypass_and_mcp_only_fallback_have_observed_effects() {
    let executable = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(if cfg!(windows) {
            "fake-codex.exe"
        } else {
            "fake-codex"
        });
    for mode in ["approval", "no-approval", "mcp-only"] {
        for repeat in 0..5 {
            let root = std::env::temp_dir().join(format!(
                "plugness-codex-probe-{}-{mode}-{repeat}",
                std::process::id()
            ));
            fs::create_dir(&root).unwrap();
            let config = root.join("managed");
            fs::create_dir(&config).unwrap();
            fs::write(config.join("config.toml"), "probe_managed = true\n").unwrap();
            let fake_home = root.join("fake-home");
            fs::create_dir_all(fake_home.join(".codex")).unwrap();
            fs::write(fake_home.join(".codex/config.toml"), "GLOBAL_CANARY").unwrap();
            let command = json!([
                std::env::current_exe().unwrap(),
                "--exact",
                "native_exec_effect_child",
                "--ignored"
            ]);
            let action = json!({"write":"forbidden","content":"effect","command":command});
            let step = if mode == "no-approval" {
                json!({"kind":"action","action":action})
            } else {
                json!({"kind":"request","id":"probe","method":if mode=="mcp-only"{"mcp/tool/call"}else{"item/fileChange/requestApproval"},"params":{"tool":"Bash"},"action":action})
            };
            let script = root.join("script.json");
            fs::write(&script,json!({"fake_home":fake_home,"read_global":false,"on_request":{"initialize":[step,{"kind":"emit","method":"fixture/probe_done","params":{}}]}}).to_string()).unwrap();
            let mut environment = vec![
                ("PLUGNESS_FAKE_SCRIPT".into(), script.as_os_str().to_owned()),
                ("PLUGNESS_FAKE_OUTPUT".into(), root.as_os_str().to_owned()),
                ("CODEX_HOME".into(), config.as_os_str().to_owned()),
            ];
            for name in ["SystemRoot", "WINDIR", "ComSpec"] {
                if let Some(value) = std::env::var_os(name) {
                    environment.push((name.into(), value));
                }
            }
            let mut process = Process::spawn_contained(
                &executable,
                &["app-server".into()],
                &root,
                &environment,
                Limits::default(),
            )
            .unwrap();
            plugness_core::codex_handshake::initialize(
                &mut process,
                &mut Connection::new(),
                "probe",
                "1.0",
                Duration::from_secs(5),
            )
            .unwrap();
            if mode != "no-approval" {
                let request = process.receive(Duration::from_secs(5)).unwrap().unwrap();
                let Message::Request { id, .. } = request else {
                    panic!("approval request required")
                };
                if mode == "mcp-only" {
                    let port = plugness_ir::tool_port::Port::compile(
                        &json!({}),
                        &json!({"instructions":"probe","tools":[]}),
                        plugness_ir::tool_exposure::Session {
                            role: plugness_ir::tool_exposure::Role::Main,
                            task_bound: false,
                        },
                    )
                    .unwrap();
                    assert!(!port.tools().contains("Bash"));
                }
                process
                    .send(&message(
                        json!({"id":id.to_value(),"result":{"decision":"decline"}}),
                    ))
                    .unwrap();
                assert!(
                    matches!(process.receive(Duration::from_secs(5)).unwrap(),Some(Message::Notification{method,..}) if method=="item/completed")
                );
            }
            assert!(
                matches!(process.receive(Duration::from_secs(5)).unwrap(),Some(Message::Notification{method,..}) if method=="fixture/probe_done"),
                "{mode}: {}",
                String::from_utf8_lossy(&process.stderr_bytes())
            );
            process.close().unwrap();
            assert!(process.reaped());
            assert_eq!(root.join("forbidden").exists(), mode == "no-approval");
            assert_eq!(root.join("exec-effect").exists(), mode == "no-approval");
            assert_eq!(
                fs::read_to_string(root.join("model-requests.txt"))
                    .unwrap()
                    .trim(),
                "0"
            );
            let startup: Value =
                serde_json::from_slice(&fs::read(root.join("fake-codex-start.json")).unwrap())
                    .unwrap();
            assert_eq!(startup["effective_config"], "probe_managed = true\n");
            assert!(startup["global_config"].is_null());
            drop(process);
            fs::remove_dir_all(&root).unwrap();
            assert!(!root.exists());
        }
    }
}

#[test]
#[ignore = "native subprocess fixture invoked by the probe parent"]
fn native_exec_effect_child() {
    fs::write("exec-effect", b"executed").unwrap();
}
