//! Operator-owned publication of FEP plans. Preparing is read-only. Commit backs
//! up every overwritten file before the first target write. A partial failure
//! retains those backups and reports prior writes; it does not overwrite newer
//! concurrent content in an automatic rollback. This is not a multi-file transaction.
//! Observed symlinks/reparse points are rejected. Windows pins parent directories;
//! Unix callers must exclude hostile concurrent ancestor replacement.
use crate::{
    apply_backup, atomic_file,
    frontend_files::{Operation, ResultFiles},
};
use plugness_types::ProjectPath;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    ConfirmationRequired,
    WriteRequired,
    Exists,
    Changed,
    Io(io::Error),
    Path(apply_backup::Error),
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<apply_backup::Error> for Error {
    fn from(e: apply_backup::Error) -> Self {
        Self::Path(e)
    }
}
/// Trusted operator intent, never taken from a frontend response.
#[derive(Default)]
pub struct Intent {
    pub confirmed: bool,
    pub write: bool,
    pub force: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Unchanged,
    Written,
    Failed,
    NotWritten,
}
#[derive(Debug)]
pub struct FileState {
    pub path: String,
    pub state: State,
}
#[derive(Debug)]
pub struct Report {
    pub backup: Option<PathBuf>,
    pub files: Vec<FileState>,
    pub failure: Option<Error>,
}
struct Change {
    path: ProjectPath,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}
pub struct Prepared {
    root: PathBuf,
    operation: Option<Operation>,
    changes: Vec<Change>,
    max_bytes: u64,
}
fn safe(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let basename = lower.rsplit('/').next().unwrap_or("");
    path != "."
        && lower != ".plugness/state"
        && !lower.starts_with(".plugness/state/")
        && lower != ".plugness"
        // Source generators do not own VCS administrative metadata.
        && !lower.split('/').any(|part| matches!(part, ".git" | ".hg" | ".svn"))
        && !matches!(basename, "frontends.lock" | "packs.lock")
}
pub fn prepare(
    root: &Path,
    operation: Operation,
    result: &ResultFiles,
    max_bytes: u64,
) -> Result<Prepared, Error> {
    let files = result
        .files
        .iter()
        .filter_map(|f| {
            f.content
                .as_ref()
                .map(|s| (f.path.clone(), s.as_bytes().to_vec()))
        })
        .collect();
    // Diagnostics do not turn a partial formatter result into permission to write
    // erroneous files: any error diagnostic refuses the entire publication.
    if result
        .diagnostics
        .iter()
        .any(|d| d.get("severity").and_then(Value::as_str) == Some("error"))
    {
        return Err(Error::Invalid("error diagnostics"));
    }
    let mut names = BTreeSet::new();
    for f in &result.files {
        if !safe(f.path.as_str()) || !names.insert(f.path.as_str().to_owned()) {
            return Err(Error::Invalid("unsafe or duplicate path"));
        }
    }
    prepare_inner(root, Some(operation), files, max_bytes)
}
pub fn prepare_schema(root: &Path, result: &Value, max_bytes: u64) -> Result<Prepared, Error> {
    let result = crate::frontend_inspect::parse(
        crate::frontend_inspect::Operation::Schema,
        &Value::Null,
        result,
        "schema",
    )
    .map_err(Error::Invalid)?;
    let mut files = Vec::new();
    for item in result["schemas"]
        .as_array()
        .ok_or(Error::Invalid("schemas"))?
    {
        let name = item["file"].as_str().ok_or(Error::Invalid("file"))?;
        if name.contains('/') || !name.ends_with(".json") {
            return Err(Error::Invalid("schema basename"));
        }
        let path = format!(".plugness/schema/{name}")
            .parse()
            .map_err(|_| Error::Invalid("schema path"))?;
        let bytes = serde_json::to_vec_pretty(&item["schema"])
            .map_err(|_| Error::Invalid("schema JSON"))?;
        files.push((path, bytes));
    }
    prepare_inner(root, None, files, max_bytes)
}
fn prepare_inner(
    root: &Path,
    operation: Option<Operation>,
    files: Vec<(ProjectPath, Vec<u8>)>,
    max_bytes: u64,
) -> Result<Prepared, Error> {
    if max_bytes == 0 {
        return Err(Error::Invalid("zero byte limit"));
    }
    let root = root.canonicalize()?;
    if !root.is_dir() {
        return Err(Error::Invalid("project directory"));
    }
    let mut names = BTreeSet::new();
    let mut total = 0u64;
    let mut changes = Vec::new();
    for (path, after) in files {
        let key = path.as_str().to_lowercase();
        if !safe(path.as_str()) || !names.insert(key) {
            return Err(Error::Invalid("unsafe or colliding path"));
        }
        total = total
            .checked_add(after.len() as u64)
            .filter(|v| *v <= max_bytes)
            .ok_or(Error::Invalid("byte limit"))?;
        let before = apply_backup::observe(&root, &path, max_bytes)?;
        total = total
            .checked_add(before.as_ref().map_or(0, |b| b.len() as u64))
            .filter(|v| *v <= max_bytes)
            .ok_or(Error::Invalid("byte limit"))?;
        changes.push(Change {
            path,
            before,
            after,
        });
    }
    for name in &names {
        let mut ancestor = name.as_str();
        while let Some((parent, _)) = ancestor.rsplit_once('/') {
            if names.contains(parent) {
                return Err(Error::Invalid("file ancestor collision"));
            }
            ancestor = parent;
        }
    }
    changes.sort_by(|a, b| a.path.as_str().cmp(b.path.as_str()));
    Ok(Prepared {
        root,
        operation,
        changes,
        max_bytes,
    })
}
impl Prepared {
    pub fn changed_paths(&self) -> impl Iterator<Item = &str> {
        self.changes
            .iter()
            .filter(|c| c.before.as_deref() != Some(&c.after))
            .map(|c| c.path.as_str())
    }
    pub fn commit(self, intent: Intent) -> Result<Report, Error> {
        match self.operation {
            Some(Operation::Format) if !intent.confirmed => {
                return Err(Error::ConfirmationRequired);
            }
            Some(Operation::Migrate) if !intent.write => return Err(Error::WriteRequired),
            Some(Operation::Migrate) if !intent.confirmed => {
                return Err(Error::ConfirmationRequired);
            }
            _ => {}
        }
        let exclusive = matches!(self.operation, Some(Operation::PackEject))
            || matches!(self.operation, Some(Operation::Init)) && !intent.force;
        if exclusive && self.changes.iter().any(|c| c.before.is_some()) {
            return Err(Error::Exists);
        }
        for c in &self.changes {
            if apply_backup::observe(&self.root, &c.path, self.max_bytes)? != c.before {
                return Err(Error::Changed);
            }
        }
        let mut guards = Vec::new();
        #[cfg(windows)]
        guards.push(plugness_platform::DirectoryBinding::open(&self.root)?);
        #[cfg(not(windows))]
        let _ = &mut guards as &mut Vec<()>;
        let mut report = Report {
            backup: None,
            files: self
                .changes
                .iter()
                .map(|c| FileState {
                    path: c.path.as_str().to_owned(),
                    state: if c.before.as_deref() == Some(&c.after) {
                        State::Unchanged
                    } else {
                        State::NotWritten
                    },
                })
                .collect(),
            failure: None,
        };
        // Backups deliberately use a separate frontend namespace, not an invented
        // host/snapshot apply record. They preserve original relative names.
        if self
            .changes
            .iter()
            .any(|c| c.before.is_some() && c.before.as_deref() != Some(&c.after))
        {
            let parent =
                apply_backup::parents(&self.root, ".plugness/state/frontend-backups", true)?;
            #[cfg(windows)]
            guards.push(plugness_platform::DirectoryBinding::open(&parent)?);
            let mut backup = None;
            for _ in 0..128 {
                let path = parent.join(format!(
                    "{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&path) {
                    Ok(()) => {
                        backup = Some(path);
                        break;
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.into()),
                }
            }
            let backup = backup.ok_or(Error::Exists)?;
            for c in &self.changes {
                if let Some(before) = &c.before {
                    if before.as_slice() != c.after {
                        if let Some((parent, _)) = c.path.as_str().rsplit_once('/') {
                            apply_backup::parents(&backup, parent, true)?;
                        }
                        crate::private_state::write(&backup.join(c.path.as_str()), before, false)?;
                    }
                }
            }
            report.backup = Some(backup);
        }
        // A backup binding holds root as an ancestor with read-only sharing;
        // release it before target renames, keeping the root's own final guard.
        guards.truncate(1);
        for (index, c) in self.changes.iter().enumerate() {
            if report.files[index].state == State::Unchanged {
                continue;
            }
            let result = (|| -> Result<(), Error> {
                let parent = match c.path.as_str().rsplit_once('/') {
                    Some((p, _)) => apply_backup::parents(&self.root, p, true)?,
                    None => self.root.clone(),
                };
                #[cfg(windows)]
                let _guard = plugness_platform::DirectoryBinding::open(&parent)?;
                #[cfg(not(windows))]
                let _ = parent;
                if apply_backup::observe(&self.root, &c.path, self.max_bytes)? != c.before {
                    return Err(Error::Changed);
                }
                let target = self.root.join(c.path.as_str());
                if c.before.is_none() {
                    atomic_file::create_new(&target, &c.after)?;
                } else {
                    atomic_file::replace(&target, &c.after)?;
                }
                Ok(())
            })();
            match result {
                Ok(()) => report.files[index].state = State::Written,
                Err(e) => {
                    report.files[index].state = State::Failed;
                    report.failure = Some(e);
                    break;
                }
            }
        }
        Ok(report)
    }
}
