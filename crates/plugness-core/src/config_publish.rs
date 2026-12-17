//! Host-independent validation-to-publication boundary. Plan results and public
//! inspection reports cannot construct the sealed, single-use checked value.
use crate::{
    config_inspection::{Context, Outcome},
    config_load, config_prepare, extension_code, snapshot_publication, source_reader,
};
use plugness_ir::{input_extractors::Table, pinning::CodeHash, semantic, snapshot};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

pub enum Check {
    Rejected(config_prepare::Report),
    Pending(config_prepare::Report),
    Ready(Box<Checked>),
}
pub struct Checked {
    root: PathBuf,
    artifacts: snapshot_publication::Artifacts,
    document: serde_json::Value,
    sources: source_reader::InputReport,
    extension_hashes: BTreeMap<String, CodeHash>,
    extension_limits: extension_code::Limits,
    max_source_bytes: u64,
    report: config_prepare::Report,
    reproduced: Option<bool>,
}
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Inspection(config_load::Error),
    Preparation(config_prepare::Error),
    Evidence(&'static str),
    Artifacts(snapshot_publication::PrepareError),
    SourcesChanged,
    ExtensionsChanged,
    Publication(snapshot_publication::PublishError),
}

/// Run a fresh load internally. Caller classifications can extend, but cannot
/// remove, the catalog's baseline write/shell classifications. Only configured
/// extraction implementations can resolve unknown path/url support here.
pub fn check(
    source: config_load::Request<'_>,
    host_tools: &BTreeSet<String>,
    extra_classes: &semantic::ToolClasses,
    extractors: Option<&Table>,
    extension_limits: extension_code::Limits,
    classify_text: impl Fn(&str, &[u8]) -> bool,
) -> Result<Check, Error> {
    let root = std::fs::canonicalize(source.project_root).map_err(Error::Io)?;
    let max_source_bytes = source
        .max_source_bytes
        .max(plugness_ir::document::MAX_IR_BYTES as u64);
    let mut classes = semantic::ToolClasses::default();
    classes.write.extend(extra_classes.write.iter().cloned());
    classes.shell.extend(extra_classes.shell.iter().cloned());
    let inventory = extractors.map(Table::inventory);
    let support = inventory.map(|inventory| semantic::Extractors {
        path_tools: inventory.path_tools,
        url_tools: inventory.url_tools,
    });
    let context = Context {
        host_tools,
        classes: &classes,
        extractors: support.as_ref(),
    };
    let inspection = config_load::inspect(
        &context,
        config_load::Request {
            project_root: &root,
            ..source
        },
    )
    .map_err(Error::Inspection)?;
    let mut report = inspection
        .prepare(
            config_prepare::Request {
                mode: config_prepare::Mode::Build,
                frontend: "ir",
                host_tools,
                project_root: &root,
                extension_limits,
            },
            classify_text,
        )
        .map_err(Error::Preparation)?;
    report.reproduced = inspection.reproduction.as_ref().map(|_| true);
    if report.state != config_prepare::State::PreparedIncomplete {
        return Ok(Check::Rejected(report));
    }
    if !report.configuration.pending.is_empty() || !report.configuration.pending_rule_ids.is_empty()
    {
        return Ok(Check::Pending(report));
    }
    let prepared = report
        .prepared
        .take()
        .ok_or(Error::Evidence("prepared artifacts missing"))?;
    let reproduced = inspection.reproduction.as_ref().map(|_| true);
    let sources = match inspection.outcome {
        Outcome::Inspected {
            sources: Some(sources),
            ..
        } => *sources,
        _ => return Err(Error::Evidence("file source observations required")),
    };
    if !sources.changes.is_empty() || !sources.failures.is_empty() {
        return Err(Error::SourcesChanged);
    }
    let stamps: BTreeMap<String, snapshot::FileStamp> = sources
        .observations
        .iter()
        .map(|(name, read)| (name.clone(), read.after))
        .collect();
    let document = prepared.candidate.normalized.value.clone();
    let mut artifacts =
        snapshot_publication::Artifacts::from_candidate(prepared.candidate, &stamps)
            .map_err(Error::Artifacts)?;
    artifacts.set_diagnostics(
        report
            .configuration
            .frontend_diagnostics
            .iter()
            .cloned()
            .chain(report.configuration.diagnostics.iter().map(|d| d.to_json()))
            .collect(),
    );
    let extension_hashes = report
        .extensions
        .as_mut()
        .ok_or(Error::Evidence("extension observations missing"))?
        .hashes
        .iter()
        .map(|(name, hash)| {
            (
                name.clone(),
                CodeHash {
                    sha256: hash.sha256.clone(),
                    files: hash.files.clone(),
                },
            )
        })
        .collect();
    Ok(Check::Ready(Box::new(Checked {
        root,
        artifacts,
        document,
        sources,
        extension_hashes,
        extension_limits,
        max_source_bytes,
        report,
        reproduced,
    })))
}
impl Checked {
    pub fn document(&self) -> &serde_json::Value {
        &self.document
    }
    /// IF-CLI-14/config.validate data, without activating the checked snapshot.
    pub fn validation_data(&self) -> serde_json::Value {
        let mut counts = BTreeMap::<String, usize>::new();
        for resource in self.document["resources"]
            .as_array()
            .expect("checked resources")
        {
            *counts
                .entry(resource["kind"].as_str().expect("checked kind").into())
                .or_default() += 1;
        }
        serde_json::json!({"snapshot_id":format!("sha256:{}",self.artifacts.digest().as_str()),
            "irVersion":self.document["irVersion"],"frontend":self.document["frontend"],"counts":counts,
            "reproduced":self.reproduced,"pack_warnings":[]})
    }
    pub fn report(&self) -> &config_prepare::Report {
        &self.report
    }
    pub fn digest(&self) -> &plugness_types::Sha256 {
        self.artifacts.digest()
    }
    /// Reobserve code and every source before the first artifact write. This
    /// detects intervening edits, not an atomic/adversarial filesystem snapshot.
    /// Consuming self prevents reuse of stale observations for a second publish.
    pub fn publish(
        self,
        classify_text: impl Fn(&str, &[u8]) -> bool,
    ) -> Result<snapshot_publication::Published, Error> {
        self.recheck(classify_text)?;
        snapshot_publication::publish(&self.root, &self.artifacts).map_err(Error::Publication)
    }
    /// Recheck before a non-activating consumer such as freeze or conversion.
    pub fn recheck(&self, classify_text: impl Fn(&str, &[u8]) -> bool) -> Result<(), Error> {
        let extensions = extension_code::inspect(
            &self.root,
            &self.document,
            self.extension_limits,
            classify_text,
        )
        .map_err(Error::Evidence)?;
        if !extensions.failures.is_empty() || extensions.hashes != self.extension_hashes {
            return Err(Error::ExtensionsChanged);
        }
        let sources = source_reader::recheck(&self.root, &self.sources, self.max_source_bytes)
            .map_err(Error::Evidence)?;
        if !sources.failures.is_empty() || !sources.changes.is_empty() {
            return Err(Error::SourcesChanged);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture {
        root: PathBuf,
        source: plugness_types::ProjectPath,
        tools: BTreeSet<String>,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "plugness-checked-publish-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self {
                root,
                source: "config.json".parse().unwrap(),
                tools: BTreeSet::from(["Read".into(), "Write".into()]),
            }
        }
        fn write(&self, value: &Value) {
            fs::write(
                self.root.join("config.json"),
                serde_json::to_vec(value).unwrap(),
            )
            .unwrap();
        }
        fn check(&self) -> Check {
            check(
                config_load::Request {
                    project_root: &self.root,
                    source: config_load::Source::DirectIr(&self.source),
                    core_version: "0.1.0",
                    compile_options: json!({}),
                    limits: crate::frontend_process::Limits::default(),
                    max_source_bytes: 1024 * 1024,
                },
                &self.tools,
                &semantic::ToolClasses {
                    write: BTreeSet::new(),
                    shell: BTreeSet::new(),
                },
                None,
                extension_code::Limits {
                    max_entries: 10,
                    max_bytes: 1024,
                },
                |_, _| true,
            )
            .unwrap()
        }
        fn ready(&self) -> Checked {
            let Check::Ready(value) = self.check() else {
                panic!("checked publication expected");
            };
            *value
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    fn document() -> Value {
        json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],
        "resources":[{"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}]})
    }

    #[cfg(windows)]
    #[test]
    fn checked_first_publication_with_retained_native_home() {
        use crate::codex_native_home::{Config, Credentials, ManagedHome};
        let fixture = Fixture::new();
        fixture.write(&document());
        let checked = fixture.ready();
        let expected = checked.digest().clone();
        let runtime = fixture.root.join(".plugness/state/codex-runtime");
        fs::create_dir_all(&runtime).unwrap();
        let auth = runtime.join("synthetic-auth.json");
        let catalog = runtime.join("synthetic-catalog.json");
        fs::write(&auth, br#"{"auth_mode":"chatgpt","tokens":{"access_token":"synthetic-token","account_id":"synthetic-account"}}"#).unwrap();
        fs::write(&catalog, br#"{"models":[{"slug":"test-model"}]}"#).unwrap();
        let credentials = Credentials::load(&auth).unwrap();
        let temporary=crate::codex_native_runtime::temporary_parent(&fixture.root).unwrap();
        let home = ManagedHome::create(&temporary, &credentials, &catalog, Config {
            model: "test-model", gateway_base: "http://127.0.0.1:1234", inside:None,core_executable: None,
        }).unwrap();
        // Keep the actual owner-private temporary ancestry handles live throughout the
        // same publication operation used by native admission. No child or
        // network is started, and no real account material is consulted.
        let result = checked.publish(|_, _| true);
        assert!(home.path().join("auth.json").is_file());
        home.cleanup().unwrap();
        result.unwrap();
        assert_eq!(crate::active_reference::read(&fixture.root).unwrap(), Some(expected));
    }

    #[test]
    fn checked_publication_with_retained_native_home() {
        let fixture=Fixture::new();fixture.write(&document());
        let checked=fixture.ready();let digest=checked.digest().clone();
        fixture.ready().publish(|_,_|true).unwrap();
        let parent=crate::codex_native_runtime::temporary_parent(&fixture.root).unwrap();
        let auth=fixture.root.join("synthetic-auth.json");
        fs::write(&auth,br#"{"auth_mode":"chatgpt","tokens":{"access_token":"synthetic","account_id":"synthetic"}}"#).unwrap();
        let catalog=fixture.root.join("synthetic-models.json");
        fs::write(&catalog,br#"{"models":[{"slug":"m"}]}"#).unwrap();
        let credentials=crate::codex_native_home::Credentials::load(&auth).unwrap();
        let home=crate::codex_native_home::ManagedHome::create(&parent,&credentials,&catalog,
            crate::codex_native_home::Config {model:"m",gateway_base:"http://127.0.0.1:9",inside:None,core_executable:None}).unwrap();
        checked.publish(|_,_|true).unwrap();
        assert_eq!(crate::snapshot_publication::read_current(&fixture.root).unwrap().unwrap().digest,digest);
        home.cleanup().unwrap();
    }
    #[test]
    fn checked_build_warnings_survive_snapshot_archive() {
        let fixture = Fixture::new();
        let mut value = document();
        value["resources"].as_array_mut().unwrap().extend([
            json!({"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":["Read"],"policy":["p"],"shield":[]}}),
            json!({"kind":"Policy","name":"p","spec":{"rules":[{"id":"first","tool":"Read","decide":"allow"},{"id":"shadowed","tool":"Read","decide":"deny"}]}})
        ]);
        fixture.write(&value);
        let checked = fixture.ready();
        let digest = checked.digest().clone();
        assert!(
            checked
                .report()
                .configuration
                .diagnostics
                .iter()
                .any(|d| d.to_json()["code"] == "PLG-6003")
        );
        let expected = checked
            .report()
            .configuration
            .frontend_diagnostics
            .iter()
            .cloned()
            .chain(
                checked
                    .report()
                    .configuration
                    .diagnostics
                    .iter()
                    .map(|d| d.to_json()),
            )
            .collect::<Vec<_>>();
        checked.publish(|_, _| true).unwrap();
        let archived =
            crate::snapshot_store::load_build_diagnostics(&fixture.root, &digest).unwrap();
        assert_eq!(archived, expected);
        assert!(archived.iter().any(|d| d["code"] == "PLG-6003"));
    }

    #[test]
    fn checked_file_publishes_only_after_final_source_check() {
        let fixture = Fixture::new();
        let mut value = document();
        fixture.write(&value);
        let checked = fixture.ready();
        let expected = checked.digest().clone();
        assert!(!fixture.root.join(".plugness").exists());
        checked.publish(|_, _| true).unwrap();
        assert_eq!(
            crate::active_reference::read(&fixture.root).unwrap(),
            Some(expected.clone())
        );
        value["resources"][0]["spec"]["classes"]["standard"]["model"] = json!("new-model");
        fixture.write(&value);
        let checked = fixture.ready();
        assert_ne!(checked.digest(), &expected);
        fs::write(fixture.root.join("config.json"), b"{}").unwrap();
        assert!(matches!(
            checked.publish(|_, _| true),
            Err(Error::SourcesChanged)
        ));
        assert_eq!(
            crate::active_reference::read(&fixture.root).unwrap(),
            Some(expected)
        );
    }
    #[test]
    fn unresolved_extractors_and_baseline_tool_errors_cannot_produce_checked_value() {
        let fixture = Fixture::new();
        let mut value = document();
        value["resources"].as_array_mut().unwrap().push(json!({"kind":"Policy","name":"reads","spec":{"rules":[{"id":"deny","tool":"Read","match":{"path":{"within":"workcell"}},"decide":"deny"}]}}));
        fixture.write(&value);
        assert!(
            matches!(fixture.check(),Check::Pending(report) if report.configuration.pending_rule_ids.contains(&"CHK-6013"))
        );
        value["resources"].as_array_mut().unwrap().pop();
        value["resources"].as_array_mut().unwrap().push(json!({"kind":"Blueprint","name":"worker","spec":{"instructions":"Work","tools":["Write"],"shield":[],"fence":{"fs":"read_only"}}}));
        fixture.write(&value);
        assert!(
            matches!(fixture.check(),Check::Rejected(report) if report.configuration.diagnostics.iter().any(|item|item.code=="PLG-6001"))
        );
        assert!(!fixture.root.join(".plugness").exists());
    }
    #[test]
    fn changed_unpinned_extension_is_rejected_before_any_artifact_write() {
        let fixture = Fixture::new();
        let mut value = document();
        value["resources"].as_array_mut().unwrap().push(json!({"kind":"Extension","name":"rule","spec":{"type":"rule","run":["python","main.py"],"timeout":"1s","protocol":1}}));
        fs::create_dir_all(fixture.root.join("plugness_ext/rule")).unwrap();
        let code = fixture.root.join("plugness_ext/rule/main.py");
        fs::write(&code, b"pass\n").unwrap();
        fixture.write(&value);
        let checked = fixture.ready();
        fs::write(&code, b"changed\n").unwrap();
        assert!(matches!(
            checked.publish(|_, _| true),
            Err(Error::ExtensionsChanged)
        ));
        assert!(!fixture.root.join(".plugness").exists());
    }
}
