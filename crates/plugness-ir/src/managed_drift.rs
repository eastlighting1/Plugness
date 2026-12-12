//! IF-HOST-54/55 managed-content comparison. No filesystem or host-key guesses.
//! Missing observations here mean confirmed absence, not unreadable/unknown data.
use crate::{canonical, instruction_block};
use plugness_types::Sha256;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ok,
    Modified,
    Missing,
    StaleSnapshot,
}
impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Modified => "modified",
            Self::Missing => "missing",
            Self::StaleSnapshot => "stale_snapshot",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub state: State,
    pub actual_sha256: Option<Sha256>,
}
fn absent() -> Observation {
    Observation {
        state: State::Missing,
        actual_sha256: None,
    }
}
fn malformed() -> Observation {
    Observation {
        state: State::Modified,
        actual_sha256: None,
    }
}
fn normalized(bytes: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' {
            result.push(b'\n');
            index += usize::from(bytes.get(index + 1) == Some(&b'\n'));
        } else {
            result.push(bytes[index]);
        }
        index += 1;
    }
    result
}
fn hash(bytes: &[u8]) -> Sha256 {
    canonical::sha256_hex(bytes)
        .parse()
        .expect("SHA-256 hexadecimal")
}
/// IF-HOST-54 normalizes line endings before managed hashes. The transformation
/// preserves every non-CR byte, including non-UTF8 bytes in whole-file content.
pub fn normalized_hash(bytes: &[u8]) -> Sha256 {
    hash(&normalized(bytes))
}
fn compared(actual: Sha256, expected: &Sha256) -> Observation {
    Observation {
        state: if &actual == expected {
            State::Ok
        } else {
            State::Modified
        },
        actual_sha256: Some(actual),
    }
}

pub fn whole(bytes: Option<&[u8]>, expected: &Sha256) -> Observation {
    bytes.map_or_else(absent, |bytes| compared(normalized_hash(bytes), expected))
}

/// Only the exact managed block affects drift. User text before/after it is
/// ignored. Invalid markers or an invalid snapshot line cannot produce `ok`.
/// Hash modifications take precedence over stale snapshot classification.
pub fn block(bytes: Option<&[u8]>, expected: &Sha256, current_snapshot: &Sha256) -> Observation {
    let Some(bytes) = bytes else {
        return absent();
    };
    let normalized = normalized(bytes);
    let Ok(text) = std::str::from_utf8(&normalized) else {
        return malformed();
    };
    let range = match instruction_block::locate(text) {
        Ok(Some(range)) => range,
        Ok(None) => return absent(),
        Err(_) => return malformed(),
    };
    let managed = &text[range];
    let mut observation = compared(hash(managed.as_bytes()), expected);
    if observation.state == State::Modified {
        return observation;
    }
    let mut snapshots = managed
        .lines()
        .filter(|line| line.starts_with("plugness-snapshot:"));
    let snapshot = snapshots.next().and_then(|line| {
        line.strip_prefix("plugness-snapshot: sha256:")?
            .parse::<Sha256>()
            .ok()
    });
    if snapshots.next().is_some() || snapshot.is_none() {
        observation.state = State::Modified;
    } else if snapshot.as_ref() != Some(current_snapshot) {
        observation.state = State::StaleSnapshot;
    }
    observation
}

/// The host adapter selects the recorded managed entries in its defined order.
/// Unknown host schemas must not call this with an invented empty selection.
/// `None` means the adapter confirmed a required managed part is absent;
/// `Some(&[])` is the observed, deliberately empty managed entry array.
pub fn json_entries(
    selected: Option<&[Value]>,
    expected: &Sha256,
) -> Result<Observation, canonical::CanonicalError> {
    let Some(selected) = selected else {
        return Ok(absent());
    };
    let bytes = canonical::to_vec(&Value::Array(selected.to_vec()))?;
    Ok(compared(hash(&bytes), expected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn snapshot(letter: char) -> Sha256 {
        letter.to_string().repeat(64).parse().unwrap()
    }

    #[test]
    fn managed_block_ignores_user_bytes_and_normalizes_line_endings() {
        let id = snapshot('a');
        let generated = instruction_block::generate(&id);
        for managed in [
            generated.text().to_owned(),
            generated.text().replace('\n', "\r\n"),
            generated.text().replace('\n', "\r"),
        ] {
            let content = format!("User notes\r\n한글\n{managed}Changed user suffix\n");
            let observation = block(Some(content.as_bytes()), generated.sha256(), &id);
            assert_eq!(observation.state, State::Ok);
            assert_eq!(observation.actual_sha256.as_ref(), Some(generated.sha256()));
        }
        let changed = generated.text().replace("Advice:", "Different advice:");
        assert_eq!(
            block(Some(changed.as_bytes()), generated.sha256(), &id).state,
            State::Modified
        );
    }

    #[test]
    fn missing_malformed_and_stale_snapshots_never_report_ok() {
        let id = snapshot('a');
        let current = snapshot('b');
        let generated = instruction_block::generate(&id);
        assert_eq!(block(None, generated.sha256(), &id).state, State::Missing);
        assert_eq!(
            block(Some(b"User file\n"), generated.sha256(), &id).state,
            State::Missing
        );
        for content in [
            "<!-- plugness:begin -->\nunfinished",
            "<!-- plugness:end -->\n",
            "<!-- plugness:begin -->\n<!-- plugness:begin -->\n<!-- plugness:end -->\n",
        ] {
            let observation = block(Some(content.as_bytes()), generated.sha256(), &id);
            assert_eq!(observation.state, State::Modified);
            assert!(observation.actual_sha256.is_none());
        }
        assert_eq!(
            block(Some(&[0xff]), generated.sha256(), &id).state,
            State::Modified
        );
        let stale = block(
            Some(generated.text().as_bytes()),
            generated.sha256(),
            &current,
        );
        assert_eq!(stale.state, State::StaleSnapshot);
        assert_eq!(stale.actual_sha256.as_ref(), Some(generated.sha256()));
        let modified = generated.text().replace("Advice:", "Edited:");
        assert_eq!(
            block(Some(modified.as_bytes()), generated.sha256(), &current).state,
            State::Modified
        );
        for line in [
            "",
            "plugness-snapshot: not-a-hash\n",
            "plugness-snapshot: sha256:abcd\n",
            &format!(
                "plugness-snapshot: sha256:{}\nplugness-snapshot: sha256:{}\n",
                id.as_str(),
                id.as_str()
            ),
        ] {
            let text = format!(
                "{}\n{line}{}\n",
                instruction_block::BEGIN,
                instruction_block::END
            );
            let hash = normalized_hash(text.as_bytes());
            assert_eq!(
                block(Some(text.as_bytes()), &hash, &id).state,
                State::Modified
            );
        }
    }

    #[test]
    fn whole_files_preserve_binary_bytes_and_distinguish_absence_from_empty() {
        let expected = normalized_hash(b"\xff\na\nb\n");
        assert_eq!(whole(Some(b"\xff\r\na\rb\n"), &expected).state, State::Ok);
        assert_eq!(
            whole(Some(b"\xfe\r\na\rb\n"), &expected).state,
            State::Modified
        );
        assert_eq!(whole(None, &expected).state, State::Missing);
        assert_eq!(whole(Some(b""), &normalized_hash(b"")).state, State::Ok);
    }

    #[test]
    fn explicit_json_selection_is_canonical_but_order_is_not_invented() {
        let entries = [json!({"z":1,"a":"command"}), json!("permission")];
        let expected =
            hash(&canonical::to_vec(&json!([{"a":"command","z":1},"permission"])).unwrap());
        assert_eq!(
            json_entries(Some(&entries), &expected).unwrap().state,
            State::Ok
        );
        assert_eq!(
            json_entries(Some(&[entries[1].clone(), entries[0].clone()]), &expected)
                .unwrap()
                .state,
            State::Modified
        );
        assert_eq!(json_entries(None, &expected).unwrap().state, State::Missing);
        assert_eq!(
            json_entries(Some(&[]), &hash(b"[]")).unwrap().state,
            State::Ok
        );
        assert!(json_entries(Some(&[json!(1.5)]), &expected).is_err());
    }
}
