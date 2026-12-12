//! Pure host replacement for IF-HOST-54; not permission to publish a record.
use crate::applied_record::{self, File, Host, Record};
use plugness_types::Sha256;
use std::collections::BTreeMap;

/// Replace only the selected host after its complete file update succeeds.
/// Removed selected-host files are not deleted here: their cleanup is a caller
/// obligation before committing the replacement inventory. Other hosts retain
/// their exact records, while the global snapshot marks this latest apply.
pub fn merge(
    previous: Option<&Record>,
    snapshot: &Sha256,
    host: &str,
    manifest_version: &str,
    files: Vec<File>,
) -> Result<Record, &'static str> {
    if !["claude", "codex"].contains(&host) {
        return Err("unsupported applied host");
    }
    if manifest_version.is_empty() || manifest_version.contains('\0') {
        return Err("invalid manifest version");
    }
    let mut hosts = match previous {
        Some(record) => {
            let validated = applied_record::parse(&applied_record::encode(record)?)?;
            // Public structs are mutable. A previous record must satisfy the
            // stored sorted-file invariant rather than silently being repaired.
            if validated != *record {
                return Err("previous applied record is not normalized");
            }
            record.hosts.clone()
        }
        None => BTreeMap::new(),
    };
    hosts.insert(
        host.into(),
        Host {
            manifest_version: manifest_version.into(),
            files,
        },
    );
    let merged = Record {
        snapshot_id: snapshot.clone(),
        hosts,
    };
    // Validate all metadata and duplicate paths; normalize selected-host files.
    applied_record::parse(&applied_record::encode(&merged)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::applied_record::{Entry, Kind};
    fn hash(character: char) -> Sha256 {
        character.to_string().repeat(64).parse().unwrap()
    }
    fn file(path: &str) -> File {
        File {
            path: path.parse().unwrap(),
            kind: Kind::Whole,
            managed_sha256: hash('a'),
            entries: None,
            block_lines: None,
        }
    }
    #[test]
    fn second_host_preserves_other_host_and_repeated_merge_is_byte_identical() {
        let claude = merge(
            None,
            &hash('a'),
            "claude",
            "claude-v1",
            vec![file("CLAUDE.md"), file(".mcp.json")],
        )
        .unwrap();
        let before = claude.hosts["claude"].clone();
        let codex_files = vec![
            file("AGENTS.md"),
            file(".plugness/generated/codex/config.toml"),
        ];
        let both = merge(
            Some(&claude),
            &hash('b'),
            "codex",
            "codex-v2",
            codex_files.clone(),
        )
        .unwrap();
        assert_eq!(both.hosts["claude"], before);
        assert_eq!(both.snapshot_id, hash('b'));
        assert_eq!(
            both.hosts["codex"].files[0].path.as_str(),
            ".plugness/generated/codex/config.toml"
        );
        let again = merge(Some(&both), &hash('b'), "codex", "codex-v2", codex_files).unwrap();
        assert_eq!(
            applied_record::encode(&both).unwrap(),
            applied_record::encode(&again).unwrap()
        );
        assert_eq!(claude.hosts.len(), 1);
        assert_eq!(claude.snapshot_id, hash('a'));
    }
    #[test]
    fn selected_inventory_replaces_old_inventory_without_merging_obsolete_entries() {
        let old = merge(None, &hash('a'), "claude", "v1", vec![file("old")]).unwrap();
        let new = merge(Some(&old), &hash('b'), "claude", "v2", vec![file("new")]).unwrap();
        assert_eq!(new.hosts["claude"].files, vec![file("new")]);
        assert_eq!(new.hosts["claude"].manifest_version, "v2");
    }
    #[test]
    fn malformed_input_is_rejected_even_if_selected_host_would_be_replaced() {
        for host in ["other", ""] {
            assert!(merge(None, &hash('a'), host, "v1", vec![]).is_err());
        }
        for version in ["", "bad\0version"] {
            assert!(merge(None, &hash('a'), "claude", version, vec![]).is_err());
        }
        assert!(merge(None, &hash('a'), "claude", "v1", vec![file("x"), file("x")]).is_err());
        let mut invalid = file("x");
        invalid.entries = Some(vec![Entry {
            id: "x".into(),
            sha256: hash('a'),
        }]);
        assert!(merge(None, &hash('a'), "claude", "v1", vec![invalid.clone()]).is_err());
        let previous = Record {
            snapshot_id: hash('a'),
            hosts: BTreeMap::from([(
                "claude".into(),
                Host {
                    manifest_version: "v1".into(),
                    files: vec![invalid],
                },
            )]),
        };
        assert!(merge(Some(&previous), &hash('b'), "claude", "v2", vec![]).is_err());
        let unsorted = Record {
            snapshot_id: hash('a'),
            hosts: BTreeMap::from([(
                "codex".into(),
                Host {
                    manifest_version: "v1".into(),
                    files: vec![file("z"), file("a")],
                },
            )]),
        };
        assert!(merge(Some(&unsorted), &hash('b'), "claude", "v2", vec![]).is_err());
    }
}
