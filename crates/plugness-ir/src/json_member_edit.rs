//! Byte-preserving object-member proposals for shared JSON files (IF-HOST-46/47).
//! This editor does not write files or establish ownership of the requested key.
use crate::{canonical, document};
use serde_json::{Map, Value};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    InvalidJson,
    NotObject,
    NotArray,
    InvalidPointer,
    InvalidIndex,
    InvalidValue,
    DepthLimit,
    InvalidStructure,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Update {
    pub bytes: Vec<u8>,
    pub changed: bool,
}

fn whitespace(bytes: &[u8], mut offset: usize) -> usize {
    while bytes.get(offset).is_some_and(u8::is_ascii_whitespace) {
        offset += 1;
    }
    offset
}
fn string_end(bytes: &[u8], start: usize) -> Result<usize, Error> {
    if bytes.get(start) != Some(&b'"') {
        return Err(Error::InvalidStructure);
    }
    let mut offset = start + 1;
    while let Some(&byte) = bytes.get(offset) {
        match byte {
            b'"' => return Ok(offset + 1),
            b'\\' => offset += 2,
            _ => offset += 1,
        }
    }
    Err(Error::InvalidStructure)
}

/// The input has already passed strict JSON parsing. This bounded, iterative
/// scanner only locates lexical ranges; it never interprets unchecked JSON.
fn value_end(bytes: &[u8], start: usize) -> Result<usize, Error> {
    match bytes.get(start) {
        Some(b'"') => string_end(bytes, start),
        Some(b'{' | b'[') => {
            let mut depth = 0usize;
            let mut offset = start;
            while let Some(&byte) = bytes.get(offset) {
                match byte {
                    b'"' => {
                        offset = string_end(bytes, offset)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth = depth.checked_sub(1).ok_or(Error::InvalidStructure)?;
                        if depth == 0 {
                            return Ok(offset + 1);
                        }
                    }
                    _ => (),
                }
                offset += 1;
            }
            Err(Error::InvalidStructure)
        }
        Some(_) => {
            let mut offset = start;
            while bytes.get(offset).is_some_and(|byte| {
                !byte.is_ascii_whitespace() && !matches!(byte, b',' | b'}' | b']')
            }) {
                offset += 1;
            }
            if offset == start {
                Err(Error::InvalidStructure)
            } else {
                Ok(offset)
            }
        }
        None => Err(Error::InvalidStructure),
    }
}

struct Member {
    value: Option<Range<usize>>,
    close: usize,
    has_members: bool,
}
fn member(bytes: &[u8], start: usize, target: &str) -> Result<Member, Error> {
    if bytes.get(start) != Some(&b'{') {
        return Err(Error::NotObject);
    }
    let mut offset = whitespace(bytes, start + 1);
    let mut found = None;
    let mut has_members = false;
    loop {
        if bytes.get(offset) == Some(&b'}') {
            return Ok(Member {
                value: found,
                close: offset,
                has_members,
            });
        }
        let end = string_end(bytes, offset)?;
        let key: String =
            serde_json::from_slice(&bytes[offset..end]).map_err(|_| Error::InvalidStructure)?;
        offset = whitespace(bytes, end);
        if bytes.get(offset) != Some(&b':') {
            return Err(Error::InvalidStructure);
        }
        let value_start = whitespace(bytes, offset + 1);
        let value_end = value_end(bytes, value_start)?;
        if key == target {
            found = Some(value_start..value_end);
        }
        has_members = true;
        offset = whitespace(bytes, value_end);
        match bytes.get(offset) {
            Some(b',') => offset = whitespace(bytes, offset + 1),
            Some(b'}') => (),
            _ => return Err(Error::InvalidStructure),
        }
    }
}
fn nested(path: &[&str], key: &str, value: &Value) -> Value {
    let mut result = Value::Object(Map::from_iter([(key.to_owned(), value.clone())]));
    for key in path.iter().rev() {
        result = Value::Object(Map::from_iter([((*key).to_owned(), result)]));
    }
    result
}
fn splice(bytes: &[u8], range: Range<usize>, replacement: &[u8]) -> Result<Update, Error> {
    let length = bytes.len() - range.len() + replacement.len();
    if length > document::MAX_IR_BYTES {
        return Err(Error::TooLarge);
    }
    let mut output = Vec::with_capacity(length);
    output.extend_from_slice(&bytes[..range.start]);
    output.extend_from_slice(replacement);
    output.extend_from_slice(&bytes[range.end..]);
    Ok(Update {
        changed: output != bytes,
        bytes: output,
    })
}
fn insert(bytes: &[u8], member: Member, key: &str, value: &Value) -> Result<Update, Error> {
    let mut addition = Vec::new();
    if member.has_members {
        addition.push(b',');
    }
    addition.extend(
        canonical::to_vec(&Value::String(key.to_owned())).map_err(|_| Error::InvalidValue)?,
    );
    addition.push(b':');
    addition.extend(canonical::to_vec(value).map_err(|_| Error::InvalidValue)?);
    splice(bytes, member.close..member.close, &addition)
}

/// Upsert one member of an object reached solely through object keys.
/// Empty input denotes an absent file and creates a canonical object plus LF;
/// nonempty whitespace-only input is invalid. Existing JSON may contain user
/// formatting and numbers outside the canonical integer subset; these bytes
/// remain untouched. Newly supplied values must support canonical encoding.
/// Missing parent objects are created, but existing non-object parents fail.
/// A semantic no-op returns the original bytes, including the managed value's
/// original formatting. Insertions add delimiters without removing user bytes.
pub fn upsert(
    bytes: &[u8],
    object_path: &[&str],
    key: &str,
    value: &Value,
) -> Result<Update, Error> {
    if bytes.len() > document::MAX_IR_BYTES {
        return Err(Error::TooLarge);
    }
    if object_path.len() >= plugness_types::parameters::defaults::IR_MAX_DEPTH {
        return Err(Error::DepthLimit);
    }
    let replacement = canonical::to_vec(value).map_err(|_| Error::InvalidValue)?;
    if bytes.is_empty() {
        let mut output =
            canonical::to_vec(&nested(object_path, key, value)).map_err(|_| Error::InvalidValue)?;
        output.push(b'\n');
        return splice(bytes, 0..0, &output);
    }
    let document = document::parse_unique_json(bytes).map_err(|_| Error::InvalidJson)?;
    let mut current = &document;
    let mut start = whitespace(bytes, 0);
    for (index, step) in object_path.iter().enumerate() {
        let object = current.as_object().ok_or(Error::NotObject)?;
        let location = member(bytes, start, step)?;
        match object.get(*step) {
            Some(child) => {
                if !child.is_object() {
                    return Err(Error::NotObject);
                }
                start = location.value.ok_or(Error::InvalidStructure)?.start;
                current = child;
            }
            None => {
                return insert(
                    bytes,
                    location,
                    step,
                    &nested(&object_path[index + 1..], key, value),
                );
            }
        }
    }
    let object = current.as_object().ok_or(Error::NotObject)?;
    if object.get(key) == Some(value) {
        return Ok(Update {
            bytes: bytes.to_vec(),
            changed: false,
        });
    }
    let location = member(bytes, start, key)?;
    match location.value.clone() {
        Some(range) => splice(bytes, range, &replacement),
        None => insert(bytes, location, key, value),
    }
}

struct ArrayLayout {
    values: Vec<Range<usize>>,
    commas: Vec<usize>,
    close: usize,
}
fn array_layout(bytes: &[u8], start: usize) -> Result<ArrayLayout, Error> {
    if bytes.get(start) != Some(&b'[') {
        return Err(Error::NotArray);
    }
    let mut offset = whitespace(bytes, start + 1);
    let mut values = Vec::new();
    let mut commas = Vec::new();
    loop {
        if bytes.get(offset) == Some(&b']') {
            return Ok(ArrayLayout {
                values,
                commas,
                close: offset,
            });
        }
        let end = value_end(bytes, offset)?;
        values.push(offset..end);
        offset = whitespace(bytes, end);
        match bytes.get(offset) {
            Some(b',') => {
                commas.push(offset);
                offset = whitespace(bytes, offset + 1);
            }
            Some(b']') => (),
            _ => return Err(Error::InvalidStructure),
        }
    }
}
fn pointer_tokens(pointer: &str) -> Result<Vec<String>, Error> {
    if pointer.is_empty() {
        return Ok(Vec::new());
    }
    let source = pointer.strip_prefix('/').ok_or(Error::InvalidPointer)?;
    let mut tokens = Vec::new();
    for token in source.split('/') {
        let mut decoded = String::new();
        let mut chars = token.chars();
        while let Some(ch) = chars.next() {
            if ch == '~' {
                decoded.push(match chars.next() {
                    Some('0') => '~',
                    Some('1') => '/',
                    _ => return Err(Error::InvalidPointer),
                });
            } else {
                decoded.push(ch);
            }
        }
        tokens.push(decoded);
        if tokens.len() >= plugness_types::parameters::defaults::IR_MAX_DEPTH {
            return Err(Error::DepthLimit);
        }
    }
    Ok(tokens)
}
fn array_index(token: &str) -> Result<usize, Error> {
    if token.is_empty()
        || (token.len() > 1 && token.starts_with('0'))
        || !token.bytes().all(|ch| ch.is_ascii_digit())
    {
        return Err(Error::InvalidIndex);
    }
    token.parse().map_err(|_| Error::InvalidIndex)
}

/// Remove indexed array values and append canonical values without rewriting
/// retained values or their surrounding whitespace. `pointer` is RFC 6901,
/// including the empty pointer for a root array; array indices are canonical
/// nonnegative decimal integers. The target must already exist and be an array.
/// Only removed value tokens and surplus comma tokens are deleted. One original
/// comma after each retained value except the last is kept, even when removed
/// values originally intervened. Appending inserts the required delimiters at
/// the closing bracket. Invalid/duplicate indices fail before constructing output.
pub fn edit_array(
    bytes: &[u8],
    pointer: &str,
    remove: &[usize],
    append: &[Value],
) -> Result<Update, Error> {
    if bytes.len() > document::MAX_IR_BYTES {
        return Err(Error::TooLarge);
    }
    let tokens = pointer_tokens(pointer)?;
    let document = document::parse_unique_json(bytes).map_err(|_| Error::InvalidJson)?;
    let mut current = &document;
    let mut start = whitespace(bytes, 0);
    for token in tokens {
        match current {
            Value::Object(object) => {
                let child = object.get(&token).ok_or(Error::InvalidPointer)?;
                start = member(bytes, start, &token)?
                    .value
                    .ok_or(Error::InvalidStructure)?
                    .start;
                current = child;
            }
            Value::Array(array) => {
                let index = array_index(&token)?;
                current = array.get(index).ok_or(Error::InvalidIndex)?;
                start = array_layout(bytes, start)?
                    .values
                    .get(index)
                    .ok_or(Error::InvalidStructure)?
                    .start;
            }
            _ => return Err(Error::InvalidPointer),
        }
    }
    let array = current.as_array().ok_or(Error::NotArray)?;
    let layout = array_layout(bytes, start)?;
    let mut removed = std::collections::BTreeSet::new();
    for &index in remove {
        if index >= array.len() || !removed.insert(index) {
            return Err(Error::InvalidIndex);
        }
    }
    let retained: Vec<_> = (0..array.len())
        .filter(|index| !removed.contains(index))
        .collect();
    let keep_commas: std::collections::BTreeSet<_> = retained
        .iter()
        .take(retained.len().saturating_sub(1))
        .copied()
        .collect();
    let mut deletions: Vec<_> = removed
        .iter()
        .map(|&index| layout.values[index].clone())
        .collect();
    deletions.extend(
        layout
            .commas
            .iter()
            .enumerate()
            .filter_map(|(index, &offset)| {
                (!keep_commas.contains(&index)).then_some(offset..offset + 1)
            }),
    );
    deletions.sort_by_key(|range| range.start);
    let mut addition = Vec::new();
    for (index, value) in append.iter().enumerate() {
        if !retained.is_empty() || index > 0 {
            addition.push(b',');
        }
        addition.extend(canonical::to_vec(value).map_err(|_| Error::InvalidValue)?);
        if addition.len() > document::MAX_IR_BYTES {
            return Err(Error::TooLarge);
        }
    }
    let deleted: usize = deletions.iter().map(Range::len).sum();
    let length = bytes.len() - deleted + addition.len();
    if length > document::MAX_IR_BYTES {
        return Err(Error::TooLarge);
    }
    let mut output = Vec::with_capacity(length);
    let mut offset = 0;
    for range in deletions {
        output.extend_from_slice(&bytes[offset..range.start]);
        offset = range.end;
    }
    output.extend_from_slice(&bytes[offset..layout.close]);
    output.extend_from_slice(&addition);
    output.extend_from_slice(&bytes[layout.close..]);
    // Inserting a nested value must not bypass the parser's recursion bound.
    document::parse_unique_json(&output).map_err(|_| Error::DepthLimit)?;
    Ok(Update {
        changed: output != bytes,
        bytes: output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn array_removals_preserve_all_retained_tokens_and_whitespace() {
        let input = b" \r\n[  1.25 ,\t { \"user\" : [\"a,b\",\"}\\\"\"] } ,\r\n true  ]\t";
        let middle = "{ \"user\" : [\"a,b\",\"}\\\"\"] }";
        for (remove, expected) in [
            (vec![0], format!(" \r\n[   \t {middle} ,\r\n true  ]\t")),
            (vec![1], " \r\n[  1.25 ,\t  \r\n true  ]\t".into()),
            (vec![2], format!(" \r\n[  1.25 ,\t {middle} \r\n   ]\t")),
            (vec![0, 1, 2], " \r\n[   \t  \r\n   ]\t".into()),
        ] {
            let update = edit_array(input, "", &remove, &[]).unwrap();
            assert_eq!(update.bytes, expected.as_bytes());
            assert!(update.changed);
        }
        assert_eq!(
            edit_array(input, "", &[], &[]).unwrap(),
            Update {
                bytes: input.to_vec(),
                changed: false
            }
        );
    }
    #[test]
    fn nested_array_pointer_edits_and_appends_preserve_shared_json() {
        let input = br#"{"a/b~key":[{"hooks": [ {"old":true} , { "user": 1.25 } ]}],"keep":true}"#;
        let update = edit_array(
            input,
            "/a~1b~0key/0/hooks",
            &[0],
            &[json!({"new":true}), json!(2)],
        )
        .unwrap();
        assert_eq!(
            update.bytes,
            br#"{"a/b~key":[{"hooks": [   { "user": 1.25 } ,{"new":true},2]}],"keep":true}"#
        );
        assert_eq!(
            edit_array(b"[ \n ]", "", &[], &[json!(1)]).unwrap().bytes,
            b"[ \n 1]"
        );
        assert_eq!(
            edit_array(b"[1, 2]", "", &[1, 0], &[json!(3)])
                .unwrap()
                .bytes,
            b"[ 3]"
        );
        assert_eq!(
            edit_array(br#"{"x":[[0,1],[2]]}"#, "/x/0", &[1], &[])
                .unwrap()
                .bytes,
            br#"{"x":[[0],[2]]}"#
        );
    }
    #[test]
    fn array_edit_rejects_invalid_paths_indices_and_values_without_mutation() {
        for remove in [vec![1], vec![0, 0], vec![usize::MAX]] {
            assert_eq!(
                edit_array(b"[0]", "", &remove, &[]),
                Err(Error::InvalidIndex)
            );
        }
        for pointer in ["x", "/~", "/~2", "/absent"] {
            assert_eq!(
                edit_array(b"{}", pointer, &[], &[]),
                Err(Error::InvalidPointer)
            );
        }
        for pointer in ["/00", "/-", "/1", "/999999999999999999999999999999"] {
            assert_eq!(
                edit_array(b"[[]]", pointer, &[], &[]),
                Err(Error::InvalidIndex)
            );
        }
        assert_eq!(edit_array(b"{}", "", &[], &[]), Err(Error::NotArray));
        assert_eq!(
            edit_array(br#"{"x":[],"x":[]}"#, "/x", &[], &[]),
            Err(Error::InvalidJson)
        );
        assert_eq!(
            edit_array(b"[]", "", &[], &[json!(1.25)]),
            Err(Error::InvalidValue)
        );
    }
    #[test]
    fn every_removal_subset_keeps_valid_separators_and_original_whitespace() {
        let input = b"\t[ 0 ,\n 1,\r\n2 , 3 ,\t4, 5 ]\n";
        for mask in 0u8..64 {
            let removed: Vec<_> = (0..6).filter(|index| mask & (1 << index) != 0).collect();
            for append in [vec![], vec![json!(6), json!(7)]] {
                let result = edit_array(input, "", &removed, &append).unwrap();
                let expected: Vec<_> = (0..6)
                    .filter(|index| !removed.contains(index))
                    .map(|index| json!(index))
                    .chain(append)
                    .collect();
                assert_eq!(
                    serde_json::from_slice::<Value>(&result.bytes).unwrap(),
                    json!(expected)
                );
                assert_eq!(
                    result
                        .bytes
                        .iter()
                        .filter(|byte| byte.is_ascii_whitespace())
                        .collect::<Vec<_>>(),
                    input
                        .iter()
                        .filter(|byte| byte.is_ascii_whitespace())
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    #[test]
    fn replaces_only_managed_value_and_preserves_complex_user_bytes() {
        let input = " {\r\n \"user\": [1.25, {\"text\":\"} \\\" \\\\ 한글\"}],\r\n \"mcpServers\" : { \"user\": {\"command\":\"user\"}, \"plugness\" : { \"args\" : [\"old\"] }  }\r\n}\t";
        let old = "{ \"args\" : [\"old\"] }";
        let new = json!({"command":"plugness","args":["mcp"]});
        let result = upsert(input.as_bytes(), &["mcpServers"], "plugness", &new).unwrap();
        let canonical = String::from_utf8(canonical::to_vec(&new).unwrap()).unwrap();
        assert_eq!(result.bytes, input.replace(old, &canonical).as_bytes());
        assert!(result.changed);
        assert_eq!(
            upsert(&result.bytes, &["mcpServers"], "plugness", &new).unwrap(),
            Update {
                bytes: result.bytes,
                changed: false
            }
        );
    }
    #[test]
    fn creates_missing_objects_without_rewriting_existing_members() {
        let input = b"{\r\n \"user\": 1.25\r\n}\n";
        let result = upsert(
            input,
            &["mcpServers", "nested"],
            "plugness",
            &json!({"command":"plugness"}),
        )
        .unwrap();
        assert_eq!(result.bytes, b"{\r\n \"user\": 1.25\r\n,\"mcpServers\":{\"nested\":{\"plugness\":{\"command\":\"plugness\"}}}}\n");
        let fresh = upsert(b"", &["mcpServers"], "plugness", &json!({})).unwrap();
        assert_eq!(fresh.bytes, b"{\"mcpServers\":{\"plugness\":{}}}\n");
        assert_eq!(
            upsert(b"{ \n }", &[], "x", &json!(true)).unwrap().bytes,
            b"{ \n \"x\":true}"
        );
    }
    #[test]
    fn escaped_keys_noop_and_invalid_input_are_distinguished() {
        let input = br#"{"mc\u0070Servers":{"a/b~key": { "x": 1 }},"user":true}"#;
        let result = upsert(input, &["mcpServers"], "a/b~key", &json!({"x":1})).unwrap();
        assert!(!result.changed);
        assert_eq!(result.bytes, input);
        for invalid in [b" ".as_slice(), b"{\"x\":1,\"x\":2}", b"{", &[0xff]] {
            assert_eq!(
                upsert(invalid, &[], "x", &json!(1)),
                Err(Error::InvalidJson)
            );
        }
        assert_eq!(upsert(b"[]", &[], "x", &json!(1)), Err(Error::NotObject));
        assert_eq!(
            upsert(br#"{"mcpServers":null}"#, &["mcpServers"], "x", &json!(1)),
            Err(Error::NotObject)
        );
        assert_eq!(
            upsert(b"{}", &[], "x", &json!(1.25)),
            Err(Error::InvalidValue)
        );
    }
}
