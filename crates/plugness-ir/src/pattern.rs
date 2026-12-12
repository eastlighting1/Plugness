//! The fixed linear-time Regex dialect from RS-TYPE-13; no ambient options.
use plugness_types::parameters::defaults;
use regex_syntax::ast::{Ast, GroupKind, RepetitionKind, RepetitionRange};

pub fn valid_regex(pattern: &str) -> bool {
    if !(1..=defaults::REGEX_MAX_CHARS).contains(&pattern.chars().count()) || pattern.contains('\0')
    {
        return false;
    }
    let Ok(ast) = regex_syntax::ast::parse::Parser::new().parse(pattern) else {
        return false;
    };
    let mut pending = vec![&ast];
    while let Some(ast) = pending.pop() {
        match ast {
            Ast::Flags(_) => return false,
            Ast::Group(group) => {
                match &group.kind {
                    GroupKind::NonCapturing(flags) if !flags.items.is_empty() => return false,
                    GroupKind::CaptureName { .. } => return false,
                    _ => (),
                }
                pending.push(&group.ast);
            }
            Ast::Repetition(repeat) => {
                // Rust's parser accepts adjacent repetitions as nested nodes;
                // do not reinterpret a possessive quantifier as that syntax.
                if matches!(repeat.ast.as_ref(), Ast::Repetition(_)) {
                    return false;
                }
                if let RepetitionKind::Range(range) = &repeat.op.kind {
                    let bound = match range {
                        RepetitionRange::Exactly(n) | RepetitionRange::AtLeast(n) => *n,
                        RepetitionRange::Bounded(_, n) => *n,
                    };
                    if bound > defaults::REGEX_MAX_REPETITION {
                        return false;
                    }
                }
                pending.push(&repeat.ast);
            }
            Ast::Concat(items) => pending.extend(items.asts.iter()),
            Ast::Alternation(items) => pending.extend(items.asts.iter()),
            _ => (),
        }
    }
    regex::Regex::new(pattern).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dialect_accepts_linear_patterns_and_rejects_unlisted_features() {
        for value in [
            "[aA]bc",
            r"\bhello\b",
            "(?:foo|bar){1,1000}",
            "(a+)+",
            r"\(\?i\)",
            r"[+*?]",
        ] {
            assert!(valid_regex(value), "rejected {value}");
        }
        for value in [
            "",
            "(?i)a",
            "(?i:a)",
            "(?-i:a)",
            "(?=a)",
            "(?<=a)",
            r"(a)\1",
            "a++",
            "a*+",
            "a{1,2}+",
            "a{1001}",
            "a{1,1001}",
            "a{1001,}",
            "[",
            "(?P<n>a)",
        ] {
            assert!(!valid_regex(value), "accepted {value}");
        }
        assert!(valid_regex(&"a".repeat(1024)));
        assert!(!valid_regex(&"a".repeat(1025)));
    }
}
