//! Direct Rust surface for the shared-normalizer campaign (no IPC adapter).
use std::io::{self, BufRead};
fn main() {
    for line in io::stdin().lock().lines() {
        let v: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
        let names = v["names"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let ignore = v
            .get("ignore")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap().to_owned())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let normalized = plugness_conformance::normalize(
            &v["value"],
            &names,
            v["root"].as_str(),
            v.get("input"),
            &ignore,
        )
        .unwrap();
        println!(
            "{}",
            String::from_utf8(plugness_ir::canonical::to_vec(&normalized).unwrap()).unwrap()
        );
    }
}
