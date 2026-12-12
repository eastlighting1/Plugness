use plugness_core::sqlite_store::{Options, PATH, Store};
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
fn executable_verifies_domains_pins_and_corruption_without_initializing_or_repairing() {
    let root =
        Root(std::env::temp_dir().join(format!("plugness-trail-cli-{}", std::process::id())));
    fs::create_dir(&root.0).unwrap();
    let run = |args: &[&str], env_domain: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_plugness"));
        command
            .arg("--root")
            .arg(&root.0)
            .args(["trail", "verify", "--json"])
            .args(args)
            .env_remove("PLUGNESS_ROOT")
            .env_remove("PLUGNESS_DOMAIN");
        if let Some(domain) = env_domain {
            command.env("PLUGNESS_DOMAIN", domain);
        }
        let result = command.output().unwrap();
        let value: Value = serde_json::from_slice(&result.stdout).unwrap();
        (result.status.code().unwrap(), value)
    };
    assert_eq!(run(&[], None).0, 1);
    assert!(!root.0.join(".plugness").exists());
    assert_eq!(run(&["--head", "invalid"], None).0, 2);
    assert_eq!(run(&["--expected-head", "invalid"], None).0, 2);
    let a = "a".parse().unwrap();
    let b = "b".parse().unwrap();
    let event = Event {
        kind: "control".into(),
        time: 1,
        session: None,
        task: None,
        attempt: None,
        actor: "operator".into(),
        live_revision: 0,
        payload: json!({"synthetic":true}),
    };
    let head;
    {
        let mut store = Store::open(&root.0, &a, Options::default()).unwrap();
        head = format!(
            "sha256:{}",
            store.append_masked_event(&a, &event).unwrap()["hash"]
                .as_str()
                .unwrap()
        );
        let mut second = Store::open(&root.0, &b, Options::default()).unwrap();
        second.append_masked_event(&b, &event).unwrap();
    }
    let bytes = fs::read(root.0.join(PATH)).unwrap();
    let (exit, result) = run(&[], None);
    assert_eq!(exit, 0, "{result}");
    assert_eq!(result["data"]["ok"], true);
    assert_eq!(result["data"]["domains"].as_array().unwrap().len(), 2);
    assert_eq!(result["data"]["domains"][0]["domain"], "a");
    assert_eq!(result["data"]["domains"][0]["head_hash"], head);
    assert_eq!(run(&["--domain", "a", "--head", &head], None).0, 0);
    assert_eq!(run(&["--domain", "a", "--head", &head], Some("b")).0, 0);
    assert_eq!(
        run(&[], Some("b")).1["data"]["domains"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let (exit, result) = run(&["--domain", "b", "--head", &head], None);
    assert_eq!(exit, 1);
    assert_eq!(result["data"]["domains"][0]["cause"], "head_mismatch");
    assert_eq!(result["data"]["domains"][0]["pinned_head_matches"], false);
    assert_eq!(fs::read(root.0.join(PATH)).unwrap(), bytes);
    {
        let db = rusqlite::Connection::open(root.0.join(PATH)).unwrap();
        db.execute_batch("DROP TRIGGER trail_no_update; UPDATE trail SET payload='{\"tampered\":true}' WHERE domain='a';").unwrap();
    }
    let damaged = fs::read(root.0.join(PATH)).unwrap();
    let (exit, result) = run(&[], None);
    assert_eq!(exit, 1);
    assert_eq!(result["data"]["domains"][0]["cause"], "payload_mismatch");
    assert_eq!(result["data"]["domains"][0]["first_mismatch_seq"], 1);
    assert_eq!(result["data"]["domains"][1]["cause"], Value::Null);
    assert_eq!(run(&["--domain", "b"], None).0, 0);
    assert_eq!(fs::read(root.0.join(PATH)).unwrap(), damaged);
}
