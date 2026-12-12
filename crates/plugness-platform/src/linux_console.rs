//! Async-signal-safe cooperative SIGINT/SIGTERM shutdown.
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
};
static CLAIMED: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Release);
}
pub struct ConsoleShutdown {
    old_int: libc::sigaction,
    old_term: libc::sigaction,
}
impl ConsoleShutdown {
    pub fn install() -> io::Result<Self> {
        if CLAIMED.swap(true, Ordering::AcqRel) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "signal handler already installed",
            ));
        }
        STOP.store(false, Ordering::Release);
        // SAFETY: zero is a valid initial sigaction representation; sigemptyset initializes the mask.
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = stop as *const () as usize;
        // SAFETY: pointers refer to initialized stack structures and only process-local handlers are installed.
        unsafe {
            libc::sigemptyset(&mut action.sa_mask);
        }
        // SAFETY: output structures are filled by successful sigaction calls below.
        let mut old_int: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: output structure is filled by successful sigaction below.
        let mut old_term: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: signal numbers are valid and structure pointers live throughout the calls.
        if unsafe { libc::sigaction(libc::SIGINT, &action, &mut old_int) } != 0 {
            CLAIMED.store(false, Ordering::Release);
            return Err(io::Error::last_os_error());
        }
        // SAFETY: SIGTERM is valid; rollback restores exactly the saved previous SIGINT action on failure.
        if unsafe { libc::sigaction(libc::SIGTERM, &action, &mut old_term) } != 0 {
            let error = io::Error::last_os_error();
            unsafe {
                libc::sigaction(libc::SIGINT, &old_int, std::ptr::null_mut());
            }
            CLAIMED.store(false, Ordering::Release);
            return Err(error);
        }
        Ok(Self { old_int, old_term })
    }
    pub fn flag(&self) -> &AtomicBool {
        &STOP
    }
}
impl Drop for ConsoleShutdown {
    fn drop(&mut self) {
        // SAFETY: saved structures came from successful sigaction calls. Static STOP remains live after restoration.
        unsafe {
            libc::sigaction(libc::SIGINT, &self.old_int, std::ptr::null_mut());
            libc::sigaction(libc::SIGTERM, &self.old_term, std::ptr::null_mut());
        }
        CLAIMED.store(false, Ordering::Release);
    }
}
