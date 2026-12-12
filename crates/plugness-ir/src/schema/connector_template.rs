//! Parse declarative Connector placeholders without interpolating agent input.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Part<'a> {
    Literal(&'a str),
    Parameter(&'a str),
}

pub(super) fn parse(source: &str) -> Result<Vec<Part<'_>>, ()> {
    let mut parts = Vec::new();
    let mut start = 0;
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !matches!(bytes[i], b'{' | b'}') {
            i += 1;
            continue;
        }
        if i > start {
            parts.push(Part::Literal(&source[start..i]));
        }
        if bytes.get(i + 1) == Some(&bytes[i]) {
            parts.push(Part::Literal(&source[i..i + 1]));
            i += 2;
        } else if bytes[i] == b'{' {
            let end = source[i + 1..].find('}').ok_or(())? + i + 1;
            let name = &source[i + 1..end];
            // Names are input.properties keys, not Brief VarName identifiers.
            // Membership is checked with the tool schema by the caller.
            if name.is_empty() || name.contains(['{', '\0']) {
                return Err(());
            }
            parts.push(Part::Parameter(name));
            i = end + 1;
        } else {
            return Err(());
        }
        start = i;
    }
    if start < source.len() {
        parts.push(Part::Literal(&source[start..]));
    }
    Ok(parts)
}

/// A whole-value template permits either a literal or exactly one placeholder.
pub(super) fn whole_value(source: &str) -> bool {
    parse(source).is_ok_and(|parts| {
        !parts.iter().any(|p| matches!(p, Part::Parameter(_)))
            || matches!(parts.as_slice(), [Part::Parameter(_)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn braces_are_literal_or_named_parameters() {
        assert_eq!(
            parse("한글/{{literal}}/{name}"),
            Ok(vec![
                Part::Literal("한글/"),
                Part::Literal("{"),
                Part::Literal("literal"),
                Part::Literal("}"),
                Part::Literal("/"),
                Part::Parameter("name")
            ])
        );
        assert_eq!(parse("{a.b}"), Ok(vec![Part::Parameter("a.b")]));
        for source in ["{", "}", "{}", "{name", "{a{b}"] {
            assert!(parse(source).is_err(), "{source}");
        }
    }

    #[test]
    fn whole_value_forbids_partial_or_multiple_substitutions() {
        for source in ["literal", "{name}", "{{name}}", "", "한글"] {
            assert!(whole_value(source));
        }
        for source in ["prefix-{name}", "{name}-suffix", "{a}{b}", "{a}/"] {
            assert!(!whole_value(source));
        }
    }
}
