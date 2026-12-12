//! Shared, pure conformance normalization. Never reads a clock or filesystem.
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::LazyLock;

const TIMES: &[&str] = &[
    "time",
    "ts",
    "created",
    "updated",
    "started",
    "ended",
    "expires",
    "lease_expires",
    "not_before",
    "now",
    "duration_ms",
    "elapsed_ms",
    "latency_ms",
];
const PIDS: &[&str] = &["pid", "ppid", "host_pid", "driver_pid"];
const RANDOM: &[&str] = &["token", "nonce", "request_id", "message_id"];
const PATHS: &[&str] = &[
    "path", "paths", "file", "cwd", "workcell", "root", "source", "home", "dir",
];
static STAMP: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"^([0-9]{4})-([0-9]{2})-([0-9]{2})[Tt]([0-9]{2}):([0-9]{2}):([0-9]{2})(?:\.[0-9]+)?(?:[Zz]|([+-])([0-9]{2}):([0-9]{2}))$").unwrap()
});
static SESSION: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"^s-[0-9a-f]{12}-[0-9a-f]{8}$").unwrap());

fn timestamp(s: &str) -> bool {
    let Some(c) = STAMP.captures(s) else {
        return false;
    };
    let n = |i| {
        c.get(i)
            .and_then(|v| v.as_str().parse::<u32>().ok())
            .unwrap_or(0)
    };
    let (y, m, d) = (n(1), n(2), n(3));
    if !(1..=12).contains(&m) || n(4) > 23 || n(5) > 59 || n(6) > 60 || n(8) > 23 || n(9) > 59 {
        return false;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    (1..=days[(m - 1) as usize]).contains(&d)
}
fn path_text(s: &str) -> String {
    let mut s = s.replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/") {
        s = rest.to_owned();
    }
    if s.as_bytes().get(1) == Some(&b':') && s.as_bytes()[0].is_ascii_alphabetic() {
        s.replace_range(..1, &s[..1].to_ascii_lowercase());
    }
    s
}
fn paths(v: &mut Value, root: Option<&str>) {
    match v {
        Value::String(s) => {
            let value = path_text(s);
            *s = if let Some(root) = root.filter(|r| !r.is_empty()) {
                let prefix = path_text(root);
                let prefix = prefix.trim_end_matches('/');
                if value == prefix {
                    "<ROOT>".into()
                } else if value
                    .strip_prefix(prefix)
                    .is_some_and(|tail| tail.starts_with('/'))
                {
                    format!("<ROOT>{}", &value[prefix.len()..])
                } else {
                    value
                }
            } else {
                value
            };
        }
        Value::Array(a) => {
            for v in a {
                paths(v, root);
            }
        }
        _ => (),
    }
}
fn walk(value: &mut Value, name: &str, root: Option<&str>, input: Option<&Value>) {
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                match name {
                    "time"
                        if TIMES.contains(&key.as_str())
                            && (value.is_i64()
                                || value.is_u64()
                                || value.as_str().is_some_and(timestamp)) =>
                    {
                        *value = Value::String("<TIME>".into())
                    }
                    "pid" if PIDS.contains(&key.as_str()) => *value = Value::String("<PID>".into()),
                    "rand" if RANDOM.contains(&key.as_str()) && !supplied(input, key, value) => {
                        *value = Value::String("<RAND>".into())
                    }
                    "paths" if PATHS.contains(&key.as_str()) => paths(value, root),
                    _ => walk(value, name, root, input),
                }
            }
        }
        Value::Array(array) => {
            for v in array {
                walk(v, name, root, input);
            }
        }
        Value::String(s) if name == "rand" && SESSION.is_match(s) => {
            s.truncate(15);
            s.push_str("<RAND8>");
        }
        _ => (),
    }
}
fn supplied(input: Option<&Value>, key: &str, value: &Value) -> bool {
    match input {
        Some(Value::Object(o)) => {
            o.get(key) == Some(value) || o.values().any(|v| supplied(Some(v), key, value))
        }
        Some(Value::Array(a)) => a.iter().any(|v| supplied(Some(v), key, value)),
        _ => false,
    }
}

/// VT-CNF-02: all bindings use this implementation, in fixed normalizer order.
/// `input` preserves random values supplied by the caller rather than generated.
pub fn normalize(
    value: &Value,
    names: &[String],
    root: Option<&str>,
    input: Option<&Value>,
    ignore: &[String],
) -> Result<Value, &'static str> {
    let requested: BTreeSet<_> = names.iter().map(String::as_str).collect();
    if requested.len() != names.len()
        || requested
            .iter()
            .any(|n| !["time", "pid", "rand", "paths"].contains(n))
    {
        return Err("invalid_normalizer");
    }
    let mut out = value.clone();
    for name in ["time", "pid", "rand", "paths"] {
        if requested.contains(name) {
            walk(&mut out, name, root, input);
        }
    }
    for pointer in ignore {
        remove(&mut out, pointer)?;
    }
    Ok(out)
}
fn remove(value: &mut Value, pointer: &str) -> Result<(), &'static str> {
    if pointer.is_empty() {
        return Err("invalid_ignore_pointer");
    }
    let (parent, token) = pointer.rsplit_once('/').ok_or("invalid_ignore_pointer")?;
    let mut chars = pointer.chars();
    while let Some(c) = chars.next() {
        if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
            return Err("invalid_ignore_pointer");
        }
    }
    let key = token.replace("~1", "/").replace("~0", "~");
    if !parent.is_empty() && !parent.starts_with('/') {
        return Err("invalid_ignore_pointer");
    }
    if let Some(parent) = value.pointer_mut(parent) {
        match parent {
            Value::Object(o) => {
                o.remove(&key);
            }
            Value::Array(a) => {
                if key.len() > 1 && key.starts_with('0') {
                    return Err("invalid_ignore_pointer");
                }
                let i = key.parse::<usize>().map_err(|_| "invalid_ignore_pointer")?;
                if i < a.len() {
                    a.remove(i);
                }
            }
            _ => (),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    // verifies: VT-CNF-02. Scope: pure rules; cross-binding campaign is separate.
    #[test]
    fn normalization_preserves_semantic_fields_and_input_randomness() {
        let input = json!({"token":"given"});
        let doc = json!({"time":"2024-02-29T12:00:00Z","ts":"2023-02-29T00:00:00Z","pid":12,"token":"given","nonce":"generated","session":"s-0123456789ab-01234567","path":"\\\\?\\C:\\Project\\a","paths":["C:\\Project\\b","C:\\Project-other\\x"],"message":"C:\\Project\\text","elapsed_ms":1.5});
        let names = ["paths", "rand", "pid", "time"].map(str::to_owned);
        let actual = normalize(&doc, &names, Some("C:\\Project"), Some(&input), &[]).unwrap();
        assert_eq!(
            actual,
            json!({"time":"<TIME>","ts":"2023-02-29T00:00:00Z","pid":"<PID>","token":"given","nonce":"<RAND>","session":"s-0123456789ab-<RAND8>","path":"<ROOT>/a","paths":["<ROOT>/b","c:/Project-other/x"],"message":"C:\\Project\\text","elapsed_ms":1.5})
        );
    }
    #[test]
    fn ignores_are_exact_pointers_and_unknown_normalizers_fail() {
        let doc = json!({"a/b":{"~x":1,"keep":2},"rows":[1,2]});
        assert_eq!(
            normalize(
                &doc,
                &[],
                None,
                None,
                &["/a~1b/~0x".into(), "/rows/0".into()]
            )
            .unwrap(),
            json!({"a/b":{"keep":2},"rows":[2]})
        );
        assert!(normalize(&doc, &["everything".into()], None, None, &[]).is_err());
        assert!(normalize(&doc, &[], None, None, &["/a~2b".into()]).is_err());
        assert_eq!(normalize(&doc, &[], None, None, &[]).unwrap(), doc);
    }
}

pub mod vector;
