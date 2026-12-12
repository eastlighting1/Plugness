//! Pure production-entry oracles shared by libFuzzer and the portable runner.
//! No arbitrary byte truncation: each production parser sees the whole input.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::Cursor,
    time::{Duration, Instant},
};
pub const TARGETS: &[&str] = &[
    "fuzz_yaml",
    "fuzz_turtle",
    "fuzz_ir",
    "fuzz_sh_posix",
    "fuzz_sh_ps",
    "fuzz_sh_cmd",
    "fuzz_rpc_frontend",
    "fuzz_rpc_ipc",
    "fuzz_rpc_codex",
    "fuzz_rpc_ext",
    "fuzz_hook_stdin",
    "fuzz_glob",
    "fuzz_regex",
    "fuzz_path",
    "fuzz_url",
    "fuzz_brief",
    "fuzz_live",
    "fuzz_onto_catalog",
    "fuzz_onto_sparql",
    "fuzz_onto_set",
];
pub fn check(target: &str, bytes: &[u8]) {
    let began = Instant::now();
    match target {
        "fuzz_yaml" => yaml(bytes),
        "fuzz_turtle" => turtle(bytes),
        "fuzz_ir" => ir(bytes),
        "fuzz_sh_posix" | "fuzz_sh_ps" | "fuzz_sh_cmd" => shell(target, bytes),
        "fuzz_rpc_frontend" => frontend(bytes),
        "fuzz_rpc_ipc" => ipc(bytes),
        "fuzz_rpc_codex" => codex(bytes),
        "fuzz_rpc_ext" => extension(bytes),
        "fuzz_hook_stdin" => hook(bytes),
        "fuzz_glob" => glob(bytes),
        "fuzz_regex" => regex(bytes),
        "fuzz_path" => path(bytes),
        "fuzz_url" => url(bytes),
        "fuzz_brief" => brief(bytes),
        "fuzz_live" => live(bytes),
        "fuzz_onto_catalog" => catalog(bytes),
        "fuzz_onto_sparql" => sparql(bytes),
        "fuzz_onto_set" => set(bytes),
        _ => panic!("unknown target {target}"),
    }
    assert!(
        began.elapsed()
            < Duration::from_secs(
                if target == "fuzz_turtle" || target.starts_with("fuzz_onto_") {
                    5
                } else {
                    10
                }
            ),
        "single-input deadline: {target}"
    );
}
fn yaml(bytes: &[u8]) {
    use iac_syntax::{Node, Value as Y};
    let p = iac_syntax::parse(bytes);
    if !p.is_valid() {
        return;
    }
    assert!(bytes.len() <= iac_syntax::MAX_BYTES);
    let mut pending: Vec<(&Node, usize)> = p.documents.iter().map(|n| (n, 1)).collect();
    let mut count = 0;
    while let Some((n, depth)) = pending.pop() {
        count += 1;
        assert!(n.position.line > 0 && n.position.column > 0);
        assert!(depth <= iac_syntax::MAX_DEPTH + 1);
        match &n.value {
            Y::Scalar(_) => (),
            Y::Sequence(items) => pending.extend(items.iter().map(|v| (v, depth + 1))),
            Y::Mapping(items) => {
                let mut keys = std::collections::BTreeSet::new();
                for (k, v) in items {
                    let Y::Scalar(key) = &k.value else {
                        panic!("non-scalar mapping key")
                    };
                    assert!(keys.insert(key.text.clone()));
                    assert_ne!(key.text, "<<");
                    pending.push((k, depth + 1));
                    pending.push((v, depth + 1));
                }
            }
        }
    }
    assert!(count <= iac_syntax::MAX_NODES);
}
fn turtle(bytes: &[u8]) {
    use onto_graph::{Graph, Term, Triple};
    let Ok(g) = onto_graph::parse(bytes, "fuzz.ttl", "https://example.test/") else {
        return;
    };
    assert!(bytes.len() <= 4_194_304);
    assert!(g.positions.values().all(|p| p.line > 0 && p.column > 0));
    let Ok(a) = onto_graph::canonical::canonicalize(&g) else {
        return;
    };
    // A different serialization/order/node-label assignment of the same graph.
    let mut names = BTreeMap::new();
    for t in &g.triples {
        for n in [&t.subject, &t.object] {
            if let Term::Blank(_) = n {
                let next = names.len();
                names
                    .entry(n.clone())
                    .or_insert(Term::Blank(format!("renamed-{next}")));
            }
        }
    }
    let rename = |n: &Term| names.get(n).cloned().unwrap_or_else(|| n.clone());
    let mut other = Graph::default();
    for t in g.triples.iter().rev() {
        other.insert(
            Triple {
                subject: rename(&t.subject),
                predicate: t.predicate.clone(),
                object: rename(&t.object),
            },
            None,
        );
    }
    let b =
        onto_graph::canonical::canonicalize(&other).expect("renaming preserves canonicalizability");
    assert_eq!(a.triples, b.triples);
}
fn ir(bytes: &[u8]) {
    if let Ok(v) = plugness_ir::document::parse(bytes) {
        // IR document parsing is syntactic; only accepted canonical integer JSON
        // is an IR candidate. Floating JSON is rejected by canonicalization.
        if let Ok(a) = plugness_ir::canonical::to_vec(&v) {
            let b = plugness_ir::document::parse(&a).unwrap();
            assert_eq!(a, plugness_ir::canonical::to_vec(&b).unwrap());
            let mut stack = vec![&b];
            while let Some(v) = stack.pop() {
                match v {
                    Value::Number(n) => assert!(n.is_i64() || n.is_u64()),
                    Value::Array(a) => stack.extend(a),
                    Value::Object(o) => stack.extend(o.values()),
                    _ => (),
                }
            }
        }
    }
}
fn quote_powershell(token: &str) -> String {
    let mut out = String::from("\"");
    for c in token.chars() {
        match c {
            '`' | '$' | '"' | '\u{2018}' | '\u{2019}' | '\u{201c}' | '\u{201d}' => {
                out.push('`');
                out.push(c);
            }
            '\n' => out.push_str("`n"),
            '\r' => out.push_str("`r"),
            '\t' => out.push_str("`t"),
            '\x07' => out.push_str("`a"),
            '\x08' => out.push_str("`b"),
            '\x1b' => out.push_str("`e"),
            '\x0c' => out.push_str("`f"),
            '\x0b' => out.push_str("`v"),
            c if c.is_whitespace() && !c.is_ascii() => {
                out.push('`');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
fn shell(target: &str, bytes: &[u8]) {
    let Ok(s) = std::str::from_utf8(bytes) else {
        return;
    };
    let parse: fn(&str) -> Result<Vec<String>, plugness_ir::shell_command::Unsupported> =
        match target {
            "fuzz_sh_posix" => plugness_ir::shell_command::parse,
            "fuzz_sh_ps" => plugness_ir::shell_command::parse_powershell,
            _ => plugness_ir::shell_command::parse_cmd,
        };
    if let Ok(tokens) = parse(s) {
        assert!(s.len() <= plugness_ir::shell_command::MAX_COMMAND_BYTES);
        assert!(tokens.len() <= plugness_ir::shell_command::MAX_TOKENS);
        let quote = |t: &String| match target {
            "fuzz_sh_posix" => format!("'{}'", t.replace('\'', "'\\''")),
            "fuzz_sh_ps" => quote_powershell(t),
            _ => {
                let head = t.trim_end_matches('\\');
                format!("\"{head}\"{}", "\\".repeat(t.len() - head.len()))
            }
        };
        let quoted = format!(
            "probe {}",
            tokens.iter().map(quote).collect::<Vec<_>>().join(" ")
        );
        let expected = std::iter::once("probe".to_string())
            .chain(tokens)
            .collect::<Vec<_>>();
        if quoted.len() <= plugness_ir::shell_command::MAX_COMMAND_BYTES
            && expected.len() <= plugness_ir::shell_command::MAX_TOKENS
        {
            assert!(
                parse(&quoted) == Ok(expected),
                "shell token re-quote round trip"
            );
        } else {
            assert!(parse(&quoted).is_err());
        }
    }
    // Executable syntax, not protected literal metacharacters, is forbidden.
    for operator in match target {
        "fuzz_sh_posix" => &[";", "|", "&&", "||", ">", "<", "&", "$(x)", "`x`"][..],
        "fuzz_sh_ps" => &[";", "|", "&", "{ x }", "$(x)"][..],
        _ => &["&", "&&", "|", ">", "<", "^", "%VAR%", "!VAR!"][..],
    } {
        assert!(parse(&format!("echo a {operator} b")).is_err());
    }
}
fn frontend(bytes: &[u8]) {
    let mut cursor = Cursor::new(bytes);
    let result = plugness_core::frontend_wire::read_response(&mut cursor, 7, 1_048_576, 1_048_576);
    if result.is_ok() {
        let read = cursor.position() as usize;
        assert!(read <= 1_048_576);
        let v: Value = serde_json::from_slice(&bytes[..read]).unwrap();
        assert_eq!(v["id"], 7);
        assert_eq!(v["jsonrpc"], "2.0");
        assert_ne!(v.get("result").is_some(), v.get("error").is_some());
    }
}
fn ipc(bytes: &[u8]) {
    use plugness_ir::ipc_wire::{self, Frame};
    if let Ok(frame) = ipc_wire::parse_line(bytes) {
        let messages = match frame {
            Frame::Single(m) => vec![Ok(m)],
            Frame::Batch(m) => m,
        };
        for message in messages.into_iter().flatten() {
            let encoded = ipc_wire::encode_line(&message).unwrap();
            let Frame::Single(decoded) = ipc_wire::parse_line(&encoded).unwrap() else {
                panic!("single becomes batch")
            };
            assert!(message == decoded);
        }
    }
    let mut decoder = plugness_core::ipc_framing::Decoder::new();
    for part in bytes.chunks(13) {
        let mut offset = 0;
        while offset < part.len() {
            let Ok(step) = decoder.feed(&part[offset..]) else {
                return;
            };
            assert!(step.consumed > 0);
            offset += step.consumed;
            assert!(decoder.buffered_len() <= ipc_wire::MAX_LINE_BYTES);
            if let Some(frame) = step.frame {
                assert_eq!(frame.last(), Some(&b'\n'));
            }
        }
    }
    let _ = decoder.finish();
}
fn codex(bytes: &[u8]) {
    use plugness_ir::codex_wire::{self, Message};
    let Ok(m) = codex_wire::parse_line(bytes) else {
        return;
    };
    let encoded = match &m {
        Message::Request {
            id, method, params, ..
        } => codex_wire::encode_request(id.clone(), method, params.clone().unwrap_or(Value::Null)),
        Message::Response { id, result, .. } => match result {
            Ok(v) => codex_wire::encode_result(id.clone(), v.clone()),
            Err(e) => codex_wire::encode_error(id.clone(), e.clone()),
        },
        Message::Notification { method, params, .. } => {
            codex_wire::encode_notification(method, params.clone().unwrap_or(Value::Null))
        }
    }
    .unwrap();
    let next = codex_wire::parse_line(&encoded).unwrap();
    match (m, next) {
        (Message::Request { id: a, .. }, Message::Request { id: b, .. })
        | (Message::Response { id: a, .. }, Message::Response { id: b, .. }) => assert_eq!(a, b),
        (Message::Notification { .. }, Message::Notification { .. }) => (),
        _ => panic!("message type changed"),
    }
}
fn extension(bytes: &[u8]) {
    use plugness_core::extension_runtime::{parse_frame, rpc_result, validate_response};
    if let Ok(v) = parse_frame(bytes) {
        if let Ok(result) = rpc_result(v.clone(), 7) {
            assert_eq!(v["id"], 7);
            assert_eq!(v["jsonrpc"], "2.0");
            assert!(v.get("error").is_none());
            for kind in ["rule", "check", "scanner", "classifier"] {
                let _ = validate_response(kind, &result);
            }
        }
    }
}
fn hook(bytes: &[u8]) {
    if let Ok(value) = plugness_core::claude_hook_runtime::parse_payload(bytes) {
        assert!(bytes.len() <= plugness_core::claude_hook_runtime::MAX_PAYLOAD);
        let encoded = serde_json::to_vec(&value).unwrap();
        assert_eq!(
            plugness_core::claude_hook_runtime::parse_payload(&encoded).unwrap(),
            value
        );
    }
}
fn pair(bytes: &[u8]) -> Option<(&str, &str)> {
    let s = std::str::from_utf8(bytes).ok()?;
    Some(s.split_once('\n').unwrap_or((s, s)))
}
fn glob(bytes: &[u8]) {
    let Some((pattern, text)) = pair(bytes) else {
        return;
    };
    // Production policy grammar bounds the pattern before calling the matcher.
    if pattern.chars().count() > 1024 {
        return;
    }
    let matched = plugness_ir::policy_condition::glob_match(pattern, text);
    if !pattern.contains(['*', '?']) {
        assert_eq!(matched, pattern == text);
    }
    if !pattern.contains('/') && pattern != "**" && text.contains('/') {
        assert!(!matched);
    }
}
fn regex(bytes: &[u8]) {
    let Some((pattern, text)) = pair(bytes) else {
        return;
    };
    if plugness_ir::pattern::valid_regex(pattern) {
        assert!(pattern.chars().count() <= 1024);
        let r = regex::Regex::new(pattern).unwrap();
        let began = Instant::now();
        let _ = r.is_match(text);
        assert!(began.elapsed() < Duration::from_secs(2));
    }
}
fn path(bytes: &[u8]) {
    let Ok(s) = std::str::from_utf8(bytes) else {
        return;
    };
    if let Ok(path) = s.parse::<plugness_types::ProjectPath>() {
        let n = path.as_str();
        assert!(!n.starts_with('/'));
        assert!(!n.contains('\\'));
        assert!(!n.split('/').any(|s| s == ".."));
        assert_eq!(n.parse::<plugness_types::ProjectPath>().unwrap(), path);
    }
}
fn url(bytes: &[u8]) {
    let Ok(s) = std::str::from_utf8(bytes) else {
        return;
    };
    let condition = json!({"url":{"host":{"equals":"example.test"}}});
    let a =
        plugness_ir::policy_condition::evaluate_with_url(&condition, &Value::Null, None, Some(s))
            .unwrap();
    let b =
        plugness_ir::policy_condition::evaluate_with_url(&condition, &Value::Null, None, Some(s))
            .unwrap();
    assert_eq!(a, b);
    if url::Url::parse(s).is_err() {
        assert_eq!(a, plugness_ir::policy_condition::Truth::Unknown);
    }
}
fn brief(bytes: &[u8]) {
    let Ok(s) = std::str::from_utf8(bytes) else {
        return;
    };
    let values = serde_json::from_value(json!({"name":"synthetic","items":["a","b"]})).unwrap();
    if let Ok(out) = plugness_ir::brief_render::render(s, &[], &["name", "items"], &values) {
        assert!(out.len() <= plugness_ir::brief_render::MAX_RENDER_BYTES);
        assert!(out.ends_with('\n'));
        assert_eq!(
            out,
            plugness_ir::brief_render::render(s, &[], &["name", "items"], &values).unwrap()
        );
    }
}
fn live(bytes: &[u8]) {
    let Ok(v) = plugness_ir::document::parse(bytes) else {
        return;
    };
    let scope = plugness_ir::live_document::Scope {
        domain: "main".parse().unwrap(),
        session: None,
    };
    if let Ok(doc) = plugness_ir::live_document::Document::parse(&v, &scope) {
        assert!(doc.revision > 0);
        assert_eq!(doc.scope, scope);
        assert_eq!(
            doc.sha256.as_str(),
            plugness_ir::canonical::hash(&v["values"]).unwrap()
        );
        let mut broken = v;
        broken["sha256"] = json!("0".repeat(64));
        assert!(plugness_ir::live_document::Document::parse(&broken, &scope).is_err());
    }
}

fn catalog(bytes: &[u8]) {
    if let Ok(map) = plugness_frontend_onto::loader::catalog(bytes) {
        assert!(bytes.len() <= 65536);
        for path in map.values() {
            assert!(!path.starts_with('/'));
            assert!(!path.split('/').any(|s| s == ".."));
            assert!(!path.contains("://"));
        }
    }
}
fn sparql(bytes: &[u8]) {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    let graph = onto_graph::parse(
        b"<https://example.test/a> <https://example.test/p> <https://example.test/b> .",
        "query.ttl",
        "https://example.test/",
    )
    .unwrap();
    let options = onto_query::Options {
        timeout: Duration::from_millis(100),
        path_steps: 10000,
        ..Default::default()
    };
    let before = graph.triples.clone();
    let result = onto_query::execute(&graph, text, &options);
    assert_eq!(graph.triples, before);
    if let Ok(result) = result {
        assert!(result.rows.len() <= options.limit);
        assert_eq!(result, onto_query::execute(&graph, text, &options).unwrap());
    }
}
fn set(bytes: &[u8]) {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    let key = ("Blueprint".to_string(), "worker".to_string());
    let initial = iac_merge::kernel::Tracked {
        value: json!({"kind":"Blueprint","name":"worker","spec":{"instructions":"synthetic"}}),
        origins: BTreeMap::new(),
    };
    let mut resources = BTreeMap::from([(key, initial)]);
    let before = resources.clone();
    let result = iac_merge::run::apply(&mut resources, Some("worker"), &[text.into()]);
    if result.is_err() {
        assert_eq!(resources, before);
    }
}
