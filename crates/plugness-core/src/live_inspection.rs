//! Envelope/history inspection, not an effective or schema-validated Live view.
use crate::{live_capture::Capture, live_yaml};
use plugness_ir::{
    live_document::{Document, Scope},
    live_history::{History, Operation},
};
use plugness_types::{DomainId, Name};

pub struct Inspection {
    pub domain: Option<Document>,
    pub session: Option<Document>,
    pub revision: u64,
}
impl Inspection {
    /// Decode both scope controls from this same capture. Resource overrides and
    /// control authorization remain separate; class_pending must not be applied.
    pub fn controls(
        &self,
        start: &plugness_ir::live_control::Controls,
    ) -> Result<plugness_ir::live_control::EffectiveControls, Error> {
        use plugness_ir::live_control::{self, Controls};
        let decode = |document: &Document| {
            let controls = Controls::decode(&document.values)
                .map_err(|_| Error::Corrupt("invalid_controls"))?;
            let observed = live_control::effective(&Controls::default(), Some(&controls), None);
            if observed
                .steer
                .iter()
                .any(|directive| directive.rev > document.revision)
            {
                return Err(Error::Corrupt("directive_ahead_of_scope"));
            }
            Ok(controls)
        };
        let domain = self.domain.as_ref().map(decode).transpose()?;
        let session = self.session.as_ref().map(decode).transpose()?;
        Ok(live_control::effective(
            start,
            domain.as_ref(),
            session.as_ref(),
        ))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Corrupt(&'static str),
    /// A recovery coordinator must attempt RT-REC-08 before classifying corrupt.
    RecoveryRequired,
}
fn scope(
    bytes: Option<&[u8]>,
    expected: &Scope,
    history: &History,
) -> Result<Option<Document>, Error> {
    let latest = history.latest(expected);
    let Some(bytes) = bytes else {
        if latest.is_some_and(|entry| entry.op != Operation::RemoveScope) {
            return Err(Error::Corrupt("missing_scope"));
        }
        return Ok(None);
    };
    let value = live_yaml::decode(bytes).map_err(|_| Error::Corrupt("invalid_yaml"))?;
    let document = Document::parse(&value, expected).map_err(Error::Corrupt)?;
    if document.revision > history.revision() {
        return Err(Error::RecoveryRequired);
    }
    let latest = latest.ok_or(Error::Corrupt("scope_without_history"))?;
    if latest.op == Operation::RemoveScope
        || latest.rev != document.revision
        || latest.file_sha256 != document.sha256
    {
        return Err(Error::Corrupt("scope_history_mismatch"));
    }
    Ok(Some(document))
}
/// Checks captured bytes together; never substitutes defaults for corrupt data.
/// Values still require snapshot-bound Live Schema and approval validation.
pub fn inspect(capture: &Capture, domain: &DomainId, session: &Name) -> Result<Inspection, Error> {
    let history = History::parse(capture.history.as_deref().unwrap_or_default())
        .map_err(|_| Error::Corrupt("invalid_history"))?;
    let domain_scope = Scope {
        domain: domain.clone(),
        session: None,
    };
    let session_scope = Scope {
        domain: domain.clone(),
        session: Some(session.as_str().to_owned()),
    };
    let domain = scope(capture.domain.as_deref(), &domain_scope, &history)?;
    let session = scope(capture.session.as_deref(), &session_scope, &history)?;
    let revision = domain
        .as_ref()
        .map_or(0, |doc| doc.revision)
        .max(session.as_ref().map_or(0, |doc| doc.revision));
    Ok(Inspection {
        domain,
        session,
        revision,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::canonical;
    use serde_json::{Value, json};

    fn document(revision: u64, session: Option<&str>, values: Value) -> Value {
        json!({
            "plugness_live": 1,
            "scope": {"domain": "default", "session": session},
            "revision": revision,
            "sha256": canonical::hash(&values).unwrap(),
            "updated": 42,
            "values": values,
            "approvals": {}
        })
    }

    fn row(document: &Value, op: &str) -> Value {
        json!({
            "rev": document["revision"], "time": 42,
            "scope": document["scope"], "actor": "operator", "op": op,
            "keys": {}, "approval_id": null, "file_sha256": document["sha256"]
        })
    }

    fn history(rows: &[Value]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for row in rows {
            bytes.extend(canonical::to_vec(row).unwrap());
            bytes.push(b'\n');
        }
        bytes
    }

    fn run(capture: &Capture) -> Result<Inspection, Error> {
        inspect(
            capture,
            &"default".parse().unwrap(),
            &"session1".parse().unwrap(),
        )
    }

    #[test]
    fn captured_controls_preserve_domain_stop_and_validate_shadowed_values() {
        use plugness_ir::live_control::Controls;
        let pair = |values| {
            let domain = document(1, None, values);
            let session = document(
                2,
                Some("session1"),
                json!({"control.stop":false,"control.pause":false}),
            );
            run(&Capture {
                domain: Some(canonical::to_vec(&domain).unwrap()),
                session: Some(canonical::to_vec(&session).unwrap()),
                history: Some(history(&[row(&domain, "set"), row(&session, "set")])),
            })
            .unwrap()
        };
        assert!(
            pair(json!({"control.stop":true}))
                .controls(&Controls::default())
                .unwrap()
                .stop
        );
        assert_eq!(
            pair(json!({"control.pause":"invalid"}))
                .controls(&Controls::default())
                .unwrap_err(),
            Error::Corrupt("invalid_controls")
        );
        assert_eq!(
            pair(json!({"control.steer":[{"id":"steer-1","text":"next","rev":2}]}))
                .controls(&Controls::default())
                .unwrap_err(),
            Error::Corrupt("directive_ahead_of_scope")
        );
        let result = pair(json!({"control.steer":[{"id":"steer-1","text":"next","rev":1}]}))
            .controls(&Controls::default())
            .unwrap();
        assert_eq!(result.steer[0].text, "next");
    }

    #[test]
    fn absent_store_is_revision_zero_but_missing_live_scope_is_corrupt() {
        let mut capture = Capture {
            domain: None,
            session: None,
            history: None,
        };
        let inspected = run(&capture).unwrap();
        assert_eq!(inspected.revision, 0);
        assert!(inspected.domain.is_none() && inspected.session.is_none());
        let doc = document(1, None, json!({"control.pause": false}));
        capture.history = Some(history(&[row(&doc, "set")]));
        assert!(matches!(
            run(&capture),
            Err(Error::Corrupt("missing_scope"))
        ));
        capture.history = Some(history(&[row(&doc, "remove_scope")]));
        let inspected = run(&capture).unwrap();
        assert_eq!(inspected.revision, 0);
        assert!(inspected.domain.is_none());
    }

    #[test]
    fn canonical_json_envelopes_decode_as_yaml_and_match_each_scope_history() {
        let domain = document(1, None, json!({"control.pause": false}));
        let session = document(2, Some("session1"), json!({"control.stop": true}));
        let domain_bytes = canonical::to_vec(&domain).unwrap();
        assert_eq!(live_yaml::decode(&domain_bytes).unwrap(), domain);
        let capture = Capture {
            domain: Some(domain_bytes),
            session: Some(canonical::to_vec(&session).unwrap()),
            history: Some(history(&[row(&domain, "set"), row(&session, "set")])),
        };
        let inspected = run(&capture).unwrap();
        assert_eq!(inspected.revision, 2);
        assert_eq!(inspected.domain.unwrap().revision, 1);
        assert_eq!(
            inspected.session.unwrap().values["control.stop"],
            json!(true)
        );
    }

    #[test]
    fn ahead_requires_recovery_while_stale_or_mismatched_digests_are_corrupt() {
        let original = document(1, None, json!({"control.pause": false}));
        let current = document(2, None, json!({"control.pause": true}));
        let mut capture = Capture {
            domain: Some(canonical::to_vec(&current).unwrap()),
            session: None,
            history: Some(history(&[row(&original, "set")])),
        };
        assert!(matches!(run(&capture), Err(Error::RecoveryRequired)));

        capture.history = Some(history(&[row(&original, "set"), row(&current, "set")]));
        capture.domain = Some(canonical::to_vec(&original).unwrap());
        assert!(matches!(
            run(&capture),
            Err(Error::Corrupt("scope_history_mismatch"))
        ));

        // Internally valid envelope at the latest revision, but different from history.
        let different = document(2, None, json!({"control.pause": false}));
        capture.domain = Some(canonical::to_vec(&different).unwrap());
        assert!(matches!(
            run(&capture),
            Err(Error::Corrupt("scope_history_mismatch"))
        ));

        // A values mutation without its digest update fails envelope validation first.
        let mut damaged = current;
        damaged["values"]["control.pause"] = json!(false);
        capture.domain = Some(canonical::to_vec(&damaged).unwrap());
        assert!(matches!(
            run(&capture),
            Err(Error::Corrupt("live_digest_mismatch"))
        ));
    }
}
