//! Executable default IndexStore and MetricsSink conformance, shared with backend test.
use crate::{
    backend::Adapter,
    backend_suite::{call, row, store},
    knowledge_index::Index,
    watch::Metrics,
};
use serde_json::{Value, json};
use std::{path::Path, time::Instant};
pub fn index(root: &Path) -> Vec<Value> {
    let Ok(s) = store(root) else {
        return vec![row("BT-IDX-01", false)];
    };
    let mut a = Index { store: s };
    let mut rows = vec![];
    let source = json!({"file":"docs/a.txt","content_ref":"alpha beta\nalpha gamma\nlast","doc_version":"v1"});
    let built = call(
        &mut a,
        "build",
        json!({"index_version":1,"sources":[source],"params":{"max_lines":2,"overlap_lines":1}}),
    );
    let first = call(
        &mut a,
        "search",
        json!({"index_version":1,"query":"alpha","k":5}),
    );
    rows.push(row(
        "BT-IDX-01",
        built.is_ok()
            && first
                .as_ref()
                .is_ok_and(|v| v["hits"].as_array().is_some_and(|a| a.len() == 2)),
    ));
    let repeated = call(
        &mut a,
        "search",
        json!({"index_version":1,"query":"alpha","k":5}),
    );
    rows.push(row("BT-IDX-02", first == repeated));
    let second = call(
        &mut a,
        "build",
        json!({"index_version":2,"sources":[{"file":"docs/a.txt","content_ref":"changed","doc_version":"v2"}],"params":{}}),
    );
    rows.push(row(
        "BT-IDX-03",
        second.is_ok()
            && call(
                &mut a,
                "search",
                json!({"index_version":1,"query":"alpha","k":5}),
            ) == first,
    ));
    rows.push(row(
        "BT-IDX-04",
        first.as_ref().is_ok_and(|v| {
            v["hits"].as_array().unwrap().iter().all(|h| {
                h["location"]["line_start"].as_i64().unwrap() >= 1
                    && h["location"]["line_end"].as_i64().unwrap() <= 3
            })
        }),
    ));
    rows.push(row(
        "BT-IDX-05",
        call(
            &mut a,
            "search",
            json!({"index_version":1,"query":"missingword","k":5}),
        )
        .is_ok_and(|v| v["hits"] == json!([])),
    ));
    rows.push(row(
        "BT-IDX-06",
        call(
            &mut a,
            "search",
            json!({"index_version":1,"query":"alpha","k":1}),
        )
        .is_ok_and(|v| v["hits"].as_array().unwrap().len() == 1)
            && call(
                &mut a,
                "search",
                json!({"index_version":1,"query":"alpha","k":0}),
            )
            .is_err(),
    ));
    rows.push(row(
        "BT-IDX-07",
        a.call(
            &"other".parse().unwrap(),
            "versions",
            &json!({}),
            Instant::now() + std::time::Duration::from_secs(1),
        )
        .is_err(),
    ));
    rows.push(row(
        "BT-IDX-08",
        call(
            &mut a,
            "search",
            json!({"index_version":1,"query":"\" alpha + * : ( )","k":5}),
        ) == first,
    ));
    rows
}
pub fn sample() -> Value {
    json!({"name":"plugness.cost","unit":"micro_usd","value":42,"labels":{"domain":"conformance","blueprint":"worker","session":"s1"},"time":1,"estimated":true})
}
pub fn metrics(root: &Path) -> Vec<Value> {
    let Ok(s) = store(root) else {
        return vec![row("BT-MET-01", false)];
    };
    let mut a = Metrics { store: s };
    let mut rows = vec![];
    let emitted = call(&mut a, "emit", json!({"points":[sample()],"now":1}));
    rows.push(row(
        "BT-MET-01",
        emitted.is_ok_and(|v| v["accepted"] == 1) && call(&mut a, "flush", json!({})).is_ok(),
    ));
    rows.push(row(
        "BT-MET-02",
        call(&mut a, "recent", json!({"now":2})).is_ok_and(|v| {
            v["points"][0]["labels"]["session"] == "s1" && v["points"][0]["estimated"] == true
        }),
    ));
    let mut bad = sample();
    bad["name"] = json!("unknown");
    rows.push(row(
        "BT-MET-03",
        call(&mut a, "emit", json!({"points":[bad]})).is_err(),
    ));
    rows.push(row(
        "BT-MET-04",
        a.call(
            &"conformance".parse().unwrap(),
            "emit",
            &json!({"points":[sample()]}),
            Instant::now(),
        )
        .is_err_and(|e| e.reason == "timeout"),
    ));
    // Default adapter has no exporter and only SQLite IO; flush preserves the durable pending row.
    rows.push(row(
        "BT-MET-05",
        a.store
            .connection
            .query_row(
                "SELECT COUNT(*) FROM metrics_buffer WHERE exported=0",
                [],
                |r| r.get::<_, i64>(0),
            )
            .is_ok_and(|n| n == 1),
    ));
    rows
}
pub fn restart(root: &Path, interface: &str) -> bool {
    let Ok(s) = store(root) else {
        return false;
    };
    if interface == "IndexStore" {
        let mut a = Index { store: s };
        if call(&mut a,"build",json!({"index_version":1,"sources":[{"file":"a.txt","content_ref":"retained","doc_version":"v1"}],"params":{}})).is_err(){return false;}
        drop(a);
        let Ok(s) = store(root) else {
            return false;
        };
        let mut a = Index { store: s };
        call(
            &mut a,
            "search",
            json!({"index_version":1,"query":"retained","k":5}),
        )
        .is_ok_and(|v| v["hits"].as_array().unwrap().len() == 1)
    } else {
        let mut a = Metrics { store: s };
        if call(&mut a, "emit", json!({"points":[sample()],"now":1})).is_err() {
            return false;
        }
        drop(a);
        let Ok(s) = store(root) else {
            return false;
        };
        let mut a = Metrics { store: s };
        call(&mut a, "recent", json!({"now":2}))
            .is_ok_and(|v| v["points"].as_array().unwrap().len() == 1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn root(label: &str) -> std::path::PathBuf {
        let mut entropy = [0u8; 16];
        getrandom::fill(&mut entropy).unwrap();
        let p = std::env::temp_dir().join(format!(
            "plugness-m5-{label}-{}",
            plugness_ir::canonical::sha256_hex(&entropy)
        ));
        std::fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn default_index_contracts() {
        let p = root("index");
        let rows = index(&p);
        assert_eq!(rows.len(), 8);
        assert!(rows.iter().all(|r| r["result"] == "pass"), "{rows:?}");
        std::fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn normalized_sources_excludes_size_chunk_strategies_and_pin() {
        let p = root("normalized");
        std::fs::create_dir(p.join("docs")).unwrap();
        std::fs::write(
            p.join("docs/a.md"),
            "# Alpha\nfirst\n\n# Beta\nsecond\n\n# Gamma\nthird",
        )
        .unwrap();
        std::fs::write(p.join("docs/exclude.md"), "excluded").unwrap();
        std::fs::write(p.join("docs/large.md"), "x".repeat(200)).unwrap();
        let raw = json!({"sources":[{"id":"manual","paths":["docs/*.md"],"exclude":["docs/exclude.md"]}],"max_file_bytes":100,"chunking":{"strategy":"headings","max_lines":4,"overlap_lines":0},"search":{"top_k":2,"min_score":0,"snippet_max_chars":4},"pin":{"index_version":1}});
        let spec = plugness_ir::schema::resource_schema("Knowledge")
            .unwrap()
            .normalize(&raw)
            .unwrap()
            .value;
        let (docs, skipped) = crate::knowledge_index::read_sources(&p, &spec).unwrap();
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].source_id, "manual");
        assert_eq!(skipped, vec!["docs/large.md"]);
        let mut s = store(&p).unwrap();
        let d = "conformance".parse().unwrap();
        let one =
            crate::knowledge_index::build(&mut s, &d, "manual", &docs, &spec["chunking"], 1, None)
                .unwrap();
        assert_eq!(one["chunks"], 3);
        let two =
            crate::knowledge_index::build(&mut s, &d, "manual", &docs, &spec["chunking"], 2, None)
                .unwrap();
        assert_eq!(one["index_id"], two["index_id"]);
        assert_eq!(
            crate::knowledge_index::selected(&s, &d, "manual", &spec).unwrap(),
            1
        );
        let paragraphs = json!({"strategy":"paragraphs","max_lines":4,"overlap_lines":0});
        assert_eq!(
            crate::knowledge_index::build(&mut s, &d, "manual", &docs, &paragraphs, 3, None)
                .unwrap()["chunks"],
            3
        );
        let hits = crate::knowledge_index::search(&s, &d, 1, "Alpha", 5, 100).unwrap();
        assert_eq!(hits[0]["location"]["line_start"], 1);
        assert_eq!(hits[0]["location"]["line_end"], 3);
        assert!(hits[0]["score"].as_i64().unwrap() > 0);
        drop(s);
        std::fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn default_metrics_contracts() {
        assert_eq!(
            plugness_ir::canonical::to_vec(&crate::watch::catalog()).unwrap(),
            include_bytes!("../../../conformance/core/metrics/catalog.json")
        );
        let p = root("metrics");
        let rows = metrics(&p);
        assert_eq!(rows.len(), 5);
        assert!(rows.iter().all(|r| r["result"] == "pass"), "{rows:?}");
        std::fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn metrics_cap_retention_and_observation_checkpoint_are_atomic() {
        let p = root("cap");
        let d = "conformance".parse().unwrap();
        let mut s = store(&p).unwrap();
        s.connection.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<100000) INSERT INTO metrics_buffer(domain,metric_id,name,unit,value,labels,observed,exported) SELECT 'conformance',i,'plugness.cost','micro_usd',1,'{\"domain\":\"conformance\",\"blueprint\":\"worker\",\"session\":\"s1\"}',1,0 FROM n;").unwrap();
        crate::watch::emit(&mut s, &d, &[sample()], 2).unwrap();
        assert_eq!(
            s.connection
                .query_row("SELECT COUNT(*) FROM metrics_buffer", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            100000
        );
        assert_eq!(
            s.connection
                .query_row(
                    "SELECT value FROM watch_bookkeeping WHERE key='dropped'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
        s.connection
            .execute("UPDATE metrics_buffer SET exported=1 WHERE metric_id=2", [])
            .unwrap();
        crate::watch::emit(&mut s, &d, &[], 3600002).unwrap();
        assert_eq!(
            s.connection
                .query_row(
                    "SELECT COUNT(*) FROM metrics_buffer WHERE metric_id=2",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
        crate::watch::emit(&mut s, &d, &[], 86400002).unwrap();
        assert_eq!(
            s.connection
                .query_row("SELECT COUNT(*) FROM metrics_buffer", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        let mut next = sample();
        next["time"] = json!(86400003);
        crate::watch::emit(&mut s, &d, &[next], 86400003).unwrap();
        assert_eq!(
            s.connection
                .query_row("SELECT metric_id FROM metrics_buffer", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            100002
        );
        drop(s);
        std::fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn committed_decision_collection_rolls_back_with_checkpoint_and_never_duplicates() {
        let p = root("checkpoint");
        let d = "conformance".parse().unwrap();
        let mut s = store(&p).unwrap();
        s.append_masked_event(
            &d,
            &plugness_ir::trail_record::Event {
                kind: "decision".into(),
                time: 1,
                session: Some("s1".into()),
                task: None,
                attempt: None,
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"decision":"allow"}),
            },
        )
        .unwrap();
        s.connection.execute_batch("CREATE TRIGGER reject_watch_checkpoint BEFORE INSERT ON watch_bookkeeping WHEN NEW.key='trail_seq' BEGIN SELECT RAISE(ABORT,'fault'); END;").unwrap();
        assert!(crate::watch::collect(&p, &mut s, &d, 2).is_err());
        assert_eq!(
            s.connection
                .query_row("SELECT COUNT(*) FROM metrics_buffer", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        s.connection
            .execute_batch("DROP TRIGGER reject_watch_checkpoint")
            .unwrap();
        crate::watch::collect(&p, &mut s, &d, 3).unwrap();
        crate::watch::collect(&p, &mut s, &d, 4).unwrap();
        assert_eq!(
            s.connection
                .query_row(
                    "SELECT SUM(value) FROM metrics_buffer WHERE name='plugness.decision.count'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
        drop(s);
        std::fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn both_adapters_reopen_durable_data() {
        for name in ["IndexStore", "MetricsSink"] {
            let p = root(name);
            assert!(restart(&p, name));
            std::fs::remove_dir_all(p).unwrap();
        }
    }
    #[test]
    fn atomic_index_failure_preserves_current_and_versions() {
        let p = root("atomic");
        let mut s = store(&p).unwrap();
        let d = "conformance".parse().unwrap();
        let doc = crate::knowledge_index::Document {
            source_id: "docs".into(),
            file: "a.txt".into(),
            content: "one\ntwo\nthree".into(),
        };
        let first = crate::knowledge_index::build(
            &mut s,
            &d,
            "docs",
            std::slice::from_ref(&doc),
            &json!({}),
            1,
            None,
        )
        .unwrap();
        s.connection.execute_batch("CREATE TRIGGER reject_index_audit BEFORE INSERT ON trail WHEN NEW.type='index_build' BEGIN SELECT RAISE(ABORT,'fault'); END;").unwrap();
        assert!(
            crate::knowledge_index::build(&mut s, &d, "docs", &[doc], &json!({}), 2, None).is_err()
        );
        assert_eq!(crate::knowledge_index::current(&s, &d, "docs").unwrap(), 1);
        assert_eq!(first["index_version"], "1");
        assert_eq!(
            s.connection
                .query_row("SELECT COUNT(*) FROM knowledge_versions", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        drop(s);
        std::fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn alarm_transition_only_and_next_cycle_threshold() {
        let p = root("alarms");
        let mut s = store(&p).unwrap();
        let d = "conformance".parse().unwrap();
        let latency: Vec<Value> = (1..=20)
            .map(|n| {
                let mut p = sample();
                p["name"] = json!("plugness.decision.latency");
                p["unit"] = json!("us");
                p["value"] = json!(n * 1000);
                p
            })
            .collect();
        crate::watch::emit(&mut s, &d, &latency, 1).unwrap();
        let mut p95 = Vec::new();
        crate::watch::evaluate(&mut s, &d, &[json!({"id":"latency-p95","metric":"decision_latency_ms","op":"gt","threshold":18,"window":"5m"})], 1, |n| { p95.push(n.clone()); true }).unwrap();
        assert_eq!(p95[0]["value"], 19);
        let outcomes: Vec<Value> = ["done", "failed", "cancelled"]
            .into_iter()
            .map(|outcome| {
                let mut p = sample();
                p["name"] = json!("plugness.task.count");
                p["unit"] = json!("{task}");
                p["value"] = json!(1);
                p["labels"]["outcome"] = json!(outcome);
                p
            })
            .collect();
        crate::watch::emit(&mut s, &d, &outcomes, 1).unwrap();
        let mut ratios = Vec::new();
        crate::watch::evaluate(&mut s, &d, &[json!({"id":"success-window","metric":"task_success_permille","op":"lt","threshold":600,"window":"5m"})], 1, |n| { ratios.push(n.clone()); true }).unwrap();
        assert_eq!(ratios[0]["value"], 500);
        let mut sample = sample();
        sample["value"] = json!(7);
        crate::watch::emit(&mut s, &d, &[sample], 1).unwrap();
        let mut alarm = json!({"id":"cost-high","metric":"plugness.cost","op":"gt","threshold":10,"window":"5m"});
        let mut notifications = vec![];
        crate::watch::evaluate(&mut s, &d, &[alarm.clone()], 1, |n| {
            notifications.push(n.clone());
            true
        })
        .unwrap();
        alarm["threshold"] = json!(5);
        crate::watch::evaluate(&mut s, &d, &[alarm.clone()], 2, |n| {
            notifications.push(n.clone());
            true
        })
        .unwrap();
        assert!(notifications.is_empty());
        crate::watch::evaluate(&mut s, &d, &[alarm.clone()], 60001, |n| {
            notifications.push(n.clone());
            true
        })
        .unwrap();
        crate::watch::evaluate(&mut s, &d, &[alarm.clone()], 120001, |n| {
            notifications.push(n.clone());
            true
        })
        .unwrap();
        alarm["threshold"] = json!(10);
        crate::watch::evaluate(&mut s, &d, &[alarm], 180001, |n| {
            notifications.push(n.clone());
            true
        })
        .unwrap();
        assert_eq!(notifications.len(), 2);
        assert_eq!(notifications[0]["state"], "firing");
        assert_eq!(notifications[1]["state"], "ok");
        assert_eq!(
            s.connection
                .query_row("SELECT COUNT(*) FROM trail WHERE type='alarm'", [], |r| r
                    .get::<_, i64>(
                    0
                ))
                .unwrap(),
            4
        );
        drop(s);
        std::fs::remove_dir_all(p).unwrap();
    }
}
