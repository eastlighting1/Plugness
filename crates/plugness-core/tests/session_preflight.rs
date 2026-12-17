use plugness_core::{
    session_preflight::{self, Measurement, Request},
    snapshot_publication::{self, Artifacts},
};
use plugness_ir::{
    capability::{HostProfile, MechanismEvidence, ProbeResult},
    document, fingerprint, snapshot,
};
use plugness_types::{DomainId, Level, Name, Sha256};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    runtime_brief: PathBuf,
    digest: Sha256,
    manifest: Sha256,
    configuration: Sha256,
    domain: DomainId,
    blueprint: Name,
    brief: Name,
    profile: HostProfile,
    levels: BTreeMap<String, Level>,
    mechanisms: BTreeMap<String, Vec<MechanismEvidence>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
impl Fixture {
    fn new() -> Self {
        let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/preflight-tests");
        fs::create_dir_all(&parent).unwrap();
        let root = parent.canonicalize().unwrap().join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("input.txt"), b"source").unwrap();
        let raw = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[{"path":"input.txt","sha256":plugness_ir::canonical::sha256_hex(b"source")}],"resources":[
          {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"model","max_turns":10}}}},
          {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":["Read"],"domains":["default"],"shield":[]}},
          {"kind":"Brief","name":"template","spec":{"template":"{{goal}} {{base_commit}}","types":{"done_criteria":"list"}}},
          {"kind":"Brief","name":"job","spec":{"from":"template","values":{"task_id":"task-1","goal":"Test","done_criteria":["Pass"],"base_commit":"HEAD"}}}
        ]});
        let normalized =
            document::normalize_direct_ir(&raw, &"fixture.json".parse().unwrap()).unwrap();
        let runtime_brief = root.join("runtime-brief.json");
        fs::write(&runtime_brief,json!({"apiVersion":"plugness/v1alpha1","kind":"Brief","metadata":{"name":"job"},"spec":raw["resources"][3]["spec"]}).to_string()).unwrap();
        let metadata = fs::metadata(root.join("input.txt")).unwrap();
        let stamps = BTreeMap::from([(
            "input.txt".into(),
            snapshot::FileStamp {
                size: metadata.len(),
                mtime_ms: metadata
                    .modified()
                    .unwrap()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as i64,
            },
        )]);
        let artifacts =
            Artifacts::from_candidate(snapshot::candidate(&normalized.value).unwrap(), &stamps)
                .unwrap();
        snapshot_publication::publish(&root, &artifacts).unwrap();
        let levels: BTreeMap<String, Level> = BTreeMap::from([
            ("EGR".into(), Level::L1),
            ("FNC".into(), Level::L1),
            ("POL".into(), Level::L1),
        ]);
        let mechanisms = levels
            .keys()
            .map(|name| {
                (
                    name.clone(),
                    vec![MechanismEvidence {
                        name: "synthetic-test-observation".into(),
                        instruction_only: false,
                        probe: ProbeResult::Passed,
                    }],
                )
            })
            .collect();
        Self {
            root,
            runtime_brief,
            digest: artifacts.digest().clone(),
            manifest: "b".repeat(64).parse().unwrap(),
            configuration: "c".repeat(64).parse().unwrap(),
            domain: "default".parse().unwrap(),
            blueprint: "worker".parse().unwrap(),
            brief: "job".parse().unwrap(),
            profile: HostProfile {
                host: "claude".into(),
                version_range: plugness_ir::version::Range::new(None, None).unwrap(),
                achievable: levels.clone(),
                hook_timeout: None,
                tools: BTreeSet::from(["Read".into()]),
                instruction_limit: 65536,
            },
            levels,
            mechanisms,
        }
    }
    fn request(&self) -> Request<'_> {
        Request {
            root: &self.root,
            snapshot: &self.digest,
            domain: &self.domain,
            blueprint: &self.blueprint,
            brief: &self.brief,
            brief_file: Some(&self.runtime_brief),
            contract: None,
            profile: &self.profile,
            manifest_digest: &self.manifest,
            configuration_digest: &self.configuration,
            host_version: "1.0.0",
            measurement: Measurement {
                host: "claude",
                binary_version: "1.0.0",
                manifest_digest: &self.manifest,
                configuration_digest: &self.configuration,
                measured_at: 1000,
                levels: &self.levels,
                mechanisms: &self.mechanisms,
            },
            now: 1000,
        }
    }
}
#[test]
fn stale_unbound_or_missing_measurements_never_prepare() {
    let fixture = Fixture::new();
    let mut request = fixture.request();
    request.now = 901001;
    assert_eq!(session_preflight::prepare(request).err().unwrap().step, 3);
    let mut request = fixture.request();
    request.measurement.manifest_digest = &fixture.configuration;
    assert_eq!(session_preflight::prepare(request).err().unwrap().step, 3);
    let empty = BTreeMap::new();
    let mut request = fixture.request();
    request.measurement.levels = &empty;
    assert_eq!(session_preflight::prepare(request).err().unwrap().step, 3);
    let mut request = fixture.request();
    let no_mechanisms = empty_mechanisms();
    request.measurement.mechanisms = &no_mechanisms;
    assert_eq!(session_preflight::prepare(request).err().unwrap().step, 3);
}
fn empty_mechanisms() -> BTreeMap<String, Vec<MechanismEvidence>> {
    BTreeMap::new()
}
#[test]
fn golden_preflight_uses_frozen_sources_but_preserves_measurement_gates() {
    let fixture = Fixture::new();
    let ir = plugness_core::snapshot_store::load_artifacts(&fixture.root, &fixture.digest).unwrap();
    let frontend = &ir["frontend"];
    let lock = json!({"formatVersion":1,"frontends":[{"name":frontend["name"],"version":frontend["version"],"platform":plugness_core::frontend_launch::platform().unwrap(),"sha256":frontend["binarySha256"]}]});
    let image = plugness_core::golden_image::build(
        ir,
        json!({"lockVersion":1,"packs":[]}),
        lock,
        "test-only-manifest".into(),
        vec![],
    )
    .unwrap();
    fs::remove_file(fixture.root.join("input.txt")).unwrap();
    fs::remove_dir_all(fixture.root.join(".plugness/state/snapshots")).unwrap();
    let prepared = session_preflight::prepare_golden(fixture.request(), &image).unwrap();
    prepared.recheck().unwrap();
    assert_eq!(prepared.snapshot(), &fixture.digest);
    let empty = BTreeMap::new();
    let mut request = fixture.request();
    request.measurement.levels = &empty;
    assert_eq!(
        session_preflight::prepare_golden(request, &image)
            .err()
            .unwrap()
            .step,
        3
    );
    let mut forged = image;
    forged.id = format!("sha256:{}", "0".repeat(64));
    assert_eq!(
        session_preflight::prepare_golden(fixture.request(), &forged)
            .err()
            .unwrap()
            .step,
        1
    );
}
#[test]
fn immutable_snapshot_fingerprint_uses_closure_and_resolved_brief() {
    let fixture = Fixture::new();
    let mut prepared = session_preflight::prepare(fixture.request()).unwrap();
    assert!(prepared.fingerprint(fingerprint::Input::default()).is_err());
    let hashes = BTreeMap::new();
    let input = || fingerprint::Input {
        plugness_version: Some("0.1.0"),
        driver_version: Some("1.0.0"),
        extension_code_hashes: Some(&hashes),
        live_revision_at_start: Some(0),
        ..Default::default()
    };
    assert!(prepared.fingerprint(input()).is_err());
    let commit = "d".repeat(40);
    prepared.resolve_base_commit(&commit).unwrap();
    assert!(prepared.brief().text.contains(&commit));
    assert!(prepared.resolve_base_commit(&"e".repeat(40)).is_err());
    let (value, hash) = prepared.fingerprint(input()).unwrap();
    let stored = fs::read(fixture.root.join(format!(
        ".plugness/state/snapshots/{}.json",
        fixture.digest.as_str()
    )))
    .unwrap();
    let expected = plugness_ir::index::SnapshotIndex::from_bytes(&stored, fixture.digest.as_str())
        .unwrap()
        .blueprint_hash("worker")
        .unwrap();
    assert_eq!(value["blueprint_hash"], expected);
    assert_eq!(value["frontend"]["binary_sha256"], "a".repeat(64));
    assert_eq!(value["brief_hash"], prepared.brief().fingerprint_brief_hash);
    assert_eq!(
        hash.as_str(),
        plugness_ir::canonical::sha256_hex(&plugness_ir::canonical::to_vec(&value).unwrap())
    );
    prepared.recheck().unwrap();
    fs::write(fixture.root.join("input.txt"), "changed").unwrap();
    assert!(prepared.recheck().is_err());
    assert_eq!(
        session_preflight::prepare(fixture.request())
            .err()
            .unwrap()
            .step,
        1
    );
}
#[test]
fn foreign_domain_and_corrupt_snapshot_refuse_before_host_work() {
    let fixture = Fixture::new();
    let other = "other".parse().unwrap();
    let mut request = fixture.request();
    request.domain = &other;
    assert_eq!(session_preflight::prepare(request).err().unwrap().step, 1);
    fs::write(
        fixture.root.join(format!(
            ".plugness/state/snapshots/{}.json",
            fixture.digest.as_str()
        )),
        "{}",
    )
    .unwrap();
    assert_eq!(
        session_preflight::prepare(fixture.request())
            .err()
            .unwrap()
            .step,
        1
    );
}
