//! Domain-scoped atomic Trail persistence for caller-masked prepared events.
use crate::sqlite_store::{Error, Store};
use plugness_ir::{
    canonical,
    trail_record::{self, Event},
};
use plugness_types::{DomainId, Sha256};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
pub(crate) const COLUMNS: &str = "schema,domain,seq,type,time,session,task,attempt,actor,live_revision,payload,payload_digest,prev_hash,hash";
#[derive(Clone, Copy)]
pub enum RedactionReason {
    Retention,
    UserRequest,
}
#[derive(Clone, Copy)]
pub enum PayloadStorage {
    /// Decision metadata summary, prepared by decision_record before persistence.
    Redacted,
    Full,
    HashOnly,
}
pub(crate) fn retention_storage(project: &Value) -> Result<PayloadStorage, &'static str> {
    use plugness_ir::retention_policy::{Policy, PayloadMode};
    Ok(match Policy::from_spec(project)?.payload {
        PayloadMode::Full => PayloadStorage::Full,
        PayloadMode::Redacted => PayloadStorage::Redacted,
        PayloadMode::HashOnly => PayloadStorage::HashOnly,
    })
}
/// Prepare a host notification body according to pinned Project retention.
/// Redacted summaries retain method/event metadata and a canonical body digest,
/// never arbitrary host text. Secret masking still runs in the append boundary.
pub(crate) fn host_payload(mut metadata: Value, key: &str, body: &Value, mode: PayloadStorage) -> Result<(Value, PayloadStorage), &'static str> {
    let fields = metadata.as_object_mut().ok_or("invalid_host_event_metadata")?;
    if matches!(mode, PayloadStorage::Redacted) {
        fields.insert(format!("{key}_digest"), json!(canonical::hash(body).map_err(|_|"invalid_host_event_payload")?));
        fields.insert(format!("{key}_summary"), json!({"redacted":true}));
        Ok((metadata, PayloadStorage::Full))
    } else {
        fields.insert(key.into(), body.clone());
        Ok((metadata, mode))
    }
}
#[derive(Debug, Clone)]
pub struct Query {
    pub kind: Option<String>,
    pub session: Option<String>,
    pub task: Option<String>,
    pub attempt: Option<String>,
    /// Inclusive start sequence. Defaults to genesis.
    pub from_seq: u64,
    pub limit: u32,
}
impl Default for Query {
    fn default() -> Self {
        Self {
            kind: None,
            session: None,
            task: None,
            attempt: None,
            from_seq: 1,
            limit: 100,
        }
    }
}
impl Query {
    fn validate(&self) -> Result<(), Error> {
        if !(1..=1000).contains(&self.limit)
            || !(1..=plugness_ir::canonical::MAX_SAFE_INTEGER as u64).contains(&self.from_seq)
            || self
                .kind
                .as_deref()
                .is_some_and(|kind| !trail_record::valid_kind(kind))
            || [&self.session, &self.task, &self.attempt].iter().any(|id| {
                id.as_deref()
                    .is_some_and(|id| id.is_empty() || id.chars().any(char::is_control))
            })
        {
            return Err(Error::Trail("invalid query"));
        }
        Ok(())
    }
}
#[derive(Debug)]
pub struct QueryPage {
    pub records: Vec<Value>,
    pub complete: bool,
}
impl QueryPage {
    pub fn to_value(&self) -> Value {
        json!({"records":self.records,"complete":self.complete})
    }
}
/// Result of one committed bounded retention batch.
#[derive(Debug, PartialEq, Eq)]
pub struct RetentionBatch {
    pub redacted_sequences: Vec<u64>,
    /// More eligible bodies existed at this transaction's end.
    pub remaining: bool,
}
/// Annex E 9.5 report. `checked` counts the verified prefix, excluding a bad row.
#[derive(Debug, PartialEq, Eq)]
pub struct VerificationReport {
    pub ok: bool,
    pub checked: u64,
    pub first_mismatch_seq: Option<u64>,
    pub cause: Option<&'static str>,
    pub records: u64,
    pub head_hash: Option<Sha256>,
    pub pinned_head_matches: Option<bool>,
}
impl VerificationReport {
    pub fn to_value(&self) -> Value {
        json!({"ok":self.ok,"checked":self.checked,"first_mismatch_seq":self.first_mismatch_seq,"cause":self.cause})
    }
    fn failed(failure: trail_record::VerificationFailure) -> Self {
        Self {
            ok: false,
            checked: failure.checked,
            first_mismatch_seq: failure.seq,
            cause: Some(failure.cause),
            records: 0,
            head_hash: None,
            pinned_head_matches: None,
        }
    }
}
pub(crate) fn record(row: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let payload: Option<String> = row.get(10)?;
    let payload = payload
        .map(|text| {
            plugness_ir::document::parse_unique_json(text.as_bytes()).map_err(|_| {
                rusqlite::Error::FromSqlConversionFailure(
                    10,
                    rusqlite::types::Type::Text,
                    Box::new(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "invalid trail payload",
                    )),
                )
            })
        })
        .transpose()?
        .unwrap_or(Value::Null);
    Ok(
        json!({"schema":row.get::<_,i64>(0)?,"domain":row.get::<_,String>(1)?,"seq":row.get::<_,i64>(2)?,"type":row.get::<_,String>(3)?,"time":row.get::<_,i64>(4)?,"session":row.get::<_,Option<String>>(5)?,"task":row.get::<_,Option<String>>(6)?,"attempt":row.get::<_,Option<String>>(7)?,"actor":row.get::<_,String>(8)?,"live_revision":row.get::<_,i64>(9)?,"payload":payload,"payload_digest":row.get::<_,String>(11)?,"prev_hash":row.get::<_,String>(12)?,"hash":row.get::<_,String>(13)?}),
    )
}
/// Internal transaction composition only; callers validate and mask events.
pub(crate) fn append_in(
    transaction: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    event: &Event,
) -> Result<Value, Error> {
    append_mode(transaction, domain, event, PayloadStorage::Full)
}
pub(crate) fn read_in(
    transaction: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    seq: u64,
) -> Result<Option<Value>, Error> {
    let value = transaction
        .query_row(
            &format!("SELECT {COLUMNS} FROM trail WHERE domain=?1 AND seq=?2"),
            params![domain.as_str(), seq],
            record,
        )
        .optional()?;
    if let Some(value) = &value {
        trail_record::verify_record(value).map_err(Error::Trail)?;
    }
    Ok(value)
}
/// Caller holds an IMMEDIATE writer transaction. append_in revalidates the
/// actual head and assigns this sequence, so failures roll back the whole unit.
pub(crate) fn next_sequence_in(
    transaction: &rusqlite::Transaction<'_>,
    domain: &DomainId,
) -> Result<u64, Error> {
    let prior: Option<u64> = transaction.query_row(
        "SELECT MAX(seq) FROM trail WHERE domain=?1",
        [domain.as_str()],
        |row| row.get(0),
    )?;
    prior
        .unwrap_or(0)
        .checked_add(1)
        .filter(|seq| *seq <= plugness_ir::canonical::MAX_SAFE_INTEGER as u64)
        .ok_or(Error::Trail("sequence overflow"))
}
pub(crate) fn append_mode(
    transaction: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    event: &Event,
    mode: PayloadStorage,
) -> Result<Value, Error> {
    if matches!(mode, PayloadStorage::Redacted) { return Err(Error::Trail("redacted_summary_not_prepared")); }
    if event.payload.get("clock_regressed").is_some() {
        return Err(Error::Trail("reserved clock metadata"));
    }
    let previous = transaction
        .query_row(
            &format!("SELECT {COLUMNS} FROM trail WHERE domain=?1 ORDER BY seq DESC LIMIT 1"),
            [domain.as_str()],
            record,
        )
        .optional()?;
    let (seq, hash, prior_time) = match previous {
        Some(record) => {
            trail_record::verify_record(&record).map_err(Error::Trail)?;
            let seq = record["seq"]
                .as_u64()
                .ok_or(Error::Trail("invalid prior sequence"))?
                .checked_add(1)
                .ok_or(Error::Trail("sequence overflow"))?;
            let hash = record["hash"]
                .as_str()
                .ok_or(Error::Trail("invalid prior hash"))?
                .parse::<Sha256>()
                .map_err(|_| Error::Trail("invalid prior hash"))?;
            (seq, hash, record["time"].as_i64())
        }
        None => (1, "0".repeat(64).parse().unwrap(), None),
    };
    let mut prepared = event.clone();
    if prior_time.is_some_and(|time| event.time < time) {
        if prepared.payload.is_null() {
            prepared.payload = json!({});
        }
        prepared
            .payload
            .as_object_mut()
            .ok_or(Error::Trail("invalid payload"))?
            .insert("clock_regressed".into(), Value::Bool(true));
    }
    let mut value = trail_record::build(domain, seq, &hash, &prepared).map_err(Error::Trail)?;
    if matches!(mode, PayloadStorage::HashOnly) {
        value["payload"] = Value::Null;
    }
    let payload = if value["payload"].is_null() {
        None
    } else {
        Some(
            String::from_utf8(
                canonical::to_vec(&value["payload"])
                    .map_err(|_| Error::Trail("invalid payload"))?,
            )
            .map_err(|_| Error::Trail("invalid payload encoding"))?,
        )
    };
    transaction.execute("INSERT INTO trail(schema,domain,seq,type,time,session,task,attempt,actor,live_revision,payload,payload_digest,prev_hash,hash) VALUES(1,?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",params![domain.as_str(),seq,event.kind,event.time,event.session,event.task,event.attempt,event.actor,event.live_revision,payload,value["payload_digest"].as_str(),value["prev_hash"].as_str(),value["hash"].as_str()])?;
    crate::failpoints::hit("FP-TRL-APPEND").map_err(|f| Error::Trail(f.reason()))?;
    crate::failpoints::hit("FP-TRL-DISK").map_err(|f| Error::Trail(f.reason()))?;
    Ok(value)
}
fn redact_in(
    transaction: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    target_seq: u64,
    reason: RedactionReason,
    clock: i64,
    live_revision: u64,
    after_clear: impl FnOnce() -> Result<(), Error>,
) -> Result<Option<Value>, Error> {
    let target = transaction
        .query_row(
            &format!("SELECT {COLUMNS} FROM trail WHERE domain=?1 AND seq=?2"),
            params![domain.as_str(), target_seq],
            record,
        )
        .optional()?
        .ok_or(Error::Trail("redaction target missing"))?;
    trail_record::verify_record(&target).map_err(Error::Trail)?;
    if target["payload"].is_null() {
        return Ok(None);
    }
    let event = Event {
        kind: "redaction".into(),
        time: clock,
        session: target["session"].as_str().map(str::to_owned),
        task: target["task"].as_str().map(str::to_owned),
        attempt: target["attempt"].as_str().map(str::to_owned),
        actor: "plugness".into(),
        live_revision,
        payload: json!({"target_seq":target_seq,"reason":match reason {RedactionReason::Retention=>"retention",RedactionReason::UserRequest=>"user_request"},"deleted_digest":target["payload_digest"]}),
    };
    transaction.execute(
        "UPDATE trail SET payload=NULL WHERE domain=?1 AND seq=?2",
        params![domain.as_str(), target_seq],
    )?;
    after_clear()?;
    let redaction = append_in(transaction, domain, &event)?;
    Ok(Some(redaction))
}
impl Store {
    /// Ordered filtered page in one read snapshot. Individual records are
    /// checked, but a filtered page is not a full-chain verification.
    pub fn query_trail(&mut self, domain: &DomainId, query: &Query) -> Result<QueryPage, Error> {
        self.check_domain(domain)?;
        query.validate()?;
        let transaction = self.connection.transaction()?;
        let mut records = {
            let sql = format!(
                "SELECT {COLUMNS} FROM trail WHERE domain=?1 AND seq>=?2 AND (?3 IS NULL OR type=?3) AND (?4 IS NULL OR session=?4) AND (?5 IS NULL OR task=?5) AND (?6 IS NULL OR attempt=?6) ORDER BY seq LIMIT ?7"
            );
            let mut statement = transaction.prepare(&sql)?;
            statement
                .query_map(
                    params![
                        domain.as_str(),
                        query.from_seq,
                        query.kind.as_deref(),
                        query.session.as_deref(),
                        query.task.as_deref(),
                        query.attempt.as_deref(),
                        query.limit + 1
                    ],
                    record,
                )?
                .collect::<Result<Vec<_>, _>>()?
        };
        let complete = records.len() <= query.limit as usize;
        records.truncate(query.limit as usize);
        for record in &records {
            trail_record::verify_record(record).map_err(Error::Trail)?;
        }
        transaction.commit()?;
        Ok(QueryPage { records, complete })
    }
    /// Apply Project Trail retention; Ledger/session deletion and scheduling
    /// remain separate operations.
    pub fn retain_trail_with_policy(
        &mut self,
        domain: &DomainId,
        policy: &plugness_ir::retention_policy::Policy,
        limit: u32,
        clock: i64,
        live_revision: u64,
    ) -> Result<RetentionBatch, Error> {
        self.check_domain(domain)?;
        let cutoff = policy.cutoffs(clock).map_err(Error::Trail)?.trail;
        self.retain_trail_payloads(domain, cutoff, limit, clock, live_revision)
    }
    /// Atomically clear a bounded batch and append its audit events.
    /// Times are UTC milliseconds; exact-cutoff records remain retained.
    pub fn retain_trail_payloads(
        &mut self,
        domain: &DomainId,
        cutoff_ms: i64,
        limit: u32,
        clock: i64,
        live_revision: u64,
    ) -> Result<RetentionBatch, Error> {
        self.check_domain(domain)?;
        const SAFE: i64 = 9_007_199_254_740_991;
        if !(1..=1024).contains(&limit)
            || !(-SAFE..=SAFE).contains(&clock)
            || !(-SAFE..=SAFE).contains(&cutoff_ms)
            || cutoff_ms > clock
            || live_revision > SAFE as u64
        {
            return Err(Error::Trail("invalid retention bounds"));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequences = {
            let mut query = transaction.prepare("SELECT seq FROM trail WHERE domain=?1 AND time<?2 AND payload IS NOT NULL ORDER BY seq LIMIT ?3")?;
            query
                .query_map(params![domain.as_str(), cutoff_ms, limit], |row| {
                    row.get::<_, u64>(0)
                })?
                .collect::<Result<Vec<_>, _>>()?
        };
        for seq in &sequences {
            redact_in(
                &transaction,
                domain,
                *seq,
                RedactionReason::Retention,
                clock,
                live_revision,
                || Ok(()),
            )?;
        }
        let remaining: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM trail WHERE domain=?1 AND time<?2 AND payload IS NOT NULL)",
            params![domain.as_str(),cutoff_ms], |row| row.get(0))?;
        transaction.commit()?;
        Ok(RetentionBatch {
            redacted_sequences: sequences,
            remaining,
        })
    }
    /// Apply supplied known-secret masking before hashing or opening the writer
    /// transaction. Redacted summaries/PII policy are a separate upstream step.
    pub fn append_event_with_secrets(
        &mut self,
        domain: &DomainId,
        mut event: Event,
        secrets: &[plugness_ir::trail_mask::Secret],
        mode: PayloadStorage,
    ) -> Result<Value, Error> {
        self.check_domain(domain)?;
        if matches!(mode, PayloadStorage::Redacted) { return Err(Error::Trail("redacted_summary_not_prepared")); }
        event.payload =
            plugness_ir::trail_mask::mask(&event.payload, secrets).map_err(Error::Trail)?;
        let result = (|| {
            let transaction = self
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let value = append_mode(&transaction, domain, &event, mode)?;
            transaction.commit()?;
            Ok(value)
        })();
        crate::trail_health::observe(self.connection.path(), domain, result.is_ok());
        result
    }
    /// Delete a body and append its audit record atomically. Already absent
    /// bodies are no-ops, not duplicate redaction records.
    pub fn redact_trail_payload(
        &mut self,
        domain: &DomainId,
        target_seq: u64,
        reason: RedactionReason,
        clock: i64,
        live_revision: u64,
    ) -> Result<Option<Value>, Error> {
        self.redact_with(domain, target_seq, reason, clock, live_revision, || Ok(()))
    }
    fn redact_with(
        &mut self,
        domain: &DomainId,
        target_seq: u64,
        reason: RedactionReason,
        clock: i64,
        live_revision: u64,
        after_clear: impl FnOnce() -> Result<(), Error>,
    ) -> Result<Option<Value>, Error> {
        self.check_domain(domain)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let redaction = redact_in(
            &transaction,
            domain,
            target_seq,
            reason,
            clock,
            live_revision,
            after_clear,
        )?;
        transaction.commit()?;
        Ok(redaction)
    }
    /// Caller must apply credential masking, payload mode and event-specific
    /// validation first. No operation may execute on the strength of a failed
    /// append. Time is caller supplied; this method never reads a wall clock.
    pub fn append_masked_event(
        &mut self,
        domain: &DomainId,
        event: &Event,
    ) -> Result<Value, Error> {
        self.check_domain(domain)?;
        let result = (|| {
            let transaction = self
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let value = append_in(&transaction, domain, event)?;
            transaction.commit()?;
            Ok(value)
        })();
        crate::trail_health::observe(self.connection.path(), domain, result.is_ok());
        result
    }
    /// Bounded full-chain verification in one consistent read transaction.
    /// Exceeding the bound is an error, never a partial successful verification.
    pub fn verify_trail(
        &mut self,
        domain: &DomainId,
        max_records: u64,
        expected_head: Option<&Sha256>,
    ) -> Result<u64, Error> {
        let report = self.inspect_trail(domain, max_records, expected_head)?;
        match report.cause {
            Some(cause) => Err(Error::Trail(cause)),
            None => Ok(report.checked),
        }
    }
    /// Inspect one consistent, bounded Domain chain. Corruption is a structured
    /// failure report; access, SQL execution and resource-limit errors remain errors.
    pub fn inspect_trail(
        &mut self,
        domain: &DomainId,
        max_records: u64,
        expected_head: Option<&Sha256>,
    ) -> Result<VerificationReport, Error> {
        self.check_domain(domain)?;
        let transaction = self.connection.transaction()?;
        let count: u64 = transaction.query_row(
            "SELECT count(*) FROM trail WHERE domain=?1",
            [domain.as_str()],
            |row| row.get(0),
        )?;
        if count > max_records {
            return Err(Error::RecordLimit);
        }
        let head_text: Option<String> = transaction
            .query_row(
                "SELECT hash FROM trail WHERE domain=?1 ORDER BY seq DESC LIMIT 1",
                [domain.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        let head_hash = head_text
            .unwrap_or_else(|| "0".repeat(64))
            .parse::<Sha256>()
            .ok();
        let (records, malformed) = {
            let mut statement = transaction.prepare(&format!(
                "SELECT {COLUMNS} FROM trail WHERE domain=?1 ORDER BY seq"
            ))?;
            let mut rows = statement.query([domain.as_str()])?;
            let mut records = Vec::new();
            let mut malformed = None;
            while let Some(row) = rows.next()? {
                match record(row) {
                    Ok(value) => records.push(value),
                    Err(
                        rusqlite::Error::FromSqlConversionFailure(..)
                        | rusqlite::Error::InvalidColumnType(..),
                    ) => {
                        let seq = records.len() as u64 + 1;
                        let cause = if row.get::<_, u64>(2).ok() == Some(seq) {
                            "invalid_record"
                        } else {
                            "gap"
                        };
                        malformed = Some(trail_record::VerificationFailure {
                            seq: Some(seq),
                            checked: records.len() as u64,
                            cause,
                        });
                        break;
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            (records, malformed)
        };
        // Verify the prefix before reporting a later decode failure. A later
        // malformed JSON body must not hide an earlier cryptographic mismatch.
        let checked_head = if malformed.is_some() {
            None
        } else {
            expected_head
        };
        let mut report = match trail_record::verify_chain_detailed(domain, &records, checked_head) {
            Err(failure) => VerificationReport::failed(failure),
            Ok(()) => match malformed {
                Some(failure) => VerificationReport::failed(failure),
                None => VerificationReport {
                    ok: true,
                    checked: count,
                    first_mismatch_seq: None,
                    cause: None,
                    records: count,
                    head_hash: None,
                    pinned_head_matches: None,
                },
            },
        };
        report.records = count;
        report.pinned_head_matches = expected_head.map(|pin| head_hash.as_ref() == Some(pin));
        report.head_hash = head_hash;
        transaction.commit()?;
        Ok(report)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite_store::Options;
    use std::{
        fs,
        path::PathBuf,
        sync::{
            Arc, Barrier,
            atomic::{AtomicU64, Ordering},
        },
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-trail-{}-{}",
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
    fn event() -> Event {
        Event {
            kind: "control".into(),
            time: 1,
            session: None,
            task: None,
            attempt: None,
            actor: "operator".into(),
            live_revision: 0,
            payload: json!({"synthetic":true}),
        }
    }
    #[test]
    fn query_filters_before_limit_and_keeps_domain_and_inclusive_pagination() {
        let root = Root::new();
        let domain = "a".parse().unwrap();
        let other = "b".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        let mut second = Store::open(&root.0, &other, Options::default()).unwrap();
        let mut item = event();
        item.session = Some("s' OR 1=1 --".into());
        item.task = Some("t".into());
        item.attempt = Some("attempt1".into());
        for _ in 0..3 {
            store.append_masked_event(&domain, &event()).unwrap();
            store.append_masked_event(&domain, &item).unwrap();
        }
        second.append_masked_event(&other, &item).unwrap();
        let mut query = Query {
            kind: Some("control".into()),
            session: item.session.clone(),
            task: item.task.clone(),
            attempt: item.attempt.clone(),
            from_seq: 2,
            limit: 2,
        };
        let first = store.query_trail(&domain, &query).unwrap();
        assert_eq!(
            first
                .records
                .iter()
                .map(|value| value["seq"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            vec![2, 4]
        );
        assert!(!first.complete);
        query.from_seq = 5;
        let next = store.query_trail(&domain, &query).unwrap();
        assert_eq!(next.records.len(), 1);
        assert_eq!(next.records[0]["seq"], 6);
        assert!(next.complete);
        query.from_seq = 7;
        assert!(
            store
                .query_trail(&domain, &query)
                .unwrap()
                .records
                .is_empty()
        );
        query.from_seq = 1;
        query.attempt = Some("missing".into());
        assert!(store.query_trail(&domain, &query).unwrap().complete);
        assert!(
            store
                .query_trail(&domain, &query)
                .unwrap()
                .records
                .is_empty()
        );
        assert!(matches!(
            store.query_trail(&other, &query),
            Err(Error::WrongDomain)
        ));
    }
    #[test]
    fn query_rejects_invalid_bounds_and_corrupt_returned_records() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        store.append_masked_event(&domain, &event()).unwrap();
        for query in [
            Query {
                limit: 0,
                ..Query::default()
            },
            Query {
                limit: 1001,
                ..Query::default()
            },
            Query {
                from_seq: 0,
                ..Query::default()
            },
            Query {
                from_seq: u64::MAX,
                ..Query::default()
            },
            Query {
                kind: Some("unknown".into()),
                ..Query::default()
            },
            Query {
                session: Some("".into()),
                ..Query::default()
            },
            Query {
                attempt: Some("x\n".into()),
                ..Query::default()
            },
        ] {
            assert!(store.query_trail(&domain, &query).is_err());
        }
        assert!(
            store
                .query_trail(
                    &domain,
                    &Query {
                        limit: 1,
                        ..Query::default()
                    }
                )
                .unwrap()
                .complete
        );
        store
            .connection
            .execute_batch(
                "DROP TRIGGER trail_no_update; UPDATE trail SET payload='{\"changed\":true}';",
            )
            .unwrap();
        assert!(matches!(
            store.query_trail(&domain, &Query::default()),
            Err(Error::Trail("payload_mismatch"))
        ));
    }
    #[test]
    fn verification_reports_first_corruption_before_later_malformed_body() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        for _ in 0..3 {
            store.append_masked_event(&domain, &event()).unwrap();
        }
        let clean = store.inspect_trail(&domain, 3, None).unwrap();
        assert_eq!(
            clean.to_value(),
            json!({"ok":true,"checked":3,"first_mismatch_seq":null,"cause":null})
        );
        assert!(matches!(
            store.inspect_trail(&domain, 2, None),
            Err(Error::RecordLimit)
        ));
        // Deliberately bypass integrity triggers to model externally damaged DB bytes.
        store.connection.execute_batch("DROP TRIGGER trail_no_update; UPDATE trail SET payload='{\"tampered\":true}' WHERE seq=2; UPDATE trail SET payload='{' WHERE seq=3;").unwrap();
        let failed = store.inspect_trail(&domain, 3, None).unwrap();
        assert_eq!(
            failed.to_value(),
            json!({"ok":false,"checked":1,"first_mismatch_seq":2,"cause":"payload_mismatch"})
        );
        assert!(matches!(
            store.verify_trail(&domain, 3, None),
            Err(Error::Trail("payload_mismatch"))
        ));
        store
            .connection
            .execute(
                "UPDATE trail SET payload=?1 WHERE seq=2",
                [canonical::to_vec(&event().payload)
                    .map(|bytes| String::from_utf8(bytes).unwrap())
                    .unwrap()],
            )
            .unwrap();
        let failed = store.inspect_trail(&domain, 3, None).unwrap();
        assert_eq!(
            failed.to_value(),
            json!({"ok":false,"checked":2,"first_mismatch_seq":3,"cause":"invalid_record"})
        );
    }
    #[test]
    fn verification_reports_gap_and_pinned_head_without_mutating_rows() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let other = "other".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        let pin: Sha256 = "f".repeat(64).parse().unwrap();
        assert_eq!(
            store
                .inspect_trail(&domain, 0, Some(&pin))
                .unwrap()
                .to_value(),
            json!({"ok":false,"checked":0,"first_mismatch_seq":null,"cause":"head_mismatch"})
        );
        for _ in 0..3 {
            store.append_masked_event(&domain, &event()).unwrap();
        }
        assert!(matches!(
            store.inspect_trail(&other, 3, None),
            Err(Error::WrongDomain)
        ));
        assert_eq!(
            store
                .inspect_trail(&domain, 3, Some(&pin))
                .unwrap()
                .to_value(),
            json!({"ok":false,"checked":3,"first_mismatch_seq":3,"cause":"head_mismatch"})
        );
        store
            .connection
            .execute_batch("DROP TRIGGER trail_no_delete; DELETE FROM trail WHERE seq=2;")
            .unwrap();
        assert_eq!(
            store.inspect_trail(&domain, 3, None).unwrap().to_value(),
            json!({"ok":false,"checked":1,"first_mismatch_seq":2,"cause":"gap"})
        );
        let remaining: u64 = store
            .connection
            .query_row("SELECT count(*) FROM trail", [], |row| row.get(0))
            .unwrap();
        assert_eq!(remaining, 2);
    }
    #[test]
    fn clock_regression_uses_immediate_domain_head_without_changing_clock() {
        let root = Root::new();
        let domain = "a".parse().unwrap();
        let other = "b".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        let mut other_store = Store::open(&root.0, &other, Options::default()).unwrap();
        for (time, regressed) in [(100, false), (100, false), (90, true), (95, false)] {
            let mut item = event();
            item.time = time;
            let original = item.payload.clone();
            let value = store.append_masked_event(&domain, &item).unwrap();
            assert_eq!(value["time"], time);
            assert_eq!(
                value["payload"].get("clock_regressed"),
                regressed.then_some(&Value::Bool(true))
            );
            assert_eq!(item.payload, original);
            trail_record::verify_record(&value).unwrap();
        }
        let genesis = other_store.append_masked_event(&other, &event()).unwrap();
        assert!(genesis["payload"].get("clock_regressed").is_none());
        for supplied in [json!(false), json!(true), json!("yes"), Value::Null] {
            let mut forged = event();
            forged.payload = json!({"clock_regressed": supplied});
            assert!(store.append_masked_event(&domain, &forged).is_err());
        }
        for invalid in [i64::MIN, i64::MAX] {
            let mut item = event();
            item.time = invalid;
            assert!(store.append_masked_event(&domain, &item).is_err());
        }
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 4);
        let redaction = store
            .redact_trail_payload(&domain, 1, RedactionReason::UserRequest, 80, 0)
            .unwrap()
            .unwrap();
        assert_eq!(redaction["time"], 80);
        assert_eq!(redaction["payload"]["clock_regressed"], true);
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 5);
    }
    #[test]
    fn regressed_hash_only_commits_masked_metadata_and_null_becomes_object() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        let mut first = event();
        first.time = 100;
        store.append_masked_event(&domain, &first).unwrap();
        let mut masked = event();
        masked.time = 90;
        masked.payload = json!({"secret":"sensitive-token"});
        let secrets = [plugness_ir::trail_mask::Secret {
            name: "api".into(),
            value: "sensitive-token".into(),
        }];
        let value = store
            .append_event_with_secrets(&domain, masked, &secrets, PayloadStorage::HashOnly)
            .unwrap();
        assert!(value["payload"].is_null());
        assert_eq!(value["time"], 90);
        assert_eq!(
            value["payload_digest"],
            canonical::hash(&json!({"secret":"[REDACTED:secret://api]","clock_regressed":true}))
                .unwrap()
        );
        let mut absent = event();
        absent.time = 80;
        absent.payload = Value::Null;
        let value = store.append_masked_event(&domain, &absent).unwrap();
        assert_eq!(value["payload"], json!({"clock_regressed":true}));
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 3);
    }
    #[test]
    fn bounded_retention_preserves_boundary_other_domains_and_chain() {
        let root = Root::new();
        let domain = "a".parse().unwrap();
        let other = "b".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        let mut second = Store::open(&root.0, &other, Options::default()).unwrap();
        second.append_masked_event(&other, &event()).unwrap();
        for time in [1, 3, 2, 10, 11] {
            let mut item = event();
            item.time = time;
            store.append_masked_event(&domain, &item).unwrap();
        }
        assert!(store.retain_trail_payloads(&other, 10, 2, 20, 0).is_err());
        for (cutoff, limit, clock) in [(10, 0, 20), (10, 1025, 20), (21, 2, 20)] {
            assert!(
                store
                    .retain_trail_payloads(&domain, cutoff, limit, clock, 0)
                    .is_err()
            );
        }
        let policy = plugness_ir::retention_policy::Policy::from_spec(
            &json!({"retention":{"trail":"10ms","ledger":"10ms"}}),
        )
        .unwrap();
        let first = store
            .retain_trail_with_policy(&domain, &policy, 2, 20, 0)
            .unwrap();
        assert_eq!(first.redacted_sequences, vec![1, 2]);
        assert!(first.remaining);
        let next = store.retain_trail_payloads(&domain, 10, 2, 20, 0).unwrap();
        assert_eq!(next.redacted_sequences, vec![3]);
        assert!(!next.remaining);
        let empty = store.retain_trail_payloads(&domain, 10, 2, 20, 0).unwrap();
        assert!(empty.redacted_sequences.is_empty());
        assert!(!empty.remaining);
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 8);
        assert_eq!(second.verify_trail(&other, 10, None).unwrap(), 1);
        let retained: u64 = store.connection.query_row(
            "SELECT count(*) FROM trail WHERE payload IS NOT NULL AND ((domain='a' AND seq IN (4,5)) OR domain='b')",
            [], |row| row.get(0)).unwrap();
        assert_eq!(retained, 3);
    }
    #[test]
    fn failed_batch_rolls_back_preceding_redactions_and_can_retry() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        for _ in 0..2 {
            store.append_masked_event(&domain, &event()).unwrap();
        }
        store.connection.execute_batch("CREATE TEMP TRIGGER fail_second_redaction BEFORE INSERT ON trail WHEN NEW.type='redaction' AND NEW.seq=4 BEGIN SELECT RAISE(ABORT,'injected batch failure'); END;").unwrap();
        assert!(store.retain_trail_payloads(&domain, 10, 2, 20, 0).is_err());
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 2);
        let bodies: u64 = store
            .connection
            .query_row(
                "SELECT count(*) FROM trail WHERE payload IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(bodies, 2);
        store
            .connection
            .execute_batch("DROP TRIGGER fail_second_redaction;")
            .unwrap();
        assert_eq!(
            store
                .retain_trail_payloads(&domain, 10, 2, 20, 0)
                .unwrap()
                .redacted_sequences,
            vec![1, 2]
        );
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 4);
    }
    #[test]
    fn retention_is_atomic_idempotent_and_keeps_chain_hashes_verifiable() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        let original = store.append_masked_event(&domain, &event()).unwrap();
        let failed = store.redact_with(&domain, 1, RedactionReason::Retention, 2, 0, || {
            Err(Error::Trail("injected retention failure"))
        });
        assert!(failed.is_err());
        let retained = store
            .connection
            .query_row(
                &format!("SELECT {COLUMNS} FROM trail WHERE domain='default' AND seq=1"),
                [],
                record,
            )
            .unwrap();
        assert_eq!(retained, original);
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 1);
        let redaction = store
            .redact_trail_payload(&domain, 1, RedactionReason::Retention, 3, 0)
            .unwrap()
            .unwrap();
        assert_eq!(redaction["seq"], 2);
        assert_eq!(
            redaction["payload"]["deleted_digest"],
            original["payload_digest"]
        );
        let retained = store
            .connection
            .query_row(
                &format!("SELECT {COLUMNS} FROM trail WHERE domain='default' AND seq=1"),
                [],
                record,
            )
            .unwrap();
        assert!(retained["payload"].is_null());
        assert_eq!(retained["hash"], original["hash"]);
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 2);
        assert!(
            store
                .redact_trail_payload(&domain, 1, RedactionReason::UserRequest, 4, 0)
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .redact_trail_payload(&domain, 99, RedactionReason::UserRequest, 4, 0)
                .is_err()
        );
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 2);
    }
    #[test]
    fn known_secrets_are_masked_before_hashing_and_hash_only_omits_body() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        let secrets = [plugness_ir::trail_mask::Secret {
            name: "api".into(),
            value: "super-secret-token".into(),
        }];
        let mut full = event();
        full.payload = json!({"headers":{"authorization":"Bearer super-secret-token"}});
        let stored = store
            .append_event_with_secrets(&domain, full, &secrets, PayloadStorage::Full)
            .unwrap();
        assert!(!stored.to_string().contains("super-secret-token"));
        assert_eq!(
            stored["payload"]["headers"]["authorization"],
            "Bearer [REDACTED:secret://api]"
        );
        let mut only_hash = event();
        only_hash.payload = json!({"secret":"super-secret-token"});
        let stored = store
            .append_event_with_secrets(&domain, only_hash, &secrets, PayloadStorage::HashOnly)
            .unwrap();
        assert!(stored["payload"].is_null());
        assert_eq!(
            stored["payload_digest"],
            canonical::hash(&json!({"secret":"[REDACTED:secret://api]"})).unwrap()
        );
        assert_eq!(store.verify_trail(&domain, 10, None).unwrap(), 2);
        let bodies: String = store
            .connection
            .query_row(
                "SELECT coalesce(group_concat(payload),'') FROM trail WHERE domain='default'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!bodies.contains("super-secret-token"));
    }
    #[test]
    fn independent_domains_and_invalid_append_rollback_keep_contiguous_chains() {
        let root = Root::new();
        let a: DomainId = "a".parse().unwrap();
        let b: DomainId = "b".parse().unwrap();
        let mut first = Store::open(&root.0, &a, Options::default()).unwrap();
        let mut second = Store::open(&root.0, &b, Options::default()).unwrap();
        assert_eq!(first.append_masked_event(&a, &event()).unwrap()["seq"], 1);
        assert_eq!(second.append_masked_event(&b, &event()).unwrap()["seq"], 1);
        let mut invalid = event();
        invalid.kind = "invalid".into();
        assert!(first.append_masked_event(&a, &invalid).is_err());
        let next = first.append_masked_event(&a, &event()).unwrap();
        assert_eq!(next["seq"], 2);
        let head = next["hash"].as_str().unwrap().parse().unwrap();
        assert_eq!(first.verify_trail(&a, 2, Some(&head)).unwrap(), 2);
        assert_eq!(second.verify_trail(&b, 2, None).unwrap(), 1);
        assert!(matches!(
            first.verify_trail(&a, 1, None),
            Err(Error::RecordLimit)
        ));
        assert!(matches!(
            first.append_masked_event(&b, &event()),
            Err(Error::WrongDomain)
        ));
    }
    #[test]
    fn eight_concurrent_connections_append_without_gaps() {
        let root = Root::new();
        let domain = "default".parse().unwrap();
        drop(Store::open(&root.0, &domain, Options::default()).unwrap());
        let barrier = Arc::new(Barrier::new(8));
        let mut threads = Vec::new();
        for _ in 0..8 {
            let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
            let barrier = barrier.clone();
            threads.push(std::thread::spawn(move || {
                let domain = "default".parse().unwrap();
                barrier.wait();
                for _ in 0..8 {
                    store.append_masked_event(&domain, &event()).unwrap();
                }
            }));
        }
        for thread in threads {
            thread.join().unwrap();
        }
        let mut store = Store::open(&root.0, &domain, Options::default()).unwrap();
        assert_eq!(store.verify_trail(&domain, 64, None).unwrap(), 64);
    }
}
