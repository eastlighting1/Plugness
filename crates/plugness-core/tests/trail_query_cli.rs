use plugness_core::{
    sqlite_store::{Options, PATH, Store},
    trail_store::PayloadStorage,
};
use plugness_ir::trail_record::Event;
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn executable_queries_filtered_pages_domain_precedence_and_hash_only_records() {
    let root =
        Root(std::env::temp_dir().join(format!("plugness-trail-query-cli-{}", std::process::id())));
    fs::create_dir(&root.0).unwrap();
    let run = |args: &[&str], env_domain: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_plugness"));
        command
            .arg("--root")
            .arg(&root.0)
            .args(["trail", "query", "--json"])
            .args(args)
            .env_remove("PLUGNESS_ROOT")
            .env_remove("PLUGNESS_DOMAIN");
        if let Some(domain) = env_domain {
            command.env("PLUGNESS_DOMAIN", domain);
        }
        let result = command.output().unwrap();
        let value: Value = serde_json::from_slice(&result.stdout)
            .unwrap_or_else(|error| panic!("{error}: {:?}", result));
        (result.status.code().unwrap(), value)
    };
    assert_eq!(run(&[], None).0, 2);
    assert_eq!(run(&["--domain", "a"], None).0, 1);
    for flags in [
        vec!["--limit", "0"],
        vec!["--limit", "1001"],
        vec!["--from-seq", "0"],
        vec!["--type", "unknown"],
        vec!["--attempt", "attempt-one"],
        vec!["--head", "invalid"],
    ] {
        assert_eq!(run(&flags, Some("a")).0, 2, "{flags:?}");
    }
    assert!(!root.0.join(".plugness").exists());
    let a = "a".parse().unwrap();
    let b = "b".parse().unwrap();
    {
        let mut store = Store::open(&root.0, &a, Options::default()).unwrap();
        for (kind, session, task, mode) in [
            ("control", "session-one", "task-one", PayloadStorage::Full),
            ("decision", "session-one", "task-two", PayloadStorage::Full),
            (
                "control",
                "session-two",
                "task-one",
                PayloadStorage::HashOnly,
            ),
        ] {
            let event = Event {
                kind: kind.into(),
                time: 10,
                session: Some(session.into()),
                task: Some(task.into()),
                attempt: Some("attempt-one".into()),
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"fixture":kind}),
            };
            store
                .append_event_with_secrets(&a, event, &[], mode)
                .unwrap();
        }
        let mut other = Store::open(&root.0, &b, Options::default()).unwrap();
        other
            .append_masked_event(
                &b,
                &Event {
                    kind: "control".into(),
                    time: 10,
                    session: None,
                    task: None,
                    attempt: None,
                    actor: "operator".into(),
                    live_revision: 0,
                    payload: json!({"other_domain":true}),
                },
            )
            .unwrap();
    }
    let bytes = fs::read(root.0.join(PATH)).unwrap();
    let (exit, first) = run(&["--domain", "a", "--limit", "2"], Some("b"));
    assert_eq!(exit, 0, "{first}");
    assert_eq!(first["data"]["complete"], false);
    assert_eq!(first["data"]["records"].as_array().unwrap().len(), 2);
    assert_eq!(first["data"]["records"][0]["domain"], "a");
    assert_eq!(first["data"]["records"][0]["seq"], 1);
    assert_eq!(first["data"]["records"][1]["seq"], 2);
    let (_, last) = run(&["--domain", "a", "--from-seq", "3", "--limit", "1"], None);
    assert_eq!(last["data"]["complete"], true);
    assert_eq!(last["data"]["records"][0]["seq"], 3);
    assert!(last["data"]["records"][0]["payload"].is_null());
    assert!(last["data"]["records"][0]["payload_digest"].is_string());
    let (_, filtered) = run(
        &[
            "--type",
            "control",
            "--task",
            "task-one",
            "--session",
            "session-two",
        ],
        Some("a"),
    );
    assert_eq!(filtered["data"]["records"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["data"]["records"][0]["seq"], 3);
    assert_eq!(filtered["data"]["complete"], true);
    let (_, exact) = run(
        &["--domain", "a", "--type", "control", "--limit", "2"],
        None,
    );
    assert_eq!(exact["data"]["records"].as_array().unwrap().len(), 2);
    assert_eq!(exact["data"]["complete"], true);
    let (_, absent) = run(&["--domain", "a", "--from-seq", "4"], None);
    assert_eq!(absent["data"], json!({"records":[],"complete":true}));
    let (_, other) = run(&[], Some("b"));
    assert_eq!(other["data"]["records"].as_array().unwrap().len(), 1);
    assert_eq!(other["data"]["records"][0]["domain"], "b");
    assert_eq!(fs::read(root.0.join(PATH)).unwrap(), bytes);
}
