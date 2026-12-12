//! Real MCP stdio process; no vendor host or model request is involved.
use plugness_core::{
    agent_auth::{Identity, Registry},
    session_store::{Claim, StartAttempt},
    snapshot_publication::{self, Artifacts},
    sqlite_store::Store,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        fn writable(path: &Path) {
            if let Ok(entries) = fs::read_dir(path) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if let Ok(meta) = fs::symlink_metadata(&path) {
                        if meta.is_dir() && !meta.file_type().is_symlink() {
                            writable(&path);
                        } else if meta.is_file() {
                            #[cfg(windows)] {
                                let mut p = meta.permissions();
                                #[allow(clippy::permissions_set_readonly_false)]
                                p.set_readonly(false);
                                let _ = fs::set_permissions(path, p);
                            }
                        }
                    }
                }
            }
        }
        writable(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Peer {
    child: Child,
    input: Option<ChildStdin>,
    output: mpsc::Receiver<Value>,
    reader: Option<thread::JoinHandle<()>>,
}
impl Peer {
    fn start(root: &Path) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_plugness"));
        command.args(["--root", root.to_str().unwrap(), "--domain", "default", "mcp"])
            .env("PLUGNESS_SESSION", "ses-inventory")
            .env_remove("PLUGNESS_HOME")
            .env_remove("PLUGNESS_TEST_CLOCK")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
        #[cfg(windows)] {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn().unwrap();
        let input = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (tx, output) = mpsc::channel();
        let reader = thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let Ok(value) = serde_json::from_str(&line) else { break };
                if tx.send(value).is_err() { break }
            }
        });
        Self { child, input, output, reader:Some(reader) }
    }
    fn send(&mut self, value: Value) {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{value}").unwrap();
        input.flush().unwrap();
    }
    fn call(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        let value = self.output.recv_timeout(Duration::from_secs(5)).expect("MCP response deadline");
        assert_eq!(value["id"], id, "{value}");
        value
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        self.input.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() { let _ = reader.join(); }
    }
}

#[test]
fn claimed_mcp_inventory_does_not_authorize_calls_until_running() {
    let root = std::env::temp_dir().join(format!("plugness-mcp-startup-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&root).unwrap();
    let root = Root(root.canonicalize().unwrap());
    let domain = "default".parse().unwrap();
    let session = "ses-inventory".parse().unwrap();
    let raw = json!({"irVersion":plugness_types::IR_VERSION,
        "frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},
        "inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"fixture","max_turns":2}}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":[],"domains":["default"],"policy":["base"],"shield":[]}},
            {"kind":"Policy","name":"base","spec":{"rules":[{"id":"status","tool":"plugness_status","decide":"allow"}]}}
        ]});
    let normalized = plugness_ir::document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
    let artifacts = Artifacts::from_candidate(plugness_ir::snapshot::candidate(&normalized.value).unwrap(), &BTreeMap::new()).unwrap();
    snapshot_publication::publish(&root.0, &artifacts).unwrap();
    let projection = json!({"snapshot_id":format!("sha256:{}",artifacts.digest().as_str()),"live_revision_at_start":0,
        "host":{"name":"codex"},"launched_by":"plugness","workcell":{"mode":"copy","base_commit":"none"}});
    let hash = plugness_ir::canonical::hash(&projection).unwrap();
    let record = json!({"session_id":"ses-inventory","domain":"default","blueprint":"worker",
        "snapshot_id":artifacts.digest().as_str(),"task_id":"task-1","attempt_id":"att-1","host":"codex",
        "workcell":{"mode":"copy","path":root.0,"base_commit":"none"},"fingerprint":projection,
        "fingerprint_sha256":hash,"brief_sha256":"b".repeat(64),"launched_by":"plugness","live_revision_at_start":0,
        "copy_manifest":{"schema":1,"workcell_mode":"copy","entries":[]}});
    plugness_core::session_record::create(&root.0,&domain,&session,&record).unwrap();
    let mut store = Store::open(&root.0,&domain,Default::default()).unwrap();
    let now = plugness_core::ipc_runtime::unix_millis().unwrap();
    store.create_session_task(&domain,"task-1",&"worker".parse().unwrap(),now).unwrap();
    store.claim_session_task(&domain,&Claim {task_id:"task-1",owner:"owner",lease_id:"lease",clock:now,
        lease_ms:120_000,max_concurrent:1,budget_open:true}).unwrap();
    let epoch = store.session_task(&domain,"task-1").unwrap().epoch;
    Registry::default().issue(Identity {session:"ses-inventory".into(),domain:"default".into(),blueprint:"worker".into(),epoch},
        &root.0.join(".plugness/state/sessions/ses-inventory")).unwrap();
    let fingerprint = hash.parse().unwrap();
    let attempt = StartAttempt {task_id:"task-1",owner:"owner",attempt_id:"att-1",session_id:"ses-inventory",
        host:"codex",fingerprint:&fingerprint,clock:now,host_pid:Some(std::process::id())};
    store.start_session_attempt(&domain,&attempt).unwrap();
    let mut peer = Peer::start(&root.0);
    assert!(peer.call(1,"initialize",json!({"protocolVersion":"2025-03-26","capabilities":{},
        "clientInfo":{"name":"startup-regression","version":"1"}})).get("result").is_some());
    peer.send(json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}));
    let list = peer.call(2,"tools/list",json!({}));
    assert!(list["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"]=="plugness_status"));
    let args = json!({"name":"plugness_status","arguments":{"task_id":"task-1"}});
    assert_eq!(peer.call(3,"tools/call",args.clone())["error"]["code"],-32012);
    assert_eq!(peer.call(4,"resources/read",json!({"uri":"plugness://directive"}))["error"]["code"],-32012);
    assert_eq!(store.session_task(&domain,"task-1").unwrap().state,"claimed");
    store.session_running(&domain,&attempt,true).unwrap();
    let status = peer.call(5,"tools/call",args);
    assert!(status.get("error").is_none(),"{status}");
    assert_eq!(status["result"]["isError"],false,"{status}");
    assert_eq!(status["result"]["structuredContent"]["status"],"ok","{status}");
    Registry::for_project(&root.0,&domain).revoke("ses-inventory").unwrap();
    peer.send(json!({"jsonrpc":"2.0","id":6,"method":"tools/list","params":{}}));
    assert!(matches!(peer.output.recv_timeout(Duration::from_secs(5)),Err(mpsc::RecvTimeoutError::Disconnected)));
    drop(peer);
    drop(store);
}
