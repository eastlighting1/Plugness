//! Build-time configuration inspection coordinator. No outcome authorizes
//! snapshot activation or runtime execution until all remaining gates exist.
use crate::{
    frontend_lock::Entry,
    frontend_process::{self, Limits, Process},
    frontend_result::CompileResult,
};
use plugness_ir::{capability, semantic, validation};
use plugness_types::ProjectPath;
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};

pub struct Context<'a> {
    pub host_tools: &'a BTreeSet<String>,
    pub classes: &'a semantic::ToolClasses,
    pub extractors: Option<&'a semantic::Extractors>,
}
pub struct Frontend<'a> {
    pub entry: &'a Entry,
    pub executable: &'a Path,
    pub project_root: &'a Path,
    pub core_version: &'a str,
    pub limits: Limits,
    pub max_source_bytes: u64,
}
#[derive(Debug)]
pub enum Outcome {
    FrontendRejected(Box<CompileResult>),
    SourceRejected {
        diagnostics: Vec<Value>,
        sources: Box<crate::source_reader::InputReport>,
    },
    Inspected {
        diagnostics: Vec<Value>,
        validation: Box<validation::Outcome>,
        sources: Option<Box<crate::source_reader::InputReport>>,
        /// Parsed input retained only when schema/normalization rejects it.
        rejected_document: Option<Value>,
    },
}
#[derive(Debug)]
pub enum Error {
    Process(frontend_process::Error),
    Serialize(serde_json::Error),
    Validation(&'static str),
    Source(crate::source_reader::Error),
    Reproduction(Box<crate::frontend_reproduce::Error>),
}

#[derive(Debug)]
pub struct ReproducedInspection {
    pub outcome: Outcome,
    pub resources_hash: String,
    pub second_diagnostics: Vec<Value>,
}

pub struct HostEvidence<'a> {
    pub blueprint: &'a str,
    pub profile: Option<&'a capability::HostProfile>,
    pub measured_version: Option<&'a str>,
    pub measured_levels: &'a std::collections::BTreeMap<String, plugness_types::Level>,
    pub instruction_block: &'a str,
    pub mechanisms:
        Option<&'a std::collections::BTreeMap<String, Vec<capability::MechanismEvidence>>>,
}

#[derive(Debug)]
pub enum HostAssessment {
    /// The evidence proves a shortfall. Original configuration remains intact.
    Rejected(capability::Assessment),
    /// No implemented host error, but still not acceptance: pending semantic,
    /// pinning, unmeasured controls and other gates remain outstanding.
    Incomplete(capability::Assessment),
}

#[derive(Debug)]
pub enum ExtensionAssessment {
    /// A declared pin differs or a directory could not be observed. No code
    /// may be loaded on the strength of this assessment.
    Rejected(crate::extension_code::Report),
    /// Observed pins do not prove complete configuration acceptance. Unpinned
    /// code remains explicit in the report (CHK-6021 is a semantic warning).
    Incomplete(crate::extension_code::Report),
}

impl Outcome {
    /// Replace preliminary extractor warnings with the resolved host/core
    /// table. This adds evidence without changing the incomplete outcome.
    pub fn reassess_extractors(
        &mut self,
        table: &plugness_ir::semantic_extractors::ExtractorTable,
    ) -> Result<(), &'static str> {
        let Self::Inspected { validation, .. } = self else {
            return Err("configuration inspection failed");
        };
        let validation::Outcome::Incomplete { normalized, report } = validation.as_mut() else {
            return Err("configuration validation failed");
        };
        plugness_ir::semantic_extractors::reassess(&normalized.value, report, table);
        Ok(())
    }
    /// Inspect IF-EXT-10/11 pin evidence only after the implemented validation
    /// stages have no errors. This preliminary API neither loads extensions nor
    /// publishes a snapshot; plan capability ordering and remaining gates must
    /// still be enforced by the eventual acceptance coordinator.
    pub fn inspect_extensions(
        &self,
        project_root: &Path,
        limits: crate::extension_code::Limits,
        classify: impl Fn(&str, &[u8]) -> bool,
    ) -> Result<ExtensionAssessment, &'static str> {
        let Self::Inspected { validation, .. } = self else {
            return Err("configuration inspection failed");
        };
        let validation::Outcome::Incomplete { normalized, .. } = validation.as_ref() else {
            return Err("configuration validation failed");
        };
        let report =
            crate::extension_code::inspect(project_root, &normalized.value, limits, classify)?;
        if !report.failures.is_empty()
            || report.pins.iter().any(|pin| {
                matches!(
                    pin.status,
                    plugness_ir::pinning::PinStatus::Mismatch { .. }
                        | plugness_ir::pinning::PinStatus::Unobserved
                )
            })
        {
            Ok(ExtensionAssessment::Rejected(report))
        } else {
            Ok(ExtensionAssessment::Incomplete(report))
        }
    }

    /// Preliminary stage-7 evidence for inspection/plan output. This cannot
    /// upgrade a partially validated configuration to an accepted snapshot.
    pub fn assess_host(&self, evidence: HostEvidence<'_>) -> Result<HostAssessment, &'static str> {
        let Self::Inspected { validation, .. } = self else {
            return Err("configuration inspection failed");
        };
        let validation::Outcome::Incomplete { normalized, .. } = validation.as_ref() else {
            return Err("configuration validation failed");
        };
        let mut assessment = capability::assess(
            &normalized.value,
            evidence.blueprint,
            evidence.profile,
            evidence.measured_version,
            evidence.measured_levels,
            evidence.instruction_block,
        )?;
        if let Some(mechanisms) = evidence.mechanisms {
            assessment.assess_controls(mechanisms)?;
        }
        if assessment.diagnostic_counts().errors > 0 {
            Ok(HostAssessment::Rejected(assessment))
        } else {
            Ok(HostAssessment::Incomplete(assessment))
        }
    }
}

impl Context<'_> {
    /// Load direct IR once within the project boundary and byte limit, parse
    /// those exact bytes, and recheck the source after clean partial validation.
    pub fn direct_ir_file(
        &self,
        project_root: &Path,
        source: &ProjectPath,
        max_input_bytes: u64,
    ) -> Result<Outcome, Error> {
        use crate::source_reader::{self, InputReport};
        use std::collections::BTreeMap;
        let (read, bytes) = source_reader::read_bytes(
            project_root,
            source,
            plugness_ir::document::MAX_IR_BYTES as u64,
        )
        .map_err(Error::Source)?;
        let changed =
            read.before.size != read.after.size || read.before.mtime_ms != read.after.mtime_ms;
        let mut sources = InputReport {
            observations: BTreeMap::from([(source.as_str().to_owned(), read)]),
            failures: BTreeMap::new(),
            changes: Vec::new(),
        };
        if changed {
            sources.changes.push(plugness_ir::freshness::ReaderChange {
                path: source.as_str().to_owned(),
                unobserved: false,
                changed_during_read: true,
                size_changed: false,
                mtime_changed: false,
                hash_changed: false,
            });
            return Ok(Outcome::SourceRejected {
                diagnostics: Vec::new(),
                sources: Box::new(sources),
            });
        }
        let mut outcome = self.direct_ir(&bytes, source)?;
        if let Outcome::Inspected {
            validation,
            sources: output_sources,
            ..
        } = &mut outcome
        {
            if let validation::Outcome::Incomplete { normalized, .. } = validation.as_ref() {
                let declared = source_reader::check_compiled_inputs(
                    project_root,
                    &normalized.value["inputs"],
                    max_input_bytes,
                )
                .map_err(Error::Validation)?;
                if !declared.failures.is_empty() || !declared.changes.is_empty() {
                    return Ok(Outcome::SourceRejected {
                        diagnostics: Vec::new(),
                        sources: Box::new(declared),
                    });
                }
                sources.observations.extend(declared.observations);
                sources = source_reader::recheck(
                    project_root,
                    &sources,
                    max_input_bytes.max(plugness_ir::document::MAX_IR_BYTES as u64),
                )
                .map_err(Error::Validation)?;
                if !sources.failures.is_empty() || !sources.changes.is_empty() {
                    return Ok(Outcome::SourceRejected {
                        diagnostics: Vec::new(),
                        sources: Box::new(sources),
                    });
                }
            }
            *output_sources = Some(Box::new(sources));
        }
        Ok(outcome)
    }

    fn inspect(
        &self,
        bytes: &[u8],
        direct: Option<&ProjectPath>,
    ) -> Result<validation::Outcome, Error> {
        validation::inspect_with_extractors(
            bytes,
            direct,
            self.host_tools,
            self.classes,
            self.extractors,
        )
        .map_err(Error::Validation)
    }

    /// The caller supplies bounded source bytes and a project-relative source.
    /// No frontend process or on-disk publication occurs on this path.
    pub fn direct_ir(&self, bytes: &[u8], source: &ProjectPath) -> Result<Outcome, Error> {
        // Direct mode requires the direct-IR producer identity so normalization
        // cannot accidentally trust external provenance as frontend output.
        let mut input = match plugness_ir::document::parse_detailed(bytes) {
            Ok(input) => input,
            Err(error) => {
                return Ok(Outcome::Inspected {
                    diagnostics: Vec::new(),
                    validation: Box::new(validation::Outcome::ParseError(error)),
                    sources: None,
                    rejected_document: None,
                });
            }
        };
        if input["frontend"]["name"] != "ir" {
            return Err(Error::Validation("direct IR frontend must be ir"));
        }
        use sha2::Digest;
        input["frontend"]["binarySha256"] =
            Value::String(format!("{:x}", sha2::Sha256::digest(bytes)));
        let bytes = serde_json::to_vec(&input).map_err(Error::Serialize)?;
        let validation = self.inspect(&bytes, Some(source))?;
        let rejected_document =
            matches!(&validation, validation::Outcome::SchemaErrors(_)).then_some(input);
        Ok(Outcome::Inspected {
            diagnostics: Vec::new(),
            validation: Box::new(validation),
            sources: None,
            rejected_document,
        })
    }

    /// Compile in one locked process, close it, and inspect the returned IR in
    /// the shared normalization -> limits -> semantic ordering.
    pub fn compile(&self, frontend: Frontend<'_>, params: Value) -> Result<Outcome, Error> {
        let mut process = Process::spawn(
            frontend.entry,
            frontend.executable,
            frontend.project_root,
            frontend.limits,
        )
        .map_err(Error::Process)?;
        process
            .handshake(frontend.core_version)
            .map_err(Error::Process)?;
        let result = process.compile(params).map_err(Error::Process)?;
        process.shutdown().map_err(Error::Process)?;
        self.inspect_compiled(&frontend, result)
    }

    /// Two fresh processes must agree before source/semantic inspection. The
    /// result remains incomplete; reproduction is not configuration acceptance.
    pub fn compile_reproduced(
        &self,
        frontend: Frontend<'_>,
        params: Value,
    ) -> Result<ReproducedInspection, Error> {
        let reproduced = crate::frontend_reproduce::check(
            frontend.entry,
            frontend.executable,
            frontend.project_root,
            frontend.core_version,
            params,
            frontend.limits,
        )
        .map_err(|error| Error::Reproduction(Box::new(error)))?;
        let [first, second] = reproduced.runs;
        Ok(ReproducedInspection {
            outcome: self.inspect_compiled(&frontend, first)?,
            resources_hash: reproduced.resources_hash,
            second_diagnostics: second.diagnostics,
        })
    }

    fn inspect_compiled(
        &self,
        frontend: &Frontend<'_>,
        result: CompileResult,
    ) -> Result<Outcome, Error> {
        let Some(ir) = result.ir.as_ref() else {
            return Ok(Outcome::FrontendRejected(Box::new(result)));
        };
        let sources = crate::source_reader::check_compiled_inputs(
            frontend.project_root,
            &ir["inputs"],
            frontend.max_source_bytes,
        )
        .map_err(Error::Validation)?;
        if !sources.failures.is_empty() || !sources.changes.is_empty() {
            return Ok(Outcome::SourceRejected {
                diagnostics: result.diagnostics,
                sources: Box::new(sources),
            });
        }
        let bytes = serde_json::to_vec(ir).map_err(Error::Serialize)?;
        let validation = self.inspect(&bytes, None)?;
        // Preserve configuration errors from the validated bytes. Only a clean
        // partial result proceeds to the post-validation source observation.
        if matches!(&validation, validation::Outcome::Incomplete { .. }) {
            let sources = crate::source_reader::recheck(
                frontend.project_root,
                &sources,
                frontend.max_source_bytes,
            )
            .map_err(Error::Validation)?;
            if !sources.failures.is_empty() || !sources.changes.is_empty() {
                return Ok(Outcome::SourceRejected {
                    diagnostics: result.diagnostics,
                    sources: Box::new(sources),
                });
            }
            return Ok(Outcome::Inspected {
                diagnostics: result.diagnostics,
                validation: Box::new(validation),
                sources: Some(Box::new(sources)),
                rejected_document: None,
            });
        }
        let rejected_document =
            matches!(&validation, validation::Outcome::SchemaErrors(_)).then(|| ir.clone());
        Ok(Outcome::Inspected {
            diagnostics: result.diagnostics,
            validation: Box::new(validation),
            sources: Some(Box::new(sources)),
            rejected_document,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;
    #[test]
    fn plan_reassessment_uses_exact_extractor_evidence_without_acceptance() {
        let tools = BTreeSet::from(["Bash".into()]);
        let classes = semantic::ToolClasses::default();
        let context = Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        };
        let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Policy","name":"policy","spec":{"rules":[{"id":"deny","tool":"Bash","match":{"argv":["echo"]},"decide":"deny"}]}}
        ]});
        let mut outcome = context
            .direct_ir(
                &serde_json::to_vec(&input).unwrap(),
                &"config.json".parse().unwrap(),
            )
            .unwrap();
        let mut table = plugness_ir::semantic_extractors::ExtractorTable::default();
        outcome.reassess_extractors(&table).unwrap();
        let count = |outcome: &Outcome| {
            let Outcome::Inspected { validation, .. } = outcome else {
                panic!("inspection expected");
            };
            let validation::Outcome::Incomplete { report, .. } = validation.as_ref() else {
                panic!("incomplete expected");
            };
            report
                .warnings
                .iter()
                .filter(|warning| warning.code == "PLG-6013")
                .count()
        };
        assert_eq!(count(&outcome), 1);
        outcome.reassess_extractors(&table).unwrap();
        assert_eq!(count(&outcome), 1);
        table.argv_tools.insert("Bash".into());
        outcome.reassess_extractors(&table).unwrap();
        assert_eq!(count(&outcome), 0);
    }
    #[test]
    fn direct_file_load_binds_exact_bytes_and_checks_declared_sources() {
        use sha2::Digest;
        use std::fs;
        let root =
            std::env::temp_dir().join(format!("plugness-direct-load-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        fs::write(root.join("data.txt"), b"abc").unwrap();
        let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[{"path":"data.txt","sha256":format!("{:x}",sha2::Sha256::digest(b"abc"))}],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}}
        ]});
        let bytes = serde_json::to_vec_pretty(&input).unwrap();
        fs::write(root.join("config.json"), &bytes).unwrap();
        let tools = BTreeSet::new();
        let classes = semantic::ToolClasses::default();
        let context = Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        };
        let source = "config.json".parse().unwrap();
        let result = context.direct_ir_file(&root, &source, 3).unwrap();
        let Outcome::Inspected {
            validation,
            sources: Some(sources),
            ..
        } = result
        else {
            panic!("direct inspection expected");
        };
        let validation::Outcome::Incomplete { normalized, .. } = *validation else {
            panic!("partial validation expected");
        };
        assert_eq!(sources.observations.len(), 2);
        assert_eq!(
            normalized.value["frontend"]["binarySha256"],
            format!("{:x}", sha2::Sha256::digest(&bytes))
        );
        fs::write(root.join("data.txt"), b"xyz").unwrap();
        assert!(matches!(
            context.direct_ir_file(&root, &source, 3).unwrap(),
            Outcome::SourceRejected { .. }
        ));
        fs::write(root.join("config.json"), b"{").unwrap();
        assert!(
            matches!(context.direct_ir_file(&root,&source,3).unwrap(),Outcome::Inspected { validation,.. } if matches!(*validation,validation::Outcome::ParseError(_)))
        );
        fs::File::create(root.join("config.json"))
            .unwrap()
            .set_len(plugness_ir::document::MAX_IR_BYTES as u64 + 1)
            .unwrap();
        assert!(matches!(
            context.direct_ir_file(&root, &source, 3),
            Err(Error::Source(crate::source_reader::Error::TooLarge))
        ));
        assert!(
            context
                .direct_ir_file(&root, &"missing.json".parse().unwrap(), 3)
                .is_err()
        );
        assert!(!root.join(".plugness").exists());
    }
    #[test]
    fn extension_observation_preserves_pins_failures_and_incomplete_state() {
        use crate::extension_code::Limits;
        use plugness_ir::pinning::{CodeFile, PinStatus, code_hash};
        use std::fs;
        let root =
            std::env::temp_dir().join(format!("plugness-config-pins-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let directory = root.join("plugness_ext/rule");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("main.py"), b"pass\r\n").unwrap();
        let hash = code_hash(&[CodeFile {
            path: "main.py",
            bytes: b"pass\n",
            text: true,
        }])
        .unwrap()
        .sha256;
        let mut input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}}}},
            {"kind":"Extension","name":"rule","spec":{"type":"rule","run":["python","main.py"],"timeout":"1s","protocol":1,"code_sha256":hash}}
        ]});
        let tools = BTreeSet::new();
        let classes = semantic::ToolClasses::default();
        let context = Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        };
        let source = "config.json".parse().unwrap();
        let outcome = context
            .direct_ir(&serde_json::to_vec(&input).unwrap(), &source)
            .unwrap();
        let limits = Limits {
            max_entries: 4,
            max_bytes: 1024,
        };
        let result = outcome
            .inspect_extensions(&root, limits, |path, _| path.ends_with(".py"))
            .unwrap();
        let ExtensionAssessment::Incomplete(report) = result else {
            panic!("matching pin must remain incomplete");
        };
        assert!(matches!(report.pins[0].status, PinStatus::Matched { .. }));
        assert_eq!(report.hashes["rule"].files.len(), 1);
        fs::write(directory.join("main.py"), b"changed\n").unwrap();
        assert!(
            matches!(outcome.inspect_extensions(&root,limits,|_,_|true).unwrap(), ExtensionAssessment::Rejected(report) if matches!(report.pins[0].status,PinStatus::Mismatch { .. }))
        );
        input["resources"][1]["spec"]
            .as_object_mut()
            .unwrap()
            .remove("code_sha256");
        let unpinned = context
            .direct_ir(&serde_json::to_vec(&input).unwrap(), &source)
            .unwrap();
        assert!(
            matches!(unpinned.inspect_extensions(&root,limits,|_,_|true).unwrap(), ExtensionAssessment::Incomplete(report) if matches!(report.pins[0].status,PinStatus::Unpinned { .. }))
        );
        fs::remove_file(directory.join("main.py")).unwrap();
        fs::remove_dir(&directory).unwrap();
        let ExtensionAssessment::Rejected(report) = outcome
            .inspect_extensions(&root, limits, |_, _| true)
            .unwrap()
        else {
            panic!("missing directory must reject");
        };
        assert_eq!(report.pins[0].status, PinStatus::Unobserved);
        assert_eq!(report.failures.len(), 1);
        let invalid = context.direct_ir(b"{", &source).unwrap();
        assert_eq!(
            invalid
                .inspect_extensions(&root, limits, |_, _| panic!(
                    "must not read code after schema failure"
                ))
                .unwrap_err(),
            "configuration validation failed"
        );
        assert!(
            matches!(&outcome, Outcome::Inspected { validation, .. } if matches!(validation.as_ref(),validation::Outcome::Incomplete { .. }))
        );
        assert!(!root.join(".plugness").exists());
    }

    #[test]
    fn host_evidence_rejects_shortfall_without_certifying_partial_validation() {
        let input = json!({"irVersion":plugness_types::IR_VERSION,"frontend":{"name":"ir","version":"0.1.0","binarySha256":"a".repeat(64)},"inputs":[],"resources":[
            {"kind":"Project","name":"demo","spec":{"domains":[{"id":"default"}],"classes":{"standard":{"model":"m","max_turns":20}},"requires":{"egress":"L2"}}},
            {"kind":"Blueprint","name":"worker","spec":{"instructions":"Work carefully","tools":[],"shield":[]}}
        ]});
        let tools = BTreeSet::new();
        let classes = semantic::ToolClasses::default();
        let context = Context {
            host_tools: &tools,
            classes: &classes,
            extractors: None,
        };
        let source = "config.json".parse().unwrap();
        let outcome = context
            .direct_ir(&serde_json::to_vec(&input).unwrap(), &source)
            .unwrap();
        assert!(
            matches!(&outcome, Outcome::Inspected { validation, .. } if matches!(validation.as_ref(), validation::Outcome::Incomplete { .. })),
            "{outcome:?}"
        );
        let mut profile = capability::HostProfile {
            host: "codex".into(),
            version_range: plugness_ir::version::Range::new(None, None).unwrap(),
            achievable: BTreeMap::from([
                ("EGR".into(), plugness_types::Level::L1),
                ("FNC".into(), plugness_types::Level::L2),
                ("POL".into(), plugness_types::Level::L2),
            ]),
            hook_timeout: Some("30s".parse().unwrap()),
            tools: BTreeSet::new(),
            instruction_limit: 10000,
        };
        let measured = BTreeMap::new();
        let assess = |profile: Option<&capability::HostProfile>| {
            outcome.assess_host(HostEvidence {
                blueprint: "worker",
                profile,
                measured_version: None,
                measured_levels: &measured,
                instruction_block: "Work carefully",
                mechanisms: None,
            })
        };
        assert_eq!(assess(None).unwrap_err(), "PLG-7005");
        let HostAssessment::Rejected(report) = assess(Some(&profile)).unwrap() else {
            panic!("required L2 exceeds achievable L1");
        };
        assert!(
            report
                .findings()
                .iter()
                .any(|finding| finding.code == "PLG-7001")
        );
        profile
            .achievable
            .insert("EGR".into(), plugness_types::Level::L2);
        assert!(matches!(
            assess(Some(&profile)).unwrap(),
            HostAssessment::Incomplete(_)
        ));
        let malformed = context.direct_ir(b"{}", &source);
        assert!(malformed.is_err());
        let invalid = context.direct_ir(b"{", &source).unwrap();
        assert!(
            invalid
                .assess_host(HostEvidence {
                    blueprint: "worker",
                    profile: Some(&profile),
                    measured_version: None,
                    measured_levels: &measured,
                    instruction_block: "",
                    mechanisms: None
                })
                .is_err()
        );
    }
}
