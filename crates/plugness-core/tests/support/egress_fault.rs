use super::*;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Instant,
};
fn base64(bytes: &[u8]) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::new();
    for c in bytes.chunks(3) {
        let a = c[0];
        let b = c.get(1).copied().unwrap_or(0);
        let d = c.get(2).copied().unwrap_or(0);
        result.push(alphabet[(a >> 2) as usize] as char);
        result.push(alphabet[(((a & 3) << 4) | (b >> 4)) as usize] as char);
        result.push(if c.len() > 1 {
            alphabet[(((b & 15) << 2) | (d >> 6)) as usize] as char
        } else {
            '='
        });
        result.push(if c.len() > 2 {
            alphabet[(d & 63) as usize] as char
        } else {
            '='
        });
    }
    result
}
#[test]
fn vt_flt_39_native_proxy_kill_denies_web_and_never_rebinds() {
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let upstream_address = upstream.local_addr().unwrap();
    upstream.set_nonblocking(true).unwrap();
    let mut f = Fixture::configured(None, true);
    f.profile.tools.insert("WebFetch".into());
    let mut raw = plugness_core::snapshot_store::load_artifacts(&f.root, &f.digest).unwrap();
    for r in raw["resources"].as_array_mut().unwrap() {
        match r["kind"].as_str() {
            Some("Blueprint") => {
                r["spec"]["tools"] = json!(["Read", "WebFetch"]);
                r["spec"]["fence"]["net"] = json!("egress");
                r["spec"]["fence"]["fs"] = json!("read_only");
            }
            Some("Policy") => r["spec"]["rules"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id":"web","tool":"WebFetch","decide":"allow"})),
            Some("Egress") => {
                r["spec"]["allow"] = json!(["127.0.0.1"]);
                r["spec"]["allow_ip"] = json!(["127.0.0.1"]);
                r["spec"]["ports"] = json!([upstream_address.port()]);
            }
            _ => {}
        }
    }
    let normalized = document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
    let metadata = fs::metadata(f.root.join("input.txt")).unwrap();
    let stamps = BTreeMap::from([(
        "input.txt".into(),
        snapshot::FileStamp {
            size: metadata.len(),
            mtime_ms: metadata
                .modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64,
        },
    )]);
    let artifacts =
        Artifacts::from_candidate(snapshot::candidate(&normalized.value).unwrap(), &stamps)
            .unwrap();
    snapshot_publication::publish(&f.root, &artifacts).unwrap();
    f.digest = artifacts.digest().clone();
    let mut driver = f.driver(Some(json!(f.tools())), false);
    let mut store = Store::open(&f.root, &f.domain, Default::default()).unwrap();
    let clock = FakeClock::new(1000).unwrap();
    let run = f.start(&mut store, &mut driver, &clock).unwrap();
    let proxy = run.network.as_ref().unwrap();
    let address = proxy.address();
    let pid = proxy
        .process_id()
        .expect("session must own a real proxy child");
    assert_ne!(pid, std::process::id());
    let url = url::Url::parse(&proxy.environment()[0].1).unwrap();
    let authorization =
        base64(format!("{}:{}", url.username(), url.password().unwrap()).as_bytes());
    let target = format!("http://{upstream_address}/fixture");
    let mut request = TcpStream::connect(address).unwrap();
    request
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    request.write_all(format!("GET {target} HTTP/1.1\r\nHost: {upstream_address}\r\nProxy-Authorization: Basic {authorization}\r\nConnection: close\r\n\r\n").as_bytes()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let (mut peer, _) = loop {
        match upstream.accept() {
            Ok(v) => break v,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("{e}"),
        }
    };
    // Windows gives an accepted socket the mode of its listener.
    peer.set_nonblocking(false).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    // Read the whole request: closing with unread bytes resets the connection
    // and can discard the reply.
    let mut received = Vec::new();
    while !received.windows(4).any(|end| end == b"\r\n\r\n") {
        let mut buffer = [0; 4096];
        let count = peer.read(&mut buffer).unwrap();
        assert!(count > 0);
        received.extend_from_slice(&buffer[..count]);
    }
    peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
        .unwrap();
    drop(peer);
    let mut response = String::new();
    request.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    let config = plugness_ir::decision_configuration::Config::compile(
        &normalized.value,
        "worker",
        plugness_ir::tool_exposure::Session {
            role: plugness_ir::tool_exposure::Role::Main,
            task_bound: true,
        },
    )
    .unwrap();
    let manifest=plugness_core::manifest_document::Manifest::from_value(&json!({"formatVersion":1,"profile":{"host":"codex","manifest_version":"test","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read","WebFetch"],"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"},"WebFetch":{"kind":"web","effect":"read"}},"payload_fields":{},"controlled_options":[]})).unwrap();
    let session = plugness_core::decision_runtime::Session {
        domain: &f.domain,
        port: config.port(),
        fence: config.fence(),
        policy: config.policy(),
        delegation: config.delegation(),
        manifest: &manifest,
        roots: plugness_core::policy_path_context::Roots {
            project: &f.root,
            cwd: run.workcell(),
            workcell: run.workcell(),
            shared: None,
            own: None,
        },
        web: true,
        on_flag: config.on_flag(),
    };
    let controls = plugness_ir::live_control::Controls::default();
    let id = run.session.parse().unwrap();
    let context = plugness_core::decision_entry::Context {
        session_id: &id,
        blueprint_name: "worker",
        shields: &[],
        shield_flag: false,
        live: plugness_core::live_preparation::Context {
            catalog: config.catalog(),
            project: config.project(),
            blueprint: config.blueprint(),
            policies: config.policies(),
            start_controls: &controls,
        },
    };
    let event = plugness_core::decision_record::Context {
        domain: f.domain.clone(),
        session: run.session.clone(),
        task: Some("task-1".into()),
        attempt: Some(run.attempt.clone()),
        role: "main".into(),
        host: "codex".into(),
        phase: "pre_tool".into(),
        tool: "WebFetch".into(),
        tool_input: json!({"url":target}),
        snapshot_id: f.digest.clone(),
        extension_results: json!([]),
    };
    let call = plugness_core::decision_runtime::Call {
        context: &event,
        target: None,
        chain: &[],
        runtime: plugness_core::fence_host_inputs::Runtime {
            network: plugness_ir::tool_fence::Network::ProxyAllowed,
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        },
        extensions: &[],
        round: plugness_ir::decision::ExtensionRound::Final,
        clock: 1000,
    };
    let decide = |store: &mut Store| {
        let plugness_core::decision_entry::Recorded::Decision(
            plugness_core::decision_runtime::RecordedOutcome::Final(d),
        ) = plugness_core::decision_entry::record(
            store,
            &session,
            &context,
            &call,
            &[],
            plugness_core::trail_store::PayloadStorage::Full,
        )
        else {
            panic!("final decision required")
        };
        d.decision
    };
    assert_eq!(
        decide(&mut store).decision,
        plugness_ir::decision::Level::Allow
    );
    let identity = plugness_platform::process_identity::capture(pid)
        .unwrap()
        .unwrap();
    let killed = Instant::now();
    plugness_platform::process_identity::terminate(&identity, Duration::from_secs(2)).unwrap();
    while proxy.is_alive() {
        assert!(killed.elapsed() < Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(5));
    }
    let denied = decide(&mut store);
    assert_eq!(denied.decision, plugness_ir::decision::Level::Deny);
    assert_eq!(denied.reason, "egress_down");
    assert_eq!(denied.stages.last().unwrap()["stage"], 3);
    assert_eq!(proxy.address(), address);
    assert_eq!(proxy.process_id(), Some(pid));
    assert!(TcpStream::connect(address).is_err());
    assert!(upstream.accept().is_err());
    loop {
        let rows = store
            .query_trail(
                &f.domain,
                &plugness_core::trail_store::Query {
                    limit: 1000,
                    ..Default::default()
                },
            )
            .unwrap();
        if rows
            .records
            .iter()
            .any(|r| r["payload"]["type"] == "egress_down")
        {
            break;
        }
        assert!(killed.elapsed() < Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(5));
    }
    store.verify_trail(&f.domain, 10000, None).unwrap();
    let replay =
        plugness_core::trail_replay::run(&f.root, &mut store, &f.domain, &run.session).unwrap();
    assert_eq!(replay["completeness"], "full", "{replay}");
    assert_eq!(replay["replayed"], 2, "{replay}");
    assert_eq!(replay["mismatches"], json!([]), "{replay}");
    driver.stop().unwrap();
    let checks = super::fault_postconditions::assert_postconditions(
        &f.root,
        &mut store,
        &f.domain,
        &f.digest,
        &[],
        &[pid],
    );
    println!("VT-FLT-39 postconditions={checks}");
}
