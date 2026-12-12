//! Resolve auto and the Brief base before hashing; never create a Workcell here.
use crate::{git_process::Runner, workcell_git::Context};
use plugness_platform::{DirectoryBinding, PrivateDirectory};
use std::{
    path::Path,
    time::{Duration, Instant},
};
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub mode: &'static str,
    pub base_commit: String,
}
impl Plan {
    /// Caller supplies a discovered/pinned Git capability; no PATH lookup or
    /// fallback after a provided Git capability fails is performed here.
    pub fn workcell<'a>(
        &'a self,
        git: Option<crate::session_copy_git::Git<'a>>,
    ) -> Result<crate::session_lifecycle::Workcell<'a>, Error> {
        match (self.mode, git) {
            ("copy", Some(git)) => Ok(crate::session_lifecycle::Workcell::CopyWithGit {
                git: git.runner,
                hooks: git.hooks,
            }),
            ("copy", None) => Ok(crate::session_lifecycle::Workcell::Copy),
            ("worktree", Some(git)) => Ok(crate::session_lifecycle::Workcell::Git {
                base_commit: &self.base_commit,
                git: git.runner,
                hooks: git.hooks,
            }),
            _ => Err(Error("git_unavailable")),
        }
    }
}
#[derive(Debug)]
pub struct Error(pub &'static str);
pub fn resolve(
    root: &Path,
    configured: &str,
    base: &str,
    git: Option<(&Runner, &PrivateDirectory)>,
) -> Result<Plan, Error> {
    let root = DirectoryBinding::open(root).map_err(|_| Error("unsafe_root"))?;
    if !matches!(configured, "auto" | "copy" | "worktree") {
        return Err(Error("invalid_mode"));
    }
    let mut repository = false;
    for ancestor in root.path().ancestors() {
        match std::fs::symlink_metadata(ancestor.join(".git")) {
            Ok(_) => {
                repository = true;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err(Error("repository_unreadable")),
        }
    }
    let worktree = configured == "worktree" || (configured == "auto" && repository);
    if !worktree {
        if base != "none" {
            return Err(Error("copy_requires_none_base"));
        }
        return Ok(Plan {
            mode: "copy",
            base_commit: "none".into(),
        });
    }
    if !repository {
        return Err(Error("worktree_requires_repository"));
    }
    let (git, hooks) = git.ok_or(Error("git_unavailable"))?;
    if base != "HEAD"
        && !(matches!(base.len(), 40 | 64) && base.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(Error("invalid_base_commit"));
    }
    let ctx = Context {
        git,
        hooks: hooks.path(),
        launch_cwd: root.path().ancestors().last().ok_or(Error("unsafe_root"))?,
        deadline: Instant::now() + Duration::from_secs(30),
    };
    let commit = ctx
        .text(
            root.path(),
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{base}^{{commit}}"),
            ],
        )
        .map_err(|_| Error("base_commit_unresolvable"))?;
    if !crate::workcell_git::commit(&commit) {
        return Err(Error("unsupported_commit_format"));
    }
    Ok(Plan {
        mode: "worktree",
        base_commit: commit,
    })
}
