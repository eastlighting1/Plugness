//! Optional Linux backend. Never installed/discovered from an Agent-controlled
//! PATH. Requires an operator-pinned bubblewrap and user/network namespaces.
//! https://github.com/containers/bubblewrap/blob/main/bubblewrap.c
use super::{ContainedChild, DirectoryBinding, Sandbox};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};
pub struct Bubblewrap {
    binary: PathBuf,
    expected:String,
    _binary_guard: File,
    _parent: DirectoryBinding,
    root: DirectoryBinding,
    writable: Vec<DirectoryBinding>,
}
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
impl Bubblewrap {
    /// No egress mode is offered: isolated network only. `writable` is exactly
    /// the already-pinned fence.paths, empty for read_only, ["."] for workcell.
    pub fn new(
        binary: &Path,
        expected: &plugness_types::Sha256,
        workcell: &Path,
        writable: &[plugness_types::ProjectPath],
    ) -> io::Result<Self> {
        if !cfg!(target_os = "linux") {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "bubblewrap requires Linux",
            ));
        }
        let parent = DirectoryBinding::open(
            binary
                .parent()
                .ok_or_else(|| invalid("invalid bwrap executable"))?,
        )?;
        let mut file = parent.open_source_file(
            binary
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| invalid("invalid bwrap name"))?,
        )?;
        let mut digest = Sha256::new();
        let mut bytes = [0u8; 65536];
        let mut total = 0usize;
        loop {
            let n = file.read(&mut bytes)?;
            if n == 0 {
                break;
            }
            total += n;
            if total > 64 * 1024 * 1024 {
                return Err(invalid("bwrap too large"));
            }
            digest.update(&bytes[..n]);
        }
        if format!("{:x}", digest.finalize()) != expected.as_str() {
            return Err(invalid("bwrap hash mismatch"));
        }
        let root = DirectoryBinding::open(workcell)?;
        let mut roots = Vec::new();
        for path in writable {
            let writable_path = if path.as_str() == "." { root.path().to_owned() }
                else { root.path().join(path.as_str()) };
            let child = DirectoryBinding::open(&writable_path)?;
            if !plugness_platform::path_within(child.path(), root.path())? {
                return Err(invalid("writable root escaped"));
            }
            roots.push(child);
        }
        Ok(Self {
            binary: binary.to_path_buf(),
            expected:expected.as_str().to_owned(),
            _binary_guard: file,
            _parent: parent,
            root,
            writable: roots,
        })
    }

}
impl Sandbox for Bubblewrap {
    fn spawn(
        &mut self,
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
    ) -> io::Result<ContainedChild> {
        #[cfg(target_os="linux")]{
            let writable=self.writable.iter().map(|p|p.path().to_owned()).collect::<Vec<_>>();
            let context=plugness_platform::bubblewrap::Context::new(&self.binary,&self.expected,self.root.path(),&writable,program)?;
            ContainedChild::spawn_bubblewrap(args,cwd,env,context)
        }
        #[cfg(not(target_os="linux"))]{let _=(program,args,cwd,env);Err(io::Error::new(io::ErrorKind::Unsupported,"bubblewrap requires Linux"))}
    }
    fn command_exit(&self, code: i32) -> Result<i32, &'static str> {
        // bubblewrap reserves 1 for setup failure. Until a separate trusted status
        // pipe is available, exit 1 is conservatively error, even when ok_exit=[1].
        // This backend must not advertise complete exit-1 fail/error distinction.
        if code == 1 || code >= 128 {
            Err("sandbox_setup_or_ambiguous_exit")
        } else {
            Ok(code)
        }
    }
}
