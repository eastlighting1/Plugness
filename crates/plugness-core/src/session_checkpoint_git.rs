//! Checkpoint commits are detached-HEAD compare-and-swap updates, never an
//! Agent-provided shell command. No hooks, filters, signing or network fetch.
use crate::{
    git_process::Runner,
    workcell_git::{Context, Error, commit, marker_path, tree},
};
use plugness_platform::{DirectoryBinding, PrivateDirectory};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
#[derive(Debug)]
pub struct Checkpoint {
    pub commit: String,
    pub tree: String,
}
struct Bound {
    _root: DirectoryBinding,
    _source: DirectoryBinding,
    _common: DirectoryBinding,
    _admin: DirectoryBinding,
    _markers: Vec<fs::File>,
}
fn equal(a: &Path, b: &Path) -> Result<bool, Error> {
    Ok(plugness_platform::path_within(a, b)? && plugness_platform::path_within(b, a)?)
}
fn bind(
    ctx: &Context<'_>,
    root: &Path,
    source: &Path,
    base: &str,
    head: &str,
) -> Result<Bound, Error> {
    if !commit(base) || !commit(head) {
        return Err(Error::InvalidInput);
    }
    let root = DirectoryBinding::open(root)?;
    let source = DirectoryBinding::open(source)?;
    let top = DirectoryBinding::open(&PathBuf::from(
        ctx.text(source.path(), &["rev-parse", "--show-toplevel"])?,
    ))?;
    if !equal(top.path(), source.path())? {
        return Err(Error::IdentityMismatch);
    }
    let common = DirectoryBinding::open(&PathBuf::from(ctx.text(
        source.path(),
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?))?;
    let config = common.open_source_file("config")?;
    let keys = ctx.run(
        source.path(),
        &[
            "config",
            "--local",
            "--no-includes",
            "--null",
            "--name-only",
            "--list",
        ],
    )?;
    for key in keys.stdout.split(|c| *c == 0).filter(|s| !s.is_empty()) {
        let key = std::str::from_utf8(key)
            .map_err(|_| Error::UnsupportedRepository)?
            .to_ascii_lowercase();
        if key.starts_with("filter.")
            || key.starts_with("include.")
            || key.starts_with("includeif.")
            || key.starts_with("extensions.")
            || key.starts_with("core.sparsecheckout")
            || (key.starts_with("remote.")
                && (key.ends_with(".promisor") || key.ends_with(".partialclonefilter")))
        {
            return Err(Error::UnsupportedRepository);
        }
    }
    let (marker, adminpath) = marker_path(&root, ".git", "gitdir: ")?;
    let admin = DirectoryBinding::open(&adminpath)?;
    let administrations = DirectoryBinding::open(&common.path().join("worktrees"))?;
    if !equal(
        admin.path().parent().ok_or(Error::IdentityMismatch)?,
        administrations.path(),
    )? {
        return Err(Error::IdentityMismatch);
    }
    let (backlink, path) = marker_path(&admin, "gitdir", "")?;
    if !equal(
        &fs::canonicalize(path)?,
        &fs::canonicalize(root.path().join(".git"))?,
    )? {
        return Err(Error::IdentityMismatch);
    }
    let mut storedhead = admin.open_source_file("HEAD")?;
    let mut text = String::new();
    (&mut storedhead).take(128).read_to_string(&mut text)?;
    if text.trim() != head
        && !text
            .trim()
            .strip_prefix("ref: refs/heads/plugness/")
            .is_some_and(|name| {
                name.split_once('/').is_some_and(|(domain, task)| {
                    domain.parse::<plugness_types::DomainId>().is_ok()
                        && task.parse::<plugness_types::Name>().is_ok()
                })
            })
    {
        return Err(Error::IdentityMismatch);
    }
    let common_actual = DirectoryBinding::open(&PathBuf::from(ctx.text(
        root.path(),
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?))?;
    if !equal(common.path(), common_actual.path())?
        || ctx.text(root.path(), &["rev-parse", "--verify", "HEAD"])? != head
    {
        return Err(Error::IdentityMismatch);
    }
    ctx.run(root.path(), &["merge-base", "--is-ancestor", base, head])?;
    // Do not hold HEAD open on Windows: update-ref atomically replaces it.
    drop(storedhead);
    Ok(Bound {
        _root: root,
        _source: source,
        _common: common,
        _admin: admin,
        _markers: vec![config, marker, backlink],
    })
}
fn context<'a>(
    source: &'a Path,
    git: &'a Runner,
    hooks: &'a PrivateDirectory,
    timeout: Duration,
) -> Result<Context<'a>, Error> {
    if timeout.is_zero()
        || timeout > Duration::from_secs(60)
        || fs::read_dir(hooks.path())?.next().transpose()?.is_some()
    {
        return Err(Error::InvalidInput);
    }
    Ok(Context {
        git,
        hooks: hooks.path(),
        launch_cwd: source.ancestors().last().ok_or(Error::InvalidInput)?,
        deadline: Instant::now() + timeout,
    })
}
pub fn verify_resume(
    workcell: &Path,
    source: &Path,
    base_commit: &str,
    expected_head: &str,
    git: &Runner,
    hooks: &PrivateDirectory,
    timeout: Duration,
) -> Result<(), Error> {
    let ctx = context(source, git, hooks, timeout)?;
    let _bound = bind(&ctx, workcell, source, base_commit, expected_head)?;
    Ok(())
}
#[allow(clippy::too_many_arguments)]
pub fn checkpoint(
    workcell: &Path,
    source: &Path,
    base_commit: &str,
    expected_head: &str,
    step: &str,
    git: &Runner,
    hooks: &PrivateDirectory,
    timeout: Duration,
) -> Result<Checkpoint, Error> {
    if step.is_empty()
        || step.len() > 128
        || !step
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err(Error::InvalidInput);
    }
    checkpoint_impl(
        workcell,
        source,
        base_commit,
        expected_head,
        &format!("plugness checkpoint {step}"),
        None,
        git,
        hooks,
        timeout,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn checkpoint_step(
    workcell: &Path,
    source: &Path,
    base: &str,
    head: &str,
    domain: &plugness_types::DomainId,
    task: &str,
    attempt: &str,
    step: u64,
    git: &Runner,
    hooks: &PrivateDirectory,
    timeout: Duration,
) -> Result<Checkpoint, Error> {
    let _: plugness_types::Name = attempt.parse().map_err(|_| Error::InvalidInput)?;
    if step == 0 {
        return Err(Error::InvalidInput);
    }
    let branch = crate::session_copy_git::branch(domain, task)?;
    checkpoint_impl(
        workcell,
        source,
        base,
        head,
        &format!("plugness: step {step} task {task} attempt {attempt}"),
        Some(&branch),
        git,
        hooks,
        timeout,
    )
}
#[allow(clippy::too_many_arguments)]
fn checkpoint_impl(
    workcell: &Path,
    source: &Path,
    base_commit: &str,
    expected_head: &str,
    message: &str,
    branch: Option<&str>,
    git: &Runner,
    hooks: &PrivateDirectory,
    timeout: Duration,
) -> Result<Checkpoint, Error> {
    let ctx = context(source, git, hooks, timeout)?;
    let _bound = bind(&ctx, workcell, source, base_commit, expected_head)?;
    if let Some(branch) = branch {
        match ctx.text(workcell, &["rev-parse", "--verify", branch]) {
            Ok(current) if current == expected_head => (),
            Ok(_) => return Err(Error::IdentityMismatch),
            Err(_) => {
                ctx.run(
                    workcell,
                    &[
                        "update-ref",
                        branch,
                        expected_head,
                        "0000000000000000000000000000000000000000",
                    ],
                )?;
            }
        }
    }
    ctx.run(workcell, &["add", "--all", "--", "."])?;
    let treeid = ctx.text(workcell, &["write-tree"])?;
    if !commit(&treeid) {
        return Err(Error::IdentityMismatch);
    }
    tree(
        &ctx.run(workcell, &["ls-tree", "-r", "-z", "--full-tree", &treeid])?
            .stdout,
    )?;
    let next = ctx.text(
        workcell,
        &["commit-tree", &treeid, "-p", expected_head, "-m", message],
    )?;
    if !commit(&next) {
        return Err(Error::IdentityMismatch);
    }
    if let Some(branch) = branch {
        ctx.run(workcell, &["update-ref", branch, &next, expected_head])?;
        ctx.run(workcell, &["symbolic-ref", "HEAD", branch])?;
    } else {
        ctx.run(
            workcell,
            &["update-ref", "--no-deref", "HEAD", &next, expected_head],
        )?;
    }
    if ctx.text(workcell, &["rev-parse", "--verify", "HEAD"])? != next {
        return Err(Error::IdentityMismatch);
    }
    Ok(Checkpoint {
        commit: next,
        tree: treeid,
    })
}
