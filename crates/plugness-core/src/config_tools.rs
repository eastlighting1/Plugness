//! Frontend tooling operations. Frontends propose bytes; core owns publication.
use crate::{
    cli_failure::Failure, config_explain::Frontend, frontend_discovery, frontend_files,
    frontend_inspect, frontend_launch, frontend_lock::Lock, frontend_process::Process,
    frontend_publish,
};
use serde_json::{Value, json};

pub enum Operation {
    Init {
        frontend: Option<String>,
        preset: String,
        force: bool,
    },
    Format {
        files: Vec<String>,
        check: bool,
        confirmed: bool,
    },
    Migrate {
        files: Vec<String>,
        target: String,
        write: bool,
        confirmed: bool,
    },
    Schema,
}
pub struct Report {
    pub exit_code: u8,
    pub data: Value,
    pub diagnostics: Vec<Value>,
}
fn fail(exit_code: u8, reason: &'static str) -> Failure {
    Failure {
        exit_code,
        reason,
        diagnostics: vec![],
        details: json!({}),
    }
}
fn process_error(name: &str, method: &str, error: &crate::frontend_process::Error) -> Failure {
    let error = crate::frontend_diagnostic::operation(name, method, error, None);
    Failure {
        exit_code: error.exit_code,
        reason: error.reason,
        diagnostics: vec![error.diagnostic.to_json()],
        details: json!({"cleanup_failed":error.cleanup_failed}),
    }
}
pub fn run(context: Frontend<'_>, operation: Operation) -> Result<Report, Failure> {
    run_with_confirmation(context, operation, &|_| false)
}
/// Ask only after the complete file proposal has been validated and the frontend
/// has exited. The prepared publication still rechecks every target on commit.
pub fn run_with_confirmation(
    context: Frontend<'_>,
    operation: Operation,
    confirm: &dyn Fn(&[String]) -> bool,
) -> Result<Report, Failure> {
    let root = context
        .project_root
        .canonicalize()
        .map_err(|_| fail(3, "project_root_unavailable"))?;
    let platform =
        frontend_launch::platform().map_err(|_| fail(1, "frontend_platform_unsupported"))?;
    let lock = Lock::load(context.lock_path).map_err(|_| fail(3, "frontend_lock_unavailable"))?;
    let explicit = match &operation {
        Operation::Init { frontend, .. } => frontend.as_deref(),
        _ => None,
    };
    let installed =
        frontend_discovery::installed_for(&lock, platform, context.search_directories, explicit)
            .map_err(|_| fail(3, "frontend_inventory_unavailable"))?;
    let selected = if matches!(operation, Operation::Init { .. }) {
        let [installed] = installed.as_slice() else {
            return Err(fail(
                if explicit.is_none() { 2 } else { 3 },
                "frontend_selection_required",
            ));
        };
        frontend_discovery::Selection::Frontend(frontend_discovery::Detection {
            name: installed.entry.name().to_owned(),
            version: installed.entry.version().to_owned(),
            executable: installed.executable.clone(),
            entry: None,
        })
    } else {
        frontend_discovery::detect(
            &installed,
            explicit,
            &root,
            context.core_version,
            context.limits,
        )
        .map_err(|error| {
            let error = crate::frontend_diagnostic::discovery(&error);
            Failure {
                exit_code: error.exit_code,
                reason: error.reason,
                diagnostics: vec![error.diagnostic.to_json()],
                details: json!({}),
            }
        })?
    };
    let frontend_discovery::Selection::Frontend(selected) = selected else {
        return Err(fail(3, "frontend_selection_invalid"));
    };
    let entry = lock
        .entry(&selected.name, &selected.version, platform)
        .map_err(|_| fail(3, "frontend_lock_unavailable"))?;
    let mut process = Process::spawn(entry, &selected.executable, &root, context.limits)
        .map_err(|e| process_error(&selected.name, "handshake", &e))?;
    process
        .handshake(context.core_version)
        .map_err(|e| process_error(&selected.name, "handshake", &e))?;
    let max_bytes = plugness_ir::document::MAX_IR_BYTES as u64;
    let mut intent = frontend_publish::Intent::default();
    let (file_operation, params, preview) = match &operation {
        Operation::Init { preset, force, .. } => {
            intent.force = *force;
            (
                Some(frontend_files::Operation::Init),
                json!({"preset":preset}),
                false,
            )
        }
        Operation::Format {
            files,
            check,
            confirmed,
        } => {
            intent.confirmed = *confirmed;
            (
                Some(frontend_files::Operation::Format),
                json!({"files":files}),
                *check,
            )
        }
        Operation::Migrate {
            files,
            target,
            write,
            confirmed,
        } => {
            intent.confirmed = *confirmed;
            intent.write = *write;
            (
                Some(frontend_files::Operation::Migrate),
                json!({"files":files,"targetVersion":target}),
                !*write,
            )
        }
        Operation::Schema => (None, json!({}), false),
    };
    let method = file_operation.map_or("schema", |op| op.method());
    let result = (|| {
        if let Some(op) = file_operation {
            let files = process
                .file_operation(op, params)
                .map_err(|e| process_error(&selected.name, method, &e))?;
            let data = json!({"files":files.files.iter().map(|f|json!({"path":f.path.as_str(),"changed":f.content.is_some(),"summary":f.summary})).collect::<Vec<_>>()});
            let prepared =
                frontend_publish::prepare(&root, op, &files, max_bytes).map_err(|error| {
                    let mut failure = publication_error(error);
                    failure.diagnostics = files.diagnostics.clone();
                    failure
                })?;
            Ok((prepared, data, files.diagnostics))
        } else {
            let data = process
                .inspect_operation(frontend_inspect::Operation::Schema, params)
                .map_err(|e| process_error(&selected.name, method, &e))?;
            let prepared = frontend_publish::prepare_schema(&root, &data, max_bytes)
                .map_err(publication_error)?;
            Ok((prepared, data, vec![]))
        }
    })();
    let shutdown = process.shutdown();
    let (prepared, mut data, diagnostics) = result?;
    shutdown.map_err(|e| process_error(&selected.name, "shutdown", &e))?;
    let changed: Vec<String> = prepared.changed_paths().map(str::to_owned).collect();
    data["changed_paths"] = json!(changed);
    data["written"] = json!(false);
    if preview {
        return Ok(Report {
            exit_code: u8::from(
                matches!(operation, Operation::Format { .. }) && !changed.is_empty(),
            ),
            data,
            diagnostics,
        });
    }
    // A canonical/no-op plan cannot write a target. It still goes through the
    // prepared target recheck, but does not require an impossible empty prompt.
    if changed.is_empty() {
        intent.confirmed = true;
    }
    if !intent.confirmed
        && !changed.is_empty()
        && matches!(
            operation,
            Operation::Format { .. } | Operation::Migrate { write: true, .. }
        )
    {
        intent.confirmed = confirm(&changed);
    }
    let report = prepared.commit(intent).map_err(publication_error)?;
    data["written"] = json!(
        report
            .files
            .iter()
            .any(|f| f.state == frontend_publish::State::Written)
    );
    data["files"] = json!(report.files.iter().map(|f|json!({"path":f.path,"state":match f.state {
        frontend_publish::State::Written=>"written",frontend_publish::State::Unchanged=>"unchanged",
        frontend_publish::State::Failed=>"failed",frontend_publish::State::NotWritten=>"not_written"}})).collect::<Vec<_>>());
    data["backup"] = json!(report.backup.and_then(|p| {
        p.strip_prefix(&root)
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
    }));
    Ok(Report {
        exit_code: if report.failure.is_some() { 1 } else { 0 },
        data,
        diagnostics,
    })
}
fn publication_error(error: frontend_publish::Error) -> Failure {
    use frontend_publish::Error;
    match error {
        Error::ConfirmationRequired => fail(2, "confirmation required"),
        Error::WriteRequired => fail(2, "write required"),
        Error::Exists => fail(1, "target exists"),
        Error::Changed => fail(3, "source_changed_before_publication"),
        _ => fail(3, "frontend_publication_rejected"),
    }
}
