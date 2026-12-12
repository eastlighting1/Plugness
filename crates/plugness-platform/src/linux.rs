//! Linux descriptor-relative filesystem boundary. Same-UID processes may rename
//! paths; every operation rechecks retained ancestry identities before access.
use std::{
    ffi::{CString, OsStr},
    fs::{File, Permissions},
    io::{self, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, PermissionsExt},
        },
    },
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "unsafe or stale filesystem binding",
    )
}
fn name(value: &OsStr) -> io::Result<CString> {
    let b = value.as_bytes();
    if b.is_empty() || b == b"." || b == b".." || b.contains(&b'/') {
        return Err(invalid());
    }
    CString::new(b).map_err(|_| invalid())
}
fn open_at(parent: i32, value: &CString, flags: i32) -> io::Result<File> {
    // SAFETY: value is NUL-terminated; flags/mode are native openat constants.
    let fd = unsafe {
        libc::openat(
            parent,
            value.as_ptr(),
            flags | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            0o600,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful openat returned a newly owned descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}
fn owner() -> u32 {
    // SAFETY: geteuid takes no pointers.
    unsafe { libc::geteuid() }
}
fn regular(file: &File, private: bool) -> io::Result<()> {
    let m = file.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || (private && (m.uid() != owner() || !matches!(m.mode() & 0o7777, 0o600 | 0o400)))
    {
        return Err(invalid());
    }
    Ok(())
}
fn private_dir(file: &File) -> io::Result<()> {
    let m = file.metadata()?;
    if !m.is_dir() || m.uid() != owner() || m.mode() & 0o7777 != 0o700 {
        Err(invalid())
    } else {
        Ok(())
    }
}
pub(super) struct DirectoryBinding {
    path: PathBuf,
    guards: Vec<File>,
    names: Vec<CString>,
}
impl DirectoryBinding {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(invalid());
        }
        let mut names = Vec::new();
        for c in path.components() {
            match c {
                Component::RootDir => {}
                Component::Normal(n) => names.push(name(n)?),
                _ => return Err(invalid()),
            }
        }
        let root = CString::new("/").expect("literal");
        let mut guards = vec![open_at(
            libc::AT_FDCWD,
            &root,
            libc::O_RDONLY | libc::O_DIRECTORY,
        )?];
        let mut normalized = PathBuf::from("/");
        for n in &names {
            guards.push(open_at(
                guards.last().expect("root").as_raw_fd(),
                n,
                libc::O_RDONLY | libc::O_DIRECTORY,
            )?);
            normalized.push(OsStr::from_bytes(n.as_bytes()));
        }
        Ok(Self {
            path: normalized,
            guards,
            names,
        })
    }
    fn fd(&self) -> i32 {
        self.guards.last().expect("root").as_raw_fd()
    }
    fn check(&self) -> io::Result<()> {
        for (i, n) in self.names.iter().enumerate() {
            let current = open_at(
                self.guards[i].as_raw_fd(),
                n,
                libc::O_RDONLY | libc::O_DIRECTORY,
            )?;
            let a = current.metadata()?;
            let b = self.guards[i + 1].metadata()?;
            if a.dev() != b.dev() || a.ino() != b.ino() {
                return Err(invalid());
            }
        }
        Ok(())
    }
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
    pub(super) fn open_source_file(&self, n: &str) -> io::Result<File> {
        self.check()?;
        let f = open_at(self.fd(), &name(OsStr::new(n))?, libc::O_RDONLY)?;
        regular(&f, false)?;
        Ok(f)
    }
    pub(super) fn create_workcell_file(&self, n: &str) -> io::Result<File> {
        self.check()?;
        let f = open_at(
            self.fd(),
            &name(OsStr::new(n))?,
            libc::O_RDWR | libc::O_CREAT | libc::O_EXCL,
        )?;
        f.set_permissions(Permissions::from_mode(0o600))?;
        regular(&f, true)?;
        Ok(f)
    }
    pub(super) fn create_workcell_child(&self, n: &str) -> io::Result<Self> {
        self.check()?;
        let child = name(OsStr::new(n))?;
        // SAFETY: parent descriptor is retained and child is one validated component.
        if unsafe { libc::mkdirat(self.fd(), child.as_ptr(), 0o700) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let f = open_at(self.fd(), &child, libc::O_RDONLY | libc::O_DIRECTORY)?;
        f.set_permissions(Permissions::from_mode(0o700))?;
        private_dir(&f)?;
        self.child(child, f)
    }
    fn child(&self, n: CString, f: File) -> io::Result<Self> {
        let mut guards = self
            .guards
            .iter()
            .map(File::try_clone)
            .collect::<io::Result<Vec<_>>>()?;
        guards.push(f);
        let mut names = self.names.clone();
        names.push(n.clone());
        Ok(Self {
            path: self.path.join(OsStr::from_bytes(n.as_bytes())),
            guards,
            names,
        })
    }
    pub(super) fn open_source_directory(&self, n: &str) -> io::Result<Self> {
        self.check()?;
        let n = name(OsStr::new(n))?;
        let f = open_at(self.fd(), &n, libc::O_RDONLY | libc::O_DIRECTORY)?;
        self.child(n, f)
    }
    pub(super) fn open_workcell_child(&self, n: &str) -> io::Result<Self> {
        self.check()?;
        let n = name(OsStr::new(n))?;
        let f = open_at(self.fd(), &n, libc::O_RDONLY | libc::O_DIRECTORY)?;
        private_dir(&f)?;
        self.child(n, f)
    }
}
pub(super) struct PrivateDirectory(DirectoryBinding);
impl PrivateDirectory {
    pub(super) fn create(path: &Path) -> io::Result<Self> {
        let p = DirectoryBinding::open(path.parent().ok_or_else(invalid)?)?;
        let n = path
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(invalid)?;
        Ok(Self(p.create_workcell_child(n)?))
    }
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        let d = DirectoryBinding::open(path)?;
        private_dir(d.guards.last().expect("root"))?;
        Ok(Self(d))
    }
    pub(super) fn path(&self) -> &Path {
        self.0.path()
    }
    pub(super) fn create_file(&self, n: &str) -> io::Result<File> {
        private_dir(self.0.guards.last().expect("root"))?;
        self.0.create_workcell_file(n)
    }
    pub(super) fn open_file(&self, n: &str) -> io::Result<File> {
        private_dir(self.0.guards.last().expect("root"))?;
        let f = self.0.open_source_file(n)?;
        regular(&f, true)?;
        Ok(f)
    }
    pub(super) fn lock_file(&self, n: &str) -> io::Result<File> {
        self.0.check()?;
        let f = match self.create_file(n) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                open_at(self.0.fd(), &name(OsStr::new(n))?, libc::O_RDWR)?
            }
            Err(e) => return Err(e),
        };
        regular(&f, true)?;
        // SAFETY: flock acts on the live owned file descriptor without pointers.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(f)
    }
    pub(super) fn replace_file(&self, n: &str, bytes: &[u8]) -> io::Result<()> {
        self.0.check()?;
        let target = name(OsStr::new(n))?;
        match self.open_file(n) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stage = format!(
            ".private-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let mut f = self.create_file(&stage)?;
        let stage = name(OsStr::new(&stage))?;
        let result = (|| {
            f.write_all(bytes)?;
            f.sync_all()?;
            self.0.check()?;
            // SAFETY: both names are single components relative to the retained directory.
            if unsafe { libc::renameat(self.0.fd(), stage.as_ptr(), self.0.fd(), target.as_ptr()) }
                != 0
            {
                return Err(io::Error::last_os_error());
            }
            self.0.guards.last().expect("root").sync_all()
        })();
        if result.is_err() {
            // SAFETY: only the exclusive stage name in the retained directory is removed.
            unsafe { libc::unlinkat(self.0.fd(), stage.as_ptr(), 0) };
        }
        result
    }
}
pub(super) fn create_private_file(path: &Path) -> io::Result<File> {
    let p = DirectoryBinding::open(path.parent().ok_or_else(invalid)?)?;
    p.create_workcell_file(
        path.file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(invalid)?,
    )
}
pub(super) fn verify_private_file(file: &File) -> io::Result<()> {
    regular(file, true)
}

pub(super) fn publish_owned_file(source: &Path, target: &Path) -> io::Result<()> {
    publish_file(source, target, true)
}
pub(super) fn publish_file_no_replace(source: &Path, target: &Path) -> io::Result<()> {
    publish_file(source, target, false)
}
fn publish_file(source: &Path, target: &Path, private: bool) -> io::Result<()> {
    let src = DirectoryBinding::open(source.parent().ok_or_else(invalid)?)?;
    let dst = DirectoryBinding::open(target.parent().ok_or_else(invalid)?)?;
    let source_name = name(source.file_name().ok_or_else(invalid)?)?;
    let target_name = name(target.file_name().ok_or_else(invalid)?)?;
    let file = open_at(src.fd(), &source_name, libc::O_RDONLY)?;
    regular(&file, private)?;
    src.check()?;
    dst.check()?;
    // SAFETY: retained directory descriptors and validated single-component names;
    // RENAME_NOREPLACE atomically refuses an existing destination without hardlinks.
    if unsafe {
        libc::renameat2(
            src.fd(),
            source_name.as_ptr(),
            dst.fd(),
            target_name.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    dst.guards.last().expect("root").sync_all()
}

pub(super) fn unlock_file(file: &File) {
    // SAFETY: caller retains the owned file throughout the unlock operation.
    unsafe {
        libc::flock(file.as_raw_fd(), libc::LOCK_UN);
    }
}
