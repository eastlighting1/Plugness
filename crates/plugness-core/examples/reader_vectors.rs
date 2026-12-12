//! Stored Reader fixture materializer and actual Rust service runner.
use plugness_core::{service_api::Service, snapshot_store, sqlite_store::Store};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf};
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    assert_eq!(args.len(), 4, "CORPUS OUTPUT_DIRECTORY stamp|run");
    let mut corpus: Value = serde_json::from_slice(&fs::read(&args[1]).unwrap()).unwrap();
    let base = PathBuf::from(&args[2]);
    fs::create_dir_all(&base).unwrap();
    let domain = "default".parse().unwrap();
    let mut rows = Vec::new();
    for vector in corpus["vectors"].as_array_mut().unwrap() {
        let meta: Value = serde_json::from_str(
            vector["fixture"]["files"]["reader-caller.json"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        if meta["mode"] == "session" {
            continue;
        }
        assert!(
            meta.as_object()
                .unwrap()
                .keys()
                .all(|k| ["mode", "corrupt", "warnings"].contains(&k.as_str()))
        );
        let candidate = plugness_ir::snapshot::candidate(&vector["fixture"]["irInline"]).unwrap();
        let digest = candidate
            .id
            .strip_prefix("sha256:")
            .unwrap()
            .parse()
            .unwrap();
        if args[3] == "stamp" {
            for key in ["snapshot", "config"] {
                if vector["input"][key] == "$snapshot" {
                    vector["input"][key] = json!(candidate.id);
                }
            }
            continue;
        }
        assert_eq!(args[3], "run");
        let root = base.join(vector["id"].as_str().unwrap().replace('/', "_"));
        fs::create_dir_all(&root).unwrap();
        let origin = plugness_ir::snapshot::sidecar(&candidate, &BTreeMap::new()).unwrap();
        let stored =
            snapshot_store::store_artifacts(&root, &digest, &candidate.bytes, &origin).unwrap();
        snapshot_store::store_build_diagnostics(
            &root,
            &digest,
            meta["warnings"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or(&[]),
        )
        .unwrap();
        if meta["corrupt"] == "snapshot" {
            fs::write(stored.snapshot, b"{}").unwrap();
        }
        if meta["corrupt"] == "diagnostics" {
            fs::write(
                root.join(format!(
                    ".plugness/state/snapshots/{}.diagnostics.json",
                    digest.as_str()
                )),
                b"{}",
            )
            .unwrap();
        }
        assert!(!root.join(".plugness/state/active.json").exists());
        let mut store = Store::open(&root, &domain, Default::default()).unwrap();
        let mut service = Service {
            root: &root,
            store: &mut store,
            domain: &domain,
            clock: 1000,
            secrets: &[],
        };
        let actual = match service.operator_call("reader.query", &vector["input"]) {
            Ok(v) => json!({"result":v["data"]}),
            Err(e) => json!({"error":{"code":e.code,"message":e.message}}),
        };
        rows.push(json!({"id":vector["id"],"root":root,"input":vector["input"],"expect":vector["expect"],"actual":actual}));
    }
    if args[3] == "stamp" {
        fs::write(&args[1], serde_json::to_vec_pretty(&corpus).unwrap()).unwrap();
    } else {
        println!("{}", json!(rows));
    }
}
