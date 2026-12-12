//! Pure source-stat comparison (FR-FEP-11/DR-RBL-21). The hook must not hash
//! files or invoke a frontend; callers supply filesystem observations.
use crate::snapshot::FileStamp;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Caller reports one complete latest-load attempt. A successful payload must
/// be freshly validated and have consistent before/after source observations.
#[derive(Debug)]
pub enum LoadAttempt<T, E> {
    ChangedDuringLoad,
    Consistent(T),
    ConfigError(E),
    ReadFailure,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LoadStep<T, E> {
    /// Immediate re-read, numbered 1 through 3; no delay is requested.
    Retry(u8),
    Loaded(T),
    ConfigError {
        code: &'static str,
        diagnostics: E,
    },
    ReaderFailure {
        code: &'static str,
    },
}

/// DR-RDR-17 bounded retry protocol. It holds no old snapshot to fall back to.
#[derive(Debug, Default)]
pub struct LatestLoad {
    rereads: u8,
    terminal: bool,
    last_observed: std::time::Duration,
    retry_started: Option<std::time::Duration>,
}

impl LatestLoad {
    /// Supply monotonic elapsed time from the start of this load. The retry
    /// window begins when the initial unstable read requests its first retry;
    /// initial I/O is not itself a retry. Callers must also bound blocking I/O.
    pub fn observe_at<T, E>(
        &mut self,
        elapsed: std::time::Duration,
        attempt: LoadAttempt<T, E>,
    ) -> Result<LoadStep<T, E>, &'static str> {
        if self.terminal {
            return Err("latest load already finished");
        }
        if elapsed < self.last_observed {
            self.terminal = true;
            return Err("latest load clock moved backwards");
        }
        self.last_observed = elapsed;
        if let Some(start) = self.retry_started {
            let window = std::time::Duration::from_millis(
                plugness_types::parameters::defaults::READ_RETRY_WINDOW_MS,
            );
            // Keep explicit configuration diagnostics, never an old snapshot.
            // A consistent result at the boundary is valid; no further retry
            // may start there. Sub-millisecond overruns are not rounded away.
            if !matches!(&attempt, LoadAttempt::ConfigError(_))
                && (elapsed - start > window
                    || (elapsed - start == window
                        && matches!(&attempt, LoadAttempt::ChangedDuringLoad)))
            {
                self.terminal = true;
                return Ok(LoadStep::ReaderFailure { code: "PLG-9056" });
            }
        }
        let step = self.observe(attempt)?;
        if matches!(&step, LoadStep::Retry(_)) && self.retry_started.is_none() {
            self.retry_started = Some(elapsed);
        }
        Ok(step)
    }

    fn observe<T, E>(
        &mut self,
        attempt: LoadAttempt<T, E>,
    ) -> Result<LoadStep<T, E>, &'static str> {
        if self.terminal {
            return Err("latest load already finished");
        }
        let step = match attempt {
            LoadAttempt::ChangedDuringLoad
                if self.rereads < plugness_types::parameters::defaults::READ_MAX_RETRIES =>
            {
                self.rereads += 1;
                return Ok(LoadStep::Retry(self.rereads));
            }
            LoadAttempt::ChangedDuringLoad | LoadAttempt::ReadFailure => {
                LoadStep::ReaderFailure { code: "PLG-9056" }
            }
            LoadAttempt::ConfigError(diagnostics) => LoadStep::ConfigError {
                code: "PLG-9054",
                diagnostics,
            },
            LoadAttempt::Consistent(value) => LoadStep::Loaded(value),
        };
        self.terminal = true;
        Ok(step)
    }
}

#[test]
fn latest_retry_window_uses_monotonic_time_and_exact_boundary() {
    use std::time::Duration;
    let start = Duration::from_secs(1);
    let boundary = start + Duration::from_millis(20);
    for (when, expected) in [
        (boundary, LoadStep::Loaded("fresh")),
        (
            boundary + Duration::from_nanos(1),
            LoadStep::ReaderFailure { code: "PLG-9056" },
        ),
    ] {
        let mut load = LatestLoad::default();
        assert_eq!(
            load.observe_at::<&str, ()>(start, LoadAttempt::ChangedDuringLoad)
                .unwrap(),
            LoadStep::Retry(1)
        );
        assert_eq!(
            load.observe_at::<&str, ()>(when, LoadAttempt::Consistent("fresh"))
                .unwrap(),
            expected
        );
        assert!(
            load.observe_at::<&str, ()>(when, LoadAttempt::Consistent("old"))
                .is_err()
        );
    }
    let mut load = LatestLoad::default();
    load.observe_at::<(), ()>(start, LoadAttempt::ChangedDuringLoad)
        .unwrap();
    assert_eq!(
        load.observe_at::<(), ()>(boundary, LoadAttempt::ChangedDuringLoad)
            .unwrap(),
        LoadStep::ReaderFailure { code: "PLG-9056" }
    );
    let mut load = LatestLoad::default();
    load.observe_at::<(), ()>(start, LoadAttempt::ChangedDuringLoad)
        .unwrap();
    assert!(
        load.observe_at::<(), ()>(
            start - Duration::from_nanos(1),
            LoadAttempt::ChangedDuringLoad
        )
        .is_err()
    );
    assert!(
        load.observe_at::<(), ()>(start, LoadAttempt::Consistent(()))
            .is_err()
    );
    let mut load = LatestLoad::default();
    load.observe_at::<(), &str>(start, LoadAttempt::ChangedDuringLoad)
        .unwrap();
    assert_eq!(
        load.observe_at::<(), &str>(
            boundary + Duration::from_millis(1),
            LoadAttempt::ConfigError("invalid")
        )
        .unwrap(),
        LoadStep::ConfigError {
            code: "PLG-9054",
            diagnostics: "invalid"
        }
    );
}

#[test]
fn latest_loading_stops_after_three_rereads_and_never_falls_back_on_invalid_edit() {
    let mut load = LatestLoad::default();
    for attempt in 1..=3 {
        assert_eq!(
            load.observe::<&str, Vec<&str>>(LoadAttempt::ChangedDuringLoad)
                .unwrap(),
            LoadStep::Retry(attempt)
        );
    }
    assert_eq!(
        load.observe::<&str, Vec<&str>>(LoadAttempt::ChangedDuringLoad)
            .unwrap(),
        LoadStep::ReaderFailure { code: "PLG-9056" }
    );
    assert!(
        load.observe::<&str, Vec<&str>>(LoadAttempt::Consistent("old snapshot"))
            .is_err()
    );
    let mut load = LatestLoad::default();
    assert_eq!(
        load.observe::<&str, Vec<&str>>(LoadAttempt::ChangedDuringLoad)
            .unwrap(),
        LoadStep::Retry(1)
    );
    assert_eq!(
        load.observe::<&str, Vec<&str>>(LoadAttempt::ConfigError(vec!["PLG-3104"]))
            .unwrap(),
        LoadStep::ConfigError {
            code: "PLG-9054",
            diagnostics: vec!["PLG-3104"]
        }
    );
    assert!(
        load.observe::<&str, Vec<&str>>(LoadAttempt::Consistent("old snapshot"))
            .is_err()
    );
    let mut load = LatestLoad::default();
    assert_eq!(
        load.observe::<&str, ()>(LoadAttempt::Consistent("fresh snapshot"))
            .unwrap(),
        LoadStep::Loaded("fresh snapshot")
    );
    assert!(
        load.observe::<&str, ()>(LoadAttempt::ChangedDuringLoad)
            .is_err()
    );
}

#[derive(Debug, Clone, Copy)]
pub enum Observation {
    Present(FileStamp),
    Missing,
    Unreadable,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StaleReason {
    Changed { size: bool, mtime: bool },
    Missing,
    Unreadable,
    Unobserved,
}

#[derive(Debug, PartialEq, Eq)]
pub struct StaleInput {
    pub code: &'static str,
    pub path: String,
    pub reason: StaleReason,
}

/// Reader-only observation: hash of bytes read plus stats on both sides of the
/// read. Hooks use Observation instead, so they need no content hash.
#[derive(Debug)]
pub struct FileRead {
    pub before: FileStamp,
    pub after: FileStamp,
    pub sha256: plugness_types::Sha256,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ReaderChange {
    pub path: String,
    pub unobserved: bool,
    pub changed_during_read: bool,
    pub size_changed: bool,
    pub mtime_changed: bool,
    pub hash_changed: bool,
}

/// DR-RDR-17 evidence comparison. A caller retries/recompiles on changes; it
/// must never label the old snapshot as latest after failed validation.
pub fn check_reader(
    inputs: &Value,
    reads: &BTreeMap<String, FileRead>,
) -> Result<Vec<ReaderChange>, &'static str> {
    // Reuse path/duplicate/stat shape validation, independent of observations.
    check(inputs, &BTreeMap::new())?;
    let mut changes = Vec::new();
    for input in inputs.as_array().ok_or("inputs must be an array")? {
        let path = input["path"].as_str().ok_or("input path missing")?;
        if path.starts_with("plugness:pack/") {
            continue;
        }
        let hash = input["sha256"]
            .as_str()
            .ok_or("input hash missing")?
            .parse::<plugness_types::Sha256>()
            .map_err(|_| "invalid input hash")?;
        let Some(read) = reads.get(path) else {
            changes.push(ReaderChange {
                path: path.into(),
                unobserved: true,
                changed_during_read: false,
                size_changed: false,
                mtime_changed: false,
                hash_changed: false,
            });
            continue;
        };
        let change = ReaderChange {
            path: path.into(),
            unobserved: false,
            changed_during_read: read.before.size != read.after.size
                || read.before.mtime_ms != read.after.mtime_ms,
            size_changed: Some(read.after.size) != input["size"].as_u64(),
            mtime_changed: Some(read.after.mtime_ms) != input["mtimeMs"].as_i64(),
            hash_changed: read.sha256 != hash,
        };
        if change.changed_during_read
            || change.size_changed
            || change.mtime_changed
            || change.hash_changed
        {
            changes.push(change);
        }
    }
    Ok(changes)
}

#[test]
fn reader_detects_equal_stat_content_changes_and_unstable_reads() {
    use serde_json::json;
    let inputs = json!([{"path":"source.json","size":4,"mtimeMs":12,"sha256":"a".repeat(64)}, {"path":"plugness:pack/starter@1"}]);
    let stamp = FileStamp {
        size: 4,
        mtime_ms: 12,
    };
    let mut reads = BTreeMap::from([(
        "source.json".into(),
        FileRead {
            before: stamp,
            after: stamp,
            sha256: "a".repeat(64).parse().unwrap(),
        },
    )]);
    assert!(check_reader(&inputs, &reads).unwrap().is_empty());
    reads.get_mut("source.json").unwrap().sha256 = "b".repeat(64).parse().unwrap();
    let changed = check_reader(&inputs, &reads).unwrap();
    assert!(changed[0].hash_changed);
    assert!(!changed[0].size_changed && !changed[0].mtime_changed);
    reads.get_mut("source.json").unwrap().before.mtime_ms = 11;
    assert!(check_reader(&inputs, &reads).unwrap()[0].changed_during_read);
    assert!(check_reader(&inputs, &BTreeMap::new()).unwrap()[0].unobserved);
    let mut invalid = inputs;
    invalid[0]["sha256"] = json!("invalid");
    assert!(check_reader(&invalid, &reads).is_err());
}

/// `inputs` is the sidecar input array including size/mtimeMs for each file.
/// All entries must be observed; absent observations cannot establish freshness.
/// Pack URIs are deliberately skipped. Additional observations are irrelevant.
pub fn check(
    inputs: &Value,
    observed: &BTreeMap<String, Observation>,
) -> Result<Vec<StaleInput>, &'static str> {
    let mut seen = BTreeSet::new();
    let mut stale = Vec::new();
    for input in inputs.as_array().ok_or("inputs must be an array")? {
        let path = input["path"].as_str().ok_or("input path missing")?;
        if !seen.insert(path) {
            return Err("duplicate input path");
        }
        if path.starts_with("plugness:pack/") {
            continue;
        }
        path.parse::<plugness_types::ProjectPath>()
            .map_err(|_| "invalid input path")?;
        let expected = FileStamp {
            size: input["size"].as_u64().ok_or("input size missing")?,
            mtime_ms: input["mtimeMs"].as_i64().ok_or("input mtime missing")?,
        };
        let reason = match observed.get(path) {
            Some(Observation::Present(actual)) => {
                let size = actual.size != expected.size;
                let mtime = actual.mtime_ms != expected.mtime_ms;
                if !size && !mtime {
                    continue;
                }
                StaleReason::Changed { size, mtime }
            }
            Some(Observation::Missing) => StaleReason::Missing,
            Some(Observation::Unreadable) => StaleReason::Unreadable,
            None => StaleReason::Unobserved,
        };
        stale.push(StaleInput {
            code: "PLG-9003",
            path: path.into(),
            reason,
        });
    }
    Ok(stale)
}

#[test]
fn freshness_checks_all_file_stats_and_never_requires_pack_or_hash_observations() {
    use serde_json::json;
    let inputs = json!([
        {"path":"a.json","size":10,"mtimeMs":20,"sha256":"unused by hook"},
        {"path":"b.json","size":10,"mtimeMs":20},
        {"path":"c.json","size":10,"mtimeMs":20},
        {"path":"d.json","size":10,"mtimeMs":20},
        {"path":"plugness:pack/starter@1"}
    ]);
    let mut observed = BTreeMap::from([
        (
            "a.json".into(),
            Observation::Present(FileStamp {
                size: 10,
                mtime_ms: 20,
            }),
        ),
        (
            "b.json".into(),
            Observation::Present(FileStamp {
                size: 11,
                mtime_ms: 20,
            }),
        ),
        ("c.json".into(), Observation::Missing),
        ("d.json".into(), Observation::Unreadable),
    ]);
    let failures = check(&inputs, &observed).unwrap();
    assert_eq!(failures.len(), 3);
    assert_eq!(
        failures[0].reason,
        StaleReason::Changed {
            size: true,
            mtime: false
        }
    );
    assert_eq!(failures[1].reason, StaleReason::Missing);
    assert_eq!(failures[2].reason, StaleReason::Unreadable);
    observed.remove("a.json");
    assert_eq!(
        check(&inputs, &observed).unwrap()[0].reason,
        StaleReason::Unobserved
    );
    for name in ["a.json", "b.json", "c.json", "d.json"] {
        observed.insert(
            name.into(),
            Observation::Present(FileStamp {
                size: 10,
                mtime_ms: 20,
            }),
        );
    }
    assert!(check(&inputs, &observed).unwrap().is_empty());
    observed.insert(
        "a.json".into(),
        Observation::Present(FileStamp {
            size: 10,
            mtime_ms: 21,
        }),
    );
    assert_eq!(
        check(&inputs, &observed).unwrap()[0].reason,
        StaleReason::Changed {
            size: false,
            mtime: true
        }
    );
    assert!(check(&json!([{"path":"a.json"}]), &observed).is_err());
}
