//! Build-time source routing. Every route produces inspection evidence only;
//! the complete acceptance coordinator and CLI remain separate consumers.
use crate::{
    config_inspection::{self, Context, Frontend, Outcome},
    frontend_discovery::{self, Detection, Selection},
    frontend_launch,
    frontend_lock::{self, Lock},
    frontend_process::Limits,
};
use plugness_types::ProjectPath;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub enum Source<'a> {
    DirectIr(&'a ProjectPath),
    Frontend {
        explicit: Option<&'a str>,
        lock_path: &'a Path,
        search_directories: &'a [PathBuf],
        reproduce: bool,
    },
}
pub struct Request<'a> {
    pub project_root: &'a Path,
    pub source: Source<'a>,
    pub core_version: &'a str,
    /// compile options (`selector` and `args`); root is core-owned.
    pub compile_options: Value,
    pub limits: Limits,
    pub max_source_bytes: u64,
}
impl<'a> Request<'a> {
    /// Direct IR has already been compiled. Selection is handled downstream.
    pub(crate) fn with_ir(mut self, path: Option<&'a ProjectPath>) -> Self {
        if let Some(path) = path {
            self.source = Source::DirectIr(path);
            self.compile_options = serde_json::json!({});
        }
        self
    }
}
#[derive(Debug)]
pub struct Inspection {
    pub selected: Option<Detection>,
    pub outcome: Outcome,
    pub reproduction: Option<ReproductionEvidence>,
}
impl Inspection {
    /// Continue the selected source through ordered read-only preparation.
    /// Keep producer identity and reproduction diagnostics bound to this load.
    pub fn prepare<'a>(
        &'a self,
        mut request: crate::config_prepare::Request<'a>,
        classify_text: impl Fn(&str, &[u8]) -> bool,
    ) -> Result<crate::config_prepare::Report, crate::config_prepare::Error> {
        request.frontend = self
            .selected
            .as_ref()
            .map_or("ir", |selected| selected.name.as_str());
        crate::config_prepare::prepare_with_extra(
            &self.outcome,
            request,
            self.reproduction
                .as_ref()
                .map_or(&[], |value| value.second_diagnostics.as_slice()),
            classify_text,
        )
    }

    pub fn diagnostics(
        &self,
        host_tools: &std::collections::BTreeSet<String>,
    ) -> Result<crate::config_diagnostics::Report, String> {
        crate::config_diagnostics::collect_with_extra(
            &self.outcome,
            self.selected
                .as_ref()
                .map_or("ir", |selected| selected.name.as_str()),
            host_tools,
            self.reproduction.as_ref().map_or(&[], |reproduction| {
                reproduction.second_diagnostics.as_slice()
            }),
        )
    }
}
#[derive(Debug)]
pub struct ReproductionEvidence {
    pub resources_hash: String,
    pub second_diagnostics: Vec<Value>,
}
#[derive(Debug)]
pub enum Error {
    Input(&'static str),
    Io(std::io::Error),
    Lock(frontend_lock::Error),
    Discovery(frontend_discovery::Error),
    Inspection(config_inspection::Error),
}

pub fn inspect(context: &Context<'_>, request: Request<'_>) -> Result<Inspection, Error> {
    if let Source::DirectIr(source) = request.source {
        if request
            .compile_options
            .as_object()
            .is_none_or(|options| !options.is_empty())
        {
            return Err(Error::Input(
                "compile options are not implemented for direct IR",
            ));
        }
        return Ok(Inspection {
            selected: None,
            reproduction: None,
            outcome: context
                .direct_ir_file(request.project_root, source, request.max_source_bytes)
                .map_err(Error::Inspection)?,
        });
    }
    let Source::Frontend {
        explicit,
        lock_path,
        search_directories,
        reproduce,
    } = request.source
    else {
        unreachable!()
    };
    if explicit == Some("ir") {
        return Err(Error::Input("direct IR requires a source file"));
    }
    let options = crate::frontend_compile_params::Options::parse(&request.compile_options)
        .map_err(Error::Input)?;
    let root = std::fs::canonicalize(request.project_root).map_err(Error::Io)?;
    let params = options.params(&root).map_err(Error::Input)?;
    let platform =
        frontend_launch::platform().map_err(|_| Error::Input("unsupported frontend platform"))?;
    let lock = Lock::load(lock_path).map_err(Error::Lock)?;
    let installed =
        frontend_discovery::installed_for(&lock, platform, search_directories, explicit)
            .map_err(Error::Io)?;
    let selection = frontend_discovery::detect(
        &installed,
        explicit,
        &root,
        request.core_version,
        request.limits,
    )
    .map_err(Error::Discovery)?;
    let Selection::Frontend(selected) = selection else {
        return Err(Error::Input("unexpected direct IR selection"));
    };
    let entry = lock
        .entry(&selected.name, &selected.version, platform)
        .map_err(Error::Lock)?;
    let frontend = Frontend {
        entry,
        executable: &selected.executable,
        project_root: &root,
        core_version: request.core_version,
        limits: request.limits,
        max_source_bytes: request.max_source_bytes,
    };
    let (outcome, reproduction) = if reproduce {
        let result = context
            .compile_reproduced(frontend, params)
            .map_err(Error::Inspection)?;
        (
            result.outcome,
            Some(ReproductionEvidence {
                resources_hash: result.resources_hash,
                second_diagnostics: result.second_diagnostics,
            }),
        )
    } else {
        (
            context
                .compile(frontend, params)
                .map_err(Error::Inspection)?,
            None,
        )
    };
    Ok(Inspection {
        selected: Some(selected),
        outcome,
        reproduction,
    })
}
