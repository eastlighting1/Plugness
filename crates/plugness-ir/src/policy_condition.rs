//! Pure RS-POLICY conditions with explicit argv and URL extractor evidence.
//! Path evidence is normalized by the filesystem-owning caller.
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Resolved extractor observations. None preserves failed/unavailable normalization.
#[derive(Debug, Clone, Default)]
pub struct Paths {
    pub targets: Vec<Option<String>>,
    pub workcell: Option<String>,
    /// Exact within operand -> filesystem-resolved root, including ./ selectors.
    pub within_roots: BTreeMap<String, Option<String>>,
    pub case_insensitive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Truth {
    True,
    False,
    Unknown,
}
impl Truth {
    pub fn matches(self) -> bool {
        self == Self::True
    }
    pub fn negate(self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Unknown => Self::Unknown,
        }
    }
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::False, _) | (_, Self::False) => Self::False,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            _ => Self::True,
        }
    }
    pub fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::True, _) | (_, Self::True) => Self::True,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            _ => Self::False,
        }
    }
}
impl From<bool> for Truth {
    fn from(value: bool) -> Self {
        if value { Self::True } else { Self::False }
    }
}

/// Validate the entire condition before evaluation, including branches that
/// would short-circuit. None argv means no extractor or unsupported shell input;
/// supplied tokens must already be one parsed simple command, without expansion.
pub fn evaluate(
    condition: &Value,
    input: &Value,
    argv: Option<&[String]>,
) -> Result<Truth, &'static str> {
    evaluate_with_url(condition, input, argv, None)
}
/// URL evidence is explicitly supplied by the host extractor, never inferred
/// from an arbitrary input property. Invalid/unavailable URLs yield Unknown.
pub fn evaluate_with_url(
    condition: &Value,
    input: &Value,
    argv: Option<&[String]>,
    url: Option<&str>,
) -> Result<Truth, &'static str> {
    evaluate_with_paths(condition, input, argv, url, None)
}
/// Path and URL evidence must come from declared host extractors.
pub fn evaluate_with_paths(
    condition: &Value,
    input: &Value,
    argv: Option<&[String]>,
    url: Option<&str>,
    paths: Option<&Paths>,
) -> Result<Truth, &'static str> {
    bounded(&[condition])?;
    let spec =
        json!({"rules":[{"id":"condition","tool":"Read","match":condition,"decide":"deny"}]});
    if !crate::schema::resource_schema("Policy")
        .expect("Policy schema")
        .validate(&spec)
        .is_empty()
    {
        return Err("invalid_condition");
    }
    let normalized = url.and_then(normalize_url);
    Ok(visit(condition, input, argv, normalized.as_ref(), paths))
}
/// Validate an ordered Policy rule list, then return its first exact-tool rule
/// with a true condition. Missing conditions match; unknown conditions do not.
/// This operates on one Policy, not Blueprint/limits concatenation or Live merge.
pub fn first_match(
    tool: &str,
    rules: &[Value],
    input: &Value,
    argv: Option<&[String]>,
) -> Result<Option<usize>, &'static str> {
    first_match_with_url(tool, rules, input, argv, None)
}
/// Ordered first match with explicit URL extractor evidence.
pub fn first_match_with_url(
    tool: &str,
    rules: &[Value],
    input: &Value,
    argv: Option<&[String]>,
    url: Option<&str>,
) -> Result<Option<usize>, &'static str> {
    first_match_with_paths(tool, rules, input, argv, url, None)
}
/// Ordered first match with explicit normalized path observations.
pub fn first_match_with_paths(
    tool: &str,
    rules: &[Value],
    input: &Value,
    argv: Option<&[String]>,
    url: Option<&str>,
    paths: Option<&Paths>,
) -> Result<Option<usize>, &'static str> {
    if rules.len() > 1024 {
        return Err("invalid_policy_rules");
    }
    bounded(&rules.iter().collect::<Vec<_>>())?;
    let spec = json!({"rules":rules});
    if !crate::schema::resource_schema("Policy")
        .expect("Policy schema")
        .validate(&spec)
        .is_empty()
    {
        return Err("invalid_policy_rules");
    }
    let normalized = url.and_then(normalize_url);
    Ok(rules.iter().position(|rule| {
        rule["tool"].as_str() == Some(tool)
            && rule.get("match").is_none_or(|condition| {
                visit(condition, input, argv, normalized.as_ref(), paths).matches()
            })
    }))
}
fn bounded(values: &[&Value]) -> Result<(), &'static str> {
    // Bound untrusted malformed JSON before cloning into the schema wrapper.
    // Valid 256-node conditions with 256-element `in` lists fit these bounds.
    let mut pending = values
        .iter()
        .map(|value| (*value, 0usize))
        .collect::<Vec<_>>();
    let mut nodes = 0usize;
    let mut string_bytes = 0usize;
    while let Some((value, depth)) = pending.pop() {
        nodes += 1;
        if nodes > 100_000 || depth > 32 {
            return Err("condition_resource_limit");
        }
        match value {
            Value::String(text) => string_bytes = string_bytes.saturating_add(text.len()),
            Value::Array(values) => pending.extend(values.iter().map(|value| (value, depth + 1))),
            Value::Object(values) => {
                for (key, value) in values {
                    string_bytes = string_bytes.saturating_add(key.len());
                    pending.push((value, depth + 1));
                }
            }
            _ => (),
        }
        if string_bytes > 8 * 1024 * 1024 {
            return Err("condition_resource_limit");
        }
    }
    Ok(())
}
fn visit(
    condition: &Value,
    input: &Value,
    argv: Option<&[String]>,
    url: Option<&NormalizedUrl>,
    paths: Option<&Paths>,
) -> Truth {
    let (key, operand) = condition.as_object().unwrap().iter().next().unwrap();
    match key.as_str() {
        "not" => visit(operand, input, argv, url, paths).negate(),
        "all" => operand
            .as_array()
            .unwrap()
            .iter()
            .fold(Truth::True, |state, condition| {
                state.and(visit(condition, input, argv, url, paths))
            }),
        "any" => operand
            .as_array()
            .unwrap()
            .iter()
            .fold(Truth::False, |state, condition| {
                state.or(visit(condition, input, argv, url, paths))
            }),
        "argv" => argv.map_or(Truth::Unknown, |tokens| {
            argv_match(operand.as_array().unwrap(), tokens).into()
        }),
        "arg" => {
            let pointer = operand["pointer"].as_str().unwrap();
            input
                .pointer(pointer)
                .map_or(Truth::False, |value| value_match(operand, value))
        }
        // Missing normalized extractor evidence never becomes true under not.
        "path" => paths.map_or(Truth::Unknown, |paths| path_match(operand, paths)),
        "url" => url.map_or(Truth::Unknown, |url| url_match(operand, url)),
        _ => unreachable!("validated condition"),
    }
}

fn normalized_path(path: &str) -> bool {
    if path.is_empty()
        || path.len() > 32768
        || path.starts_with("///")
        || path.starts_with("//?/")
        || path.starts_with("//./")
        || path.contains('\\')
        || path.chars().any(char::is_control)
    {
        return false;
    }
    let absolute = path.starts_with('/')
        || (path.len() >= 3
            && path.as_bytes()[0].is_ascii_alphabetic()
            && &path.as_bytes()[1..3] == b":/");
    absolute
        && !path.split('/').any(|part| part == "." || part == "..")
        && !path
            .trim_start_matches('/')
            .trim_end_matches('/')
            .contains("//")
}
fn folded(path: &str, insensitive: bool) -> String {
    if insensitive {
        path.to_ascii_lowercase()
    } else {
        path.to_owned()
    }
}
fn needs_native_case(path: &str) -> bool {
    path.chars()
        .any(|ch| !ch.is_ascii() && !ch.to_lowercase().eq(ch.to_uppercase()))
}
fn relative_to<'a>(target: &'a str, root: &str) -> Option<&'a str> {
    let root = root.trim_end_matches('/');
    let target = target.trim_end_matches('/');
    if target == root {
        return Some("");
    }
    target
        .strip_prefix(root)
        .and_then(|tail| tail.strip_prefix('/'))
}
fn path_match(condition: &Value, paths: &Paths) -> Truth {
    if paths.targets.is_empty() || paths.targets.len() > 4096 {
        return Truth::Unknown;
    }
    // A failed normalization makes this path condition unavailable, including
    // when another target would have failed a boundary comparison.
    if paths.targets.iter().any(|target| {
        target.as_deref().is_none_or(|target| {
            !normalized_path(target) || (paths.case_insensitive && needs_native_case(target))
        })
    }) {
        return Truth::Unknown;
    }
    if let Some(within) = condition.get("within").and_then(Value::as_str) {
        let root = paths
            .within_roots
            .get(within)
            .map(|value| value.as_deref())
            .unwrap_or_else(|| {
                if within == "workcell" {
                    paths.workcell.as_deref()
                } else {
                    None
                }
            });
        let Some(root) = root.filter(|root| normalized_path(root)) else {
            return Truth::Unknown;
        };
        if paths.case_insensitive && needs_native_case(root) {
            return Truth::Unknown;
        }
        let root = folded(root, paths.case_insensitive);
        return paths
            .targets
            .iter()
            .all(|target| {
                relative_to(
                    &folded(target.as_ref().unwrap(), paths.case_insensitive),
                    &root,
                )
                .is_some()
            })
            .into();
    }
    let patterns = condition["glob"].as_array().unwrap();
    if paths.case_insensitive
        && (patterns
            .iter()
            .any(|pattern| needs_native_case(pattern.as_str().unwrap()))
            || (patterns
                .iter()
                .any(|pattern| !pattern.as_str().unwrap().starts_with('/'))
                && paths.workcell.as_deref().is_some_and(needs_native_case)))
    {
        return Truth::Unknown;
    }
    paths.targets.iter().fold(Truth::True, |result, target| {
        let target = folded(target.as_ref().unwrap(), paths.case_insensitive);
        let matched = patterns.iter().fold(Truth::False, |state, pattern| {
            let pattern = folded(pattern.as_str().unwrap(), paths.case_insensitive);
            let found = if pattern.starts_with('/') {
                glob_match(&pattern, &target).into()
            } else {
                match paths
                    .workcell
                    .as_deref()
                    .filter(|root| normalized_path(root))
                {
                    None => Truth::Unknown,
                    Some(root) => relative_to(&target, &folded(root, paths.case_insensitive))
                        .is_some_and(|relative| glob_match(&pattern, relative))
                        .into(),
                }
            };
            state.or(found)
        });
        result.and(matched)
    })
}

struct NormalizedUrl {
    scheme: String,
    host: Option<String>,
    port: Option<u16>,
    path: String,
}
fn normalize_url(raw: &str) -> Option<NormalizedUrl> {
    // Bound extracted data; reject parser whitespace/control cleanup rather
    // than authorizing a different URL from the supplied text.
    if raw.len() > 1024 * 1024 || raw.trim() != raw || raw.chars().any(char::is_control) {
        return None;
    }
    let parsed = url::Url::parse(raw).ok()?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    let host = match parsed.host_str() {
        None => None,
        Some(host) => {
            let host = host.strip_suffix('.').unwrap_or(host);
            Some(
                url::Host::parse(host)
                    .ok()?
                    .to_string()
                    .to_ascii_lowercase(),
            )
        }
    };
    let explicit_port = raw
        .split_once(':')
        .and_then(|(_, rest)| rest.strip_prefix("//"))
        .map(|rest| rest.split(['/', '?', '#', '\\']).next().unwrap_or(rest))
        .map(|authority| authority.rsplit('@').next().unwrap_or(authority))
        .filter(|authority| !authority.ends_with(']'))
        .and_then(|authority| authority.rsplit_once(':'))
        .and_then(|(_, port)| port.parse::<u16>().ok());
    let port = parsed.port().or(explicit_port).or(match scheme.as_str() {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    });
    let path = percent_decode_path(parsed.path())?;
    Some(NormalizedUrl {
        scheme,
        host,
        port,
        path,
    })
}
fn percent_decode_path(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let digit = |value: u8| (value as char).to_digit(16).map(|value| value as u8);
            let high = digit(*bytes.get(index + 1)?)?;
            let low = digit(*bytes.get(index + 2)?)?;
            decoded.push(high * 16 + low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}
fn url_match(condition: &Value, url: &NormalizedUrl) -> Truth {
    condition
        .as_object()
        .unwrap()
        .iter()
        .fold(Truth::True, |state, (field, matcher)| {
            let actual = match field.as_str() {
                "scheme" => Some(json!(url.scheme)),
                "host" => url.host.as_ref().map(|host| json!(host)),
                "port" => url.port.map(|port| json!(port)),
                "path" => Some(json!(url.path)),
                _ => unreachable!("validated URL field"),
            };
            let result = actual.as_ref().map_or(Truth::Unknown, |actual| {
                if field == "host" {
                    if let Some(pattern) = matcher.get("glob").and_then(Value::as_str) {
                        return actual
                            .as_str()
                            .is_some_and(|host| host_match(pattern, host))
                            .into();
                    }
                }
                value_match(matcher, actual)
            });
            state.and(result)
        })
}
fn host_match(pattern: &str, host: &str) -> bool {
    if let Some(suffix) = pattern.strip_prefix("*.") {
        host.strip_suffix(suffix)
            .is_some_and(|prefix| prefix.ends_with('.') && prefix.len() > 1)
    } else {
        pattern == host
    }
}

fn argv_match(patterns: &[Value], tokens: &[String]) -> bool {
    let mut index = 0;
    for pattern in patterns {
        if pattern.as_str() == Some("**") {
            return true;
        }
        let Some(token) = tokens.get(index) else {
            return false;
        };
        let matched = match pattern.as_str() {
            Some("*") => true,
            Some(literal) => literal == token,
            None => pattern["any"]
                .as_array()
                .unwrap()
                .iter()
                .any(|literal| literal.as_str() == Some(token)),
        };
        if !matched {
            return false;
        }
        index += 1;
    }
    index == tokens.len()
}
fn scalar_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => {
            a.as_i64().zip(b.as_i64()).is_some_and(|(a, b)| a == b)
        }
        _ => false,
    }
}
fn value_match(matcher: &Value, actual: &Value) -> Truth {
    let (operator, operand) = matcher
        .as_object()
        .unwrap()
        .iter()
        .find(|(key, _)| key.as_str() != "pointer")
        .unwrap();
    match operator.as_str() {
        "equals" => scalar_equal(operand, actual).into(),
        "in" => operand
            .as_array()
            .unwrap()
            .iter()
            .any(|operand| scalar_equal(operand, actual))
            .into(),
        "glob" => actual
            .as_str()
            .is_some_and(|actual| glob_match(operand.as_str().unwrap(), actual))
            .into(),
        "matches" => actual.as_str().map_or(Truth::False, |actual| {
            regex::Regex::new(&format!(r"\A(?:{})\z", operand.as_str().unwrap()))
                .map_or(Truth::Unknown, |regex| regex.is_match(actual).into())
        }),
        _ => unreachable!("validated value matcher"),
    }
}
/// RS-TYPE-12 segment glob. No platform normalization or case folding occurs.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let patterns: Vec<_> = pattern.split('/').collect();
    let segments: Vec<_> = text.split('/').collect();
    let mut previous = vec![false; segments.len() + 1];
    previous[0] = true;
    for pattern in patterns {
        let mut next = vec![false; segments.len() + 1];
        if pattern == "**" {
            next[0] = previous[0];
            for index in 1..=segments.len() {
                next[index] = previous[index] || next[index - 1];
            }
        } else {
            for index in 1..=segments.len() {
                next[index] = previous[index - 1] && segment_match(pattern, segments[index - 1]);
            }
        }
        previous = next;
    }
    previous[segments.len()]
}
fn segment_match(pattern: &str, text: &str) -> bool {
    let chars: Vec<_> = text.chars().collect();
    let mut previous = vec![false; chars.len() + 1];
    previous[0] = true;
    for token in pattern.chars() {
        let mut next = vec![false; chars.len() + 1];
        if token == '*' {
            next[0] = previous[0];
        }
        for index in 1..=chars.len() {
            next[index] = if token == '*' {
                previous[index] || next[index - 1]
            } else {
                previous[index - 1] && (token == '?' || token == chars[index - 1])
            };
        }
        previous = next;
    }
    previous[chars.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn paths(targets: &[&str]) -> Paths {
        Paths {
            targets: targets
                .iter()
                .map(|target| Some((*target).into()))
                .collect(),
            workcell: Some("/work".into()),
            within_roots: BTreeMap::from([
                ("shared".into(), Some("/shared".into())),
                ("./linked".into(), Some("/actual/link-target".into())),
            ]),
            case_insensitive: false,
        }
    }
    #[test]
    fn path_within_uses_resolved_roots_boundary_and_all_targets() {
        let within = json!({"path":{"within":"workcell"}});
        for targets in [&["/work", "/work/src/a"][..], &["/work/"][..]] {
            assert_eq!(
                evaluate_with_paths(&within, &Value::Null, None, None, Some(&paths(targets)))
                    .unwrap(),
                Truth::True
            );
        }
        assert_eq!(
            evaluate_with_paths(
                &within,
                &Value::Null,
                None,
                None,
                Some(&paths(&["/work/a", "/worker/b"]))
            )
            .unwrap(),
            Truth::False
        );
        assert_eq!(
            evaluate_with_paths(
                &json!({"path":{"within":"./linked"}}),
                &Value::Null,
                None,
                None,
                Some(&paths(&["/actual/link-target/a"]))
            )
            .unwrap(),
            Truth::True
        );
        assert_eq!(
            evaluate_with_paths(
                &json!({"path":{"within":"shared"}}),
                &Value::Null,
                None,
                None,
                Some(&paths(&["/shared/a"]))
            )
            .unwrap(),
            Truth::True
        );
    }
    #[test]
    fn path_globs_stay_inside_workcell_unless_absolute_and_obey_case_mode() {
        let relative = json!({"path":{"glob":["src/**"]}});
        assert_eq!(
            evaluate_with_paths(
                &relative,
                &Value::Null,
                None,
                None,
                Some(&paths(&["/work/src/a", "/work/src/deep/b"]))
            )
            .unwrap(),
            Truth::True
        );
        assert_eq!(
            evaluate_with_paths(
                &relative,
                &Value::Null,
                None,
                None,
                Some(&paths(&["/outside/src/a"]))
            )
            .unwrap(),
            Truth::False
        );
        assert_eq!(
            evaluate_with_paths(
                &json!({"path":{"glob":["/outside/**"]}}),
                &Value::Null,
                None,
                None,
                Some(&paths(&["/outside/src/a"]))
            )
            .unwrap(),
            Truth::True
        );
        let mut windows = paths(&["C:/WORK/SRC/File.RS"]);
        windows.workcell = Some("c:/work".into());
        windows.case_insensitive = true;
        assert_eq!(
            evaluate_with_paths(&relative, &Value::Null, None, None, Some(&windows)).unwrap(),
            Truth::True
        );
        windows.case_insensitive = false;
        assert_eq!(
            evaluate_with_paths(&relative, &Value::Null, None, None, Some(&windows)).unwrap(),
            Truth::False
        );
    }
    #[test]
    fn unresolved_empty_and_malformed_paths_remain_unknown_under_not() {
        let condition = json!({"not":{"path":{"within":"workcell"}}});
        let mut unresolved = paths(&["/work/a"]);
        unresolved.targets.push(None);
        for evidence in [
            paths(&[]),
            unresolved,
            paths(&["/work/../outside"]),
            paths(&["relative"]),
            paths(&["//?/C:/work"]),
            paths(&["///work"]),
        ] {
            assert_eq!(
                evaluate_with_paths(&condition, &Value::Null, None, None, Some(&evidence)).unwrap(),
                Truth::Unknown
            );
        }
        assert_eq!(
            evaluate_with_paths(
                &json!({"not":{"path":{"within":"./missing"}}}),
                &Value::Null,
                None,
                None,
                Some(&paths(&["/work/a"]))
            )
            .unwrap(),
            Truth::Unknown
        );
        let mut failed_root = paths(&["/work/a"]);
        failed_root.within_roots.insert("workcell".into(), None);
        assert_eq!(
            evaluate_with_paths(&condition, &Value::Null, None, None, Some(&failed_root)).unwrap(),
            Truth::Unknown
        );
    }
    #[test]
    fn first_match_accepts_paths_without_inferencing_input_fields() {
        let rules = vec![
            json!({"id":"inside","tool":"Read","match":{"path":{"within":"workcell"}},"decide":"allow"}),
            json!({"id":"fallback","tool":"Read","decide":"deny"}),
        ];
        assert_eq!(
            first_match_with_paths("Read", &rules, &json!({"path":"/work/a"}), None, None, None)
                .unwrap(),
            Some(1)
        );
        assert_eq!(
            first_match_with_paths(
                "Read",
                &rules,
                &Value::Null,
                None,
                None,
                Some(&paths(&["/work/a"]))
            )
            .unwrap(),
            Some(0)
        );
    }
    #[test]
    fn windows_uncased_korean_paths_preserve_exact_text_and_fold_ascii() {
        let mut evidence = paths(&["C:/Users/사용자/문서/SRC/파일.RS"]);
        evidence.workcell = Some("c:/users/사용자/문서".into());
        evidence.case_insensitive = true;
        assert_eq!(
            evaluate_with_paths(
                &json!({"path":{"within":"workcell"}}),
                &Value::Null,
                None,
                None,
                Some(&evidence)
            )
            .unwrap(),
            Truth::True
        );
        assert_eq!(
            evaluate_with_paths(
                &json!({"path":{"glob":["src/파일.rs"]}}),
                &Value::Null,
                None,
                None,
                Some(&evidence)
            )
            .unwrap(),
            Truth::True
        );
        assert_eq!(
            evaluate_with_paths(
                &json!({"path":{"glob":["src/다른파일.rs"]}}),
                &Value::Null,
                None,
                None,
                Some(&evidence)
            )
            .unwrap(),
            Truth::False
        );
    }
    #[test]
    fn windows_unicode_case_is_unknown_instead_of_approximated_under_not() {
        let condition = json!({"not":{"path":{"within":"workcell"}}});
        let mut evidence = paths(&["C:/work/İ"]);
        evidence.workcell = Some("C:/work".into());
        evidence.case_insensitive = true;
        assert_eq!(
            evaluate_with_paths(&condition, &Value::Null, None, None, Some(&evidence)).unwrap(),
            Truth::Unknown
        );
        evidence.targets = vec![Some("C:/work/a".into())];
        evidence.workcell = Some("C:/wörk".into());
        assert_eq!(
            evaluate_with_paths(&condition, &Value::Null, None, None, Some(&evidence)).unwrap(),
            Truth::Unknown
        );
        evidence.workcell = Some("C:/work".into());
        assert_eq!(
            evaluate_with_paths(
                &json!({"not":{"path":{"glob":["İ*"]}}}),
                &Value::Null,
                None,
                None,
                Some(&evidence)
            )
            .unwrap(),
            Truth::Unknown
        );
    }
    #[test]
    fn url_normalizes_idna_ports_and_decoded_path_without_query() {
        let condition = json!({"url":{
            "scheme":{"equals":"https"},"host":{"equals":"xn--bcher-kva.example"},
            "port":{"equals":443},"path":{"equals":"/한/a b/+"}
        }});
        assert_eq!(
            evaluate_with_url(
                &condition,
                &Value::Null,
                None,
                Some("HTTPS://BÜCHER.Example.:443/%ED%95%9C/a%20b/+?secret=ignored#fragment")
            ),
            Ok(Truth::True)
        );
        assert_eq!(
            evaluate_with_url(
                &json!({"url":{"port":{"equals":"443"}}}),
                &Value::Null,
                None,
                Some("https://example.com")
            ),
            Ok(Truth::False)
        );
        assert_eq!(
            evaluate_with_url(
                &json!({"url":{"port":{"equals":21}}}),
                &Value::Null,
                None,
                Some("ftp://example.com:21/a")
            ),
            Ok(Truth::True)
        );
        assert_eq!(
            evaluate_with_url(
                &json!({"url":{"port":{"equals":80}}}),
                &Value::Null,
                None,
                Some("http://example.com")
            ),
            Ok(Truth::True)
        );
        assert_eq!(
            evaluate_with_url(
                &json!({"url":{"path":{"equals":"/a%2Fb"}}}),
                &Value::Null,
                None,
                Some("https://example.com/a%252Fb")
            ),
            Ok(Truth::True)
        );
    }
    #[test]
    fn url_host_glob_matches_subdomains_not_apex_or_suffix_lookalikes() {
        let condition = json!({"url":{"host":{"glob":"*.example.com"}}});
        for (host, expected) in [
            ("a.example.com", true),
            ("a.b.example.com", true),
            ("example.com", false),
            ("badexample.com", false),
            ("example.com.evil", false),
        ] {
            assert_eq!(
                evaluate_with_url(
                    &condition,
                    &Value::Null,
                    None,
                    Some(&format!("https://{host}/"))
                )
                .unwrap()
                .matches(),
                expected
            );
        }
        assert_eq!(
            evaluate_with_url(
                &json!({"url":{"host":{"glob":"example.com"}}}),
                &Value::Null,
                None,
                Some("https://EXAMPLE.COM./")
            ),
            Ok(Truth::True)
        );
    }
    #[test]
    fn invalid_or_missing_url_preserves_unknown_and_first_match_composition() {
        let unknown = json!({"not":{"url":{"scheme":{"equals":"https"}}}});
        for url in [
            None,
            Some("relative/path"),
            Some("https://example.com/%ff"),
            Some("https://example.com/%GG"),
            Some(" https://example.com"),
            Some("https://exam\nple.com"),
        ] {
            assert_eq!(
                evaluate_with_url(&unknown, &Value::Null, None, url),
                Ok(Truth::Unknown)
            );
        }
        assert_eq!(
            evaluate_with_url(
                &json!({"url":{"host":{"equals":"x"}}}),
                &Value::Null,
                None,
                Some("mailto:user@example.com")
            ),
            Ok(Truth::Unknown)
        );
        let rules = vec![
            json!({"id":"url","tool":"Web","match":{"all":[{"url":{"host":{"glob":"*.example.com"},"path":{"matches":"/api/[a-z]+"}}},{"arg":{"pointer":"/safe","equals":true}}]},"decide":"allow"}),
            json!({"id":"fallback","tool":"Web","decide":"deny"}),
        ];
        assert_eq!(
            first_match_with_url(
                "Web",
                &rules,
                &json!({"safe":true}),
                None,
                Some("https://api.example.com/api/list?q=ignored")
            ),
            Ok(Some(0))
        );
        assert_eq!(
            first_match_with_url("Web", &rules, &json!({"safe":true}), None, None),
            Ok(Some(1))
        );
        assert_eq!(
            first_match("Web", &rules, &json!({"safe":true}), None),
            Ok(Some(1))
        );
    }
    #[test]
    fn first_match_preserves_order_skips_unknown_and_validates_all_rules() {
        let mut rules = vec![
            json!({"id":"other","tool":"Write","decide":"deny"}),
            json!({"id":"unknown","tool":"Read","match":{"not":{"argv":["git"]}},"decide":"allow"}),
            json!({"id":"first","tool":"Read","decide":"ask"}),
            json!({"id":"last","tool":"Read","decide":"deny"}),
        ];
        assert_eq!(first_match("Read", &rules, &Value::Null, None), Ok(Some(2)));
        assert_eq!(
            first_match("Write", &rules, &Value::Null, None),
            Ok(Some(0))
        );
        assert_eq!(first_match("Missing", &rules, &Value::Null, None), Ok(None));
        assert_eq!(first_match("Read", &[], &Value::Null, None), Ok(None));
        rules.push(json!({"id":"broken","tool":"Read","decide":"permit"}));
        assert!(first_match("Write", &rules, &Value::Null, None).is_err());
    }
    #[test]
    fn three_valued_logic_does_not_turn_unparsed_commands_into_matches() {
        let unknown = json!({"argv":["git","status"]});
        let yes = json!({"arg":{"pointer":"/ok","equals":true}});
        let no = json!({"arg":{"pointer":"/missing","equals":true}});
        let input = json!({"ok":true});
        for (condition, expected) in [
            (json!({"not":unknown}), Truth::Unknown),
            (json!({"all":[unknown,no]}), Truth::False),
            (json!({"all":[unknown,yes]}), Truth::Unknown),
            (json!({"any":[unknown,yes]}), Truth::True),
            (json!({"any":[unknown,no]}), Truth::Unknown),
            (
                json!({"not":{"path":{"within":"workcell"}}}),
                Truth::Unknown,
            ),
            (
                json!({"not":{"url":{"host":{"equals":"example.com"}}}}),
                Truth::Unknown,
            ),
        ] {
            assert_eq!(evaluate(&condition, &input, None).unwrap(), expected);
        }
        assert!(!Truth::Unknown.matches());
    }
    #[test]
    fn argv_is_exact_and_any_literals_are_not_wildcards() {
        let check = |patterns: Value, tokens: &[&str]| {
            evaluate(
                &json!({"argv":patterns}),
                &Value::Null,
                Some(&tokens.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
            )
            .unwrap()
            .matches()
        };
        assert!(check(json!(["git", "*"]), &["git", "status"]));
        assert!(!check(json!(["git", "*"]), &["/usr/bin/git", "status"]));
        assert!(!check(json!(["git", "*"]), &["git"]));
        assert!(!check(json!(["git", "*"]), &["git", "status", "--short"]));
        assert!(check(json!(["git", "**"]), &["git"]));
        assert!(check(json!(["git", "**"]), &["git", "status", "--short"]));
        assert!(check(json!([{"any":["*"]}]), &["*"]));
        assert!(!check(json!([{"any":["*"]}]), &["git"]));
    }
    #[test]
    fn pointers_typed_values_globs_and_regex_are_precise() {
        let input = json!({"a/b":{"~key":"src/deep/file.rs"},"number":1,"floating":1.0,"flag":true,"word":"prefixfoo","unicode":"한"});
        for (condition, expected) in [
            (
                json!({"arg":{"pointer":"/a~1b/~0key","glob":"src/**/*.rs"}}),
                true,
            ),
            (
                json!({"arg":{"pointer":"/a~1b/~0key","glob":"src/*.rs"}}),
                false,
            ),
            (json!({"arg":{"pointer":"/number","equals":"1"}}), false),
            (
                json!({"arg":{"pointer":"/number","in":[false,"x",1]}}),
                true,
            ),
            (json!({"arg":{"pointer":"/floating","equals":1}}), false),
            (json!({"arg":{"pointer":"/flag","equals":true}}), true),
            (json!({"arg":{"pointer":"/missing","equals":true}}), false),
            (json!({"arg":{"pointer":"/word","matches":"foo"}}), false),
            (
                json!({"arg":{"pointer":"/word","matches":"prefixfoo|other"}}),
                true,
            ),
            (json!({"arg":{"pointer":"/unicode","glob":"?"}}), true),
        ] {
            assert_eq!(
                evaluate(&condition, &input, None).unwrap().matches(),
                expected,
                "{condition}"
            );
        }
        assert!(glob_match("src/**", "src"));
        assert!(glob_match("**/file.rs", "file.rs"));
        assert!(!glob_match("*.rs", "src/file.rs"));
    }
    #[test]
    fn malformed_or_excessive_conditions_are_errors_even_in_unused_branches() {
        for condition in [
            json!({}),
            json!({"argv":["**","git"]}),
            json!({"all":[]}),
            json!({"arg":{"pointer":"/x~3","equals":1}}),
            json!({"arg":{"pointer":"/x","matches":"(?i)abc"}}),
            json!({"any":[{"arg":{"pointer":"","equals":true}},{"bad":true}]}),
        ] {
            assert!(evaluate(&condition, &Value::Bool(true), None).is_err());
        }
        let mut condition = json!({"argv":["git"]});
        for _ in 0..8 {
            condition = json!({"not":condition});
        }
        assert!(evaluate(&condition, &Value::Null, None).is_err());
        let leaf = json!({"argv":["git"]});
        let wide = json!({"all":vec![json!({"all":vec![leaf;64]});4]});
        assert!(evaluate(&wide, &Value::Null, None).is_err());
    }
}
