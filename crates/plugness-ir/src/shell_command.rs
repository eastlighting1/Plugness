//! B RS-POLICY-09/12 one-simple-command POSIX tokenization, without execution.
//! Unsupported syntax must remain unknown to argv rules; callers retain the
//! construct for audit and apply the unsupported-command decision floor.

pub const MAX_COMMAND_BYTES: usize = 65_536;
pub const MAX_TOKENS: usize = 4096;

/// Literal simple-command subset of PowerShell argument mode. Expansion,
/// expressions, script blocks and invocation operators are never evaluated.
pub fn parse_powershell(command: &str) -> Result<Vec<String>, Unsupported> {
    only(parse_windows(command, true, false)?)
}
/// Simple commands of a PowerShell line joined by `;`, `&&`, `||` or `|`.
pub fn parse_powershell_list(command: &str) -> Result<Vec<Vec<String>>, Unsupported> {
    parse_windows(command, true, true)
}

/// Literal cmd command line. Variable/delayed expansion, chaining and cmd
/// builtins with their own command grammars are deliberately unsupported.
pub fn parse_cmd(command: &str) -> Result<Vec<String>, Unsupported> {
    only(parse_windows(command, false, false)?)
}
fn only(mut commands: Vec<Vec<String>>) -> Result<Vec<String>, Unsupported> {
    commands.pop().ok_or_else(|| unsupported("empty_command"))
}
/// The operator that starts with `ch` joins two commands. `Ok(true)` when
/// another command has to follow it.
fn joins(
    ch: char,
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<bool, Unsupported> {
    match (ch, chars.peek()) {
        ('&', Some('&')) | ('|', Some('|')) => {
            chars.next();
            Ok(true)
        }
        ('&', _) => Err(unsupported("background")),
        ('|', Some('&')) => Err(unsupported("redirection")),
        ('|', _) => Ok(true),
        _ => Ok(false),
    }
}

fn parse_windows(
    command: &str,
    powershell: bool,
    list: bool,
) -> Result<Vec<Vec<String>>, Unsupported> {
    if command.len() > MAX_COMMAND_BYTES {
        return Err(unsupported("command_size"));
    }
    let mut chars = command.chars().peekable();
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    let mut started = false;
    let mut commands = Vec::new();
    // A quoted PowerShell command name is a string expression, not invocation.
    let mut expression = false;
    let mut open = false;
    while let Some(ch) = chars.next() {
        if ch.is_whitespace() && !ch.is_ascii() {
            return Err(unsupported("unicode_whitespace"));
        }
        if powershell && matches!(ch, '\u{2018}' | '\u{2019}' | '\u{201c}' | '\u{201d}') {
            return Err(unsupported("smart_quote"));
        }
        if ch.is_control() && ch != '\t' {
            return Err(unsupported("control_character"));
        }
        if !powershell && matches!(ch, '%' | '!' | '^') {
            return Err(unsupported("expansion"));
        }
        if let Some(q) = quote {
            if ch == q {
                if !powershell && (token.ends_with('\\') || chars.peek() == Some(&'"')) {
                    return Err(unsupported("ambiguous_native_quoting"));
                }
                if powershell && chars.peek() == Some(&q) {
                    chars.next();
                    token.push(q);
                } else {
                    if powershell && chars.peek().is_some_and(|c| !matches!(c, ' ' | '\t')) {
                        return Err(unsupported("quoted_argument_adjacency"));
                    }
                    quote = None;
                }
            } else if powershell && q == '"' && ch == '$' {
                return Err(unsupported("expansion"));
            } else if powershell && q == '"' && ch == '`' {
                let escaped = chars.next().ok_or_else(|| unsupported("trailing_escape"))?;
                token.push(match escaped {
                    '0' => return Err(unsupported("nul")),
                    'a' => '\x07',
                    'b' => '\x08',
                    'e' => '\x1b',
                    'f' => '\x0c',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'v' => '\x0b',
                    'u' => return Err(unsupported("unicode_escape")),
                    c if c.is_control() => return Err(unsupported("control_character")),
                    c => c,
                });
            } else {
                token.push(ch);
            }
            continue;
        }
        match ch {
            ' ' | '\t' => {
                if started {
                    push(&mut tokens, &mut token)?;
                    started = false;
                }
            }
            ';' | '&' | '|' if powershell && list => {
                open = joins(ch, &mut chars)?;
                if started {
                    push(&mut tokens, &mut token)?;
                    started = false;
                }
                commands.push(windows_command(std::mem::take(&mut tokens), true, expression)?);
                expression = false;
            }
            '"' => {
                expression |= !started && tokens.is_empty();
                if !powershell && token.ends_with('\\') {
                    return Err(unsupported("ambiguous_native_quoting"));
                }
                quote = Some(ch);
                started = true;
            }
            '\'' if powershell => {
                expression |= !started && tokens.is_empty();
                quote = Some(ch);
                started = true;
            }
            '$' | '@' if powershell => return Err(unsupported("expansion")),
            '#' if powershell => return Err(unsupported("comment")),
            ',' | '{' | '}' if powershell => return Err(unsupported("expression")),
            ';' if powershell => return Err(unsupported("command_list")),
            '&' | '|' => return Err(unsupported("command_list")),
            '<' | '>' => return Err(unsupported("redirection")),
            '(' | ')' => return Err(unsupported("expression")),
            '`' if powershell => {
                // Outside quotes PowerShell escape/control semantics are complex;
                // admit escaped punctuation only, never guess an escape sequence.
                let next = chars.next().ok_or_else(|| unsupported("trailing_escape"))?;
                if next.is_alphanumeric() || next.is_control() {
                    return Err(unsupported("escape_sequence"));
                }
                token.push(next);
                started = true;
            }
            '^' if !powershell => return Err(unsupported("cmd_escape")),
            _ => {
                token.push(ch);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return Err(unsupported("unbalanced_quote"));
    }
    if started {
        push(&mut tokens, &mut token)?;
    }
    if !tokens.is_empty() || commands.is_empty() || open {
        commands.push(windows_command(tokens, powershell, expression)?);
    }
    Ok(commands)
}
fn windows_command(
    tokens: Vec<String>,
    powershell: bool,
    expression: bool,
) -> Result<Vec<String>, Unsupported> {
    let first = tokens.first().ok_or_else(|| unsupported("empty_command"))?;
    if first.is_empty() {
        return Err(unsupported("empty_executable"));
    }
    let lower = first.to_ascii_lowercase();
    let forbidden = if powershell {
        [
            "if", "else", "elseif", "foreach", "for", "while", "do", "switch", "function",
            "filter", "class", "try", "catch", "trap", "return", "throw", "exit", ".", "&", "--%",
        ]
        .contains(&lower.as_str())
    } else {
        [
            "if", "for", "call", "start", "cmd", "cmd.exe", "set", "setlocal", "endlocal", "goto",
            "exit", "rem",
        ]
        .contains(&lower.as_str())
    };
    if forbidden || (powershell && (first.starts_with('-') || tokens.iter().any(|t| t == "--%"))) {
        return Err(unsupported("shell_keyword"));
    }
    if powershell && expression {
        return Err(unsupported("command_expression"));
    }
    Ok(tokens)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported {
    /// Static category only: never includes command text or secret values.
    pub construct: &'static str,
}
fn unsupported(construct: &'static str) -> Unsupported {
    Unsupported { construct }
}

#[derive(Clone, Copy)]
enum Quote {
    None,
    Single,
    Double,
}

/// Parse exactly one simple POSIX command. This is not a PowerShell/cmd parser.
/// Quotes are removed and escapes interpreted without any expansion or PATH
/// lookup. A trailing backslash, unbalanced quote or unsupported syntax fails
/// the entire command; no successfully parsed prefix is returned.
pub fn parse(command: &str) -> Result<Vec<String>, Unsupported> {
    only(parse_posix(command, false)?)
}
/// Every simple command of a line joined by `;`, `&&`, `||`, `|` or a line
/// break. One unsupported part makes the whole line unsupported.
pub fn parse_list(command: &str) -> Result<Vec<Vec<String>>, Unsupported> {
    parse_posix(command, true)
}
fn parse_posix(command: &str, list: bool) -> Result<Vec<Vec<String>>, Unsupported> {
    if command.len() > MAX_COMMAND_BYTES {
        return Err(unsupported("command_size"));
    }
    if command.contains('\0') {
        return Err(unsupported("nul"));
    }
    let mut chars = command.chars().peekable();
    let mut tokens = Vec::new();
    let mut commands = Vec::new();
    let mut open = false;
    let mut token = String::new();
    let mut started = false;
    let mut quote = Quote::None;
    while let Some(ch) = chars.next() {
        match quote {
            Quote::Single => {
                if ch == '\'' {
                    quote = Quote::None;
                } else {
                    token.push(ch);
                }
            }
            Quote::Double => match ch {
                '"' => quote = Quote::None,
                '$' => return Err(unsupported("expansion")),
                '`' => return Err(unsupported("command_substitution")),
                '\\' => match chars.next() {
                    Some('\n') => (),
                    Some(next @ ('$' | '`' | '"' | '\\')) => token.push(next),
                    Some(next) => {
                        token.push('\\');
                        token.push(next);
                    }
                    None => return Err(unsupported("trailing_escape")),
                },
                _ => token.push(ch),
            },
            Quote::None => match ch {
                ' ' | '\t' => {
                    if started {
                        push(&mut tokens, &mut token)?;
                        started = false;
                    }
                }
                '\'' => {
                    quote = Quote::Single;
                    started = true;
                }
                '"' => {
                    quote = Quote::Double;
                    started = true;
                }
                '\\' => match chars.next() {
                    Some('\n') => (),
                    Some(next) => {
                        token.push(next);
                        started = true;
                    }
                    None => return Err(unsupported("trailing_escape")),
                },
                ';' | '&' | '|' | '\n' if list => {
                    let joined = joins(ch, &mut chars)?;
                    if started {
                        push(&mut tokens, &mut token)?;
                        started = false;
                    }
                    if ch == '\n' && tokens.is_empty() {
                        continue;
                    }
                    open = joined;
                    commands.push(posix_command(std::mem::take(&mut tokens))?);
                }
                '$' => return Err(unsupported("expansion")),
                '`' => return Err(unsupported("command_substitution")),
                ';' | '&' | '|' | '\n' => return Err(unsupported("command_list")),
                '<' | '>' => return Err(unsupported("redirection")),
                '(' | ')' => return Err(unsupported("subshell")),
                '{' | '}' => return Err(unsupported("brace_expansion")),
                '*' | '?' | '[' => return Err(unsupported("pathname_expansion")),
                '~' if !started || token.ends_with('=') || token.ends_with(':') => {
                    return Err(unsupported("tilde_expansion"));
                }
                '#' if !started => return Err(unsupported("comment")),
                '!' => return Err(unsupported("history_or_negation")),
                ch if ch.is_control() => return Err(unsupported("control_character")),
                _ => {
                    token.push(ch);
                    started = true;
                }
            },
        }
    }
    if !matches!(quote, Quote::None) {
        return Err(unsupported("unbalanced_quote"));
    }
    if started {
        push(&mut tokens, &mut token)?;
    }
    if !tokens.is_empty() || commands.is_empty() || open {
        commands.push(posix_command(tokens)?);
    }
    Ok(commands)
}
fn posix_command(tokens: Vec<String>) -> Result<Vec<String>, Unsupported> {
    let first = tokens.first().ok_or_else(|| unsupported("empty_command"))?;
    if matches!(
        first.as_str(),
        "if" | "then"
            | "elif"
            | "else"
            | "fi"
            | "for"
            | "while"
            | "until"
            | "do"
            | "done"
            | "case"
            | "esac"
            | "in"
            | "function"
            | "select"
            | "time"
            | "coproc"
            | "[["
            | "]]"
            | "!"
    ) {
        return Err(unsupported("shell_keyword"));
    }
    if first.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name.bytes().enumerate().all(|(index, byte)| {
                byte == b'_' || byte.is_ascii_alphabetic() || (index > 0 && byte.is_ascii_digit())
            })
    }) {
        return Err(unsupported("assignment"));
    }
    Ok(tokens)
}
fn push(tokens: &mut Vec<String>, token: &mut String) -> Result<(), Unsupported> {
    if tokens.len() == MAX_TOKENS {
        return Err(unsupported("token_limit"));
    }
    tokens.push(std::mem::take(token));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn joined_commands_are_separate_and_one_unsupported_part_fails_all() {
        for parse in [parse_list, parse_powershell_list] {
            assert_eq!(
                parse("git add 'a;b' && git status|cat ; ls || pwd").unwrap(),
                [
                    vec!["git", "add", "a;b"],
                    vec!["git", "status"],
                    vec!["cat"],
                    vec!["ls"],
                    vec!["pwd"]
                ]
            );
            assert_eq!(parse("git status;").unwrap(), [["git", "status"]]);
            for command in [
                "", ";", "a ;; b", "a &&", "a |", "&& a", "a & b", "a &", "a |& b", "a && $(b)",
                "a; if b", "a > b; c",
            ] {
                assert!(parse(command).is_err(), "{command}");
            }
        }
        assert_eq!(parse_list("a\n\nb &&\nc\n").unwrap(), [["a"], ["b"], ["c"]]);
        assert!(parse_list("a; X=1 b").is_err());
        assert!(parse_powershell_list("a; 'b' c").is_err());
        assert!(parse_powershell_list("a 'x'; b").is_err());
    }
    #[test]
    fn windows_shells_preserve_literals_and_reject_evaluation() {
        assert!(parse_cmd(r#""" arg"#).is_err());
        for whitespace in ['\u{a0}', '\u{2003}', '\u{2028}', '\u{2029}'] {
            assert!(parse_powershell(&format!("tool{whitespace}arg")).is_err());
            assert!(parse_cmd(&format!("tool{whitespace}arg")).is_err());
        }

        for command in [
            r#"tool "a"b"#,
            "tool 'a'b",
            r#"tool ""x"#,
            "tool \u{201c}two words\u{201d}",
            "tool \u{2018}a\u{2019}",
        ] {
            assert!(parse_powershell(command).is_err(), "{command}");
        }
        assert_eq!(
            parse_powershell("git commit -m 'it''s safe' \"a`\"b\"").unwrap(),
            ["git", "commit", "-m", "it's safe", "a\"b"]
        );
        assert_eq!(
            parse_powershell(r"tool C:\work\a 'literal $HOME'").unwrap(),
            ["tool", r"C:\work\a", "literal $HOME"]
        );
        assert_eq!(
            parse_cmd(r#"tool "C:\work dir\a" "a&b""#).unwrap(),
            ["tool", r"C:\work dir\a", "a&b"]
        );
        for input in [
            "tool $x",
            "tool $(whoami)",
            "tool @args",
            "tool | other",
            "tool; other",
            "tool > out",
            "& tool",
            "tool --% x",
            "'tool' arg",
            "tool `nother",
            "tool \"unterminated",
        ] {
            assert!(parse_powershell(input).is_err(), "{input}");
        }
        for input in [
            "tool %PATH%",
            "tool !x!",
            "tool && other",
            "tool | other",
            "tool > out",
            "call tool",
            "cmd /c tool",
            "tool ^",
            "tool\nother",
        ] {
            assert!(parse_cmd(input).is_err(), "{input}");
        }
        assert!(parse_powershell(&"x".repeat(MAX_COMMAND_BYTES + 1)).is_err());
        assert!(parse_cmd(&"x ".repeat(MAX_TOKENS + 1)).is_err());
    }
    #[test]
    fn quotes_fragments_empty_words_and_literal_operators_are_preserved() {
        assert_eq!(parse("git  \tsta\"tus\"").unwrap(), ["git", "status"]);
        assert_eq!(
            parse("cmd '' \"\" a'b'\"c\" 'x y'").unwrap(),
            ["cmd", "", "", "abc", "x y"]
        );
        assert_eq!(
            parse(r#"cmd '$HOME;*?{}' "literal | > *" a\ b \$HOME \;"#).unwrap(),
            ["cmd", "$HOME;*?{}", "literal | > *", "a b", "$HOME", ";"]
        );
        assert_eq!(parse("cmd 'multi\nline'").unwrap(), ["cmd", "multi\nline"]);
        assert_eq!(parse("/usr/bin/git status").unwrap()[0], "/usr/bin/git");
    }
    #[test]
    fn posix_double_quote_escape_rules_and_line_continuations() {
        assert_eq!(
            parse(r#"cmd "a\qb\$c\`d\"e\\f""#).unwrap(),
            ["cmd", "a\\qb$c`d\"e\\f"]
        );
        assert_eq!(parse("gi\\\nt status").unwrap(), ["git", "status"]);
        assert_eq!(parse("git \\\nstatus").unwrap(), ["git", "status"]);
        assert_eq!(parse("cmd \"a\\\nb\"").unwrap(), ["cmd", "ab"]);
        assert_eq!(
            parse("cmd abc#def foo~bar").unwrap(),
            ["cmd", "abc#def", "foo~bar"]
        );
    }
    #[test]
    fn unsupported_syntax_never_returns_a_partial_command() {
        for command in [
            "",
            " \t",
            "git status; rm x",
            "git status && rm x",
            "a || b",
            "a | b",
            "a &",
            "a\nb",
            "cmd $X",
            "cmd ${X}",
            "cmd $(id)",
            "cmd $((1+1))",
            "cmd `id`",
            "cmd \"$X\"",
            "cmd \"`id`\"",
            "cmd <(cat x)",
            "cmd >x",
            "cmd <<EOF",
            "(cmd)",
            "cmd {a,b}",
            "cmd *.rs",
            "cmd ?",
            "cmd [a]",
            "cmd ~",
            "export HOME=~",
            "export PATH=x:~",
            "cmd #comment",
            "! cmd",
            "if true",
            "VAR=x cmd",
            "_A1=x cmd",
            "cmd 'unfinished",
            "cmd \"unfinished",
            "cmd \\",
            "cmd\0secret",
            "cmd\rnext",
        ] {
            assert!(
                parse(command).is_err(),
                "unexpected parsed syntax: {command:?}"
            );
        }
        // Error contents cannot disclose input or secret-bearing fragments.
        assert_eq!(
            parse("cmd $TOP_SECRET").unwrap_err(),
            Unsupported {
                construct: "expansion"
            }
        );
    }
    #[test]
    fn resource_limits_are_explicit_and_exact() {
        assert!(parse(&"x".repeat(MAX_COMMAND_BYTES)).is_ok());
        assert_eq!(
            parse(&"x".repeat(MAX_COMMAND_BYTES + 1))
                .unwrap_err()
                .construct,
            "command_size"
        );
        assert_eq!(
            parse(&vec!["x"; MAX_TOKENS].join(" ")).unwrap().len(),
            MAX_TOKENS
        );
        assert_eq!(
            parse(&vec!["x"; MAX_TOKENS + 1].join(" "))
                .unwrap_err()
                .construct,
            "token_limit"
        );
    }
}
