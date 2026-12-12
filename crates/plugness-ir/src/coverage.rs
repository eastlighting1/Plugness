//! Conservative condition containment, exactly the rules of Annex B 7.3.
//! Inputs must already have passed condition validation and normalization.
use serde_json::Value;

pub fn covers(a: Option<&Value>, b: Option<&Value>) -> bool {
    let Some(a) = a else { return true };
    let Some(b) = b else { return false };
    if a == b {
        return true;
    }
    if let (Some(a), Some(b)) = (a["argv"].as_array(), b["argv"].as_array()) {
        let tail = a.last().is_some_and(|v| v == "**");
        let prefix = a.len() - usize::from(tail);
        if (tail && prefix <= b.len())
            || (!tail && a.len() == b.len() && !b.iter().any(|v| v == "**"))
        {
            return a[..prefix].iter().zip(b).all(|(a, b)| token_covers(a, b));
        }
    }
    if a["any"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| covers(Some(item), Some(b))))
    {
        return true;
    }
    if b["all"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| covers(Some(a), Some(item))))
    {
        return true;
    }
    if let (Some(a), Some(b)) = (a["path"]["within"].as_str(), b["path"]["within"].as_str()) {
        if a == b
            || (canonical_within_path(a)
                && canonical_within_path(b)
                && (a == "./" || b.strip_prefix(a).is_some_and(|rest| rest.starts_with('/'))))
        {
            return true;
        }
    }
    if let (Some(x), Some(y)) = (a.get("not"), b.get("not")) {
        return covers(Some(y), Some(x));
    }
    false
}

// RS-POLICY-14 permits './' paths, not the ProjectPath scalar. IR-29 therefore
// preserves their text at build time; RS-POLICY-16 resolves them with the tool
// cwd, symlinks and junctions at runtime. A lexical prefix through dot/parent
// segments is not proof of containment, so decline that static inference.
// Equal conditions remain covered without resolving either path.
fn canonical_within_path(path: &str) -> bool {
    path == "./"
        || path.strip_prefix("./").is_some_and(|relative| {
            !relative.contains('\\')
                && relative
                    .split('/')
                    .all(|segment| !matches!(segment, "" | "." | ".."))
        })
}

fn token_covers(a: &Value, b: &Value) -> bool {
    if b == "**" {
        return false;
    }
    if a == "*" {
        return b.is_string() || b["any"].is_array();
    }
    if let Some(literal) = a.as_str() {
        return b == literal
            || b["any"]
                .as_array()
                .is_some_and(|items| items.len() == 1 && items[0] == literal);
    }
    a["any"].as_array().is_some_and(|items| {
        if b.is_string() && b != "*" {
            items.contains(b)
        } else {
            b["any"]
                .as_array()
                .is_some_and(|other| other.iter().all(|v| items.contains(v)))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn containment_uses_only_declared_rules() {
        for (a, b, expected) in [
            (json!({"argv":["git","**"]}), json!({"argv":["git"]}), true),
            (
                json!({"argv":["git","*","**"]}),
                json!({"argv":["git","**"]}),
                false,
            ),
            (
                json!({"argv":["git","*"]}),
                json!({"argv":["git",{"any":["status","diff"]}]}),
                true,
            ),
            (
                json!({"argv":["git",{"any":["status","diff"]}]}),
                json!({"argv":["git","status"]}),
                true,
            ),
            (
                json!({"argv":["git","status"]}),
                json!({"argv":["git",{"any":["status"]}]}),
                true,
            ),
            (
                json!({"argv":["git","status"]}),
                json!({"argv":["git",{"any":["status","diff"]}]}),
                false,
            ),
            (
                json!({"path":{"within":"./src"}}),
                json!({"path":{"within":"./src/lib"}}),
                true,
            ),
            (
                json!({"path":{"within":"./src"}}),
                json!({"path":{"within":"./src-old"}}),
                false,
            ),
            (
                json!({"any":[{"argv":["*"]}]}),
                json!({"argv":["echo"]}),
                true,
            ),
            (
                json!({"argv":["*"]}),
                json!({"all":[{"argv":["echo"]}]}),
                true,
            ),
            (
                json!({"not":{"argv":["echo"]}}),
                json!({"not":{"argv":["*"]}}),
                true,
            ),
            (
                json!({"url":{"host":"*.example.com"}}),
                json!({"url":{"host":"a.example.com"}}),
                false,
            ),
        ] {
            assert_eq!(covers(Some(&a), Some(&b)), expected, "{a} covers {b}");
        }
        assert!(covers(None, Some(&json!({"argv":["echo"]}))));
        assert!(!covers(Some(&json!({"argv":["echo"]})), None));
    }

    #[test]
    fn escaped_wildcards_and_noncanonical_paths_never_prove_false_coverage() {
        assert!(!covers(
            Some(&json!({"argv":[{"any":["*"]}]})),
            Some(&json!({"argv":["*"]}))
        ));
        assert!(covers(
            Some(&json!({"argv":["*"]})),
            Some(&json!({"argv":[{"any":["*"]}]}))
        ));
        assert!(!covers(
            Some(&json!({"argv":[{"any":["**"]}]})),
            Some(&json!({"argv":["**"]}))
        ));
        for path in [
            "./src/../outside",
            "./src//child",
            "./src/./child",
            "./src/sub\\..\\..\\outside",
        ] {
            let condition = json!({"path":{"within":path}});
            assert!(
                !covers(Some(&json!({"path":{"within":"./src"}})), Some(&condition)),
                "{path}"
            );
            assert!(covers(Some(&condition), Some(&condition)));
        }
        for (a, b) in [("./", "./src"), ("./src", "./src/child")] {
            assert!(covers(
                Some(&json!({"path":{"within":a}})),
                Some(&json!({"path":{"within":b}}))
            ));
        }
    }

    #[test]
    fn argv_containment_matches_independent_finite_language_oracle() {
        // Pattern prefix length <= 2 and optional trailing **. All concrete
        // sequences through length 3 contain witnesses for every length and
        // token-class difference in this corpus, including literal * and **.
        let tokens = vec![
            json!("x"),
            json!("y"),
            json!(""),
            json!("*"),
            json!({"any":["x"]}),
            json!({"any":["x","y"]}),
            json!({"any":["*"]}),
            json!({"any":["**"]}),
            json!({"any":["x","*"]}),
        ];
        let mut prefixes = vec![Vec::new()];
        prefixes.extend(tokens.iter().cloned().map(|token| vec![token]));
        for a in &tokens {
            for b in &tokens {
                prefixes.push(vec![a.clone(), b.clone()]);
            }
        }
        let mut patterns = Vec::new();
        for prefix in prefixes {
            if !prefix.is_empty() {
                patterns.push(json!({"argv":prefix.clone()}));
            }
            let mut tail = prefix;
            tail.push(json!("**"));
            patterns.push(json!({"argv":tail}));
        }
        let alphabet = ["x", "y", "", "*", "**", "other"];
        let mut calls: Vec<Vec<&str>> = vec![vec![]];
        for length in 1..=3 {
            for mut code in 0..alphabet.len().pow(length) {
                let mut call = Vec::new();
                for _ in 0..length {
                    call.push(alphabet[code % alphabet.len()]);
                    code /= alphabet.len();
                }
                calls.push(call);
            }
        }
        let accepts = |pattern: &Value, call: &Vec<&str>| {
            let tokens = pattern["argv"].as_array().unwrap();
            let rest = tokens.last() == Some(&json!("**"));
            let prefix = tokens.len() - usize::from(rest);
            if call.len() < prefix || (!rest && call.len() != prefix) {
                return false;
            }
            tokens[..prefix].iter().zip(call).all(|(token, actual)| {
                if token == "*" {
                    true
                } else if let Some(literal) = token.as_str() {
                    literal == *actual
                } else {
                    token["any"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|choice| choice.as_str() == Some(*actual))
                }
            })
        };
        let languages: Vec<Vec<bool>> = patterns
            .iter()
            .map(|pattern| calls.iter().map(|call| accepts(pattern, call)).collect())
            .collect();
        for (i, a) in patterns.iter().enumerate() {
            for (j, b) in patterns.iter().enumerate() {
                let expected = languages[j]
                    .iter()
                    .zip(&languages[i])
                    .all(|(b, a)| !b || *a);
                assert_eq!(covers(Some(a), Some(b)), expected, "{a} covers {b}");
            }
        }
    }

    #[test]
    fn composite_coverage_does_not_add_unlisted_boolean_or_matcher_inferences() {
        let ls = json!({"argv":["ls"]});
        let pwd = json!({"argv":["pwd"]});
        let git = json!({"argv":["git"]});
        let cwd = json!({"arg":{"pointer":"/cwd","equals":"/"}});
        for (a, b) in [
            (json!({"any":[ls,pwd]}), git),
            (ls.clone(), json!({"all":[pwd,cwd]})),
            (json!({"all":[ls,cwd]}), ls.clone()),
            (ls.clone(), json!({"any":[ls,pwd]})),
            (
                json!({"url":{"host":{"glob":"*.example.com"}}}),
                json!({"url":{"host":{"equals":"api.example.com"}}}),
            ),
            (
                json!({"path":{"glob":["src/**"]}}),
                json!({"path":{"within":"./src/lib"}}),
            ),
            (
                json!({"arg":{"pointer":"/x","in":["a","b"]}}),
                json!({"arg":{"pointer":"/x","equals":"a"}}),
            ),
        ] {
            assert!(
                !covers(Some(&a), Some(&b)),
                "unlisted inference: {a} covers {b}"
            );
        }
        let nested = json!({"any":[{"not":{"argv":["rm","-r"]}},pwd]});
        let narrower = json!({"all":[{"not":{"argv":["rm","*"]}},cwd]});
        assert!(covers(Some(&nested), Some(&narrower)));
        assert!(!covers(Some(&narrower), Some(&nested)));
    }
}
