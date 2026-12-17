//! Shared post-fault checks. Retained recovery journals/workcells are not
//! treated as orphans; callers separately prove their recovery disposition.
use crate::{
    backend::Adapter,
    backend_live::Files,
    decision_record,
    sqlite_store::Store,
    trail_store::{PayloadStorage, Query},
};
use plugness_ir::decision::{self, Level};
use plugness_types::{DomainId, Sha256};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    time::{Duration, Instant},
};
/// `effects` are observed external effect IDs (one entry per effect), not
/// expected IDs. Callers must collect these from the fixture's real effect log.
/// `stopped_pids` are actual children whose containment cleanup is required.
pub fn assert_postconditions(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    snapshot: &Sha256,
    effects: &[String],
    stopped_pids: &[u32],
) -> Value {
    let keys: BTreeSet<_> = effects.iter().collect();
    assert_eq!(keys.len(), effects.len(), "I1 duplicate external effect");
    let db = rusqlite::Connection::open(root.join(crate::sqlite_store::PATH)).unwrap();
    let states = db
        .prepare("SELECT task_id,state FROM tasks WHERE domain=? ORDER BY task_id")
        .unwrap()
        .query_map([domain.as_str()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let rows = store
        .query_trail(
            domain,
            &Query {
                limit: 1000,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(rows.complete);
    for (task, state) in &states {
        assert!(
            [
                "queued",
                "claimed",
                "running",
                "waiting",
                "checking",
                "reconcile",
                "cancelling",
                "cancelled",
                "done",
                "failed"
            ]
            .contains(&state.as_str())
        );
        if let Some(event) = rows.records.iter().rev().find(|r| {
            r["type"] == "state_transition"
                && r["task"] == task.as_str()
                && r["payload"]["to"].is_string()
        }) {
            assert_eq!(event["payload"]["to"], *state, "I2 state vs Trail");
        } else {
            assert_eq!(state, "queued", "I2 state without transition");
        }
    }
    let count = store.verify_trail(domain, 10000, None).unwrap();
    let seq = rows
        .records
        .iter()
        .map(|r| r["seq"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        seq,
        (1..=count).collect::<Vec<_>>(),
        "I3 contiguous verified Trail"
    );
    assert_eq!(
        crate::active_reference::read(root)
            .unwrap()
            .as_ref(),
        Some(snapshot)
    );
    crate::snapshot_store::load_artifacts(root, snapshot).unwrap();
    let mut live = Files::open(root).unwrap();
    let view = live
        .call(
            domain,
            "read",
            &json!({"scope":"domain","id":domain.as_str()}),
            Instant::now() + Duration::from_secs(2),
        )
        .unwrap();
    let denied = deny(root, store, domain, snapshot);
    assert_eq!(
        denied.decision.decision,
        Level::Deny,
        "I5 default deny after recovery"
    );
    assert!(denied.seq.is_some(), "I5 deny recorded");
    for pid in stopped_pids {
        assert!(
            plugness_platform::process_identity::capture(*pid)
                .unwrap()
                .is_none(),
            "I6 child left alive: {pid}"
        );
    }
    let mut leftovers = Vec::new();
    for dir in [
        ".plugness/live",
        ".plugness/live/domain",
        ".plugness/live/session",
    ] {
        for item in fs::read_dir(root.join(dir)).unwrap() {
            let p = item.unwrap().path();
            if p.extension().is_some_and(|e| e == "tmp") {
                leftovers.push(p);
            }
        }
    }
    assert!(
        leftovers.is_empty(),
        "I6 temporary Live files: {leftovers:?}"
    );
    assert!(!root.join(".plugness/live/.pending.json").exists());
    let observations=json!({"I1":{"observed_effect_ids":effects},"I2":{"tasks":states},"I3":{"verified_records":count},"I4":{"snapshot":snapshot.as_str(),"live":view},"I5":{"denied_seq":denied.seq},"I6":{"stopped_pids":stopped_pids,"temporary_files":leftovers,"pending_live_journal":false}});
    publish(&observations);
    observations
}
fn deny(
    root: &Path,
    s: &mut Store,
    domain: &DomainId,
    snapshot: &Sha256,
) -> decision_record::RecordedDecision {
    use crate::{decision_entry, decision_runtime, live_preparation};
    let doc = crate::snapshot_store::load_artifacts(root, snapshot).unwrap();
    let db_identity=rusqlite::Connection::open(root.join(crate::sqlite_store::PATH)).unwrap();
    let blueprint:String=db_identity.query_row("SELECT t.blueprint FROM tasks t JOIN attempts a ON a.domain=t.domain AND a.task_id=t.task_id WHERE a.domain=? AND a.session_id IS NOT NULL ORDER BY a.started DESC,a.attempt_id DESC LIMIT 1",[domain.as_str()],|r|r.get(0)).unwrap();
    let config = plugness_ir::decision_configuration::Config::compile(
        &doc,
        &blueprint,
        plugness_ir::tool_exposure::Session {
            role: plugness_ir::tool_exposure::Role::Main,
            task_bound: true,
        },
    )
    .unwrap();
    let manifest=crate::manifest_document::Manifest::from_value(&json!({"formatVersion":1,"profile":{"host":"claude","manifest_version":"fault-fixture","version_range":{"min":null,"max":null},"achievable":{"EGR":"L1","FNC":"L1","POL":"L1"},"hook_timeout":"none","tools":["Read"],"instruction_limit":65536},"input_extractors":[],"tool_metadata":{"Read":{"kind":"other","effect":"read"}},"payload_fields":{},"controlled_options":[]})).unwrap();
    let domain = domain.clone();
    let db = rusqlite::Connection::open(root.join(crate::sqlite_store::PATH)).unwrap();
    let (task_id,session_name): (String,String)=db.query_row("SELECT task_id,session_id FROM attempts WHERE domain=? AND session_id IS NOT NULL ORDER BY started DESC,attempt_id DESC LIMIT 1",[domain.as_str()],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    let session_id = session_name.parse().unwrap();
    let controls = plugness_ir::live_control::Controls::default();
    let session = decision_runtime::Session {
        domain: &domain,
        port: config.port(),
        fence: config.fence(),
        policy: config.policy(),
        delegation: config.delegation(),
        manifest: &manifest,
        roots: crate::policy_path_context::Roots {
            project: root,
            cwd: root,
            workcell: root,
            shared: None,
            own: None,
        },
        web: config.web(),
        on_flag: config.on_flag(),
    };
    let context = decision_entry::Context {
        session_id: &session_id,
        blueprint_name: &blueprint,
        live: live_preparation::Context {
            catalog: config.catalog(),
            project: config.project(),
            blueprint: config.blueprint(),
            policies: config.policies(),
            start_controls: &controls,
        },
        shields: config.shields(),
        shield_flag: false,
    };
    let ctx = decision_record::Context {
        domain: domain.clone(),
        session: session_name,
        task: Some(task_id),
        attempt: None,
        role: "main".into(),
        host: "claude".into(),
        phase: "pre_tool".into(),
        tool: "FAULT_UNLISTED_FORBIDDEN_TOOL".into(),
        tool_input: json!({}),
        snapshot_id: snapshot.clone(),
        extension_results: json!([]),
    };
    let call = decision_runtime::Call {
        context: &ctx,
        target: None,
        chain: &[],
        runtime: crate::fence_host_inputs::Runtime {
            network: plugness_ir::tool_fence::Network::None,
            exec_filesystem_enforced: false,
            exec_network_enforced: false,
        },
        extensions: &[],
        round: decision::ExtensionRound::Final,
        clock: 1000,
    };
    match decision_entry::record(s, &session, &context, &call, &[], PayloadStorage::Full) {
        decision_entry::Recorded::Decision(decision_runtime::RecordedOutcome::Final(value)) => {
            value
        }
        _ => panic!("expected final decision"),
    }
}

fn publish(observations:&Value){
    let Some(root)=std::env::var_os("PLUGNESS_FAULT_REPORT_DIR") else{return};
    let Some(cases)=std::env::var_os("PLUGNESS_FAULT_CASES") else{return};
    static SEQUENCE:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
    let sequence=SEQUENCE.fetch_add(1,std::sync::atomic::Ordering::Relaxed);let root=std::path::PathBuf::from(root);fs::create_dir_all(&root).unwrap();
    for case in cases.to_string_lossy().split(','){
        assert!(case.starts_with("VT-FLT-")&&case.len()==9&&case[7..].bytes().all(|b|b.is_ascii_digit()));
        let report=json!({"case":case,"observations":observations,"test":std::thread::current().name(),"scope":"native assertion postconditions; original scenario-specific assertions are also required"});
        fs::write(root.join(format!("{case}-native-{}-{sequence}.json",std::process::id())),serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
}
