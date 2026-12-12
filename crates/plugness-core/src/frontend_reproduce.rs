//! IF-FEP-30: compare compile results from two independent frontend processes.
use crate::{
    frontend_lock::Entry,
    frontend_process::{self, Limits, Process},
    frontend_result::CompileResult,
};
use plugness_ir::canonical;
use serde_json::Value;
use std::path::Path;

#[derive(Debug)]
pub enum Error {
    Process(frontend_process::Error),
    Configuration(Box<CompileResult>),
    Canonical(canonical::CanonicalError),
    Mismatch {
        code: &'static str,
        first: String,
        second: String,
    },
}
#[derive(Debug)]
pub struct Reproduction {
    /// Diagnostics from both runs are preserved; equal resources do not prove
    /// semantic/capability acceptance or stable sources outside these two calls.
    pub runs: [CompileResult; 2],
    pub resources_hash: String,
}

pub fn check(
    entry: &Entry,
    executable: &Path,
    project_root: &Path,
    core_version: &str,
    params: Value,
    limits: Limits,
) -> Result<Reproduction, Error> {
    let run = || -> Result<CompileResult, Error> {
        let mut process =
            Process::spawn(entry, executable, project_root, limits).map_err(Error::Process)?;
        process.handshake(core_version).map_err(Error::Process)?;
        let result = process.compile(params.clone()).map_err(Error::Process)?;
        process.shutdown().map_err(Error::Process)?;
        if result.ir.is_none() {
            return Err(Error::Configuration(Box::new(result)));
        }
        Ok(result)
    };
    let first = run()?;
    let second = run()?;
    let hash = |result: &CompileResult| {
        canonical::hash(&result.ir.as_ref().expect("successful compile")["resources"])
            .map_err(Error::Canonical)
    };
    let first_hash = hash(&first)?;
    let second_hash = hash(&second)?;
    if first_hash != second_hash {
        return Err(Error::Mismatch {
            code: "PLG-8101",
            first: first_hash,
            second: second_hash,
        });
    }
    Ok(Reproduction {
        runs: [first, second],
        resources_hash: first_hash,
    })
}
