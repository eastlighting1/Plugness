//! Core-owned conversion publication and mandatory compile-after-export check.
use crate::{
    frontend_files::{Operation, ResultFiles},
    frontend_publish,
};
use serde_json::Value;
use std::path::Path;
#[derive(Debug)]
pub enum Error {
    NonemptyOutput,
    Io(std::io::Error),
    InvalidSource,
    Publication(frontend_publish::Error),
    Compile(String),
    RoundtripMismatch { expected: String, actual: String },
}
#[derive(Debug)]
pub struct Report {
    pub snapshot_id: String,
    pub roundtrip_verified: bool,
    pub files: Vec<String>,
}
/// `compile` must invoke the destination frontend on the written directory and
/// apply the same core validation gates as the source. No target identity is faked.
pub fn publish_and_verify<F>(
    source: &Value,
    out: &Path,
    files: &ResultFiles,
    max_bytes: u64,
    compile: F,
) -> Result<Report, Error>
where
    F: FnOnce(&Path) -> Result<Value, String>,
{
    let expected = plugness_ir::snapshot::candidate(source)
        .map_err(|_| Error::InvalidSource)?
        .id;
    let metadata = std::fs::symlink_metadata(out).map_err(Error::Io)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(Error::NonemptyOutput);
    }
    if std::fs::read_dir(out).map_err(Error::Io)?.next().is_some() {
        return Err(Error::NonemptyOutput);
    }
    if files.files.is_empty() {
        return Err(Error::InvalidSource);
    }
    let out = &out.canonicalize().map_err(Error::Io)?;
    let prepared = frontend_publish::prepare(out, Operation::Export, files, max_bytes)
        .map_err(Error::Publication)?;
    let paths = prepared.changed_paths().map(str::to_owned).collect();
    let report = prepared
        .commit(frontend_publish::Intent {
            confirmed: true,
            write: true,
            force: false,
        })
        .map_err(Error::Publication)?;
    if let Some(failure) = report.failure {
        return Err(Error::Publication(failure));
    }
    let result = compile(out).map_err(Error::Compile)?;
    let actual = plugness_ir::snapshot::candidate(&result)
        .map_err(|_| Error::Compile("invalid destination IR".into()))?
        .id;
    if expected != actual {
        return Err(Error::RoundtripMismatch { expected, actual });
    }
    Ok(Report {
        snapshot_id: expected,
        roundtrip_verified: true,
        files: paths,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn ir() -> Value {
        json!({"irVersion":"plugness.dev/ir/v1alpha1","frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]})
    }
    #[test]
    fn publication_requires_empty_output_and_verified_destination() {
        let root = std::env::temp_dir().join(format!("plugness-convert-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let files=crate::frontend_files::parse(Operation::Export,&json!({"files":[{"path":"plugness.yaml","content":"kind: Project\n"}],"diagnostics":[]}),"iac").unwrap();
        let result = publish_and_verify(&ir(), &root, &files, 1024, |out| {
            assert!(out.join("plugness.yaml").is_file());
            let mut target = ir();
            target["frontend"]["version"] = json!("0.2.0");
            Ok(target)
        })
        .unwrap();
        assert!(result.roundtrip_verified);
        assert!(matches!(
            publish_and_verify(&ir(), &root, &files, 1024, |_| panic!(
                "must not compile nonempty output"
            )),
            Err(Error::NonemptyOutput)
        ));
        std::fs::remove_file(root.join("plugness.yaml")).unwrap();
        assert!(matches!(
            publish_and_verify(&ir(), &root, &files, 1024, |_| {
                let mut target = ir();
                target["resources"][0]["spec"]["classes"]["standard"]["model"] = json!("different");
                Ok(target)
            }),
            Err(Error::RoundtripMismatch { .. })
        ));
        std::fs::remove_dir_all(root).unwrap();
    }
}
