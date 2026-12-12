//! Syntax-only Brief parser. It never executes expressions or resolves files.
//! Declaration/type checks and rendering are separate stages.

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Token<'a> {
    Text(&'a str),
    Variable(&'a str),
    If(&'a str),
    Each(&'a str),
    This,
    EndIf,
    EndEach,
}

pub(super) fn variable_name(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

pub(super) fn parse(source: &str) -> Result<Vec<Token<'_>>, ()> {
    let mut tokens = Vec::new();
    let mut stack = Vec::new();
    let mut remaining = source;
    while let Some(start) = remaining.find("{{") {
        if start > 0 && remaining.as_bytes()[start - 1] == b'\\' {
            tokens.push(Token::Text(&remaining[..start - 1]));
            tokens.push(Token::Text("{{"));
            remaining = &remaining[start + 2..];
            continue;
        }
        if start > 0 {
            tokens.push(Token::Text(&remaining[..start]));
        }
        remaining = &remaining[start + 2..];
        let end = remaining.find("}}").ok_or(())?;
        let raw = &remaining[..end];
        let expression = raw.trim_matches([' ', '\t']);
        let token = match expression {
            "/if" if raw == "/if" && stack.pop() == Some(false) => Token::EndIf,
            "/each" if raw == "/each" && stack.pop() == Some(true) => Token::EndEach,
            "this" if stack.contains(&true) => Token::This,
            "this" | "else" => return Err(()),
            _ if raw.starts_with("#if") => {
                let name = raw[3..].trim_matches([' ', '\t']);
                if !variable_name(name)
                    || name == "else"
                    || (name == "this" && !stack.contains(&true))
                {
                    return Err(());
                }
                stack.push(false);
                Token::If(name)
            }
            _ if raw.starts_with("#each") => {
                let name = raw[5..].trim_matches([' ', '\t']);
                if !variable_name(name)
                    || name == "else"
                    || (name == "this" && !stack.contains(&true))
                {
                    return Err(());
                }
                stack.push(true);
                Token::Each(name)
            }
            _ if variable_name(expression) => Token::Variable(expression),
            _ => return Err(()),
        };
        if stack.len() > 8 {
            return Err(());
        }
        tokens.push(token);
        remaining = &remaining[end + 2..];
    }
    if !stack.is_empty() {
        return Err(());
    }
    if !remaining.is_empty() {
        tokens.push(Token::Text(remaining));
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_blocks_and_preserves_literal_text() {
        assert_eq!(
            parse("목표 {{goal}} {{#each done_criteria}}{{#if goal}}{{this}}{{/if}}{{/each}}!"),
            Ok(vec![
                Token::Text("목표 "),
                Token::Variable("goal"),
                Token::Text(" "),
                Token::Each("done_criteria"),
                Token::If("goal"),
                Token::This,
                Token::EndIf,
                Token::EndEach,
                Token::Text("!")
            ])
        );
    }

    #[test]
    fn rejects_code_helpers_and_unbalanced_blocks() {
        for invalid in [
            "{{eval goal}}",
            "{{> partial}}",
            "{{goal.x}}",
            "{{{goal}}}",
            "{{this}}",
            "{{#if goal}}",
            "{{/if}}",
            "{{#if goal}}{{/each}}",
            "{{#each goal}}{{/if}}",
            "{{goal",
            "{{#if a == b}}",
        ] {
            assert!(parse(invalid).is_err(), "{invalid}");
        }
    }
}
