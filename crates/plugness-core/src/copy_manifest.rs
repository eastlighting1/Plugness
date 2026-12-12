//! Strict internal copy-baseline manifest verification; no filesystem proof.
use plugness_ir::canonical;
use plugness_types::{ProjectPath, Sha256};
use serde_json::Value;
use std::collections::BTreeSet;

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 100_000;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    TooManyEntries,
    DigestMismatch,
    Invalid(&'static str),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Directory,
    File { size: u64, sha256: Sha256 },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub kind: Kind,
}
pub struct Manifest {
    value: Value,
    entries: Vec<Entry>,
}
impl Manifest {
    pub fn value(&self) -> &Value {
        &self.value
    }
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}
fn exact(value: &Value, keys: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|o| o.len() == keys.len() && keys.iter().all(|k| o.contains_key(*k)))
}
fn portable(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|segment| {
            segment != "."
                && segment != ".."
                && !segment.is_empty()
                && !segment.contains(['"', '<', '>', '|', '?', '*'])
                && !matches!(
                    segment
                        .split('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_uppercase()
                        .as_str(),
                    "CONIN$" | "CONOUT$"
                )
                && segment.parse::<ProjectPath>().is_ok()
        })
}
fn excluded(path: &str) -> bool {
    let mut parts = path.split('/');
    let first = parts.next().unwrap_or("");
    let second = parts.next().unwrap_or("");
    #[cfg(windows)]
    {
        first.eq_ignore_ascii_case(".plugness") && second.eq_ignore_ascii_case("state")
    }
    #[cfg(not(windows))]
    {
        first == ".plugness" && second == "state"
    }
}
pub fn verify(bytes: &[u8], expected: &Sha256) -> Result<Manifest, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| Error::Invalid("invalid JSON"))?;
    // Exact equality also rejects duplicate object keys, whitespace, alternate
    // escapes, number lexemes and key order; serde's duplicate-key collapse can
    // never turn such input into identical canonical bytes.
    if canonical::to_vec(&value).map_err(|_| Error::Invalid("invalid canonical value"))? != bytes {
        return Err(Error::Invalid("noncanonical bytes"));
    }
    if canonical::sha256_hex(bytes) != expected.as_str() {
        return Err(Error::DigestMismatch);
    }
    if !exact(&value, &["schema", "workcell_mode", "entries"])
        || value["schema"].as_u64() != Some(1)
        || value["workcell_mode"] != "copy"
    {
        return Err(Error::Invalid("invalid manifest shape"));
    }
    let rows = value["entries"]
        .as_array()
        .ok_or(Error::Invalid("entries must be array"))?;
    if rows.len() > MAX_ENTRIES {
        return Err(Error::TooManyEntries);
    }
    let mut entries = Vec::with_capacity(rows.len());
    let mut directories = BTreeSet::new();
    let mut previous: Option<&str> = None;
    for row in rows {
        let path = row["path"]
            .as_str()
            .ok_or(Error::Invalid("invalid path type"))?;
        if !portable(path) || excluded(path) {
            return Err(Error::Invalid("invalid manifest path"));
        }
        if previous.is_some_and(|p| p >= path) {
            return Err(Error::Invalid("entries not sorted unique"));
        }
        previous = Some(path);
        if let Some((parent, _)) = path.rsplit_once('/') {
            if !directories.contains(parent) {
                return Err(Error::Invalid("missing directory parent"));
            }
        }
        let kind = match row["kind"].as_str() {
            Some("directory") if exact(row, &["path", "kind"]) => {
                directories.insert(path);
                Kind::Directory
            }
            Some("file") if exact(row, &["path", "kind", "size", "sha256"]) => {
                let size = row["size"]
                    .as_u64()
                    .filter(|n| *n <= canonical::MAX_SAFE_INTEGER as u64)
                    .ok_or(Error::Invalid("invalid file size"))?;
                let sha256 = row["sha256"]
                    .as_str()
                    .and_then(|s| s.parse().ok())
                    .ok_or(Error::Invalid("invalid file digest"))?;
                Kind::File { size, sha256 }
            }
            _ => return Err(Error::Invalid("invalid entry shape")),
        };
        entries.push(Entry {
            path: path.into(),
            kind,
        });
    }
    Ok(Manifest { value, entries })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn digest(bytes: &[u8]) -> Sha256 {
        canonical::sha256_hex(bytes).parse().unwrap()
    }
    fn file(path: &str) -> Value {
        json!({"path":path,"kind":"file","size":0,"sha256":"0".repeat(64)})
    }
    fn check(entries: Value) -> Result<Manifest, Error> {
        let bytes =
            canonical::to_vec(&json!({"schema":1,"workcell_mode":"copy","entries":entries}))
                .unwrap();
        verify(&bytes, &digest(&bytes))
    }
    #[test]
    fn valid_manifest_preserves_entries_and_long_relative_paths() {
        let a = "a".repeat(200);
        let b = format!("{a}/{}", "b".repeat(200));
        let result = check(json!([{"path":a,"kind":"directory"},file(&b)])).unwrap();
        assert_eq!(result.entries().len(), 2);
        assert_eq!(result.entries()[1].path, b);
        assert_eq!(result.value()["schema"], 1);
    }
    #[test]
    fn rejects_shapes_paths_parent_conflicts_and_order() {
        for rows in [
            json!([file("../x")]),
            json!([file("a//b")]),
            json!([file("a\\b")]),
            json!([file("CON.txt")]),
            json!([file("a:stream")]),
            json!([file("a?")]),
            json!([file("a\u{7f}")]),
            json!([file("a/b")]),
            json!([file("a"), file("a/b")]),
            json!([file("b"), file("a")]),
            json!([file("a"), file("a")]),
            json!([{"path":"a","kind":"directory","extra":0}]),
            json!([{"path":"a","kind":"file","size":-1,"sha256":"0".repeat(64)}]),
            json!([{"path":"a","kind":"file","size":0,"sha256":"A".repeat(64)}]),
            json!([{"path":".plugness","kind":"directory"},file(".plugness/state")]),
        ] {
            assert!(check(rows).is_err());
        }
    }
    #[test]
    fn rejects_duplicate_keys_noncanonical_unknown_fields_and_wrong_hash() {
        for bytes in [
            br#"{"entries":[],"schema":1,"schema":1,"workcell_mode":"copy"}"#.as_slice(),
            br#"{"entries":[],"schema":1,"workcell_mode":"copy"} "#,
            br#"{"entries":[],"extra":0,"schema":1,"workcell_mode":"copy"}"#,
            br#"{"entries":[],"schema":1e0,"workcell_mode":"copy"}"#,
            b"{",
        ] {
            assert!(verify(bytes, &digest(bytes)).is_err());
        }
        let bytes = br#"{"entries":[],"schema":1,"workcell_mode":"copy"}"#;
        assert!(matches!(
            verify(bytes, &"0".repeat(64).parse().unwrap()),
            Err(Error::DigestMismatch)
        ));
        assert!(matches!(
            verify(&vec![b' '; MAX_BYTES + 1], &digest(b"")),
            Err(Error::TooLarge)
        ));
    }
    #[test]
    fn windows_state_exclusion_and_entry_bound() {
        #[cfg(windows)]
        assert!(
            check(json!([{"path":".PLUGNESS","kind":"directory"},file(".PLUGNESS/StAtE")]))
                .is_err()
        );
        assert!(matches!(
            check(Value::Array(vec![file("a"); MAX_ENTRIES + 1])),
            Err(Error::TooManyEntries)
        ));
    }
}
