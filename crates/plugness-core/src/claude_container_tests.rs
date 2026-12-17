use super::*;

fn profile(tools: &[&str], web: bool) -> Profile {
    Profile {
        tools: tools.iter().map(|t| t.to_string()).collect(),
        source: Value::Null,
        secrets: vec![],
        served: Default::default(),
        model: "opus".into(),
        exact: "opus".into(),
        effort: Some("low".into()),
        effort_unsupported: false,
        instructions: "x".into(),
        web,
        writable: vec![".".into()],
    }
}
#[test]
fn only_isolation_and_web_need_the_container() {
    let level = |c: &str, l| BTreeMap::from([(c.to_string(), l)]);
    let plain = profile(&["Read", "Bash"], false);
    assert!(!required(&plain, &level("EGR", Level::L1)));
    assert!(required(&plain, &level("EGR", Level::L2)));
    assert!(required(&plain, &level("FNC", Level::L3)));
    assert!(required(&profile(&["WebFetch"], true), &BTreeMap::new()));
}
#[test]
fn an_image_is_named_by_its_content_only() {
    let digest = format!("sha256:{}", "a".repeat(64));
    for image in [digest.clone(), format!("registry.example:5000/team/claude@{digest}")] {
        assert!(exact(&image), "{image}");
    }
    for image in [
        "claude".to_owned(),
        "claude:latest".into(),
        format!("claude:latest {digest}"),
        format!("@{digest}"),
        format!("--privileged@{digest}"),
        format!("sha256:{}", "A".repeat(64)),
        "sha256:abc".into(),
    ] {
        assert!(!exact(&image), "{image}");
    }
}
fn mounts() -> Vec<Mount> {
    [("C:\\w", WORK, false), ("C:\\w\\src", "/work/a b", true), ("C:\\s", STATE, true)]
        .into_iter()
        .map(|(source, target, writable)| Mount {
            source: source.into(),
            target: target.into(),
            writable,
        })
        .collect()
}
fn report() -> Value {
    json!({
        "readable":true,
        "status":"Name:\tnode\nUid:\t1000\t1000\t1000\t1000\nCapInh:\t0\nCapPrm:\t0000000000000000\nCapEff:\t0000000000000000\nCapBnd:\t0000000000000000\nCapAmb:\t0000000000000000\nNoNewPrivs:\t1\nSeccomp:\t2\nSeccomp_filters:\t1\n",
        "interfaces":"Inter-| Receive\n face |bytes\n    lo: 0 0\n tunl0: 0 0\n",
        "mounts":"1 0 0:1 / / ro,relatime - overlay overlay rw\n2 1 0:2 / /proc rw,nosuid - proc proc rw\n3 1 0:3 / /work ro,noatime - 9p C:\\134 rw\n4 3 0:3 / /work/a\\040b rw,noatime - 9p C:\\134 rw\n5 1 0:3 / /state rw,noatime - 9p C:\\134 rw\n6 1 0:4 / /etc/hosts ro,relatime - ext4 /dev/sdd rw\n"
    })
}
#[test]
fn the_kernel_view_must_match_the_fence() {
    assert_eq!(inside(&report(), &mounts()), Ok(()));
    let mut unreadable = report();
    unreadable["readable"] = json!(false);
    assert_eq!(inside(&unreadable, &mounts()), Err(UNREADABLE));
    for (key, from, to) in [
        ("status", "CapEff:\t0000000000000000", "CapEff:\t0000000000000400"),
        ("status", "NoNewPrivs:\t1", "NoNewPrivs:\t0"),
        ("status", "Seccomp:\t2", "Seccomp:\t0"),
        ("status", "Uid:\t1000\t1000", "Uid:\t1000\t0"),
        ("interfaces", "tunl0", "eth0"),
        ("mounts", "/ / ro", "/ / rw"),
        ("mounts", "/work ro", "/work rw"),
        ("mounts", "/work/a\\040b rw", "/work/a\\040b ro"),
        ("mounts", "/state rw", "/other rw"),
        ("mounts", "/etc/hosts ro", "/etc/hosts rw"),
    ] {
        let mut changed = report();
        let text = changed[key].as_str().unwrap();
        assert!(text.contains(from), "{from}");
        changed[key] = json!(text.replace(from, to));
        assert_eq!(inside(&changed, &mounts()), Err(OPENED), "{to}");
    }
}
#[test]
fn the_engine_must_confirm_every_restriction() {
    let state = json!({"Image":"i","Mounts":[
            {"Type":"bind","Destination":WORK,"RW":false},
            {"Type":"bind","Destination":"/work/a b","RW":true},
            {"Type":"bind","Destination":STATE,"RW":true}],
        "HostConfig":{"NetworkMode":"none","ReadonlyRootfs":true,"Privileged":false,"CapDrop":["ALL"],
            "CapAdd":null,"Devices":[],"DeviceRequests":null,"PidMode":"","IpcMode":"private","UsernsMode":""}});
    assert_eq!(outside(&state, "i", &mounts()), Ok(()));
    assert!(outside(&state, "other", &mounts()).is_err());
    for (key, value) in [
        ("NetworkMode", json!("bridge")),
        ("ReadonlyRootfs", json!(false)),
        ("Privileged", json!(true)),
        ("CapDrop", json!(null)),
        ("CapAdd", json!(["NET_ADMIN"])),
        ("PidMode", json!("host")),
        ("Devices", json!([{"PathOnHost":"/dev/kvm"}])),
    ] {
        let mut changed = state.clone();
        changed["HostConfig"][key] = value;
        assert!(outside(&changed, "i", &mounts()).is_err(), "{key}");
    }
    let mut changed = state.clone();
    changed["Mounts"].as_array_mut().unwrap().push(json!({"Type":"volume","Destination":"/v","RW":true}));
    assert!(outside(&changed, "i", &mounts()).is_err());
}
#[test]
fn a_probe_counts_only_with_its_controls_and_exact_refusals() {
    let (allowed, denied) = (vec!["/work/p".to_owned()], vec!["/etc/p".to_owned()]);
    let result = json!({"loopback":"CONNECTED","name":"EAI_AGAIN","present":[],
        "connect":{"a":"ENETUNREACH","b":"ENETUNREACH","c":"EADDRNOTAVAIL"},
        "write":{"/work/p":"WRITTEN","/etc/p":"EROFS"}});
    assert_eq!(judge(&result, &allowed, &denied), Ok(()));
    for (pointer, value, reason) in [
        ("/loopback", json!("ENETUNREACH"), "container_probe_control"),
        ("/write/~1work~1p", json!("EROFS"), "container_probe_control"),
        ("/connect/a", json!("CONNECTED"), "container_network_open"),
        ("/connect/a", json!("TIMEOUT"), "container_network_open"),
        ("/name", json!("RESOLVED"), "container_network_open"),
        ("/present", json!(["/mnt/host"]), "container_host_exposed"),
        ("/write/~1etc~1p", json!("WRITTEN"), "container_filesystem_open"),
    ] {
        let mut changed = result.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        assert_eq!(judge(&changed, &allowed, &denied), Err(reason), "{pointer}");
    }
}
#[test]
fn mount_values_cannot_add_options() {
    let mount = |source: &str| Mount {
        source: source.into(),
        target: WORK.into(),
        writable: false,
    };
    assert_eq!(
        mount("/a,readonly=false").argument().unwrap(),
        "type=bind,\"source=/a,readonly=false\",target=/work,readonly"
    );
    assert!(mount("/a\",b").argument().is_err());
}
#[cfg(windows)]
#[test]
fn file_names_are_translated_or_refused() {
    let view = View::new(Path::new(r"\\?\C:\p\cell"));
    let host = |path: &str| view.outside("Write", &json!({"file_path":path,"content":"/work/a"}));
    for (path, expected) in [
        ("/work/src/a.py", r"C:\p\cell\src\a.py"),
        ("/work", r"C:\p\cell"),
        ("/work/../etc/passwd", r"C:\p\cell\..\etc\passwd"),
        ("/workshop/a", "/workshop/a"),
        ("/etc/passwd", "/etc/passwd"),
        ("src/a.py", "src/a.py"),
    ] {
        let input = host(path).unwrap();
        assert_eq!(input["file_path"], expected);
        assert_eq!(input["content"], "/work/a");
    }
    for path in [r"/work/a\..\..\b", "/work/a:b", "/work/.env.", "/work/a /b", "/work/a\u{1}"] {
        assert!(host(path).is_err(), "{path}");
    }
    let input = json!({"file_path":r"C:\p\cell\src\a.py"});
    assert_eq!(view.inside("Read", &input).unwrap()["file_path"], "/work/src/a.py");
    let glob = view.outside("Glob", &json!({"pattern":"/work/**/*.py"})).unwrap();
    assert_eq!(glob["pattern"], r"C:\p\cell\**\*.py");
    let bash = json!({"command":"cat /work/a"});
    assert_eq!(view.outside("Bash", &bash).unwrap(), bash);
}
#[test]
fn the_proxy_keeps_its_login_and_changes_its_address() {
    let (address, inside) = proxy("http://plugness:abc@127.0.0.1:5123").unwrap();
    assert_eq!(address.port(), 5123);
    assert_eq!(inside, "http://plugness:abc@127.0.0.1:41001");
    assert!(proxy("http://plugness:abc@10.0.0.1:5123").is_err());
    assert!(proxy("http://127.0.0.1:5123").is_err());
}
/// Run with PLUGNESS_CLAUDE_IMAGE=<image ID>. No model and no account is used.
#[test]
#[ignore = "needs a running Docker engine and an image with Claude Code"]
fn installed_container_is_measured_and_removed() {
    let engine = Engine::open(&std::env::var("PLUGNESS_CLAUDE_IMAGE").unwrap()).unwrap();
    for writable in [vec![], vec![".".to_owned()], vec!["src".to_owned(), "docs/a".to_owned()]] {
        let begin = Instant::now();
        measure(&engine, &writable).unwrap();
        eprintln!("{writable:?} in {:?}", begin.elapsed());
    }
    let scratch = Scratch::create(&claude_launch::nonce().unwrap()).unwrap();
    let (work, state) = (scratch.path().join("work"), scratch.path().join("state"));
    for path in [&work, &state] {
        std::fs::create_dir(path).unwrap();
    }
    let mounts = Mounts {
        work: &work,
        writable: &[".".into()],
        state: &state,
        shared: None,
    };
    let session = Session::start(&engine, &mounts, Routes::default(), None).unwrap();
    let name = session.name.clone();
    assert!(session.running());
    // The owner is killed: the container must end without any help.
    session.bridge.lock().unwrap().kill().unwrap();
    let begin = Instant::now();
    let filter = format!("name={name}");
    while !engine.run(&["ps", "--all", "--quiet", "--filter", &filter]).unwrap().trim().is_empty() {
        assert!(begin.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
    eprintln!("ended by itself in {:?}", begin.elapsed());
}
/// Run with PLUGNESS_CLAUDE_IMAGE and PLUGNESS_REAL_CLAUDE of the same version.
#[test]
#[ignore = "needs a running Docker engine and an image with Claude Code"]
fn installed_container_qualifies_every_supported_tool() {
    let engine = Engine::open(&std::env::var("PLUGNESS_CLAUDE_IMAGE").unwrap()).unwrap();
    let executable = PathBuf::from(std::env::var_os("PLUGNESS_REAL_CLAUDE").unwrap());
    let host = crate::host_launcher::Prepared {
        executable_sha256: crate::host_launcher::executable_digest(&executable).unwrap(),
        version: crate::host_launcher::observe_version(&executable, &std::env::temp_dir()).unwrap(),
        executable,
        arguments: vec![],
    };
    for tools in [
        vec!["Bash", "Edit", "Glob", "Grep", "NotebookEdit", "Read", "WebFetch", "Write"],
        vec![],
    ] {
        let begin = Instant::now();
        let profile = profile(&tools, false);
        let outcome =
            crate::claude_inventory::run(&host, &profile, Some(&engine), Duration::from_secs(60));
        eprintln!("{tools:?}: {outcome:?} in {:?}", begin.elapsed());
        assert!(outcome.unwrap().0.contains("opus"));
    }
}
