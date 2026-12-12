//! Trail backend protocol over the same append-only, hash-verified SQLite store.
use crate::{
    backend::{self, Adapter, Error, Result, integer, string},
    sqlite_store::Store,
    trail_store,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::time::Instant;
pub struct Trail {
    pub store: Store,
}
fn integrity(_: crate::sqlite_store::Error) -> Error {
    Error::new("integrity_error")
}
fn head(c: &rusqlite::Connection, d: &DomainId) -> std::result::Result<Value, Error> {
    let value = c
        .query_row(
            &format!(
                "SELECT {} FROM trail WHERE domain=?1 ORDER BY seq DESC LIMIT 1",
                trail_store::COLUMNS
            ),
            [d.as_str()],
            trail_store::record,
        )
        .optional()?;
    if let Some(v) = value {
        plugness_ir::trail_record::verify_record(&v).map_err(|_| Error::new("integrity_error"))?;
        Ok(json!({"seq":v["seq"],"hash":v["hash"]}))
    } else {
        Ok(json!({"seq":0,"hash":"0".repeat(64)}))
    }
}
pub(crate) fn append(
    tx: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    r: &Value,
    expected: &str,
) -> std::result::Result<Value, Error> {
    plugness_ir::trail_record::verify_record(r).map_err(|_| Error::new("integrity_error"))?;
    let h = head(tx, domain)?;
    if r["domain"] != domain.as_str() {
        return Err(Error::new("invalid_argument"));
    }
    if h["hash"] != expected
        || r["prev_hash"] != expected
        || r["seq"].as_u64() != h["seq"].as_u64().and_then(|n| n.checked_add(1))
    {
        return Err(Error::new("conflict"));
    }
    let payload = if r["payload"].is_null() {
        None
    } else {
        Some(
            String::from_utf8(
                plugness_ir::canonical::to_vec(&r["payload"])
                    .map_err(|_| Error::new("invalid_argument"))?,
            )
            .map_err(|_| Error::new("invalid_argument"))?,
        )
    };
    tx.execute("INSERT INTO trail(schema,domain,seq,type,time,session,task,attempt,actor,live_revision,payload,payload_digest,prev_hash,hash) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",params![integer(r,"schema")?,domain.as_str(),integer(r,"seq")?,string(r,"type")?,integer(r,"time")?,r["session"].as_str(),r["task"].as_str(),r["attempt"].as_str(),string(r,"actor")?,integer(r,"live_revision")?,payload,string(r,"payload_digest")?,string(r,"prev_hash")?,string(r,"hash")?])?;
    Ok(json!({"seq":r["seq"],"hash":r["hash"]}))
}
impl Adapter for Trail {
    fn interface(&self) -> &'static str {
        "TrailStore"
    }
    fn name(&self) -> &'static str {
        "sqlite"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["append", "head", "read", "query", "redact"]
    }
    fn call(&mut self, d: &DomainId, op: &str, p: &Value, deadline: Instant) -> Result {
        self.store
            .check_domain(d)
            .map_err(|_| Error::new("invalid_argument"))?;
        backend::checkpoint(deadline)?;
        self.store
            .connection
            .busy_timeout(deadline.saturating_duration_since(Instant::now()))?;
        match op {
            "head" => head(&self.store.connection, d),
            "append" => {
                let tx = self
                    .store
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                let result = append(&tx, d, &p["record"], string(p, "expected_prev_hash")?)?;
                backend::checkpoint(deadline)?;
                tx.commit()?;
                Ok(result)
            }
            "read" | "query" => {
                let limit = integer(p, "limit")?;
                if !(1..=1000).contains(&limit) {
                    return Err(Error::new("invalid_argument"));
                }
                let from = if op == "read" {
                    integer(p, "from_seq")?
                } else {
                    p["cursor"]
                        .as_str()
                        .map(|s| s.parse::<i64>())
                        .transpose()
                        .map_err(|_| Error::new("invalid_argument"))?
                        .unwrap_or(1)
                };
                if from < 1 {
                    return Err(Error::new("invalid_argument"));
                }
                let f = &p["filter"];
                let tx = self.store.connection.transaction()?;
                let records = {
                    let mut q=tx.prepare(&format!("SELECT {} FROM trail WHERE domain=?1 AND seq>=?2 AND (?3 IS NULL OR type=?3) AND (?4 IS NULL OR session=?4) AND (?5 IS NULL OR task=?5) AND (?6 IS NULL OR attempt=?6) AND (?7 IS NULL OR time>=?7) AND (?8 IS NULL OR time<=?8) ORDER BY seq LIMIT ?9",trail_store::COLUMNS))?;
                    q.query_map(
                        params![
                            d.as_str(),
                            from,
                            f["type"].as_str(),
                            f["session"].as_str(),
                            f["task"].as_str(),
                            f["attempt"].as_str(),
                            f["from_time"].as_i64(),
                            f["to_time"].as_i64(),
                            limit + 1
                        ],
                        trail_store::record,
                    )?
                    .collect::<std::result::Result<Vec<_>, _>>()?
                };
                let mut records = records;
                for r in &records {
                    plugness_ir::trail_record::verify_record(r)
                        .map_err(|_| Error::new("integrity_error"))?;
                }
                let cursor = if records.len() > limit as usize {
                    records
                        .pop()
                        .and_then(|r| r["seq"].as_u64())
                        .map(|n| n.to_string())
                } else {
                    None
                };
                backend::checkpoint(deadline)?;
                tx.commit()?;
                Ok(json!({"records":records,"cursor":cursor}))
            }
            "redact" => {
                let seq = u64::try_from(integer(p, "seq")?)
                    .map_err(|_| Error::new("invalid_argument"))?;
                let tx = self
                    .store
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                let target = trail_store::read_in(&tx, d, seq)
                    .map_err(integrity)?
                    .ok_or(Error::new("not_found"))?;
                if target["payload_digest"] != p["payload_digest"] {
                    return Err(Error::new("conflict"));
                }
                let r = &p["redaction_record"];
                if r["type"] != "redaction"
                    || r["payload"]["target_seq"] != seq
                    || r["payload"]["deleted_digest"] != target["payload_digest"]
                {
                    return Err(Error::new("invalid_argument"));
                }
                tx.execute(
                    "UPDATE trail SET payload=NULL WHERE domain=?1 AND seq=?2",
                    params![d.as_str(), seq],
                )?;
                append(&tx, d, r, string(r, "prev_hash")?)?;
                backend::checkpoint(deadline)?;
                tx.commit()?;
                Ok(json!({"ok":true}))
            }
            _ => Err(Error {
                code: -32601,
                reason: "unsupported",
            }),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn append_cas_redaction_and_domain_isolation() {
        let temp =
            std::env::temp_dir().join(format!("plugness-backend-trail-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let root = temp.canonicalize().unwrap();
        let d: DomainId = "default".parse().unwrap();
        let mut adapter = Trail {
            store: Store::open(&root, &d, Default::default()).unwrap(),
        };
        let genesis = "0".repeat(64);
        let event = plugness_ir::trail_record::Event {
            kind: "host_event".into(),
            time: 1,
            session: None,
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: json!({"event":"test"}),
        };
        let record =
            plugness_ir::trail_record::build(&d, 1, &genesis.parse().unwrap(), &event).unwrap();
        let request = json!({"domain":"default","record":record,"expected_prev_hash":genesis});
        backend::dispatch(&mut adapter, "TrailStore.append", &request).unwrap();
        assert_eq!(
            backend::dispatch(&mut adapter, "TrailStore.append", &request)
                .unwrap_err()
                .reason,
            "conflict"
        );
        assert!(
            backend::dispatch(&mut adapter, "TrailStore.head", &json!({"domain":"other"})).is_err()
        );
        let read = backend::dispatch(
            &mut adapter,
            "TrailStore.read",
            &json!({"domain":"default","from_seq":1,"limit":10}),
        )
        .unwrap();
        assert_eq!(read["records"][0], record);
        let redaction=plugness_ir::trail_record::build(&d,2,&record["hash"].as_str().unwrap().parse().unwrap(),&plugness_ir::trail_record::Event{kind:"redaction".into(),time:2,payload:json!({"target_seq":1,"reason":"user_request","deleted_digest":record["payload_digest"]}),..event}).unwrap();
        backend::dispatch(&mut adapter,"TrailStore.redact",&json!({"domain":"default","seq":1,"payload_digest":record["payload_digest"],"redaction_record":redaction})).unwrap();
        assert_eq!(adapter.store.verify_trail(&d, 100, None).unwrap(), 2);
        drop(adapter);
        let mut adapter = Trail {
            store: Store::open(&root, &d, Default::default()).unwrap(),
        };
        assert_eq!(
            backend::dispatch(
                &mut adapter,
                "TrailStore.head",
                &json!({"domain":"default"})
            )
            .unwrap()["seq"],
            2
        );
        drop(adapter);
        assert_eq!(
            root.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
