//! Pure CHK-6005 string detectors. Callers apply schema-based exemptions.
//! Findings contain reason codes only, never the inspected value.
use plugness_types::parameters::defaults;
use std::{collections::BTreeMap, sync::OnceLock};

fn patterns() -> &'static Vec<(&'static str, regex::Regex)> {
    static PATTERNS: OnceLock<Vec<(&str, regex::Regex)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            ("aws_access_key", r"AKIA[0-9A-Z]{16}"),
            ("github_token", r"gh[pousr]_[A-Za-z0-9]{36,}"),
            ("api_key", r"sk-[A-Za-z0-9_-]{20,}"),
            ("slack_token", r"xox[abprs]-[A-Za-z0-9-]{10,}"),
            ("private_key", r"(?m)^-----BEGIN[^\r\n]*PRIVATE KEY-----"),
            ("jwt", r"eyJ[A-Za-z0-9_-]*\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+"),
            (
                "url_credentials",
                r"[A-Za-z][A-Za-z0-9+.-]*://[^\s/@:]+:[^\s/@]+@[^\s/]+",
            ),
        ]
        .into_iter()
        .map(|(reason, pattern)| {
            (
                reason,
                regex::Regex::new(pattern).expect("fixed secret pattern"),
            )
        })
        .collect()
    })
}

pub fn known_form(value: &str) -> Option<&'static str> {
    patterns()
        .iter()
        .find(|(_, pattern)| pattern.is_match(value))
        .map(|(reason, _)| *reason)
}

/// Redact known forms and explicitly flagged values from diagnostic prose.
pub fn redact(text: &str, flagged: &[&str]) -> String {
    let mut result = text.to_owned();
    let mut flagged: Vec<_> = flagged
        .iter()
        .filter(|value| !value.is_empty())
        .copied()
        .collect();
    flagged.sort_by_key(|value| std::cmp::Reverse(value.len()));
    for value in flagged {
        result = result.replace(value, "[redacted]");
    }
    for (reason, pattern) in patterns() {
        if *reason == "private_key" && pattern.is_match(&result) {
            // The marker implies a multiline key; do not leave its body behind.
            return "[redacted private-key content]".into();
        }
        result = pattern.replace_all(&result, "[redacted]").into_owned();
    }
    result
}

/// log2(n) in unsigned Q32, using integer squaring (no floating point).
fn log2_q32(n: u64) -> u64 {
    let integer = 63 - n.leading_zeros();
    let mut x = (u128::from(n) << 32) >> integer;
    let mut fraction = 0u64;
    for bit in (0..32).rev() {
        x = (x * x) >> 32;
        if x >= (2u128 << 32) {
            x >>= 1;
            fraction |= 1u64 << bit;
        }
    }
    (u64::from(integer) << 32) | fraction
}

pub fn high_entropy(value: &str) -> bool {
    let mut counts = BTreeMap::<char, u64>::new();
    let mut classes = 0u8;
    let mut n = 0u64;
    for ch in value.chars() {
        if ch.is_whitespace() {
            return false;
        }
        n += 1;
        if n > defaults::SECRET_ENTROPY_MAX_CHARS {
            return false;
        }
        *counts.entry(ch).or_default() += 1;
        classes |= if ch.is_ascii_lowercase() {
            1
        } else if ch.is_ascii_uppercase() {
            2
        } else if ch.is_ascii_digit() {
            4
        } else {
            8
        };
    }
    if n < defaults::SECRET_ENTROPY_MIN_CHARS || classes.count_ones() < 3 {
        return false;
    }
    let weighted: u64 = counts.values().map(|count| count * log2_q32(*count)).sum();
    // Compare in millibits without rounding the catalog threshold to whole bits.
    u128::from(n * log2_q32(n) - weighted) * 1000
        >= u128::from(n) * (u128::from(defaults::SECRET_ENTROPY_MILLIBITS) << 32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_forms_report_only_reasons() {
        for (value, reason) in [
            (format!("AKIA{}", "A".repeat(16)), "aws_access_key"),
            (format!("ghp_{}", "x".repeat(36)), "github_token"),
            (format!("sk-{}", "x".repeat(20)), "api_key"),
            ("xoxb-0123456789".into(), "slack_token"),
            ("-----BEGIN RSA PRIVATE KEY-----".into(), "private_key"),
            ("eyJabc.def.ghi".into(), "jwt"),
            ("https://user:pass@example.com".into(), "url_credentials"),
        ] {
            assert_eq!(known_form(&value), Some(reason));
        }
        for value in [
            "AKIA123",
            "sk-short",
            "https://example.com/path",
            "secret://token",
            "eyJabc.def",
        ] {
            assert_eq!(known_form(value), None);
        }
    }

    #[test]
    fn entropy_has_integer_threshold_and_shape_guards() {
        assert_eq!(log2_q32(16), 4u64 << 32);
        assert!(high_entropy("aAbBcCdDeEfFgGhH0123456789!@#$"));
        assert!(!high_entropy("aaaaaaaaAAAAAAA0000000000"));
        assert!(!high_entropy("abcdefghijklmnopqrstuvwxyz"));
        assert!(!high_entropy("aAbBcCdDeEfFgGhH0123456789 !"));
        assert!(!high_entropy("aA012!"));
        assert!(!high_entropy(&"aA012!".repeat(50)));
        let alphabet = "aAbBcCdDeEfFgGhH0123456789!@#$";
        let token = |length| alphabet.chars().cycle().take(length).collect::<String>();
        assert!(!high_entropy(&token(19)));
        assert!(high_entropy(&token(20)));
        assert!(high_entropy(&token(256)));
        assert!(!high_entropy(&token(257)));
    }

    #[test]
    fn entropy_four_bit_boundary_is_inclusive_without_rounding() {
        // Sixteen equally probable symbols have exactly log2(16) = 4 bits
        // per character, without depending on a floating-point oracle.
        let alphabet = "abcdefghABCD012!";
        assert_eq!(alphabet.chars().count(), 16);
        let exact = alphabet.repeat(2);
        assert!(high_entropy(&exact));
        let mut lower = exact.clone();
        lower.pop();
        lower.push('a');
        // Counts 3 and 1 replace two counts of 2: strictly lower entropy.
        assert!(!high_entropy(&lower));
        let higher = format!("{exact}?");
        assert!(high_entropy(&higher));
    }

    #[test]
    fn every_known_form_prefix_and_length_boundary_is_discriminated() {
        for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"] {
            assert_eq!(known_form(&format!("{prefix}{}", "a".repeat(35))), None);
            assert_eq!(
                known_form(&format!("{prefix}{}", "a".repeat(36))),
                Some("github_token")
            );
        }
        for prefix in ["xoxa-", "xoxb-", "xoxp-", "xoxr-", "xoxs-"] {
            assert_eq!(known_form(&format!("{prefix}{}", "a".repeat(9))), None);
            assert_eq!(
                known_form(&format!("{prefix}{}", "a".repeat(10))),
                Some("slack_token")
            );
        }
        for (value, expected) in [
            (format!("AKIA{}", "A".repeat(15)), None),
            (format!("AKIA{}", "A".repeat(16)), Some("aws_access_key")),
            (format!("AKIA{}", "a".repeat(16)), None),
            (format!("sk-{}", "a".repeat(19)), None),
            (format!("sk-{}", "a".repeat(20)), Some("api_key")),
            ("eyJ.a.b".into(), Some("jwt")),
            ("eyJ.a".into(), None),
            ("abc.def.ghi".into(), None),
            ("eyJ.a$.b".into(), None),
            (
                "header\r\n-----BEGIN PRIVATE KEY-----\r\nbody".into(),
                Some("private_key"),
            ),
            ("-----BEGIN PUBLIC KEY-----".into(), None),
            ("-----BEGIN RSA\nPRIVATE KEY-----".into(), None),
            (
                "postgres://user:p%40ss@db/app".into(),
                Some("url_credentials"),
            ),
            ("https://user@example.com".into(), None),
        ] {
            assert_eq!(known_form(&value), expected, "{value:?}");
        }
    }
}
