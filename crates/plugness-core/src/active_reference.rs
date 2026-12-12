//! Atomic active-snapshot reference artifact, internal format version 1.
//! The caller must authorize the root and validate/store snapshot + sidecar
//! before replacement. This primitive does not certify acceptance or permit
//! runtime execution. It never falls back to another snapshot generation.
use plugness_types::Sha256;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub const MAX_BYTES: usize = 256;
#[derive(Debug)]
pub enum Error {
    Io {
        code: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    Invalid(&'static str),
    TooLarge,
}
fn path(root: &Path) -> PathBuf {
    root.join(".plugness/state/active.json")
}
fn encode(digest: &Sha256) -> Vec<u8> {
    // Both fields are fixed ASCII syntax; the typed digest contains only hex.
    format!(
        "{{\"schema\":1,\"snapshot_id\":\"sha256:{}\"}}\n",
        digest.as_str()
    )
    .into_bytes()
}

/// Read exactly the recorded generation. Missing means no active reference;
/// malformed/noncanonical/oversized/nonregular references are explicit errors.
/// The bounded read and metadata checks do not prove race-free file identity.
pub fn read(project_root: &Path) -> Result<Option<Sha256>, Error> {
    let target = path(project_root);
    let io_error = |source| Error::Io {
        code: "PLG-9002",
        path: target.clone(),
        source,
    };
    let metadata = match fs::symlink_metadata(&target) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(error)),
    };
    if !metadata.is_file() {
        return Err(Error::Invalid("active reference is not a regular file"));
    }
    if metadata.len() > MAX_BYTES as u64 {
        return Err(Error::TooLarge);
    }
    let file = fs::File::open(&target).map_err(io_error)?;
    if !file.metadata().map_err(io_error)?.is_file() {
        return Err(Error::Invalid("active reference is not a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let value = plugness_ir::document::parse_unique_json(&bytes)
        .map_err(|_| Error::Invalid("invalid active reference JSON"))?;
    let object = value
        .as_object()
        .ok_or(Error::Invalid("active reference must be an object"))?;
    if object.len() != 2
        || value["schema"].as_u64() != Some(1)
        || !object.contains_key("snapshot_id")
    {
        return Err(Error::Invalid("unsupported active reference shape"));
    }
    let digest = value["snapshot_id"]
        .as_str()
        .and_then(|text| text.strip_prefix("sha256:"))
        .ok_or(Error::Invalid("invalid active snapshot ID"))?
        .parse::<Sha256>()
        .map_err(|_| Error::Invalid("invalid active snapshot ID"))?;
    if bytes != encode(&digest) {
        return Err(Error::Invalid("noncanonical active reference"));
    }
    Ok(Some(digest))
}

fn retryable(error: &io::Error) -> bool {
    // Windows transient sharing/lock violations. Do not retry arbitrary access
    // failures, and never remove the destination to make a replacement succeed.
    cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33))
}

/// Replace only the reference, after the caller completed all earlier stages.
/// Parent creation belongs to artifact storage. No missing-directory fallback
/// or deletion-before-rename is allowed; failure leaves the old target intact.
pub fn replace(project_root: &Path, digest: &Sha256) -> Result<(), Error> {
    let target = path(project_root);
    let bytes = encode(digest);
    for attempt in 0..4 {
        match crate::atomic_file::replace(&target, &bytes) {
            Ok(()) => {
                crate::failpoints::hit("FP-IR-SWAP").map_err(|f| Error::Io {
                    code: "PLG-8005",
                    path: target.clone(),
                    source: std::io::Error::other(f.reason()),
                })?;
                return Ok(());
            }
            Err(error) if attempt < 3 && retryable(&error) => {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            Err(source) => {
                return Err(Error::Io {
                    code: "PLG-8005",
                    path: target,
                    source,
                });
            }
        }
    }
    unreachable!("last replacement attempt returns")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "plugness-active-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn state(&self) {
            fs::create_dir_all(self.0.join(".plugness/state")).unwrap();
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn digest(character: char) -> Sha256 {
        character.to_string().repeat(64).parse().unwrap()
    }

    #[test]
    fn canonical_reference_is_idempotent_bounded_and_never_falls_back() {
        let root = Root::new();
        assert_eq!(read(&root.0).unwrap(), None);
        assert!(matches!(
            replace(&root.0, &digest('a')),
            Err(Error::Io {
                code: "PLG-8005",
                ..
            })
        ));
        assert!(!root.0.join(".plugness").exists());
        root.state();
        replace(&root.0, &digest('a')).unwrap();
        let first = fs::read(path(&root.0)).unwrap();
        replace(&root.0, &digest('a')).unwrap();
        assert_eq!(first, fs::read(path(&root.0)).unwrap());
        assert_eq!(read(&root.0).unwrap(), Some(digest('a')));
        assert_eq!(
            fs::read_dir(root.0.join(".plugness/state"))
                .unwrap()
                .count(),
            1
        );
        for invalid in [
            b"{}".as_slice(),
            b"{\"schema\":1,\"schema\":1}",
            b"{\"schema\":2,\"snapshot_id\":\"sha256:x\"}",
            b"[]",
        ] {
            fs::write(path(&root.0), invalid).unwrap();
            assert!(matches!(read(&root.0), Err(Error::Invalid(_))));
        }
        let mut noncanonical = first;
        noncanonical.pop();
        fs::write(path(&root.0), noncanonical).unwrap();
        assert!(matches!(
            read(&root.0),
            Err(Error::Invalid("noncanonical active reference"))
        ));
        fs::write(path(&root.0), vec![b' '; MAX_BYTES + 1]).unwrap();
        assert!(matches!(read(&root.0), Err(Error::TooLarge)));
    }

    #[test]
    fn concurrent_readers_observe_only_complete_generations() {
        let root = Root::new();
        root.state();
        replace(&root.0, &digest('a')).unwrap();
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                barrier.wait();
                for index in 0..100 {
                    replace(&root.0, &digest(if index % 2 == 0 { 'b' } else { 'a' })).unwrap();
                }
            });
            barrier.wait();
            for _ in 0..1000 {
                let observed = read(&root.0).unwrap().unwrap();
                assert!(observed == digest('a') || observed == digest('b'));
            }
        });
        assert_eq!(
            fs::read_dir(root.0.join(".plugness/state"))
                .unwrap()
                .count(),
            1
        );
    }

    #[cfg(windows)]
    #[test]
    fn failed_windows_replacement_preserves_old_reference_and_cleans_staging() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = Root::new();
        root.state();
        replace(&root.0, &digest('a')).unwrap();
        // Share read/write, deliberately deny deletion/rename while held.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(path(&root.0))
            .unwrap();
        assert!(matches!(
            replace(&root.0, &digest('b')),
            Err(Error::Io {
                code: "PLG-8005",
                ..
            })
        ));
        assert_eq!(read(&root.0).unwrap(), Some(digest('a')));
        assert_eq!(
            fs::read_dir(root.0.join(".plugness/state"))
                .unwrap()
                .count(),
            1
        );
        drop(held);
        replace(&root.0, &digest('b')).unwrap();
        assert_eq!(read(&root.0).unwrap(), Some(digest('b')));
    }
}
