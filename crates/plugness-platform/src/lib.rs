//! Narrow native file-security boundary. These APIs do not authenticate callers
//! or authorize parent paths. Callers must independently trust and pin parents.
use std::{fs::File, io, path::Path};

/// Pins an existing ordinary directory and its ancestry without asserting or
/// changing private ACLs in open(). Reparse points are rejected, not followed.
/// Explicit Workcell child APIs create/verify their separate protected ACL.
/// No inventory completeness or arbitrary child-path confinement is claimed.
/// Windows sharing blocks new compatible ancestor rename/delete opens while held;
/// same-SID/admin and pre-existing privileged handles remain outside this boundary.
/// Linux pins no-follow ancestry descriptors and rechecks inode identity before
/// access; it does not prevent same-UID processes from renaming or writing files.
pub struct DirectoryBinding {
    #[cfg(any(windows, target_os = "linux"))]
    inner: native_files::DirectoryBinding,
    #[cfg(not(any(windows, target_os = "linux")))]
    _private: (),
}
impl DirectoryBinding {
    /// Opens one ordinary source file read-only without following reparse points.
    /// Rejects directories, non-disk files and multiple hardlinks. The returned
    /// handle excludes new write/delete opens; existing privileged handles and
    /// memory mappings are not revoked. No source ACL authorization is asserted.
    pub fn open_source_file(&self, name: &str) -> io::Result<File> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.inner.open_source_file(name)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = name;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "source files unsupported",
            ))
        }
    }
    /// Creates one exclusive file with protected current-user + SYSTEM ACL and
    /// verifies the same handle before returning it. Never truncates or repairs
    /// an existing entry. A failure after creation may leave an empty file.
    pub fn create_workcell_file(&self, name: &str) -> io::Result<File> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.inner.create_workcell_file(name)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = name;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "workcell files unsupported",
            ))
        }
    }
    /// Creates one new workcell directory with protected current-user + SYSTEM
    /// inheritable full-control ACL, then verifies it on a retained handle.
    /// Never overwrites or repairs existing entries. If post-create binding or
    /// verification fails, the empty directory may remain; no unproven path is
    /// deleted. This is not copy/worktree setup or authorization to resume a task.
    pub fn create_workcell_child(&self, name: &str) -> io::Result<Self> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            Ok(Self {
                inner: self.inner.create_workcell_child(name)?,
            })
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = name;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "workcell directories unsupported",
            ))
        }
    }
    /// Pins one ordinary source child directory without asserting private ACLs or
    /// mode 0700. Rejects symlinks/reparse points; retains the full ancestry.
    pub fn open_source_directory(&self, name: &str) -> io::Result<Self> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            Ok(Self {
                inner: self.inner.open_source_directory(name)?,
            })
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = name;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "source directories unsupported",
            ))
        }
    }
    /// Opens an existing child only if owner and protected workcell DACL match.
    /// This checks filesystem protection, not stored task/mode/base-commit identity.
    pub fn open_workcell_child(&self, name: &str) -> io::Result<Self> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            Ok(Self {
                inner: self.inner.open_workcell_child(name)?,
            })
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = name;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "workcell directories unsupported",
            ))
        }
    }
    pub fn open(path: &Path) -> io::Result<Self> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            Ok(Self {
                inner: native_files::DirectoryBinding::open(path)?,
            })
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = path;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "directory binding unsupported",
            ))
        }
    }
    /// Canonical native path (verbatim drive path on Windows), valid while this
    /// binding keeps its handles alive on Windows. Linux paths may become stale on
    /// rename; descriptor-relative methods detect changed ancestry before access.
    pub fn path(&self) -> &Path {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.inner.path()
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            unreachable!("unsupported platform has no directory binding constructor")
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_console;
#[cfg(windows)]
pub use windows_console::ConsoleShutdown;
#[cfg(not(any(windows, target_os = "linux")))]
pub struct ConsoleShutdown {
    _private: (),
}
#[cfg(not(any(windows, target_os = "linux")))]
impl ConsoleShutdown {
    pub fn install() -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "console stop unsupported",
        ))
    }
    pub fn flag(&self) -> &std::sync::atomic::AtomicBool {
        unreachable!("unsupported platform has no console guard constructor")
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod linux;
#[cfg(target_os = "linux")]
use linux as native_files;
#[cfg(windows)]
use windows as native_files;

/// Restrict one existing, current-user-owned non-link state object. This never
/// changes ancestors or arbitrary project paths; caller supplies an authorized path.
#[allow(unsafe_code)]
pub fn restrict_owned_path(path: &Path, directory: bool) -> io::Result<()> {
    #[cfg(windows)]
    {
        windows::restrict_owned_path(path, directory)
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
            .open(path)?;
        let meta = file.metadata()?;
        // SAFETY: geteuid has no pointers and returns the caller's effective UID.
        let owner = unsafe { libc::geteuid() };
        if meta.uid() != owner
            || meta.is_dir() != directory
            || (!directory && (!meta.is_file() || meta.nlink() != 1))
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "state ownership or shape differs",
            ));
        }
        file.set_permissions(std::fs::Permissions::from_mode(if directory {
            0o700
        } else {
            0o600
        }))?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (path, directory);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "state permissions unsupported",
        ))
    }
}

/// Restrict an existing SQLite DB/sidecar without releasing this process's
/// POSIX record locks. Ordinary open+close is unsafe while SQLite owns the inode.
#[allow(unsafe_code)]
pub fn restrict_owned_sqlite_file(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        use std::os::{
            fd::AsRawFd,
            unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        };
        let handle = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(path)?;
        let meta = handle.metadata()?;
        // SAFETY: geteuid takes no pointers. O_PATH close does not remove POSIX locks.
        if meta.uid() != unsafe { libc::geteuid() } || !meta.is_file() || meta.nlink() != 1 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "state ownership or shape differs",
            ));
        }
        // chmod follows our still-owned descriptor, not a replaceable source path.
        // It does not open/close another ordinary descriptor for the SQLite inode.
        std::fs::set_permissions(
            format!("/proc/self/fd/{}", handle.as_raw_fd()),
            std::fs::Permissions::from_mode(0o600),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        restrict_owned_path(path, false)
    }
}

/// Create exactly one private directory, failing if the target already exists.
pub fn create_owned_directory(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        windows::create_owned_directory(path)
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(path)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "private directory unsupported",
        ))
    }
}
/// Exclusive private file creation for authorized core state paths.
pub fn create_owned_file(path: &Path) -> io::Result<std::fs::File> {
    #[cfg(windows)]
    {
        windows::create_owned_file(path)
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .read(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
            .open(path)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "private file unsupported",
        ))
    }
}
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_pipe;
#[cfg(windows)]
pub use windows_pipe::{LocalPipe, LocalPipeListener, MAX_IO_BYTES};
#[cfg(not(any(windows, target_os = "linux")))]
mod unsupported_pipe {
    use std::{
        io,
        time::{Duration, Instant},
    };
    pub const MAX_IO_BYTES: usize = 64 * 1024;
    fn error() -> io::Error {
        io::Error::new(io::ErrorKind::Unsupported, "local pipes unsupported")
    }
    pub struct LocalPipeListener;
    impl LocalPipeListener {
        pub fn bind(_: &str) -> io::Result<Self> {
            Err(error())
        }
        pub fn accept(&mut self, _: Duration) -> io::Result<LocalPipe> {
            Err(error())
        }
    }
    pub struct LocalPipe {
        _private: (),
    }
    impl LocalPipe {
        pub fn server_process_id(&self)->io::Result<u32>{Err(error())}
        pub fn accepted_at(&self) -> Instant {
            unreachable!("unsupported platform has no pipe constructor")
        }
        pub fn read(&mut self, _: usize, _: Duration) -> io::Result<Vec<u8>> {
            Err(error())
        }
        pub fn poll_read(&mut self, _: usize, _: Duration) -> io::Result<Option<Vec<u8>>> {
            Err(error())
        }
        pub fn write(&mut self, _: &[u8], _: Duration) -> io::Result<usize> {
            Err(error())
        }
        pub fn is_closed(&self) -> bool {
            true
        }
        pub fn close(&mut self) {}
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
pub use unsupported_pipe::{LocalPipe, LocalPipeListener, MAX_IO_BYTES};

/// Windows ordinal case-insensitive comparison of names, without filesystem I/O.
/// Non-Windows implementations are currently unsupported.
pub fn compare_names_ordinal(a: &str, b: &str) -> io::Result<std::cmp::Ordering> {
    #[cfg(windows)]
    {
        windows::compare_names_ordinal(a, b)
    }
    #[cfg(not(windows))]
    {
        let _ = (a, b);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "ordinal comparison unsupported",
        ))
    }
}

/// Text that a console program wrote to a pipe. Old programs use the code page
/// of the system, new ones UTF-8, and both can appear in one output.
#[allow(unsafe_code)]
pub fn console_text(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        if let Ok(line) = std::str::from_utf8(line) {
            text.push_str(line);
            continue;
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::Globalization::{CP_OEMCP, MultiByteToWideChar};
            if let Ok(length) = i32::try_from(line.len()) {
                let mut wide = vec![0u16; line.len()];
                // SAFETY: both buffers live through the call and have the stated
                // lengths; a code page never needs more units than bytes.
                let used = unsafe {
                    MultiByteToWideChar(CP_OEMCP, 0, line.as_ptr(), length, wide.as_mut_ptr(), length)
                };
                if used > 0 {
                    text.push_str(&String::from_utf16_lossy(&wide[..used as usize]));
                    continue;
                }
            }
        }
        text.push_str(&String::from_utf8_lossy(line));
    }
    text
}
/// Component-boundary containment using Linux case-sensitive native components or Windows ordinal case-insensitive
/// comparison. Both inputs must already be filesystem-canonicalized by the
/// caller. This pure comparison neither opens paths nor protects against races.
pub fn path_within(candidate: &Path, root: &Path) -> io::Result<bool> {
    #[cfg(windows)]
    {
        windows::path_within(candidate, root)
    }
    #[cfg(target_os = "linux")]
    {
        use std::path::Component;
        for path in [candidate, root] {
            if !path.is_absolute()
                || path
                    .components()
                    .any(|c| !matches!(c, Component::RootDir | Component::Normal(_)))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "canonical absolute path required",
                ));
            }
        }
        Ok(candidate.starts_with(root))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (candidate, root);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "path comparison unsupported",
        ))
    }
}

/// Protected directory with retained root-to-directory no-reparse handles.
/// Windows prevents path replacement through ordinary compatible opens while retained.
/// On Windows ancestors deny write/delete sharing; the verified final directory
/// permits write sharing for rename operations but continues to deny deletion.
/// Linux retains descriptors and rechecks ancestry inode identities before access;
/// it cannot prevent same-UID rename or modification of a bound path.
/// Does not authorize location, exclude Workcells, revoke existing handles, or
/// isolate administrators/same-SID processes. No Debug or raw-handle extraction.
pub struct PrivateDirectory {
    #[cfg(any(windows, target_os = "linux"))]
    inner: native_files::PrivateDirectory,
}
impl PrivateDirectory {
    /// Creates only the final directory, with protected current-SID permissions.
    pub fn create(path: &Path) -> io::Result<Self> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            Ok(Self {
                inner: native_files::PrivateDirectory::create(path)?,
            })
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = path;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "private directories unsupported",
            ))
        }
    }
    /// Opens an existing directory only after checking its owner and DACL.
    pub fn open(path: &Path) -> io::Result<Self> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            Ok(Self {
                inner: native_files::PrivateDirectory::open(path)?,
            })
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = path;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "private directories unsupported",
            ))
        }
    }
    pub fn path(&self) -> &Path {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.inner.path()
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            unreachable!("unsupported platform has no directory constructor")
        }
    }
    /// Creates one new child without overwriting, verifying it before return.
    pub fn create_file(&self, name: &str) -> io::Result<File> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.inner.create_file(name)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = name;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "private files unsupported",
            ))
        }
    }
    /// Acquire a persistent private lock file using Windows exclusive sharing or Linux flock.
    /// Keep the returned guard alive for the lock lifetime. Existing content is
    /// preserved; closing releases the lock without deleting the file. There is
    /// no PID-based stale-lock inference. Contention returns WouldBlock.
    pub fn lock_file(&self, name: &str) -> io::Result<PrivateLock> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.inner.lock_file(name).map(PrivateLock)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = name;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "private locks unsupported",
            ))
        }
    }
    /// Publish bytes through a verified private stage, synced before atomic
    /// rename. Existing targets must pass private-file verification. Does not
    /// promise power-loss durability or isolate same-SID/admin target races.
    /// On failure owned stage deletion is relative to a retained handle/directory descriptor.
    pub fn replace_file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.inner.replace_file(name, bytes)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = (name, bytes);
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "private replacement unsupported",
            ))
        }
    }
    /// Opens one verified child read-only; Windows additionally excludes write/delete sharing.
    pub fn open_file(&self, name: &str) -> io::Result<File> {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.inner.open_file(name)
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = name;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "private files unsupported",
            ))
        }
    }
}

/// Create a new exclusive file with current-user-only protected permissions,
/// verified before returning its writable handle. Never overwrites an entry.
/// Accepts only absolute local drive paths, excluding device/UNC namespaces,
/// alternate streams, dot components and reserved DOS names.
/// Security precondition: caller authorizes and protects the parent path.
pub fn create_private_file(path: &Path) -> io::Result<File> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        native_files::create_private_file(path)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "private files unsupported",
        ))
    }
}

/// Verify owner, protected DACL and single-link non-reparse disk file on this handle.
/// Does not certify ancestry, content, exclusivity or protection from same-SID
/// processes. No security decision should depend only on a prior path check.
pub fn verify_private_file(file: &File) -> io::Result<()> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        native_files::verify_private_file(file)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = file;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "private files unsupported",
        ))
    }
}

// Narrow process-creation/termination boundary; callers still verify binaries.
#[allow(unsafe_code)]
mod process_tree;
pub use process_tree::{ContainedChild,Containment,SpawnAlone};
/// Atomically publishes a closed staged file without replacing an existing name.
pub fn publish_owned_file(source: &Path, target: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        windows::publish_owned_file(source, target)
    }
    #[cfg(target_os = "linux")]
    {
        linux::publish_owned_file(source, target)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        std::fs::hard_link(source, target)
    }
}

/// Atomically moves a closed ordinary staged file without replacing a target.
/// Unlike `publish_owned_file`, this does not assert private-file permissions.
/// Callers authorize both paths and stage within the destination directory;
/// unsupported native no-replace renames fail without copying final bytes.
pub fn publish_file_no_replace(source: &Path, target: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        windows::publish_owned_file(source, target)
    }
    #[cfg(target_os = "linux")]
    {
        linux::publish_file_no_replace(source, target)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (source, target);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "atomic no-replace publication unsupported",
        ))
    }
}

#[cfg(target_os = "linux")]
mod linux_pipe;
#[cfg(target_os = "linux")]
pub use linux_pipe::{LocalPipe, LocalPipeListener, MAX_IO_BYTES};

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod linux_console;
#[cfg(target_os = "linux")]
pub use linux_console::ConsoleShutdown;

/// Owns a private advisory lock; unlocks before closing on Linux so transient
/// fork-inherited descriptors cannot extend the caller's lock lifetime.
#[derive(Debug)]
pub struct PrivateLock(File);
impl std::ops::Deref for PrivateLock {
    type Target = File;
    fn deref(&self) -> &File {
        &self.0
    }
}
impl std::ops::DerefMut for PrivateLock {
    fn deref_mut(&mut self) -> &mut File {
        &mut self.0
    }
}
impl Drop for PrivateLock {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        {
            linux::unlock_file(&self.0);
        }
    }
}

/// Durable native child ownership, separate from advisory PID observation.
#[allow(unsafe_code)]
pub mod process_identity;

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod app_container;

#[cfg(target_os = "linux")]
pub mod bubblewrap;
