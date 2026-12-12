//! CLI failure projection. Never copy operating-system or process prose into
//! public diagnostics; unavailable catalog arguments stay explicit pending.
use crate::{
    config_inspection, config_load, config_prepare, config_publish, frontend_diagnostic,
    frontend_reproduce, snapshot_publication, snapshot_store,
};
use plugness_ir::diagnostic::Diagnostic;
use serde_json::{Value, json};
use std::{collections::BTreeMap, io, path::Path};

#[derive(Debug)]
pub struct Failure {
    pub exit_code: u8,
    pub reason: &'static str,
    pub diagnostics: Vec<Value>,
    pub details: Value,
}
fn failure(exit_code: u8, reason: &'static str) -> Failure {
    Failure {
        exit_code,
        reason,
        diagnostics: vec![],
        details: json!({}),
    }
}
fn pending(reason: &'static str, code: &'static str) -> Failure {
    let mut result = failure(3, reason);
    result.details =
        json!({"pending_diagnostics":[{"code":code,"reason":"catalog arguments unavailable"}]});
    result
}
fn frontend(value: frontend_diagnostic::Failure) -> Failure {
    Failure {
        exit_code: value.exit_code,
        reason: value.reason,
        diagnostics: vec![value.diagnostic.to_json()],
        details: json!({"cleanup_failed":value.cleanup_failed,"remote_code":value.remote_code,
            "candidates":value.candidates.iter().map(|candidate|json!({"name":candidate.name,"version":candidate.version,"found_entry":candidate.found_entry})).collect::<Vec<_>>()}),
    }
}
fn catalog(
    reason: &'static str,
    code: &'static str,
    producer: &str,
    args: &[(&str, &str)],
) -> Failure {
    match Diagnostic::from_catalog(
        code,
        producer,
        &args.iter().copied().collect::<BTreeMap<_, _>>(),
    ) {
        Ok(diagnostic) => Failure {
            exit_code: 3,
            reason,
            diagnostics: vec![diagnostic.to_json()],
            details: json!({}),
        },
        Err(_) => pending(reason, code),
    }
}
fn io_reason(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::NotFound => "path not found",
        io::ErrorKind::PermissionDenied => "permission denied",
        io::ErrorKind::AlreadyExists => "target already exists",
        io::ErrorKind::WriteZero => "write made no progress",
        io::ErrorKind::Interrupted => "operation interrupted",
        io::ErrorKind::InvalidInput => "invalid I/O input",
        _ => "I/O operation failed",
    }
}
fn artifact_path(path: &Path, code: &str) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    if code == "PLG-8003" && path.ends_with(".plugness/state/snapshots") {
        return Some(".plugness/state/snapshots".into());
    }
    if !path.parent()?.ends_with(".plugness/state/snapshots") {
        return None;
    }
    let suffix = if code == "PLG-8003" {
        ".json"
    } else if code == "PLG-8004" {
        ".origin.json"
    } else {
        return None;
    };
    name.strip_suffix(suffix)?
        .parse::<plugness_types::Sha256>()
        .ok()?;
    Some(format!(".plugness/state/snapshots/{name}"))
}
fn store(error: &snapshot_store::StoreError, producer: &str) -> Failure {
    match error {
        snapshot_store::StoreError::Io { code, path, source }
            if matches!(*code, "PLG-8003" | "PLG-8004") =>
        {
            let Some(path) = artifact_path(path, code) else {
                return pending("snapshot_storage_failed", code);
            };
            catalog(
                "snapshot_storage_failed",
                code,
                producer,
                &[("path", &path), ("reason", io_reason(source))],
            )
        }
        snapshot_store::StoreError::Io { .. } => failure(3, "snapshot_storage_failed"),
        snapshot_store::StoreError::Integrity(_) => {
            failure(3, "snapshot_artifact_integrity_failed")
        }
    }
}
fn reproduction(error: &frontend_reproduce::Error, producer: &str) -> Failure {
    match error {
        frontend_reproduce::Error::Process(error) => {
            frontend(frontend_diagnostic::process(producer, error, None))
        }
        frontend_reproduce::Error::Mismatch {
            code,
            first,
            second,
        } => {
            if *code != "PLG-8101"
                || first == second
                || first.parse::<plugness_types::Sha256>().is_err()
                || second.parse::<plugness_types::Sha256>().is_err()
            {
                return pending("reproduction_evidence_invalid", "PLG-8101");
            }
            catalog(
                "frontend_not_reproducible",
                "PLG-8101",
                producer,
                &[
                    ("idA", &format!("sha256:{first}")),
                    ("idB", &format!("sha256:{second}")),
                ],
            )
        }
        frontend_reproduce::Error::Canonical(_) => {
            pending("frontend_canonicalization_failed", "PLG-8001")
        }
        frontend_reproduce::Error::Configuration(result) => {
            let mut failure = failure(3, "frontend_configuration_rejected");
            match crate::frontend_result::diagnostics(
                &Value::Array(result.diagnostics.clone()),
                &result.frontend,
            ) {
                Ok(diagnostics) => failure.diagnostics = diagnostics,
                Err(_) => {
                    failure.details["frontend_diagnostics_unavailable"] = json!(true);
                }
            }
            match plugness_ir::diagnostic_document::collect(
                &result.schema_errors,
                &result.frontend,
                result.rejected_document.as_ref(),
            ) {
                Ok(report) => {
                    failure
                        .diagnostics
                        .extend(report.diagnostics.iter().map(Diagnostic::to_json));
                    failure.details["pending_diagnostics"]=json!(report.pending.iter()
                        .map(|item|json!({"code":item.code,"path":item.path,"reason":item.reason})).collect::<Vec<_>>());
                }
                Err(_) => {
                    failure.details["schema_diagnostics_unavailable"] = json!(true);
                }
            }
            failure
        }
    }
}
fn inspection(error: &config_inspection::Error, producer: &str) -> Failure {
    match error {
        config_inspection::Error::Process(error) => {
            frontend(frontend_diagnostic::process(producer, error, None))
        }
        config_inspection::Error::Reproduction(error) => reproduction(error, producer),
        config_inspection::Error::Source(error) => {
            use crate::source_reader::Error;
            let reason = match error {
                Error::Io(_) => "source_read_failed",
                Error::OutsideRoot => "source_outside_project",
                Error::NotFile => "source_not_regular_file",
                Error::TooLarge => "source_size_limit_exceeded",
                Error::ChangedPath => "source_changed_during_read",
                Error::Timestamp => "source_timestamp_unavailable",
            };
            failure(3, reason)
        }
        config_inspection::Error::Serialize(_) => failure(3, "configuration_serialization_failed"),
        config_inspection::Error::Validation(_) => failure(3, "configuration_validation_failed"),
    }
}
pub fn from_error(error: &config_publish::Error, producer: &str) -> Failure {
    use config_publish::Error;
    match error {
        Error::Inspection(error) => match error {
            config_load::Error::Discovery(error) => frontend(frontend_diagnostic::discovery(error)),
            config_load::Error::Inspection(error) => inspection(error, producer),
            config_load::Error::Input(_) => failure(2, "invalid_compile_options"),
            config_load::Error::Io(_) => failure(3, "configuration_io_failed"),
            config_load::Error::Lock(error) => {
                use crate::frontend_lock::Error;
                match error {
                    Error::HashMismatch { expected, actual } => catalog(
                        "frontend_hash_mismatch",
                        "PLG-8102",
                        producer,
                        &[
                            ("name", producer),
                            ("actual", actual.as_str()),
                            ("expected", expected.as_str()),
                        ],
                    ),
                    Error::MissingEntry => failure(3, "frontend_lock_entry_missing"),
                    Error::Invalid(_) => failure(3, "frontend_lock_invalid"),
                    Error::Io(_) => failure(3, "frontend_lock_unavailable"),
                    Error::ChangedExecutable => failure(3, "frontend_executable_changed"),
                }
            }
        },
        Error::Preparation(error) => match error {
            config_prepare::Error::Candidate(plugness_ir::snapshot::CandidateError::Canonical(
                _,
            )) => pending("snapshot_canonicalization_failed", "PLG-8001"),
            config_prepare::Error::Index(_) => {
                pending("snapshot_index_preparation_failed", "PLG-8003")
            }
            config_prepare::Error::Candidate(_) => failure(3, "snapshot_schema_validation_failed"),
            config_prepare::Error::Diagnostics(_) => failure(1, "diagnostic_evidence_invalid"),
            config_prepare::Error::Evidence(_) => failure(1, "configuration_evidence_unavailable"),
        },
        Error::Publication(error) => match error {
            snapshot_publication::PublishError::Store(error) => store(error, producer),
            snapshot_publication::PublishError::Reference(error) => {
                let reason = match error {
                    crate::active_reference::Error::Io { source, .. } => io_reason(source),
                    crate::active_reference::Error::Invalid(_) => "invalid active reference",
                    crate::active_reference::Error::TooLarge => {
                        "active reference exceeds size limit"
                    }
                };
                catalog(
                    "active_snapshot_replacement_failed",
                    "PLG-8005",
                    producer,
                    &[("reason", reason)],
                )
            }
        },
        Error::Artifacts(error) => match error {
            snapshot_publication::PrepareError::Index(_) => {
                pending("snapshot_index_preparation_failed", "PLG-8003")
            }
            snapshot_publication::PrepareError::Sidecar(_) => {
                pending("origin_preparation_failed", "PLG-8004")
            }
            _ => failure(3, "snapshot_artifact_integrity_failed"),
        },
        Error::SourcesChanged => failure(3, "sources_changed_before_publication"),
        Error::ExtensionsChanged => failure(3, "extensions_changed_before_publication"),
        Error::Evidence(_) => failure(1, "configuration_evidence_unavailable"),
        Error::Io(_) => failure(3, "project_root_unavailable"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wrap(error: frontend_reproduce::Error) -> config_publish::Error {
        config_publish::Error::Inspection(config_load::Error::Inspection(
            config_inspection::Error::Reproduction(Box::new(error)),
        ))
    }
    #[test]
    fn nested_reproduction_preserves_verified_ids_and_process_failure() {
        let mapped = from_error(
            &wrap(frontend_reproduce::Error::Mismatch {
                code: "PLG-8101",
                first: "a".repeat(64),
                second: "b".repeat(64),
            }),
            "fake",
        );
        assert_eq!(mapped.exit_code, 3);
        assert_eq!(mapped.reason, "frontend_not_reproducible");
        assert_eq!(mapped.diagnostics[0]["code"], "PLG-8101");
        assert!(
            mapped.diagnostics[0]["message"]
                .as_str()
                .unwrap()
                .contains(&format!("sha256:{}", "a".repeat(64)))
        );
        let mapped = from_error(
            &wrap(frontend_reproduce::Error::Process(
                crate::frontend_process::Error::Timeout,
            )),
            "fake",
        );
        assert_eq!(mapped.diagnostics[0]["code"], "PLG-8104");
        assert_eq!(mapped.details["cleanup_failed"], false);
    }
    #[test]
    fn reproduction_configuration_preserves_frontend_and_schema_diagnostics() {
        let raw = json!({"irVersion":"wrong","frontend":{"name":"fake","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[]});
        let result = crate::frontend_result::CompileResult {
            ir: None,
            rejected_document: Some(raw.clone()),
            frontend: "fake".into(),
            diagnostics: vec![
                json!({"code":"PLG-3104","severity":"warning","message":"frontend warning","file":null,"line":null,"column":null,"frontend":"fake","more":"plugness explain PLG-3104"}),
            ],
            schema_errors: plugness_ir::document::schema_errors(&raw),
        };
        let mapped = from_error(
            &wrap(frontend_reproduce::Error::Configuration(Box::new(result))),
            "fake",
        );
        assert!(
            mapped
                .diagnostics
                .iter()
                .any(|item| item["message"] == "frontend warning")
        );
        assert!(
            mapped
                .diagnostics
                .iter()
                .any(|item| item["code"] == "PLG-3001")
        );
        assert_eq!(mapped.exit_code, 3);
    }
    #[test]
    fn storage_and_source_failures_never_echo_raw_os_text_or_paths() {
        let secret = "unstructured-sensitive-input";
        let source = config_publish::Error::Inspection(config_load::Error::Inspection(
            config_inspection::Error::Source(crate::source_reader::Error::Io(io::Error::new(
                io::ErrorKind::PermissionDenied,
                secret,
            ))),
        ));
        let mapped = from_error(&source, "ir");
        assert!(!format!("{mapped:?}").contains(secret));
        let storage = config_publish::Error::Publication(
            snapshot_publication::PublishError::Store(snapshot_store::StoreError::Io {
                code: "PLG-8003",
                path: Path::new(secret)
                    .join(".plugness/state/snapshots")
                    .join(format!("{}.json", "a".repeat(64))),
                source: io::Error::new(io::ErrorKind::PermissionDenied, secret),
            }),
        );
        let mapped = from_error(&storage, "ir");
        assert_eq!(mapped.diagnostics[0]["code"], "PLG-8003");
        assert!(!format!("{mapped:?}").contains(secret));
        let unknown_path = config_publish::Error::Publication(
            snapshot_publication::PublishError::Store(snapshot_store::StoreError::Io {
                code: "PLG-8004",
                path: secret.into(),
                source: io::Error::other(secret),
            }),
        );
        let mapped = from_error(&unknown_path, "ir");
        assert!(mapped.diagnostics.is_empty());
        assert_eq!(mapped.details["pending_diagnostics"][0]["code"], "PLG-8004");
        assert!(!format!("{mapped:?}").contains(secret));
    }
}
