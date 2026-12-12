//! Test-only snapshot fixture for real Node/Python IPC transport validation.
//! It does not claim runtime host admission or use a vendor host.
use serde_json::json;
fn main() {
    let root = std::path::PathBuf::from(std::env::args_os().nth(1).expect("test project path"));
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let mut resources = vec![
        json!({"kind":"Project","name":"demo","spec":{"domains":[{"id":"d"}],"classes":{"standard":{"model":"fixture","max_turns":20}}}}),
    ];
    for (name, kind) in [("binding-rule", "rule"), ("binding-scanner", "scanner")] {
        let dir = root.join("plugness_ext").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("extension.yaml"),
            format!("test callback {name}\n"),
        )
        .unwrap();
        let mut resource = json!({"kind":"Extension","name":name,"spec":{"type":kind,"protocol":1,"run":["must-not-spawn-test-callback"],"timeout":"2s","mode":"command"}});
        let hash = plugness_core::extension_runtime::Declaration::load(&root, &resource)
            .unwrap()
            .hash;
        resource["spec"]["code_sha256"] = json!(hash);
        resources.push(resource);
    }
    let raw = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":resources});
    let ir =
        plugness_ir::document::normalize_direct_ir(&raw, &"binding-fixture.json".parse().unwrap())
            .unwrap();
    let artifacts = plugness_core::snapshot_publication::Artifacts::from_candidate(
        plugness_ir::snapshot::candidate(&ir.value).unwrap(),
        &Default::default(),
    )
    .unwrap();
    plugness_core::snapshot_publication::publish(&root, &artifacts).unwrap();
    let domain = "d".parse().unwrap();
    let mut store =
        plugness_core::sqlite_store::Store::open(&root, &domain, Default::default()).unwrap();
    let clock = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let mut sessions = json!({});
    for language in ["node", "python", "node-approval", "python-approval"] {
        let session = format!("binding-{language}-{clock}");
        let task = session.clone();
        let attempt = format!("attempt-{language}-{clock}");
        let blueprint = "binding".parse().unwrap();
        store
            .create_session_task(&domain, &task, &blueprint, clock)
            .unwrap();
        store
            .claim_session_task(
                &domain,
                &plugness_core::session_store::Claim {
                    task_id: &task,
                    owner: "fixture",
                    lease_id: &format!("lease-{language}-{clock}"),
                    clock: clock + 1,
                    lease_ms: 60000,
                    max_concurrent: 10,
                    budget_open: true,
                },
            )
            .unwrap();
        let hash = "a".repeat(64).parse().unwrap();
        store
            .start_session_attempt(
                &domain,
                &plugness_core::session_store::StartAttempt {
                    task_id: &task,
                    owner: "fixture",
                    attempt_id: &attempt,
                    session_id: &session,
                    host: "codex",
                    fingerprint: &hash,
                    clock: clock + 2,
                    host_pid: None,
                },
            )
            .unwrap();
        let mut requests = vec![];
        for (label, timeout) in [("throws", 600000), ("no-answer", 1)] {
            let digest: plugness_types::Sha256 =
                plugness_ir::canonical::sha256_hex(label.as_bytes())
                    .parse()
                    .unwrap();
            let event = plugness_ir::trail_record::Event {
                kind: "decision".into(),
                time: clock + 3,
                session: Some(session.clone()),
                task: Some(task.clone()),
                attempt: Some(attempt.clone()),
                actor: "plugness".into(),
                live_revision: 0,
                payload: json!({"decision":"ask","domain":"d","session":session,"role":"main","host":"codex","phase":"pre_tool","tool":"Read","input_digest":digest.as_str(),"snapshot_id":format!("sha256:{}",artifacts.digest().as_str()),"reason":label}),
            };
            let seq = store.append_masked_event(&domain, &event).unwrap()["seq"]
                .as_u64()
                .unwrap();
            let approval = store
                .create_ask_approval(
                    &domain,
                    &plugness_core::approval_store::CreateAsk {
                        decision_seq: seq,
                        session: &session.parse().unwrap(),
                        tool: "Read",
                        input_digest: &digest,
                        snapshot_id: artifacts.digest(),
                        summary: label,
                        clock: clock + 3,
                        timeout_ms: timeout,
                    },
                    &[],
                )
                .unwrap();
            requests.push(approval.approval_id);
        }
        if !language.ends_with("approval") {
            for event in [
                plugness_core::ledger_transition::Event::Cancel {
                    reason: "cancel_requested".into(),
                },
                plugness_core::ledger_transition::Event::HostTerminated {
                    max_attempts: 1,
                    not_before: clock + 4,
                },
            ] {
                store
                    .ledger_transition(
                        &domain,
                        &plugness_core::ledger_transition::TransitionRequest {
                            task_id: &task,
                            clock: clock + 4,
                            actor: plugness_core::ledger_transition::Actor::Core,
                            event,
                        },
                    )
                    .unwrap();
            }
        }
        sessions[language] = json!({"session":session,"requests":requests});
    }
    std::fs::write(
        root.join("binding-sessions.json"),
        serde_json::to_vec(&sessions).unwrap(),
    )
    .unwrap();
    println!("prepared test-only callback/session fixture");
}
