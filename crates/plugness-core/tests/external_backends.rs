//! The example adapter passes the suite for every interface it serves, and an
//! adapter that breaks the contract is refused. Needs Node.js on PATH.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const KINDS: [(&str, &str); 10] = [
    ("ledger", "LedgerStore"),
    ("queue", "QueueStore"),
    ("trail", "TrailStore"),
    ("artifact", "ArtifactStore"),
    ("cache", "CacheStore"),
    ("secret", "SecretStore"),
    ("index", "IndexStore"),
    ("metrics", "MetricsSink"),
    ("notifier", "Notifier"),
    ("live", "LiveStore"),
];
struct Project(PathBuf);
impl Project {
    fn new(name: &str, source: &str) -> Self {
        let root = std::env::temp_dir().join(format!("plugness-ext-{name}-{}", std::process::id()));
        let code = root.join("plugness_ext/store");
        std::fs::create_dir_all(&code).unwrap();
        std::fs::write(code.join("main.mjs"), source).unwrap();
        std::fs::write(root.join("vault.json"), r#"{"default":{"key":"value-0123456789"}}"#).unwrap();
        Self(root.canonicalize().unwrap())
    }
    fn document(&self, kind: &str) -> Value {
        json!({"resources":[
            {"kind":"Project","name":"p","spec":{"domains":[{"id":"default"}],"backends":{kind:{"extension":"store","options":{"file":"vault.json"}}}}},
            {"kind":"Extension","name":"store","spec":{"type":"backend","mode":"resident","protocol":1,"run":["node","plugness_ext/store/main.mjs"],"timeout":"5s","startup_timeout":"60s"}}]})
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn example() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/file-backend/main.mjs"),
    )
    .unwrap()
}
#[test]
fn example_adapter_is_admitted_for_every_interface() {
    let project = Project::new("ok", &example());
    for (kind, interface) in KINDS {
        let document = project.document(kind);
        assert!(plugness_core::external_backend::ready(&project.0, &document).is_err());
        // The suite starts dozens of processes under the time limits of production
        // (500 ms for a decision), which a busy machine can miss. An adapter that
        // breaks the contract fails every time.
        for attempt in 1.. {
            let report =
                plugness_core::external_suite::run(&project.0, &document, "store", None).unwrap();
            assert_eq!(report["interface"], interface);
            let failed: Vec<_> = report["tests"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|t| t["result"] != "pass")
                .collect();
            if failed.is_empty() {
                break;
            }
            eprintln!("{interface}, attempt {attempt}: {failed:?}");
            assert!(attempt < 3, "{interface}: {failed:?}");
        }
        plugness_core::external_backend::ready(&project.0, &document).unwrap();
    }
    // Other code needs its own test.
    std::fs::write(project.0.join("plugness_ext/store/main.mjs"), "// changed\n").unwrap();
    assert!(plugness_core::external_backend::ready(&project.0, &project.document("trail")).is_err());
}
#[test]
fn a_trail_adapter_that_overwrites_history_is_refused() {
    let source = example();
    let broken = source.replace(
        "if (head().hash !== expected || record.seq !== d.records.length + 1) refuse(\"conflict\");",
        "",
    );
    assert_ne!(source, broken);
    let project = Project::new("broken", &broken);
    let document = project.document("trail");
    let report = plugness_core::external_suite::run(&project.0, &document, "store", None).unwrap();
    assert_eq!(report["passed"], false);
    // An adapter that only started too late is refused as well. That proves nothing here.
    let failed: Vec<_> = report["tests"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["result"] == "fail")
        .collect();
    assert!(
        failed.iter().any(|t| t["id"].as_str().unwrap().starts_with("BT-TRL-")
            && t["message"].as_str().unwrap().contains("instead of conflict")),
        "{failed:?}"
    );
    assert!(plugness_core::external_backend::ready(&project.0, &document).is_err());
}
