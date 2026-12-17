//! Explicit copy-mode population and a manifest of the bytes actually copied.
//! No Git mode selection, durable session publication, resume or cleanup here.
use crate::workcell_paths::EmptyWorkcell;
use plugness_platform::DirectoryBinding;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

#[derive(Clone, Copy)]
pub struct Limits {
    pub max_entries: usize,
    pub max_bytes: u64,
    pub max_depth: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 100_000,
            max_bytes: 1024 * 1024 * 1024,
            max_depth: 64,
        }
    }
}
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    InvalidLimits,
    InvalidName,
    /// This path cannot be recorded: longer than a `ProjectPath`, or not portable.
    Path(String),
    Overlap,
    NotEmpty,
    LimitExceeded,
    UnsupportedEntry,
    SourceChanged,
    Manifest,
}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
pub struct CopiedWorkcell {
    workcell: EmptyWorkcell,
    manifest: Value,
    manifest_hash: String,
}
impl CopiedWorkcell {
    pub fn path(&self) -> &Path {
        self.workcell.path()
    }
    pub fn manifest(&self) -> &Value {
        &self.manifest
    }
    pub fn manifest_hash(&self) -> &str {
        &self.manifest_hash
    }
}
struct Capture {
    left_out: Vec<String>,
    limits: Limits,
    discovered: usize,
    bytes: u64,
    entries: Vec<Value>,
}
fn inside(source: &Path, destination: &Path, left_out: &[String]) -> io::Result<bool> {
    for out in left_out {
        let out = source.join(out);
        if out.is_dir() && plugness_platform::path_within(destination, &out)? {
            return Ok(true);
        }
    }
    Ok(false)
}
/// The state of the project and the programs that `apply` installed are not
/// part of the work. A program is tens of megabytes in each Workcell.
fn excluded(path: &str) -> bool {
    [".plugness/state", ".plugness/generated/bin", ".git"]
        .iter()
        .any(|out| path == *out || cfg!(windows) && path.eq_ignore_ascii_case(out))
}
/// Populate a fresh reservation. Errors leave partial contents for explicit
/// recovery, never delete/retry/relabel it ready. Source files are held against
/// compatible write/delete opens while read. This is a captured file set, not
/// an atomic point-in-time snapshot of a concurrently changing whole tree.
pub fn populate(
    workcell: EmptyWorkcell,
    source: &Path,
    limits: Limits,
) -> Result<CopiedWorkcell, Error> {
    populate_without(workcell, source, limits, &[])
}
/// `left_out` names directories that are no source: the one that Agents share,
/// which changes while they work, and the Workcells of other Agents.
pub fn populate_without(
    workcell: EmptyWorkcell,
    source: &Path,
    limits: Limits,
    left_out: &[String],
) -> Result<CopiedWorkcell, Error> {
    if limits.max_entries == 0
        || limits.max_bytes == 0
        || limits.max_bytes > plugness_ir::canonical::MAX_SAFE_INTEGER as u64
        || !(1..=128).contains(&limits.max_depth)
    {
        return Err(Error::InvalidLimits);
    }
    let source = DirectoryBinding::open(source)?;
    let destination = DirectoryBinding::open(workcell.path())?;
    if plugness_platform::path_within(source.path(), destination.path())?
        || (plugness_platform::path_within(destination.path(), source.path())?
            && !plugness_platform::path_within(
                destination.path(),
                &source.path().join(".plugness").join("state"),
            )?
            && !inside(source.path(), destination.path(), left_out)?)
    {
        return Err(Error::Overlap);
    }
    if fs::read_dir(destination.path())?
        .next()
        .transpose()?
        .is_some()
    {
        return Err(Error::NotEmpty);
    }
    let mut capture = Capture {
        left_out: left_out.to_vec(),
        limits,
        discovered: 0,
        bytes: 0,
        entries: Vec::new(),
    };
    capture.directory(&source, &destination, "", 0)?;
    capture
        .entries
        .sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    let manifest = json!({"schema":1,"workcell_mode":"copy","entries":capture.entries});
    let manifest_hash = plugness_ir::canonical::hash(&manifest).map_err(|_| Error::Manifest)?;
    Ok(CopiedWorkcell {
        workcell,
        manifest,
        manifest_hash,
    })
}
impl Capture {
    fn directory(
        &mut self,
        source: &DirectoryBinding,
        destination: &DirectoryBinding,
        relative: &str,
        depth: usize,
    ) -> Result<(), Error> {
        let mut names = Vec::new();
        for item in fs::read_dir(source.path())? {
            let item = item?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| Error::InvalidName)?;
            let path = if relative.is_empty() {
                name.clone()
            } else {
                format!("{relative}/{name}")
            };
            if excluded(&path)
                || self.left_out.iter().any(|out| {
                    *out == path || cfg!(windows) && out.eq_ignore_ascii_case(&path)
                })
            {
                continue;
            }
            if path.parse::<plugness_types::ProjectPath>().is_err() {
                return Err(Error::Path(path));
            }
            self.discovered = self.discovered.checked_add(1).ok_or(Error::LimitExceeded)?;
            if self.discovered > self.limits.max_entries {
                return Err(Error::LimitExceeded);
            }
            names.push((name, path, item.file_type()?));
        }
        names.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path, kind) in names {
            if kind.is_symlink() {
                return Err(Error::UnsupportedEntry);
            }
            if kind.is_dir() {
                if depth >= self.limits.max_depth {
                    return Err(Error::LimitExceeded);
                }
                let input = DirectoryBinding::open(&source.path().join(&name))?;
                let output = destination.create_workcell_child(&name)?;
                self.entries.push(json!({"path":path,"kind":"directory"}));
                self.directory(&input, &output, &path, depth + 1)?;
            } else if kind.is_file() {
                let mut input = source.open_source_file(&name)?;
                let expected = input.metadata()?.len();
                if expected > self.limits.max_bytes.saturating_sub(self.bytes) {
                    return Err(Error::LimitExceeded);
                }
                let mut output = destination.create_workcell_file(&name)?;
                let mut hash = Sha256::new();
                let mut size = 0u64;
                let mut buffer = vec![0u8; 64 * 1024];
                loop {
                    let count = input.read(&mut buffer)?;
                    if count == 0 {
                        break;
                    }
                    let count64 = count as u64;
                    if count64 > self.limits.max_bytes.saturating_sub(self.bytes) {
                        return Err(Error::LimitExceeded);
                    }
                    output.write_all(&buffer[..count])?;
                    hash.update(&buffer[..count]);
                    self.bytes += count64;
                    size += count64;
                }
                if size != expected {
                    return Err(Error::SourceChanged);
                }
                output.sync_all()?;
                self.entries.push(json!({"path":path,"kind":"file","size":size,"sha256":format!("{:x}",hash.finalize())}));
            } else {
                return Err(Error::UnsupportedEntry);
            }
        }
        Ok(())
    }
}
