//! Protected content-addressed copy baseline. Manifest publication comes last.
//! This is not the session record or authorization to resume/delete a Workcell.
use crate::{
    copy_manifest::{self, Kind, Manifest},
    workcell_copy::CopiedWorkcell,
    workcell_paths::WorkcellRoot,
};
use plugness_platform::{DirectoryBinding, PrivateDirectory};
use plugness_types::Sha256 as DigestId;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};

const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Manifest(copy_manifest::Error),
    Integrity,
    InvalidLocation,
    TooLarge,
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<copy_manifest::Error> for Error {
    fn from(e: copy_manifest::Error) -> Self {
        Self::Manifest(e)
    }
}
pub struct Store<'a> {
    directory: PrivateDirectory,
    root: &'a WorkcellRoot,
}
fn location(path: &Path, root: &Path) -> Result<(), Error> {
    if plugness_platform::path_within(path, root)? || plugness_platform::path_within(root, path)? {
        return Err(Error::InvalidLocation);
    }
    Ok(())
}
fn total(manifest: &Manifest) -> Result<(), Error> {
    let mut bytes = 0u64;
    for entry in manifest.entries() {
        if let Kind::File { size, .. } = &entry.kind {
            bytes = bytes.checked_add(*size).ok_or(Error::TooLarge)?;
            if bytes > MAX_TOTAL_BYTES {
                return Err(Error::TooLarge);
            }
        }
    }
    Ok(())
}
fn hash_file(file: &mut fs::File, size: u64, expected: &DigestId) -> Result<(), Error> {
    if file.metadata()?.len() != size || size > MAX_TOTAL_BYTES {
        return Err(Error::Integrity);
    }
    let mut hash = Sha256::new();
    let mut count = 0u64;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        count = count.checked_add(read as u64).ok_or(Error::Integrity)?;
        if count > size {
            return Err(Error::Integrity);
        }
        hash.update(&buffer[..read]);
    }
    if count != size || format!("{:x}", hash.finalize()) != expected.as_str() {
        return Err(Error::Integrity);
    }
    Ok(())
}
impl<'a> Store<'a> {
    pub fn create(path: &Path, root: &'a WorkcellRoot) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::InvalidLocation);
        }
        let parent = path.parent().ok_or(Error::InvalidLocation)?;
        let name = path.file_name().ok_or(Error::InvalidLocation)?;
        location(&fs::canonicalize(parent)?.join(name), root.path())?;
        let directory = PrivateDirectory::create(path)?;
        location(&fs::canonicalize(directory.path())?, root.path())?;
        Ok(Self { directory, root })
    }
    pub fn open(path: &Path, root: &'a WorkcellRoot) -> Result<Self, Error> {
        let directory = PrivateDirectory::open(path)?;
        location(&fs::canonicalize(directory.path())?, root.path())?;
        Ok(Self { directory, root })
    }
    /// Every existing CAS entry must already be valid. Never repair/overwrite
    /// corruption. Failed writes may leave invalid unreferenced entries, which
    /// later reads refuse. No manifest is attempted before all blobs verify.
    pub fn publish(&self, copied: &CopiedWorkcell) -> Result<DigestId, Error> {
        if !plugness_platform::path_within(copied.path(), self.root.path())? {
            return Err(Error::InvalidLocation);
        }
        let bytes =
            plugness_ir::canonical::to_vec(copied.manifest()).map_err(|_| Error::Integrity)?;
        let digest: DigestId = copied
            .manifest_hash()
            .parse()
            .map_err(|_| Error::Integrity)?;
        let manifest = copy_manifest::verify(&bytes, &digest)?;
        total(&manifest)?;
        for entry in manifest.entries() {
            let Kind::File { size, sha256 } = &entry.kind else {
                continue;
            };
            let path = copied.path().join(&entry.path);
            let parent = DirectoryBinding::open(path.parent().ok_or(Error::Integrity)?)?;
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or(Error::Integrity)?;
            let mut source = parent.open_source_file(name)?;
            // Validate before claiming a CAS name; hold this same non-write-
            // shared handle through the subsequent copy to avoid a path race.
            hash_file(&mut source, *size, sha256)?;
            let blob = format!("{}.blob", sha256.as_str());
            match self.directory.open_file(&blob) {
                Ok(mut existing) => hash_file(&mut existing, *size, sha256)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    source.seek(SeekFrom::Start(0))?;
                    let mut output = self.directory.create_file(&blob)?;
                    let written = io::copy(&mut (&mut source).take(size + 1), &mut output)?;
                    if written != *size {
                        return Err(Error::Integrity);
                    }
                    output.sync_all()?;
                    output.seek(SeekFrom::Start(0))?;
                    hash_file(&mut output, *size, sha256)?;
                }
                Err(e) => return Err(e.into()),
            }
        }
        let name = format!("{}.manifest.json", digest.as_str());
        match self.read_manifest(&name) {
            Ok(existing) => {
                if existing != bytes {
                    return Err(Error::Integrity);
                }
            }
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::NotFound => {
                let mut file = self.directory.create_file(&name)?;
                file.write_all(&bytes)?;
                file.sync_all()?;
            }
            Err(e) => return Err(e),
        }
        Ok(digest)
    }
    fn read_manifest(&self, name: &str) -> Result<Vec<u8>, Error> {
        let file = self.directory.open_file(name)?;
        if file.metadata()?.len() > copy_manifest::MAX_BYTES as u64 {
            return Err(Error::TooLarge);
        }
        let mut bytes = Vec::new();
        file.take(copy_manifest::MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > copy_manifest::MAX_BYTES {
            return Err(Error::TooLarge);
        }
        Ok(bytes)
    }
    /// Load only the requested digest and verify every referenced blob. Never
    /// fall back to another baseline or use the current Workcell as its source.
    pub fn load(&self, digest: &DigestId) -> Result<Value, Error> {
        let bytes = self.read_manifest(&format!("{}.manifest.json", digest.as_str()))?;
        let manifest = copy_manifest::verify(&bytes, digest)?;
        total(&manifest)?;
        for entry in manifest.entries() {
            if let Kind::File { size, sha256 } = &entry.kind {
                let mut file = self
                    .directory
                    .open_file(&format!("{}.blob", sha256.as_str()))?;
                hash_file(&mut file, *size, sha256)?;
            }
        }
        Ok(manifest.value().clone())
    }
}
