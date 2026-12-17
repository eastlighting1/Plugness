//! M4 domain-scoped multi-agent services. Authentication and physical host
//! admission precede these APIs; supplied clock/configuration are trusted core inputs.
use crate::{
    session_store::{self, Error},
    sqlite_store::Store,
    trail_store,
};
use plugness_ir::trail_record::Event;
use plugness_types::{DomainId, Handle};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Value, json};
use unicode_casefold::{Locale, UnicodeCaseFold, Variant};
use unicode_normalization::UnicodeNormalization;

#[path = "multiagent_queue.rs"]
pub mod queue;
#[path = "multiagent_service.rs"]
pub(crate) mod service;
pub use service::Service;
pub use service::operator_call;
#[path = "multiagent_authority.rs"]
pub mod authority;
#[path = "multiagent_cache.rs"]
pub mod cache;
#[path = "multiagent_hosts.rs"]
pub mod hosts;
#[path = "multiagent_hub.rs"]
pub mod hub;
#[path = "multiagent_ledger_suite.rs"]
pub mod ledger_suite;
#[path = "multiagent_link.rs"]
pub(crate) mod link;
#[path = "multiagent_notes.rs"]
pub mod notes;
#[path = "multiagent_runtime.rs"]
pub mod runtime;

fn invalid() -> Error {
    Error::InvalidInput
}
fn note_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        && name.parse::<plugness_types::ProjectPath>().is_ok()
}
pub(crate) fn string<'a>(v: &'a Value, k: &str) -> Result<&'a str, Error> {
    v[k].as_str().ok_or_else(invalid)
}
pub(crate) fn audit(
    tx: &Transaction<'_>,
    domain: &DomainId,
    clock: i64,
    kind: &str,
    task: Option<&str>,
    revision: u64,
    payload: Value,
) -> Result<(), Error> {
    trail_store::append_in(
        tx,
        domain,
        &Event {
            kind: kind.into(),
            time: clock,
            session: None,
            task: task.map(str::to_owned),
            attempt: None,
            actor: "plugness".into(),
            live_revision: revision,
            payload,
        },
    )?;
    Ok(())
}
pub fn handle(domain: &DomainId, text: &str) -> Result<Handle, Error> {
    let value: Handle = text.parse().map_err(|_| invalid())?;
    if &value.domain != domain {
        return Err(Error::Rejected("domain_mismatch"));
    }
    Ok(value)
}
/// The name of the next task that `parent` gives away: `shop-412.1`.
pub(crate) fn child_id(
    connection: &rusqlite::Connection,
    domain: &DomainId,
    parent: &str,
) -> Result<String, Error> {
    let mut number: u64 = connection.query_row(
        "SELECT COUNT(*)+1 FROM tasks WHERE domain=?1 AND parent_task_id=?2",
        [domain.as_str(), parent],
        |r| r.get(0),
    )?;
    loop {
        let id = format!("{parent}.{number}");
        if !session_store::id(&id) {
            return uuid();
        }
        let taken: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE domain=?1 AND task_id=?2)",
            [domain.as_str(), id.as_str()],
            |r| r.get(0),
        )?;
        if !taken {
            return Ok(id);
        }
        number += 1;
    }
}
pub(crate) fn uuid() -> Result<String, Error> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|_| Error::Rejected("random_unavailable"))?;
    b[6] = (b[6] & 15) | 64;
    b[8] = (b[8] & 63) | 128;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0],
        b[1],
        b[2],
        b[3],
        b[4],
        b[5],
        b[6],
        b[7],
        b[8],
        b[9],
        b[10],
        b[11],
        b[12],
        b[13],
        b[14],
        b[15]
    ))
}
impl Store {
    pub fn handle_attach(
        &mut self,
        domain: &DomainId,
        name: &str,
        session: &str,
        task: &str,
        clock: i64,
    ) -> Result<u64, Error> {
        self.check_domain(domain)?;
        for attempt in 0..=3 {
            let version = self
                .connection
                .query_row(
                    "SELECT version FROM handles WHERE domain=?1 AND handle=?2",
                    params![domain.as_str(), name],
                    |r| r.get::<_, u64>(0),
                )
                .optional()?
                .unwrap_or(0);
            match self.handle_bind(domain, name, session, task, version, None, clock) {
                Err(Error::Rejected("handle_conflict")) if attempt < 3 => {
                    let entropy = uuid()?;
                    let delay = u8::from_str_radix(&entropy[..2], 16).map_err(|_| invalid())? % 50;
                    std::thread::sleep(std::time::Duration::from_millis(u64::from(delay)));
                }
                result => return result,
            }
        }
        Err(Error::Rejected("handle_conflict"))
    }
    /// Compare-and-set; a replacement names the previously observed session.
    /// The caller must have already admitted the replacement host.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_bind(
        &mut self,
        domain: &DomainId,
        name: &str,
        session: &str,
        task: &str,
        expected: u64,
        replace: Option<&str>,
        clock: i64,
    ) -> Result<u64, Error> {
        self.check_domain(domain)?;
        handle(domain, name)?;
        if !session_store::id(session) || !session_store::id(task) || !session_store::time(clock) {
            return Err(invalid());
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let task_row = session_store::read(&tx, domain, task)?;
        if matches!(task_row.state.as_str(), "done" | "failed" | "cancelled") {
            return Err(Error::Rejected("inactive_task"));
        }
        let prior: Option<(Option<String>, u64)> = tx
            .query_row(
                "SELECT session_id,version FROM handles WHERE domain=?1 AND handle=?2",
                params![domain.as_str(), name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (old, version) = prior.unwrap_or((None, 0));
        if expected != version {
            return Err(Error::Rejected("handle_conflict"));
        }
        if old.is_some() && old.as_deref() != replace {
            return Err(Error::Rejected("handle_in_use"));
        }
        let next = version.checked_add(1).ok_or_else(invalid)?;
        tx.execute("INSERT INTO handles(domain,handle,session_id,task_id,version,updated) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(domain,handle) DO UPDATE SET session_id=excluded.session_id,task_id=excluded.task_id,version=excluded.version,updated=excluded.updated",params![domain.as_str(),name,session,task,next,clock])?;
        audit(
            &tx,
            domain,
            clock,
            "state_transition",
            Some(task),
            0,
            json!({"handle":name,"old_session":old,"new_session":session,"version":next}),
        )?;
        tx.commit()?;
        Ok(next)
    }
    pub fn handle_resolve(&self, domain: &DomainId, name: &str) -> Result<Value, Error> {
        self.check_domain(domain)?;
        handle(domain, name)?;
        self.connection.query_row("SELECT h.session_id,h.task_id,h.version FROM handles h JOIN tasks t ON t.domain=h.domain AND t.task_id=h.task_id WHERE h.domain=?1 AND h.handle=?2 AND h.session_id IS NOT NULL AND t.state NOT IN ('done','failed','cancelled')",params![domain.as_str(),name],|r|Ok(json!({"handle":name,"session_id":r.get::<_,String>(0)?,"task_id":r.get::<_,String>(1)?,"version":r.get::<_,u64>(2)?}))).optional()?.ok_or(Error::Rejected("unknown_handle"))
    }
    /// The SQL triggers in migration 0005 clear mappings atomically with task end.
    pub fn note_append(
        &mut self,
        domain: &DomainId,
        name: &str,
        author: &str,
        text: &str,
        clock: i64,
    ) -> Result<Value, Error> {
        self.check_domain(domain)?;
        notes::allowed(self, domain, author)?;
        if !note_name(name)
            || !session_store::id(author)
            || text.is_empty()
            || text.len() > 65536
            || !session_store::time(clock)
        {
            return Err(invalid());
        }
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut prev = "0".repeat(64);
        let mut seq = 0u64;
        {
            let mut q=tx.prepare("SELECT seq,author,text,prev_hash,hash,created FROM shared_notes WHERE domain=?1 AND name=?2 ORDER BY seq")?;
            let rows = q.query_map(params![domain.as_str(), name], |r| {
                Ok((
                    r.get::<_, u64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })?;
            for row in rows {
                let (n, a, t, p, h, c) = row?;
                seq += 1;
                let digest=plugness_ir::canonical::hash(&json!({"domain":domain.as_str(),"name":name,"seq":n,"author":a,"text":t,"prev_hash":p,"created":c})).map_err(|_|invalid())?;
                if n != seq || p != prev || digest != h {
                    return Err(Error::Rejected("note_integrity"));
                }
                prev = h;
            }
        }
        seq += 1;
        let body = json!({"domain":domain.as_str(),"name":name,"seq":seq,"author":author,"text":text,"prev_hash":prev,"created":clock});
        let hash = plugness_ir::canonical::hash(&body).map_err(|_| invalid())?;
        tx.execute("INSERT INTO shared_notes(domain,name,seq,author,text,prev_hash,hash,created) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![domain.as_str(),name,seq,author,text,prev,hash,clock])?;
        audit(
            &tx,
            domain,
            clock,
            "message",
            None,
            0,
            json!({"type":"note_append","name":name,"seq":seq,"hash":hash,"author":author}),
        )?;
        tx.commit()?;
        Ok(json!({"index":seq-1,"entry_hash":hash,"bytes":text.len()}))
    }
    /// Physical shared-note projection. The file is exclusively opened through
    /// a no-follow directory capability. Any mismatch (including a partial prior
    /// publication) stops future writes rather than silently replacing history.
    #[allow(clippy::too_many_arguments)]
    pub fn note_append_file(
        &mut self,
        root: &std::path::Path,
        shared: &plugness_types::ProjectPath,
        domain: &DomainId,
        name: &str,
        author: &str,
        text: &str,
        clock: i64,
    ) -> Result<Value, Error> {
        use std::io::{Read, Seek, SeekFrom, Write};
        self.check_domain(domain)?;
        if !note_name(name) {
            return Err(invalid());
        }
        let root = plugness_platform::DirectoryBinding::open(root)
            .map_err(|_| Error::Rejected("shared_path"))?;
        let relative = format!("{}/{}", shared.as_str(), domain.as_str());
        let parent = crate::apply_backup::parents(root.path(), &relative, true)
            .map_err(|_| Error::Rejected("shared_path"))?;
        let directory = crate::shared_area::notes(&parent)
            .map_err(|e| Error::Store(crate::sqlite_store::Error::Io(e)))?;
        // Another Agent holds the file only while it appends.
        let mut waited = 0;
        while directory.lock_file(name).is_err() && waited < 100 {
            waited += 1;
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let mut file = directory
            .lock_file(name)
            .map_err(|_| Error::Rejected("note_locked"))?;
        let rows = |store: &Store| -> Result<Vec<u8>, Error> {
            let mut q=store.connection.prepare("SELECT seq,author,text,prev_hash,hash,created FROM shared_notes WHERE domain=?1 AND name=?2 ORDER BY seq")?;
            let mut bytes = Vec::new();
            for r in q.query_map(params![domain.as_str(),name],|r|Ok(json!({"seq":r.get::<_,u64>(0)?,"author":r.get::<_,String>(1)?,"text":r.get::<_,String>(2)?,"prev_hash":r.get::<_,String>(3)?,"hash":r.get::<_,String>(4)?,"created":r.get::<_,i64>(5)?})))?{bytes.extend(plugness_ir::canonical::to_vec(&r?).map_err(|_|invalid())?);bytes.push(b'\n');}
            Ok(bytes)
        };
        let expected = rows(self)?;
        let mut actual = Vec::new();
        Read::by_ref(&mut *file)
            .take(16 * 1024 * 1024 + 1)
            .read_to_end(&mut actual)
            .map_err(|_| Error::Rejected("note_read"))?;
        if actual != expected {
            return Err(Error::Rejected("note_integrity"));
        }
        let result = self.note_append(domain, name, author, text, clock)?;
        let next = rows(self)?;
        file.seek(SeekFrom::End(0))
            .and_then(|_| file.write_all(&next[expected.len()..]))
            .and_then(|_| file.sync_all())
            .map_err(|_| Error::Rejected("note_publish"))?;
        Ok(result)
    }
}

/// Immutable shared-area policy. Native file operations additionally use the
/// platform's no-follow directory binding, never this lexical check alone.
pub fn shared_access(
    domain: &DomainId,
    target_domain: &DomainId,
    owner: &str,
    relative: &str,
    write: bool,
) -> Result<(), Error> {
    if domain != target_domain {
        return Err(Error::Rejected("domain_mismatch"));
    }
    if owner.parse::<plugness_types::Name>().is_err()
        || relative.contains('\\')
        || relative.starts_with('/')
        || relative
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == ".." || p.contains(':'))
    {
        return Err(invalid());
    }
    let allowed = relative.starts_with("common/")
        || relative.starts_with("notes/")
        || relative.starts_with("agents/");
    if !allowed || (write && !relative.starts_with(&format!("agents/{owner}/"))) {
        return Err(Error::Rejected("fence"));
    }
    Ok(())
}

fn folded(text: &str) -> String {
    text.nfc()
        .case_fold_with(Variant::Simple, Locale::NonTurkic)
        .collect()
}
/// Pure ranks 1/2 and enum-gated classifier result. The caller obtains the
/// current admitted Routes for each request; no model is invoked on these ranks.
pub fn route(
    routes: &Value,
    task_type: Option<&str>,
    text: &str,
    classified: Option<&str>,
) -> Result<Value, Error> {
    let intent = &routes["intent"];
    if let Some(kind) = task_type {
        let key: String = kind.nfc().collect();
        if let Some(bp) = intent["task_types"][&key].as_str() {
            return Ok(json!({"blueprint":bp,"basis":"task_type"}));
        }
    }
    if let Some(rules) = intent["keywords"].as_array() {
        let text = folded(text);
        let mut rules: Vec<_> = rules.iter().collect();
        rules.sort_by(|a, b| {
            a["order"]
                .as_i64()
                .unwrap_or(0)
                .cmp(&b["order"].as_i64().unwrap_or(0))
                .then_with(|| a["id"].as_str().cmp(&b["id"].as_str()))
        });
        for rule in rules {
            if rule["any"].as_array().is_some_and(|keys| {
                keys.iter()
                    .filter_map(Value::as_str)
                    .any(|k| text.contains(&folded(k)))
            }) {
                return Ok(
                    json!({"blueprint":string(rule,"blueprint")?,"basis":format!("keyword:{}",string(rule,"id")?)}),
                );
            }
        }
    }
    let candidates = if intent["classify"]["enabled"] == true {
        intent["classify"]["choices"].as_array()
    } else {
        None
    };
    if let Some(name) = classified.filter(|n| *n != "none") {
        if candidates.is_some_and(|v| v.iter().any(|v| v.as_str() == Some(name))) {
            return Ok(json!({"blueprint":name,"basis":"model"}));
        }
    }
    Ok(
        json!({"blueprint":null,"basis":"review","routing":if intent["on_no_match"]=="reject"{"rejected"}else{"pending_review"}}),
    )
}
fn normalize(v: &Value) -> Result<Value, Error> {
    Ok(match v {
        Value::String(s) => Value::String(
            s.replace("\r\n", "\n")
                .replace('\r', "\n")
                .trim()
                .nfc()
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(normalize).collect::<Result<Vec<_>, _>>()?),
        Value::Object(o) => {
            let mut result = serde_json::Map::new();
            for (key, value) in o {
                let key: String = key.nfc().collect();
                if result.insert(key, normalize(value)?).is_some() {
                    return Err(invalid());
                }
            }
            Value::Object(result)
        }
        _ => v.clone(),
    })
}
pub fn cache_key(
    blueprint_hash: &str,
    input: &Value,
    data_version: &str,
    version: &str,
) -> Result<String, Error> {
    if blueprint_hash.is_empty() || data_version.is_empty() || version.is_empty() {
        return Err(invalid());
    }
    Ok(format!("sha256:{}",plugness_ir::canonical::hash(&json!({"blueprint_hash":blueprint_hash,"input":normalize(input)?,"data_version":data_version,"plugness_version":version})).map_err(|_|invalid())?))
}
pub fn cacheable(blueprint: &Value, classes: &Value) -> bool {
    blueprint.pointer("/fence/fs").and_then(Value::as_str) == Some("read_only")
        && blueprint["tools"].as_array().is_some_and(|tools| {
            tools
                .iter()
                .all(|tool| tool.as_str().is_some_and(|t| classes[t] == "read"))
        })
}
pub fn scale_target(queue: u64, k: u64, max: u64) -> Result<u64, Error> {
    if k == 0 || !(1..=1024).contains(&max) {
        return Err(invalid());
    }
    Ok((queue / k + u64::from(queue % k != 0)).min(max))
}
pub fn idle(state: &str, last_activity: i64, clock: i64, timeout_ms: i64) -> bool {
    state == "running" && timeout_ms > 0 && clock.saturating_sub(last_activity) >= timeout_ms
}
pub fn retry_delay(
    task: &str,
    attempt: u32,
    base: u64,
    cap: u64,
    jitter_permille: u64,
) -> Result<u64, Error> {
    if attempt == 0 || jitter_permille > 1000 || base > cap {
        return Err(invalid());
    }
    let delay = base
        .saturating_mul(1u64.checked_shl(attempt - 1).unwrap_or(u64::MAX))
        .min(cap);
    let hash = plugness_ir::canonical::hash(&json!([task, attempt])).map_err(|_| invalid())?;
    let seed = u64::from_str_radix(&hash[..16], 16).map_err(|_| invalid())?;
    let span = delay.saturating_mul(jitter_permille) / 1000;
    Ok(delay
        .saturating_sub(span)
        .saturating_add(seed % (span.saturating_mul(2).saturating_add(1))))
}
#[cfg(test)]
#[path = "multiagent_tests.rs"]
mod tests;
