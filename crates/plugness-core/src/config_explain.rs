//! Read-only code explanation operation (IF-CLI-18 / IF-FEP-24).
use crate::{
    cli_failure::Failure, frontend_diagnostic, frontend_discovery, frontend_inspect,
    frontend_launch, frontend_lock::Lock, frontend_process,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub struct Frontend<'a> {
    pub project_root: &'a Path,
    pub lock_path: &'a Path,
    pub search_directories: &'a [PathBuf],
    pub core_version: &'a str,
    pub limits: frontend_process::Limits,
}

fn failure(exit_code: u8, reason: &'static str) -> Failure {
    Failure {
        exit_code,
        reason,
        diagnostics: vec![],
        details: json!({}),
    }
}

fn projected(value: frontend_diagnostic::Failure) -> Failure {
    Failure {
        exit_code: value.exit_code,
        reason: value.reason,
        diagnostics: vec![value.diagnostic.to_json()],
        details: json!({"cleanup_failed":value.cleanup_failed,"remote_code":value.remote_code,
            "candidates":value.candidates.iter().map(|item|json!({"name":item.name,"version":item.version,"found_entry":item.found_entry})).collect::<Vec<_>>()}),
    }
}

/// Core-owned (including shared core/frontend) codes never depend on a project
/// or installed frontend. A missing curated core entry is not a catalog-template
/// explanation, nor an invitation to ask an arbitrary frontend to explain it.
pub fn explain(code: &str, frontend: Option<Frontend<'_>>) -> Result<Value, Failure> {
    let definition =
        plugness_types::errors::lookup(code).ok_or_else(|| failure(3, "unknown_code"))?;
    if definition.owner.split(',').any(|owner| owner.trim() == "C") {
        let explanation = plugness_ir::explain::lookup(code)
            .ok_or_else(|| failure(1, "core_explanation_unavailable"))?;
        return Ok(json!({"code":explanation.code,"cause":explanation.cause,
            "resolution":explanation.fix,"example":explanation.example,"owner":"core"}));
    }
    let context = frontend.ok_or_else(|| failure(1, "frontend_context_required"))?;
    let root = context
        .project_root
        .canonicalize()
        .map_err(|_| failure(3, "project_root_unavailable"))?;
    let platform =
        frontend_launch::platform().map_err(|_| failure(1, "frontend_platform_unsupported"))?;
    let lock =
        Lock::load(context.lock_path).map_err(|_| failure(3, "frontend_lock_unavailable"))?;
    let installed = frontend_discovery::installed(&lock, platform, context.search_directories)
        .map_err(|_| failure(3, "frontend_inventory_unavailable"))?;
    let selected = frontend_discovery::detect(
        &installed,
        None,
        &root,
        context.core_version,
        context.limits,
    )
    .map_err(|error| projected(frontend_diagnostic::discovery(&error)))?;
    let frontend_discovery::Selection::Frontend(selected) = selected else {
        return Err(failure(3, "frontend_selection_invalid"));
    };
    let entry = lock
        .entry(&selected.name, &selected.version, platform)
        .map_err(|_| failure(3, "frontend_lock_unavailable"))?;
    let process_error = |method, error: &frontend_process::Error| {
        projected(frontend_diagnostic::operation(
            &selected.name,
            method,
            error,
            Some(context.limits.light),
        ))
    };
    let mut process =
        frontend_process::Process::spawn(entry, &selected.executable, &root, context.limits)
            .map_err(|error| process_error("handshake", &error))?;
    process
        .handshake(context.core_version)
        .map_err(|error| process_error("handshake", &error))?;
    // Process::call enforces the negotiated optional capability before sending.
    let result =
        process.inspect_operation(frontend_inspect::Operation::Explain, json!({"code":code}));
    match result {
        Ok(value) => {
            process.shutdown().map_err(|error| {
                projected(frontend_diagnostic::process(
                    &selected.name,
                    &error,
                    Some(context.limits.shutdown),
                ))
            })?;
            Ok(frontend_result(&value))
        }
        Err(error) => {
            let mut result = process_error("explain", &error);
            // Remote/unsupported responses leave the process open. Close it even
            // when the operation failed, retaining the original typed failure.
            if let Some(shutdown) = process
                .shutdown()
                .err()
                .filter(|shutdown| !matches!(shutdown, frontend_process::Error::Closed))
            {
                let shutdown = frontend_diagnostic::process(
                    &selected.name,
                    &shutdown,
                    Some(context.limits.shutdown),
                );
                result.details["shutdown_failure"] = json!(shutdown.reason);
                if shutdown.cleanup_failed {
                    result.details["cleanup_failed"] = json!(true);
                }
            }
            Err(result)
        }
    }
}

fn frontend_result(value: &Value) -> Value {
    let safe = |key| plugness_ir::secret_scan::redact(value[key].as_str().unwrap(), &[]);
    // Project only the operation contract, dropping arbitrary frontend fields.
    json!({"code":safe("code"),"cause":safe("cause"),"resolution":safe("resolution"),
        "example":safe("example"),"owner":"frontend"})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn core_explanations_have_operation_shape_without_filesystem_context() {
        let data = explain("PLG-3005", None).unwrap();
        assert_eq!(data["owner"], "core");
        assert!(data["resolution"].as_str().unwrap().contains("Omit"));
        assert_eq!(data.as_object().unwrap().len(), 5);
        assert!(data.get("fix").is_none());
        assert_eq!(explain("PLG-3104", None).unwrap()["owner"], "core");
    }
    #[test]
    fn ownership_precedes_discovery_and_unknown_codes_never_get_fallback_prose() {
        assert_eq!(
            explain("PLG-2001", None).unwrap_err().reason,
            "frontend_context_required"
        );
        for definition in plugness_types::errors::ERROR_CATALOG
            .iter()
            .filter(|entry| {
                entry.owner.split(',').any(|owner| owner.trim() == "C")
                    && plugness_ir::explain::lookup(entry.code).is_none()
            })
        {
            assert_eq!(
                explain(definition.code, None).unwrap_err().reason,
                "core_explanation_unavailable",
                "{}",
                definition.code
            );
        }
        let unknown = explain("PLG-0000", None).unwrap_err();
        assert_eq!(unknown.reason, "unknown_code");
        assert_eq!(unknown.exit_code, 3);
        assert!(unknown.diagnostics.is_empty());
    }
    #[test]
    fn frontend_projection_redacts_known_secrets_and_ignores_extra_fields() {
        let secret = format!("ghp_{}", "a".repeat(36));
        let data = frontend_result(&json!({"code":"PLG-2001","cause":secret,
            "resolution":"Fix source", "example":"", "owner":"core", "extra":secret}));
        assert_eq!(data["owner"], "frontend");
        assert_eq!(data["example"], "");
        assert!(!data.to_string().contains(&secret));
        assert_eq!(data.as_object().unwrap().len(), 5);
    }
}
