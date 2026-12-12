//! Read-only CLI operation over stored Domain chains, independent of frontends.
use crate::sqlite_store::{Error, Options, Store};
use plugness_types::{DomainId, Sha256};
use serde_json::{Value, json};
use std::path::Path;

/// Implementation resource bounds, not retention or verification-success limits.
const MAX_RECORDS: u64 = 1_000_000;
const MAX_DOMAINS: usize = 4096;
pub fn inspect(
    root: &Path,
    domain: Option<&DomainId>,
    head: Option<&Sha256>,
) -> Result<Value, Error> {
    let domains = if let Some(domain) = domain {
        vec![domain.clone()]
    } else {
        let discovery: DomainId = "default".parse().unwrap();
        let store = Store::open_readonly(root, &discovery, Options::default())?;
        let mut query = store
            .connection
            .prepare("SELECT DISTINCT domain FROM trail ORDER BY domain LIMIT ?1")?;
        let rows = query.query_map([MAX_DOMAINS as u64 + 1], |row| row.get::<_, String>(0))?;
        let mut domains = Vec::new();
        for row in rows {
            domains.push(
                row?.parse::<DomainId>()
                    .map_err(|_| Error::Trail("invalid stored domain"))?,
            );
        }
        if domains.len() > MAX_DOMAINS {
            return Err(Error::RecordLimit);
        }
        domains
    };
    let mut reports = Vec::new();
    let mut ok = true;
    for domain in domains {
        let mut store = Store::open_readonly(root, &domain, Options::default())?;
        let report = store.inspect_trail(&domain, MAX_RECORDS, head)?;
        ok &= report.ok;
        reports.push(json!({"domain":domain.as_str(),"records":report.records,
            "head_hash":report.head_hash.map(|hash|format!("sha256:{}",hash.as_str())),
            "first_mismatch_seq":report.first_mismatch_seq,"cause":report.cause,
            "pinned_head_matches":report.pinned_head_matches}));
    }
    // No stored Domain means no head to compare; never certify a supplied pin.
    if reports.is_empty() && head.is_some() {
        ok = false;
    }
    Ok(json!({"ok":ok,"domains":reports}))
}
