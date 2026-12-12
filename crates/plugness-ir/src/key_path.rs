//! IR-17 origin paths. Selectors retain their text: the resource schema decides
//! whether a selector denotes a list index or a canonical set value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Key(String),
    Selector(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidPath;

/// Render canonical IR-17 escaping, rejecting sequences not rooted in a map key.
pub fn render(segments: &[Segment]) -> Result<String, InvalidPath> {
    if !matches!(segments.first(), Some(Segment::Key(_))) {
        return Err(InvalidPath);
    }
    let mut result = String::new();
    for segment in segments {
        match segment {
            Segment::Key(key) => {
                if key.is_empty() || key.contains('\0') {
                    return Err(InvalidPath);
                }
                if !result.is_empty() {
                    result.push('.');
                }
                for c in key.chars() {
                    if matches!(c, '.' | '[' | ']' | '\\') {
                        result.push('\\');
                    }
                    result.push(c);
                }
            }
            Segment::Selector(value) => {
                if value.is_empty() || value.contains('\0') {
                    return Err(InvalidPath);
                }
                result.push('[');
                if value
                    .chars()
                    .any(|c| matches!(c, ']' | '\\' | '"') || c.is_whitespace() || c.is_control())
                {
                    result.push_str(&serde_json::to_string(value).map_err(|_| InvalidPath)?);
                } else {
                    result.push_str(value);
                }
                result.push(']');
            }
        }
    }
    Ok(result)
}

pub fn parse(source: &str) -> Result<Vec<Segment>, InvalidPath> {
    let mut chars = source.char_indices().peekable();
    let mut segments = Vec::new();
    loop {
        let mut key = String::new();
        while let Some(&(_, c)) = chars.peek() {
            match c {
                '.' | '[' => break,
                ']' => return Err(InvalidPath),
                '\\' => {
                    chars.next();
                    let (_, escaped) = chars.next().ok_or(InvalidPath)?;
                    if !matches!(escaped, '.' | '[' | ']' | '\\') {
                        return Err(InvalidPath);
                    }
                    key.push(escaped);
                }
                '\0' => return Err(InvalidPath),
                _ => {
                    chars.next();
                    key.push(c);
                }
            }
        }
        if key.is_empty() {
            return Err(InvalidPath);
        }
        segments.push(Segment::Key(key));
        while chars.peek().is_some_and(|(_, c)| *c == '[') {
            chars.next();
            let (start, first) = *chars.peek().ok_or(InvalidPath)?;
            let selector;
            if first == '"' {
                chars.next();
                let mut escaped = false;
                let end = loop {
                    let (index, c) = chars.next().ok_or(InvalidPath)?;
                    if escaped {
                        escaped = false;
                        continue;
                    }
                    if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        break index + 1;
                    }
                };
                selector =
                    serde_json::from_str::<String>(&source[start..end]).map_err(|_| InvalidPath)?;
                if chars.next().map(|(_, c)| c) != Some(']') {
                    return Err(InvalidPath);
                }
                if !selector
                    .chars()
                    .any(|c| matches!(c, ']' | '\\' | '"') || c.is_whitespace() || c.is_control())
                {
                    return Err(InvalidPath);
                }
            } else {
                let mut bare = String::new();
                loop {
                    let (_, c) = chars.next().ok_or(InvalidPath)?;
                    if c == ']' {
                        break;
                    }
                    if matches!(c, '\\' | '"') || c.is_whitespace() || c.is_control() {
                        return Err(InvalidPath);
                    }
                    bare.push(c);
                }
                if bare.is_empty() {
                    return Err(InvalidPath);
                }
                selector = bare;
            }
            if selector.contains('\0') {
                return Err(InvalidPath);
            }
            segments.push(Segment::Selector(selector));
        }
        match chars.next() {
            None => return Ok(segments),
            Some((_, '.')) => (),
            _ => return Err(InvalidPath),
        }
    }
}

pub fn is_ancestor(ancestor: &[Segment], descendant: &[Segment]) -> bool {
    descendant.starts_with(ancestor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_paths_round_trip_unicode_and_escaped_values() {
        for key in ["plain", "model.v1", "a[b]", "a\\b", "한글"] {
            for value in ["Read", "my tool", "a]b", "a\\b", "a\"b", "한글", "a\nb"] {
                let segments = vec![
                    Segment::Key("spec".into()),
                    Segment::Key(key.into()),
                    Segment::Selector(value.into()),
                ];
                let encoded = render(&segments).unwrap();
                assert_eq!(parse(&encoded).unwrap(), segments);
                assert_eq!(render(&parse(&encoded).unwrap()).unwrap(), encoded);
            }
        }
        assert!(render(&[]).is_err());
        assert!(render(&[Segment::Selector("x".into())]).is_err());
    }
    #[test]
    fn decodes_escaped_map_keys_and_json_set_values() {
        assert_eq!(
            parse(r#"spec.options.model\.v1["my tool"].path"#).unwrap(),
            vec![
                Segment::Key("spec".into()),
                Segment::Key("options".into()),
                Segment::Key("model.v1".into()),
                Segment::Selector("my tool".into()),
                Segment::Key("path".into())
            ]
        );
        assert!(is_ancestor(
            &parse("spec.tools").unwrap(),
            &parse("spec.tools[Read]").unwrap()
        ));
        assert!(!is_ancestor(
            &parse("spec.tool").unwrap(),
            &parse("spec.tools[Read]").unwrap()
        ));
        assert!(parse("spec.commands[0].run[1]").is_ok());
    }
    #[test]
    fn malformed_and_noncanonical_paths_are_rejected() {
        for value in [
            "",
            "spec.",
            "spec..x",
            "spec[x",
            "spec[]",
            "spec[x]tail",
            "spec.x]",
            r"spec.a\q",
            "spec[my tool]",
            "spec[\"Read\"]",
            "spec[\"bad\\q\"]",
        ] {
            assert!(parse(value).is_err(), "{value}");
        }
    }
}
