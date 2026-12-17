//! Per-call Fence observations. Host guard facts must come from the runtime;
//! declarations and path observations alone cannot prove subprocess containment.
use crate::{manifest_document::Manifest, policy_path_context::Roots, policy_paths::normalize};
use plugness_ir::{
    input_extractors::{Extracted, Extraction, Matcher},
    policy_condition::Paths,
    tool_fence::{Assessment, Fence, Inputs, Network},
    tool_port::Port,
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy)]
pub struct Runtime {
    pub network: Network,
    pub exec_filesystem_enforced: bool,
    pub exec_network_enforced: bool,
}
pub fn assess(
    manifest: &Manifest,
    port: &Port,
    fence: &Fence,
    roots: &Roots<'_>,
    tool: &str,
    input: &Value,
    runtime: &Runtime,
) -> Result<Assessment, &'static str> {
    // These operations use core-owned, Domain-scoped storage and separately
    // authenticated RPC authority. No arbitrary host filesystem/network call
    // occurs here; Policy, stop, delegation and Shield still run afterward.
    if crate::manifest_document::core_tool_metadata(tool).is_some()
        || manifest.framework_connector(tool)
    {
        return Ok(if port.contains(tool) {
            Assessment::Allowed
        } else {
            Assessment::Denied("not_in_port")
        });
    }
    if !port.contains(tool) || !manifest.profile.tools.contains(tool) {
        return Err("not_in_port");
    }
    let Some(metadata) = manifest.tool_metadata.get(tool) else {
        return Ok(Assessment::NeedsEnforcement("tool_metadata_unavailable"));
    };
    let extracted: Option<Vec<PathBuf>> =
        match manifest.extractors.extract(tool, Matcher::Path, input) {
            Extraction::Known(Extracted::Path(path)) => Some(vec![path.into()]),
            Extraction::Known(Extracted::Paths(paths)) => {
                Some(paths.into_iter().map(PathBuf::from).collect())
            }
            _ => None,
        };
    let workcell = normalize(roots.workcell, roots.project).ok();
    // A Fence that lets this Agent write covers its own shared part as well.
    let own = roots.own.and_then(|path| normalize(path, roots.project).ok());
    let first = match fence.paths().first() {
        Some(relative) => normalize(Path::new(relative), roots.workcell).ok(),
        None => workcell.clone(),
    };
    let fold = |path: &str| if cfg!(windows) { path.to_lowercase() } else { path.to_owned() };
    let paths = Paths {
        targets: extracted
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .map(|path| normalize(path, roots.cwd).ok())
            .map(|target| match (&target, &own) {
                (Some(path), Some(own)) if fold(path).starts_with(&format!("{}/", fold(own))) => first.clone(),
                _ => target,
            })
            .collect(),
        workcell,
        within_roots: BTreeMap::new(),
        case_insensitive: cfg!(windows),
    };
    let configured_roots = fence
        .paths()
        .iter()
        .map(|relative| {
            (
                relative.clone(),
                normalize(Path::new(relative), roots.workcell).ok(),
            )
        })
        .collect();
    Ok(fence.evaluate(&Inputs {
        kind: metadata.kind,
        effect: metadata.effect,
        paths: Some(&paths),
        configured_roots: &configured_roots,
        network: runtime.network,
        exec_filesystem_enforced: runtime.exec_filesystem_enforced,
        exec_network_enforced: runtime.exec_network_enforced,
    }))
}
