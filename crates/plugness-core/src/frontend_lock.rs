//! Versioned implementation lock format; see contracts/frontend-lock.md.
use plugness_types::{Name, Sha256};
use sha2::{Digest, Sha256 as Hasher};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    MissingEntry,
    Io(io::Error),
    ChangedExecutable,
    HashMismatch { expected: Sha256, actual: Sha256 },
}
#[derive(Debug)]
pub struct Entry {
    name: String,
    version: String,
    platform: String,
    hash: Sha256,
}
#[derive(Debug)]
pub struct Lock {
    entries: BTreeMap<(String, String, String), Entry>,
}
#[derive(Debug)]
pub struct VerifiedExecutable {
    path: PathBuf,
    name: String,
    version: String,
    hash: Sha256,
}
impl VerifiedExecutable {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn version(&self) -> &str {
        &self.version
    }
    pub fn hash(&self) -> &Sha256 {
        &self.hash
    }
}

impl Lock {
    /// Read one explicit lock path without fallback or mutation. The lock uses
    /// the same bounded JSON envelope policy as the in-memory parser.
    pub fn load(path: &Path) -> Result<Self, Error> {
        let file = fs::File::open(path).map_err(Error::Io)?;
        let metadata = file.metadata().map_err(Error::Io)?;
        if !metadata.is_file() {
            return Err(Error::Invalid("lock is not a regular file"));
        }
        let max = plugness_ir::document::MAX_IR_BYTES;
        if metadata.len() > max as u64 {
            return Err(Error::Invalid("lock exceeds byte limit"));
        }
        let mut bytes = Vec::new();
        file.take(max as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(Error::Io)?;
        if bytes.len() > max {
            return Err(Error::Invalid("lock exceeds byte limit"));
        }
        Self::parse(&bytes)
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.values()
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        // Reuse bounded duplicate-key-rejecting JSON parsing, not IR validation.
        let value =
            plugness_ir::document::parse(bytes).map_err(|_| Error::Invalid("invalid lock JSON"))?;
        let root = value
            .as_object()
            .ok_or(Error::Invalid("lock must be an object"))?;
        if root.len() != 2 || value["formatVersion"].as_u64() != Some(1) {
            return Err(Error::Invalid("unsupported lock envelope"));
        }
        let items = value["frontends"]
            .as_array()
            .ok_or(Error::Invalid("frontends array missing"))?;
        let mut entries = BTreeMap::new();
        for item in items {
            if item.as_object().is_none_or(|object| object.len() != 4) {
                return Err(Error::Invalid("invalid lock entry"));
            }
            let string = |key| {
                item.get(key)
                    .and_then(serde_json::Value::as_str)
                    .ok_or(Error::Invalid("lock entry field missing"))
            };
            let name = string("name")?;
            name.parse::<Name>()
                .map_err(|_| Error::Invalid("invalid frontend name"))?;
            let version = string("version")?;
            version
                .parse::<plugness_ir::version::Version>()
                .map_err(|_| Error::Invalid("invalid frontend version"))?;
            let platform = string("platform")?;
            if !["windows-x64", "linux-x64"].contains(&platform) {
                return Err(Error::Invalid("unsupported platform"));
            }
            let hash = string("sha256")?
                .parse()
                .map_err(|_| Error::Invalid("invalid frontend hash"))?;
            let entry = Entry {
                name: name.into(),
                version: version.into(),
                platform: platform.into(),
                hash,
            };
            let key = (
                entry.name.clone(),
                entry.version.clone(),
                entry.platform.clone(),
            );
            if entries.insert(key, entry).is_some() {
                return Err(Error::Invalid("duplicate frontend lock identity"));
            }
        }
        Ok(Self { entries })
    }
    pub fn entry(&self, name: &str, version: &str, platform: &str) -> Result<&Entry, Error> {
        self.entries
            .get(&(name.into(), version.into(), platform.into()))
            .ok_or(Error::MissingEntry)
    }
}

impl Entry {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn version(&self) -> &str {
        &self.version
    }
    pub fn platform(&self) -> &str {
        &self.platform
    }
    /// Verify bytes before launch. This does not execute anything or guarantee
    /// that another process cannot replace the executable after this check.
    pub fn verify(&self, executable: &Path) -> Result<VerifiedExecutable, Error> {
        let path = fs::canonicalize(executable).map_err(Error::Io)?;
        let mut file = fs::File::open(&path).map_err(Error::Io)?;
        let before = file.metadata().map_err(Error::Io)?;
        if !before.is_file() {
            return Err(Error::Invalid("executable is not a file"));
        }
        let mut hasher = Hasher::new();
        let mut buffer = [0u8; 65536];
        let mut total = 0u64;
        loop {
            let count = file.read(&mut buffer).map_err(Error::Io)?;
            if count == 0 {
                break;
            }
            total = total
                .checked_add(count as u64)
                .ok_or(Error::ChangedExecutable)?;
            if total > before.len() {
                return Err(Error::ChangedExecutable);
            }
            hasher.update(&buffer[..count]);
        }
        let after = file.metadata().map_err(Error::Io)?;
        if total != before.len()
            || after.len() != before.len()
            || after.modified().map_err(Error::Io)? != before.modified().map_err(Error::Io)?
        {
            return Err(Error::ChangedExecutable);
        }
        let actual: Sha256 = format!("{:x}", hasher.finalize())
            .parse()
            .expect("SHA-256 hex");
        if actual != self.hash {
            return Err(Error::HashMismatch {
                expected: self.hash.clone(),
                actual,
            });
        }
        Ok(VerifiedExecutable {
            path,
            name: self.name.clone(),
            version: self.version.clone(),
            hash: actual,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn value() -> serde_json::Value {
        json!({"formatVersion":1,"frontends":[{"name":"yaml","version":"0.1.0","platform":"windows-x64","sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]})
    }
    #[test]
    fn lock_schema_and_exact_identity_selection() {
        let lock = Lock::parse(&serde_json::to_vec(&value()).unwrap()).unwrap();
        assert!(lock.entry("yaml", "0.1.0", "windows-x64").is_ok());
        assert!(matches!(
            lock.entry("yaml", "0.2.0", "windows-x64"),
            Err(Error::MissingEntry)
        ));
        assert!(matches!(
            lock.entry("yaml", "0.1.0", "linux-x64"),
            Err(Error::MissingEntry)
        ));
        for (field, replacement) in [
            ("name", json!("../bad")),
            ("version", json!("bad")),
            ("platform", json!("macos")),
            ("sha256", json!("ABC")),
        ] {
            let mut bad = value();
            bad["frontends"][0][field] = replacement;
            assert!(Lock::parse(&serde_json::to_vec(&bad).unwrap()).is_err());
        }
        let mut duplicate = value();
        let item = duplicate["frontends"][0].clone();
        duplicate["frontends"].as_array_mut().unwrap().push(item);
        assert!(Lock::parse(&serde_json::to_vec(&duplicate).unwrap()).is_err());
    }
    #[test]
    fn hash_mismatch_never_produces_verified_executable() {
        let path =
            std::env::temp_dir().join(format!("plugness-lock-test-{}.bin", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        use std::io::Write;
        file.write_all(b"abc").unwrap();
        drop(file);
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let _cleanup = Cleanup(path.clone());
        let lock = Lock::parse(&serde_json::to_vec(&value()).unwrap()).unwrap();
        let entry = lock.entry("yaml", "0.1.0", "windows-x64").unwrap();
        assert_eq!(entry.verify(&path).unwrap().name(), "yaml");
        fs::write(&path, b"modified").unwrap();
        assert!(matches!(
            entry.verify(&path),
            Err(Error::HashMismatch { .. })
        ));
    }
}
