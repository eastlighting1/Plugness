//! Confirmed apply transaction: backup, target replacement, record commit last.
//! Preparation is read-only. Caller owns full plan gates and confirmation.
use crate::{
    apply_backup::{self, Change},
    apply_files, atomic_file,
};
use plugness_ir::{applied_merge, applied_record, canonical};
use plugness_types::{ProjectPath, Sha256};
use std::path::{Path, PathBuf};
const RECORD: &str = ".plugness/state/applied.json";

pub struct Target {
    pub change: Change,
    pub record: applied_record::File,
}
pub struct Prepared {
    root: PathBuf,
    host: String,
    snapshot: Sha256,
    changes: Vec<Change>,
    previous: Option<Vec<u8>>,
    record: Vec<u8>,
    max_bytes: u64,
}
/// Source-bound variant. This still does not certify host acceptance.
pub struct Bound {
    transaction: Prepared,
    evidence: crate::apply_evidence::Seal,
    dependencies: Vec<crate::apply_dependencies::Seal>,
}
#[derive(Debug)]
pub enum Error {
    Dependencies(crate::apply_dependencies::Error),
    Evidence(crate::apply_evidence::Error),
    Lock(crate::apply_lock::Error),
    Files(apply_backup::Error),
    Invalid(&'static str),
}
impl From<apply_backup::Error> for Error {
    fn from(value: apply_backup::Error) -> Self {
        Self::Files(value)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum RecordState {
    Written,
    Unchanged,
    NotWritten,
}
#[derive(Debug)]
pub struct Report {
    pub targets: apply_files::Report,
    pub record_state: RecordState,
    pub record_failure: Option<Error>,
}
/// Validates proposed managed hashes, old inventory and exact original bytes.
/// Omitted old paths are refused until an explicit cleanup workflow exists.
pub fn prepare(
    root: &Path,
    host: &str,
    snapshot: &Sha256,
    manifest_version: &str,
    targets: Vec<Target>,
    max_bytes: u64,
) -> Result<Prepared, Error> {
    let root = root
        .canonicalize()
        .map_err(|e| Error::Files(apply_backup::Error::Io(e)))?;
    let path: ProjectPath = RECORD.parse().unwrap();
    let previous = apply_backup::observe(&root, &path, applied_record::MAX_BYTES as u64)?;
    let old = previous
        .as_deref()
        .map(applied_record::parse)
        .transpose()
        .map_err(Error::Invalid)?;
    for target in &targets {
        if target.change.after.len() as u64 > max_bytes {
            return Err(Error::Invalid(
                "proposed target exceeds verification read limit",
            ));
        }
        if target.change.path != target.record.path {
            return Err(Error::Invalid("record/target path mismatch"));
        }
        let path = target.change.path.as_str().to_ascii_lowercase();
        if path == ".plugness" || path == ".plugness/state" || path.starts_with(".plugness/state/")
        {
            return Err(Error::Invalid("internal state is not a managed target"));
        }
        crate::applied_verify::verify(host, snapshot, &target.record, &target.change.after)
            .map_err(Error::Invalid)?;
    }
    if let Some(old_host) = old.as_ref().and_then(|record| record.hosts.get(host)) {
        for file in &old_host.files {
            if !targets.iter().any(|target| target.record.path == file.path) {
                return Err(Error::Invalid("removed managed file requires cleanup"));
            }
        }
    }
    let merged = applied_merge::merge(
        old.as_ref(),
        snapshot,
        host,
        manifest_version,
        targets.iter().map(|target| target.record.clone()).collect(),
    )
    .map_err(Error::Invalid)?;
    let record = applied_record::encode(&merged).map_err(Error::Invalid)?;
    let changes = targets
        .into_iter()
        .map(|target| target.change)
        .collect::<Vec<_>>();
    // Preflight now makes the prepared result reviewable without mutations.
    apply_backup::prepare(&root, &changes, max_bytes)?;
    Ok(Prepared {
        root,
        host: host.into(),
        snapshot: snapshot.clone(),
        changes,
        previous,
        record,
        max_bytes,
    })
}
impl Prepared {
    pub fn with_evidence(self, evidence: crate::apply_evidence::Seal) -> Result<Bound, Error> {
        if !evidence.matches(&self.root, &self.snapshot) {
            return Err(Error::Invalid(
                "freshness evidence belongs to another candidate or project",
            ));
        }
        Ok(Bound {
            transaction: self,
            evidence,
            dependencies: Vec::new(),
        })
    }
    /// Must be called only after the caller's confirmation/--yes decision and
    /// complete plan acceptance. Success here does not certify real-host gates.
    pub fn execute(self, timestamp: &str) -> Result<Report, Error> {
        self.execute_with(timestamp, atomic_file::replace)
    }
    fn execute_with(
        self,
        timestamp: &str,
        commit: impl FnMut(&Path, &[u8]) -> std::io::Result<()>,
    ) -> Result<Report, Error> {
        self.execute_checked(timestamp, commit, || Ok(()))
    }
    fn execute_checked(
        self,
        timestamp: &str,
        mut commit: impl FnMut(&Path, &[u8]) -> std::io::Result<()>,
        check: impl Fn() -> Result<(), Error>,
    ) -> Result<Report, Error> {
        let _guard = crate::apply_lock::wait(
            &self.root,
            crate::apply_lock::PATH,
            std::time::Duration::from_secs(2),
        )
        .map_err(Error::Lock)?;
        check()?;
        let path: ProjectPath = RECORD.parse().unwrap();
        if apply_backup::observe(&self.root, &path, applied_record::MAX_BYTES as u64)?
            != self.previous
        {
            return Err(Error::Invalid("applied record changed before execution"));
        }
        let targets = apply_files::execute(
            &self.root,
            &self.changes,
            timestamp,
            &self.snapshot,
            &self.host,
            self.max_bytes,
        )?;
        let mut report = Report {
            targets,
            record_state: RecordState::NotWritten,
            record_failure: None,
        };
        if report.targets.failure.is_some() {
            return Ok(report);
        }
        let result = (|| {
            check()?;
            for change in &self.changes {
                let bytes = apply_backup::observe(&self.root, &change.path, self.max_bytes)?
                    .ok_or(Error::Invalid("applied target missing"))?;
                if canonical::sha256_hex(&bytes) != canonical::sha256_hex(&change.after) {
                    return Err(Error::Invalid(
                        "applied target changed before record commit",
                    ));
                }
            }
            if apply_backup::observe(&self.root, &path, applied_record::MAX_BYTES as u64)?
                != self.previous
            {
                return Err(Error::Invalid("applied record changed during execution"));
            }
            if self.previous.as_deref() == Some(self.record.as_slice()) {
                return Ok(RecordState::Unchanged);
            }
            apply_backup::parents(&self.root, ".plugness/state", true)?;
            if apply_backup::observe(&self.root, &path, applied_record::MAX_BYTES as u64)?
                != self.previous
            {
                return Err(Error::Invalid("applied record changed before commit"));
            }
            commit(&self.root.join(RECORD), &self.record)
                .map_err(|e| Error::Files(apply_backup::Error::Io(e)))?;
            Ok(RecordState::Written)
        })();
        match result {
            Ok(state) => report.record_state = state,
            Err(error) => report.record_failure = Some(error),
        }
        Ok(report)
    }
}

impl Bound {
    pub fn with_dependencies(mut self, evidence: crate::apply_dependencies::Seal) -> Self {
        self.dependencies.push(evidence);
        self
    }
    pub fn execute(
        self,
        timestamp: &str,
        classify_text: impl Fn(&str, &[u8]) -> bool,
    ) -> Result<Report, Error> {
        let evidence = self.evidence;
        self.transaction
            .execute_checked(timestamp, atomic_file::replace, || {
                for dependency in &self.dependencies {
                    dependency.recheck().map_err(Error::Dependencies)?;
                }
                evidence.recheck(&classify_text).map_err(Error::Evidence)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-transaction-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn target(path: &str, before: Option<&[u8]>, after: &[u8]) -> Target {
        Target {
            change: Change {
                path: path.parse().unwrap(),
                before: before.map(|b| canonical::sha256_hex(b).parse().unwrap()),
                after: after.to_vec(),
            },
            record: applied_record::File {
                path: path.parse().unwrap(),
                kind: applied_record::Kind::Whole,
                managed_sha256: plugness_ir::managed_drift::normalized_hash(after),
                entries: None,
                block_lines: None,
            },
        }
    }
    fn snapshot() -> Sha256 {
        "a".repeat(64).parse().unwrap()
    }
    #[test]
    fn bound_transaction_rechecks_sources_under_lock_before_backup_and_before_commit() {
        let root = Root::new();
        fs::write(root.0.join("config.yaml"), b"source").unwrap();
        let raw = serde_json::json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[{"path":"config.yaml","sha256":canonical::sha256_hex(b"source")}],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]});
        let doc = plugness_ir::document::normalize_direct_ir(&raw, &"config.json".parse().unwrap())
            .unwrap()
            .value;
        let candidate = plugness_ir::snapshot::candidate(&doc).unwrap();
        let digest: Sha256 = candidate
            .id
            .strip_prefix("sha256:")
            .unwrap()
            .parse()
            .unwrap();
        let capture = || {
            crate::apply_evidence::capture(
                &root.0,
                &doc,
                &digest,
                4096,
                crate::extension_code::Limits {
                    max_entries: 10,
                    max_bytes: 4096,
                },
                |_, _| true,
            )
            .unwrap()
        };
        let seal = capture();
        let bound = prepare(
            &root.0,
            "claude",
            &digest,
            "fixture",
            vec![target("x", None, b"new")],
            4096,
        )
        .unwrap()
        .with_evidence(seal)
        .unwrap();
        fs::write(root.0.join("config.yaml"), b"edited").unwrap();
        assert!(matches!(
            bound.execute("20261130T010203Z", |_, _| true),
            Err(Error::Evidence(_))
        ));
        assert!(!root.0.join("x").exists());
        assert!(!root.0.join(".plugness/state/backups").exists());
        fs::write(root.0.join("config.yaml"), b"source").unwrap();
        let seal = capture();
        fs::write(root.0.join("manifest.yaml"), b"known").unwrap();
        let dependency = crate::apply_dependencies::capture(&[crate::apply_dependencies::Spec {
            root: root.0.clone(),
            path: "manifest.yaml".parse().unwrap(),
            expected: canonical::sha256_hex(b"known").parse().unwrap(),
            max_bytes: 4096,
        }])
        .unwrap();
        let bound = prepare(
            &root.0,
            "claude",
            &digest,
            "fixture",
            vec![target("x", None, b"new")],
            4096,
        )
        .unwrap()
        .with_evidence(seal)
        .unwrap()
        .with_dependencies(dependency);
        fs::write(root.0.join("manifest.yaml"), b"other").unwrap();
        assert!(matches!(
            bound.execute("20261130T015203Z", |_, _| true),
            Err(Error::Dependencies(_))
        ));
        assert!(!root.0.join("x").exists());
        assert!(!root.0.join(".plugness/state/backups").exists());
        let seal = capture();
        let prepared = prepare(
            &root.0,
            "claude",
            &digest,
            "fixture",
            vec![target("x", None, b"new")],
            4096,
        )
        .unwrap();
        let checks = std::cell::Cell::new(0);
        let report = prepared
            .execute_checked("20261130T020203Z", atomic_file::replace, || {
                checks.set(checks.get() + 1);
                if checks.get() == 2 {
                    fs::write(root.0.join("config.yaml"), b"edited").unwrap();
                }
                seal.recheck(|_, _| true).map_err(Error::Evidence)
            })
            .unwrap();
        assert!(matches!(report.record_failure, Some(Error::Evidence(_))));
        assert_eq!(report.record_state, RecordState::NotWritten);
        assert_eq!(fs::read(root.0.join("x")).unwrap(), b"new");
        assert!(!root.0.join(RECORD).exists());
        assert!(report.targets.backup.unwrap().join("backup.json").exists());
    }
    #[test]
    fn lock_covers_record_commit_and_stale_prepared_writer_is_rejected() {
        let root = Root::new();
        let first = prepare(
            &root.0,
            "claude",
            &snapshot(),
            "fixture",
            vec![target("x", None, b"first")],
            1024,
        )
        .unwrap();
        let stale = prepare(
            &root.0,
            "claude",
            &snapshot(),
            "fixture",
            vec![target("x", None, b"second")],
            1024,
        )
        .unwrap();
        let held = crate::apply_lock::acquire(&root.0).unwrap();
        let blocked = prepare(
            &root.0,
            "claude",
            &snapshot(),
            "fixture",
            vec![target("x", None, b"third")],
            1024,
        )
        .unwrap();
        assert!(matches!(
            blocked.execute("20261130T010203Z"),
            Err(Error::Lock(crate::apply_lock::Error::Busy))
        ));
        assert!(!root.0.join("x").exists());
        assert!(!root.0.join(".plugness/state/backups").exists());
        drop(held);
        let result = first
            .execute_with("20261130T010203Z", |path, bytes| {
                assert!(matches!(
                    crate::apply_lock::acquire(&root.0),
                    Err(crate::apply_lock::Error::Busy)
                ));
                atomic_file::replace(path, bytes)
            })
            .unwrap();
        assert_eq!(result.record_state, RecordState::Written);
        assert!(stale.execute("20261130T020203Z").is_err());
        assert_eq!(fs::read(root.0.join("x")).unwrap(), b"first");
        assert_eq!(
            fs::read_dir(root.0.join(".plugness/state/backups"))
                .unwrap()
                .count(),
            1
        );
        drop(crate::apply_lock::acquire(&root.0).unwrap());
    }
    #[test]
    fn commits_last_preserves_other_host_and_repeat_is_byte_identical() {
        let root = Root::new();
        let prepared = prepare(
            &root.0,
            "claude",
            &snapshot(),
            "fixture",
            vec![target("x", None, b"first\r\n")],
            1024,
        )
        .unwrap();
        assert!(!root.0.join(".plugness").exists());
        let first = prepared.execute("20261130T010203Z").unwrap();
        assert_eq!(first.record_state, RecordState::Written);
        let old = fs::read(root.0.join(RECORD)).unwrap();
        let second = prepare(
            &root.0,
            "claude",
            &snapshot(),
            "fixture",
            vec![target("x", Some(b"first\r\n"), b"first\r\n")],
            1024,
        )
        .unwrap()
        .execute("20261130T020203Z")
        .unwrap();
        assert_eq!(second.record_state, RecordState::Unchanged);
        assert!(second.targets.backup.is_none());
        assert_eq!(fs::read(root.0.join(RECORD)).unwrap(), old);
        let third = prepare(
            &root.0,
            "codex",
            &snapshot(),
            "fixture",
            vec![target("y", None, b"second")],
            1024,
        )
        .unwrap()
        .execute("20261130T030203Z")
        .unwrap();
        assert_eq!(third.record_state, RecordState::Written);
        let merged = applied_record::parse(&fs::read(root.0.join(RECORD)).unwrap()).unwrap();
        assert_eq!(
            merged.hosts["claude"],
            applied_record::parse(&old).unwrap().hosts["claude"]
        );
        assert_eq!(merged.hosts.len(), 2);
    }
    #[test]
    fn record_commit_failure_preserves_old_record_and_complete_backups() {
        let root = Root::new();
        prepare(
            &root.0,
            "claude",
            &snapshot(),
            "fixture",
            vec![target("x", None, b"old")],
            1024,
        )
        .unwrap()
        .execute("20261130T010203Z")
        .unwrap();
        let old = fs::read(root.0.join(RECORD)).unwrap();
        let result = prepare(
            &root.0,
            "claude",
            &snapshot(),
            "fixture",
            vec![target("x", Some(b"old"), b"new")],
            1024,
        )
        .unwrap()
        .execute_with("20261130T020203Z", |_, _| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "injected record failure",
            ))
        })
        .unwrap();
        assert_eq!(result.record_state, RecordState::NotWritten);
        assert!(result.record_failure.is_some());
        assert_eq!(fs::read(root.0.join(RECORD)).unwrap(), old);
        assert_eq!(
            fs::read(result.targets.backup.unwrap().join("x")).unwrap(),
            b"old"
        );
        assert_eq!(fs::read(root.0.join("x")).unwrap(), b"new");
    }
    #[test]
    fn rejects_bad_managed_hash_and_changed_record_before_writes() {
        let root = Root::new();
        let mut bad = target("x", None, b"new");
        bad.record.managed_sha256 = snapshot();
        assert!(prepare(&root.0, "claude", &snapshot(), "fixture", vec![bad], 1024).is_err());
        assert!(!root.0.join(".plugness").exists());
        let prepared = prepare(
            &root.0,
            "claude",
            &snapshot(),
            "fixture",
            vec![target("x", None, b"new")],
            1024,
        )
        .unwrap();
        fs::create_dir_all(root.0.join(".plugness/state")).unwrap();
        fs::write(root.0.join(RECORD), b"concurrent edit").unwrap();
        assert!(prepared.execute("20261130T010203Z").is_err());
        assert!(!root.0.join("x").exists());
        assert!(!root.0.join(".plugness/state/backups").exists());
    }
}
