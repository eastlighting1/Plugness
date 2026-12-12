//! Hook freshness observations: metadata only, never source content or hashing.
use plugness_ir::{
    freshness::{self, Observation, StaleInput},
    snapshot::FileStamp,
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug)]
pub enum Error {
    Inputs(&'static str),
    Root(io::Error),
}

pub(crate) fn epoch_millis(time: SystemTime) -> Option<i64> {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_millis()).ok(),
        Err(error) => {
            // Floor before the epoch rather than truncating a negative fraction.
            let magnitude = error.duration().as_nanos().div_ceil(1_000_000);
            i64::try_from(-(i128::try_from(magnitude).ok()?)).ok()
        }
    }
}

fn observe(root: &Path, relative: &str) -> Observation {
    let resolved = match fs::canonicalize(root.join(relative)) {
        Ok(path) if path.starts_with(root) => path,
        Ok(_) => return Observation::Unreadable,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Observation::Missing,
        Err(_) => return Observation::Unreadable,
    };
    let metadata = match fs::metadata(resolved) {
        Ok(metadata) if metadata.is_file() => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Observation::Missing,
        _ => return Observation::Unreadable,
    };
    let Some(mtime_ms) = metadata.modified().ok().and_then(epoch_millis) else {
        return Observation::Unreadable;
    };
    Observation::Present(FileStamp {
        size: metadata.len(),
        mtime_ms,
    })
}

/// Validate the complete sidecar input list before filesystem access, skip pack
/// URIs, then gather one stat per file. Resolved links outside the project are
/// unreadable. This check is an observation, not a race-proof path sandbox.
pub fn observations(
    project_root: &Path,
    inputs: &Value,
) -> Result<BTreeMap<String, Observation>, Error> {
    freshness::check(inputs, &BTreeMap::new()).map_err(Error::Inputs)?;
    let root = fs::canonicalize(project_root).map_err(Error::Root)?;
    if !root.is_dir() {
        return Err(Error::Root(io::Error::new(
            io::ErrorKind::InvalidInput,
            "project root is not a directory",
        )));
    }
    let mut result = BTreeMap::new();
    for input in inputs.as_array().expect("validated inputs") {
        let path = input["path"].as_str().expect("validated path");
        if !path.starts_with("plugness:pack/") {
            result.insert(path.to_owned(), observe(&root, path));
        }
    }
    Ok(result)
}

pub fn check(project_root: &Path, inputs: &Value) -> Result<Vec<StaleInput>, Error> {
    let observed = observations(project_root, inputs)?;
    freshness::check(inputs, &observed).map_err(Error::Inputs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn timestamp_conversion_floors_signed_milliseconds() {
        use std::time::Duration;
        assert_eq!(epoch_millis(UNIX_EPOCH), Some(0));
        assert_eq!(
            epoch_millis(UNIX_EPOCH + Duration::from_nanos(1_999_999)),
            Some(1)
        );
        assert_eq!(
            epoch_millis(UNIX_EPOCH - Duration::from_nanos(100)),
            Some(-1)
        );
        assert_eq!(
            epoch_millis(UNIX_EPOCH - Duration::from_millis(2)),
            Some(-2)
        );
    }

    #[test]
    fn real_stats_detect_changed_missing_and_nonfile_inputs_without_parsing_content() {
        let root = std::env::temp_dir().join(format!("plugness-stats-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        fs::write(root.join("source.json"), [0xff, 0xfe]).unwrap();
        fs::create_dir(root.join("folder")).unwrap();
        let mut inputs = json!([
            {"path":"source.json","size":0,"mtimeMs":0},
            {"path":"missing.json","size":0,"mtimeMs":0},
            {"path":"folder","size":0,"mtimeMs":0},
            {"path":"plugness:pack/starter@1"}
        ]);
        let observed = observations(&root, &inputs).unwrap();
        assert_eq!(observed.len(), 3);
        let Observation::Present(stamp) = observed["source.json"] else {
            panic!("missing metadata")
        };
        inputs[0]["size"] = json!(stamp.size);
        inputs[0]["mtimeMs"] = json!(stamp.mtime_ms);
        let issues = check(&root, &inputs).unwrap();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].reason, freshness::StaleReason::Missing);
        assert_eq!(issues[1].reason, freshness::StaleReason::Unreadable);
        fs::write(root.join("source.json"), b"changed length").unwrap();
        assert!(matches!(
            check(&root, &inputs).unwrap()[0].reason,
            freshness::StaleReason::Changed { size: true, .. }
        ));
        inputs[0]["path"] = json!("../outside");
        assert!(matches!(
            observations(&root, &inputs),
            Err(Error::Inputs(_))
        ));
    }
}
