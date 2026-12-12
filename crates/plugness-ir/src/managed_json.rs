//! Explicit managed JSON entry selection, without host key or ownership guesses.
//! The adapter owns the complete selector inventory. This module cannot detect
//! unlisted managed entries or certify that an inventory covers a host file.
use crate::canonical;
use plugness_types::Sha256;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    pub id: String,
    pub pointer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidId,
    InvalidPointer,
    DuplicateId,
    DuplicatePointer,
    OverlappingPointers,
    WrongContainer,
    InvalidArrayIndex,
    Canonical(canonical::CanonicalError),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Selection {
    /// Found IDs and raw values have matching positions, sorted by ID.
    pub ids: Vec<String>,
    pub selected: Vec<Value>,
    pub hashes: BTreeMap<String, Sha256>,
    /// Confirmed absent paths; callers must not treat a partial selection as clean.
    pub missing: Vec<String>,
    /// JCS hash of `selected`, not of the entire file or of the selector metadata.
    pub aggregate_sha256: Sha256,
}

fn tokens(pointer: &str) -> Result<Vec<String>, Error> {
    if pointer.is_empty() {
        return Ok(vec![]);
    }
    let suffix = pointer.strip_prefix('/').ok_or(Error::InvalidPointer)?;
    suffix
        .split('/')
        .map(|token| {
            let mut result = String::new();
            let mut chars = token.chars();
            while let Some(ch) = chars.next() {
                if ch == '~' {
                    result.push(match chars.next() {
                        Some('0') => '~',
                        Some('1') => '/',
                        _ => return Err(Error::InvalidPointer),
                    });
                } else {
                    result.push(ch);
                }
            }
            Ok(result)
        })
        .collect()
}

fn lookup<'a>(document: &'a Value, tokens: &[String]) -> Result<Option<&'a Value>, Error> {
    let mut current = document;
    for token in tokens {
        current = match current {
            Value::Object(object) => match object.get(token) {
                Some(value) => value,
                None => return Ok(None),
            },
            Value::Array(array) => {
                // RFC 6901's '-' denotes the nonexistent element after the array.
                if token == "-" {
                    return Ok(None);
                }
                if token.is_empty()
                    || !token.bytes().all(|byte| byte.is_ascii_digit())
                    || (token.len() > 1 && token.starts_with('0'))
                {
                    return Err(Error::InvalidArrayIndex);
                }
                let Some(value) = token
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| array.get(index))
                else {
                    return Ok(None);
                };
                value
            }
            _ => return Err(Error::WrongContainer),
        };
    }
    Ok(Some(current))
}

fn hash(value: &Value) -> Result<Sha256, Error> {
    Ok(canonical::hash(value)
        .map_err(Error::Canonical)?
        .parse()
        .expect("SHA-256 hex"))
}

/// Select exact RFC 6901 paths. The empty pointer explicitly selects the root.
/// Duplicate or ancestor/descendant scopes are rejected before reading values.
/// Entry order is lexical selector ID order, independent of document/object or
/// caller selector order; array order inside a selected value stays unchanged.
/// This is an internal adapter ordering contract, not a new host-file format.
pub fn select(document: &Value, selectors: &[Selector]) -> Result<Selection, Error> {
    let mut ordered = BTreeMap::new();
    let mut paths: Vec<Vec<String>> = vec![];
    for selector in selectors {
        if selector.id.is_empty() || selector.id.chars().any(char::is_control) {
            return Err(Error::InvalidId);
        }
        let path = tokens(&selector.pointer)?;
        for existing in &paths {
            if existing == &path {
                return Err(Error::DuplicatePointer);
            }
            if existing.starts_with(&path) || path.starts_with(existing) {
                return Err(Error::OverlappingPointers);
            }
        }
        paths.push(path.clone());
        if ordered.insert(selector.id.clone(), path).is_some() {
            return Err(Error::DuplicateId);
        }
    }
    let mut ids = vec![];
    let mut selected = vec![];
    let mut hashes = BTreeMap::new();
    let mut missing = vec![];
    for (id, path) in ordered {
        match lookup(document, &path)? {
            Some(value) => {
                hashes.insert(id.clone(), hash(value)?);
                ids.push(id);
                selected.push(value.clone());
            }
            None => missing.push(id),
        }
    }
    let aggregate_sha256 = hash(&Value::Array(selected.clone()))?;
    Ok(Selection {
        ids,
        selected,
        hashes,
        missing,
        aggregate_sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn selector(id: &str, pointer: &str) -> Selector {
        Selector {
            id: id.into(),
            pointer: pointer.into(),
        }
    }

    #[test]
    fn stable_entry_order_ignores_unmanaged_values_but_preserves_managed_arrays() {
        let document = json!({"a":{"z":2,"a":1},"b":[1,2],"user":"first"});
        let selected = select(
            &document,
            &[selector("second", "/b"), selector("first", "/a")],
        )
        .unwrap();
        assert_eq!(selected.ids, ["first", "second"]);
        assert_eq!(selected.selected, [json!({"a":1,"z":2}), json!([1, 2])]);
        assert!(selected.missing.is_empty());
        assert_eq!(selected.hashes["first"], hash(&document["a"]).unwrap());
        let mut edited = document.clone();
        edited["user"] = json!({"arbitrary":"user changes"});
        let reordered = select(
            &edited,
            &[selector("first", "/a"), selector("second", "/b")],
        )
        .unwrap();
        assert_eq!(selected, reordered);
        edited["b"] = json!([2, 1]);
        assert_ne!(
            selected.aggregate_sha256,
            select(
                &edited,
                &[selector("first", "/a"), selector("second", "/b")]
            )
            .unwrap()
            .aggregate_sha256
        );
        assert_eq!(document["user"], "first");
    }

    #[test]
    fn escaped_keys_root_missing_and_malformed_traversal_are_distinct() {
        let doc = json!({"a/b":{"~key":null},"array":["value"],"":true});
        let result = select(
            &doc,
            &[
                selector("escaped", "/a~1b/~0key"),
                selector("empty", "/"),
                selector("missing", "/absent"),
                selector("index", "/array/0"),
            ],
        )
        .unwrap();
        assert_eq!(result.missing, ["missing"]);
        assert_eq!(result.selected, [json!(true), Value::Null, json!("value")]);
        assert_eq!(
            select(&doc, &[selector("root", "")])
                .unwrap()
                .selected
                .as_slice(),
            std::slice::from_ref(&doc)
        );
        assert_eq!(
            select(&doc, &[selector("end", "/array/-")])
                .unwrap()
                .missing,
            ["end"]
        );
        assert_eq!(
            select(&doc, &[selector("huge", "/array/999999999999999999999999")])
                .unwrap()
                .missing,
            ["huge"]
        );
        assert_eq!(
            select(&doc, &[selector("bad", "/array/00")]),
            Err(Error::InvalidArrayIndex)
        );
        assert_eq!(
            select(&doc, &[selector("bad", "/array/0/child")]),
            Err(Error::WrongContainer)
        );
        for pointer in ["a", "/bad~", "/bad~2", "/bad~01~"] {
            assert_eq!(
                select(&doc, &[selector("bad", pointer)]),
                Err(Error::InvalidPointer)
            );
        }
    }

    #[test]
    fn rejects_duplicate_or_overlapping_scopes_and_unsupported_canonical_values() {
        let doc = json!({"a":{"b":1},"ab":2});
        for selectors in [
            vec![selector("a", "/a"), selector("b", "/a/b")],
            vec![selector("b", "/a/b"), selector("a", "/a")],
            vec![selector("root", ""), selector("a", "/a")],
        ] {
            assert_eq!(select(&doc, &selectors), Err(Error::OverlappingPointers));
        }
        assert!(select(&doc, &[selector("a", "/a"), selector("ab", "/ab")]).is_ok());
        assert_eq!(
            select(&doc, &[selector("a", "/a"), selector("b", "/a")]),
            Err(Error::DuplicatePointer)
        );
        assert_eq!(
            select(&doc, &[selector("same", "/a"), selector("same", "/ab")]),
            Err(Error::DuplicateId)
        );
        assert!(matches!(
            select(&json!({"a":1.5}), &[selector("a", "/a")]),
            Err(Error::Canonical(_))
        ));
        assert_eq!(select(&doc, &[selector("", "/a")]), Err(Error::InvalidId));
        assert!(select(&doc, &[]).unwrap().selected.is_empty());
    }
}
