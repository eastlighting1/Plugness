//! Bounded binary-preserving diffs. Caller stops the host before capture and
//! publishes these bytes before deleting anything. This module never deletes.
use plugness_platform::{DirectoryBinding, PrivateDirectory};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::Path,
    time::{Duration, Instant},
};
/// Captured source bytes and emitted diff bytes have independent bounds.
pub const SNAPSHOT_MAX_BYTES: usize = 64 * 1024 * 1024;
/// Baseline v1 stores hexadecimal bytes (2x) plus bounded metadata.
pub const BASELINE_MAX_ENCODED_BYTES: usize = SNAPSHOT_MAX_BYTES * 2 + 32 * 1024 * 1024;
pub const DIFF_MAX_BYTES: usize = 16 * 1024 * 1024;
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Invalid,
    Limit,
    Changed,
    Git(crate::workcell_git::Error),
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<crate::workcell_git::Error> for Error {
    fn from(e: crate::workcell_git::Error) -> Self {
        Self::Git(e)
    }
}
#[derive(Clone)]
struct Entry {
    meta: Value,
    bytes: Option<Vec<u8>>,
}
pub struct Baseline {
    entries: BTreeMap<String, Entry>,
}
impl Baseline {
    pub(crate) fn empty() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }
    /// Persist before starting the host; the enclosing immutable artifact must
    /// bind these bytes to the session. This format contains original file data.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let entries = self.entries.iter().map(|(path,entry)|json!({"path":path,"meta":entry.meta,"contentHex":entry.bytes.as_ref().map(|b|encoded(b))})).collect::<Vec<_>>();
        let bytes=plugness_ir::canonical::to_vec(
            &json!({"format":"plugness-workcell-baseline-v1","entries":entries}),
        )
        .map_err(|_| Error::Invalid)?;
        if bytes.len()>BASELINE_MAX_ENCODED_BYTES{return Err(Error::Limit)}
        Ok(bytes)
    }
    /// Restore only a bounded, canonical inventory; no filesystem mutation.
    pub fn decode(bytes: &[u8], max_bytes: usize) -> Result<Self, Error> {
        if max_bytes > SNAPSHOT_MAX_BYTES
            || bytes.len() > max_bytes.saturating_mul(2).saturating_add(32 * 1024 * 1024)
        {
            return Err(Error::Limit);
        }
        let value = plugness_ir::document::parse_unique_json(bytes).map_err(|_| Error::Invalid)?;
        if value.as_object().is_none_or(|o| o.len() != 2)
            || value["format"] != "plugness-workcell-baseline-v1"
        {
            return Err(Error::Invalid);
        }
        let rows = value["entries"]
            .as_array()
            .filter(|r| r.len() <= 100_000)
            .ok_or(Error::Limit)?;
        let mut entries = BTreeMap::<String, Entry>::new();
        let mut remaining = max_bytes;
        for row in rows {
            if row.as_object().is_none_or(|o| o.len() != 3) {
                return Err(Error::Invalid);
            }
            let path = row["path"].as_str().ok_or(Error::Invalid)?;
            if path.parse::<plugness_types::ProjectPath>().is_err()
                || path.split('/').count() > 65
                || path == ".plugness/state"
                || path.starts_with(".plugness/state/")
            {
                return Err(Error::Invalid);
            }
            if let Some((parent, _)) = path.rsplit_once('/') {
                if entries.get(parent).is_none_or(|e| e.bytes.is_some()) {
                    return Err(Error::Invalid);
                }
            }
            let meta = &row["meta"];
            let data = match meta["kind"].as_str() {
                Some("directory")
                    if meta.as_object().is_some_and(|o| o.len() == 1)
                        && row["contentHex"].is_null() =>
                {
                    None
                }
                Some("file") if meta.as_object().is_some_and(|o| o.len() == 3) => {
                    let hex = row["contentHex"].as_str().ok_or(Error::Invalid)?;
                    if hex.len() % 2 != 0 || hex.len() / 2 > remaining {
                        return Err(Error::Limit);
                    }
                    let mut content = Vec::with_capacity(hex.len() / 2);
                    for pair in hex.as_bytes().chunks_exact(2) {
                        let digit = |c: u8| match c {
                            b'0'..=b'9' => Ok(c - b'0'),
                            b'a'..=b'f' => Ok(c - b'a' + 10),
                            _ => Err(Error::Invalid),
                        };
                        content.push(digit(pair[0])? * 16 + digit(pair[1])?);
                    }
                    if meta["size"].as_u64() != Some(content.len() as u64)
                        || meta["sha256"] != plugness_ir::canonical::sha256_hex(&content)
                    {
                        return Err(Error::Invalid);
                    }
                    remaining -= content.len();
                    Some(content)
                }
                _ => return Err(Error::Invalid),
            };
            if entries
                .insert(
                    path.to_owned(),
                    Entry {
                        meta: meta.clone(),
                        bytes: data,
                    },
                )
                .is_some()
            {
                return Err(Error::Invalid);
            }
        }
        let baseline = Self { entries };
        if baseline.encode()? != bytes {
            return Err(Error::Invalid);
        }
        Ok(baseline)
    }
    pub fn paths(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|(_, e)| e.bytes.is_some())
            .map(|(p, _)| p.clone())
            .collect()
    }
}
fn excluded(path: &str, _git: bool) -> bool {
    #[cfg(windows)]
    let path = path.to_ascii_lowercase();
    path == ".git" || path == ".plugness/state"
}
fn walk(
    root: &DirectoryBinding,
    prefix: &str,
    depth: usize,
    left: &mut usize,
    entries: &mut BTreeMap<String, Entry>,
    git: bool,
) -> Result<(), Error> {
    if depth > 64 {
        return Err(Error::Limit);
    }
    for item in fs::read_dir(root.path())? {
        let item = item?;
        let name = item.file_name().into_string().map_err(|_| Error::Invalid)?;
        if name == "."
            || name == ".."
            || name.parse::<plugness_types::ProjectPath>().is_err()
            || name.contains(['/', '\\'])
        {
            return Err(Error::Invalid);
        }
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if excluded(&path, git) {
            continue;
        }
        if entries.len() >= 100_000 {
            return Err(Error::Limit);
        }
        let kind = item.file_type()?;
        if kind.is_symlink() {
            return Err(Error::Invalid);
        }
        if kind.is_dir() {
            let child = root.open_source_directory(&name)?;
            entries.insert(
                path.clone(),
                Entry {
                    meta: json!({"kind":"directory"}),
                    bytes: None,
                },
            );
            walk(&child, &path, depth + 1, left, entries, git)?;
        } else if kind.is_file() {
            let mut file = root.open_source_file(&name)?;
            let initial = file.metadata()?;
            if initial.len() > *left as u64 {
                return Err(Error::Limit);
            }
            let mut bytes = Vec::new();
            (&mut file).take(*left as u64 + 1).read_to_end(&mut bytes)?;
            if bytes.len() > *left {
                return Err(Error::Limit);
            }
            let after = file.metadata()?;
            if bytes.len() as u64 != initial.len()
                || after.len() != initial.len()
                || after.modified().ok() != initial.modified().ok()
            {
                return Err(Error::Changed);
            }
            *left -= bytes.len();
            let hash = format!("{:x}", Sha256::digest(&bytes));
            entries.insert(
                path,
                Entry {
                    meta: json!({"kind":"file","size":bytes.len(),"sha256":hash}),
                    bytes: Some(bytes),
                },
            );
        } else {
            return Err(Error::Invalid);
        }
    }
    Ok(())
}
/// The stored evidence as the text that a reviewing Agent reads.
pub fn readable(evidence: &[u8]) -> Option<String> {
    let value: Value = serde_json::from_slice(evidence).ok()?;
    if value["format"] != "plugness-workcell-diff-v1" {
        return None;
    }
    let decode = |hex: &str| {
        let bytes = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok());
        String::from_utf8(bytes.collect()).unwrap_or_else(|_| "(binary content)".into())
    };
    let mut text = value["gitBinaryPatchHex"].as_str().map(decode).unwrap_or_default();
    for (key, section) in [("untracked", "new file"), ("changes", "changed file")] {
        for item in value[key].as_array().into_iter().flatten() {
            let path = item["path"].as_str().unwrap_or("?");
            for (side, label) in [("before", "before"), ("after", "after")] {
                if let Some(hex) = item[side]["contentHex"].as_str() {
                    text.push_str(&format!("=== {section} {path} ({label})\n{}\n", decode(hex)));
                } else if key == "changes" && item[side].is_null() {
                    text.push_str(&format!("=== {section} {path} ({label}): absent\n"));
                }
            }
        }
    }
    Some(text)
}
pub fn capture(root: &Path, max_bytes: usize) -> Result<Baseline, Error> {
    capture_mode(root, max_bytes, false)
}
fn capture_mode(root: &Path, max_bytes: usize, git: bool) -> Result<Baseline, Error> {
    if max_bytes == 0 || max_bytes > SNAPSHOT_MAX_BYTES {
        return Err(Error::Limit);
    }
    let root = DirectoryBinding::open(root)?;
    let mut entries = BTreeMap::new();
    let mut left = max_bytes;
    walk(&root, "", 0, &mut left, &mut entries, git)?;
    Ok(Baseline { entries })
}
fn encoded(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut text, "{byte:02x}").unwrap();
    }
    text
}
fn after(entry: &Entry) -> Value {
    let mut meta = entry.meta.clone();
    if let Some(bytes) = &entry.bytes {
        meta["contentHex"] = Value::String(encoded(bytes));
    }
    meta
}
fn finish(value: &Value, max_bytes: usize) -> Result<Vec<u8>, Error> {
    let bytes = plugness_ir::canonical::to_vec(value).map_err(|_| Error::Invalid)?;
    if bytes.len() > max_bytes {
        return Err(Error::Limit);
    }
    Ok(bytes)
}
fn same(a: &Baseline, b: &Baseline) -> bool {
    a.entries.len() == b.entries.len()
        && a.entries
            .iter()
            .all(|(p, e)| b.entries.get(p).is_some_and(|other| e.meta == other.meta))
}
pub fn copy(root: &Path, baseline: &Baseline, max_bytes: usize) -> Result<Vec<u8>, Error> {
    let current = capture(root, SNAPSHOT_MAX_BYTES)?;
    let paths = baseline
        .entries
        .keys()
        .chain(current.entries.keys())
        .collect::<BTreeSet<_>>();
    let mut changes = Vec::new();
    for path in paths {
        let before = baseline.entries.get(path);
        let now = current.entries.get(path);
        if before.map(|e| &e.meta) == now.map(|e| &e.meta) {
            continue;
        }
        changes.push(json!({"path":path,"before":before.map(after),"after":now.map(after)}));
    }
    if changes.is_empty() {
        return Ok(vec![]);
    }
    finish(
        &json!({"format":"plugness-workcell-diff-v1","mode":"copy","changes":changes}),
        max_bytes,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn git(
    root: &Path,
    source: &Path,
    base: &str,
    expected_head: &str,
    runner: &crate::git_process::Runner,
    hooks: &PrivateDirectory,
    timeout: Duration,
    max_bytes: usize,
) -> Result<Vec<u8>, Error> {
    crate::session_checkpoint_git::verify_resume(
        root,
        source,
        base,
        expected_head,
        runner,
        hooks,
        timeout,
    )?;
    let before = capture_mode(root, max_bytes, true)?;
    let context = crate::workcell_git::Context {
        git: runner,
        hooks: hooks.path(),
        launch_cwd: source.ancestors().last().ok_or(Error::Invalid)?,
        deadline: Instant::now() + timeout,
    };
    let patch = context
        .run(
            root,
            &[
                "diff",
                "--binary",
                "--no-ext-diff",
                "--no-textconv",
                base,
                "--",
            ],
        )?
        .stdout;
    let tracked = context.run(root, &["ls-files", "-z", "--cached"])?.stdout;
    let tracked = tracked
        .split(|b| *b == 0)
        .filter(|v| !v.is_empty())
        .map(|v| {
            std::str::from_utf8(v)
                .map(str::to_owned)
                .map_err(|_| Error::Invalid)
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut untracked = Vec::new();
    for (path, entry) in &before.entries {
        if entry.bytes.is_some() && !tracked.contains(path) {
            untracked.push(json!({"path":path,"after":after(entry)}));
        }
    }
    let current = capture_mode(root, max_bytes, true)?;
    if !same(&before, &current) {
        return Err(Error::Changed);
    }
    crate::session_checkpoint_git::verify_resume(
        root,
        source,
        base,
        expected_head,
        runner,
        hooks,
        timeout,
    )?;
    if patch.is_empty() && untracked.is_empty() {
        return Ok(vec![]);
    }
    finish(
        &json!({"format":"plugness-workcell-diff-v1","mode":"worktree","base_commit":base,"head_commit":expected_head,"gitBinaryPatchHex":encoded(&patch),"untracked":untracked}),
        max_bytes,
    )
}
