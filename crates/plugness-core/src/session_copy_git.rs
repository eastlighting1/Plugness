//! Explicit local Git capability for copy workcells. No PATH discovery and no
//! fallback after Git failure: only an absent capability selects manifests.
use crate::{
    git_process::Runner,
    session_checkpoint_git::Checkpoint,
    workcell_git::{Context, Error, commit, tree},
};
use plugness_platform::{DirectoryBinding, PrivateDirectory};
use plugness_types::{DomainId, Name};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
pub struct Git<'a> {
    pub runner: &'a Runner,
    pub hooks: &'a PrivateDirectory,
}
fn context<'a>(root: &'a Path, git: &'a Git<'_>) -> Result<Context<'a>, Error> {
    if fs::read_dir(git.hooks.path())?
        .next()
        .transpose()?
        .is_some()
    {
        return Err(Error::InvalidInput);
    }
    Ok(Context {
        git: git.runner,
        hooks: git.hooks.path(),
        launch_cwd: root.ancestors().last().ok_or(Error::InvalidInput)?,
        deadline: Instant::now() + Duration::from_secs(30),
    })
}
pub fn branch(domain: &DomainId, task: &str) -> Result<String, Error> {
    // Git refuses these three forms in a branch name.
    if !crate::brief_runtime::valid_task_id(task)
        || task.contains("..")
        || task.ends_with('.')
        || task.ends_with(".lock")
    {
        return Err(Error::InvalidInput);
    }
    Ok(format!("refs/heads/plugness/{}/{task}", domain.as_str()))
}
pub fn initialize(root: &Path, domain: &DomainId, task: &str, git: &Git<'_>) -> Result<(), Error> {
    let root = DirectoryBinding::open(root)?;
    if fs::symlink_metadata(root.path().join(".git")).is_ok() {
        return Err(Error::IdentityMismatch);
    }
    let ctx = context(root.path(), git)?;
    ctx.run(
        root.path(),
        &[
            "init",
            "--quiet",
            "--template=",
            "--initial-branch",
            branch(domain, task)?.strip_prefix("refs/heads/").unwrap(),
        ],
    )?;
    verify(&ctx, root.path(), domain, task, None)?;
    // Without a first commit `git status` lists every file as new and
    // `git diff` is empty. As for a step, a failed commit stops nothing: the
    // first checkpoint then has no parent.
    let _ = commit_all(&ctx, root.path(), domain, task, &format!("plugness: start task {task}"), None);
    Ok(())
}
fn verify(
    ctx: &Context<'_>,
    root: &Path,
    domain: &DomainId,
    task: &str,
    head: Option<&str>,
) -> Result<DirectoryBinding, Error> {
    let repo = DirectoryBinding::open(&root.join(".git"))?;
    let common = fs::canonicalize(ctx.text(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?)?;
    if !plugness_platform::path_within(&common, repo.path())?
        || !plugness_platform::path_within(repo.path(), &common)?
        || fs::symlink_metadata(repo.path().join("objects/info/alternates")).is_ok()
        || fs::symlink_metadata(repo.path().join("commondir")).is_ok()
    {
        return Err(Error::UnsupportedRepository);
    }
    let actual = fs::canonicalize(ctx.text(root, &["rev-parse", "--show-toplevel"])?)?;
    if !plugness_platform::path_within(&actual, root)?
        || !plugness_platform::path_within(root, &actual)?
    {
        return Err(Error::IdentityMismatch);
    }
    if ctx.text(root, &["symbolic-ref", "HEAD"])? != branch(domain, task)? {
        return Err(Error::IdentityMismatch);
    }
    let keys = ctx.run(
        root,
        &[
            "config",
            "--local",
            "--no-includes",
            "--null",
            "--name-only",
            "--list",
        ],
    )?;
    for key in keys.stdout.split(|b| *b == 0).filter(|k| !k.is_empty()) {
        if ![
            b"core.repositoryformatversion".as_slice(),
            b"core.filemode",
            b"core.bare",
            b"core.logallrefupdates",
            b"core.ignorecase",
            b"core.symlinks",
        ]
        .contains(&key)
        {
            return Err(Error::UnsupportedRepository);
        }
    }
    if let Some(head) = head {
        if !commit(head) || ctx.text(root, &["rev-parse", "--verify", "HEAD"])? != head {
            return Err(Error::IdentityMismatch);
        }
    } else if ctx.run(root, &["rev-parse", "--verify", "HEAD"]).is_ok() {
        return Err(Error::IdentityMismatch);
    }
    // Ref/object directories must remain ordinary, including pre-existing hooks.
    let mut pending = vec![repo.path().to_owned()];
    let mut count = 0;
    while let Some(path) = pending.pop() {
        let binding = DirectoryBinding::open(&path)?;
        for item in fs::read_dir(binding.path())? {
            count += 1;
            if count > 100_000 {
                return Err(Error::InvalidInput);
            }
            let item = item?;
            let meta = fs::symlink_metadata(item.path())?;
            if meta.file_type().is_symlink() {
                return Err(Error::IdentityMismatch);
            }
            if meta.is_dir() {
                pending.push(item.path());
            } else {
                let name = item
                    .file_name()
                    .into_string()
                    .map_err(|_| Error::InvalidInput)?;
                binding.open_source_file(&name)?;
            }
        }
    }
    Ok(repo)
}
/// The last checkpoint commit of the private repository, if there is one.
pub(crate) fn head(root: &Path, git: &Git<'_>) -> Result<Option<String>, Error> {
    let root = DirectoryBinding::open(root)?;
    let ctx = context(root.path(), git)?;
    Ok(ctx
        .text(root.path(), &["rev-parse", "--verify", "HEAD"])
        .ok()
        .filter(|found| commit(found)))
}
pub fn checkpoint(
    root: &Path,
    domain: &DomainId,
    task: &str,
    attempt: &str,
    step: u64,
    head: Option<&str>,
    git: &Git<'_>,
) -> Result<Checkpoint, Error> {
    let _: Name = attempt.parse().map_err(|_| Error::InvalidInput)?;
    if step == 0 {
        return Err(Error::InvalidInput);
    }
    let root = DirectoryBinding::open(root)?;
    let ctx = context(root.path(), git)?;
    let _repo = verify(&ctx, root.path(), domain, task, head)?;
    let message = format!("plugness: step {step} task {task} attempt {attempt}");
    commit_all(&ctx, root.path(), domain, task, &message, head)
}
fn commit_all(
    ctx: &Context<'_>,
    root: &Path,
    domain: &DomainId,
    task: &str,
    message: &str,
    head: Option<&str>,
) -> Result<Checkpoint, Error> {
    ctx.run(root, &["add", "--all", "--", "."])?;
    let treeid = ctx.text(root, &["write-tree"])?;
    tree(
        &ctx.run(root, &["ls-tree", "-r", "-z", "--full-tree", &treeid])?
            .stdout,
    )?;
    let mut args = vec!["commit-tree", treeid.as_str()];
    if let Some(head) = head {
        args.extend(["-p", head]);
    }
    args.extend(["-m", message]);
    let next = ctx.text(root, &args)?;
    if !commit(&next) {
        return Err(Error::IdentityMismatch);
    }
    ctx.run(
        root,
        &[
            "update-ref",
            &branch(domain, task)?,
            &next,
            head.unwrap_or("0000000000000000000000000000000000000000"),
        ],
    )?;
    Ok(Checkpoint {
        commit: next,
        tree: treeid,
    })
}
pub fn restore(
    root: &Path,
    domain: &DomainId,
    task: &str,
    head: &str,
    git: &Git<'_>,
) -> Result<(), Error> {
    let root = DirectoryBinding::open(root)?;
    let ctx = context(root.path(), git)?;
    let _repo = verify(&ctx, root.path(), domain, task, Some(head))?;
    tree(
        &ctx.run(root.path(), &["ls-tree", "-r", "-z", "--full-tree", head])?
            .stdout,
    )?;
    ctx.run(root.path(), &["reset", "--hard", head])?;
    ctx.run(root.path(), &["clean", "-fdx", "--", "."])?;
    Ok(())
}
