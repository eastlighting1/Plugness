//! Sealed source/code observations for a prepared candidate, not plan acceptance.
//! An older or absent active reference is valid; its baseline detects publishers.
use crate::{active_reference, extension_code, source_reader};
use plugness_ir::{
    pinning::{CodeHash, PinStatus},
    snapshot,
};
use plugness_types::Sha256;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Candidate(snapshot::CandidateError),
    CandidateMismatch,
    Evidence(&'static str),
    SourcesChanged,
    ExtensionsChanged,
    Active(active_reference::Error),
    ActiveChanged,
}
pub struct Seal {
    root: PathBuf,
    expected: Sha256,
    document: Value,
    sources: source_reader::InputReport,
    extension_hashes: BTreeMap<String, CodeHash>,
    extension_limits: extension_code::Limits,
    max_source_bytes: u64,
    active: Option<Sha256>,
    frozen: bool,
}
/// A missing pin is only a warning (CHK-6021): the seal itself holds the hash of
/// the code that was seen. A Golden image has no authoring sources to fall back
/// on, so there every extension needs its pin.
fn usable(report: &extension_code::Report, frozen: bool) -> bool {
    report.failures.is_empty()
        && report.pins.iter().all(|pin| match pin.status {
            PinStatus::Matched { .. } => true,
            PinStatus::Unpinned { .. } => !frozen,
            _ => false,
        })
}
pub fn capture(
    root: &Path,
    document: &Value,
    expected: &Sha256,
    max_source_bytes: u64,
    extension_limits: extension_code::Limits,
    classify: impl Fn(&str, &[u8]) -> bool,
) -> Result<Seal, Error> {
    capture_inner(root,document,expected,max_source_bytes,extension_limits,classify,false)
}
/// Only a revalidated content-addressed Golden image can bypass authoring inputs.
/// Runtime extension code and the active-reference baseline remain checked.
pub fn capture_golden(root:&Path,image:&crate::golden_image::Image,expected:&Sha256,extension_limits:extension_code::Limits,classify:impl Fn(&str,&[u8])->bool)->Result<Seal,Error>{
    let checked=crate::golden_image::read(&image.bytes).map_err(|_|Error::Evidence("golden integrity"))?;
    if checked.id!=image.id || checked.value["snapshotId"]!=format!("sha256:{}",expected.as_str()){return Err(Error::CandidateMismatch)}
    capture_inner(root,&checked.value["ir"],expected,0,extension_limits,classify,true)
}
fn capture_inner(root:&Path,document:&Value,expected:&Sha256,max_source_bytes:u64,extension_limits:extension_code::Limits,classify:impl Fn(&str,&[u8])->bool,frozen:bool)->Result<Seal,Error>{
    let root = root.canonicalize().map_err(Error::Io)?;
    if !root.is_dir() {
        return Err(Error::Evidence("project root is not a directory"));
    }
    let candidate = snapshot::candidate(document).map_err(Error::Candidate)?;
    if candidate.id != format!("sha256:{}", expected.as_str()) {
        return Err(Error::CandidateMismatch);
    }
    let document = candidate.normalized.value;
    let active = active_reference::read(&root).map_err(Error::Active)?;
    let sources = if frozen {source_reader::InputReport{observations:BTreeMap::new(),failures:BTreeMap::new(),changes:vec![]}} else {
        source_reader::check_compiled_inputs(&root, &document["inputs"], max_source_bytes).map_err(Error::Evidence)?
    };
    if !sources.failures.is_empty() || !sources.changes.is_empty() {
        return Err(Error::SourcesChanged);
    }
    let extensions = extension_code::inspect(&root, &document, extension_limits, classify)
        .map_err(Error::Evidence)?;
    if !usable(&extensions, frozen) {
        return Err(Error::ExtensionsChanged);
    }
    if active_reference::read(&root).map_err(Error::Active)? != active {
        return Err(Error::ActiveChanged);
    }
    Ok(Seal {
        root,
        expected: expected.clone(),
        document,
        sources,
        extension_hashes: extensions.hashes,
        extension_limits,
        max_source_bytes,
        active,
        frozen,
    })
}
impl Seal {
    pub fn matches(&self, root: &Path, snapshot: &Sha256) -> bool {
        snapshot == &self.expected && root.canonicalize().is_ok_and(|root| root == self.root)
    }
    /// Recheck raw input hashes/stamps, normalized extension code hashes and
    /// active-reference baseline. Does not compile or publish anything.
    pub fn recheck(&self, classify: impl Fn(&str, &[u8]) -> bool) -> Result<(), Error> {
        if active_reference::read(&self.root).map_err(Error::Active)? != self.active {
            return Err(Error::ActiveChanged);
        }
        let sources = source_reader::recheck(&self.root, &self.sources, self.max_source_bytes)
            .map_err(Error::Evidence)?;
        if !sources.failures.is_empty() || !sources.changes.is_empty() {
            return Err(Error::SourcesChanged);
        }
        let extensions =
            extension_code::inspect(&self.root, &self.document, self.extension_limits, classify)
                .map_err(Error::Evidence)?;
        if !usable(&extensions, self.frozen) || extensions.hashes != self.extension_hashes {
            return Err(Error::ExtensionsChanged);
        }
        if active_reference::read(&self.root).map_err(Error::Active)? != self.active {
            return Err(Error::ActiveChanged);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::{canonical, document};
    use serde_json::json;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "plugness-apply-evidence-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn value() -> Value {
        json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[{"path":"config.yaml","sha256":canonical::sha256_hex(b"source")}],"resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]})
    }
    fn normalized(value: &Value) -> (Value, Sha256) {
        let document = document::normalize_direct_ir(value, &"config.yaml".parse().unwrap())
            .unwrap()
            .value;
        let candidate = snapshot::candidate(&document).unwrap();
        let id = candidate
            .id
            .strip_prefix("sha256:")
            .unwrap()
            .parse()
            .unwrap();
        (document, id)
    }
    fn limits() -> extension_code::Limits {
        extension_code::Limits {
            max_entries: 100,
            max_bytes: 4096,
        }
    }
    #[test]
    fn first_apply_and_older_active_are_valid_without_publication() {
        let root = Root::new();
        fs::write(root.0.join("config.yaml"), b"source").unwrap();
        let (document, id) = normalized(&value());
        let seal = capture(&root.0, &document, &id, 4096, limits(), |_, _| true).unwrap();
        assert!(seal.matches(&root.0, &id));
        seal.recheck(|_, _| true).unwrap();
        assert!(!root.0.join(".plugness").exists());
        fs::create_dir_all(root.0.join(".plugness/state")).unwrap();
        let older = "b".repeat(64).parse().unwrap();
        active_reference::replace(&root.0, &older).unwrap();
        let seal = capture(&root.0, &document, &id, 4096, limits(), |_, _| true).unwrap();
        seal.recheck(|_, _| true).unwrap();
        assert_eq!(active_reference::read(&root.0).unwrap(), Some(older));
        assert!(!seal.matches(&root.0, &"c".repeat(64).parse().unwrap()));
    }
    #[test]
    fn changed_inputs_are_rejected_even_when_candidate_resources_stay_equal() {
        let root = Root::new();
        fs::write(root.0.join("config.yaml"), b"source").unwrap();
        let (document, id) = normalized(&value());
        let seal = capture(&root.0, &document, &id, 4096, limits(), |_, _| true).unwrap();
        fs::write(root.0.join("config.yaml"), b"edited").unwrap();
        assert!(matches!(
            seal.recheck(|_, _| true),
            Err(Error::SourcesChanged)
        ));
        assert!(matches!(
            capture(&root.0, &document, &id, 4096, limits(), |_, _| true),
            Err(Error::SourcesChanged)
        ));
        assert!(matches!(
            capture(
                &root.0,
                &document,
                &"c".repeat(64).parse().unwrap(),
                4096,
                limits(),
                |_, _| true
            ),
            Err(Error::CandidateMismatch)
        ));
    }
    #[test]
    fn competing_active_reference_change_is_detected_without_candidate_equality_rule() {
        let root = Root::new();
        fs::write(root.0.join("config.yaml"), b"source").unwrap();
        let (document, id) = normalized(&value());
        let seal = capture(&root.0, &document, &id, 4096, limits(), |_, _| true).unwrap();
        fs::create_dir_all(root.0.join(".plugness/state")).unwrap();
        active_reference::replace(&root.0, &id).unwrap();
        assert!(matches!(
            seal.recheck(|_, _| true),
            Err(Error::ActiveChanged)
        ));
    }
    #[test]
    fn extension_code_must_remain_identical_and_an_image_needs_a_pin() {
        let root = Root::new();
        fs::write(root.0.join("config.yaml"), b"source").unwrap();
        fs::create_dir_all(root.0.join("plugness_ext/rule")).unwrap();
        fs::write(root.0.join("plugness_ext/rule/main.py"), b"pass\n").unwrap();
        let mut value = value();
        value["resources"].as_array_mut().unwrap().push(json!({"kind":"Extension","name":"rule","spec":{"type":"rule","run":["python","main.py"],"timeout":"1s","protocol":1}}));
        let (document, id) = normalized(&value);
        let seal = capture(&root.0, &document, &id, 4096, limits(), |_, _| true).unwrap();
        seal.recheck(|_, _| true).unwrap();
        fs::write(root.0.join("plugness_ext/rule/main.py"), b"other\n").unwrap();
        assert!(matches!(
            seal.recheck(|_, _| true),
            Err(Error::ExtensionsChanged)
        ));
        fs::write(root.0.join("plugness_ext/rule/main.py"), b"pass\n").unwrap();
        let code =
            extension_code::hash_tree(&root.0, &"rule".parse().unwrap(), limits(), |_, _| true)
                .unwrap();
        value["resources"][1]["spec"]["code_sha256"] = json!(code.sha256);
        let (document, id) = normalized(&value);
        let seal = capture(&root.0, &document, &id, 4096, limits(), |_, _| true).unwrap();
        seal.recheck(|_, _| true).unwrap();
        fs::write(root.0.join("plugness_ext/rule/main.py"), b"fail\n").unwrap();
        assert!(matches!(
            seal.recheck(|_, _| true),
            Err(Error::ExtensionsChanged)
        ));
    }
    #[test]
    fn golden_seal_never_opens_missing_authoring_inputs_or_weakens_normal_seal(){
        let root=Root::new();let (document,id)=normalized(&value());
        let image=crate::golden_image::build(document.clone(),json!({"lockVersion":1,"packs":[]}),json!({"formatVersion":1,"frontends":[{"name":"ir","version":"0.1.0","platform":"windows-x64","sha256":"a".repeat(64)}]}),"1".into(),vec![]).unwrap();
        assert!(!root.0.join("config.yaml").exists());
        let seal=capture_golden(&root.0,&image,&id,limits(),|_,_|true).unwrap();seal.recheck(|_,_|true).unwrap();
        assert!(capture(&root.0,&document,&id,4096,limits(),|_,_|true).is_err());
        assert!(!root.0.join(".plugness/state/active.json").exists());
        fs::create_dir_all(root.0.join(".plugness/state")).unwrap();active_reference::replace(&root.0,&id).unwrap();
        assert!(matches!(seal.recheck(|_,_|true),Err(Error::ActiveChanged)));
        let mut changed=image.clone();changed.bytes.push(b' ');
        assert!(capture_golden(&root.0,&changed,&id,limits(),|_,_|true).is_err());
    }

}
