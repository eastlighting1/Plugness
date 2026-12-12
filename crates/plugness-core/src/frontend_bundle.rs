//! Release lock generation from actual frontend artifacts, never placeholder hashes.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs::File, io::Read, path::PathBuf};
#[derive(Debug)]
pub struct Artifact {
    pub name: String,
    pub version: String,
    pub platform: String,
    pub path: PathBuf,
}
#[derive(Debug)]
pub enum Error {
    InvalidArtifact,
    MissingFrontend,
    Io(std::io::Error),
}
pub fn lock(artifacts: &[Artifact]) -> Result<Value, Error> {
    let mut entries = Vec::new();
    let mut identities = BTreeSet::new();
    let mut platforms = BTreeSet::new();
    for artifact in artifacts {
        if !["yaml", "onto"].contains(&artifact.name.as_str())
            || !identities.insert((&artifact.name, &artifact.platform))
        {
            return Err(Error::InvalidArtifact);
        }
        let metadata = std::fs::symlink_metadata(&artifact.path).map_err(Error::Io)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() == 0 {
            return Err(Error::InvalidArtifact);
        }
        let mut file = File::open(&artifact.path).map_err(Error::Io)?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 65536];
        loop {
            let count = file.read(&mut buffer).map_err(Error::Io)?;
            if count == 0 {
                break;
            }
            hasher.update(&buffer[..count]);
        }
        platforms.insert(&artifact.platform);
        entries.push(json!({"name":artifact.name,"version":artifact.version,"platform":artifact.platform,"sha256":format!("{:x}",hasher.finalize())}));
    }
    if platforms.is_empty()
        || platforms.iter().any(|p| {
            !identities.contains(&(&"yaml".to_owned(), *p))
                || !identities.contains(&(&"onto".to_owned(), *p))
        })
    {
        return Err(Error::MissingFrontend);
    }
    entries.sort_by_key(|v| {
        (
            v["name"].as_str().unwrap().to_owned(),
            v["platform"].as_str().unwrap().to_owned(),
        )
    });
    let value = json!({"formatVersion":1,"frontends":entries});
    crate::frontend_lock::Lock::parse(
        &serde_json::to_vec(&value).map_err(|_| Error::InvalidArtifact)?,
    )
    .map_err(|_| Error::InvalidArtifact)?;
    Ok(value)
}
