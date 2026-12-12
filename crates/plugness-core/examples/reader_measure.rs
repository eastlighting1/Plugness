//! Measurement harness calling the production shared Reader service directly.
//! Copy beside the locked frontends/hosts before use. Does not activate config.
use plugness_core::{reader_metrics, service_api::Service, sqlite_store::Store};
use serde_json::json;
use std::{path::PathBuf, time::Instant};
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    assert!(
        (5..=6).contains(&args.len()),
        "ROOT OPERATION COUNT WARMUP [CHANGE_FILE]"
    );
    let root = PathBuf::from(&args[1]).canonicalize().unwrap();
    let operation = &args[2];
    let count = args[3].parse::<usize>().unwrap();
    let warmup = args[4].parse::<usize>().unwrap();
    let domain = "default".parse().unwrap();
    let mut store = Store::open(&root, &domain, Default::default()).unwrap();
    let mut service = Service {
        root: &root,
        store: &mut store,
        domain: &domain,
        clock: 0,
        secrets: &[],
    };
    for iteration in 0..count + warmup {
        if iteration == warmup && args.len() == 6 {
            let path = root.join(&args[5]);
            let mut authored: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let text = authored["spec"]["template"].as_str().unwrap().to_owned();
            authored["spec"]["template"] = json!(format!("{text} changed"));
            std::fs::write(path, serde_json::to_vec(&authored).unwrap()).unwrap();
        }
        let before = reader_metrics::snapshot();
        let start = Instant::now();
        let result = service
            .operator_call(
                "reader.query",
                &json!({"operation":operation,"role":"assistant"}),
            )
            .unwrap_or_else(|e| panic!("{}", e.message));
        let elapsed = start.elapsed().as_nanos();
        let after = reader_metrics::snapshot();
        assert_eq!(result["status"], "ok", "{result}");
        assert_eq!(result["data"]["status"], "ok", "{result}");
        if iteration >= warmup {
            println!(
                "{}",
                json!({"elapsed_ns":elapsed,"core_source_reads":after.source-before.source,"core_artifact_reads":after.artifact-before.artifact,"file_reads":after.source-before.source+after.artifact-before.artifact,"file_reads_scope":"successful core content opens; metadata and frontend subprocess reads excluded","response_bytes":serde_json::to_vec(&result).unwrap().len(),"snapshot":result["data"]["snapshot_id"]})
            );
        }
    }
}
