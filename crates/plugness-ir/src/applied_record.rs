//! IF-HOST-54 applied-file record contract. This describes recorded managed
//! units; it does not locate host JSON entries or authorize file writes.
use plugness_types::{ProjectPath, Sha256};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Internal bounded-read policy, not a claimed host configuration limit.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub snapshot_id: Sha256,
    pub hosts: BTreeMap<String, Host>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub manifest_version: String,
    pub files: Vec<File>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Whole,
    Block,
    JsonEntries,
}
impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Block => "block",
            Self::JsonEntries => "json_entries",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: ProjectPath,
    pub kind: Kind,
    pub managed_sha256: Sha256,
    pub entries: Option<Vec<Entry>>,
    pub block_lines: Option<u64>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub sha256: Sha256,
}

fn closed<'a>(
    value: &'a Value,
    fields: &[&str],
) -> Result<&'a serde_json::Map<String, Value>, &'static str> {
    let object = value.as_object().ok_or("expected record object")?;
    if object.keys().any(|key| !fields.contains(&key.as_str())) {
        return Err("unknown record member");
    }
    Ok(object)
}
fn text(value: &Value) -> Result<&str, &'static str> {
    value
        .as_str()
        .filter(|value| !value.is_empty() && !value.contains('\0'))
        .ok_or("expected nonempty record string")
}
fn hash(value: &Value) -> Result<Sha256, &'static str> {
    value
        .as_str()
        .and_then(|value| value.strip_prefix("sha256:"))
        .ok_or("record hash prefix missing")?
        .parse()
        .map_err(|_| "invalid record hash")
}
fn file(value: &Value) -> Result<File, &'static str> {
    closed(
        value,
        &["path", "kind", "managed_sha256", "entries", "block_lines"],
    )?;
    let raw_path = text(&value["path"])?;
    let path: ProjectPath = raw_path.parse().map_err(|_| "invalid managed file path")?;
    if path.as_str() == "." || path.as_str() != raw_path {
        return Err("managed file path is not canonical");
    }
    let kind = match value["kind"].as_str() {
        Some("whole") => Kind::Whole,
        Some("block") => Kind::Block,
        Some("json_entries") => Kind::JsonEntries,
        _ => return Err("invalid managed file kind"),
    };
    let entries = match value.get("entries") {
        None => None,
        Some(value) if kind == Kind::JsonEntries => {
            let mut ids = BTreeSet::new();
            let mut entries = Vec::new();
            for entry in value.as_array().ok_or("entries must be an array")? {
                closed(entry, &["id", "sha256"])?;
                let id = text(&entry["id"])?;
                if !ids.insert(id) {
                    return Err("duplicate managed entry identity");
                }
                entries.push(Entry {
                    id: id.into(),
                    sha256: hash(&entry["sha256"])?,
                });
            }
            Some(entries)
        }
        Some(_) => return Err("entries metadata requires json_entries kind"),
    };
    let block_lines = match value.get("block_lines") {
        None => None,
        Some(value) if kind == Kind::Block => Some(
            value
                .as_u64()
                .filter(|value| *value > 0 && *value <= crate::canonical::MAX_SAFE_INTEGER as u64)
                .ok_or("invalid block line count")?,
        ),
        Some(_) => return Err("block_lines metadata requires block kind"),
    };
    Ok(File {
        path,
        kind,
        managed_sha256: hash(&value["managed_sha256"])?,
        entries,
        block_lines,
    })
}

/// Parse with duplicate-key rejection at every level and strict record fields.
/// Whitespace is accepted on read; writers use encode's canonical JSON + LF.
pub fn parse(bytes: &[u8]) -> Result<Record, &'static str> {
    if bytes.len() > MAX_BYTES {
        return Err("applied record exceeds byte limit");
    }
    let value =
        crate::document::parse_unique_json(bytes).map_err(|_| "invalid applied record JSON")?;
    closed(&value, &["schema", "snapshot_id", "hosts"])?;
    if value["schema"].as_u64() != Some(1) {
        return Err("unsupported applied record schema");
    }
    let hosts = value["hosts"].as_object().ok_or("host records missing")?;
    let mut parsed = BTreeMap::new();
    for (name, host) in hosts {
        if !["claude", "codex"].contains(&name.as_str()) {
            return Err("unsupported recorded host");
        }
        closed(host, &["manifest_version", "files"])?;
        let manifest_version = text(&host["manifest_version"])?.to_owned();
        let files = host["files"]
            .as_array()
            .ok_or("managed file list missing")?
            .iter()
            .map(file)
            .collect::<Result<Vec<_>, _>>()?;
        if files
            .windows(2)
            .any(|pair| pair[0].path.as_str() >= pair[1].path.as_str())
        {
            return Err("managed files must have unique sorted paths");
        }
        parsed.insert(
            name.clone(),
            Host {
                manifest_version,
                files,
            },
        );
    }
    Ok(Record {
        snapshot_id: hash(&value["snapshot_id"])?,
        hosts: parsed,
    })
}

/// Canonicalize the record and sort file paths without mutating the caller.
/// Entry order is retained: adapter-owned entry ordering is not defined here.
pub fn encode(record: &Record) -> Result<Vec<u8>, &'static str> {
    let mut hosts = serde_json::Map::new();
    for (name, host) in &record.hosts {
        let mut files: Vec<_> = host.files.iter().collect();
        files.sort_by(|left, right| left.path.as_str().cmp(right.path.as_str()));
        let files: Vec<_> = files.into_iter().map(|file| {
            let mut value = json!({"path":file.path.as_str(),"kind":file.kind.as_str(),"managed_sha256":format!("sha256:{}",file.managed_sha256.as_str())});
            if let Some(entries) = &file.entries {
                value["entries"] = json!(entries.iter().map(|entry| json!({"id":entry.id,"sha256":format!("sha256:{}",entry.sha256.as_str())})).collect::<Vec<_>>());
            }
            if let Some(lines) = file.block_lines { value["block_lines"] = json!(lines); }
            value
        }).collect();
        hosts.insert(
            name.clone(),
            json!({"manifest_version":host.manifest_version,"files":files}),
        );
    }
    let value = json!({"schema":1,"snapshot_id":format!("sha256:{}",record.snapshot_id.as_str()),"hosts":hosts});
    let mut bytes =
        crate::canonical::to_vec(&value).map_err(|_| "applied record cannot be canonicalized")?;
    bytes.push(b'\n');
    // Public typed fields are mutable; do not serialize invalid combinations.
    parse(&bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn value() -> Value {
        let hash = format!("sha256:{}", "a".repeat(64));
        json!({"schema":1,"snapshot_id":hash,"hosts":{"claude":{"manifest_version":"fixture-v1","files":[
            {"path":".mcp.json","kind":"json_entries","managed_sha256":hash,"entries":[{"id":"server:plugness","sha256":hash}]},
            {"path":"CLAUDE.md","kind":"block","managed_sha256":hash,"block_lines":14},
            {"path":"generated.sh","kind":"whole","managed_sha256":hash}]}}})
    }
    #[test]
    fn canonical_roundtrip_sorts_files_without_altering_entry_order_or_input() {
        let mut record = parse(&serde_json::to_vec(&value()).unwrap()).unwrap();
        record.hosts.get_mut("claude").unwrap().files.reverse();
        let before = record.clone();
        let bytes = encode(&record).unwrap();
        assert_eq!(record, before);
        assert!(bytes.ends_with(b"\n"));
        let decoded = parse(&bytes).unwrap();
        assert_eq!(decoded.hosts["claude"].files[0].path.as_str(), ".mcp.json");
        assert_eq!(encode(&decoded).unwrap(), bytes);
        assert_eq!(
            &bytes[..bytes.len() - 1],
            crate::canonical::to_vec(&serde_json::from_slice(&bytes).unwrap()).unwrap()
        );
    }
    #[test]
    fn malformed_and_ambiguous_records_are_rejected() {
        for (pointer, replacement) in [
            ("/schema", json!(2)),
            ("/snapshot_id", json!("a".repeat(64))),
            ("/hosts/claude/files/0/path", json!("../escape")),
            ("/hosts/claude/files/0/path", json!("dir/")),
            ("/hosts/claude/files/0/path", json!(".")),
            ("/hosts/claude/files/0/kind", json!("unknown")),
            ("/hosts/claude/files/1/block_lines", json!(0)),
            ("/hosts/claude/files/1/block_lines", json!(null)),
            ("/hosts/claude/files/0/entries", json!(null)),
        ] {
            let mut invalid = value();
            *invalid.pointer_mut(pointer).unwrap() = replacement;
            assert!(
                parse(&serde_json::to_vec(&invalid).unwrap()).is_err(),
                "{pointer}"
            );
        }
        for duplicate in [
            b"{\"schema\":1,\"schema\":1}".as_slice(),
            b"{\"hosts\":{\"claude\":{},\"claude\":{}}}",
        ] {
            assert!(parse(duplicate).is_err());
        }
        let mut invalid = value();
        invalid["extra"] = json!(true);
        assert!(parse(&serde_json::to_vec(&invalid).unwrap()).is_err());
        let mut invalid = value();
        invalid["hosts"]["claude"]["files"][1]["path"] = json!(".mcp.json");
        assert!(parse(&serde_json::to_vec(&invalid).unwrap()).is_err());
        let mut invalid = value();
        invalid["hosts"]["claude"]["files"][0]["entries"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"server:plugness","sha256":format!("sha256:{}","b".repeat(64))}));
        assert!(parse(&serde_json::to_vec(&invalid).unwrap()).is_err());
        assert!(parse(&vec![b' '; MAX_BYTES + 1]).is_err());
    }
    #[test]
    fn optional_metadata_is_not_fabricated_and_kind_mismatch_cannot_encode() {
        let mut source = value();
        source["hosts"]["claude"]["files"][0]
            .as_object_mut()
            .unwrap()
            .remove("entries");
        source["hosts"]["claude"]["files"][1]
            .as_object_mut()
            .unwrap()
            .remove("block_lines");
        let mut record = parse(&serde_json::to_vec(&source).unwrap()).unwrap();
        assert!(record.hosts["claude"].files[0].entries.is_none());
        assert!(record.hosts["claude"].files[1].block_lines.is_none());
        record.hosts.get_mut("claude").unwrap().files[2].block_lines = Some(1);
        assert!(encode(&record).is_err());
    }
}
