//! DR-SVL-01 read-only authoritative lookup. Selection is a snapshot observation,
//! never a claim, a host command, or proof of workcell/Brief/Fingerprint integrity.
use crate::sqlite_store::{self, Store};
use plugness_ir::canonical::MAX_SAFE_INTEGER;
use plugness_types::{DomainId, Sha256};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

#[derive(Debug)]
pub enum Error {
    Store(sqlite_store::Error),
    Sql(rusqlite::Error),
    InvalidTaskId,
    TaskNotFound,
    NotQueued,
    /// No eligible attempt or latest eligible row has no stored host session ID.
    MissingSession,
    AmbiguousLatest,
    InvalidRow,
}
impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sql(value)
    }
}
pub struct Selection {
    domain: DomainId,
    task_id: String,
    attempt_id: String,
    session_id: String,
    host: String,
    epoch: u64,
    contract_version: u64,
    task_contract_version: u64,
    fingerprint: Sha256,
    started: i64,
}
impl Selection {
    pub fn domain(&self) -> &DomainId {
        &self.domain
    }
    pub fn task_id(&self) -> &str {
        &self.task_id
    }
    pub fn attempt_id(&self) -> &str {
        &self.attempt_id
    }
    pub fn session_id(&self) -> &str {
        &self.session_id
    }
    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn contract_version(&self) -> u64 {
        self.contract_version
    }
    pub fn task_contract_version(&self) -> u64 {
        self.task_contract_version
    }
    pub fn fingerprint(&self) -> &Sha256 {
        &self.fingerprint
    }
    pub fn started(&self) -> i64 {
        self.started
    }
}
fn id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
fn positive(value: i64) -> Result<u64, Error> {
    (1..=MAX_SAFE_INTEGER)
        .contains(&value)
        .then_some(value as u64)
        .ok_or(Error::InvalidRow)
}
fn timestamp(value: i64) -> bool {
    (0..=MAX_SAFE_INTEGER).contains(&value)
}
struct Row {
    attempt: String,
    session: Option<String>,
    host: String,
    fingerprint: String,
    version: i64,
    started: i64,
    ended: Option<i64>,
    outcome: Option<String>,
    nul: bool,
}
impl Store {
    /// Read one queued task and its latest eligible attempt in a single SQLite
    /// snapshot. Callers cannot substitute a host session ID. The caller must
    /// later revalidate task/attempt identity and epoch inside its claim CAS.
    /// Submitted attempts are ineligible; a missing ID on the newest eligible
    /// attempt never causes fallback to another attempt or host recent-session.
    pub fn select_session_resume(
        &mut self,
        domain: &DomainId,
        task_id: &str,
    ) -> Result<Selection, Error> {
        self.select_resume(domain, task_id, None)
    }
    /// The same lookup for a dispatcher that has claimed the task already.
    pub fn select_claimed_resume(
        &mut self,
        domain: &DomainId,
        task_id: &str,
        owner: &str,
    ) -> Result<Selection, Error> {
        self.select_resume(domain, task_id, Some(owner))
    }
    fn select_resume(
        &mut self,
        domain: &DomainId,
        task_id: &str,
        owner: Option<&str>,
    ) -> Result<Selection, Error> {
        self.check_domain(domain).map_err(Error::Store)?;
        if !id(task_id) {
            return Err(Error::InvalidTaskId);
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let task: Option<(String, i64, i64, bool)> = tx.query_row(
            "SELECT substr(state,1,129),epoch,contract_version,instr(state,char(0))>0 FROM tasks WHERE domain=?1 AND task_id=?2",
            params![domain.as_str(), task_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ).optional()?;
        let (state, epoch, task_version, nul) = task.ok_or(Error::TaskNotFound)?;
        if nul {
            return Err(Error::InvalidRow);
        }
        let claimed = match owner {
            Some(owner) if state == "claimed" => tx.query_row(
                "SELECT lease_owner=?3 FROM tasks WHERE domain=?1 AND task_id=?2",
                params![domain.as_str(), task_id, owner],
                |r| r.get::<_, Option<bool>>(0),
            )? == Some(true),
            _ => false,
        };
        if state != "queued" && !claimed {
            return Err(Error::NotQueued);
        }
        if !timestamp(epoch) {
            return Err(Error::InvalidRow);
        }
        let task_contract_version = positive(task_version)?;
        // Reject malformed ordering keys instead of relying on SQLite's mixed
        // storage-class ordering. This never reads an unbounded payload string.
        let malformed: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND task_id=?2 AND (ended IS NULL OR outcome IN ('lost','aborted')) AND (typeof(started)!='integer' OR started<0 OR started>?3))",
            params![domain.as_str(),task_id,MAX_SAFE_INTEGER], |r| r.get(0),
        )?;
        if malformed {
            return Err(Error::InvalidRow);
        }
        let mut statement = tx.prepare(
            "SELECT started FROM attempts WHERE domain=?1 AND task_id=?2 AND (ended IS NULL OR outcome IN ('lost','aborted')) ORDER BY started DESC LIMIT 2",
        )?;
        let rows = statement
            .query_map(params![domain.as_str(), task_id], |r| r.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(statement);
        let latest = *rows.first().ok_or(Error::MissingSession)?;
        if rows.get(1).is_some_and(|started| *started == latest) {
            return Err(Error::AmbiguousLatest);
        }
        let first = tx.query_row(
            "SELECT substr(attempt_id,1,129),substr(session_id,1,129),substr(host,1,129),substr(fingerprint,1,129),contract_version,started,ended,substr(outcome,1,129),instr(attempt_id,char(0))>0 OR instr(coalesce(session_id,''),char(0))>0 OR instr(host,char(0))>0 OR instr(fingerprint,char(0))>0 OR instr(coalesce(outcome,''),char(0))>0 FROM attempts WHERE domain=?1 AND task_id=?2 AND started=?3 AND (ended IS NULL OR outcome IN ('lost','aborted'))",
            params![domain.as_str(),task_id,latest], |r| Ok(Row {
                    attempt: r.get(0)?,
                    session: r.get(1)?,
                    host: r.get(2)?,
                    fingerprint: r.get(3)?,
                    version: r.get(4)?,
                    started: r.get(5)?,
                    ended: r.get(6)?,
                    outcome: r.get(7)?,
                    nul:r.get(8)?,
                }))?;
        if first.nul {
            return Err(Error::InvalidRow);
        }
        let session = first
            .session
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or(Error::MissingSession)?;
        if !id(session) || !id(&first.attempt) || !matches!(first.host.as_str(), "claude" | "codex")
        {
            return Err(Error::InvalidRow);
        }
        match (first.ended, first.outcome.as_deref()) {
            (None, None) => (),
            (Some(ended), Some("lost" | "aborted"))
                if timestamp(ended) && ended >= first.started => {}
            _ => return Err(Error::InvalidRow),
        }
        let fingerprint = first
            .fingerprint
            .strip_prefix("sha256:")
            .and_then(|s| s.parse().ok())
            .ok_or(Error::InvalidRow)?;
        let selection = Selection {
            domain: domain.clone(),
            task_id: task_id.into(),
            attempt_id: first.attempt.clone(),
            session_id: session.into(),
            host: first.host.clone(),
            epoch: epoch as u64,
            contract_version: positive(first.version)?,
            task_contract_version,
            fingerprint,
            started: first.started,
        };
        tx.commit()?;
        Ok(selection)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interface_ids_are_not_path_names_and_numeric_fields_are_bounded() {
        for value in ["host:opaque_session.id-1", "a", &"a".repeat(128), "CON"] {
            assert!(id(value));
        }
        for value in ["", "a/b", "a\\b", "한글", "a b", &"a".repeat(129)] {
            assert!(!id(value));
        }
        assert!(positive(0).is_err());
        assert!(!timestamp(-1));
        assert!(!timestamp(MAX_SAFE_INTEGER + 1));
    }
}
