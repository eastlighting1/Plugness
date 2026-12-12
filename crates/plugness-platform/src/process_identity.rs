//! Durable ownership observations. A PID is never sufficient authority to kill.
//! Windows binds creation FILETIME to a retained process handle. Linux binds
//! boot/starttime plus the native launcher nonce and signals only pidfds.
use std::{io, time::Duration};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub pid: u32,
    pub birth: String,
    pub group_token: Option<String>,
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid process ownership")
}
pub fn capture(pid: u32) -> io::Result<Option<Identity>> {
    if pid == 0 {
        return Err(invalid());
    }
    native::capture(pid)
}
pub fn terminate(identity: &Identity, timeout: Duration) -> io::Result<()> {
    if (identity.pid == 0 && identity.group_token.is_none())
        || identity.pid == std::process::id()
        || identity.birth.is_empty()
        || timeout.is_zero()
    {
        return Err(invalid());
    }
    native::terminate(identity, timeout)
}
#[cfg(windows)]
mod native {
    use super::*;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::{ERROR_INVALID_PARAMETER, FILETIME, WAIT_OBJECT_0},
        System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
        },
    };
    fn open(pid: u32, terminate: bool) -> io::Result<Option<OwnedHandle>> {
        // SAFETY: no pointers; requested PID and access flags are scalar values.
        let h = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION
                    | PROCESS_SYNCHRONIZE
                    | if terminate { PROCESS_TERMINATE } else { 0 },
                0,
                pid,
            )
        };
        if h.is_null() {
            let e = io::Error::last_os_error();
            return if e.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                Ok(None)
            } else {
                Err(e)
            };
        }
        // SAFETY: OpenProcess returned a newly owned non-null handle.
        Ok(Some(unsafe { OwnedHandle::from_raw_handle(h) }))
    }
    fn birth(h: &OwnedHandle) -> io::Result<String> {
        let mut created = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut exited = created;
        let mut kernel = created;
        let mut user = created;
        // SAFETY: retained live process handle and four writable FILETIME values.
        if unsafe {
            GetProcessTimes(
                h.as_raw_handle(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(format!(
            "windows:{}",
            ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64
        ))
    }
    pub(super) fn capture(pid: u32) -> io::Result<Option<Identity>> {
        let Some(h) = open(pid, false)? else {
            return Ok(None);
        };
        // SAFETY: retained process handle supports a nonblocking exit observation.
        if unsafe{WaitForSingleObject(h.as_raw_handle(),0)}==WAIT_OBJECT_0{return Ok(None)}
        Ok(Some(Identity {
            pid,
            birth: birth(&h)?,
            group_token: None,
        }))
    }
    pub(super) fn terminate(identity: &Identity, timeout: Duration) -> io::Result<()> {
        if let Some(token) = &identity.group_token {
            use windows_sys::Win32::System::JobObjects::{
                JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
                OpenJobObjectW, QueryInformationJobObject, TerminateJobObject,
            };
            use windows_sys::Win32::System::SystemServices::{
                JOB_OBJECT_QUERY, JOB_OBJECT_TERMINATE,
            };
            if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(invalid());
            }
            let name: Vec<u16> = format!("Local\\Plugness-{token}")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            // SAFETY: valid native ownership name and scalar access flags.
            let raw = unsafe {
                OpenJobObjectW(JOB_OBJECT_QUERY | JOB_OBJECT_TERMINATE, 0, name.as_ptr())
            };
            if raw.is_null() {
                let e = io::Error::last_os_error();
                return if e.raw_os_error()
                    == Some(windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND as i32)
                {
                    Ok(())
                } else {
                    Err(e)
                };
            }
            // SAFETY: newly owned non-null handle from OpenJobObjectW.
            let job = unsafe { OwnedHandle::from_raw_handle(raw) };
            use windows_sys::Win32::System::JobObjects::{JOBOBJECT_BASIC_PROCESS_ID_LIST,JobObjectBasicProcessIdList};
            let mut members=vec![0usize;10002];
            // SAFETY: usize-aligned writable storage has room for the header and 10000 process IDs.
            if unsafe{QueryInformationJobObject(job.as_raw_handle(),JobObjectBasicProcessIdList,members.as_mut_ptr().cast(),(members.len()*std::mem::size_of::<usize>()) as u32,std::ptr::null_mut())}==0{return Err(io::Error::last_os_error())}
            // SAFETY: successful query initialized a correctly aligned header.
            let header=unsafe{&*(members.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>())};
            if header.NumberOfProcessIdsInList>10000{return Err(invalid())}
            let mut processes=Vec::new();
            for n in 0..header.NumberOfProcessIdsInList as usize {
                // SAFETY: the validated count fits the initialized process ID buffer.
                let pid=unsafe{*header.ProcessIdList.as_ptr().add(n)};
                if let Some(handle)=open(pid.try_into().map_err(|_|invalid())?,false)?{processes.push(handle)}
            }
            // SAFETY: exact private journal nonce names the original containment Job.
            if unsafe { TerminateJobObject(job.as_raw_handle(), 1) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let deadline = std::time::Instant::now() + timeout;
            loop {
                // SAFETY: POD accounting structure is valid when zero-initialized.
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION =
                    unsafe { std::mem::zeroed() };
                // SAFETY: valid retained Job and sized writable accounting buffer.
                if unsafe {
                    QueryInformationJobObject(
                        job.as_raw_handle(),
                        JobObjectBasicAccountingInformation,
                        (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                        std::mem::size_of_val(&info) as u32,
                        std::ptr::null_mut(),
                    )
                } == 0
                {
                    return Err(io::Error::last_os_error());
                }
                if info.ActiveProcesses == 0 {
                    for process in &processes {
                        let remaining=deadline.saturating_duration_since(std::time::Instant::now());
                        // SAFETY: retained member handle, bounded wait; PID reuse cannot redirect it.
                        if unsafe{WaitForSingleObject(process.as_raw_handle(),remaining.as_millis().min(u32::MAX as u128) as u32)}!=WAIT_OBJECT_0{return Err(io::ErrorKind::TimedOut.into())}
                    }
                    return Ok(());
                }
                if std::time::Instant::now() >= deadline {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        let Some(h) = open(identity.pid, true)? else {
            return Ok(());
        };
        if birth(&h)? != identity.birth {
            return Ok(());
        }
        // SAFETY: owned stable handle; PID reuse cannot retarget this operation.
        if unsafe { WaitForSingleObject(h.as_raw_handle(), 0) } == WAIT_OBJECT_0 {
            return Ok(());
        }
        // SAFETY: creation identity matched on this exact retained handle.
        if unsafe { TerminateProcess(h.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: bounded wait on the same retained process handle.
        if unsafe {
            WaitForSingleObject(
                h.as_raw_handle(),
                timeout.as_millis().min(u32::MAX as u128) as u32,
            )
        } != WAIT_OBJECT_0
        {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(())
    }
}
#[cfg(target_os = "linux")]
mod native {
    use super::*;
    use std::{
        fs,
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
        time::Instant,
    };
    fn stat(pid: u32) -> io::Result<Option<(String, i32)>> {
        let text = match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let tail = text
            .rsplit_once(") ")
            .ok_or_else(invalid)?
            .1
            .split_whitespace()
            .collect::<Vec<_>>();
        if tail.len() < 20 {
            return Err(invalid());
        }
        if tail[0]=="Z"{return Ok(None)}
        let start = tail[19];
        let group = tail[2].parse().map_err(|_| invalid())?;
        Ok(Some((
            format!(
                "linux:{}:{start}",
                fs::read_to_string("/proc/sys/kernel/random/boot_id")?.trim()
            ),
            group,
        )))
    }
    fn token(pid: u32) -> io::Result<Option<String>> {
        let bytes = fs::read(format!("/proc/{pid}/environ"))?;
        let key = b"PLUGNESS_PROCESS_GROUP_TOKEN=";
        for field in bytes.split(|b| *b == 0) {
            if let Some(value) = field.strip_prefix(key) {
                let v = std::str::from_utf8(value).map_err(|_| invalid())?;
                if v.len() != 64 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(invalid());
                }
                return Ok(Some(v.into()));
            }
        }
        Ok(None)
    }
    pub(super) fn capture(pid: u32) -> io::Result<Option<Identity>> {
        let Some((birth, _)) = stat(pid)? else {
            return Ok(None);
        };
        let group_token = token(pid)?;
        Ok(Some(Identity {
            pid,
            birth,
            group_token,
        }))
    }
    fn pidfd(pid: u32) -> io::Result<Option<OwnedFd>> {
        // SAFETY: scalar pidfd_open syscall; ownership is transferred exactly once.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) } as i32;
        if fd < 0 {
            let e = io::Error::last_os_error();
            return if e.raw_os_error() == Some(libc::ESRCH) {
                Ok(None)
            } else {
                Err(e)
            };
        }
        // SAFETY: successful pidfd_open returned a new owned descriptor.
        Ok(Some(unsafe { OwnedFd::from_raw_fd(fd) }))
    }
    fn exited(fd: &OwnedFd) -> io::Result<bool> {
        let mut p = libc::pollfd {
            fd: fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd pointer, count one, zero timeout.
        if unsafe { libc::poll(&mut p, 1, 0) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(p.revents & libc::POLLIN != 0)
    }
    fn signal(fd: &OwnedFd, sig: i32) -> io::Result<()> {
        // SAFETY: stable pidfd, scalar signal, no siginfo pointer, flags zero.
        if unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                fd.as_raw_fd(),
                sig,
                std::ptr::null::<libc::siginfo_t>(),
                0,
            )
        } < 0
        {
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::ESRCH) {
                return Err(e);
            }
        }
        Ok(())
    }
    pub(super) fn terminate(identity: &Identity, timeout: Duration) -> io::Result<()> {
        let nonce = identity
            .group_token
            .as_deref()
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(invalid)?;
        let until = Instant::now() + timeout;
        struct Stopped(std::collections::BTreeMap<u32, OwnedFd>);
        impl std::ops::Deref for Stopped {
            type Target = std::collections::BTreeMap<u32, OwnedFd>;
            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
        impl std::ops::DerefMut for Stopped {
            fn deref_mut(&mut self) -> &mut Self::Target {
                &mut self.0
            }
        }
        impl Drop for Stopped {
            fn drop(&mut self) {
                for fd in self.0.values() {
                    let _ = signal(fd, libc::SIGCONT);
                }
            }
        }
        let mut owned = Stopped(Default::default());
        // Freeze every matching member before killing any. This prevents a live
        // descendant from replacing itself with a new child during the scan.
        loop {
            let mut added = 0;
            let mut scanned = 0;
            for entry in fs::read_dir("/proc")? {
                if Instant::now() >= until {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                scanned += 1;
                if scanned > 100000 {
                    return Err(invalid());
                }
                let entry = entry?;
                let Some(pid) = entry
                    .file_name()
                    .to_str()
                    .and_then(|s| s.parse::<u32>().ok())
                else {
                    continue;
                };
                let Some((before, group)) = stat(pid)? else {
                    continue;
                };
                if identity.pid!=0 && group != identity.pid as i32 {
                    continue;
                }
                let found = match token(pid) {
                    Ok(v) => v,
                    Err(e) if e.kind() == io::ErrorKind::NotFound || (identity.pid==0 && e.kind()==io::ErrorKind::PermissionDenied) => continue,
                    Err(e) => return Err(e),
                };
                if found.as_deref() != Some(nonce) {
                    continue;
                }
                if pid == std::process::id() {
                    return Err(invalid());
                }
                if owned.contains_key(&pid) {
                    continue;
                }
                let Some(fd) = pidfd(pid)? else { continue };
                if exited(&fd)? {
                    continue;
                }
                if stat(pid)?.is_none_or(|(after, _)| after != before) || exited(&fd)? {
                    continue;
                }
                signal(&fd, libc::SIGSTOP)?;
                owned.insert(pid, fd);
                let fd = owned.get(&pid).unwrap();
                while !exited(fd)? {
                    let text = match fs::read_to_string(format!("/proc/{pid}/stat")) {
                        Ok(v) => v,
                        Err(e) if e.kind() == io::ErrorKind::NotFound => break,
                        Err(e) => return Err(e),
                    };
                    let state = text.rsplit_once(") ").and_then(|(_, s)| s.chars().next());
                    if matches!(state, Some('T' | 't' | 'Z')) {
                        break;
                    }
                    if Instant::now() >= until {
                        let _ = signal(&fd, libc::SIGCONT);
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                added += 1;
            }
            if added == 0 {
                break;
            }
        }
        for fd in owned.values() {
            signal(fd, libc::SIGKILL)?
        }
        for fd in owned.values() {
            while !exited(fd)? {
                if Instant::now() >= until {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        Ok(())
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
mod native {
    use super::*;
    pub(super) fn capture(_: u32) -> io::Result<Option<Identity>> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(super) fn terminate(_: &Identity, _: Duration) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
