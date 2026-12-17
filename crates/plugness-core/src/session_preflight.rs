//! RT-SES steps 1–4. No host process or Ledger mutation occurs here.
use crate::{apply_backup, brief_runtime, source_reader};
use plugness_ir::{
    canonical,
    capability::{self, HostProfile, MechanismEvidence},
    fingerprint, snapshot,
};
use plugness_types::{DomainId, Level, Name, ProjectPath, Sha256};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct Error {
    pub step: u8,
    pub code: &'static str,
    pub reason: &'static str,
}
fn error(step: u8, code: &'static str, reason: &'static str) -> Error {
    Error { step, code, reason }
}
/// Observations obtained by the trusted host probe, never agent-supplied JSON.
/// Configuration/manifest digests bind the cache to the exact probe inputs.
pub struct Measurement<'a> {
    pub host: &'a str,
    pub binary_version: &'a str,
    pub manifest_digest: &'a Sha256,
    pub configuration_digest: &'a Sha256,
    pub measured_at: i64,
    pub levels: &'a BTreeMap<String, Level>,
    pub mechanisms: &'a BTreeMap<String, Vec<MechanismEvidence>>,
}
pub struct Request<'a> {
    pub root: &'a Path,
    pub snapshot: &'a Sha256,
    pub domain: &'a DomainId,
    pub blueprint: &'a Name,
    pub brief: &'a Name,
    pub brief_file: Option<&'a Path>,
    /// Brief document of a stored contract, from `brief_runtime::from_contract`.
    pub contract: Option<&'a Value>,
    pub profile: &'a HostProfile,
    pub manifest_digest: &'a Sha256,
    pub configuration_digest: &'a Sha256,
    pub host_version: &'a str,
    pub measurement: Measurement<'a>,
    pub now: i64,
}
/// Possession establishes only preflight, not a claimed/running session.
pub struct Prepared {
    root: PathBuf,
    ir: Value,
    snapshot: Sha256,
    golden_id: Option<String>,
    domain: DomainId,
    blueprint: Name,
    blueprint_hash: String,
    brief: brief_runtime::RenderedBrief,
    sources: source_reader::InputReport,
    host: String,
    host_version: String,
    levels: BTreeMap<String, Level>,
    manifest_digest: Sha256,
}
impl Prepared {
    pub(crate) fn golden_id(&self) -> Option<&str> {
        self.golden_id.as_deref()
    }

    pub(crate) fn matches_host_evidence(&self, evidence: &crate::host_probe::HostEvidence) -> bool {
        self.manifest_digest.as_str() == evidence.manifest_sha256
            && self.host == evidence.host
            && self.host_version == evidence.version
            && self.snapshot.as_str() == evidence.snapshot_sha256
            && self.levels == evidence.levels
    }

    pub fn host_version(&self) -> &str {
        &self.host_version
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn ir(&self) -> &Value {
        &self.ir
    }
    pub fn snapshot(&self) -> &Sha256 {
        &self.snapshot
    }
    pub fn domain(&self) -> &DomainId {
        &self.domain
    }
    pub fn blueprint(&self) -> &Name {
        &self.blueprint
    }
    pub fn blueprint_hash(&self) -> &str {
        &self.blueprint_hash
    }
    pub fn brief(&self) -> &brief_runtime::RenderedBrief {
        &self.brief
    }
    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn task_id(&self) -> &str {
        self.brief.values["task_id"]
            .as_str()
            .expect("validated task ID")
    }
    pub fn resolve_base_commit(&mut self, commit: &str) -> Result<(), Error> {
        self.brief
            .resolve_base_commit(commit)
            .map_err(|e| error(1, e.code, "base commit resolution failed"))
    }
    pub fn recheck(&self) -> Result<(), Error> {
        let report = source_reader::recheck(&self.root, &self.sources, 16 * 1024 * 1024)
            .map_err(|_| error(1, "PLG-9060", "source recheck failed"))?;
        if !report.failures.is_empty() || !report.changes.is_empty() {
            return Err(error(1, "PLG-9060", "sources changed"));
        }
        Ok(())
    }
    /// Bind caller-observed version/OS/workcell fields to the verified snapshot,
    /// Blueprint, Brief and measured host facts before hashing.
    pub fn fingerprint(&self, input: fingerprint::Input<'_>) -> Result<(Value, Sha256), Error> {
        self.fingerprint_with_knowledge(input, None)
    }
    pub(crate) fn fingerprint_with_knowledge(
        &self,
        mut input: fingerprint::Input<'_>,
        existing: Option<Option<i64>>,
    ) -> Result<(Value, Sha256), Error> {
        if input.plugness_version.is_none_or(|v| v.is_empty())
            || input.driver_version.is_none_or(|v| v.is_empty())
            || input.extension_code_hashes.is_none()
            || input.live_revision_at_start.is_none_or(|n| n < 0)
        {
            return Err(error(
                4,
                "PLG-9060",
                "required fingerprint observation missing",
            ));
        }
        if self.brief.values["base_commit"] == "HEAD" {
            return Err(error(4, "PLG-9060", "base commit is unresolved"));
        }
        if let Some(workcell) = &input.workcell {
            if !matches!(workcell.mode, "copy" | "worktree" | "none")
                || self.brief.values["base_commit"] != workcell.base_commit
                    && (workcell.mode, workcell.base_commit) != ("copy", "none")
            {
                return Err(error(4, "PLG-9060", "workcell fingerprint mismatch"));
            }
        }
        // Separate lifetime of owned local hash strings from caller input.
        input.blueprint_hash = None;
        input.snapshot_id = None;
        input.brief_hash = None;
        input.host = None;
        input.measured_levels = None;
        input.frontend = None;
        input.golden_id = None;
        let mut value = input
            .projection()
            .map_err(|_| error(4, "PLG-9060", "fingerprint projection failed"))?;
        let object = value.as_object_mut().unwrap();
        object.remove("scanner_version");
        let blueprint =
            crate::knowledge_index::resource(&self.ir, "Blueprint", self.blueprint.as_str())
                .map_err(|_| error(4, "PLG-7012", "knowledge configuration missing"))?;
        let mut connector_hashes = serde_json::Map::new();
        for resource in self.ir["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["kind"] == "Connector")
        {
            let name = resource["name"]
                .as_str()
                .ok_or_else(|| error(4, "PLG-8406", "connector name invalid"))?;
            let bound = resource["spec"]["tools"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| t["name"].as_str())
                .any(|t| {
                    let wire = format!("{name}__{t}");
                    crate::connector_service::declared_name(blueprint, &wire).is_some()
                });
            if !bound {
                continue;
            }
            let gateway = crate::connector_gateway::Gateway::load_from_snapshot(
                &self.root, &self.ir, resource,
            )
            .map_err(|_| error(4, "PLG-8406", "connector measurement failed"))?;
            connector_hashes.insert(name.into(), serde_json::json!(gateway.hash()));
        }
        object.insert(
            "connector_code_hashes".into(),
            Value::Object(connector_hashes),
        );
        if let Some(name) = blueprint["knowledge"].as_str() {
            let store =
                crate::sqlite_store::Store::open(&self.root, &self.domain, Default::default())
                    .map_err(|_| error(4, "PLG-7012", "index_missing"))?;
            let spec = crate::knowledge_index::resource(&self.ir, "Knowledge", name)
                .map_err(|_| error(4, "PLG-7012", "index_missing"))?;
            let mut spec = spec.clone();
            if let Some(version) = existing {
                spec["pin"] = serde_json::json!({"index_version":version.ok_or_else(||error(4,"PLG-7012","index_missing"))?});
            }
            let version = crate::knowledge_index::selected(&store, &self.domain, name, &spec)
                .map_err(|_| error(4, "PLG-7012", "index_missing"))?;
            object.insert("knowledge_index_version".into(), serde_json::json!(version));
        } else {
            object.remove("knowledge_index_version");
        }
        object.remove("price_table_version");
        if let Some(version) = blueprint["budget"]
            .as_str()
            .and_then(|name| crate::knowledge_index::resource(&self.ir, "Budget", name).ok())
            .and_then(|budget| budget["pricing"]["version"].as_str())
        {
            object.insert("price_table_version".into(), Value::String(version.into()));
        }
        if let Some(id) = &self.golden_id {
            object.insert("golden_id".into(), Value::String(id.clone()));
        }
        object.insert(
            "blueprint_hash".into(),
            Value::String(self.blueprint_hash.clone()),
        );
        object.insert(
            "snapshot_id".into(),
            Value::String(format!("sha256:{}", self.snapshot.as_str())),
        );
        object.insert(
            "brief_hash".into(),
            Value::String(self.brief.fingerprint_brief_hash.clone()),
        );
        object.insert(
            "host".into(),
            serde_json::json!({"name":self.host,"binary_version":self.host_version}),
        );
        let frontend = &self.ir["frontend"];
        object.insert("frontend".into(),serde_json::json!({"name":frontend["name"],"version":frontend["version"],"binary_sha256":frontend["binarySha256"]}));
        let measured = fingerprint::Input {
            measured_levels: Some(&self.levels),
            ..Default::default()
        }
        .projection()
        .map_err(|_| error(4, "PLG-9060", "measurement projection failed"))?;
        object.insert(
            "measured_levels".into(),
            measured["measured_levels"].clone(),
        );
        let bytes = canonical::to_vec(&value)
            .map_err(|_| error(4, "PLG-9060", "fingerprint hash failed"))?;
        Ok((value, canonical::sha256_hex(&bytes).parse().unwrap()))
    }
}
pub fn prepare(request: Request<'_>) -> Result<Prepared, Error> {
    prepare_inner(request, None)
}
/// Golden bytes replace configuration source reads, while retaining all domain,
/// brief, capability, measurement and fingerprint gates. A caller still needs
/// trusted host observations before a driver can start.
pub fn prepare_golden(
    request: Request<'_>,
    image: &crate::golden_image::Image,
) -> Result<Prepared, Error> {
    let checked = crate::golden_image::read(&image.bytes)
        .map_err(|_| error(1, "PLG-9060", "golden integrity failed"))?;
    if checked.id != image.id
        || checked.value["snapshotId"] != format!("sha256:{}", request.snapshot.as_str())
    {
        return Err(error(1, "PLG-9060", "golden identity mismatch"));
    }
    let mut prepared = prepare_inner(request, Some(checked.value["ir"].clone()))?;
    prepared.golden_id = Some(checked.id);
    Ok(prepared)
}
fn prepare_inner(request: Request<'_>, golden: Option<Value>) -> Result<Prepared, Error> {
    let root = plugness_platform::DirectoryBinding::open(request.root)
        .map_err(|_| error(1, "PLG-9060", "unsafe project root"))?;
    let read = |suffix: &str| -> Result<Vec<u8>, Error> {
        let path: ProjectPath = format!(
            ".plugness/state/snapshots/{}.{}",
            request.snapshot.as_str(),
            suffix
        )
        .parse()
        .unwrap();
        apply_backup::observe(
            root.path(),
            &path,
            plugness_types::parameters::defaults::IR_MAX_BYTES as u64,
        )
        .map_err(|_| error(1, "PLG-9060", "snapshot read failed"))?
        .ok_or_else(|| error(1, "PLG-9060", "snapshot missing"))
    };
    let frozen = golden.is_some();
    let snapshot_bytes = if let Some(ir) = &golden {
        snapshot::candidate(ir)
            .map_err(|_| error(1, "PLG-9060", "golden snapshot invalid"))?
            .bytes
    } else {
        read("json")?
    };
    let index =
        plugness_ir::index::SnapshotIndex::from_bytes(&snapshot_bytes, request.snapshot.as_str())
            .map_err(|_| error(1, "PLG-9060", "snapshot index failed"))?;
    let blueprint_hash = index
        .blueprint_hash(request.blueprint.as_str())
        .map_err(|_| error(1, "PLG-4003", "Blueprint closure missing"))?;
    let ir = if let Some(ir) = golden {
        ir
    } else {
        snapshot::restore_with_sidecar(
            &snapshot_bytes,
            &read("origin.json")?,
            request.snapshot.as_str(),
        )
        .map_err(|_| error(1, "PLG-9060", "snapshot integrity failed"))?
    };
    let resources = ir["resources"]
        .as_array()
        .ok_or_else(|| error(1, "PLG-9060", "resources missing"))?;
    let blueprint = resources
        .iter()
        .find(|r| r["kind"] == "Blueprint" && r["name"] == request.blueprint.as_str())
        .ok_or_else(|| error(1, "PLG-4003", "Blueprint missing"))?;
    let project = resources
        .iter()
        .find(|r| r["kind"] == "Project")
        .ok_or_else(|| error(1, "PLG-4003", "Project missing"))?;
    if !project["spec"]["domains"]
        .as_array()
        .is_some_and(|a| a.iter().any(|d| d["id"] == request.domain.as_str()))
        || !blueprint["spec"]["domains"]
            .as_array()
            .is_some_and(|a| a.iter().any(|d| d == request.domain.as_str()))
    {
        return Err(error(1, "PLG-4003", "Domain not allowed"));
    }
    let brief = brief_runtime::resolve(
        request.contract.unwrap_or(&ir),
        request.brief.as_str(),
        request.brief_file,
    )
        .map_err(|e| error(1, e.code, "Brief validation failed"))?;
    if !brief.values.get("task_id").is_some_and(Value::is_string) {
        return Err(error(1, "PLG-3105", "task_id missing"));
    }
    let sources = if frozen {
        source_reader::InputReport {
            observations: BTreeMap::new(),
            failures: BTreeMap::new(),
            changes: vec![],
        }
    } else {
        source_reader::check_compiled_inputs(root.path(), &ir["inputs"], 16 * 1024 * 1024)
            .map_err(|_| error(1, "PLG-9060", "source validation failed"))?
    };
    if !sources.failures.is_empty() || !sources.changes.is_empty() {
        return Err(error(1, "PLG-9060", "sources changed"));
    }
    let required = capability::required_levels(&ir, request.blueprint.as_str())
        .map_err(|_| error(2, "PLG-7001", "capability plan failed"))?;
    for (component, level) in &required {
        if let Some(level) = level {
            if request
                .profile
                .achievable
                .get(*component)
                .is_none_or(|a| a < level)
            {
                return Err(error(2, "PLG-7001", "required capability unavailable"));
            }
        }
    }
    let m = &request.measurement;
    if !crate::session_store::time(request.now)
        || !crate::session_store::time(m.measured_at)
        || m.measured_at > request.now
        || request.now - m.measured_at > 900_000
        || m.host != request.profile.host
        || m.binary_version != request.host_version
        || m.manifest_digest != request.manifest_digest
        || m.configuration_digest != request.configuration_digest
    {
        return Err(error(
            3,
            "PLG-7002",
            "probe cache binding or freshness failed",
        ));
    }
    for (component, level) in &required {
        if let Some(level) = level {
            if m.levels.get(*component).is_none_or(|a| a < level) {
                return Err(error(
                    3,
                    "PLG-7002",
                    "required measurement missing or insufficient",
                ));
            }
        }
    }
    let mut assessment = capability::assess(
        &ir,
        request.blueprint.as_str(),
        Some(request.profile),
        Some(request.host_version),
        m.levels,
        &brief.text,
    )
    .map_err(|_| error(3, "PLG-7002", "host assessment failed"))?;
    assessment
        .assess_controls(m.mechanisms)
        .map_err(|_| error(3, "PLG-7002", "control assessment failed"))?;
    if assessment.diagnostic_counts().errors > 0 {
        return Err(error(3, "PLG-7002", "host assessment rejected"));
    }
    Ok(Prepared {
        manifest_digest: request.manifest_digest.clone(),
        root: root.path().to_owned(),
        ir,
        snapshot: request.snapshot.clone(),
        golden_id: None,
        domain: request.domain.clone(),
        blueprint: request.blueprint.clone(),
        blueprint_hash,
        brief,
        sources,
        host: m.host.into(),
        host_version: m.binary_version.into(),
        levels: m.levels.clone(),
    })
}
pub fn new_session_id(fingerprint: &Sha256) -> Result<String, Error> {
    let mut random = [0u8; 4];
    getrandom::fill(&mut random).map_err(|_| error(4, "PLG-9060", "OS randomness unavailable"))?;
    Ok(format!(
        "s-{}-{:02x}{:02x}{:02x}{:02x}",
        &fingerprint.as_str()[..12],
        random[0],
        random[1],
        random[2],
        random[3]
    ))
}
