use plugness_core::{
    fence_host_inputs::{self, Runtime},
    manifest_document::Manifest,
    policy_path_context::Roots,
};
use plugness_ir::{
    tool_exposure::{Role, Session},
    tool_fence::{Assessment, Fence, Network},
    tool_port::Port,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "plugness-fence-inputs-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(path.join("workcell/src")).unwrap();
        fs::create_dir_all(path.join("workcell/tests")).unwrap();
        Self(path)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn manifest(metadata: Value) -> Manifest {
    Manifest::from_value(&json!({
        "formatVersion":1,
        "profile":{"host":"claude","manifest_version":"synthetic-v1",
            "version_range":{"min":null,"max":null},
            "achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},
            "hook_timeout":"none","tools":["Tool"],"instruction_limit":100},
        "input_extractors":[{"tool":"Tool","matcher":"path","pointer":"/declared/targets","format":"paths"}],
        "tool_metadata":metadata,"payload_fields":{},"controlled_options":[]
    }))
    .unwrap()
}
fn blueprint(fence: Value) -> Value {
    json!({"instructions":"test","tools":["Tool"],"shield":[],"fence":fence})
}
fn port(spec: &Value) -> Port {
    Port::compile(
        &json!({}),
        spec,
        Session {
            role: Role::Main,
            task_bound: false,
        },
    )
    .unwrap()
}
fn no_network() -> Runtime {
    Runtime {
        network: Network::None,
        exec_filesystem_enforced: false,
        exec_network_enforced: false,
    }
}

#[test]
fn native_target_observations_enforce_workcell_readonly_and_custom_roots() {
    let root = Root::new();
    let workcell = root.0.join("workcell");
    let roots = Roots {
        project: &root.0,
        cwd: &workcell,
        workcell: &workcell,
        shared: None,
        own: None,
    };
    let manifest = manifest(json!({"Tool":{"kind":"other","effect":"write"}}));
    let spec = blueprint(json!({}));
    let port = port(&spec);
    let fence = Fence::compile(&spec).unwrap();
    let assess = |fence: &Fence, input: Value| {
        fence_host_inputs::assess(
            &manifest,
            &port,
            fence,
            &roots,
            "Tool",
            &input,
            &no_network(),
        )
        .unwrap()
    };
    assert_eq!(
        assess(
            &fence,
            json!({"declared":{"targets":["src/new","tests/new"]}})
        ),
        Assessment::Allowed
    );
    assert!(matches!(
        assess(
            &fence,
            json!({"declared":{"targets":["src/new","../outside"]}})
        ),
        Assessment::Denied(_)
    ));
    assert!(matches!(
        assess(&fence, json!({"guessed_path":"src/new"})),
        Assessment::NeedsEnforcement(_)
    ));
    let readonly = Fence::compile(&blueprint(json!({"fs":"read_only"}))).unwrap();
    assert!(matches!(
        assess(&readonly, json!({"declared":{"targets":["src/new"]}})),
        Assessment::Denied(_)
    ));
    let custom = Fence::compile(&blueprint(json!({"fs":"paths","paths":["src","tests"]}))).unwrap();
    assert_eq!(
        assess(
            &custom,
            json!({"declared":{"targets":["src/new","tests/new"]}})
        ),
        Assessment::Allowed
    );
    assert!(matches!(
        assess(&custom, json!({"declared":{"targets":["elsewhere/new"]}})),
        Assessment::Denied(_)
    ));
    assert!(!workcell.join("src/new").exists());
    assert!(!workcell.join("tests/new").exists());
}

#[test]
fn metadata_absence_and_port_denial_do_not_become_permissions() {
    let root = Root::new();
    let workcell = root.0.join("workcell");
    let roots = Roots {
        project: &root.0,
        cwd: &workcell,
        workcell: &workcell,
        shared: None,
        own: None,
    };
    let manifest = manifest(json!({}));
    let spec = blueprint(json!({}));
    let fence = Fence::compile(&spec).unwrap();
    assert!(matches!(
        fence_host_inputs::assess(
            &manifest,
            &port(&spec),
            &fence,
            &roots,
            "Tool",
            &Value::Null,
            &no_network()
        )
        .unwrap(),
        Assessment::NeedsEnforcement(_)
    ));
    let mut empty = spec.clone();
    empty["tools"] = json!([]);
    assert_eq!(
        fence_host_inputs::assess(
            &manifest,
            &port(&empty),
            &fence,
            &roots,
            "Tool",
            &Value::Null,
            &no_network()
        ),
        Err("not_in_port")
    );
    assert_eq!(
        fence_host_inputs::assess(
            &manifest,
            &port(&spec),
            &fence,
            &roots,
            "tool",
            &Value::Null,
            &no_network()
        ),
        Err("not_in_port")
    );
}

#[test]
fn shell_requires_both_supplied_runtime_guards_and_network_is_not_inferred() {
    let root = Root::new();
    let workcell = root.0.join("workcell");
    let roots = Roots {
        project: &root.0,
        cwd: &workcell,
        workcell: &workcell,
        shared: None,
        own: None,
    };
    let manifest = manifest(json!({"Tool":{"kind":"shell","effect":"exec"}}));
    let spec = blueprint(json!({"shell":"on","fs":"read_only"}));
    let port = port(&spec);
    let fence = Fence::compile(&spec).unwrap();
    let mut runtime = no_network();
    let assess = |runtime: &Runtime| {
        fence_host_inputs::assess(
            &manifest,
            &port,
            &fence,
            &roots,
            "Tool",
            &json!({}),
            runtime,
        )
        .unwrap()
    };
    assert!(matches!(assess(&runtime), Assessment::NeedsEnforcement(_)));
    runtime.exec_filesystem_enforced = true;
    assert!(matches!(assess(&runtime), Assessment::NeedsEnforcement(_)));
    runtime.exec_network_enforced = true;
    // This is a supplied-evidence contract test, not a measured real host probe.
    assert_eq!(assess(&runtime), Assessment::Allowed);
    runtime.network = Network::Unknown;
    assert!(matches!(assess(&runtime), Assessment::NeedsEnforcement(_)));
    runtime.network = Network::Direct;
    assert!(matches!(assess(&runtime), Assessment::Denied(_)));
    runtime.network = Network::ProxyAllowed;
    assert!(matches!(assess(&runtime), Assessment::Denied(_)));
}
