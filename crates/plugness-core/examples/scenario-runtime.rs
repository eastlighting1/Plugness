//! Annex F runtime scenario adapter. JSON inputs are fixture observations,
//! never production host qualification. Decisions use the production pipeline.
use plugness_core::{
    decision_record, decision_runtime, fence_host_inputs, manifest_document, manifest_yaml,
    policy_path_context, shield_runtime,
};
use plugness_ir::{
    decision::{ExtensionRound, Outcome},
    decision_configuration::Config,
    tool_exposure::{Role, Session},
    tool_fence::Network,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read},
    path::PathBuf,
};
fn live_attempt(ir: &Value, params: &Value, source: &std::path::Path) -> Value {
    use plugness_core::{
        live_runtime,
        operator_auth::{Authority, Connection},
        operator_home::Home,
        snapshot_publication::{Artifacts, publish},
        sqlite_store::Store,
    };
    let parent = std::env::temp_dir().join(format!(
        "plugness-scenario-live-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&parent).unwrap();
    let project = parent.join("project");
    fs::create_dir(&project).unwrap();
    let home = parent.join("home");
    for input in ir["inputs"].as_array().unwrap() {
        let path = input["path"].as_str().unwrap();
        if path.starts_with("plugness:pack/") {
            continue;
        }
        let _: plugness_types::ProjectPath = path.parse().unwrap();
        let target = project.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(source.join(path), target).unwrap();
    }
    let checked = plugness_core::source_reader::check_compiled_inputs(
        &project,
        &ir["inputs"],
        16 * 1024 * 1024,
    )
    .unwrap();
    assert!(checked.failures.is_empty() && checked.changes.is_empty());
    let stamps = checked
        .observations
        .iter()
        .map(|(p, v)| (p.clone(), v.after.clone()))
        .collect();
    let artifacts =
        Artifacts::from_candidate(plugness_ir::snapshot::candidate(ir).unwrap(), &stamps).unwrap();
    publish(&project, &artifacts).unwrap();
    let project_spec = &ir["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "Project")
        .unwrap()["spec"];
    let domain = project_spec["domains"][0]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let mut store = Store::open(&project, &domain, Default::default()).unwrap();
    let authority = Authority::publish(Home::create(&home, &project, &[]).unwrap()).unwrap();
    let client = Home::open(&home, &project, &[]).unwrap();
    let token = client.read_token().unwrap();
    let connection = Connection::new();
    let authenticated = token
        .with_value(|v| authority.authenticate(&connection, v))
        .unwrap();
    let operator = authority.operator(&connection, &authenticated);
    let result = live_runtime::Service {
        root: &project,
        store: &mut store,
        domain: &domain,
        clock: 1,
        secrets: &[],
    }
    .dispatch(&operator, "live.set", params);
    let actual = match result {
        Ok(value) => json!({"status":"ok","value":value}),
        Err(e) => json!({"status":"error","reason":e.0}),
    };
    drop(operator);
    drop(client);
    drop(authority);
    drop(store);
    assert_eq!(parent.parent(), Some(std::env::temp_dir().as_path()));
    fs::remove_dir_all(&parent).unwrap();
    actual
}
fn main() {
    let mut bytes = String::new();
    io::stdin().read_to_string(&mut bytes).unwrap();
    let request: Value = serde_json::from_str(&bytes).unwrap();
    let normalized = plugness_ir::document::normalize(&request["ir"]).unwrap();
    let ir = &normalized.value;
    let config = Config::compile(
        ir,
        request["blueprint"].as_str().unwrap(),
        Session {
            role: Role::Sub,
            task_bound: true,
        },
    )
    .unwrap();
    let root = PathBuf::from(request["root"].as_str().unwrap())
        .canonicalize()
        .unwrap();
    let manifest = manifest_document::Manifest::from_value(
        &manifest_yaml::decode(&fs::read(request["manifest"].as_str().unwrap()).unwrap()).unwrap(),
    )
    .unwrap();
    let domain: plugness_types::DomainId = "default".parse().unwrap();
    let candidate = plugness_ir::snapshot::candidate(ir).unwrap();
    let mut output = Vec::new();
    for vector in request["vectors"].as_array().unwrap() {
        let actual = match vector["op"].as_str().unwrap() {
            "live.set" => live_attempt(ir, &vector["input"], &root),
            "decide" => {
                let context = decision_record::Context {
                    domain: domain.clone(),
                    session: "scenario".into(),
                    task: Some("task".into()),
                    attempt: Some("attempt".into()),
                    role: "sub".into(),
                    host: "claude".into(),
                    phase: "pre_tool".into(),
                    tool: vector["input"]["tool"].as_str().unwrap().into(),
                    tool_input: vector["input"]["tool_input"].clone(),
                    snapshot_id: candidate.id.trim_start_matches("sha256:").parse().unwrap(),
                    extension_results: json!([]),
                };
                let session = decision_runtime::Session {
                    domain: &domain,
                    port: config.port(),
                    fence: config.fence(),
                    policy: config.policy(),
                    delegation: config.delegation(),
                    manifest: &manifest,
                    roots: policy_path_context::Roots {
                        project: &root,
                        cwd: &root,
                        workcell: &root,
                        shared: None,
                        own: None,
                    },
                    web: config.web(),
                    on_flag: config.on_flag(),
                };
                let live = decision_runtime::Live {
                    revision: 0,
                    stop: false,
                    shield_flag: false,
                    web: None,
                    on_flag: None,
                    policy: None,
                    delegation: None,
                };
                let network = match vector["input"]["network"].as_str().unwrap_or("none") {
                    "none" => Network::None,
                    "proxy_allowed" => Network::ProxyAllowed,
                    "proxy_denied" => Network::ProxyDenied,
                    "direct" => Network::Direct,
                    _ => panic!("unknown network observation"),
                };
                let call = decision_runtime::Call {
                    context: &context,
                    target: None,
                    chain: &[],
                    runtime: fence_host_inputs::Runtime {
                        network,
                        exec_filesystem_enforced: false,
                        exec_network_enforced: false,
                    },
                    extensions: &[],
                    round: ExtensionRound::Final,
                    clock: 1,
                };
                match decision_runtime::evaluate(&session, &live, &call) {
                    Outcome::Final(d) => json!({"decision":d.decision.as_str(),"reason":d.reason}),
                    _ => panic!("unexpected extension request"),
                }
            }
            "shield.input" => {
                let shields: Vec<_> = config.blueprint()["shield"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|name| {
                        let r = config
                            .shields()
                            .iter()
                            .find(|r| r["name"] == *name)
                            .unwrap();
                        plugness_ir::input_shield::Shield::compile(
                            r["name"].as_str().unwrap(),
                            &r["spec"],
                        )
                        .unwrap()
                    })
                    .collect();
                assert!(!shields.is_empty(), "scenario must bind the shield");
                let mut audits = Vec::new();
                let text = if let Some(count) = vector["input"]["repeatBytes"].as_u64() {
                    assert!(count <= 1_048_576);
                    "x".repeat(count as usize)
                } else {
                    vector["input"]["text"].as_str().unwrap().to_owned()
                };
                let result = shield_runtime::inspect_input(
                    &shields,
                    text.as_bytes(),
                    plugness_ir::input_shield::Source::Tool("Read"),
                    "fixture",
                    "text/plain",
                    &Default::default(),
                    |event| {
                        audits.push(event);
                        Ok(())
                    },
                )
                .unwrap();
                assert!(!audits.is_empty());
                json!({"blocked":result.blocked,"flagged":result.flagged})
            }
            "shield.output" => {
                let specs: Vec<_> = config.blueprint()["shield"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|name| {
                        config
                            .shields()
                            .iter()
                            .find(|r| r["name"] == *name)
                            .unwrap()["spec"]
                            .clone()
                    })
                    .collect();
                assert!(!specs.is_empty());
                let findings =
                    shield_runtime::inspect_output(&specs, &vector["input"]["output"], &[], &[])
                        .unwrap();
                json!({"blocked":!findings.is_empty(),"rules":findings.iter().map(|f|f.rule.clone()).collect::<Vec<_>>()})
            }
            operation => panic!("unsupported runtime operation {operation}"),
        };
        let passed = vector["expect"]
            .as_object()
            .unwrap()
            .iter()
            .all(|(k, v)| actual.get(k) == Some(v));
        output.push(
            json!({"id":vector["id"],"actual":actual,"expected":vector["expect"],"passed":passed}),
        );
    }
    let passed = !output.is_empty() && output.iter().all(|v| v["passed"] == true);
    println!("{}", json!({"passed":passed,"vectors":output}));
    if !passed {
        std::process::exit(1)
    }
}
