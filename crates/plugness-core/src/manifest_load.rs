//! Read a named bundled host manifest without treating declarations as probes.
use crate::{manifest_document::Manifest, manifest_yaml, source_reader};
use plugness_types::{ProjectPath, Sha256};
use std::path::Path;

#[derive(Debug)]
pub enum Error {
    Host,
    Source(source_reader::Error),
    Changed,
    Yaml(manifest_yaml::Error),
    Contract(crate::manifest_document::Error),
    HostMismatch,
}
pub struct Loaded {
    pub manifest: Manifest,
    /// Hash of the exact YAML bytes read, not reserialized profile fields.
    pub sha256: Sha256,
    pub source: ProjectPath,
}

/// `bundle_root` contains hosts/<host>.yaml. Uses bounded, contained regular
/// file reads and rejects observed changes. This is not a race-proof file
/// identity guarantee or evidence that a real host implements these fields.
pub fn load(bundle_root: &Path, host: &str) -> Result<Loaded, Error> {
    if !["claude", "codex"].contains(&host) {
        return Err(Error::Host);
    }
    let source: ProjectPath = format!("hosts/{host}.yaml")
        .parse()
        .map_err(|_| Error::Host)?;
    let (read, bytes) =
        source_reader::read_bytes(bundle_root, &source, manifest_yaml::MAX_BYTES as u64)
            .map_err(Error::Source)?;
    if read.before.size != read.after.size || read.before.mtime_ms != read.after.mtime_ms {
        return Err(Error::Changed);
    }
    let value = manifest_yaml::decode(&bytes).map_err(Error::Yaml)?;
    let manifest = Manifest::from_value(&value).map_err(Error::Contract)?;
    if manifest.profile.host != host {
        return Err(Error::HostMismatch);
    }
    Ok(Loaded {
        manifest,
        sha256: read.sha256,
        source,
    })
}

/// Tools and their inputs on any bundled host, for checks before a host is
/// selected. `None` when the bundle has no host manifest.
pub type Authoring = (
    std::collections::BTreeSet<String>,
    plugness_ir::input_extractors::Table,
);
pub fn authoring(bundle_root: &Path) -> Result<Option<Authoring>, Error> {
    let mut found: Option<Authoring> = None;
    for host in ["claude", "codex"] {
        if !bundle_root.join(format!("hosts/{host}.yaml")).exists() {
            continue;
        }
        let manifest = load(bundle_root, host)?.manifest;
        let (mut tools, table) = found.unwrap_or_default();
        tools.extend(manifest.profile.tools);
        found = Some((tools, table.or(manifest.extractors)));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256 as Hasher};
    use std::fs;

    #[test]
    fn authoring_knows_the_tools_and_inputs_of_every_bundled_host() {
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (tools, extractors) = authoring(&bundle).unwrap().unwrap();
        let known = extractors.inventory();
        for tool in ["Bash", "PowerShell"] {
            assert!(tools.contains(tool) && known.argv_tools.contains(tool), "{tool}");
        }
        for tool in ["Read", "Write", "Edit", "apply_patch"] {
            assert!(tools.contains(tool) && known.path_tools.contains(tool), "{tool}");
        }
        assert!(known.url_tools.contains("WebFetch"));
        // A rule of the bundled code-worker pack needs no selected host.
        let document = serde_json::json!({"resources":[{"kind":"Policy","name":"p","spec":{"rules":[
            {"id":"w","tool":"Write","match":{"path":{"within":"workcell"}},"decide":"allow"}]}}]});
        let support = plugness_ir::semantic::Extractors {
            path_tools: known.path_tools,
            url_tools: known.url_tools,
        };
        let report = plugness_ir::semantic::partial_report_with_extractors(
            &document,
            &tools,
            &Default::default(),
            &support,
        );
        assert!(report.pending_rule_ids.is_empty());
        assert!(!report.warnings.iter().any(|issue| issue.code == "PLG-6013"));
        assert!(authoring(&bundle.join("docs")).unwrap().is_none());
    }

    #[test]
    fn real_yaml_file_binds_host_exact_bytes_and_configured_inputs() {
        let root =
            std::env::temp_dir().join(format!("plugness-manifest-load-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        fs::create_dir(root.join("hosts")).unwrap();
        // Synthetic fixture: these paths are not verified real-host fields.
        let bytes = b"formatVersion: 1\nprofile:\n  host: claude\n  manifest_version: fixture-v1\n  version_range: {min: null, max: null}\n  achievable: {EGR: L1, FNC: L1, POL: L1}\n  hook_timeout: 5s\n  tools: [Read]\n  instruction_limit: 8192\n  mechanisms: {EGR: [], FNC: [], POL: []}\ninput_extractors:\n  - {tool: Read, matcher: path, pointer: /fixture/path}\npayload_fields:\n  fixture_event: {tool: /fixture/tool}\ncontrolled_options: [--fixture-permission]\n";
        fs::write(root.join("hosts/claude.yaml"), bytes).unwrap();
        let loaded = load(&root, "claude").unwrap();
        assert_eq!(
            loaded.sha256.as_str(),
            format!("{:x}", Hasher::digest(bytes))
        );
        assert_eq!(loaded.source.as_str(), "hosts/claude.yaml");
        assert_eq!(loaded.manifest.profile.manifest_version, "fixture-v1");
        assert!(
            loaded
                .manifest
                .extractors
                .inventory()
                .path_tools
                .contains("Read")
        );
        use plugness_ir::input_extractors::{Extracted, Extraction, Matcher};
        assert_eq!(
            loaded.manifest.extractors.extract(
                "Read",
                Matcher::Path,
                &serde_json::json!({"fixture":{"path":"work/file.txt"}})
            ),
            Extraction::Known(Extracted::Path("work/file.txt".into()))
        );
        fs::write(root.join("hosts/codex.yaml"), bytes).unwrap();
        assert!(matches!(load(&root, "codex"), Err(Error::HostMismatch)));
        assert!(matches!(load(&root, "../claude"), Err(Error::Host)));
        fs::write(root.join("hosts/claude.yaml"), b"profile: a\nprofile: b\n").unwrap();
        assert!(matches!(load(&root, "claude"), Err(Error::Yaml(_))));
        fs::File::create(root.join("hosts/claude.yaml"))
            .unwrap()
            .set_len(1024 * 1024 + 1)
            .unwrap();
        assert!(matches!(load(&root, "claude"), Err(Error::Source(_))));
        assert!(!root.join(".plugness").exists());
    }
}
