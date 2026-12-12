//! Native byte-pipe boundary. Pending I/O storage belongs solely to its worker.
//! Cancellation is a request, never evidence that OVERLAPPED may be freed.
use std::{
    fs::File,
    io,
    mem::size_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ,
        GENERIC_WRITE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    Security::SECURITY_ATTRIBUTES,
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
        PIPE_ACCESS_DUPLEX, READ_CONTROL, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
        WriteFile,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
            PIPE_WAIT,
        },
        Threading::{CreateEventW, WaitForSingleObject},
    },
};

pub const MAX_IO_BYTES: usize = 64 * 1024;
// Sixteen active daemon sessions plus one bounded accept worker.
const MAX_WORKERS: usize = 17;
static WORKERS: AtomicUsize = AtomicUsize::new(0);
struct Permit;
impl Permit {
    fn acquire() -> io::Result<Self> {
        WORKERS
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_WORKERS).then_some(n + 1)
            })
            .map(|_| Self)
            .map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "pipe operation capacity"))
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        WORKERS.fetch_sub(1, Ordering::AcqRel);
    }
}
fn timeout() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "pipe deadline")
}
fn closed() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "pipe closed")
}
fn name(value: &str) -> io::Result<Vec<u16>> {
    let suffix = value
        .strip_prefix(r"\\.\pipe\plugness-")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid pipe name"))?;
    if suffix.len() != 16
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid pipe name",
        ));
    }
    Ok(value.encode_utf16().chain(Some(0)).collect())
}
fn instance(name: &[u16], first: bool) -> io::Result<Arc<File>> {
    let sd = super::windows::descriptor()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    };
    // SAFETY: terminated whitelist-validated name and live security descriptor.
    // New instances are overlapped byte pipes and reject remote clients.
    let raw = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX
                | FILE_FLAG_OVERLAPPED
                | if first {
                    FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    0
                },
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            255,
            MAX_IO_BYTES as u32,
            MAX_IO_BYTES as u32,
            0,
            &attributes,
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful creation transfers unique server-handle ownership once.
    let file = unsafe { File::from_raw_handle(raw) };
    super::windows::verify_acl(&file)?;
    Ok(Arc::new(file))
}
#[derive(Clone, Copy)]
enum Kind {
    Connect,
    Read,
    Write,
}
struct Completed {
    bytes: Vec<u8>,
    count: usize,
    completed_at: Instant,
}
struct Pending {
    receiver: Receiver<io::Result<Completed>>,
    cancelled: Arc<AtomicBool>,
}
impl Pending {
    fn wait(&self, duration: Duration) -> io::Result<Completed> {
        self.receiver.recv_timeout(duration).map_err(|e| match e {
            RecvTimeoutError::Timeout => timeout(),
            RecvTimeoutError::Disconnected => closed(),
        })?
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        // The worker observes cancellation within its bounded wait slice and
        // cancels its own OVERLAPPED operation. Handle-wide cancellation here
        // would also cancel an independent read when a write completes.
    }
}
/// Lives and is dropped only on the worker thread, including panic unwinding.
struct Operation {
    handle: Arc<File>,
    event: OwnedHandle,
    overlapped: Box<OVERLAPPED>,
    bytes: Vec<u8>,
    pending: bool,
}
impl Operation {
    fn new(handle: Arc<File>, bytes: Vec<u8>) -> io::Result<Self> {
        // SAFETY: null attributes/name request an unnamed non-inherited manual
        // reset event. No caller-provided pointers or strings are involved.
        let raw = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful event creation transfers unique handle once.
        let event = unsafe { OwnedHandle::from_raw_handle(raw) };
        let overlapped = Box::new(OVERLAPPED {
            hEvent: event.as_raw_handle(),
            ..Default::default()
        });
        Ok(Self {
            handle,
            event,
            overlapped,
            bytes,
            pending: false,
        })
    }
    fn completed(&mut self, wait: bool) -> io::Result<usize> {
        let mut count = 0;
        // SAFETY: operation owns live pipe, stable OVERLAPPED and output count.
        // This call cannot outlive its synchronous count pointer.
        let ok = unsafe {
            GetOverlappedResult(
                self.handle.as_raw_handle(),
                &*self.overlapped,
                &mut count,
                i32::from(wait),
            )
        };
        if ok != 0 {
            self.pending = false;
            return Ok(count as usize);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_IO_INCOMPLETE as i32) {
            self.pending = false;
        }
        Err(error)
    }
    fn run(
        &mut self,
        kind: Kind,
        cancelled: &AtomicBool,
        deadline: Option<Instant>,
    ) -> io::Result<usize> {
        if cancelled.load(Ordering::Acquire) {
            return Err(closed());
        }
        // Arm cleanup before issuing I/O. No panic-capable operation occurs
        // between arming and the native call. Stack byte-count pointers are null.
        self.pending = true;
        // SAFETY: stable Box/Vec storage and manual-reset event remain owned by
        // this operation until completion, even on cancellation or unwinding.
        let ok = unsafe {
            match kind {
                Kind::Connect => {
                    ConnectNamedPipe(self.handle.as_raw_handle(), &mut *self.overlapped)
                }
                Kind::Read => ReadFile(
                    self.handle.as_raw_handle(),
                    self.bytes.as_mut_ptr(),
                    self.bytes.len() as u32,
                    ptr::null_mut(),
                    &mut *self.overlapped,
                ),
                Kind::Write => WriteFile(
                    self.handle.as_raw_handle(),
                    self.bytes.as_ptr(),
                    self.bytes.len() as u32,
                    ptr::null_mut(),
                    &mut *self.overlapped,
                ),
            }
        };
        if ok == 0 {
            let error = io::Error::last_os_error();
            if matches!(kind, Kind::Connect)
                && error.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32)
            {
                self.pending = false;
                return Ok(0);
            }
            if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                self.pending = false;
                return Err(error);
            }
        }
        loop {
            // Checking after issue closes the Drop-before-native-issue race.
            if cancelled.load(Ordering::Acquire) || deadline.is_some_and(|d| Instant::now() >= d) {
                return Err(timeout());
            }
            // SAFETY: event is owned here and stays open throughout wait/drain.
            match unsafe { WaitForSingleObject(self.event.as_raw_handle(), 10) } {
                WAIT_OBJECT_0 => match self.completed(false) {
                    Err(e) if e.raw_os_error() == Some(ERROR_IO_INCOMPLETE as i32) => continue,
                    result => return result,
                },
                WAIT_TIMEOUT => (),
                _ => return Err(io::Error::last_os_error()),
            }
        }
    }
}
impl Drop for Operation {
    fn drop(&mut self) {
        if self.pending {
            // SAFETY: every native I/O object is still alive. Cancellation does
            // not imply completion; drain below may block this worker indefinitely.
            unsafe {
                CancelIoEx(self.handle.as_raw_handle(), &*self.overlapped);
            }
            while self.pending {
                let _ = self.completed(true);
            }
        }
    }
}
fn start(
    handle: Arc<File>,
    kind: Kind,
    bytes: Vec<u8>,
    deadline: Option<Instant>,
    permit: Permit,
) -> io::Result<Pending> {
    let cancelled = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancelled.clone();
    let worker_handle = handle.clone();
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("plugness-pipe-io".into())
        .spawn(move || {
            let _permit = permit;
            let result = (|| {
                let mut operation = Operation::new(worker_handle, bytes)?;
                let transferred = operation.run(kind, &worker_cancel, deadline)?;
                let completed_at = Instant::now();
                // ConnectNamedPipe leaves the transfer-count output undefined;
                // only byte I/O uses it for buffer bounds or public results.
                let count = if matches!(kind, Kind::Connect) {
                    0
                } else {
                    transferred
                };
                if count > operation.bytes.len() {
                    return Err(io::Error::other("invalid pipe transfer count"));
                }
                let bytes = std::mem::take(&mut operation.bytes);
                Ok(Completed {
                    bytes,
                    count,
                    completed_at,
                })
            })();
            // Any error first drops/drains Operation before reporting. The caller's
            // independent deadline does not wait for this send or worker teardown.
            let _ = sender.send(result);
        })?;
    Ok(Pending {
        receiver,
        cancelled,
    })
}

/// No Debug: handles and I/O state are not application logging data.
pub struct LocalPipeListener {
    name: Vec<u16>,
    handle: Option<Arc<File>>,
    pending: Option<Pending>,
}
impl LocalPipeListener {
    pub fn bind(value: &str) -> io::Result<Self> {
        let name = name(value)?;
        let handle = instance(&name, true)?;
        Ok(Self {
            name,
            handle: Some(handle),
            pending: None,
        })
    }
    /// Timeout retains the same pending connection. Dropping cancels without
    /// joining; its worker keeps native allocations until completion is proven.
    pub fn accept(&mut self, duration: Duration) -> io::Result<LocalPipe> {
        let handle = self.handle.as_ref().ok_or_else(closed)?.clone();
        if self.pending.is_none() {
            self.pending = Some(start(
                handle.clone(),
                Kind::Connect,
                Vec::new(),
                None,
                Permit::acquire()?,
            )?);
        }
        let accepted_at = match self
            .pending
            .as_ref()
            .expect("pending connect")
            .wait(duration)
        {
            Err(error) if error.kind() == io::ErrorKind::TimedOut => return Err(error),
            Err(error) => {
                self.pending.take();
                self.handle.take();
                return Err(error);
            }
            Ok(completed) => completed.completed_at,
        };
        self.pending.take();
        // Keep connected handle anchored while creating the next instance so
        // another server cannot claim the name in a zero-instance gap.
        match instance(&self.name, false) {
            Ok(next) => self.handle = Some(next),
            Err(error) => {
                self.handle.take();
                return Err(error);
            }
        }
        Ok(LocalPipe {
            handle: Some(handle),
            accepted_at,
            pending_read: None,
        })
    }
}
pub struct LocalPipe {
    handle: Option<Arc<File>>,
    accepted_at: Instant,
    pending_read: Option<(usize, Pending)>,
}
impl LocalPipe {
    pub fn server_process_id(&self)->io::Result<u32>{
        let handle=self.handle.as_ref().ok_or_else(||io::Error::new(io::ErrorKind::BrokenPipe,"pipe closed"))?;
        let mut pid=0;
        // SAFETY: retained connected pipe handle and writable DWORD output.
        if unsafe{windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId(handle.as_raw_handle(),&mut pid)}==0{return Err(io::Error::last_os_error())}
        if pid==0{return Err(io::Error::other("pipe peer unavailable"))}Ok(pid)
    }
    /// Connect only to the local validated endpoint; no impersonation authority
    /// is delegated to the server, and its private ACL is verified before use.
    pub fn connect(endpoint: &str, timeout: Duration) -> io::Result<Self> {
        if timeout.is_zero() || timeout > Duration::from_secs(60) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "connect timeout",
            ));
        }
        let endpoint = name(endpoint)?;
        let deadline = Instant::now() + timeout;
        loop {
            // SAFETY: validated terminated local pipe name, no borrowed I/O
            // storage; successful open transfers ownership exactly once.
            let raw = unsafe {
                CreateFileW(
                    endpoint.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE | READ_CONTROL,
                    0,
                    ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    ptr::null_mut(),
                )
            };
            if raw != INVALID_HANDLE_VALUE {
                // SAFETY: the successful native handle is uniquely owned here.
                let file = unsafe { File::from_raw_handle(raw) };
                super::windows::verify_acl(&file)?;
                return Ok(Self {
                    handle: Some(Arc::new(file)),
                    accepted_at: Instant::now(),
                    pending_read: None,
                });
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_PIPE_BUSY as i32) {
                return Err(error);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "connect timeout"));
            }
            thread::sleep(
                Duration::from_millis(2).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }
    /// Worker-observed connection completion, not the later accept return time.
    /// Use this timestamp to start the protocol hello deadline.
    pub fn accepted_at(&self) -> Instant {
        self.accepted_at
    }
    pub fn is_closed(&self) -> bool {
        self.handle.is_none()
    }
    pub fn close(&mut self) {
        self.pending_read.take();
        self.handle.take();
    }
    /// Retains one native read across idle polls. Max must remain unchanged
    /// until completion. Timeout does not cancel, free buffers, or reissue I/O.
    pub fn poll_read(&mut self, max: usize, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        if !(1..=MAX_IO_BYTES).contains(&max)
            || self
                .pending_read
                .as_ref()
                .is_some_and(|(size, _)| *size != max)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid pipe read size",
            ));
        }
        let handle = self.handle.as_ref().ok_or_else(closed)?.clone();
        if self.pending_read.is_none() {
            let permit = Permit::acquire()?;
            match start(handle, Kind::Read, vec![0; max], None, permit) {
                Ok(pending) => self.pending_read = Some((max, pending)),
                Err(error) => {
                    self.close();
                    return Err(error);
                }
            }
        }
        match self
            .pending_read
            .as_ref()
            .expect("pending read")
            .1
            .wait(wait)
        {
            Err(error) if error.kind() == io::ErrorKind::TimedOut => Ok(None),
            Err(error) => {
                self.close();
                Err(error)
            }
            Ok(mut completed) => {
                self.pending_read.take();
                completed.bytes.truncate(completed.count);
                Ok(Some(completed.bytes))
            }
        }
    }
    fn require_no_pending_read(&self) -> io::Result<()> {
        if self.pending_read.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "pipe read pending",
            ));
        }
        Ok(())
    }
    fn call(
        &mut self,
        kind: Kind,
        bytes: Vec<u8>,
        duration: Duration,
        permit: Permit,
    ) -> io::Result<Completed> {
        let handle = self.handle.as_ref().ok_or_else(closed)?.clone();
        let deadline = Instant::now()
            .checked_add(duration)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid pipe deadline"))?;
        let pending = start(handle, kind, bytes, Some(deadline), permit)?;
        let result = pending.wait(deadline.saturating_duration_since(Instant::now()));
        if result.is_err() {
            self.close();
        }
        result
    }
    pub fn read(&mut self, max: usize, duration: Duration) -> io::Result<Vec<u8>> {
        self.require_no_pending_read()?;
        if !(1..=MAX_IO_BYTES).contains(&max) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid pipe read size",
            ));
        }
        let permit = Permit::acquire()?;
        let mut completed = self.call(Kind::Read, vec![0; max], duration, permit)?;
        completed.bytes.truncate(completed.count);
        Ok(completed.bytes)
    }
    pub fn write(&mut self, bytes: &[u8], duration: Duration) -> io::Result<usize> {
        // A read and write own distinct OVERLAPPED objects/buffers. Duplex
        // notifications must not cancel the retained idle read.
        if bytes.is_empty() || bytes.len() > MAX_IO_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid pipe write size",
            ));
        }
        let permit = Permit::acquire()?;
        self.call(Kind::Write, bytes.to_vec(), duration, permit)
            .map(|r| r.count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::OpenOptions,
        io::{Read, Write},
        os::windows::fs::OpenOptionsExt,
    };
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    fn unique() -> String {
        format!(
            r"\\.\pipe\plugness-{:08x}{:08x}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )
    }
    #[test]
    fn names_first_instance_and_nonfatal_accept_timeout() {
        assert!(LocalPipeListener::bind("invalid").is_err());
        let name = unique();
        let mut listener = LocalPipeListener::bind(&name).unwrap();
        assert!(LocalPipeListener::bind(&name).is_err());
        for _ in 0..2 {
            assert!(
                matches!(listener.accept(Duration::from_millis(5)),Err(e) if e.kind()==io::ErrorKind::TimedOut)
            );
        }
    }
    #[test]
    #[ignore = "requires unrestricted current-user named-pipe client access"]
    fn idle_polls_retain_one_read_and_close_without_joining() {
        let name = unique();
        let mut listener = LocalPipeListener::bind(&name).unwrap();
        let mut client = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&name)
            .unwrap();
        let mut server = listener.accept(Duration::from_secs(2)).unwrap();
        assert!(
            server
                .poll_read(32, Duration::from_millis(5))
                .unwrap()
                .is_none()
        );
        let cancellation = server.pending_read.as_ref().unwrap().1.cancelled.clone();
        for _ in 0..3 {
            assert!(
                server
                    .poll_read(32, Duration::from_millis(5))
                    .unwrap()
                    .is_none()
            );
            assert!(Arc::ptr_eq(
                &cancellation,
                &server.pending_read.as_ref().unwrap().1.cancelled
            ));
            assert!(!cancellation.load(Ordering::Acquire));
        }
        assert_eq!(
            server.poll_read(16, Duration::ZERO).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(
            server.read(32, Duration::ZERO).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(server.write(b"event", Duration::from_secs(2)).unwrap(), 5);
        let mut event = [0; 5];
        client.read_exact(&mut event).unwrap();
        assert_eq!(&event, b"event");
        assert!(Arc::ptr_eq(
            &cancellation,
            &server.pending_read.as_ref().unwrap().1.cancelled
        ));
        client.write_all(b"after idle").unwrap();
        assert_eq!(
            server
                .poll_read(32, Duration::from_secs(2))
                .unwrap()
                .unwrap(),
            b"after idle"
        );
        assert!(server.pending_read.is_none());
        assert_eq!(server.write(b"ok", Duration::from_secs(2)).unwrap(), 2);
        let mut reply = [0; 2];
        client.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"ok");
        assert!(
            server
                .poll_read(32, Duration::from_millis(5))
                .unwrap()
                .is_none()
        );
        let cancellation = server.pending_read.as_ref().unwrap().1.cancelled.clone();
        let started = Instant::now();
        server.close();
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(server.is_closed());
        assert!(cancellation.load(Ordering::Acquire));
    }
    #[test]
    #[ignore = "requires unrestricted current-user named-pipe client access"]
    fn byte_io_and_cancelled_read_have_bounded_caller_lifetime() {
        let name = unique();
        let mut listener = LocalPipeListener::bind(&name).unwrap();
        assert!(
            matches!(listener.accept(Duration::from_millis(5)),Err(e) if e.kind()==io::ErrorKind::TimedOut)
        );
        let mut client = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&name)
            .unwrap();
        // Requeue an actual worker completion to model a delayed second accept
        // deterministically, without depending on scheduler timing or sleeps.
        let pending = listener.pending.as_mut().unwrap();
        let completed = pending.wait(Duration::from_secs(2)).unwrap();
        let connected_at = completed.completed_at;
        let (sender, receiver) = mpsc::sync_channel(1);
        assert!(sender.send(Ok(completed)).is_ok());
        pending.receiver = receiver;
        let later_accept = Instant::now();
        let mut server = listener.accept(Duration::from_secs(2)).unwrap();
        assert_eq!(server.accepted_at(), connected_at);
        assert!(server.accepted_at() <= later_accept);
        client.write_all(b"hello").unwrap();
        assert_eq!(server.read(16, Duration::from_secs(2)).unwrap(), b"hello");
        assert_eq!(server.write(b"world", Duration::from_secs(2)).unwrap(), 5);
        let mut reply = [0; 5];
        client.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"world");
        let start = Instant::now();
        assert!(
            matches!(server.read(16,Duration::from_millis(20)),Err(e) if e.kind()==io::ErrorKind::TimedOut)
        );
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(server.is_closed());
    }
}
