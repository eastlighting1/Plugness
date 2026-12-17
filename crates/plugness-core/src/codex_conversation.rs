//! The conversation of a Codex session between two starts. Codex runs in a home
//! that exists only while it runs; its thread file is kept with the session, so
//! that a later start, also after a crash, continues the same thread.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const FAILED: &str = "codex_conversation_unavailable";
const LIMIT: u64 = 256 * 1024 * 1024;
const HOME: &str = "home.json";

/// Codex names the file `rollout-<date>T<time>-<thread>.jsonl` and looks for it
/// in a directory of that date.
fn dated(name: &str) -> Option<PathBuf> {
    let date = name.strip_prefix("rollout-")?.get(..10)?;
    let part = |range: std::ops::Range<usize>| {
        date.get(range).filter(|part| part.bytes().all(|b| b.is_ascii_digit()))
    };
    (name.ends_with(".jsonl")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
        && date.as_bytes()[4] == b'-'
        && date.as_bytes()[7] == b'-')
        .then(|| Some(Path::new(part(0..4)?).join(part(5..7)?).join(part(8..10)?)))?
}
fn kept(root: &Path, session: &str) -> Result<PathBuf, &'static str> {
    let session: plugness_types::Name = session.parse().map_err(|_| FAILED)?;
    crate::private_state::directory(root, &format!(".plugness/state/sessions/{}/codex", session.as_str()))
        .map_err(|_| FAILED)
}
fn threads(directory: &Path, depth: usize, found: &mut Vec<PathBuf>) -> Result<(), &'static str> {
    let entries = match std::fs::read_dir(directory) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        entries => entries.map_err(|_| FAILED)?,
    };
    for entry in entries {
        let entry = entry.map_err(|_| FAILED)?;
        let kind = entry.file_type().map_err(|_| FAILED)?;
        if kind.is_dir() && depth > 0 {
            threads(&entry.path(), depth - 1, found)?;
        } else if kind.is_file() && entry.file_name().to_str().is_some_and(|name| dated(name).is_some()) {
            found.push(entry.path());
        }
    }
    Ok(())
}
/// Copies every thread file that grew since the last time.
pub(crate) fn keep(home: &Path, kept: &Path) -> Result<(), &'static str> {
    let mut found = Vec::new();
    threads(&home.join("sessions"), 3, &mut found)?;
    for path in found {
        let target = kept.join(path.file_name().ok_or(FAILED)?);
        let size = std::fs::metadata(&path).map_err(|_| FAILED)?.len();
        let before = std::fs::metadata(&target).ok().map(|m| m.len());
        if size > LIMIT {
            return Err("codex_conversation_limit");
        }
        if before != Some(size) {
            let bytes = std::fs::read(&path).map_err(|_| FAILED)?;
            crate::private_state::write(&target, &bytes, before.is_some()).map_err(|_| FAILED)?;
        }
    }
    Ok(())
}
/// Before Codex starts in `home`. A home that a killed run left behind has the
/// newest part of the conversation; it is taken over and then removed.
pub(crate) fn open(root: &Path, session: &str, home: &Path, resume: bool) -> Result<PathBuf, &'static str> {
    let kept = kept(root, session)?;
    adopt(&kept)?;
    if resume {
        let mut found = Vec::new();
        threads(&kept, 0, &mut found)?;
        for path in found {
            let name = path.file_name().and_then(|name| name.to_str()).ok_or(FAILED)?;
            let directory = home.join("sessions").join(dated(name).ok_or(FAILED)?);
            std::fs::create_dir_all(&directory).map_err(|_| FAILED)?;
            std::fs::copy(&path, directory.join(name)).map_err(|_| FAILED)?;
        }
    }
    let record = serde_json::to_vec(&json!({"schema":1,"home":home})).map_err(|_| FAILED)?;
    let path = kept.join(HOME);
    crate::private_state::write(&path, &record, path.exists()).map_err(|_| FAILED)?;
    Ok(kept)
}
/// The run ended in order and removes its own home.
pub(crate) fn closed(kept: &Path) -> Result<(), &'static str> {
    match std::fs::remove_file(kept.join(HOME)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(FAILED),
        _ => Ok(()),
    }
}
/// Whether the thread can continue. Codex writes its file with the first turn,
/// so a run that was killed before that has nothing to continue.
pub(crate) fn exists(root: &Path, session: &str, thread: &str) -> Result<bool, &'static str> {
    let mut found = Vec::new();
    threads(&kept(root, session)?, 0, &mut found)?;
    let end = format!("-{thread}.jsonl");
    Ok(found.iter().any(|path| path.file_name().and_then(|n| n.to_str()).is_some_and(|name| name.ends_with(&end))))
}
/// After the owner of a session was killed: its copied account file must not
/// stay behind, whether or not the session ever continues.
pub(crate) fn recover(root: &Path, session: &str) -> Result<(), &'static str> {
    let directory = root.join(format!(".plugness/state/sessions/{session}/codex"));
    if directory.join(HOME).is_file() { adopt(&kept(root, session)?) } else { Ok(()) }
}
fn adopt(kept: &Path) -> Result<(), &'static str> {
    let record = match std::fs::read(kept.join(HOME)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        record => record.map_err(|_| FAILED)?,
    };
    let record: Value = serde_json::from_slice(&record).map_err(|_| FAILED)?;
    let home = PathBuf::from(record["home"].as_str().ok_or(FAILED)?);
    if home.exists() {
        keep(&home, kept)?;
        crate::codex_native_home::remove_abandoned(&home)?;
    }
    closed(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_thread_files_have_a_dated_place() {
        assert_eq!(dated("rollout-2026-12-16T10-00-00-0197.jsonl"), Some(Path::new("2026").join("12").join("16")));
        for name in ["rollout-2026-12-16T10/../x.jsonl", "rollout-2026.jsonl", "auth.json", "rollout-20aa-12-16T1.jsonl", "rollout-2026-12-16T10.txt"] {
            assert_eq!(dated(name), None, "{name}");
        }
    }
    #[test]
    fn a_later_start_finds_the_conversation_again() {
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!("plugness-conversation-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
        let _cleanup = Cleanup(root.clone());
        let (first, second) = (root.join("first"), root.join("second"));
        let place = first.join("sessions/2026/12/16");
        std::fs::create_dir_all(&place).unwrap();
        std::fs::create_dir(&second).unwrap();
        let name = "rollout-2026-12-16T10-00-00-0197.jsonl";
        let kept = open(&root, "ses-1", &first, false).unwrap();
        std::fs::write(place.join(name), "one\n").unwrap();
        keep(&first, &kept).unwrap();
        std::fs::write(place.join(name), "one\ntwo\n").unwrap();
        keep(&first, &kept).unwrap();
        closed(&kept).unwrap();
        open(&root, "ses-1", &second, true).unwrap();
        assert_eq!(std::fs::read_to_string(second.join("sessions/2026/12/16").join(name)).unwrap(), "one\ntwo\n");
    }
}
