//! Read-only config.drift operation (IF-CLI-17 / IF-HOST-55).
//! Unavailable evidence is an error, not a clean managed-file report.
use crate::{drift_inspection, snapshot_publication};
use serde_json::{Value, json};
use std::path::Path;

pub struct Output {
    pub exit_code: u8,
    pub data: Value,
    pub diagnostics: Vec<Value>,
    pub text: String,
}

fn failure(exit_code: u8, reason: &'static str) -> Output {
    Output {
        exit_code,
        data: json!({"reason":reason}),
        diagnostics: vec![],
        text: reason.into(),
    }
}

fn reason(error: &drift_inspection::Error) -> &'static str {
    match error {
        drift_inspection::Error::Root(_) => "project_root_unavailable",
        drift_inspection::Error::Read(_) => "managed_file_read_failed",
        drift_inspection::Error::ChangedDuringRead => "managed_file_changed_during_read",
        drift_inspection::Error::InvalidRecord(_) => "applied_record_invalid",
        drift_inspection::Error::UnknownHost => "host_not_applied",
        drift_inspection::Error::JsonAdapterUnavailable => "managed_json_adapter_unavailable",
    }
}

pub fn inspect(project_root: &Path, host: Option<&str>) -> Output {
    if host.is_some_and(|host| !["claude", "codex"].contains(&host)) {
        return failure(2, "invalid_drift_host");
    }
    let record = match drift_inspection::load(project_root) {
        Ok(Some(record)) => record,
        Ok(None) => return failure(3, "applied_record_missing"),
        Err(error) => return failure(3, reason(&error)),
    };
    if host.is_some_and(|host| !record.hosts.contains_key(host)) {
        return failure(3, "host_not_applied");
    }
    // Reading the active reference alone is insufficient: the referenced
    // snapshot and origin sidecar must pass the existing integrity reader.
    let current = match snapshot_publication::read_current(project_root) {
        Ok(Some(current)) => current,
        Ok(None) => return failure(3, "current_snapshot_missing"),
        Err(_) => return failure(3, "current_snapshot_invalid"),
    };
    match drift_inspection::inspect(
        project_root,
        &record,
        &current.digest,
        host,
        // The launcher is a copy of the executable; apply writes up to this size.
        crate::config_ready::MAX,
    ) {
        Ok(report) => project(report),
        Err(error) => failure(3, reason(&error)),
    }
}

fn project(mut report: drift_inspection::Report) -> Output {
    report
        .files
        .sort_by(|left, right| (&left.path, &left.host).cmp(&(&right.path, &right.host)));
    report
        .failures
        .sort_by(|left, right| (&left.path, &left.host).cmp(&(&right.path, &right.host)));
    let files: Vec<_> = report.files.iter().map(|file| json!({
        "path":file.path,
        "state":file.observation.state.as_str(),
        "expected_sha256":format!("sha256:{}",file.expected_sha256.as_str()),
        "actual_sha256":file.observation.actual_sha256.as_ref().map(|hash|format!("sha256:{}",hash.as_str())),
    })).collect();
    if !report.failures.is_empty() {
        let unsupported_only = report
            .failures
            .iter()
            .all(|item| matches!(item.error, drift_inspection::Error::JsonAdapterUnavailable));
        return Output {
            exit_code: if unsupported_only { 1 } else { 3 },
            data: json!({"reason":"drift_inspection_incomplete","inspection":{
                "files":files,
                "failures":report.failures.iter().map(|item|json!({"host":item.host,"path":item.path,"reason":reason(&item.error)})).collect::<Vec<_>>()
            }}),
            diagnostics: vec![],
            text: "Drift inspection incomplete; some managed files could not be evaluated.".into(),
        };
    }
    let drifted = report.has_drift();
    let text = report
        .files
        .iter()
        .map(|file| format!("{}  {}", file.observation.state.as_str(), file.path))
        .collect::<Vec<_>>()
        .join("\n");
    Output {
        exit_code: if drifted { 10 } else { 0 },
        data: json!({"drifted":drifted,"files":files}),
        diagnostics: vec![],
        text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::managed_drift::{Observation, State};
    use std::{fs, io};

    fn file(path: &str, state: State) -> drift_inspection::FileObservation {
        drift_inspection::FileObservation {
            host: "codex".into(),
            path: path.into(),
            expected_sha256: "a".repeat(64).parse().unwrap(),
            observation: Observation {
                state,
                actual_sha256: (state != State::Missing).then(|| {
                    (if state == State::Modified { "b" } else { "a" })
                        .repeat(64)
                        .parse()
                        .unwrap()
                }),
            },
        }
    }
    #[test]
    fn complete_results_have_contract_hashes_sorted_rows_and_drift_exit() {
        let output = project(drift_inspection::Report {
            files: vec![
                file("z.txt", State::Missing),
                file("a.txt", State::StaleSnapshot),
            ],
            failures: vec![],
        });
        assert_eq!(output.exit_code, 10);
        assert_eq!(output.data["drifted"], true);
        assert_eq!(output.data["files"][0]["path"], "a.txt");
        assert_eq!(output.data["files"][0]["state"], "stale_snapshot");
        assert_eq!(output.data["files"][1]["actual_sha256"], Value::Null);
        assert_eq!(
            output.data["files"][0]["expected_sha256"],
            format!("sha256:{}", "a".repeat(64))
        );
        let clean = project(drift_inspection::Report {
            files: vec![file("a.txt", State::Ok)],
            failures: vec![],
        });
        assert_eq!(clean.exit_code, 0);
        assert_eq!(clean.data["drifted"], false);
    }
    #[test]
    fn failed_inspection_never_has_a_false_clean_result_or_raw_os_message() {
        let report = |error| drift_inspection::Report {
            files: vec![file("AGENTS.md", State::Ok)],
            failures: vec![drift_inspection::Failure {
                host: "codex".into(),
                path: "settings.json".into(),
                error,
            }],
        };
        let unsupported = project(report(drift_inspection::Error::JsonAdapterUnavailable));
        assert_eq!(unsupported.exit_code, 1);
        assert!(unsupported.data.get("drifted").is_none());
        assert_eq!(unsupported.data["reason"], "drift_inspection_incomplete");
        let error = project(report(drift_inspection::Error::Root(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "private path secret",
        ))));
        assert_eq!(error.exit_code, 3);
        assert!(!error.data.to_string().contains("private path secret"));
        assert!(error.data.get("drifted").is_none());
    }
    #[test]
    fn absent_record_and_invalid_host_fail_without_creating_state() {
        let root =
            std::env::temp_dir().join(format!("plugness-config-drift-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let absent = inspect(&root, None);
        assert_eq!(absent.exit_code, 3);
        assert_eq!(absent.data["reason"], "applied_record_missing");
        assert_eq!(inspect(&root, Some("other")).exit_code, 2);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    }
}
