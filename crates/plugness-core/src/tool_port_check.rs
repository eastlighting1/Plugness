//! DR-TPT-02/08 compare observed host inventory and audit a mismatch.
use crate::sqlite_store::Store;
use plugness_ir::{
    canonical,
    tool_port::{Comparison, Port},
    trail_record::Event,
};
use plugness_types::DomainId;
use serde_json::json;

#[derive(Debug)]
pub struct Check {
    pub comparison: Comparison,
    pub audit_seq: Option<u64>,
    pub audit_failed: bool,
}
/// The caller supplies actually observed loaded tools. Equal declared fixtures
/// do not prove host enforcement. A mismatch never becomes success if audit fails.
pub fn check_loaded(
    store: &mut Store,
    domain: &DomainId,
    session: &str,
    port: &Port,
    loaded: &[String],
    clock: i64,
    live_revision: u64,
) -> Result<Check, &'static str> {
    store.check_domain(domain).map_err(|_| "wrong_domain")?;
    if session.is_empty() || session.chars().any(char::is_control) {
        return Err("invalid_session");
    }
    let comparison = port.compare_loaded(loaded)?;
    if comparison.ok {
        return Ok(Check {
            comparison,
            audit_seq: None,
            audit_failed: false,
        });
    }
    let summary = comparison.to_value();
    let digest = canonical::hash(&summary).map_err(|_| "invalid_tool_comparison")?;
    let event = Event {
        kind: "host_event".into(),
        time: clock,
        session: Some(session.into()),
        task: None,
        attempt: None,
        actor: "host".into(),
        live_revision,
        payload: json!({"event":"tool_mismatch","summary":summary,"payload_digest":digest,"post_hoc":true}),
    };
    match store.append_masked_event(domain, &event) {
        Ok(record) => Ok(Check {
            comparison,
            audit_seq: record["seq"].as_u64(),
            audit_failed: false,
        }),
        Err(_) => Ok(Check {
            comparison,
            audit_seq: None,
            audit_failed: true,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sqlite_store::Options, trail_store::Query};
    use plugness_ir::tool_exposure::{Role, Session};
    use std::{fs, path::PathBuf};
    struct Root(PathBuf);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn mismatch_is_audited_and_remains_failure_when_database_cannot_write() {
        let root = Root(
            std::env::temp_dir().join(format!("plugness-tool-port-check-{}", std::process::id())),
        );
        fs::create_dir(&root.0).unwrap();
        let domain = "default".parse().unwrap();
        let port = Port::compile(
            &json!({}),
            &json!({"instructions":"test","tools":["Read"],"shield":[]}),
            Session {
                role: Role::Main,
                task_bound: false,
            },
        )
        .unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        let loaded: Vec<_> = port.tools().iter().cloned().collect();
        assert!(
            check_loaded(&mut store, &domain, "s", &port, &loaded, 1, 0)
                .unwrap()
                .comparison
                .ok
        );
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 0);
        let mut wrong = loaded.clone();
        wrong.retain(|name| name != "Read");
        wrong.push("Write".into());
        let report = check_loaded(&mut store, &domain, "s", &port, &wrong, 2, 0).unwrap();
        assert!(!report.comparison.ok);
        assert_eq!(report.audit_seq, Some(1));
        assert!(!report.audit_failed);
        let row = &store
            .query_trail(&domain, &Query::default())
            .unwrap()
            .records[0];
        assert_eq!(row["type"], "host_event");
        assert_eq!(row["payload"]["event"], "tool_mismatch");
        assert_eq!(row["payload"]["summary"]["missing"], json!(["Read"]));
        assert_eq!(row["payload"]["summary"]["unexpected"], json!(["Write"]));
        let mut reader = Store::open_readonly(&root.0, &domain, Options::default()).unwrap();
        let report = check_loaded(&mut reader, &domain, "s", &port, &wrong, 3, 0).unwrap();
        assert!(!report.comparison.ok);
        assert!(report.audit_failed);
        assert!(report.audit_seq.is_none());
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 1);
        assert!(
            check_loaded(
                &mut store,
                &"other".parse().unwrap(),
                "s",
                &port,
                &loaded,
                1,
                0
            )
            .is_err()
        );
    }
}
