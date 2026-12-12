//! Runtime clock boundary. Pure decisions receive explicit millisecond values.
use std::time::{SystemTime, UNIX_EPOCH};
pub trait Clock {
    fn now_ms(&self) -> Result<i64, &'static str>;
}
pub struct SystemClock;
/// Production builds do not inspect a clock file or clock-related environment.
pub const fn test_support() -> bool {
    cfg!(feature = "test-support")
}

pub struct ProcessClock {
    #[cfg(feature = "test-support")]
    file: Option<FileClock>,
}
impl ProcessClock {
    pub fn from_environment() -> Result<Self, &'static str> {
        #[cfg(feature = "test-support")]
        {
            let file = std::env::var_os("PLUGNESS_HOME")
                .map(|home| FileClock::new(std::path::Path::new(&home)))
                .transpose()?;
            Ok(Self { file })
        }
        #[cfg(not(feature = "test-support"))]
        {
            Ok(Self {})
        }
    }
}
impl Clock for ProcessClock {
    fn now_ms(&self) -> Result<i64, &'static str> {
        #[cfg(feature = "test-support")]
        if let Some(file) = &self.file {
            return file.now_ms();
        }
        SystemClock.now_ms()
    }
}

#[cfg(feature = "test-support")]
pub struct FileClock {
    home: std::path::PathBuf,
    last: std::sync::Mutex<Option<i64>>,
}
#[cfg(feature = "test-support")]
impl FileClock {
    pub fn new(home: &std::path::Path) -> Result<Self, &'static str> {
        if !home.is_absolute() {
            return Err("test_clock_home_not_absolute");
        }
        Self::ordinary_path(home, true)?;
        let home = home.canonicalize().map_err(|_| "test_clock_home_missing")?;
        Self::ordinary_path(&home.join("test-clock.json"), false)?;
        Ok(Self {
            home,
            last: std::sync::Mutex::new(None),
        })
    }
    fn ordinary_path(path: &std::path::Path, directory: bool) -> Result<(), &'static str> {
        for ancestor in path.ancestors() {
            let metadata =
                std::fs::symlink_metadata(ancestor).map_err(|_| "test_clock_path_missing")?;
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if metadata.file_attributes() & 0x400 != 0 {
                    return Err("test_clock_symlink");
                }
            }
            if metadata.file_type().is_symlink() {
                return Err("test_clock_symlink");
            }
            if ancestor == path {
                if directory != metadata.is_dir() || (!directory && !metadata.is_file()) {
                    return Err("test_clock_path_type");
                }
            } else if !metadata.is_dir() {
                return Err("test_clock_parent_type");
            }
        }
        Ok(())
    }
}
#[cfg(feature = "test-support")]
impl Clock for FileClock {
    fn now_ms(&self) -> Result<i64, &'static str> {
        use std::{
            fs::{self, OpenOptions},
            io::Read,
        };
        let mut last = self.last.lock().map_err(|_| "test_clock_poisoned")?;
        Self::ordinary_path(&self.home, true)?;
        let lock_path = self.home.join("test-clock.lock");
        if lock_path.exists() {
            Self::ordinary_path(&lock_path, false)?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|_| "test_clock_lock_open")?;
        Self::ordinary_path(&lock_path, false)?;
        fs2::FileExt::lock_exclusive(&lock).map_err(|_| "test_clock_lock")?;
        let path = self.home.join("test-clock.json");
        Self::ordinary_path(&path, false)?;
        if path
            .canonicalize()
            .map_err(|_| "test_clock_path_missing")?
            .parent()
            != Some(self.home.as_path())
        {
            return Err("test_clock_escape");
        }
        let file = fs::File::open(&path).map_err(|_| "test_clock_read")?;
        if file.metadata().map_err(|_| "test_clock_read")?.len() > 1024 {
            return Err("test_clock_oversize");
        }
        let mut bytes = Vec::new();
        file.take(1025)
            .read_to_end(&mut bytes)
            .map_err(|_| "test_clock_read")?;
        let value: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|_| "test_clock_json")?;
        let object = value.as_object().ok_or("test_clock_json")?;
        if object.len() != 2 {
            return Err("test_clock_fields");
        }
        let now = value["now_ms"]
            .as_i64()
            .filter(|n| *n >= 0)
            .ok_or("test_clock_value")?;
        let advance = value["advance_ms_per_call"]
            .as_i64()
            .filter(|n| *n >= 0)
            .ok_or("test_clock_advance")?;
        if last.is_some_and(|previous| now < previous) {
            return Err("test_clock_backwards");
        }
        let next = now
            .checked_add(advance)
            .filter(|n| *n <= plugness_ir::canonical::MAX_SAFE_INTEGER)
            .ok_or("test_clock_out_of_range")?;
        let bytes =
            serde_json::to_vec(&serde_json::json!({"now_ms":next,"advance_ms_per_call":advance}))
                .map_err(|_| "test_clock_json")?;
        Self::ordinary_path(&self.home, true)?;
        Self::ordinary_path(&path, false)?;
        crate::atomic_file::replace(&path, &bytes).map_err(|_| "test_clock_replace")?;
        *last = Some(next);
        Ok(now)
    }
}
impl Clock for SystemClock {
    fn now_ms(&self) -> Result<i64, &'static str> {
        let value = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "clock_before_epoch")?
            .as_millis();
        i64::try_from(value)
            .ok()
            .filter(|n| *n <= plugness_ir::canonical::MAX_SAFE_INTEGER)
            .ok_or("clock_out_of_range")
    }
}
#[cfg(any(test, feature = "test-fixtures", feature = "test-support"))]
pub struct FakeClock(std::sync::atomic::AtomicI64);
#[cfg(any(test, feature = "test-fixtures", feature = "test-support"))]
impl FakeClock {
    pub fn new(value: i64) -> Result<Self, &'static str> {
        if !(0..=plugness_ir::canonical::MAX_SAFE_INTEGER).contains(&value) {
            return Err("clock_out_of_range");
        }
        Ok(Self(std::sync::atomic::AtomicI64::new(value)))
    }
    pub fn advance(&self, milliseconds: i64) -> Result<(), &'static str> {
        if milliseconds < 0 {
            return Err("clock_cannot_go_backwards");
        }
        self.0
            .fetch_update(
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
                |old| {
                    old.checked_add(milliseconds)
                        .filter(|n| *n <= plugness_ir::canonical::MAX_SAFE_INTEGER)
                },
            )
            .map(|_| ())
            .map_err(|_| "clock_out_of_range")
    }
}
#[cfg(any(test, feature = "test-fixtures", feature = "test-support"))]
impl Clock for FakeClock {
    fn now_ms(&self) -> Result<i64, &'static str> {
        Ok(self.0.load(std::sync::atomic::Ordering::SeqCst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fake_clock_is_monotonic_and_checked() {
        let clock = FakeClock::new(10).unwrap();
        clock.advance(5).unwrap();
        assert_eq!(clock.now_ms(), Ok(15));
        assert!(clock.advance(-1).is_err());
        assert!(clock.advance(i64::MAX).is_err());
        assert_eq!(clock.now_ms(), Ok(15));
    }
    #[cfg(feature = "test-support")]
    #[test]
    fn file_clock_serializes_advances_and_rejects_backwards_overflow() {
        use std::{fs, sync::Arc};
        let root = std::env::temp_dir().join(format!("plugness-clock-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let path = root.join("test-clock.json");
        fs::write(&path, r#"{"now_ms":100,"advance_ms_per_call":2}"#).unwrap();
        let clock = Arc::new(FileClock::new(&root).unwrap());
        let jobs: Vec<_> = (0..8)
            .map(|_| {
                let clock = clock.clone();
                std::thread::spawn(move || clock.now_ms().unwrap())
            })
            .collect();
        let mut values: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap()).collect();
        values.sort();
        assert_eq!(values, vec![100, 102, 104, 106, 108, 110, 112, 114]);
        fs::write(&path, r#"{"now_ms":99,"advance_ms_per_call":0}"#).unwrap();
        assert_eq!(clock.now_ms(), Err("test_clock_backwards"));
        fs::write(
            &path,
            format!(
                r#"{{"now_ms":{},"advance_ms_per_call":1}}"#,
                plugness_ir::canonical::MAX_SAFE_INTEGER
            ),
        )
        .unwrap();
        assert_eq!(clock.now_ms(), Err("test_clock_out_of_range"));
        assert!(test_support());
    }
    #[cfg(not(feature = "test-support"))]
    #[test]
    fn production_process_clock_has_no_test_support() {
        assert!(!test_support());
        assert!(ProcessClock::from_environment().unwrap().now_ms().unwrap() > 0);
    }
}
