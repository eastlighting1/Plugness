//! Handoff facts come from committed state, never from Agent completion claims.
use crate::{session_lifecycle::Running, session_volume::Handoff, sqlite_store::Store};
use plugness_types::DomainId;
use rusqlite::params;
use serde_json::Value;
pub struct Owned {
    attempt: String,
    version: u64,
    generated: String,
    goal: String,
    completed: Vec<String>,
    verification: Vec<String>,
    failed: Vec<String>,
    uncertain: Option<String>,
    next: Option<String>,
    keys: Vec<String>,
}
impl Owned {
    pub fn annotate(&mut self, notes: &Handoff<'_>) {
        self.uncertain = notes.uncertain.map(str::to_owned);
        self.next = notes.next.map(str::to_owned);
        if notes
            .idempotency_keys
            .iter()
            .any(|key| !self.keys.contains(key))
        {
            self.failed.push("Supplied external-action keys lack a committed receipt; investigate before repeating actions.".into());
        }
    }
    pub fn view(&self) -> Handoff<'_> {
        Handoff {
            attempt_id: &self.attempt,
            contract_version: self.version,
            generated: &self.generated,
            goal: &self.goal,
            completed: &self.completed,
            verification: &self.verification,
            failed: &self.failed,
            uncertain: self.uncertain.as_deref(),
            next: self.next.as_deref(),
            idempotency_keys: &self.keys,
        }
    }
}
struct Context<'a> {
    domain: &'a DomainId,
    task: &'a str,
    attempt: &'a str,
    session: &'a str,
    goal: &'a str,
    blueprint: &'a str,
    snapshot: &'a str,
}
pub fn derive(run: &Running, store: &mut Store, clock: i64) -> Result<Owned, &'static str> {
    derive_facts(
        store,
        &Context {
            domain: run.prepared.domain(),
            task: run.prepared.task_id(),
            attempt: &run.attempt,
            session: &run.session,
            goal: run.prepared.brief().values["goal"]
                .as_str()
                .ok_or("brief_goal")?,
            blueprint: run.prepared.blueprint().as_str(),
            snapshot: run.prepared.snapshot().as_str(),
        },
        clock,
    )
}
fn derive_facts(store: &mut Store, c: &Context<'_>, clock: i64) -> Result<Owned, &'static str> {
    store.check_domain(c.domain).map_err(|_| "wrong_domain")?;
    let tx = store.connection.transaction().map_err(|_| "handoff_read")?;
    let task = crate::session_store::read(&tx, c.domain, c.task).map_err(|_| "handoff_task")?;
    let mut completed = Vec::new();
    let mut statement=tx.prepare("SELECT name,version,checksum,location FROM artifact_index WHERE domain=?1 AND task_id=?2 ORDER BY created,name,version").map_err(|_|"handoff_artifacts")?;
    for row in statement
        .query_map(params![c.domain.as_str(), c.task], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })
        .map_err(|_| "handoff_artifacts")?
    {
        let (name, version, checksum, location) = row.map_err(|_| "handoff_artifacts")?;
        completed.push(format!("Stored {name} v{version}: {location} ({checksum})"));
    }
    drop(statement);
    let mut verification = Vec::new();
    let mut failed = Vec::new();
    // Display history may be bounded; ascending order lets the renderer remove
    // the oldest retained facts first. External-action keys are read separately.
    let mut statement=tx.prepare("SELECT type,payload FROM (SELECT seq,type,payload FROM trail WHERE domain=?1 AND task=?2 AND type IN ('check_result','state_transition') ORDER BY seq DESC LIMIT 1000) ORDER BY seq").map_err(|_|"handoff_history")?;
    for row in statement
        .query_map(params![c.domain.as_str(), c.task], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })
        .map_err(|_| "handoff_history")?
    {
        let (kind, payload) = row.map_err(|_| "handoff_history")?;
        let Some(payload) = payload else {
            continue;
        };
        let value: Value = serde_json::from_str(&payload).map_err(|_| "handoff_history_corrupt")?;
        match kind.as_str() {
            "check_result" => verification.push(format!(
                "Recorded Check: {}; artifact_version={}",
                value["result"].as_str().unwrap_or("unknown"),
                value["artifact_version"].as_str().unwrap_or("unknown")
            )),
            "state_transition" => {
                if value["to"] == "failed"
                    || value["reason"]
                        .as_str()
                        .is_some_and(|r| r.contains("fail") || r.contains("lost"))
                {
                    failed.push(format!(
                        "{}: {}",
                        value["to"].as_str().unwrap_or("unknown"),
                        value["reason"].as_str().unwrap_or("unknown")
                    ));
                }
            }
            _ => (),
        }
    }
    drop(statement);
    // Never apply a row limit to receipts. Null/redacted write history cannot
    // prove a complete key set, so it refuses instead of dropping unknown keys.
    let mut keys = std::collections::BTreeSet::new();
    let mut bytes = 0usize;
    let mut statement=tx.prepare("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND type IN ('write_intent','write_result') ORDER BY seq").map_err(|_|"handoff_writes")?;
    for row in statement
        .query_map(params![c.domain.as_str(), c.task], |r| {
            r.get::<_, Option<String>>(0)
        })
        .map_err(|_| "handoff_writes")?
    {
        let payload = row
            .map_err(|_| "handoff_writes")?
            .ok_or("handoff_write_history_redacted")?;
        let value: Value = serde_json::from_str(&payload).map_err(|_| "handoff_history_corrupt")?;
        if let Some(key) = value.get("idempotency_key") {
            let key = key
                .as_str()
                .filter(|k| !k.is_empty() && !k.chars().any(char::is_control))
                .ok_or("handoff_write_key_invalid")?;
            if !keys.contains(key) {
                bytes = bytes
                    .checked_add(key.len() + 1)
                    .ok_or("handoff_keys_too_large")?;
                if bytes > 32768 {
                    return Err("handoff_keys_too_large");
                }
                keys.insert(key.to_owned());
            }
        }
    }
    drop(statement);
    // Retain the current session's last committed checkpoint in the final
    // post-delivery handoff. Agent-supplied text is never a commit identifier.
    let mut statement=tx.prepare("SELECT payload FROM trail WHERE domain=?1 AND task=?2 AND session=?3 AND type='host_event' AND json_extract(payload,'$.event')='step_end' ORDER BY seq DESC LIMIT 1").map_err(|_|"handoff_checkpoint")?;
    let mut rows = statement
        .query(params![c.domain.as_str(), c.task, c.session])
        .map_err(|_| "handoff_checkpoint")?;
    if let Some(row) = rows.next().map_err(|_| "handoff_checkpoint")? {
        let payload: String = row.get(0).map_err(|_| "handoff_checkpoint")?;
        let value: Value = serde_json::from_str(&payload).map_err(|_| "handoff_history_corrupt")?;
        if let Some(commit) = value["checkpoint"]["commit"]
            .as_str()
            .or_else(|| value["commit"].as_str())
        {
            if !matches!(commit.len(), 40 | 64)
                || !commit
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err("handoff_checkpoint_invalid");
            }
            completed.insert(0, format!("commit {commit}"));
        } else if let Some(hash) = value["checkpoint"]["manifest_sha256"].as_str() {
            hash.parse::<plugness_types::Sha256>()
                .map_err(|_| "handoff_checkpoint_invalid")?;
            completed.insert(0, format!("manifest sha256:{hash}"));
        } else {
            failed.push(format!(
                "Checkpoint step {} was not committed",
                value["step"]
            ));
        }
    }
    drop(rows);
    drop(statement);
    let unresolved:u64=tx.query_row("SELECT count(*) FROM trail i WHERE i.domain=?1 AND i.task=?2 AND i.type='write_intent' AND NOT EXISTS(SELECT 1 FROM trail r WHERE r.domain=i.domain AND r.task=i.task AND r.type='write_result' AND json_extract(r.payload,'$.idempotency_key')=json_extract(i.payload,'$.idempotency_key'))",params![c.domain.as_str(),c.task],|r|r.get(0)).map_err(|_|"handoff_writes")?;
    tx.commit().map_err(|_| "handoff_read")?;
    if unresolved > 0 {
        failed.push(format!("{unresolved} external write intents have no committed result; do not repeat them without reconciliation"));
    }
    if verification.is_empty() {
        verification.push("No committed Output Check result yet".into());
    }
    if completed.is_empty() {
        completed.push("No delivered artifact has been committed yet".into());
    }
    let owned = Owned {
        attempt: c.attempt.into(),
        version: task.contract_version,
        generated: clock.to_string(),
        goal: format!(
            "{}\nImmutable Domain: {}; Blueprint: {}; Snapshot: {}",
            c.goal,
            c.domain.as_str(),
            c.blueprint,
            c.snapshot
        ),
        completed,
        verification,
        failed,
        uncertain: None,
        next: None,
        keys: keys.into_iter().collect(),
    };
    // Include headings/metadata in the hard bound; keys are never truncated.
    crate::session_volume::handoff(&owned.view()).map_err(|_| "handoff_keys_too_large")?;
    Ok(owned)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    struct Fixture {
        root: std::path::PathBuf,
        domain: DomainId,
        store: Store,
    }
    impl Fixture {
        fn new() -> Self {
            static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "plugness-handoff-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir(&root).unwrap();
            let root = root.canonicalize().unwrap();
            let domain = "default".parse().unwrap();
            let store = Store::open(&root, &domain, Default::default()).unwrap();
            store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task','worker','checking',0,0,'plugness')",[]).unwrap();
            Self {
                root,
                domain,
                store,
            }
        }
        fn append(&mut self, kind: &str, payload: Value) {
            self.store
                .append_masked_event(
                    &self.domain,
                    &plugness_ir::trail_record::Event {
                        kind: kind.into(),
                        time: 1,
                        session: Some("session".into()),
                        task: Some("task".into()),
                        attempt: Some("attempt".into()),
                        actor: "plugness".into(),
                        live_revision: 0,
                        payload,
                    },
                )
                .unwrap();
        }
        fn derive(&mut self) -> Result<Owned, &'static str> {
            derive_facts(
                &mut self.store,
                &Context {
                    domain: &self.domain,
                    task: "task",
                    attempt: "attempt",
                    session: "session",
                    goal: "durable goal",
                    blueprint: "worker",
                    snapshot: &"a".repeat(64),
                },
                2,
            )
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            assert_eq!(
                self.root.parent().unwrap(),
                std::env::temp_dir().canonicalize().unwrap()
            ); /* Store must close before filesystem removal. */
        }
    }
    #[test]
    fn old_receipts_survive_new_history_and_agent_claims_never_become_facts() {
        let mut f = Fixture::new();
        f.append("write_intent", json!({"idempotency_key":"old-key"}));
        f.append(
            "write_result",
            json!({"idempotency_key":"old-key","result":"committed"}),
        );
        for n in 0..1005 {
            f.append(
                "check_result",
                json!({"result":"fail","artifact_version":format!("v{n}")}),
            );
        }
        let commit = "c".repeat(40);
        f.append(
            "host_event",
            json!({"event":"step_end","step":1,"checkpoint":{"mode":"git","commit":commit}}),
        );
        let mut owned = f.derive().unwrap();
        let original = crate::session_volume::handoff(&owned.view()).unwrap();
        assert!(original.contains("old-key"));
        assert_eq!(original.matches("none submitted").count(), 2);
        assert!(original.contains(&format!(
            "## 2 Completed changes and result locations\ncommit {commit}"
        )));
        let fake = vec!["agent-invented-receipt".into()];
        let claims = vec!["Agent claims all checks passed".into()];
        owned.annotate(&Handoff {
            attempt_id: "foreign",
            contract_version: 99,
            generated: "unknown",
            goal: "invented goal",
            completed: &claims,
            verification: &claims,
            failed: &[],
            uncertain: Some("agent uncertainty"),
            next: None,
            idempotency_keys: &fake,
        });
        let view = owned.view();
        assert_eq!(view.idempotency_keys, &["old-key".to_owned()]);
        assert_eq!(view.attempt_id, "attempt");
        assert_eq!(view.contract_version, 1);
        assert!(
            !view
                .verification
                .iter()
                .any(|v| v.contains("all checks passed"))
        );
        assert_eq!(view.uncertain, Some("agent uncertainty"));
        assert_eq!(view.next, None);
        let final_text = crate::session_volume::handoff(&view).unwrap();
        assert!(final_text.contains(&format!("commit {commit}")));
        assert!(final_text.contains("Recorded Check: fail; artifact_version=v1004"));
        assert!(!final_text.contains("Agent claims"));
        f.append("host_event",json!({"event":"step_end","step":2,"checkpoint":{"mode":"copy","manifest_sha256":"d".repeat(64)}}));
        assert!(
            crate::session_volume::handoff(&f.derive().unwrap().view())
                .unwrap()
                .contains(&format!("manifest sha256:{}", "d".repeat(64)))
        );
        let root = f.root.clone();
        drop(f);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn keys_over_limit_and_redacted_receipts_fail_closed() {
        let mut f = Fixture::new();
        for n in 0..40 {
            f.append(
                "write_intent",
                json!({"idempotency_key":format!("key-{n}-{}","x".repeat(900))}),
            );
        }
        assert!(matches!(f.derive(), Err("handoff_keys_too_large")));
        let root = f.root.clone();
        drop(f);
        std::fs::remove_dir_all(root).unwrap();
        let mut f = Fixture::new();
        f.append(
            "write_intent",
            json!({"idempotency_key":"must-not-disappear"}),
        );
        f.store
            .redact_trail_payload(
                &f.domain,
                1,
                crate::trail_store::RedactionReason::UserRequest,
                2,
                0,
            )
            .unwrap();
        assert!(matches!(f.derive(), Err("handoff_write_history_redacted")));
        let root = f.root.clone();
        drop(f);
        std::fs::remove_dir_all(root).unwrap();
    }
}
