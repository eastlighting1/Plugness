//! Pure IF-HOST-53 backup manifest and directory naming. No clock or filesystem.
use plugness_types::{ProjectPath, Sha256};
use serde_json::json;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: ProjectPath,
    /// SHA-256 of the exact original bytes, without line-ending normalization.
    /// None means the target was absent, rather than an empty original file.
    pub sha256_before: Option<Sha256>,
}

fn overlaps(left: &str, right: &str) -> bool {
    left == right
        || left
            .strip_prefix(right)
            .is_some_and(|suffix| suffix.starts_with('/'))
        || right
            .strip_prefix(left)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

/// Sort file rows and encode canonical JSON with one trailing LF. Reject paths
/// which could alias or collide in the portable backup directory layout.
pub fn encode(snapshot: &Sha256, host: &str, files: &[File]) -> Result<Vec<u8>, &'static str> {
    if !["claude", "codex"].contains(&host) {
        return Err("unsupported backup host");
    }
    let mut aliases = BTreeSet::new();
    for file in files {
        let path = file.path.as_str();
        if path == "." || path.parse::<ProjectPath>().is_err() {
            return Err("invalid backup path");
        }
        // Conservative Unicode uppercase folding also rejects ASCII Windows
        // case aliases; it is not a substitute for filesystem containment.
        let folded = path.to_uppercase();
        if overlaps(&folded, "BACKUP.JSON") || overlaps(&folded, ".PLUGNESS/STATE/BACKUPS") {
            return Err("backup path overlaps reserved layout");
        }
        if aliases
            .iter()
            .any(|previous: &String| overlaps(previous, &folded))
        {
            return Err("backup paths collide");
        }
        aliases.insert(folded);
    }
    let mut sorted: Vec<_> = files.iter().collect();
    sorted.sort_by(|left, right| left.path.cmp(&right.path));
    let value = json!({
        "schema":1,
        "snapshot_id":format!("sha256:{}", snapshot.as_str()),
        "host":host,
        "files":sorted.into_iter().map(|file|json!({
            "path":file.path.as_str(),
            "existed":file.sha256_before.is_some(),
            "sha256_before":file.sha256_before.as_ref().map(|hash|format!("sha256:{}",hash.as_str())),
        })).collect::<Vec<_>>()
    });
    let mut bytes = crate::canonical::to_vec(&value).map_err(|_| "invalid backup record")?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// UTC input is supplied by the caller. Require an actual Gregorian date and
/// ordinary UTC second, not arbitrary digit strings or a path fragment.
pub fn directory(timestamp: &str, snapshot: &Sha256) -> Result<String, &'static str> {
    let bytes = timestamp.as_bytes();
    if bytes.len() != 16
        || bytes[8] != b'T'
        || bytes[15] != b'Z'
        || bytes
            .iter()
            .enumerate()
            .any(|(i, byte)| i != 8 && i != 15 && !byte.is_ascii_digit())
    {
        return Err("invalid backup UTC timestamp");
    }
    let number = |start: usize, end: usize| -> u32 {
        bytes[start..end]
            .iter()
            .fold(0, |value, digit| value * 10 + u32::from(digit - b'0'))
    };
    let year = number(0, 4);
    let month = number(4, 6);
    let day = number(6, 8);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    if year == 0
        || day == 0
        || day > days
        || number(9, 11) > 23
        || number(11, 13) > 59
        || number(13, 15) > 59
    {
        return Err("invalid backup UTC date or time");
    }
    Ok(format!("{timestamp}-{}", &snapshot.as_str()[..8]))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snapshot() -> Sha256 {
        "abcdef01".repeat(8).parse().unwrap()
    }
    fn file(path: &str, bytes: Option<&[u8]>) -> File {
        File {
            path: path.parse().unwrap(),
            sha256_before: bytes.map(|bytes| crate::canonical::sha256_hex(bytes).parse().unwrap()),
        }
    }
    #[test]
    fn sorted_canonical_manifest_distinguishes_absent_empty_and_raw_bytes() {
        let files = vec![
            file("z", None),
            file("a", Some(b"x\r\n")),
            file("empty", Some(b"")),
        ];
        let bytes = encode(&snapshot(), "claude", &files).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["schema"], 1);
        assert_eq!(
            value["snapshot_id"],
            format!("sha256:{}", snapshot().as_str())
        );
        assert_eq!(value["files"][0]["path"], "a");
        assert_eq!(
            value["files"][0]["sha256_before"],
            format!("sha256:{}", crate::canonical::sha256_hex(b"x\r\n"))
        );
        assert_ne!(
            value["files"][0]["sha256_before"],
            format!("sha256:{}", crate::canonical::sha256_hex(b"x\n"))
        );
        assert_eq!(value["files"][1]["existed"], true);
        assert_eq!(
            value["files"][2],
            json!({"path":"z","existed":false,"sha256_before":null})
        );
        let mut canonical = crate::canonical::to_vec(&value).unwrap();
        canonical.push(b'\n');
        assert_eq!(bytes, canonical);
        assert_eq!(
            bytes,
            encode(
                &snapshot(),
                "claude",
                &files.into_iter().rev().collect::<Vec<_>>()
            )
            .unwrap()
        );
    }
    #[test]
    fn rejects_aliases_ancestors_and_backup_layout_collisions() {
        for paths in [
            vec!["a", "a"],
            vec!["A", "a"],
            vec!["dir", "DIR/file"],
            vec!["backup.json"],
            vec!["BACKUP.JSON/a"],
            vec![".plugness/state/backups/x"],
            vec![".plugness/state"],
            vec!["."],
        ] {
            assert!(
                encode(
                    &snapshot(),
                    "codex",
                    &paths
                        .iter()
                        .map(|path| file(path, None))
                        .collect::<Vec<_>>()
                )
                .is_err(),
                "{paths:?}"
            );
        }
        assert!(encode(&snapshot(), "other", &[]).is_err());
        assert!(
            encode(
                &snapshot(),
                "codex",
                &[
                    file("dir/a", None),
                    file("dir/b", None),
                    file("a-backup.json", None)
                ]
            )
            .is_ok()
        );
    }
    #[test]
    fn directory_validates_calendar_and_utc_format() {
        for timestamp in [
            "20261130T235959Z",
            "20000229T000000Z",
            "20240229T012345Z",
            "00010101T000000Z",
        ] {
            assert_eq!(
                directory(timestamp, &snapshot()).unwrap(),
                format!("{timestamp}-abcdef01")
            );
        }
        for timestamp in [
            "00000101T000000Z",
            "19000229T000000Z",
            "20230229T000000Z",
            "20260431T000000Z",
            "20260001T000000Z",
            "20261301T000000Z",
            "20260100T000000Z",
            "20260101T240000Z",
            "20260101T006000Z",
            "20260101T000060Z",
            "20260101t000000Z",
            "20260101T000000z",
            "2026-01-01T000000Z",
            "../20260101T000000Z",
            "한글",
        ] {
            assert!(directory(timestamp, &snapshot()).is_err(), "{timestamp}");
        }
    }
}
