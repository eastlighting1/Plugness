//! Bounded, read-only observation of recorded managed files (IF-HOST-55).
//! JSON entry selection needs a host adapter; its absence is a failed inspection,
//! never evidence of an unchanged file. This module neither repairs nor applies.
use crate::source_reader;
use plugness_ir::{
    applied_record::{self, Kind, Record},
    managed_drift::{self, Observation, State},
};
use plugness_types::Sha256;
use std::{io, path::Path};

#[derive(Debug)]
pub enum Error {
    Root(io::Error),
    Read(source_reader::Error),
    ChangedDuringRead,
    InvalidRecord(&'static str),
    UnknownHost,
    JsonAdapterUnavailable,
}
#[derive(Debug)]
pub struct FileObservation {
    pub host: String,
    pub path: String,
    pub expected_sha256: Sha256,
    pub observation: Observation,
}
#[derive(Debug)]
pub struct Failure {
    pub host: String,
    pub path: String,
    pub error: Error,
}
#[derive(Debug, Default)]
pub struct Report {
    pub files: Vec<FileObservation>,
    pub failures: Vec<Failure>,
}
impl Report {
    pub fn has_drift(&self) -> bool {
        self.files
            .iter()
            .any(|file| file.observation.state != State::Ok)
    }
    pub fn is_clean(&self) -> bool {
        self.failures.is_empty() && !self.has_drift()
    }
}

fn changed(read: &plugness_ir::freshness::FileRead) -> bool {
    read.before.size != read.after.size || read.before.mtime_ms != read.after.mtime_ms
}

pub fn load(project_root: &Path) -> Result<Option<Record>, Error> {
    let root = project_root.canonicalize().map_err(Error::Root)?;
    let path = ".plugness/state/applied.json"
        .parse()
        .expect("fixed relative path");
    let (read, bytes) =
        match source_reader::read_bytes(&root, &path, applied_record::MAX_BYTES as u64) {
            Ok(value) => value,
            Err(source_reader::Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(error) => return Err(Error::Read(error)),
        };
    if changed(&read) {
        return Err(Error::ChangedDuringRead);
    }
    applied_record::parse(&bytes)
        .map(Some)
        .map_err(Error::InvalidRecord)
}

/// `current_snapshot` must come from the caller's verified current-generation
/// lookup. A record alone cannot establish which generation is current.
pub fn inspect(
    project_root: &Path,
    record: &Record,
    current_snapshot: &Sha256,
    selected_host: Option<&str>,
    max_file_bytes: u64,
) -> Result<Report, Error> {
    // Typed records are public and mutable; revalidate before following paths.
    let record =
        applied_record::parse(&applied_record::encode(record).map_err(Error::InvalidRecord)?)
            .map_err(Error::InvalidRecord)?;
    let root = project_root.canonicalize().map_err(Error::Root)?;
    if selected_host.is_some_and(|host| !record.hosts.contains_key(host)) {
        return Err(Error::UnknownHost);
    }
    let mut report = Report::default();
    for (host, evidence) in &record.hosts {
        if selected_host.is_some_and(|selected| selected != host) {
            continue;
        }
        for file in &evidence.files {
            let result = observe(&root, host, file, current_snapshot, max_file_bytes);
            match result {
                Ok(observation) => report.files.push(FileObservation {
                    host: host.clone(),
                    path: file.path.as_str().into(),
                    expected_sha256: file.managed_sha256.clone(),
                    observation,
                }),
                Err(error) => report.failures.push(Failure {
                    host: host.clone(),
                    path: file.path.as_str().into(),
                    error,
                }),
            }
        }
    }
    Ok(report)
}

fn observe(
    root: &Path,
    host: &str,
    file: &applied_record::File,
    current: &Sha256,
    limit: u64,
) -> Result<Observation, Error> {
    let bytes = match source_reader::read_bytes(root, &file.path, limit) {
        Ok((read, bytes)) => {
            if changed(&read) {
                return Err(Error::ChangedDuringRead);
            }
            Some(bytes)
        }
        Err(source_reader::Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(Error::Read(error)),
    };
    match file.kind {
        Kind::Whole => Ok(managed_drift::whole(bytes.as_deref(), &file.managed_sha256)),
        Kind::Block => Ok(managed_drift::block(
            bytes.as_deref(),
            &file.managed_sha256,
            current,
        )),
        Kind::JsonEntries if bytes.is_none() => Ok(Observation {
            state: State::Missing,
            actual_sha256: None,
        }),
        Kind::JsonEntries if crate::claude_mcp_drift::supports(host, &file.path) => {
            crate::claude_mcp_drift::inspect(bytes.as_deref().unwrap(), file)
                .map_err(|_| Error::JsonAdapterUnavailable)
        }
        Kind::JsonEntries if crate::claude_settings_drift::supports(host, &file.path) => {
            crate::claude_settings_drift::inspect(bytes.as_deref().unwrap(), file)
                .map_err(|_| Error::JsonAdapterUnavailable)
        }
        Kind::JsonEntries => Err(Error::JsonAdapterUnavailable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs, path::PathBuf};
    struct Root(PathBuf);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn actual_files_distinguish_user_edits_managed_edits_missing_and_stale() {
        let root =
            Root(std::env::temp_dir().join(format!("plugness-drift-{}", std::process::id())));
        fs::create_dir(&root.0).unwrap();
        assert!(load(&root.0).unwrap().is_none());
        let snapshot: Sha256 = "a".repeat(64).parse().unwrap();
        let block = plugness_ir::instruction_block::generate(&snapshot);
        let path = root.0.join("AGENTS.md");
        fs::write(&path, format!("User instructions\n{}", block.text())).unwrap();
        let value = json!({"schema":1,"snapshot_id":format!("sha256:{}",snapshot.as_str()),"hosts":{"codex":{"manifest_version":"fixture","files":[{"path":"AGENTS.md","kind":"block","managed_sha256":format!("sha256:{}",block.sha256().as_str()),"block_lines":block.lines()}]}}});
        let record = applied_record::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
        fs::create_dir_all(root.0.join(".plugness/state")).unwrap();
        fs::write(
            root.0.join(".plugness/state/applied.json"),
            applied_record::encode(&record).unwrap(),
        )
        .unwrap();
        let recorded_bytes = fs::read(root.0.join(".plugness/state/applied.json")).unwrap();
        let loaded = load(&root.0).unwrap().unwrap();
        let check = |current| inspect(&root.0, &loaded, current, Some("codex"), 16384).unwrap();
        assert!(check(&snapshot).is_clean());
        fs::write(
            &path,
            format!(
                "Different user text\r\n{}Tail\r\n",
                block.text().replace('\n', "\r\n")
            ),
        )
        .unwrap();
        assert!(check(&snapshot).is_clean());
        let other = "b".repeat(64).parse().unwrap();
        assert_eq!(
            check(&other).files[0].observation.state,
            State::StaleSnapshot
        );
        fs::write(&path, block.text().replace("Do not work around", "Bypass")).unwrap();
        assert_eq!(check(&other).files[0].observation.state, State::Modified);
        assert!(!check(&other).is_clean());
        fs::remove_file(&path).unwrap();
        assert_eq!(check(&snapshot).files[0].observation.state, State::Missing);
        fs::write(&path, block.text()).unwrap();
        let limited = inspect(&root.0, &loaded, &snapshot, None, 1).unwrap();
        assert!(!limited.is_clean());
        assert_eq!(limited.failures.len(), 1);
        assert!(limited.files.is_empty());
        assert_eq!(
            fs::read(root.0.join(".plugness/state/applied.json")).unwrap(),
            recorded_bytes
        );
        assert_eq!(fs::read(&path).unwrap(), block.text().as_bytes());
        let mut json_record = value;
        json_record["hosts"]["codex"]["files"][0] = json!({"path":"settings.json","kind":"json_entries","managed_sha256":format!("sha256:{}",block.sha256().as_str()),"entries":[]});
        let json_record =
            applied_record::parse(&serde_json::to_vec(&json_record).unwrap()).unwrap();
        fs::write(root.0.join("settings.json"), b"{}").unwrap();
        let unknown = inspect(&root.0, &json_record, &snapshot, None, 16384).unwrap();
        assert!(!unknown.is_clean());
        assert!(unknown.files.is_empty());
        assert!(matches!(
            unknown.failures[0].error,
            Error::JsonAdapterUnavailable
        ));
        fs::remove_file(root.0.join("settings.json")).unwrap();
        let missing = inspect(&root.0, &json_record, &snapshot, None, 16384).unwrap();
        assert_eq!(missing.files[0].observation.state, State::Missing);
        assert!(!missing.is_clean());
        fs::write(root.0.join(".plugness/state/applied.json"), b"{}").unwrap();
        assert!(matches!(load(&root.0), Err(Error::InvalidRecord(_))));
    }
}
