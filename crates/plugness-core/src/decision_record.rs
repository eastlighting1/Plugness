//! RT-DEC-17 commit-before-return boundary for a prepared final decision.
//! Snapshot/evidence resolution and approval execution belong to the caller.
use crate::{sqlite_store::Store, trail_store::PayloadStorage};
use plugness_ir::{
    canonical,
    decision::{Decision, Level},
    trail_mask::Secret,
    trail_record::Event,
};
use plugness_types::{DomainId, Sha256};
use serde_json::{Value, json};

#[derive(Clone)]
pub struct Context {
    pub domain: DomainId,
    pub session: String,
    pub task: Option<String>,
    pub attempt: Option<String>,
    pub role: String,
    pub host: String,
    pub phase: String,
    pub tool: String,
    pub tool_input: Value,
    pub snapshot_id: Sha256,
    /// Extension answers already normalized by the execution facade.
    pub extension_results: Value,
}
pub struct RecordedDecision {
    pub decision: Decision,
    pub seq: Option<u64>,
    pub diagnostic: Option<&'static str>,
}

/// Only final decisions enter this boundary. Callers select the pinned Project
/// retention mode; Redacted prepares a metadata summary before persistence.
/// No approval or tool execution is initiated here.
pub fn commit(
    store: &mut Store,
    context: &Context,
    decision: Decision,
    secrets: &[Secret],
    mode: PayloadStorage,
) -> RecordedDecision {
    commit_with_replay(store, context, decision, secrets, mode, None)
}
pub(crate) fn commit_with_replay(
    store: &mut Store,
    context: &Context,
    mut decision: Decision,
    secrets: &[Secret],
    mode: PayloadStorage,
    replay: Option<Value>,
) -> RecordedDecision {
    let result = (|| {
        if context.session.is_empty()
            || context.role.is_empty()
            || context.tool.is_empty()
            || !matches!(context.host.as_str(), "claude" | "codex")
            || context.phase.is_empty()
            || !context.extension_results.is_array()
        {
            return Err(());
        }
        let digest = canonical::hash(&context.tool_input).map_err(|_| ())?;
        let mut payload = json!({"domain":context.domain.as_str(),"session":context.session,
            "role":context.role,"host":context.host,"phase":context.phase,"tool":context.tool,
            "input_digest":digest,"snapshot_id":format!("sha256:{}",context.snapshot_id.as_str()),
            "live_revision":decision.live_revision,"stages":decision.stages,"rule_id":decision.rule_id,
            "extension_results":context.extension_results,"decision":decision.decision.as_str(),
            "reason":decision.reason,"time":decision.time,"tool_input":context.tool_input});
        if let Some(replay) = replay {
            payload["replay_context"] = replay;
        }
        if let Some(construct) = decision
            .stages
            .iter()
            .find_map(|stage| stage.get("construct"))
        {
            payload["construct"] = construct.clone();
        }
        let mode = if matches!(mode, PayloadStorage::Redacted) {
            // Preserve audit identity and the original input digest, never raw
            // host input, extension responses, or replay inputs in default mode.
            payload.as_object_mut().unwrap().remove("tool_input");
            payload.as_object_mut().unwrap().remove("replay_context");
            payload["extension_results"] = Value::Array(context.extension_results.as_array().unwrap().iter().map(|result|Ok(json!({"name":result["name"],"decision":result["decision"],"result_digest":canonical::hash(result).map_err(|_|())?,"redacted":true}))).collect::<Result<Vec<_>,()>>()?);
            payload.as_object_mut().unwrap().remove("construct");
            payload["stages"] = Value::Array(decision.stages.iter().map(|stage| json!({"stage":stage["stage"],"result":stage["result"]})).collect());
            payload["input_summary"] = json!({"redacted":true});
            PayloadStorage::Full
        } else { mode };
        let event = Event {
            kind: "decision".into(),
            time: decision.time,
            session: Some(context.session.clone()),
            task: context.task.clone(),
            attempt: context.attempt.clone(),
            actor: "plugness".into(),
            live_revision: decision.live_revision,
            payload,
        };
        store
            .append_event_with_secrets(&context.domain, event, secrets, mode)
            .map_err(|_| ())
            .and_then(|record| {
                crate::failpoints::hit("FP-DEC-RECORDED").map_err(|_| ())?;
                Ok(record)
            })
    })();
    match result {
        Ok(record) => RecordedDecision {
            decision,
            seq: record["seq"].as_u64(),
            diagnostic: None,
        },
        Err(()) => {
            decision.decision = Level::Deny;
            decision.reason = "trail_write_failed".into();
            decision.rule_id = None;
            RecordedDecision {
                decision,
                seq: None,
                diagnostic: Some("PLG-9005"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sqlite_store::Options, trail_store::Query};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-decision-record-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn context() -> Context {
        Context {
            domain: "default".parse().unwrap(),
            session: "session1".into(),
            task: None,
            attempt: None,
            role: "coder".into(),
            host: "codex".into(),
            phase: "pre_tool".into(),
            tool: "Read".into(),
            tool_input: json!({"token":"secret-value"}),
            snapshot_id: "a".repeat(64).parse().unwrap(),
            extension_results: json!([]),
        }
    }
    fn decision(level: Level) -> Decision {
        Decision {
            decision: level,
            reason: "rule:policy/read".into(),
            rule_id: Some("policy/read".into()),
            live_revision: 2,
            stages: vec![json!({"stage":5,"result":level.as_str(),"reason":"rule:policy/read"})],
            time: 42,
        }
    }
    #[test]
    fn thousand_decisions_commit_exactly_thousand_sqlite_transactions() {
        // verifies: VT-PRF-10, NFR-PERF-06
        // Observe SQLite itself, after schema setup.
        assert_eq!(
            rusqlite::version(),
            "3.54.1",
            "audited bundled SQLite backport"
        );
        let root = Root::new();
        let context = context();
        let mut store = Store::open(&root.0, &context.domain, Options::default()).unwrap();
        let count = std::sync::Arc::new(AtomicU64::new(0));
        let observed = count.clone();
        store.connection.commit_hook(Some(move || {
            observed.fetch_add(1, Ordering::SeqCst);
            false
        }));
        for index in 0..1000 {
            let returned = commit(
                &mut store,
                &context,
                decision(Level::Allow),
                &[],
                PayloadStorage::Full,
            );
            assert_eq!(returned.seq, Some(index + 1));
            assert_eq!(returned.decision.decision, Level::Allow);
            assert_eq!(count.load(Ordering::SeqCst), index + 1);
        }
        assert_eq!(count.load(Ordering::SeqCst), 1000);
        assert_eq!(
            store.verify_trail(&context.domain, 1000, None).unwrap(),
            1000
        );
    }
    #[test]
    fn all_final_levels_are_committed_and_masked_before_return() {
        let root = Root::new();
        let context = context();
        let mut store = Store::open(&root.0, &context.domain, Options::default()).unwrap();
        let secrets = [Secret {
            name: "api".into(),
            value: "secret-value".into(),
        }];
        for (index, level) in [Level::Allow, Level::Ask, Level::Deny]
            .into_iter()
            .enumerate()
        {
            let mut prepared = decision(level);
            prepared.stages[0]["construct"] = json!("command_substitution");
            let returned = commit(
                &mut store,
                &context,
                prepared,
                &secrets,
                PayloadStorage::Full,
            );
            assert_eq!(returned.seq, Some(index as u64 + 1));
            assert_eq!(returned.decision.decision, level);
            assert!(returned.diagnostic.is_none());
            // Independent connection sees the committed record before caller proceeds.
            let mut reader =
                Store::open_readonly(&root.0, &context.domain, Options::default()).unwrap();
            let page = reader
                .query_trail(
                    &context.domain,
                    &Query {
                        from_seq: index as u64 + 1,
                        ..Query::default()
                    },
                )
                .unwrap();
            assert_eq!(page.records.len(), 1);
            assert_eq!(
                page.records[0]["payload"]["tool_input"]["token"],
                "[REDACTED:secret://api]"
            );
            assert_eq!(
                page.records[0]["payload"]["input_digest"],
                canonical::hash(&context.tool_input).unwrap()
            );
            assert_eq!(page.records[0]["time"], 42);
            assert_eq!(
                page.records[0]["payload"]["construct"],
                "command_substitution"
            );
        }
        assert_eq!(store.verify_trail(&context.domain, 10, None).unwrap(), 3);
    }
    #[test]
    fn redacted_decision_preserves_metadata_without_input_or_replay_bodies() {
        let root = Root::new();
        let mut context = context();
        context.tool_input = json!({"personal":"private@example.invalid","token":"secret-value"});
        context.extension_results = json!([{"raw":"private@example.invalid"}]);
        let mut value = decision(Level::Allow);
        value.stages.push(json!({"stage":6,"result":"allow","details":"private@example.invalid"}));
        let mut store = Store::open(&root.0, &context.domain, Options::default()).unwrap();
        let result = commit_with_replay(&mut store, &context, value, &[Secret{name:"api".into(),value:"secret-value".into()}], PayloadStorage::Redacted, Some(json!({"input":"private@example.invalid"})));
        assert_eq!(result.seq, Some(1));
        let rows = store.query_trail(&context.domain, &Query::default()).unwrap().records;
        let payload = &rows[0]["payload"];
        assert_eq!(payload["domain"],"default");
        assert_eq!(payload["rule_id"],"policy/read");
        assert_eq!(payload["input_digest"],canonical::hash(&context.tool_input).unwrap());
        assert_eq!(payload["input_summary"]["redacted"],true);
        for key in ["tool_input","replay_context"] { assert!(payload.get(key).is_none()); }
        assert_eq!(payload["extension_results"][0]["redacted"],true);
        let serialized = rows[0].to_string();
        assert!(!serialized.contains("private@example.invalid"));
        assert!(!serialized.contains("secret-value"));
        assert_eq!(store.verify_trail(&context.domain,10,None).unwrap(),1);
    }
    #[test]
    fn write_or_masking_failure_returns_deny_and_consumes_no_sequence() {
        let root = Root::new();
        let context = context();
        let mut writer = Store::open(&root.0, &context.domain, Options::default()).unwrap();
        let mut reader =
            Store::open_readonly(&root.0, &context.domain, Options::default()).unwrap();
        for level in [Level::Allow, Level::Ask, Level::Deny] {
            let result = commit(
                &mut reader,
                &context,
                decision(level),
                &[],
                PayloadStorage::Full,
            );
            assert_eq!(result.decision.decision, Level::Deny);
            assert_eq!(result.decision.reason, "trail_write_failed");
            assert!(result.seq.is_none());
            assert_eq!(result.diagnostic, Some("PLG-9005"));
        }
        let bad_secrets = [Secret {
            name: "api".into(),
            value: String::new(),
        }];
        assert!(
            commit(
                &mut writer,
                &context,
                decision(Level::Allow),
                &bad_secrets,
                PayloadStorage::Full
            )
            .seq
            .is_none()
        );
        assert_eq!(writer.verify_trail(&context.domain, 10, None).unwrap(), 0);
        let result = commit(
            &mut writer,
            &context,
            decision(Level::Allow),
            &[],
            PayloadStorage::HashOnly,
        );
        assert_eq!(result.seq, Some(1));
        let page = reader
            .query_trail(&context.domain, &Query::default())
            .unwrap();
        assert!(page.records[0]["payload"].is_null());
    }
}
