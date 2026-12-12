//! Release advisory locks explicitly, including when a concurrent spawn has
//! inherited the open-file description but has not reached exec/CLOEXEC yet.
pub(crate) struct Guard(std::fs::File);
impl Guard {
    pub(crate) fn acquire(file: std::fs::File) -> std::io::Result<Self> {
        fs2::FileExt::try_lock_exclusive(&file)?;
        Ok(Self(file))
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = fs2::FileExt::unlock(&self.0);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[test]
    fn release_unlocks_even_while_inherited_description_remains_open() {
        let path =
            std::env::temp_dir().join(format!("plugness-flock-description-{}", std::process::id()));
        let first = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        // dup and fork retain the same open-file description. Keep this copy
        // alive to model a concurrent child between fork and exec exactly.
        let inherited = first.try_clone().unwrap();
        fs2::FileExt::try_lock_exclusive(&first).unwrap();
        let competitor = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        assert!(fs2::FileExt::try_lock_exclusive(&competitor).is_err());
        drop(first);
        // Demonstrate the old close-only failure before checking the fix.
        assert!(fs2::FileExt::try_lock_exclusive(&competitor).is_err());
        fs2::FileExt::unlock(&inherited).unwrap();
        let guard = Guard::acquire(inherited.try_clone().unwrap()).unwrap();
        assert!(fs2::FileExt::try_lock_exclusive(&competitor).is_err());
        drop(guard);
        let next = Guard::acquire(competitor).expect("closed owner must release inherited flock");
        drop(next);
        drop(inherited);
        std::fs::remove_file(path).unwrap();
    }
}
