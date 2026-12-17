//! DR-WCL-01/06/07/09 path binding and protected empty directory creation.
//! Population, base-commit verification, resume and inventory are separate.
use plugness_platform::DirectoryBinding;
use plugness_types::{DomainId, ProjectPath};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    InvalidRoot,
    RootTooLong,
    InvalidSegment,
    OutsideRoot,
}
impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

/// The root that `workcell.root` names. State of Plugness is private to the
/// operator; a root elsewhere in the project is kept out of its Git status.
pub(crate) fn reserve(project: &Path, configured: &ProjectPath) -> io::Result<()> {
    let root = configured.as_str();
    if root == ".plugness/state" || root.starts_with(".plugness/state/") {
        return crate::private_state::directory(project, root).map(|_| ());
    }
    let project = DirectoryBinding::open(project)?;
    let path = crate::apply_backup::parents(project.path(), root, true)
        .map_err(|_| io::Error::new(io::ErrorKind::PermissionDenied, "workcell root"))?;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path.join(".gitignore"))
    {
        Ok(mut file) => io::Write::write_all(&mut file, b"*\n"),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}
/// The configured root and mode. A task whose Workcell an earlier version of
/// Plugness made stays where it is.
pub(crate) fn configured(
    project: &Path,
    ir: &serde_json::Value,
    domain: &DomainId,
    task: &str,
) -> Result<(ProjectPath, String), Error> {
    let before = format!(".plugness/state/w/{}/{task}", domain.as_str());
    let spec = ir["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["kind"] == "Project")
        .map_or(&serde_json::Value::Null, |r| &r["spec"]["workcell"]);
    let root = if project.join(&before).is_dir() {
        ".plugness/state/w"
    } else {
        spec["root"]
            .as_str()
            .unwrap_or(plugness_types::parameters::defaults::WORKCELL_ROOT)
            .trim_end_matches('/')
    };
    Ok((
        root.parse().map_err(|_| Error::InvalidRoot)?,
        spec["mode"].as_str().unwrap_or("auto").to_owned(),
    ))
}
/// Owns ancestor guards for the existing project and configured Workcell root.
/// Paths keep the native long-path prefix; display normalization is not used
/// for filesystem operations. Link/junction components are refused.
pub struct WorkcellRoot {
    root: DirectoryBinding,
    _project: DirectoryBinding,
}
impl WorkcellRoot {
    pub fn open(project: &Path, configured: &ProjectPath) -> Result<Self, Error> {
        if !project.is_absolute() || configured.as_str() == "." {
            return Err(Error::InvalidRoot);
        }
        let project = DirectoryBinding::open(project)?;
        let root = DirectoryBinding::open(&project.path().join(configured.as_str()))?;
        if !plugness_platform::path_within(root.path(), project.path())? {
            return Err(Error::OutsideRoot);
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            let path: Vec<u16> = root.path().as_os_str().encode_wide().collect();
            let prefix: Vec<u16> = r"\\?\".encode_utf16().collect();
            let length = path.strip_prefix(prefix.as_slice()).unwrap_or(&path).len();
            // Conservative explicit interpretation of the provisional 120-char
            // bound: UTF-16 code units of the resolved root, excluding \\?\.
            if length > 120 {
                return Err(Error::RootTooLong);
            }
        }
        Ok(Self {
            root,
            _project: project,
        })
    }
    pub fn path(&self) -> &Path {
        self.root.path()
    }
    /// A lexical destination only, not proof it exists or is safe to open later.
    /// Keep the root guard alive and bind the actual directory before use.
    pub fn task_path(&self, domain: &DomainId, task_id: &str) -> Result<PathBuf, Error> {
        portable_segment(domain.as_str())?;
        if task_id.is_empty()
            || task_id.len() > 128
            || !task_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
        {
            return Err(Error::InvalidSegment);
        }
        portable_segment(task_id)?;
        Ok(self.path().join(domain.as_str()).join(task_id))
    }
    pub fn bind_existing(&self, domain: &DomainId, task_id: &str) -> Result<BoundWorkcell, Error> {
        let directory = DirectoryBinding::open(&self.task_path(domain, task_id)?)?;
        if !plugness_platform::path_within(directory.path(), self.path())? {
            return Err(Error::OutsideRoot);
        }
        Ok(BoundWorkcell {
            directory,
            domain: domain.clone(),
            task_id: task_id.into(),
        })
    }
    /// Reserve a fresh protected task directory. Existing task directories are
    /// never reused: their base commit/mode need a separate verified resume path.
    /// Invalid segments are rejected before creating even the Domain directory.
    /// Failure can leave a newly created empty Domain/task directory; no cleanup
    /// is attempted without ownership and diff-publication evidence.
    pub fn create_empty(&self, domain: &DomainId, task_id: &str) -> Result<EmptyWorkcell, Error> {
        self.task_path(domain, task_id)?;
        let parent = match self.root.open_workcell_child(domain.as_str()) {
            Ok(parent) => parent,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match self.root.create_workcell_child(domain.as_str()) {
                    Ok(parent) => parent,
                    // A concurrent reservation may have created the shared
                    // Domain parent. Reopen and verify instead of trusting it.
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        self.root.open_workcell_child(domain.as_str())?
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            Err(error) => return Err(error.into()),
        };
        let directory = parent.create_workcell_child(task_id)?;
        Ok(EmptyWorkcell {
            directory,
            domain: domain.clone(),
            task_id: task_id.into(),
        })
    }
}
fn portable_segment(value: &str) -> Result<(), Error> {
    let path: ProjectPath = value.parse().map_err(|_| Error::InvalidSegment)?;
    if value == "." || value.contains('/') || path.as_str() != value {
        return Err(Error::InvalidSegment);
    }
    Ok(())
}

/// Binds an existing directory without asserting its ACL, mode, base commit,
/// task ownership, or suitability for resuming a session. No mutation occurs.
pub struct BoundWorkcell {
    directory: DirectoryBinding,
    domain: DomainId,
    task_id: String,
}
impl BoundWorkcell {
    pub fn path(&self) -> &Path {
        self.directory.path()
    }
    pub fn domain(&self) -> &DomainId {
        &self.domain
    }
    pub fn task_id(&self) -> &str {
        &self.task_id
    }
}

/// Fresh directory with a verified current-user/SYSTEM inheritable DACL.
/// It is not populated or registered as a ready session. Drop releases handles
/// without deleting anything; terminal cleanup must first publish the diff.
pub struct EmptyWorkcell {
    directory: DirectoryBinding,
    domain: DomainId,
    task_id: String,
}
impl EmptyWorkcell {
    pub fn path(&self) -> &Path {
        self.directory.path()
    }
    pub fn domain(&self) -> &DomainId {
        &self.domain
    }
    pub fn task_id(&self) -> &str {
        &self.task_id
    }
}
