//! IF-HOST-43 lexical override detection, not full host-grammar acceptance.
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, PartialEq, Eq)]
pub struct Override {
    pub argument: usize,
    pub option: String,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub overrides: Vec<Override>,
    /// Bundles/attached values whose interpretation needs host option arities.
    pub unresolved_short_arguments: Vec<usize>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arity {
    Flag,
    Value,
}
#[derive(Debug, PartialEq, Eq)]
pub struct GrammarReport {
    pub overrides: Vec<Override>,
    /// Parsing stops at the first unknown option because its value arity is
    /// unknown; subsequent tokens cannot safely be classified as options.
    pub unknown: Vec<usize>,
}

/// Parse the declared host grammar without decoding values or rebuilding argv.
/// This supports options with zero or exactly one required value. Optional
/// values, subcommand-specific grammars and abbreviations require other adapters.
pub fn inspect_with_grammar(
    arguments: &[&[u8]],
    controlled: &BTreeSet<String>,
    grammar: &BTreeMap<String, Arity>,
) -> Result<GrammarReport, &'static str> {
    if grammar.keys().any(|name| !valid_option(name))
        || controlled
            .iter()
            .any(|name| !valid_option(name) || !grammar.contains_key(name))
    {
        return Err("invalid or incomplete controlled option grammar");
    }
    let mut report = GrammarReport {
        overrides: Vec::new(),
        unknown: Vec::new(),
    };
    let mut index = 0;
    'arguments: while index < arguments.len() {
        let argument = arguments[index];
        if argument == b"--" {
            break;
        }
        if argument.starts_with(b"--") {
            let equals = argument.iter().position(|byte| *byte == b'=');
            let spelling = &argument[..equals.unwrap_or(argument.len())];
            let Some((name, arity)) = std::str::from_utf8(spelling)
                .ok()
                .and_then(|name| grammar.get_key_value(name))
            else {
                report.unknown.push(index);
                break;
            };
            match arity {
                Arity::Flag if equals.is_some() => return Err("flag option cannot take a value"),
                Arity::Value if equals.is_none() && index + 1 == arguments.len() => {
                    return Err("option value missing");
                }
                _ => {}
            }
            if controlled.contains(name) {
                report.overrides.push(Override {
                    argument: index,
                    option: name.clone(),
                });
            }
            if *arity == Arity::Value && equals.is_none() {
                index += 1;
            }
        } else if argument.starts_with(b"-") && argument.len() > 1 {
            let mut offset = 1;
            while offset < argument.len() {
                let spelling = [b'-', argument[offset]];
                let Some((name, arity)) = std::str::from_utf8(&spelling)
                    .ok()
                    .and_then(|name| grammar.get_key_value(name))
                else {
                    report.unknown.push(index);
                    break 'arguments;
                };
                if *arity == Arity::Flag && argument.get(offset + 1) == Some(&b'=') {
                    return Err("flag option cannot take a value");
                }
                if *arity == Arity::Value
                    && offset + 1 == argument.len()
                    && index + 1 == arguments.len()
                {
                    return Err("option value missing");
                }
                if controlled.contains(name) {
                    report.overrides.push(Override {
                        argument: index,
                        option: name.clone(),
                    });
                }
                if *arity == Arity::Value {
                    if offset + 1 == argument.len() {
                        index += 1;
                    }
                    // All remaining bytes belong to this option's value.
                    break;
                }
                offset += 1;
            }
        }
        index += 1;
    }
    report
        .overrides
        .sort_by(|left, right| (left.argument, &left.option).cmp(&(right.argument, &right.option)));
    report.overrides.dedup();
    Ok(report)
}
pub fn valid_option(option: &str) -> bool {
    let bytes = option.as_bytes();
    if bytes.len() == 2 {
        return bytes[0] == b'-' && bytes[1].is_ascii_alphabetic();
    }
    option.strip_prefix("--").is_some_and(|name| {
        !name.is_empty()
            && name.as_bytes()[0].is_ascii_alphabetic()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}
/// Inputs are raw encoded argument bytes, so non-UTF8 positional arguments need
/// not be rewritten or decoded. Does not return a rebuilt argv or shell string.
/// A '--' terminator stops option parsing. Completeness of aliases/arity and
/// config-key overrides remains host-adapter evidence, not inferred here.
pub fn inspect(arguments: &[&[u8]], controlled: &BTreeSet<String>) -> Result<Report, &'static str> {
    if controlled.iter().any(|name| !valid_option(name)) {
        return Err("invalid controlled option syntax");
    }
    let mut report = Report {
        overrides: Vec::new(),
        unresolved_short_arguments: Vec::new(),
    };
    for (index, arg) in arguments.iter().enumerate() {
        if *arg == b"--" {
            break;
        }
        let mut matched = false;
        for option in controlled {
            let bytes = option.as_bytes();
            if *arg == bytes
                || (arg.starts_with(bytes)
                    && (bytes.len() == 2 || arg.get(bytes.len()) == Some(&b'=')))
            {
                report.overrides.push(Override {
                    argument: index,
                    option: option.clone(),
                });
                matched = true;
            }
        }
        if !matched && arg.starts_with(b"-") && !arg.starts_with(b"--") && arg.len() > 2 {
            report.unresolved_short_arguments.push(index);
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn grammar() -> BTreeMap<String, Arity> {
        BTreeMap::from([
            ("--prompt".into(), Arity::Value),
            ("--sandbox".into(), Arity::Value),
            ("--verbose".into(), Arity::Flag),
            ("-v".into(), Arity::Flag),
            ("-s".into(), Arity::Flag),
            ("-c".into(), Arity::Value),
        ])
    }
    #[test]
    fn grammar_consumes_option_looking_values_and_preserves_opaque_positionals() {
        let controlled = BTreeSet::from(["--sandbox".into()]);
        let result = inspect_with_grammar(
            &[
                b"--prompt",
                b"--sandbox",
                b"hello\xff",
                b"--prompt=--sandbox",
                b"--",
                b"--sandbox=ignored",
            ],
            &controlled,
            &grammar(),
        )
        .unwrap();
        assert!(result.overrides.is_empty());
        assert!(result.unknown.is_empty());
        // '--' is a value when a value-taking option consumes it.
        let result = inspect_with_grammar(
            &[b"--prompt", b"--", b"--sandbox=read-only"],
            &controlled,
            &grammar(),
        )
        .unwrap();
        assert_eq!(
            result.overrides,
            vec![Override {
                argument: 2,
                option: "--sandbox".into()
            }]
        );
    }
    #[test]
    fn grammar_finds_bundled_controls_and_stops_at_attached_values() {
        let controlled = BTreeSet::from(["-c".into(), "-s".into()]);
        let result = inspect_with_grammar(
            &[b"-vcsandbox", b"-vs", b"-c", b"-s", b"-vss"],
            &controlled,
            &grammar(),
        )
        .unwrap();
        assert_eq!(
            result.overrides,
            vec![
                Override {
                    argument: 0,
                    option: "-c".into()
                },
                Override {
                    argument: 1,
                    option: "-s".into()
                },
                Override {
                    argument: 2,
                    option: "-c".into()
                },
                Override {
                    argument: 4,
                    option: "-s".into()
                },
            ]
        );
        assert!(result.unknown.is_empty());
    }
    #[test]
    fn grammar_rejects_missing_values_flag_values_and_incomplete_declarations() {
        for args in [
            vec![b"--sandbox".as_slice()],
            vec![b"-vc".as_slice()],
            vec![b"--verbose=true".as_slice()],
            vec![b"-v=true".as_slice()],
        ] {
            assert!(inspect_with_grammar(&args, &BTreeSet::new(), &grammar()).is_err());
        }
        assert!(
            inspect_with_grammar(&[], &BTreeSet::from(["--missing".into()]), &grammar()).is_err()
        );
        let mut bad = grammar();
        bad.insert("--invalid=value".into(), Arity::Flag);
        assert!(inspect_with_grammar(&[], &BTreeSet::new(), &bad).is_err());
        // An explicitly empty value is present, irrespective of host value validation.
        assert!(inspect_with_grammar(&[b"--sandbox="], &BTreeSet::new(), &grammar()).is_ok());
    }
    #[test]
    fn grammar_stops_at_unknown_arity_without_inventing_later_overrides() {
        let controlled = BTreeSet::from(["-s".into(), "--sandbox".into()]);
        let long =
            inspect_with_grammar(&[b"--unknown", b"--sandbox=value"], &controlled, &grammar())
                .unwrap();
        assert_eq!(long.unknown, vec![0]);
        assert!(long.overrides.is_empty());
        let short =
            inspect_with_grammar(&[b"-sz", b"--sandbox=value"], &controlled, &grammar()).unwrap();
        assert_eq!(short.unknown, vec![0]);
        assert_eq!(
            short.overrides,
            vec![Override {
                argument: 0,
                option: "-s".into()
            }]
        );
    }
    #[test]
    fn matches_exact_long_equals_and_short_attached_without_echoing_values() {
        let controlled = BTreeSet::from(["--sandbox".into(), "-c".into()]);
        let report = inspect(
            &[
                b"--sandbox=secret",
                b"-cprivate=value",
                b"--sandbox-extra",
                b"--sandbox",
                b"read-only",
            ],
            &controlled,
        )
        .unwrap();
        assert_eq!(
            report.overrides,
            vec![
                Override {
                    argument: 0,
                    option: "--sandbox".into()
                },
                Override {
                    argument: 1,
                    option: "-c".into()
                },
                Override {
                    argument: 3,
                    option: "--sandbox".into()
                }
            ]
        );
        assert!(report.unresolved_short_arguments.is_empty());
    }
    #[test]
    fn preserves_opaque_arguments_and_marks_unparsed_bundles() {
        let controlled = BTreeSet::from(["-s".into(), "--settings".into()]);
        let report = inspect(
            &[b"hello\xff", b"-vs", b"--", b"--settings=literal prompt"],
            &controlled,
        )
        .unwrap();
        assert!(report.overrides.is_empty());
        assert_eq!(report.unresolved_short_arguments, vec![1]);
    }
    #[test]
    fn invalid_declarations_are_not_silently_ignored() {
        for value in ["", "--", "-", "sandbox", "--x=y", "--x y", "-long", "--x\n"] {
            assert!(
                inspect(&[], &BTreeSet::from([value.into()])).is_err(),
                "{value}"
            );
        }
    }
}
