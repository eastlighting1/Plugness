//! Current-user Unix-domain IPC. The private parent prevents a creation-mode window.
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::{
        fs::{MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    time::{Duration, Instant},
};
pub const MAX_IO_BYTES: usize = 64 * 1024;
pub struct LocalPipeListener {
    listener: UnixListener,
    path: PathBuf,
    device: u64,
    inode: u64,
    _parent: crate::PrivateDirectory,
}
impl LocalPipeListener {
    pub fn bind(name: &str) -> io::Result<Self> {
        let path = PathBuf::from(name);
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "absolute socket required",
            ));
        }
        let parent = crate::PrivateDirectory::open(
            path.parent()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "socket parent"))?,
        )?;
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let m = fs::symlink_metadata(&path)?;
        Ok(Self {
            listener,
            path,
            device: m.dev(),
            inode: m.ino(),
            _parent: parent,
        })
    }
    pub fn accept(&mut self, timeout: Duration) -> io::Result<LocalPipe> {
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "timeout"))?;
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    return Ok(LocalPipe {
                        stream: Some(stream),
                        accepted: Instant::now(),
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "accept timeout"));
                    }
                    std::thread::sleep(
                        Duration::from_millis(2)
                            .min(deadline.saturating_duration_since(Instant::now())),
                    );
                }
                Err(e) => return Err(e),
            }
        }
    }
}
impl Drop for LocalPipeListener {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.dev() == self.device && m.ino() == self.inode)
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}
pub struct LocalPipe {
    stream: Option<UnixStream>,
    accepted: Instant,
}
impl LocalPipe {
    #[allow(unsafe_code)]
    pub fn server_process_id(&self)->io::Result<u32>{
        use std::os::fd::AsRawFd;
        let stream=self.stream.as_ref().ok_or_else(||io::Error::new(io::ErrorKind::BrokenPipe,"pipe closed"))?;
        // SAFETY: ucred is a C POD initialized before the OS fills it.
        let mut credentials:libc::ucred=unsafe{std::mem::zeroed()};
        let mut length=std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: retained connected socket and correctly sized output buffer.
        if unsafe{libc::getsockopt(stream.as_raw_fd(),libc::SOL_SOCKET,libc::SO_PEERCRED,(&mut credentials as *mut libc::ucred).cast(),&mut length)}!=0{return Err(io::Error::last_os_error())}
        if length as usize!=std::mem::size_of::<libc::ucred>()||credentials.pid<=0{return Err(io::Error::other("pipe peer unavailable"))}
        Ok(credentials.pid as u32)
    }
    #[allow(unsafe_code)]
    pub fn connect(endpoint: &str, timeout: Duration) -> io::Result<Self> {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        use std::os::unix::ffi::OsStrExt;
        let path = PathBuf::from(endpoint);
        if !path.is_absolute() || timeout.is_zero() || timeout > Duration::from_secs(60) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "connect bounds",
            ));
        }
        let _parent = crate::PrivateDirectory::open(
            path.parent()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "socket parent"))?,
        )?;
        let metadata = fs::symlink_metadata(&path)?;
        use std::os::unix::fs::FileTypeExt;
        if !metadata.file_type().is_socket() || metadata.mode() & 0o077 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "private socket required",
            ));
        }
        // SAFETY: socket creates a fresh nonblocking close-on-exec descriptor.
        let raw = unsafe {
            libc::socket(
                libc::AF_UNIX,
                libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                0,
            )
        };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful socket transfers unique ownership once.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        // SAFETY: zero is a valid initial sockaddr_un representation.
        let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
        address.sun_family = libc::AF_UNIX as _;
        let bytes = path.as_os_str().as_bytes();
        if bytes.len() >= address.sun_path.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "socket path too long",
            ));
        }
        for (out, byte) in address.sun_path.iter_mut().zip(bytes) {
            *out = *byte as _;
        }
        let deadline = Instant::now() + timeout;
        loop {
            // SAFETY: descriptor and fully initialized address remain live for
            // this bounded nonblocking syscall; supplied length matches storage.
            let result = unsafe {
                libc::connect(
                    fd.as_raw_fd(),
                    (&address as *const libc::sockaddr_un).cast(),
                    std::mem::size_of_val(&address) as _,
                )
            };
            if result == 0 {
                break;
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::EISCONN) {
                break;
            }
            if !matches!(
                error.raw_os_error(),
                Some(libc::EAGAIN | libc::EINPROGRESS | libc::EALREADY)
            ) {
                return Err(error);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "connect timeout"));
            }
            std::thread::sleep(
                Duration::from_millis(2).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
        let stream = UnixStream::from(fd);
        stream.set_nonblocking(false)?;
        Ok(Self {
            stream: Some(stream),
            accepted: Instant::now(),
        })
    }
    pub fn accepted_at(&self) -> Instant {
        self.accepted
    }
    pub fn is_closed(&self) -> bool {
        self.stream.is_none()
    }
    pub fn close(&mut self) {
        self.stream = None;
    }
    pub fn read(&mut self, max: usize, timeout: Duration) -> io::Result<Vec<u8>> {
        self.poll_read(max, timeout)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "read timeout"))
    }
    pub fn poll_read(&mut self, max: usize, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        if max == 0 || max > MAX_IO_BYTES || timeout.is_zero() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "read bounds"));
        }
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "closed"))?;
        stream.set_read_timeout(Some(timeout))?;
        let mut b = vec![0; max];
        match stream.read(&mut b) {
            Ok(n) => {
                b.truncate(n);
                Ok(Some(b))
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
    pub fn write(&mut self, bytes: &[u8], timeout: Duration) -> io::Result<usize> {
        if bytes.len() > MAX_IO_BYTES || timeout.is_zero() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "write bounds"));
        }
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "closed"))?;
        stream.set_write_timeout(Some(timeout))?;
        stream.write(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_socket_roundtrip_deadline_and_inode_owned_cleanup() {
        let root = std::env::temp_dir().join(format!("plugness-unix-pipe-{}", std::process::id()));
        let private = crate::PrivateDirectory::create(&root).unwrap();
        let socket = root.join("ipc.sock");
        let mut listener = LocalPipeListener::bind(socket.to_str().unwrap()).unwrap();
        assert_eq!(
            fs::metadata(&socket).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(LocalPipeListener::bind(socket.to_str().unwrap()).is_err());
        assert!(listener.accept(Duration::from_millis(2)).is_err());
        let mut client = UnixStream::connect(&socket).unwrap();
        let mut server = listener.accept(Duration::from_secs(1)).unwrap();
        client.write_all(b"request\n").unwrap();
        assert_eq!(
            server.read(128, Duration::from_secs(1)).unwrap(),
            b"request\n"
        );
        assert!(
            server
                .poll_read(128, Duration::from_millis(2))
                .unwrap()
                .is_none()
        );
        server.write(b"response\n", Duration::from_secs(1)).unwrap();
        let mut bytes = [0; 9];
        client.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"response\n");
        drop(client);
        drop(server);
        drop(listener);
        assert!(!socket.exists());
        drop(private);
        fs::remove_dir(root).unwrap();
    }
}
