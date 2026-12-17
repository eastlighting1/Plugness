//! Default file LiveStore. The caller must authorize keys against LiveSchema;
//! this adapter provides scoped integrity, CAS, locking and crash recovery only.
use crate::backend::{self, Adapter, Error};

use plugness_ir::{
    canonical,
    live_document::{Document, Scope},
    live_history::History,
};
use plugness_platform::{DirectoryBinding, PrivateDirectory};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

const FILE_LIMIT: usize = 1024 * 1024;
const HISTORY_LIMIT: usize = 16 * FILE_LIMIT;
pub struct Files {
    live: PrivateDirectory,
}
fn bad() -> Error {
    Error::new("integrity_error")
}
fn io(_: std::io::Error) -> Error {
    Error::new("backend_unavailable")
}
fn bytes(value: &Value) -> Result<Vec<u8>, Error> {
    canonical::to_vec(value).map_err(|_| bad())
}
fn read(dir: &PrivateDirectory, name: &str, limit: usize) -> Result<Option<Vec<u8>>, Error> {
    match fs::symlink_metadata(dir.path().join(name)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(e)),
        Ok(_) => (),
    }
    let file = dir.open_file(name).map_err(io)?;
    if file.metadata().map_err(io)?.len() > limit as u64 {
        return Err(bad());
    }
    let mut out = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut out)
        .map_err(io)?;
    if out.len() > limit {
        return Err(bad());
    }
    Ok(Some(out))
}
// Another writer may initialize the same directory before us. Reopen
// through the private-directory checks, never trust an existing path.
fn private_directory(path: &Path) -> std::io::Result<PrivateDirectory> {
    match PrivateDirectory::create(path) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => PrivateDirectory::open(path)
            .or_else(|_| {
                restore_private(path)?;
                PrivateDirectory::open(path)
            }),
        result => result,
    }
}
/// Copying a project drops the protected permissions of its Live files and
/// leaves inherited ones. Tighten them again, as `private_state` does for the
/// state subtree. Links, hard links and objects of another owner are refused.
/// Contents come first: tightening a directory makes loose children inherit
/// owner-only access, which the private-file check does not accept. It also
/// means that an interrupted pass is repeated next time.
fn restore_private(path: &Path) -> std::io::Result<()> {
    let binding = DirectoryBinding::open(path)?;
    for entry in fs::read_dir(binding.path())? {
        let entry = entry?;
        let child = path.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            if ["domain", "session"].iter().any(|name| entry.file_name() == *name) {
                restore_private(&child)?;
            }
            continue;
        }
        match plugness_platform::restrict_owned_path(&child, false) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            result => result?,
        }
    }
    drop(binding);
    plugness_platform::restrict_owned_path(path, true)
}

impl Files {
    /// Remove only regular temporary files in the three private Live folders,
    /// older than this exclusive lock acquisition. Never follows a link or
    /// treats the committed pending journal as a disposable temporary file.
    pub fn remove_stale_temps(&mut self) -> Result<usize, Error> {
        let deadline = Instant::now() + Duration::from_secs(2);
        let _lock = self.lock(deadline)?;
        let cutoff = std::time::SystemTime::now();
        let mut count = 0;
        for path in [
            self.live.path().to_path_buf(),
            self.live.path().join("domain"),
            self.live.path().join("session"),
        ] {
            let directory = PrivateDirectory::open(&path).map_err(io)?;
            for item in fs::read_dir(directory.path()).map_err(io)? {
                backend::checkpoint(deadline)?;
                let item = item.map_err(io)?;
                let name = item.file_name().into_string().map_err(|_| bad())?;
                if !name.ends_with(".tmp") {
                    continue;
                }
                let file = directory.open_file(&name).map_err(io)?;
                let metadata = file.metadata().map_err(io)?;
                if !metadata.is_file() {
                    return Err(bad());
                }
                if metadata.modified().map_err(io)? <= cutoff {
                    drop(file);
                    fs::remove_file(directory.path().join(&name)).map_err(io)?;
                    count += 1;
                }
            }
        }
        Ok(count)
    }
    pub(crate) fn operator_lock(&self) -> Result<plugness_platform::PrivateLock, Error> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            backend::checkpoint(deadline)?;
            match self.live.lock_file(".operator.lock") {
                Ok(file) => return Ok(file),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(e) => return Err(io(e)),
            }
        }
    }
    pub fn open(root: &Path) -> Result<Self, Error> {
        let root = DirectoryBinding::open(root).map_err(io)?;
        crate::apply_backup::parents(root.path(), ".plugness", true).map_err(|_| bad())?;
        let path = root.path().join(".plugness/live");
        #[cfg(windows)]
        let path = {
            use std::os::windows::ffi::{OsStrExt, OsStringExt};
            let text: Vec<u16> = path.as_os_str().encode_wide().collect();
            std::path::PathBuf::from(std::ffi::OsString::from_wide(
                text.strip_prefix(&[92, 92, 63, 92]).unwrap_or(&text),
            ))
        };
        let live = private_directory(&path).map_err(io)?;
        let files = Self { live };
        // Child directory handles must not overlap another writer's atomic
        // rename on Windows. Use the same lock as Live reads and commits.
        let _lock = files.lock(Instant::now() + Duration::from_secs(2))?;
        for child in ["domain", "session"] {
            private_directory(&path.join(child)).map_err(io)?;
        }
        Ok(files)
    }
    fn scope(domain: &DomainId, p: &Value) -> Result<Scope, Error> {
        let id = backend::string(p, "id")?;
        let session = match backend::string(p, "scope")? {
            "domain" if id == domain.as_str() => None,
            "session" => Some(id.to_owned()),
            _ => return Err(Error::new("invalid_argument")),
        };
        let scope = Scope {
            domain: domain.clone(),
            session,
        };
        scope
            .validate()
            .map_err(|_| Error::new("invalid_argument"))?;
        Ok(scope)
    }
    fn location(&self, scope: &Scope) -> Result<(PrivateDirectory, String), Error> {
        let (kind, id) = match &scope.session {
            Some(id) => ("session", id.as_str()),
            None => ("domain", scope.domain.as_str()),
        };
        Ok((
            PrivateDirectory::open(&self.live.path().join(kind)).map_err(io)?,
            format!("{id}.yaml"),
        ))
    }
    fn document(&self, scope: &Scope) -> Result<Option<(Value, Vec<u8>)>, Error> {
        let (dir, name) = self.location(scope)?;
        read(&dir, &name, FILE_LIMIT)?
            .map(|b| {
                let value = crate::live_yaml::decode(&b).map_err(|_| bad())?;
                Document::parse(&value, scope).map_err(|_| bad())?;
                Ok((value, b))
            })
            .transpose()
    }
    fn history(&self) -> Result<Vec<u8>, Error> {
        let b = read(&self.live, "history.jsonl", HISTORY_LIMIT)?.unwrap_or_default();
        History::parse(&b).map_err(|_| bad())?;
        Ok(b)
    }
    fn checked(&self, scope: &Scope, history: &History) -> Result<Option<(Value, Vec<u8>)>, Error> {
        let doc = self.document(scope)?;
        match (doc.as_ref(), history.latest(scope)) {
            (None, None) => (),
            (None, Some(e)) if e.op == plugness_ir::live_history::Operation::RemoveScope => (),
            (Some((v, _)), Some(e))
                if v["revision"].as_u64() == Some(e.rev)
                    && v["sha256"] == e.file_sha256.as_str() => {}
            _ => return Err(bad()),
        }
        Ok(doc)
    }
    fn lock(&self, deadline: Instant) -> Result<plugness_platform::PrivateLock, Error> {
        loop {
            backend::checkpoint(deadline)?;
            match self.live.lock_file(".lock") {
                Ok(file) => return Ok(file),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(2))
                }
                Err(e) => return Err(io(e)),
            }
        }
    }
    fn write(&self, domain: &DomainId, p: &Value, deadline: Instant) -> backend::Result {
        if read(&self.live, ".pending.json", 3 * FILE_LIMIT)?.is_some() {
            return Err(bad());
        }
        let scope = Self::scope(domain, p)?;
        let old_history = self.history()?;
        let history = History::parse(&old_history).map_err(|_| bad())?;
        let previous = self.checked(&scope, &history)?;
        let revision = previous
            .as_ref()
            .and_then(|(v, _)| v["revision"].as_u64())
            .unwrap_or(0);
        if p["expected_revision"].as_u64() != Some(revision) {
            return Err(Error::new("conflict"));
        }
        let next = history.revision() + 1;
        let values = &p["values"];
        let digest = canonical::hash(values).map_err(|_| Error::new("invalid_argument"))?;
        let entry = &p["history_entry"];
        let mut updated = old_history.clone();
        updated.extend(bytes(entry)?);
        updated.push(b'\n');
        let parsed = History::parse(&updated).map_err(|_| Error::new("invalid_argument"))?;
        let last = parsed.entries().last().ok_or_else(bad)?;
        if last.scope != scope
            || last.rev != next
            || last.verify_values(values).is_err()
            || last.op == plugness_ir::live_history::Operation::RemoveScope
        {
            return Err(Error::new("invalid_argument"));
        }
        let mut approvals = previous
            .as_ref()
            .map(|(v, _)| v["approvals"].clone())
            .unwrap_or(json!({}));
        let map = values.as_object().ok_or(Error::new("invalid_argument"))?;
        approvals
            .as_object_mut()
            .ok_or_else(bad)?
            .retain(|key, _| map.contains_key(key));
        for key in last.keys.keys() {
            approvals.as_object_mut().ok_or_else(bad)?.remove(key);
            if map.contains_key(key) {
                if let Some(id) = &last.approval_id {
                    approvals[key] = json!(id);
                }
            }
        }
        let document = json!({"plugness_live":1,"scope":scope.to_value(),"revision":next,"sha256":digest,"updated":last.time,"values":values,"approvals":approvals});
        Document::parse(&document, &scope).map_err(|_| Error::new("invalid_argument"))?;
        let document_bytes = bytes(&document)?;
        if document_bytes.len() > FILE_LIMIT {
            return Err(Error::new("invalid_argument"));
        }
        let pending = json!({"scope":scope.to_value(),"history_sha256":canonical::sha256_hex(&old_history),"previous_sha256":previous.as_ref().map(|(_,b)|canonical::sha256_hex(b)),"document":document,"entry":entry});
        let pending_bytes = bytes(&pending)?;
        if pending_bytes.len() > 3 * FILE_LIMIT {
            return Err(Error::new("invalid_argument"));
        }
        backend::checkpoint(deadline)?;
        self.live
            .replace_file(".pending.json", &pending_bytes)
            .map_err(io)?;
        let (dir, name) = self.location(&scope)?;
        backend::checkpoint(deadline)?;
        crate::failpoints::hit("FP-LIV-WIN").map_err(|f| Error::new(f.reason()))?;
        dir.replace_file(&name, &document_bytes).map_err(io)?;
        crate::failpoints::hit("FP-LIV-RENAME").map_err(|f| Error::new(f.reason()))?;
        drop(dir);
        backend::checkpoint(deadline)?;
        self.live
            .replace_file("history.jsonl", &updated)
            .map_err(io)?;
        fs::remove_file(self.live.path().join(".pending.json")).map_err(io)?;
        Ok(json!({"revision":next}))
    }
    fn recover(&self, domain: &DomainId, deadline: Instant) -> backend::Result {
        let Some(raw) = read(&self.live, ".pending.json", 3 * FILE_LIMIT)? else {
            return self.recover_unjournaled(domain, deadline).or_else(|error| {
                if error.reason == "integrity_error" {
                    self.rebuild_from_history(domain, deadline)
                } else {
                    Err(error)
                }
            });
        };
        let p = plugness_ir::document::parse_unique_json(&raw).map_err(|_| bad())?;
        let scope = Scope::parse(&p["scope"]).map_err(|_| bad())?;
        if scope.domain != *domain {
            return Err(Error::new("conflict"));
        }
        let document = Document::parse(&p["document"], &scope).map_err(|_| bad())?;
        let history = self.history()?;
        let parsed = History::parse(&history).map_err(|_| bad())?;
        let current = self.document(&scope)?;
        let actual = current.as_ref().map(|(_, b)| canonical::sha256_hex(b));
        let desired = bytes(&p["document"])?;
        let is_new = actual.as_deref() == Some(canonical::sha256_hex(&desired).as_str());
        let mut repaired = 0;
        if p["history_sha256"] == canonical::sha256_hex(&history) {
            if is_new {
                let mut updated = history.clone();
                updated.extend(bytes(&p["entry"])?);
                updated.push(b'\n');
                let h = History::parse(&updated).map_err(|_| bad())?;
                let e = h.entries().last().ok_or_else(bad)?;
                if e.scope != scope
                    || e.rev != document.revision
                    || e.verify_values(&p["document"]["values"]).is_err()
                {
                    return Err(bad());
                }
                backend::checkpoint(deadline)?;
                self.live
                    .replace_file("history.jsonl", &updated)
                    .map_err(io)?;
                repaired = 1;
            } else if json!(actual) != p["previous_sha256"] {
                return Err(bad());
            }
        } else if !is_new
            || parsed
                .latest(&scope)
                .is_none_or(|e| e.rev != document.revision || e.file_sha256 != document.sha256)
        {
            return Err(bad());
        }
        backend::checkpoint(deadline)?;
        fs::remove_file(self.live.path().join(".pending.json")).map_err(io)?;
        Ok(json!({"removed_temp_files":1,"repaired_entries":repaired}))
    }
    fn rebuild_from_history(&self, domain: &DomainId, deadline: Instant) -> backend::Result {
        use plugness_ir::live_history::Operation;
        let raw = self.history()?;
        let history = History::parse(&raw).map_err(|_| bad())?;
        // Rebuild only when every original change is present and reproduces each
        // committed digest. Masked/incomplete histories are never guessed.
        let mut states =
            std::collections::BTreeMap::<String, (Scope, Value, Value, u64, i64)>::new();
        for entry in history
            .entries()
            .iter()
            .filter(|e| &e.scope.domain == domain)
        {
            let key = canonical::hash(&entry.scope.to_value()).map_err(|_| bad())?;
            let state = states
                .entry(key)
                .or_insert_with(|| (entry.scope.clone(), json!({}), json!({}), 0, 0));
            if entry.op == Operation::RemoveScope {
                state.1 = json!({});
                state.2 = json!({});
            }
            for (key, change) in &entry.keys {
                if state.1.get(key).unwrap_or(&Value::Null) != &change.before {
                    return Err(bad());
                }
                state.2.as_object_mut().ok_or_else(bad)?.remove(key);
                if entry.op == Operation::Unset {
                    state.1.as_object_mut().ok_or_else(bad)?.remove(key);
                } else {
                    state.1[key] = change.after.clone();
                    if let Some(id) = &entry.approval_id {
                        state.2[key] = json!(id);
                    }
                }
            }
            entry.verify_values(&state.1).map_err(|_| bad())?;
            state.3 = entry.rev;
            state.4 = entry.time;
        }
        if states.is_empty() {
            return Err(bad());
        }
        let mut repaired = 0;
        for (_, (scope, values, approvals, revision, updated)) in states {
            let digest = canonical::hash(&values).map_err(|_| bad())?;
            let document = json!({"plugness_live":1,"scope":scope.to_value(),"revision":revision,"sha256":digest,"updated":updated,"values":values,"approvals":approvals});
            Document::parse(&document, &scope).map_err(|_| bad())?;
            let (dir, name) = self.location(&scope)?;
            let correct = self
                .document(&scope)
                .ok()
                .flatten()
                .is_some_and(|(v, _)| v == document);
            if !correct {
                backend::checkpoint(deadline)?;
                dir.replace_file(&name, &bytes(&document)?).map_err(io)?;
                repaired += 1;
            }
        }
        Ok(json!({"removed_temp_files":0,"repaired_entries":repaired,"rebuilt_from_history":true}))
    }
    fn recover_unjournaled(&self, domain: &DomainId, deadline: Instant) -> backend::Result {
        let mut raw = self.history()?;
        let history = History::parse(&raw).map_err(|_| bad())?;
        let mut ahead = None;
        let mut count = 0usize;
        for kind in ["domain", "session"] {
            let directory = PrivateDirectory::open(&self.live.path().join(kind)).map_err(io)?;
            for item in fs::read_dir(directory.path()).map_err(io)? {
                backend::checkpoint(deadline)?;
                count += 1;
                if count > 4096 {
                    return Err(bad());
                }
                let item = item.map_err(io)?;
                let name = item.file_name().into_string().map_err(|_| bad())?;
                if !name.ends_with(".yaml") {
                    return Err(bad());
                }
                let content = read(&directory, &name, FILE_LIMIT)?.ok_or_else(bad)?;
                let value = crate::live_yaml::decode(&content).map_err(|_| bad())?;
                let scope = Scope::parse(&value["scope"]).map_err(|_| bad())?;
                let expected = match (&scope.session, kind) {
                    (Some(id), "session") => format!("{id}.yaml"),
                    (None, "domain") => format!("{}.yaml", scope.domain.as_str()),
                    _ => return Err(bad()),
                };
                if expected != name {
                    return Err(bad());
                }
                let document = Document::parse(&value, &scope).map_err(|_| bad())?;
                if history
                    .latest(&scope)
                    .is_some_and(|e| e.rev == document.revision && e.file_sha256 == document.sha256)
                {
                    continue;
                }
                if scope.domain != *domain
                    || document.revision != history.revision() + 1
                    || ahead.is_some()
                {
                    return Err(bad());
                }
                ahead = Some((scope, document));
            }
        }
        let Some((scope, document)) = ahead else {
            return Ok(json!({"removed_temp_files":0,"repaired_entries":0}));
        };
        let entry = json!({"rev":document.revision,"time":document.updated,"scope":scope.to_value(),"actor":"plugness-recovery","op":"recovered","keys":{},"approval_id":null,"file_sha256":document.sha256.as_str()});
        raw.extend(bytes(&entry)?);
        raw.push(b'\n');
        History::parse(&raw).map_err(|_| bad())?;
        backend::checkpoint(deadline)?;
        self.live.replace_file("history.jsonl", &raw).map_err(io)?;
        Ok(json!({"removed_temp_files":0,"repaired_entries":1}))
    }
}
impl Adapter for Files {
    fn interface(&self) -> &'static str {
        "LiveStore"
    }
    fn name(&self) -> &'static str {
        "files"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["read", "write", "revision", "history_read", "recover"]
    }
    fn call(
        &mut self,
        domain: &DomainId,
        op: &str,
        p: &Value,
        deadline: Instant,
    ) -> backend::Result {
        let _lock = self.lock(deadline.min(Instant::now() + Duration::from_secs(2)))?;
        if op == "recover" {
            return self.recover(domain, deadline);
        }
        if op == "write" {
            return self.write(domain, p, deadline);
        }
        if read(&self.live, ".pending.json", 3 * FILE_LIMIT)?.is_some() {
            return Err(bad());
        }
        let raw = self.history()?;
        let history = History::parse(&raw).map_err(|_| bad())?;
        match op {
            "revision" => Ok(json!({"revision":history.revision()})),
            "history_read" => {
                let from = p["from_revision"]
                    .as_u64()
                    .ok_or(Error::new("invalid_argument"))?;
                let limit = p["limit"]
                    .as_u64()
                    .filter(|n| *n <= 1000)
                    .ok_or(Error::new("invalid_argument"))? as usize;
                let entries = raw
                    .split(|b| *b == b'\n')
                    .filter(|b| !b.is_empty())
                    .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
                    .filter(|v| {
                        v["scope"]["domain"] == domain.as_str()
                            && v["rev"].as_u64().is_some_and(|rev| rev >= from)
                    })
                    .take(limit)
                    .collect::<Vec<_>>();
                Ok(json!({"entries":entries}))
            }
            "read" => {
                let scope = Self::scope(domain, p)?;
                let doc = self.checked(&scope, &history)?;
                let (revision, values, size) = doc
                    .map(|(v, b)| (v["revision"].clone(), v["values"].clone(), b.len()))
                    .unwrap_or((json!(0), json!({}), 0));
                let (dir, name) = self.location(&scope)?;
                let mtime = fs::metadata(dir.path().join(name))
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|t| t.as_millis() as u64)
                    .unwrap_or(0);
                Ok(
                    json!({"revision":revision,"values":values,"validator":{"size":size,"mtime":mtime,"revision":revision}}),
                )
            }
            _ => Err(Error::new("unsupported")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "plugness-live-files-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&root).unwrap();
            Self(root.canonicalize().unwrap())
        }
    }
    #[test]
    fn concurrent_initialization_reopens_only_private_directories() {
        let fixture = Fixture::new();
        fs::create_dir(fixture.0.join(".plugness")).unwrap();
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    start.wait();
                    Files::open(&fixture.0).unwrap();
                });
            }
        });
        let file = fixture.0.join("not-a-directory");
        fs::write(&file, b"keep").unwrap();
        assert!(private_directory(&file).is_err());
        assert_eq!(fs::read(file).unwrap(), b"keep");
    }
    /// What Explorer, Copy-Item or cp do: new objects with default permissions.
    fn copy_tree(from: &Path, to: &Path) {
        fs::create_dir(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                fs::write(target, fs::read(entry.path()).unwrap()).unwrap();
            }
        }
    }
    #[test]
    fn copied_project_restores_private_live_files_and_keeps_revisions() {
        let original = Fixture::new();
        let mut store = Files::open(&original.0).unwrap();
        call(&mut store, "alpha", "write", write_params("alpha", 1, 0)).unwrap();
        drop(store);
        let parent = Fixture::new();
        let copy = parent.0.join("copy");
        copy_tree(&original.0, &copy);
        let live = original.0.join(".plugness/live");
        assert!(PrivateDirectory::open(&crate::agent_auth::native_path(&live)).is_ok());
        let live = copy.join(".plugness/live");
        assert!(PrivateDirectory::open(&crate::agent_auth::native_path(&live)).is_err());

        let mut store = Files::open(&copy).unwrap();
        store.remove_stale_temps().unwrap();
        let read = json!({"scope":"domain","id":"alpha"});
        assert_eq!(
            call(&mut store, "alpha", "read", read).unwrap()["revision"],
            1
        );
        call(&mut store, "alpha", "write", write_params("alpha", 2, 1)).unwrap();
        for path in [live.clone(), live.join("domain"), live.join("session")] {
            assert!(PrivateDirectory::open(&crate::agent_auth::native_path(&path)).is_ok());
        }
    }
    #[test]
    fn copied_live_directory_with_a_linked_file_is_refused() {
        let fixture = Fixture::new();
        let live = fixture.0.join(".plugness/live");
        fs::create_dir_all(&live).unwrap();
        let outside = fixture.0.join("outside");
        fs::write(&outside, b"keep").unwrap();
        fs::hard_link(&outside, live.join("history.jsonl")).unwrap();
        assert!(Files::open(&fixture.0).is_err());
        assert_eq!(fs::read(outside).unwrap(), b"keep");
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn write_params(domain: &str, revision: u64, expected: u64) -> Value {
        let values = json!({"control.pause":true});
        json!({"scope":"domain","id":domain,"expected_revision":expected,"values":values,"history_entry":{"rev":revision,"time":42,"scope":{"domain":domain,"session":null},"actor":"operator","op":"set","keys":{"control.pause":{"before":null,"after":true}},"approval_id":null,"file_sha256":canonical::hash(&values).unwrap()}})
    }
    fn call(store: &mut Files, domain: &str, op: &str, p: Value) -> backend::Result {
        store.call(
            &domain.parse().unwrap(),
            op,
            &p,
            Instant::now() + Duration::from_secs(2),
        )
    }
    #[test]
    fn cas_global_revision_and_domain_isolation() {
        let fixture = Fixture::new();
        let mut store = Files::open(&fixture.0).unwrap();
        assert_eq!(
            call(
                &mut store,
                "alpha",
                "read",
                json!({"scope":"domain","id":"alpha"})
            )
            .unwrap()["revision"],
            0
        );
        assert_eq!(
            call(&mut store, "alpha", "write", write_params("alpha", 1, 0)).unwrap()["revision"],
            1
        );
        assert_eq!(
            call(&mut store, "alpha", "write", write_params("alpha", 2, 0))
                .unwrap_err()
                .reason,
            "conflict"
        );
        assert_eq!(
            call(&mut store, "beta", "write", write_params("beta", 2, 0)).unwrap()["revision"],
            2
        );
        assert_eq!(
            call(
                &mut store,
                "alpha",
                "read",
                json!({"scope":"domain","id":"alpha"})
            )
            .unwrap()["values"]["control.pause"],
            true
        );
        assert!(
            call(
                &mut store,
                "beta",
                "read",
                json!({"scope":"domain","id":"alpha"})
            )
            .is_err()
        );
        let history = call(
            &mut store,
            "alpha",
            "history_read",
            json!({"from_revision":0,"limit":10}),
        )
        .unwrap();
        assert_eq!(history["entries"].as_array().unwrap().len(), 1);
        assert_eq!(
            call(&mut store, "alpha", "revision", json!({})).unwrap()["revision"],
            2
        );
    }
    #[test]
    fn pending_publication_recovers_once_and_never_ignores_corruption() {
        let fixture = Fixture::new();
        let mut store = Files::open(&fixture.0).unwrap();
        let params = write_params("alpha", 1, 0);
        let scope = Files::scope(&"alpha".parse().unwrap(), &params).unwrap();
        let document = json!({"plugness_live":1,"scope":scope.to_value(),"revision":1,"sha256":canonical::hash(&params["values"]).unwrap(),"updated":42,"values":params["values"],"approvals":{}});
        let pending = json!({"scope":scope.to_value(),"history_sha256":canonical::sha256_hex(b""),"previous_sha256":null,"document":document,"entry":params["history_entry"]});
        store
            .live
            .replace_file(".pending.json", &bytes(&pending).unwrap())
            .unwrap();
        PrivateDirectory::open(&store.live.path().join("domain"))
            .unwrap()
            .replace_file("alpha.yaml", &bytes(&document).unwrap())
            .unwrap();
        assert!(
            call(
                &mut store,
                "alpha",
                "read",
                json!({"scope":"domain","id":"alpha"})
            )
            .is_err()
        );
        assert!(call(&mut store, "beta", "recover", json!({})).is_err());
        assert_eq!(
            call(&mut store, "alpha", "recover", json!({})).unwrap()["repaired_entries"],
            1
        );
        assert_eq!(
            call(&mut store, "alpha", "recover", json!({})).unwrap()["repaired_entries"],
            0
        );
        assert_eq!(
            call(
                &mut store,
                "alpha",
                "read",
                json!({"scope":"domain","id":"alpha"})
            )
            .unwrap()["revision"],
            1
        );
        store.live.replace_file("history.jsonl", b"broken").unwrap();
        assert!(call(&mut store, "alpha", "revision", json!({})).is_err());
    }
    #[test]
    fn operator_lock_contention_waits_for_deadline_and_releases_cleanly() {
        let fixture = Fixture::new();
        let store = Files::open(&fixture.0).unwrap();
        let held = store.operator_lock().unwrap();
        let started = Instant::now();
        let error = match store.operator_lock() {
            Ok(_) => panic!("second operator acquired held lock"),
            Err(error) => error,
        };
        assert_eq!(error.reason, "timeout");
        assert!(started.elapsed() >= Duration::from_secs(2));
        assert!(started.elapsed() < Duration::from_secs(10));
        drop(held);
        assert!(store.operator_lock().is_ok());
    }

    #[test]
    fn deadline_and_os_lock_prevent_publication() {
        let fixture = Fixture::new();
        let mut store = Files::open(&fixture.0).unwrap();
        let domain = "alpha".parse().unwrap();
        assert_eq!(
            store
                .call(
                    &domain,
                    "write",
                    &write_params("alpha", 1, 0),
                    Instant::now()
                )
                .unwrap_err()
                .reason,
            "timeout"
        );
        let lock = store.lock(Instant::now() + Duration::from_secs(1)).unwrap();
        assert_eq!(
            store
                .call(
                    &domain,
                    "write",
                    &write_params("alpha", 1, 0),
                    Instant::now() + Duration::from_millis(20)
                )
                .unwrap_err()
                .reason,
            "timeout"
        );
        drop(lock);
        assert_eq!(
            call(&mut store, "alpha", "revision", json!({})).unwrap()["revision"],
            0
        );
    }
    #[test]
    fn orphaned_single_ahead_file_repairs_but_revision_gap_refuses() {
        let fixture = Fixture::new();
        let mut store = Files::open(&fixture.0).unwrap();
        let params = write_params("alpha", 1, 0);
        let document = json!({"plugness_live":1,"scope":{"domain":"alpha","session":null},"revision":1,"sha256":canonical::hash(&params["values"]).unwrap(),"updated":42,"values":params["values"],"approvals":{}});
        PrivateDirectory::open(&store.live.path().join("domain"))
            .unwrap()
            .replace_file("alpha.yaml", &bytes(&document).unwrap())
            .unwrap();
        assert_eq!(
            call(&mut store, "alpha", "recover", json!({})).unwrap()["repaired_entries"],
            1
        );
        assert_eq!(
            call(
                &mut store,
                "alpha",
                "history_read",
                json!({"from_revision":0,"limit":10})
            )
            .unwrap()["entries"][0]["op"],
            "recovered"
        );
        let mut gap = document;
        gap["revision"] = json!(3);
        PrivateDirectory::open(&store.live.path().join("domain"))
            .unwrap()
            .replace_file("alpha.yaml", &bytes(&gap).unwrap())
            .unwrap();
        assert!(call(&mut store, "alpha", "recover", json!({})).is_err());
    }
}
