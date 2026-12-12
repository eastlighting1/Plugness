//! Explicit Git worktree setup with a fixed commit and restricted checkout.
use crate::{
    git_process::{Output, Runner},
    workcell_paths::EmptyWorkcell,
};
use plugness_platform::{DirectoryBinding, PrivateDirectory};
use plugness_types::ProjectPath;
use std::{
    ffi::OsString,
    fs, io,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Process(crate::git_process::Error),
    CommandFailed {
        stage: &'static str,
        code: Option<i32>,
    },
    InvalidInput,
    UnsupportedVersion,
    UnsupportedRepository,
    UnsafeTree,
    NotEmpty,
    Timeout,
    IdentityMismatch,
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
pub struct GitWorkcell {
    workcell: EmptyWorkcell,
    base_commit: String,
}
impl GitWorkcell {
    pub fn path(&self) -> &Path {
        self.workcell.path()
    }
    pub fn base_commit(&self) -> &str {
        &self.base_commit
    }
}
pub(crate) struct Context<'a> {
    pub(crate) git: &'a Runner,
    pub(crate) hooks: &'a Path,
    pub(crate) launch_cwd: &'a Path,
    pub(crate) deadline: Instant,
}
fn argument_path(path: &Path) -> Result<&str, Error> {
    let path = path.to_str().ok_or(Error::InvalidInput)?;
    #[cfg(windows)]
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    Ok(path)
}
impl Context<'_> {
    pub(crate) fn run(&self, cwd: &Path, args: &[&str]) -> Result<Output, Error> {
        let mut supplied: Vec<OsString> = vec![
            "--no-pager".into(),
            "--no-replace-objects".into(),
            "-c".into(),
        ];
        let mut hooks = OsString::from("core.hooksPath=");
        hooks.push(self.hooks);
        supplied.push(hooks);
        for option in [
            "core.fsmonitor=false",
            "core.untrackedCache=false",
            "submodule.recurse=false",
            "protocol.allow=never",
            "core.longpaths=true",
            "core.protectNTFS=true",
            "core.protectHFS=true",
            "user.name=Plugness",
            "user.email=noreply@plugness.local",
            "commit.gpgsign=false",
            "gc.auto=0",
            "maintenance.auto=false",
        ] {
            supplied.push("-c".into());
            supplied.push(option.into());
        }
        supplied.push("-C".into());
        supplied.push(cwd.as_os_str().to_owned());
        supplied.extend(args.iter().map(OsString::from));
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Error::Timeout);
        }
        let result = self
            .git
            .run(
                self.launch_cwd,
                &supplied,
                remaining,
                crate::git_process::MAX_OUTPUT,
            )
            .map_err(Error::Process)?;
        if !result.success {
            let stage = match args.first().copied() {
                Some("rev-parse") => "repository_identity",
                Some("config") => "configuration",
                Some("ls-tree") => "tree_preflight",
                Some("worktree") => "worktree_add",
                Some("checkout") => "checkout",
                _ => "git_command",
            };
            return Err(Error::CommandFailed {
                stage,
                code: result.code,
            });
        }
        Ok(result)
    }
    pub(crate) fn text(&self, cwd: &Path, args: &[&str]) -> Result<String, Error> {
        let output = self.run(cwd, args)?;
        Ok(std::str::from_utf8(&output.stdout)
            .map_err(|_| Error::IdentityMismatch)?
            .trim_end_matches(['\r', '\n'])
            .to_owned())
    }
}
pub(crate) fn commit(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(crate) fn marker_path(
    directory: &DirectoryBinding,
    name: &str,
    prefix: &str,
) -> Result<(fs::File, PathBuf), Error> {
    let mut file = directory.open_source_file(name)?;
    let mut bytes = Vec::new();
    (&mut file).take(16 * 1024 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > 16 * 1024 {
        return Err(Error::IdentityMismatch);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::IdentityMismatch)?;
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    let text = text.strip_prefix(prefix).ok_or(Error::IdentityMismatch)?;
    if text.is_empty() || text.chars().any(char::is_control) || !Path::new(text).is_absolute() {
        return Err(Error::IdentityMismatch);
    }
    Ok((file, PathBuf::from(text)))
}
fn version(value: &str) -> bool {
    let Some(version) = value.strip_prefix("git version ") else {
        return false;
    };
    let mut fields = version.split('.');
    let parts: Option<Vec<u32>> = (0..3).map(|_| fields.next()?.parse().ok()).collect();
    parts.is_some_and(|p| p[0] == 2 && (p[1] > 45 || (p[1] == 45 && p[2] >= 1)))
}
pub(crate) fn tree(bytes: &[u8]) -> Result<(), Error> {
    if !bytes.is_empty() && !bytes.ends_with(&[0]) {
        return Err(Error::UnsafeTree);
    }
    // Include directory prefixes so aliases and file/directory collisions cannot
    // silently collapse on Windows. Bound references as well as the input bytes.
    let mut names: Vec<(&str, bool)> = Vec::new();
    for record in bytes.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let text = std::str::from_utf8(record).map_err(|_| Error::UnsafeTree)?;
        let (header, path) = text.split_once('\t').ok_or(Error::UnsafeTree)?;
        let fields: Vec<_> = header.split(' ').collect();
        if fields.len() != 3
            || !matches!(fields[0], "100644" | "100755")
            || fields[1] != "blob"
            || !commit(fields[2])
        {
            return Err(Error::UnsafeTree);
        }
        if path.is_empty()
            || path.contains(['\\', ':', '*', '?', '<', '>', '|', '"'])
            || path.chars().any(char::is_control)
        {
            return Err(Error::UnsafeTree);
        }
        for segment in path.split('/') {
            if segment == "." || segment == ".." || segment.parse::<ProjectPath>().is_err() {
                return Err(Error::UnsafeTree);
            }
            // Git's own protections are retained; do not admit metadata aliases.
            if segment.eq_ignore_ascii_case(".git") {
                return Err(Error::UnsafeTree);
            }
            let stem = segment.split('.').next().unwrap_or("").to_ascii_uppercase();
            if matches!(stem.as_str(), "CONIN$" | "CONOUT$") {
                return Err(Error::UnsafeTree);
            }
        }
        for (index, _) in path.match_indices('/') {
            if names.len() >= 100_000 {
                return Err(Error::UnsafeTree);
            }
            names.push((&path[..index], false));
        }
        if names.len() >= 100_000 {
            return Err(Error::UnsafeTree);
        }
        names.push((path, true));
    }
    for (name, _) in &names {
        if name.encode_utf16().count() > 32767 {
            return Err(Error::UnsafeTree);
        }
        native_tree_name_order(name, name).map_err(|_| Error::UnsafeTree)?;
    }
    let mut comparison_failed = false;
    names.sort_unstable_by(|a, b| match native_tree_name_order(a.0, b.0) {
        Ok(order) => order,
        Err(_) => {
            comparison_failed = true;
            std::cmp::Ordering::Equal
        }
    });
    if comparison_failed {
        return Err(Error::UnsafeTree);
    }
    for pair in names.windows(2) {
        if native_tree_name_order(pair[0].0, pair[1].0)? == std::cmp::Ordering::Equal
            && (pair[0].0 != pair[1].0 || pair[0].1 || pair[1].1)
        {
            return Err(Error::UnsafeTree);
        }
    }
    Ok(())
}
// Collision semantics belong to the destination filesystem. Linux names are
// byte-sensitive; Windows retains its native ordinal case-insensitive rule.
fn native_tree_name_order(a: &str, b: &str) -> std::io::Result<std::cmp::Ordering> {
    #[cfg(windows)]
    {
        plugness_platform::compare_names_ordinal(a, b)
    }
    #[cfg(target_os = "linux")]
    {
        if a.contains('\0') || b.contains('\0') {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid tree name",
            ));
        }
        Ok(a.cmp(b))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (a, b);
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "tree name comparison unsupported",
        ))
    }
}
/// On any failure, retain the destination and any Git worktree administration
/// created before the failure. No automatic force-removal or reuse is attempted.
/// Hooks must be an empty protected directory retained throughout this call.
pub fn populate(
    workcell: EmptyWorkcell,
    source: &Path,
    base_ref: &str,
    git: &Runner,
    hooks: &PrivateDirectory,
    timeout: Duration,
) -> Result<GitWorkcell, Error> {
    // Git for Windows still uses MAX_PATH in repository discovery/chdir even
    // with core.longpaths (which handles descendant files). No alias, junction,
    // moved task root or unsafe partial fallback is used to hide this limitation.
    #[cfg(windows)]
    if argument_path(workcell.path())?.encode_utf16().count() >= 260 {
        return Err(Error::UnsupportedRepository);
    }
    if timeout.is_zero()
        || timeout > Duration::from_secs(60)
        || base_ref.is_empty()
        || base_ref.len() > 1024
        || base_ref.chars().any(char::is_control)
    {
        return Err(Error::InvalidInput);
    }
    if fs::read_dir(workcell.path())?.next().transpose()?.is_some()
        || fs::read_dir(hooks.path())?.next().transpose()?.is_some()
    {
        return Err(Error::NotEmpty);
    }
    let source = DirectoryBinding::open(source)?;
    let context = Context {
        git,
        hooks: hooks.path(),
        // CreateProcess rejects very long current-directory arguments. Start
        // from the short drive root and let Git's -C handle the bound path.
        launch_cwd: source
            .path()
            .ancestors()
            .last()
            .ok_or(Error::InvalidInput)?,
        deadline: Instant::now()
            .checked_add(timeout)
            .ok_or(Error::InvalidInput)?,
    };
    if !version(&context.text(source.path(), &["--version"])?) {
        return Err(Error::UnsupportedVersion);
    }
    if context.text(source.path(), &["rev-parse", "--is-inside-work-tree"])? != "true"
        || context.text(source.path(), &["rev-parse", "--show-object-format"])? != "sha1"
    {
        return Err(Error::UnsupportedRepository);
    }
    let top = DirectoryBinding::open(&PathBuf::from(
        context.text(source.path(), &["rev-parse", "--show-toplevel"])?,
    ))?;
    if !plugness_platform::path_within(source.path(), top.path())?
        || !plugness_platform::path_within(top.path(), source.path())?
    {
        return Err(Error::IdentityMismatch);
    }
    let common = DirectoryBinding::open(&PathBuf::from(context.text(
        source.path(),
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?))?;
    // Prevent ordinary concurrent edits after inspecting execution-affecting
    // local config. Includes/worktree config are refused rather than unlocked.
    let _config = common.open_source_file("config")?;
    if plugness_platform::path_within(workcell.path(), common.path())? {
        return Err(Error::InvalidInput);
    }
    let keys = context.run(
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
    for key in keys.stdout.split(|b| *b == 0).filter(|k| !k.is_empty()) {
        let key = std::str::from_utf8(key)
            .map_err(|_| Error::UnsupportedRepository)?
            .to_ascii_lowercase();
        if key.starts_with("filter.")
            || key.starts_with("include.")
            || key.starts_with("includeif.")
            || (key.starts_with("remote.")
                && (key.ends_with(".promisor") || key.ends_with(".partialclonefilter")))
            || matches!(
                key.as_str(),
                "extensions.worktreeconfig"
                    | "extensions.partialclone"
                    | "core.sparsecheckout"
                    | "core.sparsecheckoutcone"
            )
        {
            return Err(Error::UnsupportedRepository);
        }
    }
    let reference = format!("{base_ref}^{{commit}}");
    let base = context.text(
        source.path(),
        &["rev-parse", "--verify", "--end-of-options", &reference],
    )?;
    if !commit(&base) {
        return Err(Error::IdentityMismatch);
    }
    tree(
        &context
            .run(
                source.path(),
                &["ls-tree", "-r", "-z", "--full-tree", &base],
            )?
            .stdout,
    )?;
    let destination = argument_path(workcell.path())?;
    // Git for Windows interprets a verbatim prefix as //?/ in its .git-file
    // writer. Keep native handles prefixed, but pass a drive path to Git's
    // argument parser; core.longpaths enables its internal long-path handling.
    context.run(
        source.path(),
        &[
            "worktree",
            "add",
            "--no-checkout",
            "--detach",
            "--",
            destination,
            &base,
        ],
    )?;
    // Pin both directions of the freshly created administrative relationship.
    // No caller-supplied --work-tree override is used to manufacture identity.
    let destination_binding = DirectoryBinding::open(workcell.path())?;
    let (_git_marker, admin_path) = marker_path(&destination_binding, ".git", "gitdir: ")?;
    let admin = DirectoryBinding::open(&admin_path)?;
    let administrations = DirectoryBinding::open(&common.path().join("worktrees"))?;
    let admin_parent = admin.path().parent().ok_or(Error::IdentityMismatch)?;
    if !plugness_platform::path_within(admin_parent, administrations.path())?
        || !plugness_platform::path_within(administrations.path(), admin_parent)?
    {
        return Err(Error::IdentityMismatch);
    }
    let (_backlink, backlink) = marker_path(&admin, "gitdir", "")?;
    let backlink = fs::canonicalize(backlink)?;
    let expected_marker = fs::canonicalize(workcell.path().join(".git"))?;
    if !plugness_platform::path_within(&backlink, &expected_marker)?
        || !plugness_platform::path_within(&expected_marker, &backlink)?
    {
        return Err(Error::IdentityMismatch);
    }
    let actual = DirectoryBinding::open(&PathBuf::from(
        context.text(workcell.path(), &["rev-parse", "--show-toplevel"])?,
    ))?;
    if !plugness_platform::path_within(actual.path(), workcell.path())?
        || !plugness_platform::path_within(workcell.path(), actual.path())?
    {
        return Err(Error::IdentityMismatch);
    }
    context.run(
        workcell.path(),
        &[
            "checkout",
            "--detach",
            "--force",
            "--no-recurse-submodules",
            &base,
            "--",
        ],
    )?;
    if context.text(workcell.path(), &["rev-parse", "--verify", "HEAD"])? != base {
        return Err(Error::IdentityMismatch);
    }
    if !context
        .text(
            workcell.path(),
            &[
                "status",
                "--porcelain=v1",
                "--untracked-files=all",
                "--ignore-submodules=all",
            ],
        )?
        .is_empty()
    {
        return Err(Error::IdentityMismatch);
    }
    Ok(GitWorkcell {
        workcell,
        base_commit: base,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_floor_and_tree_preflight_reject_unsafe_entries() {
        assert!(version("git version 2.45.1"));
        assert!(version("git version 2.53.0.windows.2"));
        for value in [
            "git version 2.45.0",
            "git version 2.44.4",
            "git version 3.0.0",
            "unexpected",
        ] {
            assert!(!version(value));
        }
        let oid = "a".repeat(40);
        assert!(tree(format!("100644 blob {oid}\tsrc/file.txt\0").as_bytes()).is_ok());
        for (mode, path) in [
            ("120000", "link"),
            ("160000", "submodule"),
            ("100644", "../outside"),
            ("100644", ".git/config"),
            ("100644", "CONIN$"),
            ("100644", "a:b"),
        ] {
            assert!(tree(format!("{mode} blob {oid}\t{path}\0").as_bytes()).is_err());
        }
    }
    #[test]
    fn tree_collisions_follow_destination_names_and_reject_file_parents() {
        let oid = "a".repeat(40);
        let header = format!("100644 blob {oid}\t");
        let case = format!("{header}A.txt\0{header}a.txt\0");
        #[cfg(windows)]
        assert!(tree(case.as_bytes()).is_err());
        #[cfg(target_os = "linux")]
        assert!(tree(case.as_bytes()).is_ok());
        let duplicate = format!("{header}a\0{header}a\0");
        assert!(tree(duplicate.as_bytes()).is_err());
        let parent = format!("{header}a\0{header}a/file\0");
        assert!(tree(parent.as_bytes()).is_err());
    }
}
