//! Shared-note read integrity and durable session fail-closed latch.
use super::*;
use std::path::Path;
pub fn allowed(store: &Store, domain: &DomainId, session: &str) -> Result<(), Error> {
    let blocked: bool = store.connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM note_alerts WHERE domain=?1 AND session_id=?2)",
        params![domain.as_str(), session],
        |r| r.get(0),
    )?;
    if blocked {
        Err(Error::Rejected("PLG-9073"))
    } else {
        Ok(())
    }
}
fn verify(store: &Store, domain: &DomainId, name: &str, bytes: &[u8]) -> Result<(), Error> {
    if !note_name(name) {
        return Err(invalid());
    }
    let mut expected = Vec::new();
    let mut previous = "0".repeat(64);
    let mut seq = 0u64;
    let mut q=store.connection.prepare("SELECT seq,author,text,prev_hash,hash,created FROM shared_notes WHERE domain=?1 AND name=?2 ORDER BY seq")?;
    for row in q.query_map(params![domain.as_str(),name],|r|Ok(json!({"seq":r.get::<_,u64>(0)?,"author":r.get::<_,String>(1)?,"text":r.get::<_,String>(2)?,"prev_hash":r.get::<_,String>(3)?,"hash":r.get::<_,String>(4)?,"created":r.get::<_,i64>(5)?})))?{
        let row=row?;seq+=1;
        let digest=plugness_ir::canonical::hash(&json!({"domain":domain.as_str(),"name":name,"seq":row["seq"],"author":row["author"],"text":row["text"],"prev_hash":row["prev_hash"],"created":row["created"]})).map_err(|_|invalid())?;
        if row["seq"]!=seq||row["prev_hash"]!=previous||row["hash"]!=digest{return Err(Error::Rejected("note_integrity"));}
        previous=digest;expected.extend(plugness_ir::canonical::to_vec(&row).map_err(|_|invalid())?);expected.push(b'\n');
    }
    if bytes != expected {
        return Err(Error::Rejected("note_integrity"));
    }
    Ok(())
}
/// Whether Core holds entries of this note. An unreadable store counts as yes.
fn recorded(store: &Store, domain: &DomainId, name: &str) -> bool {
    store
        .connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM shared_notes WHERE domain=?1 AND name=?2 COLLATE NOCASE)",
            params![domain.as_str(), name],
            |r| r.get(0),
        )
        .unwrap_or(true)
}
#[allow(clippy::too_many_arguments)]
pub fn authorize(
    store: &mut Store,
    manifest: &crate::manifest_document::Manifest,
    domain: &DomainId,
    session: &str,
    shared: &Path,
    cwd: &Path,
    tool: &str,
    input: &Value,
    clock: i64,
) -> Result<(), Error> {
    use plugness_ir::input_extractors::{Extracted, Extraction, Matcher};
    allowed(store, domain, session)?;
    let paths = match manifest.extractors.extract(tool, Matcher::Path, input) {
        Extraction::Known(Extracted::Path(p)) => vec![p],
        Extraction::Known(Extracted::Paths(p)) => p,
        _ => return Ok(()),
    };
    let root = crate::policy_paths::normalize(shared, cwd).map_err(|_| invalid())?;
    let prefix = format!("{}/{}/notes/", root.trim_end_matches('/'), domain.as_str());
    for target in paths {
        let path =
            crate::policy_paths::normalize(Path::new(&target), cwd).map_err(|_| invalid())?;
        let matches = if cfg!(windows) {
            path.to_lowercase().starts_with(&prefix.to_lowercase())
        } else {
            path.starts_with(&prefix)
        };
        if !matches {
            continue;
        }
        let name = path.get(prefix.len()..).ok_or_else(invalid)?;
        let relative: plugness_types::ProjectPath = format!("{}/notes/{name}", domain.as_str())
            .parse()
            .map_err(|_| invalid())?;
        // observe() confines canonical descendants to its supplied root. Bind
        // ordinary native paths first (Windows adds the verbatim prefix), while
        // retaining no-follow ancestry guards during the complete observation.
        let valid = plugness_platform::DirectoryBinding::open(shared)
            .ok()
            .is_some_and(|binding| {
                crate::apply_backup::observe(binding.path(), &relative, 16 * 1024 * 1024)
                    .is_ok_and(|bytes| match bytes {
                        Some(bytes) => verify(store, domain, name, &bytes).is_ok(),
                        // A name that never was a note is a wrong guess. A note
                        // whose file is gone is not: its entries are still here.
                        None => !recorded(store, domain, name),
                    })
            });
        if !valid {
            let tx = store
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute("INSERT OR IGNORE INTO note_alerts(domain,session_id,name,detected) VALUES(?1,?2,?3,?4)",params![domain.as_str(),session,name,clock])?;
            audit(
                &tx,
                domain,
                clock,
                "message",
                None,
                0,
                json!({"alert":"note_integrity","code":"PLG-9073","session":session,"name":name}),
            )?;
            tx.commit()?;
            return Err(Error::Rejected("PLG-9073"));
        }
    }
    Ok(())
}
