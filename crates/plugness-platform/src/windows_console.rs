//! Process-wide Ctrl+C/Break stop request; no cleanup runs in the OS callback.
//! https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler
//! https://learn.microsoft.com/en-us/windows/console/handlerroutine
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};

static CLAIMED: AtomicBool = AtomicBool::new(false);
static ENABLED: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

fn request(event: u32, enabled: &AtomicBool, stop: &AtomicBool) -> i32 {
    if matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) && enabled.load(Ordering::Acquire) {
        stop.store(true, Ordering::Release);
        1
    } else {
        0
    }
}
unsafe extern "system" fn handler(event: u32) -> i32 {
    request(event, &ENABLED, &STOP)
}

/// One owner of a process-wide console handler. The flag is only a cooperative
/// request; the foreground owner must perform shutdown and wait for its barrier.
/// Close/logoff/shutdown are passed to other handlers: Windows can terminate the
/// process at handler return or an OS deadline, so clean shutdown is not promised.
/// AttachConsole/AllocConsole/FreeConsole reset OS handlers; callers must not
/// change console attachment while this guard is installed. Other handlers may
/// intercept signals before ours. No synthetic console events are generated.
/// Static state survives callback races with Drop. A late callback from a prior
/// installation may conservatively request stop on a later installation.
pub struct ConsoleShutdown {
    _private: (),
}
impl ConsoleShutdown {
    pub fn install() -> io::Result<Self> {
        CLAIMED
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "console stop handler already claimed",
                )
            })?;
        STOP.store(false, Ordering::Release);
        ENABLED.store(true, Ordering::Release);
        // SAFETY: callback has the exact Windows ABI and accesses only static
        // atomics. No borrowed data or unloadable callback allocation is passed.
        if unsafe { SetConsoleCtrlHandler(Some(handler), 1) } == 0 {
            let error = io::Error::last_os_error();
            ENABLED.store(false, Ordering::Release);
            CLAIMED.store(false, Ordering::Release);
            return Err(error);
        }
        Ok(Self { _private: () })
    }
    pub fn flag(&self) -> &AtomicBool {
        &STOP
    }
}
impl Drop for ConsoleShutdown {
    fn drop(&mut self) {
        ENABLED.store(false, Ordering::Release);
        // SAFETY: same static function pointer used for registration; removal
        // does not free callback state and we never wait or join callback threads.
        if unsafe { SetConsoleCtrlHandler(Some(handler), 0) } != 0 {
            CLAIMED.store(false, Ordering::Release);
        }
        // Failure deliberately retains the singleton claim permanently. The
        // disabled residual handler passes signals onward; no second owner can
        // pretend the uncertain registration was successfully removed.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callback_requests_only_interrupts_and_never_cleans_up() {
        let enabled = AtomicBool::new(true);
        let stop = AtomicBool::new(false);
        for event in [2, 5, 6, u32::MAX] {
            assert_eq!(request(event, &enabled, &stop), 0);
            assert!(!stop.load(Ordering::Acquire));
        }
        for event in [CTRL_C_EVENT, CTRL_BREAK_EVENT] {
            assert_eq!(request(event, &enabled, &stop), 1);
            assert!(stop.swap(false, Ordering::AcqRel));
        }
        enabled.store(false, Ordering::Release);
        assert_eq!(request(CTRL_C_EVENT, &enabled, &stop), 0);
        assert!(!stop.load(Ordering::Acquire));
    }
    #[test]
    fn registration_is_exclusive_and_removal_allows_reinstall() {
        let guard = ConsoleShutdown::install().unwrap();
        assert!(!guard.flag().load(Ordering::Acquire));
        assert!(
            matches!(ConsoleShutdown::install(), Err(e) if e.kind() == io::ErrorKind::AlreadyExists)
        );
        drop(guard);
        drop(ConsoleShutdown::install().unwrap());
    }
}
