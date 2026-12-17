//! Immutable delegation restrictions consulted at each tool decision.
use super::*;
use std::collections::BTreeSet;
use std::path::Path;

/// Exact micro-dollar intersection; a delegated cap cannot widen Project,
/// Blueprint or Live caps. Null means no extra assignment cap.
pub fn assigned_limits(
    store: &Store,
    domain: &DomainId,
    task: &str,
    mut base: plugness_ir::budget_configuration::Limits,
) -> Result<plugness_ir::budget_configuration::Limits, Error> {
    let raw: Option<String> = store
        .connection
        .query_row(
            "SELECT COALESCE((SELECT json_extract(c.body,'$.budget') FROM task_contracts c WHERE c.domain=a.domain AND c.task_id=a.task_id ORDER BY c.version DESC LIMIT 1),a.budget) FROM task_authority a WHERE a.domain=?1 AND a.task_id=?2",
            params![domain.as_str(), task],
            |r| r.get(0),
        )
        .optional()?;
    let Some(raw) = raw else { return Ok(base) };
    let value: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
    if value.is_null() {
        return Ok(base);
    }
    for (name, target) in [
        ("session_usd", &mut base.session),
        ("task_usd", &mut base.task),
        ("day_usd", &mut base.day),
    ] {
        if let Some(value) = value.get(name) {
            let decimal = value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string());
            let cap = decimal
                .parse::<plugness_types::UsdAmount>()
                .map_err(|_| invalid())?
                .checked_micro_usd()
                .ok_or_else(invalid)?;
            if cap == 0 {
                return Err(invalid());
            }
            *target = Some(target.map_or(cap, |old| old.min(cap)));
        }
    }
    Ok(base)
}

/// Task-specific scope is intersected with the target Blueprint at every call.
#[allow(clippy::too_many_arguments)]
pub fn authorize_scope(
    store: &Store,
    manifest: &crate::manifest_document::Manifest,
    domain: &DomainId,
    task: &str,
    cwd: &Path,
    workcell: &Path,
    tool: &str,
    input: &Value,
    shared: Option<&Path>,
) -> Result<(), Error> {
    use plugness_ir::input_extractors::{Extracted, Extraction, Matcher};
    let raw: Option<String> = store
        .connection
        .query_row(
            "SELECT COALESCE((SELECT json_extract(c.body,'$.scope') FROM task_contracts c WHERE c.domain=a.domain AND c.task_id=a.task_id ORDER BY c.version DESC LIMIT 1),a.scope) FROM task_authority a WHERE a.domain=?1 AND a.task_id=?2",
            params![domain.as_str(), task],
            |r| r.get(0),
        )
        .optional()?;
    let Some(raw) = raw else { return Ok(()) };
    let scope: Value = serde_json::from_str(&raw).map_err(|_| invalid())?;
    let metadata = manifest
        .tool_metadata
        .get(tool)
        .ok_or(Error::Rejected("scope_tool_unknown"))?;
    if scope["web"] == false && metadata.kind == plugness_ir::tool_fence::Kind::Web {
        return Err(Error::Rejected("scope_web_denied"));
    }
    let Some(allowed) = scope["paths"].as_array() else {
        return Ok(());
    };
    let paths = match manifest.extractors.extract(tool, Matcher::Path, input) {
        Extraction::Known(Extracted::Path(p)) => vec![p],
        Extraction::Known(Extracted::Paths(p)) => p,
        _ if metadata.kind == plugness_ir::tool_fence::Kind::Shell => {
            return Err(Error::Rejected("scope_path_unknown"));
        }
        _ => return Ok(()),
    };
    let fold = |s: String| if cfg!(windows) { s.to_lowercase() } else { s };
    let mut roots = Vec::new();
    for path in allowed {
        let relative: plugness_types::ProjectPath = path
            .as_str()
            .ok_or_else(invalid)?
            .parse()
            .map_err(|_| invalid())?;
        roots.push(fold(
            crate::policy_paths::normalize(Path::new(relative.as_str()), workcell)
                .map_err(|_| Error::Rejected("scope_path_unknown"))?,
        ));
    }
    for path in paths {
        let path = fold(
            crate::policy_paths::normalize(Path::new(&path), cwd)
                .map_err(|_| Error::Rejected("scope_path_unknown"))?,
        );
        // Its own rules apply there, and they are checked separately.
        if shared.is_some_and(|shared| {
            crate::policy_paths::normalize(shared, cwd)
                .is_ok_and(|root| path.starts_with(&format!("{}/", fold(root).trim_end_matches('/'))))
        }) {
            continue;
        }
        if !roots.iter().any(|root| {
            path == *root || path.starts_with(&format!("{}/", root.trim_end_matches('/')))
        }) {
            return Err(Error::Rejected("scope_path_denied"));
        }
    }
    Ok(())
}

/// Additional per-Domain shared tree check on manifest-extracted native paths.
/// Existing Fence/host containment remains mandatory for the actual effect.
pub fn authorize_shared(
    manifest: &crate::manifest_document::Manifest,
    domain: &DomainId,
    owner: &str,
    shared: &Path,
    cwd: &Path,
    tool: &str,
    input: &Value,
) -> Result<(), Error> {
    use plugness_ir::input_extractors::{Extracted, Extraction, Matcher};
    let paths = match manifest.extractors.extract(tool, Matcher::Path, input) {
        Extraction::Known(Extracted::Path(p)) => vec![p],
        Extraction::Known(Extracted::Paths(p)) => p,
        _ => return Ok(()), // Opaque/shell effects still require measured Fence.
    };
    let root = crate::policy_paths::normalize(shared, cwd)
        .map_err(|_| Error::Rejected("shared_path_unknown"))?;
    let prefix = format!("{}/", root.trim_end_matches('/'));
    let write = manifest
        .tool_metadata
        .get(tool)
        .is_none_or(|m| m.effect != plugness_ir::decision::Effect::Read);
    for path in paths {
        let absolute = if Path::new(&path).is_absolute() {
            std::path::PathBuf::from(&path)
        } else {
            cwd.join(&path)
        };
        let mut logical = std::path::PathBuf::new();
        for component in absolute.components() {
            match component {
                std::path::Component::ParentDir => {
                    logical.pop();
                }
                std::path::Component::CurDir => (),
                part => logical.push(part.as_os_str()),
            }
        }
        let logical = crate::agent_auth::native_path(&logical)
            .to_string_lossy()
            .replace('\\', "/");
        let logical = if cfg!(windows) {
            logical.to_lowercase()
        } else {
            logical
        };
        let target = crate::policy_paths::normalize(Path::new(&path), cwd)
            .map_err(|_| Error::Rejected("shared_path_unknown"))?;
        let comparable = if cfg!(windows) {
            target.to_lowercase()
        } else {
            target.clone()
        };
        let compare_prefix = if cfg!(windows) {
            prefix.to_lowercase()
        } else {
            prefix.clone()
        };
        if logical.starts_with(&compare_prefix) && !comparable.starts_with(&compare_prefix) {
            return Err(Error::Rejected("shared_path_escape"));
        }
        // Listing the Agent's own Domain shows it nothing that it may not read.
        if !write && comparable == format!("{compare_prefix}{}", domain.as_str()) {
            continue;
        }
        if comparable == compare_prefix.trim_end_matches('/') {
            return Err(Error::Rejected("fence"));
        }
        if comparable.starts_with(&compare_prefix) {
            let relative = target
                .get(prefix.len()..)
                .ok_or(Error::Rejected("shared_path_unknown"))?;
            let (target_domain, relative) =
                relative.split_once('/').ok_or(Error::Rejected("fence"))?;
            let target_domain: DomainId = target_domain.parse().map_err(|_| invalid())?;
            shared_access(domain, &target_domain, owner, relative, write)?;
        }
    }
    Ok(())
}

/// A missing assignment on a delegated task is corruption, never full authority.
pub fn delegated_tools(
    store: &Store,
    domain: &DomainId,
    task: &str,
) -> Result<Option<BTreeSet<String>>, Error> {
    let parent: Option<String> = store.connection.query_row(
        "SELECT parent_task_id FROM tasks WHERE domain=?1 AND task_id=?2",
        params![domain.as_str(), task],
        |r| r.get(0),
    )?;
    if parent.is_none() {
        return Ok(None);
    }
    let raw: Option<String> = store
        .connection
        .query_row(
            "SELECT tools FROM task_authority WHERE domain=?1 AND task_id=?2",
            params![domain.as_str(), task],
            |r| r.get(0),
        )
        .optional()?;
    let v: Value =
        serde_json::from_str(&raw.ok_or(Error::Rejected("delegation_authority_missing"))?)
            .map_err(|_| invalid())?;
    let mut tools = BTreeSet::new();
    for value in v.as_array().ok_or_else(invalid)? {
        let name = value.as_str().ok_or_else(invalid)?;
        if name == "*" || name.is_empty() {
            return Err(invalid());
        }
        tools.insert(name.to_owned());
    }
    let scope:Option<String>=store.connection.query_row("SELECT json_extract(body,'$.scope.tools') FROM task_contracts WHERE domain=?1 AND task_id=?2 ORDER BY version DESC LIMIT 1",params![domain.as_str(),task],|r|r.get(0)).optional()?.flatten();
    if let Some(raw) = scope {
        let allowed: Vec<String> = serde_json::from_str(&raw).map_err(|_| invalid())?;
        tools.retain(|tool| allowed.contains(tool));
    }
    Ok(Some(tools))
}

/// Executed before transport permission; Plugness automatic tools are governed
/// separately by Sub exposure and cannot be granted through this set.
pub fn authorize_tool(
    store: &Store,
    domain: &DomainId,
    task: &str,
    tool: &str,
) -> Result<(), Error> {
    if let Some(tools) = delegated_tools(store, domain, task)? {
        if !tools.contains(tool) {
            return Err(Error::Rejected("delegation_tool_denied"));
        }
    }
    Ok(())
}
