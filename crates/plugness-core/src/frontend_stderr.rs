//! IF-FEP-02 stderr capture: drain everything, retain only the first 4 KiB.
//! Bytes are never interpreted as protocol or required to be valid UTF-8.
use std::{
    io::{self, Read},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

pub const MAX_CAPTURE_BYTES: usize = 4096;

#[derive(Debug, Clone, Default)]
pub struct Capture {
    bytes: Arc<Mutex<Vec<u8>>>,
}
impl Capture {
    /// A bounded snapshot, including while a child is still running. Returning
    /// raw bytes avoids expanding malformed UTF-8 past the diagnostic byte cap.
    pub fn bytes(&self) -> Vec<u8> {
        self.bytes
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
    fn append(&self, input: &[u8]) {
        let mut bytes = self
            .bytes
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let count = input.len().min(MAX_CAPTURE_BYTES - bytes.len());
        bytes.extend_from_slice(&input[..count]);
    }
}

fn drain(mut reader: impl Read, capture: &Capture) -> io::Result<()> {
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(count) => capture.append(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

/// Start a dedicated drain before sending a request. The process supervisor
/// retains the handle and must avoid an unbounded join if descendants keep the
/// pipe open; capturing a timeout diagnostic itself never waits for this thread.
pub fn start(
    reader: impl Read + Send + 'static,
) -> io::Result<(Capture, JoinHandle<io::Result<()>>)> {
    start_with_guard(reader, ())
}

pub(crate) fn start_with_guard(
    reader: impl Read + Send + 'static,
    guard: impl Send + 'static,
) -> io::Result<(Capture, JoinHandle<io::Result<()>>)> {
    let capture = Capture::default();
    let worker_capture = capture.clone();
    let worker = thread::Builder::new()
        .name("plugness-fep-stderr".into())
        .spawn(move || {
            let _guard = guard;
            drain(reader, &worker_capture)
        })?;
    Ok((capture, worker))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn drains_beyond_capture_limit_without_interpreting_bytes() {
        struct Counted {
            source: Cursor<Vec<u8>>,
            total: Arc<std::sync::atomic::AtomicUsize>,
        }
        impl Read for Counted {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                let count = self.source.read(out)?;
                self.total
                    .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
                Ok(count)
            }
        }
        let total = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let bytes: Vec<u8> = (0..65536).map(|i| (i % 256) as u8).collect();
        let (capture, worker) = start(Counted {
            source: Cursor::new(bytes.clone()),
            total: total.clone(),
        })
        .unwrap();
        worker.join().unwrap().unwrap();
        assert_eq!(
            total.load(std::sync::atomic::Ordering::Relaxed),
            bytes.len()
        );
        assert_eq!(capture.bytes(), bytes[..4096]);
    }
    #[test]
    fn interrupted_reads_retry_and_real_errors_preserve_prefix() {
        struct Fault(u8);
        impl Read for Fault {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                self.0 += 1;
                match self.0 {
                    1 => Err(io::ErrorKind::Interrupted.into()),
                    2 => {
                        out[..3].copy_from_slice(b"log");
                        Ok(3)
                    }
                    _ => Err(io::ErrorKind::BrokenPipe.into()),
                }
            }
        }
        let (capture, worker) = start(Fault(0)).unwrap();
        assert_eq!(
            worker.join().unwrap().unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        assert_eq!(capture.bytes(), b"log");
        let (capture, worker) = start(Cursor::new(Vec::<u8>::new())).unwrap();
        worker.join().unwrap().unwrap();
        assert!(capture.bytes().is_empty());
    }
}
