//! RT-TRL-02–07 record hashing and chain verification. Pure, no masking or I/O.
use crate::canonical;
use plugness_types::{DomainId, Sha256};
use serde_json::{Value, json};

const KINDS: [&str; 25] = [
    "session_start",
    "session_end",
    "decision",
    "shield",
    "check_result",
    "state_transition",
    "config_change",
    "config_applied",
    "approval_request",
    "approval_decision",
    "control",
    "delegation",
    "message",
    "acceptance",
    "write_intent",
    "write_result",
    "host_event",
    "redaction",
    "egress",
    "cache_hit",
    "usage_unknown",
    "unmanaged_session",
    "artifact",
    "index_build",
    "alarm",
];
const FIELDS: [&str; 14] = [
    "schema",
    "seq",
    "domain",
    "type",
    "time",
    "session",
    "task",
    "attempt",
    "actor",
    "live_revision",
    "payload",
    "payload_digest",
    "prev_hash",
    "hash",
];
pub fn valid_kind(kind: &str) -> bool {
    KINDS.contains(&kind)
}

#[derive(Debug, Clone)]
pub struct Event {
    pub kind: String,
    pub time: i64,
    pub session: Option<String>,
    pub task: Option<String>,
    pub attempt: Option<String>,
    pub actor: String,
    pub live_revision: u64,
    /// Already masked by the caller. This primitive does not discover secrets.
    pub payload: Value,
}
fn optional_id(value: &Value) -> bool {
    value.is_null()
        || value
            .as_str()
            .is_some_and(|text| !text.is_empty() && !text.chars().any(char::is_control))
}
fn digest(value: &Value) -> Result<String, &'static str> {
    canonical::hash(value).map_err(|_| "invalid_record")
}
fn record_hash(record: &Value) -> Result<String, &'static str> {
    let mut body = record.as_object().ok_or("invalid_record")?.clone();
    body.remove("payload");
    body.remove("hash");
    digest(&Value::Object(body))
}
fn hash_field(record: &Value, field: &str) -> Result<Sha256, &'static str> {
    record[field]
        .as_str()
        .ok_or("invalid_record")?
        .parse()
        .map_err(|_| "invalid_record")
}
fn shape(record: &Value) -> Result<(), &'static str> {
    let object = record.as_object().ok_or("invalid_record")?;
    if object.len() != FIELDS.len()
        || FIELDS.iter().any(|field| !object.contains_key(*field))
        || record["schema"].as_u64() != Some(1)
        || !record["seq"]
            .as_u64()
            .is_some_and(|seq| (1..=canonical::MAX_SAFE_INTEGER as u64).contains(&seq))
        || record["live_revision"]
            .as_u64()
            .is_none_or(|revision| revision > canonical::MAX_SAFE_INTEGER as u64)
        || !record["time"].as_i64().is_some_and(|time| {
            (-canonical::MAX_SAFE_INTEGER..=canonical::MAX_SAFE_INTEGER).contains(&time)
        })
        || record["domain"]
            .as_str()
            .is_none_or(|domain| domain.parse::<DomainId>().is_err())
        || !record["type"]
            .as_str()
            .is_some_and(|kind| KINDS.contains(&kind))
        || !record["actor"]
            .as_str()
            .is_some_and(|actor| ["agent", "operator", "plugness", "host"].contains(&actor))
        || !["session", "task", "attempt"]
            .iter()
            .all(|field| optional_id(&record[field]))
        || !(record["payload"].is_object() || record["payload"].is_null())
    {
        return Err("invalid_record");
    }
    for field in ["hash", "prev_hash", "payload_digest"] {
        hash_field(record, field)?;
    }
    canonical::to_vec(record).map_err(|_| "invalid_record")?;
    Ok(())
}
pub fn build(
    domain: &DomainId,
    seq: u64,
    previous: &Sha256,
    event: &Event,
) -> Result<Value, &'static str> {
    let mut record = json!({"schema":1,"seq":seq,"domain":domain.as_str(),"type":event.kind,
        "time":event.time,"session":event.session,"task":event.task,"attempt":event.attempt,
        "actor":event.actor,"live_revision":event.live_revision,"payload":event.payload,
        "payload_digest":digest(&event.payload)?,"prev_hash":previous.as_str(),"hash":"0".repeat(64)});
    shape(&record)?;
    record["hash"] = json!(record_hash(&record)?);
    verify_record(&record)?;
    Ok(record)
}
/// Verify one stored record. Null payloads retain their committed digest; the
/// body cannot be checked after retention or in hash_only mode.
pub fn verify_record(record: &Value) -> Result<(), &'static str> {
    shape(record)?;
    if record["seq"] == 1 && record["prev_hash"] != "0".repeat(64) {
        return Err("prev_mismatch");
    }
    if record_hash(record)? != record["hash"].as_str().unwrap() {
        return Err("hash_mismatch");
    }
    if !record["payload"].is_null()
        && digest(&record["payload"])? != record["payload_digest"].as_str().unwrap()
    {
        return Err("payload_mismatch");
    }
    Ok(())
}
/// Whole-Domain verification from genesis, not verification of an arbitrary
/// page. A retained redaction body must identify an existing earlier sequence.
pub fn verify_chain(
    domain: &DomainId,
    records: &[Value],
    expected_head: Option<&Sha256>,
) -> Result<(), &'static str> {
    verify_chain_detailed(domain, records, expected_head).map_err(|failure| failure.cause)
}

/// First failure while scanning from genesis. `checked` counts the valid prefix,
/// excluding a failing record. A pinned-head failure has checked the full chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerificationFailure {
    /// Expected sequence at a failing position (the first missing position for
    /// a gap). Head mismatches identify the last record, or None for empty chains.
    pub seq: Option<u64>,
    pub cause: &'static str,
    pub checked: u64,
}

/// Detailed RT-TRL-11 verification in input order. Alongside Annex E 9.5's
/// mismatch causes, malformed inputs may yield `invalid_record`,
/// `domain_mismatch`, or `redaction_target_invalid`. No payload is echoed.
pub fn verify_chain_detailed(
    domain: &DomainId,
    records: &[Value],
    expected_head: Option<&Sha256>,
) -> Result<(), VerificationFailure> {
    let mut previous = "0".repeat(64);
    for (index, record) in records.iter().enumerate() {
        let failure = |cause| VerificationFailure {
            seq: Some(index as u64 + 1),
            cause,
            checked: index as u64,
        };
        if record["domain"].as_str() != Some(domain.as_str()) {
            return Err(failure("domain_mismatch"));
        }
        if record["seq"].as_u64() != Some(index as u64 + 1) {
            return Err(failure("gap"));
        }
        if record["prev_hash"].as_str() != Some(previous.as_str()) {
            return Err(failure("prev_mismatch"));
        }
        verify_record(record).map_err(failure)?;
        if record["type"] == "redaction" && !record["payload"].is_null() {
            let target = record["payload"]["target_seq"]
                .as_u64()
                .ok_or_else(|| failure("redaction_target_invalid"))?;
            if target == 0 || target > index as u64 {
                return Err(failure("redaction_target_invalid"));
            }
        }
        previous = record["hash"].as_str().unwrap().into();
    }
    if expected_head.is_some_and(|expected| expected.as_str() != previous) {
        return Err(VerificationFailure {
            seq: records.last().and_then(|record| record["seq"].as_u64()),
            cause: "head_mismatch",
            checked: records.len() as u64,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event() -> Event {
        Event {
            kind: "decision".into(),
            time: 12,
            session: None,
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: json!({"masked":"ok"}),
        }
    }
    fn genesis() -> Sha256 {
        "0".repeat(64).parse().unwrap()
    }
    fn chain(domain: &DomainId) -> Vec<Value> {
        let mut records = Vec::new();
        let mut previous = genesis();
        for seq in 1..=3 {
            let value = build(domain, seq, &previous, &event()).unwrap();
            previous = value["hash"].as_str().unwrap().parse().unwrap();
            records.push(value);
        }
        records
    }
    #[test]
    fn detailed_verification_reports_first_failure_and_verified_prefix() {
        let domain = "a".parse().unwrap();
        for (field, replacement, cause) in [
            ("domain", json!("b"), "domain_mismatch"),
            ("seq", json!(3), "gap"),
            ("prev_hash", json!("0".repeat(64)), "prev_mismatch"),
            ("time", json!(13), "hash_mismatch"),
            ("payload", json!({"masked":"tampered"}), "payload_mismatch"),
            ("actor", json!("invalid"), "invalid_record"),
        ] {
            let mut records = chain(&domain);
            records[1][field] = replacement;
            // A later failure and a wrong external head must not hide the first.
            records[2]["payload"] = json!({"later":"tampered"});
            let failure = VerificationFailure {
                seq: Some(2),
                cause,
                checked: 1,
            };
            assert_eq!(
                verify_chain_detailed(&domain, &records, Some(&genesis())),
                Err(failure)
            );
            assert_eq!(verify_chain(&domain, &records, None), Err(cause));
        }
        let mut missing = chain(&domain);
        missing.remove(1);
        assert_eq!(
            verify_chain_detailed(&domain, &missing, None),
            Err(VerificationFailure {
                seq: Some(2),
                cause: "gap",
                checked: 1,
            })
        );
    }
    #[test]
    fn detailed_head_and_redaction_failures_have_exact_locations() {
        let domain = "a".parse().unwrap();
        let records = chain(&domain);
        let head = records[2]["hash"].as_str().unwrap().parse().unwrap();
        verify_chain_detailed(&domain, &records, Some(&head)).unwrap();
        assert_eq!(
            verify_chain_detailed(&domain, &records, Some(&genesis())),
            Err(VerificationFailure {
                seq: Some(3),
                cause: "head_mismatch",
                checked: 3,
            })
        );
        assert_eq!(
            verify_chain_detailed(&domain, &[], Some(&head)),
            Err(VerificationFailure {
                seq: None,
                cause: "head_mismatch",
                checked: 0,
            })
        );
        verify_chain_detailed(&domain, &[], Some(&genesis())).unwrap();
        for target in [json!(0), json!(2), json!(null)] {
            let first = records[0].clone();
            let previous = first["hash"].as_str().unwrap().parse().unwrap();
            let mut redaction = event();
            redaction.kind = "redaction".into();
            redaction.payload = json!({"target_seq":target});
            let second = build(&domain, 2, &previous, &redaction).unwrap();
            assert_eq!(
                verify_chain_detailed(&domain, &[first, second], None),
                Err(VerificationFailure {
                    seq: Some(2),
                    cause: "redaction_target_invalid",
                    checked: 1,
                })
            );
        }
    }
    #[test]
    fn deterministic_domain_bound_hash_uses_digest_not_payload_body() {
        let a: DomainId = "a".parse().unwrap();
        let b: DomainId = "b".parse().unwrap();
        let original = build(&a, 1, &genesis(), &event()).unwrap();
        assert_eq!(original, build(&a, 1, &genesis(), &event()).unwrap());
        assert_ne!(
            original["hash"],
            build(&b, 1, &genesis(), &event()).unwrap()["hash"]
        );
        assert_eq!(
            original["payload_digest"],
            canonical::hash(&event().payload).unwrap()
        );
        let mut retained = original.clone();
        retained["payload"] = Value::Null;
        verify_record(&retained).unwrap();
        assert_eq!(retained["hash"], original["hash"]);
        let mut tampered = original.clone();
        tampered["payload"]["masked"] = json!("changed");
        assert_eq!(verify_record(&tampered), Err("payload_mismatch"));
        tampered = original;
        tampered["time"] = json!(13);
        assert_eq!(verify_record(&tampered), Err("hash_mismatch"));
    }
    #[test]
    fn rejects_invalid_kind_actor_numbers_payload_and_genesis() {
        let domain = "a".parse().unwrap();
        for field in ["kind", "actor", "payload", "time", "revision", "session"] {
            let mut e = event();
            match field {
                "kind" => e.kind = "bad".into(),
                "actor" => e.actor = "bad".into(),
                "payload" => e.payload = json!([]),
                "time" => e.time = i64::MAX,
                "revision" => e.live_revision = u64::MAX,
                _ => e.session = Some("\n".into()),
            }
            assert!(build(&domain, 1, &genesis(), &e).is_err());
        }
        assert!(build(&domain, 0, &genesis(), &event()).is_err());
        assert!(build(&domain, 1, &"a".repeat(64).parse().unwrap(), &event()).is_err());
        let mut record = build(&domain, 1, &genesis(), &event()).unwrap();
        record["extra"] = json!(0);
        assert!(verify_record(&record).is_err());
    }
    #[test]
    fn verifies_contiguous_domain_chain_and_optional_expected_head() {
        let domain = "a".parse().unwrap();
        let first = build(&domain, 1, &genesis(), &event()).unwrap();
        let head: Sha256 = first["hash"].as_str().unwrap().parse().unwrap();
        let second = build(&domain, 2, &head, &event()).unwrap();
        let final_head = second["hash"].as_str().unwrap().parse().unwrap();
        let records = vec![first.clone(), second.clone()];
        verify_chain(&domain, &records, Some(&final_head)).unwrap();
        assert_eq!(
            verify_chain(&domain, &records, Some(&genesis())),
            Err("head_mismatch")
        );
        assert_eq!(verify_chain(&domain, &[second], None), Err("gap"));
        assert_eq!(
            verify_chain(&"b".parse().unwrap(), &[first], None),
            Err("domain_mismatch")
        );
        verify_chain(&domain, &[], Some(&genesis())).unwrap();
    }
    #[test]
    fn redaction_must_target_an_existing_earlier_sequence() {
        let domain = "a".parse().unwrap();
        let first = build(&domain, 1, &genesis(), &event()).unwrap();
        let mut redaction = event();
        redaction.kind = "redaction".into();
        redaction.payload = json!({"target_seq":1});
        let head = first["hash"].as_str().unwrap().parse().unwrap();
        let second = build(&domain, 2, &head, &redaction).unwrap();
        verify_chain(&domain, &[first.clone(), second], None).unwrap();
        redaction.payload = json!({"target_seq":2});
        let second = build(&domain, 2, &head, &redaction).unwrap();
        assert_eq!(
            verify_chain(&domain, &[first, second], None),
            Err("redaction_target_invalid")
        );
    }
}
