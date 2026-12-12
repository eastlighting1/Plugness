//! IF-EXT-10 hashing of caller-supplied regular-file observations, without I/O.
use crate::canonical;
use serde_json::json;
use std::collections::BTreeMap;

pub struct CodeFile<'a> {
    /// Relative to plugness_ext/<name>/; Windows separators are normalized.
    pub path: &'a str,
    pub bytes: &'a [u8],
    /// The file reader supplies its text classification explicitly.
    pub text: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CodeHash {
    pub sha256: String,
    pub files: Vec<(String, String)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PinStatus {
    Unobserved,
    Unpinned {
        actual: plugness_types::Sha256,
    },
    Matched {
        actual: plugness_types::Sha256,
    },
    Mismatch {
        expected: plugness_types::Sha256,
        actual: plugness_types::Sha256,
    },
}

pub fn compare_pin(
    declared: Option<&str>,
    observed: Option<&str>,
) -> Result<PinStatus, &'static str> {
    let expected = declared
        .map(|hash| {
            hash.parse::<plugness_types::Sha256>()
                .map_err(|_| "invalid declared hash")
        })
        .transpose()?;
    let actual = observed
        .map(|hash| {
            hash.parse::<plugness_types::Sha256>()
                .map_err(|_| "invalid observed hash")
        })
        .transpose()?;
    Ok(match (expected, actual) {
        (_, None) => PinStatus::Unobserved,
        (None, Some(actual)) => PinStatus::Unpinned { actual },
        (Some(expected), Some(actual)) if expected == actual => PinStatus::Matched { actual },
        (Some(expected), Some(actual)) => PinStatus::Mismatch { expected, actual },
    })
}

#[derive(Debug, PartialEq, Eq)]
pub struct ExtensionPin {
    pub name: String,
    pub resource_index: usize,
    pub status: PinStatus,
}

/// Assess all declared extensions from independently collected code observations.
/// Missing observations are never interpreted as an empty directory hash.
pub fn extension_pins(
    document: &serde_json::Value,
    observations: &BTreeMap<String, String>,
) -> Result<Vec<ExtensionPin>, &'static str> {
    let resources = document["resources"]
        .as_array()
        .ok_or("resources missing")?;
    let mut pins = Vec::new();
    for (resource_index, resource) in resources
        .iter()
        .enumerate()
        .filter(|(_, r)| r["kind"] == "Extension")
    {
        let name = resource["name"].as_str().ok_or("Extension name missing")?;
        let declared = resource["spec"]
            .get("code_sha256")
            .map(|hash| hash.as_str().ok_or("declared hash must be a string"))
            .transpose()?;
        pins.push(ExtensionPin {
            name: name.into(),
            resource_index,
            status: compare_pin(declared, observations.get(name).map(String::as_str))?,
        });
    }
    Ok(pins)
}

#[test]
fn pins_distinguish_mismatch_missing_observation_and_missing_declaration() {
    let first = canonical::sha256_hex(b"first");
    let second = canonical::sha256_hex(b"second");
    assert!(matches!(
        compare_pin(Some(&first), Some(&first)).unwrap(),
        PinStatus::Matched { .. }
    ));
    assert!(matches!(
        compare_pin(Some(&first), Some(&second)).unwrap(),
        PinStatus::Mismatch { .. }
    ));
    assert!(matches!(
        compare_pin(None, Some(&first)).unwrap(),
        PinStatus::Unpinned { .. }
    ));
    assert_eq!(
        compare_pin(Some(&first), None).unwrap(),
        PinStatus::Unobserved
    );
    assert!(compare_pin(Some("bad"), None).is_err());
    let document = json!({"resources":[{"kind":"Extension","name":"one","spec":{"code_sha256":first}},{"kind":"Extension","name":"two","spec":{}}]});
    let result = extension_pins(&document, &BTreeMap::from([("one".into(), second)])).unwrap();
    assert!(matches!(result[0].status, PinStatus::Mismatch { .. }));
    assert_eq!(result[1].status, PinStatus::Unobserved);
}

pub fn code_hash(files: &[CodeFile<'_>]) -> Result<CodeHash, &'static str> {
    let mut entries = BTreeMap::new();
    for file in files {
        let path = file.path.replace('\\', "/");
        let validated = path
            .parse::<plugness_types::ProjectPath>()
            .map_err(|_| "invalid relative code path")?;
        if validated.as_str() == "." || validated.as_str() != path {
            return Err("code path must name a regular file");
        }
        let digest = if file.text {
            let text =
                std::str::from_utf8(file.bytes).map_err(|_| "text code file is not UTF-8")?;
            canonical::sha256_hex(text.replace("\r\n", "\n").replace('\r', "\n").as_bytes())
        } else {
            canonical::sha256_hex(file.bytes)
        };
        if entries.insert(path, digest).is_some() {
            return Err("duplicate normalized code path");
        }
    }
    let files: Vec<_> = entries.into_iter().collect();
    let array = json!(files);
    let sha256 = canonical::hash(&array).map_err(|_| "code inventory cannot be canonicalized")?;
    Ok(CodeHash { sha256, files })
}

#[test]
fn code_hash_is_order_and_text_newline_invariant_but_binary_sensitive() {
    let windows = [
        CodeFile {
            path: "src\\main.py",
            bytes: b"a\r\nb\r",
            text: true,
        },
        CodeFile {
            path: "data.bin",
            bytes: b"\0\r\n",
            text: false,
        },
    ];
    let unix = [
        CodeFile {
            path: "data.bin",
            bytes: b"\0\r\n",
            text: false,
        },
        CodeFile {
            path: "src/main.py",
            bytes: b"a\nb\n",
            text: true,
        },
    ];
    let first = code_hash(&windows).unwrap();
    assert_eq!(first, code_hash(&unix).unwrap());
    assert_eq!(first.files[0].0, "data.bin");
    let changed = [
        CodeFile {
            path: "data.bin",
            bytes: b"\0\n",
            text: false,
        },
        CodeFile {
            path: "src/main.py",
            bytes: b"a\nb\n",
            text: true,
        },
    ];
    assert_ne!(first.sha256, code_hash(&changed).unwrap().sha256);
    let expected = json!([
        ["data.bin", canonical::sha256_hex(b"\0\r\n")],
        ["src/main.py", canonical::sha256_hex(b"a\nb\n")]
    ]);
    assert_eq!(first.sha256, canonical::hash(&expected).unwrap());
}

#[test]
fn code_inventory_rejects_alias_duplicates_and_unsafe_paths() {
    let duplicate = [
        CodeFile {
            path: "src/a",
            bytes: b"",
            text: false,
        },
        CodeFile {
            path: "src\\a",
            bytes: b"",
            text: false,
        },
    ];
    assert!(code_hash(&duplicate).is_err());
    for path in ["../a", "/a", "C:\\a", ".", "a/"] {
        assert!(
            code_hash(&[CodeFile {
                path,
                bytes: b"",
                text: false
            }])
            .is_err()
        );
    }
    assert!(
        code_hash(&[CodeFile {
            path: "a",
            bytes: &[255],
            text: true
        }])
        .is_err()
    );
}
