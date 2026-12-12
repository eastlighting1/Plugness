//! FR-FEP-04/05 and IF-FEP-32/33 selection over installed locked executables.
use crate::{
    frontend_lock::{Entry, Lock},
    frontend_process::{self, Limits, Process},
};
use plugness_types::ProjectPath;
use serde_json::json;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub struct Installed<'a> {
    pub entry: &'a Entry,
    pub executable: PathBuf,
}

/// Resolve only names in the lock, in caller-supplied search order (for example
/// bundled binaries followed by PATH directories). Direct executable launch
/// supports .exe on Windows, not shell scripts or PATHEXT command wrappers.
/// Paths must be absolute so a later project-cwd change cannot alter selection.
/// Hash verification remains mandatory in Process::spawn, before execution.
pub fn installed<'a>(
    lock: &'a Lock,
    platform: &str,
    directories: &[PathBuf],
) -> io::Result<Vec<Installed<'a>>> {
    installed_for(lock, platform, directories, None)
}

/// Limit filesystem lookup to an explicit selection before probing processes.
pub fn installed_for<'a>(
    lock: &'a Lock,
    platform: &str,
    directories: &[PathBuf],
    explicit: Option<&str>,
) -> io::Result<Vec<Installed<'a>>> {
    let suffix = match platform {
        "windows-x64" => ".exe",
        "linux-x64" => "",
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported platform",
            ));
        }
    };
    if directories.iter().any(|directory| !directory.is_absolute()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "search directories must be absolute",
        ));
    }
    let mut found = Vec::new();
    for entry in lock.entries().filter(|entry| {
        entry.platform() == platform && explicit.is_none_or(|name| entry.name() == name)
    }) {
        let filename = format!("plugness-frontend-{}{suffix}", entry.name());
        for directory in directories {
            let path = directory.join(&filename);
            match fs::metadata(&path) {
                Ok(metadata) if metadata.is_file() => {
                    found.push(Installed {
                        entry,
                        executable: path,
                    });
                    break;
                }
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            }
        }
    }
    Ok(found)
}
#[derive(Debug, Clone)]
pub struct Detection {
    pub name: String,
    pub version: String,
    pub executable: PathBuf,
    pub entry: Option<ProjectPath>,
}
#[derive(Debug)]
pub enum Selection {
    DirectIr,
    Frontend(Detection),
}
#[derive(Debug)]
pub enum Error {
    Root(io::Error),
    Uninstalled(String),
    Ambiguous(Vec<Detection>),
    None(Vec<Detection>),
    Process {
        name: String,
        source: frontend_process::Error,
    },
}

fn choose(mut candidates: Vec<Detection>) -> Result<Selection, Error> {
    let matches = candidates
        .iter()
        .filter(|candidate| candidate.entry.is_some())
        .count();
    match matches {
        0 => Err(Error::None(candidates)),
        1 => Ok(Selection::Frontend(
            candidates.remove(
                candidates
                    .iter()
                    .position(|candidate| candidate.entry.is_some())
                    .unwrap(),
            ),
        )),
        _ => Err(Error::Ambiguous(candidates)),
    }
}

/// The installed inventory is supplied by executable discovery; every member
/// must originate from the lock. Never probe nonselected frontends for an
/// explicit override. Direct IR bypasses process creation and still needs the
/// normal IR validation pipeline at the caller.
pub fn detect(
    installed: &[Installed<'_>],
    explicit: Option<&str>,
    project_root: &Path,
    core_version: &str,
    limits: Limits,
) -> Result<Selection, Error> {
    if explicit == Some("ir") {
        return Ok(Selection::DirectIr);
    }
    let selected: Vec<_> = installed
        .iter()
        .filter(|candidate| explicit.is_none_or(|name| candidate.entry.name() == name))
        .collect();
    if let Some(name) = explicit {
        if selected.is_empty() {
            return Err(Error::Uninstalled(name.into()));
        }
    }
    let summary = |candidate: &&Installed<'_>| Detection {
        name: candidate.entry.name().into(),
        version: candidate.entry.version().into(),
        executable: candidate.executable.clone(),
        entry: None,
    };
    // Multiple installed versions of one name require a resolved inventory;
    // do not silently choose a version or start unnecessary executables.
    let mut names = std::collections::BTreeSet::new();
    if selected
        .iter()
        .any(|candidate| !names.insert(candidate.entry.name()))
    {
        return Err(Error::Ambiguous(selected.iter().map(summary).collect()));
    }
    let root = fs::canonicalize(project_root).map_err(Error::Root)?;
    let mut detections = Vec::new();
    for candidate in selected {
        let wrap = |source| Error::Process {
            name: candidate.entry.name().into(),
            source,
        };
        let mut child =
            Process::spawn(candidate.entry, &candidate.executable, &root, limits).map_err(wrap)?;
        child.handshake(core_version).map_err(wrap)?;
        let entry = child.detect(json!({"root":root})).map_err(wrap)?;
        child.shutdown().map_err(wrap)?;
        let mut detection = summary(&candidate);
        detection.entry = entry;
        detections.push(detection);
    }
    choose(detections)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate(name: &str, entry: Option<&str>) -> Detection {
        Detection {
            name: name.into(),
            version: "0.1.0".into(),
            executable: PathBuf::from(name),
            entry: entry.map(|path| path.parse().unwrap()),
        }
    }
    #[test]
    fn selection_requires_exactly_one_match_and_keeps_candidate_evidence() {
        assert!(matches!(choose(vec![]), Err(Error::None(_))));
        let no = vec![candidate("yaml", None), candidate("onto", None)];
        assert!(matches!(choose(no), Err(Error::None(items)) if items.len() == 2));
        let result = choose(vec![
            candidate("yaml", Some("plugness.yaml")),
            candidate("onto", None),
        ])
        .unwrap();
        assert!(matches!(result, Selection::Frontend(candidate) if candidate.name == "yaml"));
        assert!(
            matches!(choose(vec![candidate("yaml", Some("plugness.yaml")), candidate("onto", Some("plugness.onto.ttl"))]), Err(Error::Ambiguous(items)) if items.len() == 2)
        );
        assert!(matches!(
            detect(
                &[],
                Some("ir"),
                Path::new("missing"),
                "bad",
                Limits::default()
            ),
            Ok(Selection::DirectIr)
        ));
        assert!(matches!(
            detect(
                &[],
                Some("yaml"),
                Path::new("missing"),
                "0.1.0",
                Limits::default()
            ),
            Err(Error::Uninstalled(_))
        ));
    }
}
