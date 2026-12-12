#![cfg(feature = "test-fixtures")]
use plugness_core::{
    frontend_launch,
    frontend_lock::Lock,
    frontend_process::{Error, Limits, Process},
    frontend_wire::Response,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Root(PathBuf);
impl Root {
    fn new(mode: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "plugness-process-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("fake-mode.txt"), mode).unwrap();
        Self(root)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn spawn(root: &Root) -> Process {
    spawn_with_limits(
        root,
        Limits {
            compile: Duration::from_millis(100),
            light: Duration::from_secs(3),
            shutdown: Duration::from_millis(100),
            max_line: 4096,
            max_output: 4096,
        },
    )
}
fn spawn_with_limits(root: &Root, limits: Limits) -> Process {
    let executable = Path::new(env!("CARGO_BIN_EXE_plugness-test-frontend"));
    let hash = format!("{:x}", Sha256::digest(fs::read(executable).unwrap()));
    let platform = frontend_launch::platform().unwrap();
    let lock = Lock::parse(&serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":platform,"sha256":hash}]})).unwrap()).unwrap();
    Process::spawn(
        lock.entry("fake", "0.1.0", platform).unwrap(),
        executable,
        &root.0,
        limits,
    )
    .unwrap()
}
#[test]
fn compilation_and_direct_ir_share_ordered_inspection_without_acceptance() {
    use plugness_core::config_inspection::{Context, Frontend, Outcome};
    use plugness_ir::validation;
    let root = Root::new("ir");
    let executable = Path::new(env!("CARGO_BIN_EXE_plugness-test-frontend"));
    let hash = format!("{:x}", Sha256::digest(fs::read(executable).unwrap()));
    let platform = frontend_launch::platform().unwrap();
    let lock = Lock::parse(&serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":platform,"sha256":hash}]})).unwrap()).unwrap();
    let tools = std::collections::BTreeSet::new();
    let classes = plugness_ir::semantic::ToolClasses::default();
    let context = Context {
        host_tools: &tools,
        classes: &classes,
        extractors: None,
    };
    let compile = || {
        context
            .compile(
                Frontend {
                    entry: lock.entry("fake", "0.1.0", platform).unwrap(),
                    executable,
                    project_root: &root.0,
                    core_version: "0.1.0",
                    limits: Limits::default(),
                    max_source_bytes: 1024,
                },
                json!({"root":root.0}),
            )
            .unwrap()
    };
    let Outcome::Inspected { validation, .. } = compile() else {
        panic!("frontend should compile");
    };
    let validation::Outcome::Incomplete { normalized, .. } = *validation else {
        panic!("must remain incomplete");
    };
    let resources = normalized.value["resources"].clone();
    let mut direct = normalized.value;
    direct["frontend"]["name"] = json!("ir");
    let bytes = serde_json::to_vec(&direct).unwrap();
    let source = "direct.json".parse().unwrap();
    let Outcome::Inspected { validation, .. } = context.direct_ir(&bytes, &source).unwrap() else {
        panic!("direct path");
    };
    let validation::Outcome::Incomplete { normalized, .. } = *validation else {
        panic!("must remain incomplete");
    };
    assert_eq!(normalized.value["resources"], resources);
    assert_eq!(
        normalized.value["frontend"]["binarySha256"],
        format!("{:x}", Sha256::digest(&bytes))
    );
    fs::write(root.0.join("fake-mode.txt"), "bad-ir").unwrap();
    assert!(
        matches!(compile(),Outcome::FrontendRejected(result) if result.ir.is_none() && !result.schema_errors.is_empty())
    );
    for mode in ["stale-input", "missing-input"] {
        fs::write(root.0.join("fake-mode.txt"), mode).unwrap();
        let Outcome::SourceRejected { sources, .. } = compile() else {
            panic!("changed source must stop inspection");
        };
        assert_eq!(sources.changes.len(), 1);
        if mode == "stale-input" {
            assert!(sources.changes[0].hash_changed);
        } else {
            assert!(sources.changes[0].unobserved);
            assert_eq!(sources.failures.len(), 1);
        }
    }
    assert!(!root.0.join(".plugness").exists());
}

#[test]
fn optional_inspection_results_validate_through_real_process() {
    use plugness_core::frontend_inspect::Operation;
    let root = Root::new("inspect");
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    for (operation, params) in [
        (Operation::Schema, json!({})),
        (Operation::Explain, json!({"code":"PLG-3104"})),
        (Operation::PacksList, json!({})),
        (Operation::PacksShow, json!({"name":"starter"})),
        (Operation::Query, json!({"sparql":"ASK {}"})),
    ] {
        assert!(
            child
                .inspect_operation(operation, params)
                .unwrap()
                .is_object()
        );
    }
    child.shutdown().unwrap();
    fs::write(root.0.join("fake-mode.txt"), "inspect-bad").unwrap();
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    assert!(matches!(
        child.inspect_operation(Operation::Schema, json!({})),
        Err(Error::ResultProtocol(_))
    ));
    assert!(matches!(
        child.inspect_operation(Operation::Schema, json!({})),
        Err(Error::Closed)
    ));
}

#[test]
fn optional_file_results_are_gated_and_protocol_failures_close_session() {
    use plugness_core::frontend_files::Operation;
    let root = Root::new("files");
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    for operation in [
        Operation::Init,
        Operation::Format,
        Operation::Migrate,
        Operation::PackEject,
        Operation::Export,
    ] {
        let result = child.file_operation(operation, json!({})).unwrap();
        assert_eq!(result.files[0].path.as_str(), "config.yaml");
    }
    child.shutdown().unwrap();
    assert!(!root.0.join("config.yaml").exists());
    fs::write(root.0.join("fake-mode.txt"), "files-bad").unwrap();
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    assert!(matches!(
        child.file_operation(Operation::Init, json!({})),
        Err(Error::ResultProtocol(_))
    ));
    assert!(matches!(
        child.file_operation(Operation::Init, json!({})),
        Err(Error::Closed)
    ));
    fs::write(root.0.join("fake-mode.txt"), "ir").unwrap();
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    assert!(matches!(
        child.file_operation(Operation::Init, json!({})),
        Err(Error::Session(_))
    ));
    // Local capability rejection does not poison an otherwise healthy session.
    assert!(child.detect(json!({})).unwrap().is_some());
    child.shutdown().unwrap();
}

#[test]
fn disk_lock_and_inventory_preserve_search_order_and_hash_gate() {
    use plugness_core::frontend_discovery;
    let root = Root::new("ir");
    let first = root.0.join("first");
    let second = root.0.join("second");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    let executable = Path::new(env!("CARGO_BIN_EXE_plugness-test-frontend"));
    let hash = format!("{:x}", Sha256::digest(fs::read(executable).unwrap()));
    let platform = frontend_launch::platform().unwrap();
    let filename = if cfg!(windows) {
        "plugness-frontend-fake.exe"
    } else {
        "plugness-frontend-fake"
    };
    fs::copy(executable, second.join(filename)).unwrap();
    let lock_path = root.0.join("frontends.lock");
    fs::write(
        &lock_path,
        serde_json::to_vec(&json!({"formatVersion":1,"frontends":[
            {"name":"fake","version":"0.1.0","platform":platform,"sha256":hash},
            {"name":"absent","version":"0.1.0","platform":platform,"sha256":hash}
        ]}))
        .unwrap(),
    )
    .unwrap();
    let lock = Lock::load(&lock_path).unwrap();
    let path = std::env::join_paths([second.clone(), first.clone()]).unwrap();
    let dirs = plugness_core::frontend_paths::directories(
        &root.0,
        std::slice::from_ref(&first),
        Some(&path),
    )
    .unwrap();
    assert_eq!(dirs, [first.clone(), second.clone()]);
    let inventory = frontend_discovery::installed(&lock, platform, &dirs).unwrap();
    assert_eq!(inventory.len(), 1);
    assert_eq!(inventory[0].executable, second.join(filename));
    assert!(
        frontend_discovery::detect(&inventory, None, &root.0, "0.1.0", Limits::default()).is_ok()
    );
    {
        use plugness_core::{
            config_inspection::{Context, Outcome},
            config_load::{self, Request, Source},
        };
        let tools = std::collections::BTreeSet::new();
        let classes = plugness_ir::semantic::ToolClasses::default();
        let context = Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        };
        let loaded = config_load::inspect(
            &context,
            Request {
                project_root: &root.0,
                source: Source::Frontend {
                    explicit: None,
                    lock_path: &lock_path,
                    search_directories: &dirs,
                    reproduce: true,
                },
                core_version: "0.1.0",
                compile_options: json!({}),
                limits: Limits::default(),
                max_source_bytes: 1024,
            },
        )
        .unwrap();
        assert_eq!(loaded.selected.unwrap().name, "fake");
        assert_eq!(loaded.reproduction.unwrap().resources_hash.len(), 64);
        let Outcome::Inspected { validation, .. } = loaded.outcome else {
            panic!("pipeline inspection expected");
        };
        let plugness_ir::validation::Outcome::Incomplete { normalized, .. } = *validation else {
            panic!("partial result expected");
        };
        let mut direct = normalized.value;
        direct["frontend"]["name"] = json!("ir");
        fs::write(
            root.0.join("direct.json"),
            serde_json::to_vec(&direct).unwrap(),
        )
        .unwrap();
        let source = "direct.json".parse().unwrap();
        let loaded = config_load::inspect(
            &context,
            Request {
                project_root: &root.0,
                source: Source::DirectIr(&source),
                core_version: "unused-invalid-core-version",
                compile_options: json!({}),
                limits: Limits::default(),
                max_source_bytes: 1024,
            },
        )
        .unwrap();
        assert!(loaded.selected.is_none());
        assert!(
            matches!(loaded.outcome,Outcome::Inspected { validation,.. } if matches!(*validation,plugness_ir::validation::Outcome::Incomplete { .. }))
        );
        assert!(matches!(
            config_load::inspect(
                &context,
                Request {
                    project_root: &root.0,
                    source: Source::Frontend {
                        explicit: Some("ir"),
                        lock_path: &lock_path,
                        search_directories: &dirs,
                        reproduce: false,
                    },
                    core_version: "0.1.0",
                    compile_options: json!({}),
                    limits: Limits::default(),
                    max_source_bytes: 1024
                }
            ),
            Err(config_load::Error::Input(_))
        ));
    }
    // A shadowing binary cannot cause fallback to a later matching hash.
    fs::write(first.join(filename), b"not the locked frontend").unwrap();
    let inventory = frontend_discovery::installed(&lock, platform, &dirs).unwrap();
    assert_eq!(inventory[0].executable, first.join(filename));
    assert!(matches!(
        inventory[0].entry.verify(&inventory[0].executable),
        Err(plugness_core::frontend_lock::Error::HashMismatch { .. })
    ));
    assert!(frontend_discovery::installed(&lock, platform, &[PathBuf::from("relative")]).is_err());
    assert!(frontend_discovery::installed(&lock, "unsupported", &dirs).is_err());
    fs::write(
        &lock_path,
        br#"{"formatVersion":1,"formatVersion":1,"frontends":[]}"#,
    )
    .unwrap();
    assert!(Lock::load(&lock_path).is_err());
    fs::File::create(&lock_path)
        .unwrap()
        .set_len(plugness_ir::document::MAX_IR_BYTES as u64 + 1)
        .unwrap();
    assert!(matches!(
        Lock::load(&lock_path),
        Err(plugness_core::frontend_lock::Error::Invalid(
            "lock exceeds byte limit"
        ))
    ));
    fs::remove_file(&lock_path).unwrap();
    assert!(matches!(
        Lock::load(&lock_path),
        Err(plugness_core::frontend_lock::Error::Io(_))
    ));
    assert!(Lock::load(&root.0).is_err());
}

#[test]
fn discovery_probes_locked_children_and_respects_explicit_selection() {
    use plugness_core::frontend_discovery::{self, Installed, Selection};
    let executable = Path::new(env!("CARGO_BIN_EXE_plugness-test-frontend"));
    let hash = format!("{:x}", Sha256::digest(fs::read(executable).unwrap()));
    let platform = frontend_launch::platform().unwrap();
    let lock = Lock::parse(
        &serde_json::to_vec(&json!({"formatVersion":1,"frontends":[
            {"name":"fake","version":"0.1.0","platform":platform,"sha256":hash},
            {"name":"other","version":"0.1.0","platform":platform,"sha256":hash}
        ]}))
        .unwrap(),
    )
    .unwrap();
    let root = Root::new("ir");
    let installed = [
        Installed {
            entry: lock.entry("fake", "0.1.0", platform).unwrap(),
            executable: executable.into(),
        },
        Installed {
            entry: lock.entry("other", "0.1.0", platform).unwrap(),
            executable: root.0.join("missing-executable"),
        },
    ];
    for (inventory, explicit) in [(&installed[..1], None), (&installed[..], Some("fake"))] {
        let selected =
            frontend_discovery::detect(inventory, explicit, &root.0, "0.1.0", Limits::default())
                .unwrap();
        assert!(matches!(selected, Selection::Frontend(found)
            if found.name == "fake" && found.entry.as_ref().unwrap().as_str() == "config.json"));
    }
    // Automatic discovery must surface failure of an installed candidate,
    // rather than silently selecting the first successful one.
    assert!(
        matches!(frontend_discovery::detect(&installed, None, &root.0, "0.1.0", Limits::default()),
        Err(frontend_discovery::Error::Process { name, .. }) if name == "other")
    );
    fs::write(root.0.join("fake-mode.txt"), "no-entry").unwrap();
    assert!(
        matches!(frontend_discovery::detect(&installed[..1], None, &root.0, "0.1.0", Limits::default()),
        Err(frontend_discovery::Error::None(found)) if found.len() == 1 && found[0].name == "fake" && found[0].entry.is_none())
    );
}

#[test]
fn reproduction_uses_independent_processes_and_rejects_changed_resources() {
    use plugness_core::frontend_reproduce;
    let executable = Path::new(env!("CARGO_BIN_EXE_plugness-test-frontend"));
    let hash = format!("{:x}", Sha256::digest(fs::read(executable).unwrap()));
    let platform = frontend_launch::platform().unwrap();
    let lock = Lock::parse(&serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":platform,"sha256":hash}]})).unwrap()).unwrap();
    for mode in ["ir", "nondeterministic", "bad-ir"] {
        let root = Root::new(mode);
        let result = frontend_reproduce::check(
            lock.entry("fake", "0.1.0", platform).unwrap(),
            executable,
            &root.0,
            "0.1.0",
            json!({"root":root.0}),
            Limits::default(),
        );
        match mode {
            "ir" => {
                let output = result.unwrap();
                assert_eq!(output.runs.len(), 2);
                assert_eq!(output.resources_hash.len(), 64);
            }
            "nondeterministic" => assert!(matches!(
                result,
                Err(frontend_reproduce::Error::Mismatch {
                    code: "PLG-8101",
                    ..
                })
            )),
            _ => assert!(matches!(
                result,
                Err(frontend_reproduce::Error::Configuration(_))
            )),
        }
    }
}

#[test]
fn real_child_handshake_environment_stderr_and_clean_eof() {
    let root = Root::new("logs");
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    let Response::Result(result) = child.call("compile", json!({})).unwrap() else {
        panic!("result")
    };
    assert_eq!(
        fs::canonicalize(Path::new(result["cwd"].as_str().unwrap())).unwrap(),
        fs::canonicalize(&root.0).unwrap()
    );
    for name in result["environment"].as_object().unwrap().keys() {
        assert!(
            [
                "PATH",
                "SystemRoot",
                "TMPDIR",
                "TEMP",
                "TMP",
                "LANG",
                "LC_ALL",
                "PLUGNESS_ROOT"
            ]
            .iter()
            .any(|allowed| name.eq_ignore_ascii_case(allowed)),
            "unexpected environment {name}"
        );
    }
    child.shutdown().unwrap();
    assert_eq!(child.stderr_bytes(), vec![b'x'; 4096]);
}
#[test]
fn typed_results_revalidate_ir_and_replace_frontend_hash() {
    for mode in ["ir", "bad-ir"] {
        let root = Root::new(mode);
        let mut child = spawn(&root);
        child.handshake("0.1.0").unwrap();
        assert_eq!(
            child.detect(json!({})).unwrap().unwrap().as_str(),
            "config.json"
        );
        let result = child.compile(json!({})).unwrap();
        if mode == "ir" {
            assert!(
                result.schema_errors.is_empty(),
                "{:?}",
                result.schema_errors
            );
            let hash = format!(
                "{:x}",
                Sha256::digest(fs::read(env!("CARGO_BIN_EXE_plugness-test-frontend")).unwrap())
            );
            assert_eq!(result.ir.unwrap()["frontend"]["binarySha256"], hash);
        } else {
            assert!(result.ir.is_none());
            assert!(
                result
                    .schema_errors
                    .iter()
                    .any(|error| error.code == "PLG-3104")
            );
            assert_eq!(result.frontend, "fake");
        }
        child.shutdown().unwrap();
    }
}

#[test]
fn call_timeout_output_limit_and_shutdown_timeout_close_process() {
    for mode in ["slow", "oversize", "hang-exit"] {
        let root = Root::new(mode);
        let mut child = spawn(&root);
        child.handshake("0.1.0").unwrap();
        let start = Instant::now();
        match mode {
            "slow" => assert!(matches!(
                child.call("compile", json!({})),
                Err(Error::Timeout)
            )),
            "oversize" => assert!(matches!(
                child.call("compile", json!({})),
                Err(Error::Session(_))
            )),
            _ => assert!(matches!(child.shutdown(), Err(Error::ShutdownTimeout))),
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(matches!(
            child.call("compile", json!({})),
            Err(Error::Closed)
        ));
    }
}

#[test]
fn malformed_real_responses_close_without_reuse() {
    for mode in [
        "wire-banner",
        "wire-id",
        "wire-duplicate",
        "wire-batch",
        "wire-header",
        "wire-notification",
        "wire-utf8",
        "wire-partial",
        "wire-eof",
    ] {
        let root = Root::new(mode);
        let mut child = spawn(&root);
        child.handshake("0.1.0").unwrap();
        assert!(
            matches!(child.call("compile", json!({})), Err(Error::Session(_))),
            "{mode}"
        );
        assert!(
            matches!(child.call("detect", json!({})), Err(Error::Closed)),
            "{mode}"
        );
    }
}
#[test]
fn handshake_identity_versions_and_capabilities_are_bound_to_lock() {
    for mode in [
        "handshake-name",
        "handshake-version",
        "handshake-protocol",
        "handshake-ir",
        "handshake-capability",
    ] {
        let root = Root::new(mode);
        let mut child = spawn(&root);
        assert!(
            matches!(child.handshake("0.1.0"), Err(Error::Session(_))),
            "{mode}"
        );
        assert!(
            matches!(child.call("compile", json!({})), Err(Error::Closed)),
            "{mode}"
        );
    }
}
#[test]
fn local_request_gates_do_not_send_or_poison_a_healthy_child() {
    let root = Root::new("ir");
    fs::write(root.0.join("fake-log-methods.txt"), "").unwrap();
    let mut child = spawn(&root);
    assert!(matches!(
        child.call("compile", json!({})),
        Err(Error::Session(
            plugness_core::frontend_session::Error::NotInitialized
        ))
    ));
    child.handshake("0.1.0").unwrap();
    assert!(matches!(
        child.handshake("0.1.0"),
        Err(Error::Session(
            plugness_core::frontend_session::Error::AlreadyInitialized
        ))
    ));
    assert!(matches!(
        child.call("unknown", json!({})),
        Err(Error::Session(_))
    ));
    assert!(child.detect(json!({})).unwrap().is_some());
    child.shutdown().unwrap();
    assert_eq!(
        fs::read_to_string(root.0.join("fake-methods.log")).unwrap(),
        "handshake\ndetect\n"
    );
}
#[test]
fn remote_errors_and_compile_diagnostics_never_become_ir() {
    let root = Root::new("remote-error");
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    assert!(matches!(
        child.compile(json!({})),
        Err(Error::Remote(Response::Error { .. }))
    ));
    assert!(child.detect(json!({})).unwrap().is_some());
    child.shutdown().unwrap();
    for mode in ["diagnostic-valid", "diagnostic-forbidden"] {
        let root = Root::new(mode);
        let mut child = spawn(&root);
        child.handshake("0.1.0").unwrap();
        if mode == "diagnostic-valid" {
            let result = child.compile(json!({})).unwrap();
            assert!(result.ir.is_none());
            assert_eq!(result.diagnostics[0]["frontend"], "fake");
            child.shutdown().unwrap();
        } else {
            assert!(matches!(
                child.compile(json!({})),
                Err(Error::ResultProtocol(_))
            ));
            assert!(matches!(child.detect(json!({})), Err(Error::Closed)));
        }
    }
}
#[test]
fn nonzero_exit_is_not_clean_shutdown() {
    let root = Root::new("exit-failure");
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    assert!(matches!(child.shutdown(), Err(Error::UnsuccessfulExit)));
    assert!(matches!(child.detect(json!({})), Err(Error::Closed)));
}
#[test]
fn wrong_locked_hash_prevents_any_child_request() {
    let root = Root::new("ir");
    fs::write(root.0.join("fake-log-methods.txt"), "").unwrap();
    let platform = frontend_launch::platform().unwrap();
    let lock=Lock::parse(&serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":platform,"sha256":"0".repeat(64)}]})).unwrap()).unwrap();
    let result = Process::spawn(
        lock.entry("fake", "0.1.0", platform).unwrap(),
        Path::new(env!("CARGO_BIN_EXE_plugness-test-frontend")),
        &root.0,
        Limits::default(),
    );
    assert!(matches!(result, Err(Error::Launch(_))));
    assert!(!root.0.join("fake-methods.log").exists());
}

#[test]
fn light_deadline_and_independent_response_limit_close_child() {
    let root = Root::new("slow-detect");
    let mut child = spawn_with_limits(
        &root,
        Limits {
            light: Duration::from_millis(250),
            shutdown: Duration::from_millis(100),
            ..Limits::default()
        },
    );
    child.handshake("0.1.0").unwrap();
    let started = Instant::now();
    assert!(matches!(child.detect(json!({})), Err(Error::Timeout)));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(matches!(child.detect(json!({})), Err(Error::Closed)));
    let root = Root::new("oversize");
    let mut child = spawn_with_limits(
        &root,
        Limits {
            max_line: 16384,
            max_output: 4096,
            shutdown: Duration::from_millis(100),
            ..Limits::default()
        },
    );
    child.handshake("0.1.0").unwrap();
    assert!(matches!(
        child.call("compile", json!({})),
        Err(Error::Session(_))
    ));
    assert!(matches!(child.detect(json!({})), Err(Error::Closed)));
}

#[test]
fn every_optional_method_refuses_unadvertised_and_malformed_results() {
    use plugness_core::{
        frontend_files::Operation as File, frontend_inspect::Operation as Inspect,
    };
    let methods = [
        "schema",
        "explain",
        "packs.list",
        "packs.show",
        "query",
        "init",
        "fmt",
        "migrate",
        "packs.eject",
        "export",
    ];
    let root = Root::new("ir");
    fs::write(root.0.join("fake-log-methods.txt"), "").unwrap();
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    for method in methods {
        assert!(
            matches!(
                child.call(method, json!({})),
                Err(Error::Session(
                    plugness_core::frontend_session::Error::Negotiation(
                        plugness_core::frontend_handshake::Error::UnsupportedMethod
                    )
                ))
            ),
            "{method}"
        );
    }
    child.shutdown().unwrap();
    assert_eq!(
        fs::read_to_string(root.0.join("fake-methods.log")).unwrap(),
        "handshake\n"
    );
    for operation in [
        File::Init,
        File::Format,
        File::Migrate,
        File::PackEject,
        File::Export,
    ] {
        let root = Root::new("files-bad");
        let mut child = spawn(&root);
        child.handshake("0.1.0").unwrap();
        assert!(matches!(
            child.file_operation(operation, json!({})),
            Err(Error::ResultProtocol(_))
        ));
        assert!(matches!(child.detect(json!({})), Err(Error::Closed)));
    }
    for (operation, params) in [
        (Inspect::Schema, json!({})),
        (Inspect::Explain, json!({"code":"PLG-3104"})),
        (Inspect::PacksList, json!({})),
        (Inspect::PacksShow, json!({"name":"starter"})),
        (Inspect::Query, json!({"sparql":"ASK {}"})),
    ] {
        let root = Root::new("inspect-bad");
        let mut child = spawn(&root);
        child.handshake("0.1.0").unwrap();
        assert!(matches!(
            child.inspect_operation(operation, params),
            Err(Error::ResultProtocol(_))
        ));
        assert!(matches!(child.detect(json!({})), Err(Error::Closed)));
    }
}

#[test]
fn inherited_descendant_pipes_do_not_extend_caller_or_drop_deadline() {
    let root = Root::new("inherited-pipes");
    let mut child = spawn_with_limits(
        &root,
        Limits {
            compile: Duration::from_millis(500),
            shutdown: Duration::from_millis(200),
            ..Limits::default()
        },
    );
    child.handshake("0.1.0").unwrap();
    let start = Instant::now();
    assert!(matches!(
        child.call("compile", json!({})),
        Err(Error::Timeout)
    ));
    drop(child);
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(root.0.join("fake-descendant-started").exists());
    let pid: u32 = fs::read_to_string(root.0.join("fake-descendant-started"))
        .unwrap()
        .parse()
        .unwrap();
    // A live descendant would write this after 1200ms. The containing job/group
    // is terminated, so it must not survive its parent's failed call.
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!root.0.join("fake-descendant-finished").exists());
    #[cfg(windows)]
    {
        assert!(
            !plugness_platform::ContainedChild::observe_pid_running(pid).unwrap(),
            "descendant process still alive"
        );
    }
    #[cfg(target_os = "linux")]
    {
        match fs::read_to_string(format!("/proc/{pid}/stat")) {
            // An adopted zombie cannot execute; init reaping is external.
            Ok(stat) => assert!(
                stat.rsplit_once(')')
                    .unwrap()
                    .1
                    .trim_start()
                    .starts_with('Z'),
                "descendant process still alive"
            ),
            Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::NotFound),
        }
    }
}
#[test]
fn advertised_missing_method_closes_and_export_uses_compile_deadline() {
    let root = Root::new("files-method-missing");
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    assert!(matches!(
        child.file_operation(plugness_core::frontend_files::Operation::Format, json!({})),
        Err(Error::Session(_))
    ));
    assert!(matches!(child.detect(json!({})), Err(Error::Closed)));
    let root = Root::new("files-slow-export");
    let mut child = spawn(&root);
    child.handshake("0.1.0").unwrap();
    let start = Instant::now();
    assert!(matches!(
        child.file_operation(plugness_core::frontend_files::Operation::Export, json!({})),
        Err(Error::Timeout)
    ));
    assert!(start.elapsed() < Duration::from_secs(1));
}
#[test]
fn zero_resource_limits_refuse_before_spawn() {
    let root = Root::new("ir");
    fs::write(root.0.join("fake-log-methods.txt"), "").unwrap();
    let executable = Path::new(env!("CARGO_BIN_EXE_plugness-test-frontend"));
    let platform = frontend_launch::platform().unwrap();
    let hash = format!("{:x}", Sha256::digest(fs::read(executable).unwrap()));
    let lock=Lock::parse(&serde_json::to_vec(&json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":platform,"sha256":hash}]})).unwrap()).unwrap();
    for limit in [
        Limits {
            compile: Duration::ZERO,
            ..Limits::default()
        },
        Limits {
            light: Duration::ZERO,
            ..Limits::default()
        },
        Limits {
            shutdown: Duration::ZERO,
            ..Limits::default()
        },
        Limits {
            max_line: 0,
            ..Limits::default()
        },
        Limits {
            max_output: 0,
            ..Limits::default()
        },
    ] {
        assert!(
            matches!(Process::spawn(lock.entry("fake","0.1.0",platform).unwrap(),executable,&root.0,limit),Err(Error::Io(e)) if e.kind()==std::io::ErrorKind::InvalidInput)
        );
    }
    assert!(!root.0.join("fake-methods.log").exists());
}
#[test]
fn doctor_reports_locked_frontend_compatibility_without_compiling() {
    for (mode, expected) in [
        ("normal", true),
        ("handshake-version", false),
        ("handshake-protocol", false),
    ] {
        let root = Root::new(mode);
        let missing = plugness_core::frontend_doctor::inspect(
            &root.0,
            &root.0,
            std::slice::from_ref(&root.0),
        );
        assert_eq!(missing["compatible"], false);
        assert_eq!(missing["reason"], "frontend_lock_unavailable_or_invalid");
        let exe = Path::new(env!("CARGO_BIN_EXE_plugness-test-frontend"));
        let name = if cfg!(windows) {
            "plugness-frontend-fake.exe"
        } else {
            "plugness-frontend-fake"
        };
        fs::copy(exe, root.0.join(name)).unwrap();
        let hash = format!("{:x}", Sha256::digest(fs::read(exe).unwrap()));
        let lock = json!({"formatVersion":1,"frontends":[{"name":"fake","version":"0.1.0","platform":frontend_launch::platform().unwrap(),"sha256":hash}]});
        fs::write(
            root.0.join("frontends.lock"),
            serde_json::to_vec(&lock).unwrap(),
        )
        .unwrap();
        let report = plugness_core::frontend_doctor::inspect(
            &root.0,
            &root.0,
            std::slice::from_ref(&root.0),
        );
        assert_eq!(report["compatible"], expected, "{mode}: {report}");
        assert!(!root.0.join(".plugness").exists());
        fs::write(root.0.join(name), b"tampered").unwrap();
        let report = plugness_core::frontend_doctor::inspect(
            &root.0,
            &root.0,
            std::slice::from_ref(&root.0),
        );
        assert_eq!(report["compatible"], false);
        assert_eq!(
            report["entries"][0]["reason"],
            "executable_unverified_or_unavailable"
        );
    }
}

#[path="support/parity_frontend_faults.rs"]
mod parity_frontend_faults;
