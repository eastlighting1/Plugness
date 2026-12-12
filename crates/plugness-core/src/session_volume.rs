//! Core-owned hand-off files and copy-mode content-addressed checkpoints.
use plugness_types::{DomainId, Name, ProjectPath};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
#[derive(Debug)]
pub enum Error {
    Invalid,
    TooLarge,
    Changed,
    Io(std::io::Error),
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
pub struct Handoff<'a> {
    pub attempt_id: &'a str,
    pub contract_version: u64,
    pub generated: &'a str,
    pub goal: &'a str,
    pub completed: &'a [String],
    pub verification: &'a [String],
    pub failed: &'a [String],
    pub uncertain: Option<&'a str>,
    pub next: Option<&'a str>,
    pub idempotency_keys: &'a [String],
}
const HEADINGS: [&str; 7] = [
    "Goal and fixed constraints",
    "Completed changes and result locations",
    "Verification run and actual result",
    "Failed attempts and reasons",
    "Facts still uncertain",
    "Smallest next task",
    "External actions not to repeat (idempotency keys)",
];
pub fn handoff(input: &Handoff<'_>) -> Result<String, Error> {
    if input.contract_version == 0
        || input.attempt_id.contains(['\r', '\n'])
        || input.generated.contains(['\r', '\n'])
    {
        return Err(Error::Invalid);
    }
    let mut sections = vec![
        vec![input.goal.into()],
        input.completed.to_vec(),
        input.verification.to_vec(),
        input.failed.to_vec(),
        vec![input.uncertain.unwrap_or("none submitted").into()],
        vec![input.next.unwrap_or("none submitted").into()],
        input.idempotency_keys.to_vec(),
    ];
    loop {
        let mut result = format!(
            "# Hand-off\nattempt: {}\ngenerated: {}\ncontract_version: {}\n",
            input.attempt_id, input.generated, input.contract_version
        );
        for (i, (heading, lines)) in HEADINGS.iter().zip(&sections).enumerate() {
            result.push_str(&format!("\n## {} {heading}\n{}\n", i + 1, lines.join("\n")));
        }
        if result.len() <= 32768 {
            return Ok(result);
        }
        // Oldest history is removed first; external action keys are never cut.
        let removable = sections[..6].iter().enumerate().find_map(|(index, lines)| {
            let protected = index == 1
                && lines.first().is_some_and(|line| {
                    let hash = line
                        .strip_prefix("commit ")
                        .or_else(|| line.strip_prefix("manifest sha256:"));
                    hash.is_some_and(|hash| {
                        matches!(hash.len(), 40 | 64)
                            && hash
                                .bytes()
                                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    })
                });
            let item = usize::from(protected);
            if index >= 4
                && lines.get(item).is_some_and(|line| {
                    line == "none submitted" || line == "omitted to fit handoff size limit"
                })
            {
                None
            } else if lines.len() > item {
                Some((index, item))
            } else {
                None
            }
        });
        if let Some((section, item)) = removable {
            sections[section].remove(item);
            if section >= 4 && sections[section].is_empty() {
                sections[section].push("omitted to fit handoff size limit".into());
            }
        } else {
            return Err(Error::TooLarge);
        }
    }
}
pub struct Volume {
    root: PathBuf,
    relative: String,
}
impl Volume {
    pub fn open(root: &Path, domain: &DomainId, session: &Name) -> Result<Self, Error> {
        let root = root.canonicalize()?;
        let relative = format!(".plugness/state/sessions/{}", session.as_str());
        crate::private_state::directory(&root, &format!("{relative}/host"))
            .map_err(|_| Error::Invalid)?;
        let owner_path: ProjectPath = format!("{relative}/owner.json")
            .parse()
            .map_err(|_| Error::Invalid)?;
        let expected = plugness_ir::canonical::to_vec(
            &json!({"domain":domain.as_str(),"session":session.as_str()}),
        )
        .map_err(|_| Error::Invalid)?;
        match crate::apply_backup::observe(&root, &owner_path, 4096).map_err(|_| Error::Invalid)? {
            Some(bytes) if bytes != expected => return Err(Error::Invalid),
            Some(_) => (),
            None => {
                crate::private_state::write(&root.join(owner_path.as_str()), &expected, false)?;
                plugness_platform::restrict_owned_path(&root.join(owner_path.as_str()), false)?;
            }
        }
        Ok(Self { root, relative })
    }
    pub fn host_directory(&self) -> PathBuf {
        self.root.join(&self.relative).join("host")
    }
    pub fn write_handoff(&self, text: &str) -> Result<(), Error> {
        if text.len() > 32768 {
            return Err(Error::TooLarge);
        };
        let parent = crate::apply_backup::parents(&self.root, &self.relative, false)
            .map_err(|_| Error::Invalid)?;
        crate::private_state::write(&parent.join("handoff.md"), text.as_bytes(), true)?;
        plugness_platform::restrict_owned_path(&parent.join("handoff.md"), false)?;
        Ok(())
    }
    pub fn checkpoint_copy(
        &self,
        workcell: &Path,
        step: u64,
        paths: &[ProjectPath],
    ) -> Result<Value, Error> {
        self.checkpoint_paths(workcell, step, paths, false)
    }
    /// Capture the complete file set while the host is stopped at a step boundary.
    pub fn checkpoint_all(&self, workcell: &Path, step: u64) -> Result<Value, Error> {
        let binding = plugness_platform::DirectoryBinding::open(workcell)?;
        let paths = files(binding.path())?;
        self.checkpoint_paths(binding.path(), step, &paths, true)
    }
    fn checkpoint_paths(
        &self,
        workcell: &Path,
        step: u64,
        paths: &[ProjectPath],
        complete: bool,
    ) -> Result<Value, Error> {
        if step == 0 {
            return Err(Error::Invalid);
        }
        let mut entries = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let checkpoint = format!("{}/checkpoints/{step}", self.relative);
        for path in paths {
            if !seen.insert(path.as_str().to_ascii_lowercase())
                || path.as_str().split('/').any(|s| s == ".git")
            {
                return Err(Error::Invalid);
            }
            let (observed, bytes) =
                crate::source_reader::read_bytes(workcell, path, 64 * 1024 * 1024)
                    .map_err(|_| Error::Invalid)?;
            if observed.before.size != observed.after.size
                || observed.before.mtime_ms != observed.after.mtime_ms
            {
                return Err(Error::Changed);
            }
            let target = format!("{checkpoint}/{}", path.as_str());
            let parent = target.rsplit_once('/').ok_or(Error::Invalid)?.0;
            crate::private_state::directory(&self.root, parent).map_err(|_| Error::Invalid)?;
            crate::private_state::write(&self.root.join(&target), &bytes, false)?;
            plugness_platform::restrict_owned_path(&self.root.join(&target), false)?;
            entries.push(
                json!({"path":path.as_str(),"size":bytes.len(),"sha256":observed.sha256.as_str()}),
            );
        }
        entries.sort_by(|a, b| {
            a["path"]
                .as_str()
                .unwrap()
                .encode_utf16()
                .cmp(b["path"].as_str().unwrap().encode_utf16())
        });
        if complete && files(workcell)? != paths {
            return Err(Error::Changed);
        }
        let manifest = json!({"step":step,"files":entries,"complete":complete});
        let bytes = plugness_ir::canonical::to_vec(&manifest).map_err(|_| Error::Invalid)?;
        crate::private_state::write(
            &self
                .root
                .join(&self.relative)
                .join(format!("checkpoint-{step}.json")),
            &bytes,
            false,
        )?;
        plugness_platform::restrict_owned_path(
            &self
                .root
                .join(&self.relative)
                .join(format!("checkpoint-{step}.json")),
            false,
        )?;
        Ok(manifest)
    }
    pub fn restore_copy(&self, workcell: &Path, step: u64) -> Result<(), Error> {
        let binding = plugness_platform::DirectoryBinding::open(workcell)?;
        let workcell = binding.path();
        let manifest_path: ProjectPath = format!("{}/checkpoint-{step}.json", self.relative)
            .parse()
            .map_err(|_| Error::Invalid)?;
        let (_, bytes) = crate::source_reader::read_bytes(&self.root, &manifest_path, 1024 * 1024)
            .map_err(|_| Error::Invalid)?;
        let manifest: Value = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
        if manifest["step"] != step {
            return Err(Error::Invalid);
        }
        let mut checked = Vec::new();
        let mut names = std::collections::BTreeSet::new();
        for entry in manifest["files"].as_array().ok_or(Error::Invalid)? {
            let path: ProjectPath = entry["path"]
                .as_str()
                .ok_or(Error::Invalid)?
                .parse()
                .map_err(|_| Error::Invalid)?;
            if path.as_str().split('/').any(|s| s == ".git")
                || !names.insert(path.as_str().to_ascii_lowercase())
            {
                return Err(Error::Invalid);
            }
            let source: ProjectPath =
                format!("{}/checkpoints/{step}/{}", self.relative, path.as_str())
                    .parse()
                    .map_err(|_| Error::Invalid)?;
            let (observed, bytes) =
                crate::source_reader::read_bytes(&self.root, &source, 64 * 1024 * 1024)
                    .map_err(|_| Error::Invalid)?;
            if entry["sha256"] != observed.sha256.as_str() || entry["size"] != bytes.len() {
                return Err(Error::Changed);
            }
            checked.push((path, bytes));
        }
        if manifest["complete"] == true {
            // Verify every checkpoint byte before touching any current file.
            // Only files inside this bound workcell can be removed.
            for path in files(workcell)? {
                if !names.contains(&path.as_str().to_ascii_lowercase()) {
                    crate::apply_backup::observe(workcell, &path, 64 * 1024 * 1024)
                        .map_err(|_| Error::Invalid)?;
                    std::fs::remove_file(workcell.join(path.as_str()))?;
                }
            }
        }
        for (path, bytes) in checked {
            if let Some((parent, _)) = path.as_str().rsplit_once('/') {
                crate::apply_backup::parents(workcell, parent, true).map_err(|_| Error::Invalid)?;
            }
            let _ = crate::apply_backup::observe(workcell, &path, 64 * 1024 * 1024)
                .map_err(|_| Error::Invalid)?;
            crate::atomic_file::replace(&workcell.join(path.as_str()), &bytes)?;
        }
        Ok(())
    }
}
fn files(root: &Path) -> Result<Vec<ProjectPath>, Error> {
    fn walk(root: &Path, current: &Path, out: &mut Vec<ProjectPath>) -> Result<(), Error> {
        for entry in std::fs::read_dir(current)? {
            let entry = entry?;
            if entry.file_name().to_str() == Some(".git") {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(Error::Invalid);
            }
            let path = entry.path();
            // DirectoryBinding also rejects Windows junctions/reparse points.
            if kind.is_dir() {
                let bound = plugness_platform::DirectoryBinding::open(&path)?;
                walk(root, bound.path(), out)?;
            } else if kind.is_file() {
                if out.len() >= 10000 {
                    return Err(Error::TooLarge);
                }
                let relative = path
                    .strip_prefix(root)
                    .map_err(|_| Error::Invalid)?
                    .to_str()
                    .ok_or(Error::Invalid)?
                    .replace('\\', "/");
                out.push(relative.parse().map_err(|_| Error::Invalid)?);
            } else {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }
    let mut result = Vec::new();
    walk(root, root, &mut result)?;
    result.sort_by(|a, b| a.as_str().encode_utf16().cmp(b.as_str().encode_utf16()));
    Ok(result)
}
/// Remove expired terminal session volumes only; Ledger, Trail and artifacts are
/// deliberately outside this fixed subtree. Caller schedules this at idle time.
pub fn retain_expired(
    root: &Path,
    store: &mut crate::sqlite_store::Store,
    domain: &DomainId,
    now: i64,
) -> Result<Vec<String>, Error> {
    retain_expired_from_project(root, store, domain, now, &json!({}))
}
pub fn retain_expired_from_project(
    root: &Path,
    store: &mut crate::sqlite_store::Store,
    domain: &DomainId,
    now: i64,
    project_spec: &Value,
) -> Result<Vec<String>, Error> {
    store.check_domain(domain).map_err(|_| Error::Invalid)?;
    let retention = crate::backend::Retention::from_project(project_spec)
        .map_err(|_| Error::Invalid)?
        .sessions
        .as_millis() as i64;
    let cutoff = now.checked_sub(retention).ok_or(Error::Invalid)?;
    let root = plugness_platform::DirectoryBinding::open(root)?;
    let candidates = {
        let mut q=store.connection.prepare("SELECT a.session_id FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.ended IS NOT NULL AND a.ended<=?2 AND t.state IN ('done','failed','cancelled') ORDER BY a.session_id").map_err(|_|Error::Invalid)?;
        q.query_map(rusqlite::params![domain.as_str(), cutoff], |r| {
            r.get::<_, String>(0)
        })
        .map_err(|_| Error::Invalid)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| Error::Invalid)?
    };
    let mut removed = Vec::new();
    for candidate in candidates {
        let session: Name = candidate.parse().map_err(|_| Error::Invalid)?;
        let relative = format!(".plugness/state/sessions/{}", session.as_str());
        let owner_path: ProjectPath = format!("{relative}/owner.json")
            .parse()
            .map_err(|_| Error::Invalid)?;
        let Some(bytes) = crate::apply_backup::observe(root.path(), &owner_path, 4096)
            .map_err(|_| Error::Invalid)?
        else {
            continue;
        };
        let owner: Value = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
        if owner["domain"] != domain.as_str() || owner["session"] != session.as_str() {
            return Err(Error::Invalid);
        }
        let target = crate::apply_backup::parents(root.path(), &relative, false)
            .map_err(|_| Error::Invalid)?;
        store
            .append_masked_event(
                domain,
                &plugness_ir::trail_record::Event {
                    kind: "host_event".into(),
                    time: now,
                    session: Some(session.as_str().into()),
                    task: None,
                    attempt: None,
                    actor: "plugness".into(),
                    live_revision: 0,
                    payload: json!({"event":"session_retention","retention_ms":retention}),
                },
            )
            .map_err(|_| Error::Invalid)?;
        // Hold the SQLite writer through eligibility recheck and removal. A
        // concurrent resume/transition cannot make this session active midway.
        let tx = store
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| Error::Invalid)?;
        let eligible:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM attempts a JOIN tasks t ON t.domain=a.domain AND t.task_id=a.task_id WHERE a.domain=?1 AND a.session_id=?2 AND a.ended<=?3 AND t.state IN ('done','failed','cancelled'))",rusqlite::params![domain.as_str(),session.as_str(),cutoff],|r|r.get(0)).map_err(|_|Error::Invalid)?;
        if eligible {
            if !target.starts_with(root.path().join(".plugness/state/sessions")) {
                return Err(Error::Invalid);
            }
            std::fs::remove_dir_all(&target)?;
            removed.push(session.as_str().to_owned());
        }
        tx.commit().map_err(|_| Error::Invalid)?;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seven_sections_preserve_external_actions() {
        let keys = vec!["external-1".into()];
        let input = Handoff {
            attempt_id: "att-1",
            contract_version: 1,
            generated: "now",
            goal: "goal",
            completed: &[],
            verification: &[],
            failed: &[],
            uncertain: None,
            next: None,
            idempotency_keys: &keys,
        };
        let text = handoff(&input).unwrap();
        assert_eq!(text.matches("\n## ").count(), 7);
        assert_eq!(text.matches("none submitted").count(), 2);
        assert!(text.ends_with("external-1\n"));
    }
    #[test]
    fn copy_checkpoint_restores_hashes_and_refuses_cross_domain_volume() {
        let temp =
            std::env::temp_dir().join(format!("plugness-session-volume-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let root = temp.canonicalize().unwrap();
        let work = root.join("work");
        std::fs::create_dir(&work).unwrap();
        std::fs::write(work.join("report.txt"), b"first").unwrap();
        let domain: DomainId = "default".parse().unwrap();
        let session: Name = "session-1".parse().unwrap();
        let volume = Volume::open(&root, &domain, &session).unwrap();
        assert!(Volume::open(&root, &"other".parse().unwrap(), &session).is_err());
        volume.checkpoint_all(&work, 1).unwrap();
        std::fs::write(work.join("report.txt"), b"changed").unwrap();
        std::fs::write(work.join("extra.txt"), b"extra").unwrap();
        volume.restore_copy(&work, 1).unwrap();
        assert!(!work.join("extra.txt").exists());
        assert_eq!(std::fs::read(work.join("report.txt")).unwrap(), b"first");
        std::fs::write(
            root.join(".plugness/state/sessions/session-1/checkpoints/1/report.txt"),
            b"tampered",
        )
        .unwrap();
        assert!(matches!(volume.restore_copy(&work, 1), Err(Error::Changed)));
        assert_eq!(std::fs::read(work.join("report.txt")).unwrap(), b"first");
        drop(volume);
        let mut store =
            crate::sqlite_store::Store::open(&root, &domain, Default::default()).unwrap();
        store.connection.execute("INSERT INTO tasks(domain,task_id,blueprint,state,created,updated,origin) VALUES('default','task-1','worker','done',0,0,'plugness')",[]).unwrap();
        store.connection.execute("INSERT INTO attempts(domain,attempt_id,task_id,contract_version,session_id,host,fingerprint,started,ended,outcome) VALUES('default','att-1','task-1',1,'session-1','codex','fp',0,10,'submitted')",[]).unwrap();
        assert!(
            retain_expired(&root, &mut store, &domain, 29 * 86400000)
                .unwrap()
                .is_empty()
        );
        assert!(
            retain_expired_from_project(
                &root,
                &mut store,
                &domain,
                31 * 86400000,
                &json!({"retention":{"sessions":"60d"}})
            )
            .unwrap()
            .is_empty()
        );
        assert_eq!(
            retain_expired_from_project(
                &root,
                &mut store,
                &domain,
                3 * 86400000,
                &json!({"retention":{"sessions":"2d"}})
            )
            .unwrap(),
            vec!["session-1"]
        );
        assert_eq!(
            store
                .connection
                .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get::<_, u64>(0))
                .unwrap(),
            1
        );
        assert!(store.verify_trail(&domain, 100, None).is_ok());
        drop(store);
        assert_eq!(
            root.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
