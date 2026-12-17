//! Immutable, Domain-scoped FTS5 indexes. Publication and audit share one transaction.
use crate::{
    backend::{self, Adapter, Error},
    sqlite_store::Store,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{path::Path, time::Instant};
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone)]
pub struct Document {
    pub source_id: String,
    pub file: String,
    pub content: String,
}
pub fn resource<'a>(ir: &'a Value, kind: &str, name: &str) -> Result<&'a Value> {
    ir["resources"]
        .as_array()
        .and_then(|a| a.iter().find(|r| r["kind"] == kind && r["name"] == name))
        .map(|r| &r["spec"])
        .ok_or("resource_missing")
}
pub fn current(store: &Store, domain: &DomainId, name: &str) -> Result<i64> {
    store.check_domain(domain).map_err(|_| "domain_mismatch")?;
    store
        .connection
        .query_row(
            "SELECT version FROM knowledge_current WHERE domain=?1 AND name=?2",
            params![domain.as_str(), name],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| "reader_failure")?
        .ok_or("index_missing")
}
pub fn selected(store: &Store, domain: &DomainId, name: &str, spec: &Value) -> Result<i64> {
    let version = match spec["pin"]["index_version"].as_i64() {
        Some(v) => v,
        None => current(store, domain, name)?,
    };
    let exists:bool=store.connection.query_row("SELECT EXISTS(SELECT 1 FROM knowledge_versions WHERE domain=?1 AND name=?2 AND version=?3)",params![domain.as_str(),name,version],|r|r.get(0)).map_err(|_|"reader_failure")?;
    if exists {
        Ok(version)
    } else {
        Err("index_missing")
    }
}
pub fn pin(store: &Store, domain: &DomainId, session: &str, version: i64) -> Result<()> {
    store.check_domain(domain).map_err(|_| "domain_mismatch")?;
    store.connection.execute("INSERT INTO knowledge_pins(domain,session,version) VALUES(?1,?2,?3) ON CONFLICT(domain,session) DO NOTHING",params![domain.as_str(),session,version]).map_err(|_| "index_missing")?;
    let found: i64 = store
        .connection
        .query_row(
            "SELECT version FROM knowledge_pins WHERE domain=?1 AND session=?2",
            params![domain.as_str(), session],
            |r| r.get(0),
        )
        .map_err(|_| "reader_failure")?;
    if found != version {
        return Err("immutable_start_value");
    }
    Ok(())
}
fn chunk_params(spec: &Value) -> Result<(usize, usize)> {
    let max = spec["max_lines"].as_u64().unwrap_or(40) as usize;
    let overlap = spec["overlap_lines"].as_u64().unwrap_or(5) as usize;
    if max == 0
        || max > 2000
        || overlap > 100
        || overlap >= max
        || spec["strategy"]
            .as_str()
            .is_some_and(|v| !matches!(v, "lines" | "paragraphs" | "headings"))
    {
        return Err("invalid_chunking");
    }
    Ok((max, overlap))
}
pub fn build(
    store: &mut Store,
    domain: &DomainId,
    name: &str,
    documents: &[Document],
    chunking: &Value,
    now: i64,
    requested: Option<i64>,
) -> Result<Value> {
    store.check_domain(domain).map_err(|_| "domain_mismatch")?;
    let tx = store
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| "store_failed")?;
    let result = build_in(&tx, domain, name, documents, chunking, now, requested)?;
    tx.commit().map_err(|_| "store_failed")?;
    Ok(result)
}
pub fn build_batch(
    store: &mut Store,
    domain: &DomainId,
    requests: &[(String, Vec<Document>, Value)],
    now: i64,
) -> Result<Vec<Value>> {
    store.check_domain(domain).map_err(|_| "domain_mismatch")?;
    let tx = store
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| "store_failed")?;
    let mut results = vec![];
    for (name, docs, chunking) in requests {
        results.push(build_in(&tx, domain, name, docs, chunking, now, None)?);
    }
    tx.commit().map_err(|_| "store_failed")?;
    Ok(results)
}
/// Build through the configured IndexStore. The adapter has every version
/// before a session can select it.
pub fn build_remote(
    root: &Path,
    document: &Value,
    store: &mut Store,
    domain: &DomainId,
    requests: &[(String, Vec<Document>, Value, String)],
    now: i64,
) -> Result<Vec<Value>> {
    let mut results = vec![];
    for (name, docs, chunking, mode) in requests {
        let previous: i64 = store
            .connection
            .query_row(
                "SELECT MAX(COALESCE((SELECT MAX(version) FROM knowledge_versions WHERE domain=?1),0),COALESCE((SELECT value FROM schema_meta WHERE domain=?1 AND key='knowledge_sequence'),0))",
                [domain.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| "store_failed")?;
        let version = previous + 1;
        let (max, overlap) = chunk_params(chunking)?;
        let sources: Vec<Value> = docs
            .iter()
            .map(|d| json!({"file":d.file,"content_ref":d.content,"doc_version":plugness_ir::canonical::sha256_hex(d.content.as_bytes())}))
            .collect();
        let params = json!({"index_version":version,"sources":sources,"params":{"strategy":chunking["strategy"].as_str().unwrap_or("lines"),"max_lines":max,"overlap_lines":overlap,"mode":mode,"name":name}});
        let call = |operation: &str, params: &Value| {
            crate::external_backend::call(root, document, "index", operation, domain, params)
                .map_err(|e| e.reason)
        };
        let built = match call("build", &params) {
            // Left over from a build that ended before its version was recorded.
            Err("conflict") => {
                call("drop", &json!({"index_version":version}))?;
                call("build", &params)
            }
            other => other,
        }?;
        let tx = store
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| "store_failed")?;
        let mut result = build_in(&tx, domain, name, docs, chunking, now, Some(version))?;
        tx.commit().map_err(|_| "store_failed")?;
        result["chunks"] = built["chunks"].clone();
        results.push(result);
    }
    Ok(results)
}
/// Search through the configured IndexStore, in the shape of `search`.
#[allow(clippy::too_many_arguments)]
pub fn search_remote(
    root: &Path,
    document: &Value,
    domain: &DomainId,
    version: i64,
    query: &str,
    k: usize,
    snippet_bytes: usize,
    mode: &str,
) -> Result<Vec<Value>> {
    if k == 0 || k > 50 || query.len() > 65536 {
        return Err("invalid_params");
    }
    let answer = crate::external_backend::call(
        root,
        document,
        "index",
        "search",
        domain,
        &json!({"index_version":version,"query":query,"k":k,"params":{"mode":mode}}),
    )
    .map_err(|e| if e.reason == "not_found" { "index_missing" } else { e.reason })?;
    answer["hits"]
        .as_array()
        .ok_or("integrity_error")?
        .iter()
        .take(k)
        .map(|hit| {
            let file = hit["file"].as_str().ok_or("integrity_error")?;
            if file.parse::<plugness_types::ProjectPath>().is_err() || !hit["score"].is_i64() {
                return Err("integrity_error");
            }
            let mut text = hit["snippet"].as_str().ok_or("integrity_error")?.to_owned();
            let mut end = snippet_bytes.min(text.len());
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            Ok(json!({"doc_id":hit["doc_id"],"version":hit["doc_version"],"chunk_id":hit["chunk_id"],"location":{"file":file,"line_start":hit["line_start"],"line_end":hit["line_end"]},"snippet":text,"score":hit["score"]}))
        })
        .collect()
}
fn build_in(
    tx: &rusqlite::Transaction<'_>,
    domain: &DomainId,
    name: &str,
    documents: &[Document],
    chunking: &Value,
    now: i64,
    requested: Option<i64>,
) -> Result<Value> {
    let (max, overlap) = chunk_params(chunking)?;
    let mut docs = documents.to_vec();
    docs.sort_by(|a, b| (&a.source_id, &a.file).cmp(&(&b.source_id, &b.file)));
    if docs
        .windows(2)
        .any(|w| w[0].file == w[1].file && w[0].source_id == w[1].source_id)
    {
        return Err("duplicate_source");
    }
    let mut chunks = Vec::new();
    for doc in &docs {
        if doc.file.parse::<plugness_types::ProjectPath>().is_err() || doc.content.contains('\0') {
            return Err("invalid_source");
        }
        let hash = plugness_ir::canonical::sha256_hex(doc.content.as_bytes());
        let doc_id = plugness_ir::canonical::sha256_hex(
            format!("{}:{}", doc.source_id, doc.file).as_bytes(),
        );
        let lines: Vec<_> = doc.content.lines().collect();
        let mut start = 0;
        while start < lines.len() {
            let hard_end = (start + max).min(lines.len());
            let end = if hard_end < lines.len() {
                match chunking["strategy"].as_str().unwrap_or("lines") {
                    "paragraphs" => (start + overlap + 1..hard_end)
                        .rev()
                        .find(|i| lines[*i].trim().is_empty())
                        .map_or(hard_end, |i| i + 1),
                    "headings" => (start + overlap + 1..hard_end)
                        .rev()
                        .find(|i| lines[*i].starts_with('#'))
                        .unwrap_or(hard_end),
                    _ => hard_end,
                }
            } else {
                hard_end
            };
            chunks.push(json!({"doc_id":doc_id,"version":hash,"file":doc.file,"line_start":start+1,"line_end":end,"chunk_id":format!("{doc_id}:{start}"),"text":lines[start..end].join("\n")}));
            if end == lines.len() {
                break;
            }
            start = end - overlap;
        }
    }
    let index_id=plugness_ir::canonical::sha256_hex(&plugness_ir::canonical::to_vec(&json!({"chunking":{"strategy":chunking["strategy"].as_str().unwrap_or("lines"),"max_lines":max,"overlap_lines":overlap},"chunks":chunks})).map_err(|_| "invalid_source")?);
    let previous:i64 = tx.query_row(
            "SELECT MAX(COALESCE(MAX(version),0),COALESCE((SELECT value FROM schema_meta WHERE domain=?1 AND key='knowledge_sequence'),0)) FROM knowledge_versions WHERE domain=?1",
            [domain.as_str()],
            |r| r.get(0),
        )
        .map_err(|_| "store_failed")?;
    let version = requested.unwrap_or(previous.checked_add(1).ok_or("invalid_version")?);
    if version <= previous || version > plugness_ir::canonical::MAX_SAFE_INTEGER {
        return Err("conflict");
    }
    tx.execute("INSERT INTO schema_meta(domain,key,value) VALUES(?1,'knowledge_sequence',?2) ON CONFLICT(domain,key) DO UPDATE SET value=excluded.value",params![domain.as_str(),version]).map_err(|_|"store_failed")?;
    tx.execute("INSERT INTO knowledge_versions(domain,name,version,index_id,documents,chunks,created) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![domain.as_str(),name,version,index_id,docs.len(),chunks.len(),now]).map_err(|_| "conflict")?;
    for c in &chunks {
        tx.execute("INSERT INTO knowledge_fts(domain,index_version,doc_id,doc_version,chunk_id,path,line_start,line_end,body) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![domain.as_str(),version,c["doc_id"].as_str(),c["version"].as_str(),c["chunk_id"].as_str(),c["file"].as_str(),c["line_start"].as_i64(),c["line_end"].as_i64(),c["text"].as_str()]).map_err(|_| "store_failed")?;
    }
    crate::trail_store::append_in(tx,domain,&plugness_ir::trail_record::Event{kind:"index_build".into(),time:now,session:None,task:None,attempt:None,actor:"operator".into(),live_revision:0,payload:json!({"version":version,"index_id":index_id,"chunks":chunks.len(),"sources":docs.len(),"operator":"operator"})}).map_err(|_| "trail_write_failed")?;
    tx.execute("INSERT INTO knowledge_current(domain,name,version) VALUES(?1,?2,?3) ON CONFLICT(domain,name) DO UPDATE SET version=excluded.version",params![domain.as_str(),name,version]).map_err(|_| "store_failed")?;
    Ok(
        json!({"index_version":version.to_string(),"index_id":index_id,"documents":docs.len(),"chunks":chunks.len()}),
    )
}
pub fn search(
    store: &Store,
    domain: &DomainId,
    version: i64,
    query: &str,
    k: usize,
    snippet_bytes: usize,
) -> Result<Vec<Value>> {
    store.check_domain(domain).map_err(|_| "domain_mismatch")?;
    crate::failpoints::hit("FP-IDX-SEARCH").map_err(|_| "reader_failure")?;
    let exists: bool = store
        .connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM knowledge_versions WHERE domain=?1 AND version=?2)",
            params![domain.as_str(), version],
            |r| r.get(0),
        )
        .map_err(|_| "reader_failure")?;
    if !exists {
        return Err("index_missing");
    }
    if k == 0 || k > 50 || query.len() > 65536 {
        return Err("invalid_params");
    }
    // Quote every Unicode word; FTS operators and punctuation never become syntax.
    let terms: Vec<_> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| format!("\"{s}\""))
        .collect();
    if terms.is_empty() {
        return Ok(vec![]);
    }
    // FTS5's bm25 corpus statistics span every version and Domain in one table.
    // Use MATCH for keyword retrieval, then version-independent term coverage.
    use unicode_normalization::UnicodeNormalization;
    let normalize = |s: &str| {
        s.nfkd()
            .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let query_words: std::collections::BTreeSet<_> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(normalize)
        .collect();
    let mut stmt=store.connection.prepare("SELECT doc_id,doc_version,chunk_id,path,line_start,line_end,body FROM knowledge_fts WHERE knowledge_fts MATCH ?1 AND domain=?2 AND index_version=?3 ORDER BY doc_id,chunk_id").map_err(|_| "reader_failure")?;
    let rows=stmt.query_map(params![terms.join(" OR "),domain.as_str(),version],|r|{
        let mut text:String=r.get(6)?;
        let words:std::collections::BTreeSet<_>=text.split(|c:char|!c.is_alphanumeric()).filter(|s|!s.is_empty()).map(normalize).collect();
        let score=(1000*query_words.intersection(&words).count()/query_words.len()) as i64;
        let mut end=snippet_bytes.min(text.len()); while !text.is_char_boundary(end){end-=1;} text.truncate(end);
        Ok(json!({"doc_id":r.get::<_,String>(0)?,"version":r.get::<_,String>(1)?,"chunk_id":r.get::<_,String>(2)?,"location":{"file":r.get::<_,String>(3)?,"line_start":r.get::<_,i64>(4)?,"line_end":r.get::<_,i64>(5)?},"snippet":text,"score":score}))
    }).map_err(|_| "reader_failure")?;
    let mut hits = rows
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| "reader_failure")?;
    hits.sort_by(|a, b| {
        b["score"]
            .as_i64()
            .cmp(&a["score"].as_i64())
            .then_with(|| a["doc_id"].as_str().cmp(&b["doc_id"].as_str()))
            .then_with(|| a["chunk_id"].as_str().cmp(&b["chunk_id"].as_str()))
    });
    hits.truncate(k);
    Ok(hits)
}
pub fn drop_version(store: &mut Store, domain: &DomainId, version: i64, now: i64) -> Result<()> {
    store.check_domain(domain).map_err(|_| "domain_mismatch")?;
    let tx = store
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| "store_failed")?;
    let pinned:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM knowledge_pins p LEFT JOIN attempts a ON a.domain=p.domain AND a.session_id=p.session LEFT JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE p.domain=?1 AND p.version=?2 AND (a.session_id IS NULL OR t.state IN ('claimed','running','waiting','checking','reconcile','cancelling')))",params![domain.as_str(),version],|r|r.get(0)).map_err(|_| "store_failed")?;
    if pinned {
        return Err("PLG-9072");
    }
    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM knowledge_versions WHERE domain=?1 AND version=?2)",
            params![domain.as_str(), version],
            |r| r.get(0),
        )
        .map_err(|_| "store_failed")?;
    if !exists {
        return Err("index_missing");
    }
    crate::trail_store::append_in(
        &tx,
        domain,
        &plugness_ir::trail_record::Event {
            kind: "index_build".into(),
            time: now,
            session: None,
            task: None,
            attempt: None,
            actor: "operator".into(),
            live_revision: 0,
            payload: json!({"version":version,"index_id":"dropped","chunks":0,"operation":"drop"}),
        },
    )
    .map_err(|_| "trail_write_failed")?;
    for table in ["knowledge_pins", "knowledge_current", "knowledge_versions"] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE domain=?1 AND version=?2"),
            params![domain.as_str(), version],
        )
        .map_err(|_| "store_failed")?;
    }
    tx.execute(
        "DELETE FROM knowledge_fts WHERE domain=?1 AND index_version=?2",
        params![domain.as_str(), version],
    )
    .map_err(|_| "store_failed")?;
    tx.commit().map_err(|_| "store_failed")
}
pub fn read_sources(root: &Path, spec: &Value) -> Result<(Vec<Document>, Vec<String>)> {
    let groups = spec["sources"].as_array().ok_or("invalid_sources")?;
    let mut selections = vec![];
    for group in groups {
        let id = group["id"].as_str().ok_or("invalid_sources")?.to_owned();
        let patterns = group["paths"].as_array().ok_or("invalid_sources")?;
        let paths = patterns
            .iter()
            .map(|v| glob(v.as_str().ok_or("invalid_sources")?))
            .collect::<Result<Vec<_>>>()?;
        let excludes = group["exclude"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .map(|v| glob(v.as_str().ok_or("invalid_sources")?))
            .collect::<Result<Vec<_>>>()?;
        let prefixes = patterns
            .iter()
            .map(|v| {
                let p = v
                    .as_str()
                    .unwrap()
                    .strip_prefix("./")
                    .unwrap_or(v.as_str().unwrap());
                let prefix = p.split(['*', '?']).next().unwrap_or("");
                prefix
                    .rsplit_once('/')
                    .map(|(d, _)| d)
                    .unwrap_or("")
                    .to_owned()
            })
            .collect::<Vec<_>>();
        selections.push((id, paths, excludes, prefixes));
    }
    let max = spec["max_file_bytes"].as_u64().unwrap_or(1048576);
    type Selection = (String, Vec<regex::Regex>, Vec<regex::Regex>, Vec<String>);
    fn walk(
        root: &Path,
        dir: &Path,
        groups: &[Selection],
        max: u64,
        out: &mut Vec<Document>,
        skipped: &mut Vec<String>,
        count: &mut usize,
    ) -> Result<()> {
        for entry in std::fs::read_dir(dir).map_err(|_| "source_unreadable")? {
            let entry = entry.map_err(|_| "source_unreadable")?;
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .map_err(|_| "source_outside_root")?
                .to_string_lossy()
                .replace('\\', "/");
            if rel == ".git" || rel == ".plugness" {
                continue;
            }
            *count += 1;
            if *count > 100000 {
                return Err("source_limit");
            }
            let ty = entry.file_type().map_err(|_| "source_unreadable")?;
            let selected: Vec<_> = groups
                .iter()
                .filter(|(_, paths, exclude, _)| {
                    paths.iter().any(|r| r.is_match(&rel))
                        && !exclude.iter().any(|r| r.is_match(&rel))
                })
                .collect();
            let descend = groups.iter().any(|(_, _, _, prefixes)| {
                prefixes.iter().any(|p| {
                    p.is_empty()
                        || p == &rel
                        || p.starts_with(&format!("{rel}/"))
                        || rel.starts_with(&format!("{p}/"))
                })
            });
            let linked = ty.is_symlink();
            #[cfg(windows)]
            let linked = {
                use std::os::windows::fs::MetadataExt;
                linked
                    || entry
                        .metadata()
                        .map_err(|_| "source_unreadable")?
                        .file_attributes()
                        & 0x400
                        != 0
            };
            if linked {
                if !selected.is_empty() || descend {
                    return Err("source_symlink");
                }
                continue;
            }
            if ty.is_dir() && descend {
                walk(root, &path, groups, max, out, skipped, count)?;
            } else if ty.is_file() && !selected.is_empty() {
                if entry.metadata().map_err(|_| "source_unreadable")?.len() > max {
                    skipped.push(rel);
                    continue;
                }
                let project = rel.parse().map_err(|_| "source_outside_root")?;
                let (_, bytes) = crate::source_reader::read_bytes(root, &project, max)
                    .map_err(|_| "source_unreadable")?;
                let content = String::from_utf8(bytes).map_err(|_| "source_not_text")?;
                for (id, _, _, _) in selected {
                    out.push(Document {
                        source_id: id.clone(),
                        file: rel.clone(),
                        content: content.clone(),
                    });
                }
                if out.iter().map(|d| d.content.len()).sum::<usize>() > 64 * 1024 * 1024 {
                    return Err("source_limit");
                }
            }
        }
        Ok(())
    }
    let root = root.canonicalize().map_err(|_| "source_unreadable")?;
    let mut docs = vec![];
    let mut skipped = vec![];
    walk(
        &root,
        &root,
        &selections,
        max,
        &mut docs,
        &mut skipped,
        &mut 0,
    )?;
    skipped.sort();
    Ok((docs, skipped))
}
fn glob(pattern: &str) -> Result<regex::Regex> {
    let p = pattern.strip_prefix("./").unwrap_or(pattern);
    if p.starts_with('/') || p.contains('\\') || p.split('/').any(|s| s == "..") || p.contains(':')
    {
        return Err("source_outside_root");
    }
    let mut out = String::from("^");
    let mut chars = p.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => {
                if chars.peek() == Some(&'*') {
                    chars.next();
                    if chars.peek() == Some(&'/') {
                        chars.next();
                        out.push_str("(?:.*/)?");
                    } else {
                        out.push_str(".*");
                    }
                } else {
                    out.push_str("[^/]*");
                }
            }
            '?' => out.push_str("[^/]"),
            _ => out.push_str(&regex::escape(&c.to_string())),
        }
    }
    out.push('$');
    regex::Regex::new(&out).map_err(|_| "invalid_sources")
}
pub struct Index {
    pub store: Store,
}
impl Adapter for Index {
    fn interface(&self) -> &'static str {
        "IndexStore"
    }
    fn name(&self) -> &'static str {
        "sqlite"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["build", "search", "versions", "drop"]
    }
    fn call(&mut self, d: &DomainId, op: &str, p: &Value, deadline: Instant) -> backend::Result {
        backend::checkpoint(deadline)?;
        self.store
            .check_domain(d)
            .map_err(|_| Error::new("invalid_argument"))?;
        self.store
            .connection
            .busy_timeout(deadline.saturating_duration_since(Instant::now()))?;
        let version = || {
            p["index_version"]
                .as_i64()
                .or_else(|| p["index_version"].as_str().and_then(|s| s.parse().ok()))
                .ok_or(Error::new("invalid_argument"))
        };
        let result = match op {
            "build" => {
                let docs = p["sources"]
                    .as_array()
                    .ok_or(Error::new("invalid_argument"))?
                    .iter()
                    .map(|s| {
                        Ok(Document {
                            source_id: s["source_id"].as_str().unwrap_or("default").into(),
                            file: backend::string(s, "file")?.into(),
                            content: backend::string(s, "content_ref")?.into(),
                        })
                    })
                    .collect::<std::result::Result<Vec<_>, Error>>()?;
                build(
                    &mut self.store,
                    d,
                    "default",
                    &docs,
                    &p["params"],
                    0,
                    Some(version()?),
                )
            }
            "search" => search(
                &self.store,
                d,
                version()?,
                backend::string(p, "query")?,
                p["k"].as_u64().unwrap_or(5) as usize,
                p["params"]["snippet_bytes"].as_u64().unwrap_or(1024) as usize,
            )
            .map(|hits| json!({"hits":hits})),
            "versions" => {
                let mut stmt = self.store.connection.prepare(
                    "SELECT version FROM knowledge_versions WHERE domain=?1 ORDER BY version",
                )?;
                let versions = stmt
                    .query_map([d.as_str()], |r| r.get::<_, i64>(0))?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(json!({"index_versions":versions}))
            }
            "drop" => drop_version(&mut self.store, d, version()?, 0).map(|()| json!({"ok":true})),
            _ => return Err(Error::new("unsupported")),
        };
        backend::checkpoint(deadline)?;
        result.map_err(|r| {
            Error::new(match r {
                "index_missing" => "not_found",
                "conflict" => "conflict",
                "PLG-9072" => "referenced",
                _ => "invalid_argument",
            })
        })
    }
}
