//! Reverse-order cleanup of this invocation's allocation, after confirmed host
//! shutdown and checksum-verified protected setup diagnostics. No fake attempt.
use crate::{
    session_lifecycle::{Options, Workcell},
    session_preflight::Prepared,
    sqlite_store::Store,
    workcell_diff::Baseline,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
mod allocation;
pub(crate) use allocation::{remember, recover, release};
pub(crate) struct Allocation {
    pub path: Option<PathBuf>,
    pub baseline: Option<Baseline>,
    pub git_ready: bool,
}
impl Allocation {
    pub fn new() -> Self {
        Self {
            path: None,
            baseline: None,
            git_ready: false,
        }
    }
}
fn inventory(
    root: &Path,
    files: &mut Vec<PathBuf>,
    dirs: &mut Vec<PathBuf>,
    depth: usize,
) -> Result<(), &'static str> {
    if depth > 64 || files.len() + dirs.len() > 100_000 {
        return Err("cleanup_limit");
    }
    let binding = plugness_platform::DirectoryBinding::open(root).map_err(|_| "cleanup_binding")?;
    for item in fs::read_dir(binding.path()).map_err(|_| "cleanup_read")? {
        let item = item.map_err(|_| "cleanup_read")?;
        let name = item.file_name().into_string().map_err(|_| "cleanup_name")?;
        let metadata = fs::symlink_metadata(item.path()).map_err(|_| "cleanup_read")?;
        if metadata.is_dir() {
            let child = plugness_platform::DirectoryBinding::open(&item.path())
                .map_err(|_| "cleanup_link")?;
            inventory(child.path(), files, dirs, depth + 1)?;
            dirs.push(item.path());
        } else {
            binding
                .open_source_file(&name)
                .map_err(|_| "cleanup_special_file")?;
            files.push(item.path());
        }
    }
    Ok(())
}
pub(crate) fn cleanup(
    prepared: &Prepared,
    options: &Options<'_>,
    session: &str,
    allocation: &Allocation,
    store: &mut Store,
    clock: i64,
) -> Result<(), &'static str> {
    let Some(path) = &allocation.path else {
        return Ok(());
    };
    let root = crate::workcell_paths::WorkcellRoot::open(prepared.root(), options.workcell_root)
        .map_err(|_| "cleanup_root")?;
    let bound = root
        .bind_existing(prepared.domain(), prepared.task_id())
        .map_err(|_| "cleanup_binding")?;
    if bound.path() != path {
        return Err("cleanup_identity");
    }
    let diff = match &options.workcell {
        Workcell::Copy | Workcell::CopyWithGit { .. } => {
            let empty = Baseline::empty();
            crate::workcell_diff::copy(
                path,
                allocation.baseline.as_ref().unwrap_or(&empty),
                16 * 1024 * 1024,
            )
            .map_err(|_| "cleanup_diff")?
        }
        Workcell::Git {
            base_commit,
            git,
            hooks,
        } if allocation.git_ready => crate::workcell_diff::git(
            path,
            prepared.root(),
            base_commit,
            base_commit,
            git,
            hooks,
            Duration::from_secs(30),
            16 * 1024 * 1024,
        )
        .map_err(|_| "cleanup_diff")?,
        Workcell::Git { .. } => {
            if fs::read_dir(path)
                .map_err(|_| "cleanup_read")?
                .next()
                .is_some()
            {
                return Err("incomplete_worktree_preserved");
            }
            Vec::new()
        }
    };
    let relative = format!(".plugness/state/sessions/{session}");
    crate::private_state::directory(prepared.root(), &relative)
        .map_err(|_| "cleanup_diagnostic_directory")?;
    let diffpath: plugness_types::ProjectPath = format!("{relative}/setup-workcell.diff")
        .parse()
        .map_err(|_| "cleanup_diagnostic_path")?;
    match crate::private_state::write(&prepared.root().join(diffpath.as_str()), &diff, false) {
        Ok(()) => {},
        Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists => {},
        Err(_) => return Err("cleanup_diagnostic_write"),
    }
    let saved = crate::apply_backup::observe(prepared.root(), &diffpath, 40 * 1024 * 1024)
        .map_err(|_| "cleanup_diagnostic_read")?
        .ok_or("cleanup_diagnostic_missing")?;
    if saved != diff {
        return Err("cleanup_diagnostic_mismatch");
    }
    store.append_masked_event(prepared.domain(),&plugness_ir::trail_record::Event{kind:"host_event".into(),time:clock,session:Some(session.into()),task:Some(prepared.task_id().into()),attempt:None,actor:"plugness".into(),live_revision:0,payload:serde_json::json!({"event":"setup_cleanup","stage":"diagnostic_saved","path":diffpath.as_str(),"sha256":plugness_ir::canonical::sha256_hex(&diff),"size":diff.len()})}).map_err(|_|"cleanup_diagnostic_audit")?;
    match &options.workcell {
        Workcell::Git { git, hooks, .. } if allocation.git_ready => {
            drop(bound);
            let ctx = crate::workcell_git::Context {
                git,
                hooks: hooks.path(),
                launch_cwd: prepared.root().ancestors().last().ok_or("cleanup_root")?,
                deadline: Instant::now() + Duration::from_secs(30),
            };
            ctx.run(
                prepared.root(),
                &[
                    "worktree",
                    "remove",
                    "--force",
                    path.to_str().ok_or("cleanup_path")?,
                ],
            )
            .map_err(|_| "cleanup_git")?;
        }
        _ => {
            let mut files = Vec::new();
            let mut directories = Vec::new();
            inventory(path, &mut files, &mut directories, 0)?;
            for file in files {
                crate::session_cleanup::remove_owned_file(&file).map_err(|_| "cleanup_remove")?;
            }
            for dir in directories {
                fs::remove_dir(dir).map_err(|_| "cleanup_remove")?;
            }
            drop(bound);
            fs::remove_dir(path).map_err(|_| "cleanup_remove")?;
        }
    }
    store
        .append_masked_event(
            prepared.domain(),
            &plugness_ir::trail_record::Event {
                kind: "host_event".into(),
                time: clock,
                session: Some(session.into()),
                task: Some(prepared.task_id().into()),
                attempt: None,
                actor: "plugness".into(),
                live_revision: 0,
                payload: serde_json::json!({"event":"setup_cleanup","stage":"complete"}),
            },
        )
        .map_err(|_| "cleanup_audit")?;
    Ok(())
}
