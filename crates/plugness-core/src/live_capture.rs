//! Bounded byte capture only; callers must validate envelopes, history and schema.
use plugness_types::{DomainId, Name};
use std::{fs, io::Read, path::Path};

pub const MAX_FILE_BYTES: usize = 1024 * 1024;
pub const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub domain: Option<Vec<u8>>,
    pub session: Option<Vec<u8>>,
    pub history: Option<Vec<u8>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    ReadFailed,
    UnsafePath,
    TooLarge,
}
fn regular(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    !metadata.file_type().is_symlink()
}
fn read(root: &Path, relative: &Path, limit: usize) -> Result<Option<Vec<u8>>, Error> {
    let mut path = root.to_path_buf();
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        path.push(component);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if !regular(&metadata) => return Err(Error::UnsafePath),
            Ok(metadata) if components.peek().is_some() && !metadata.is_dir() => {
                // Windows may report a child of a regular file as NotFound.
                // Reject the ancestor before that can look like absent Live.
                return Err(Error::UnsafePath);
            }
            // Windows cannot open a directory as a file. Report the same
            // failure where the open itself succeeds.
            Ok(metadata) if components.peek().is_none() && metadata.is_dir() => {
                return Err(Error::ReadFailed);
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Error::ReadFailed),
        }
    }
    let file = fs::File::open(path).map_err(|_| Error::ReadFailed)?;
    let metadata = file.metadata().map_err(|_| Error::ReadFailed)?;
    if !metadata.is_file() || !regular(&metadata) {
        return Err(Error::UnsafePath);
    }
    if metadata.len() > limit as u64 {
        return Err(Error::TooLarge);
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::ReadFailed)?;
    if bytes.len() > limit {
        return Err(Error::TooLarge);
    }
    crate::failpoints::corrupt("FP-LIV-READ", &mut bytes).map_err(|_| Error::ReadFailed)?;
    Ok(Some(bytes))
}
fn stable(mut read: impl FnMut() -> Result<Capture, Error>) -> Result<Capture, Error> {
    for _ in 0..3 {
        let before = read();
        let after = read();
        match (before, after) {
            (Ok(before), Ok(after)) if before == after => return Ok(before),
            (Err(Error::UnsafePath), _) | (_, Err(Error::UnsafePath)) => {
                return Err(Error::UnsafePath);
            }
            (Err(Error::TooLarge), _) | (_, Err(Error::TooLarge)) => return Err(Error::TooLarge),
            _ => (),
        }
    }
    Err(Error::ReadFailed)
}
/// Reads twice per pass, at most three passes. No writes or cached fallback.
/// Byte equality detects more changes than revision equality, but is not a
/// transaction or protection against hostile ABA replacement. A validated,
/// monotonic writer and subsequent history/schema checks remain necessary.
pub fn capture(root: &Path, domain: &DomainId, session: &Name) -> Result<Capture, Error> {
    let root = root.canonicalize().map_err(|_| Error::ReadFailed)?;
    if !fs::metadata(&root).map_err(|_| Error::ReadFailed)?.is_dir() {
        return Err(Error::UnsafePath);
    }
    let domain = format!(".plugness/live/domain/{}.yaml", domain.as_str());
    let session = format!(".plugness/live/session/{}.yaml", session.as_str());
    stable(|| {
        Ok(Capture {
            history: read(
                &root,
                Path::new(".plugness/live/history.jsonl"),
                MAX_HISTORY_BYTES,
            )?,
            domain: read(&root, Path::new(&domain), MAX_FILE_BYTES)?,
            session: read(&root, Path::new(&session), MAX_FILE_BYTES)?,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(byte: u8) -> Capture {
        Capture {
            domain: Some(vec![byte]),
            session: None,
            history: None,
        }
    }
    #[test]
    fn retries_whole_capture_and_never_returns_unstable_bytes() {
        let mut calls = 0;
        let result = stable(|| {
            calls += 1;
            Ok(sample(if calls == 1 { 1 } else { 2 }))
        })
        .unwrap();
        assert_eq!(result, sample(2));
        assert_eq!(calls, 4);
        calls = 0;
        assert_eq!(
            stable(|| {
                calls += 1;
                Ok(sample(calls))
            }),
            Err(Error::ReadFailed)
        );
        assert_eq!(calls, 6);
    }
    #[test]
    fn persistent_io_errors_fail_and_transient_errors_retry() {
        assert_eq!(stable(|| Err(Error::ReadFailed)), Err(Error::ReadFailed));
        let mut calls = 0;
        assert_eq!(
            stable(|| {
                calls += 1;
                if calls == 1 {
                    Err(Error::ReadFailed)
                } else {
                    Ok(sample(3))
                }
            }),
            Ok(sample(3))
        );
        assert_eq!(calls, 4);
    }
    #[test]
    fn filesystem_capture_is_read_only_and_bounded() {
        let root = std::env::temp_dir().join(format!(
            "plugness-live-capture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let domain: DomainId = "sample".parse().unwrap();
        let session: Name = "session-1".parse().unwrap();
        assert_eq!(
            capture(&root, &domain, &session).unwrap(),
            Capture {
                domain: None,
                session: None,
                history: None
            }
        );
        assert!(!root.join(".plugness").exists());
        let dir = root.join(".plugness/live/domain");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("sample.yaml"), b"example").unwrap();
        assert_eq!(
            capture(&root, &domain, &session).unwrap().domain,
            Some(b"example".to_vec())
        );
        fs::write(dir.join("sample.yaml"), vec![b'x'; MAX_FILE_BYTES + 1]).unwrap();
        assert_eq!(capture(&root, &domain, &session), Err(Error::TooLarge));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn regular_file_ancestors_are_not_absent_live() {
        let root = std::env::temp_dir().join(format!(
            "plugness-live-ancestor-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let domain: DomainId = "sample".parse().unwrap();
        let session: Name = "session-1".parse().unwrap();
        for relative in [
            ".plugness",
            ".plugness/live",
            ".plugness/live/domain",
            ".plugness/live/session",
        ] {
            let path = root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"not a directory").unwrap();
            assert_eq!(
                capture(&root, &domain, &session),
                Err(Error::UnsafePath),
                "accepted {relative}"
            );
            fs::remove_file(&path).unwrap();
        }
        let file_root = root.join("file-root");
        fs::write(&file_root, b"not a root directory").unwrap();
        assert_eq!(
            capture(&file_root, &domain, &session),
            Err(Error::UnsafePath)
        );
        fs::remove_file(file_root).unwrap();
        assert_eq!(
            capture(&root, &domain, &session).unwrap(),
            Capture {
                domain: None,
                session: None,
                history: None
            }
        );
        fs::remove_dir_all(root).unwrap();
    }
}
