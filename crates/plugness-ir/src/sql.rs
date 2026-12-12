//! Lexical inspection of declarative SQLite statements; never executes SQL.
//! This does not prove SQL validity or read-only behavior (WITH may write).

#[derive(Debug, PartialEq, Eq)]
pub struct Inspection<'a> {
    pub first_keyword: Option<&'a str>,
    pub parameters: Vec<&'a str>,
    pub statements: usize,
    pub unsupported_binding: bool,
    /// Binding failures not owned by CHK-6007's interpolation-marker rule.
    /// Keep these at schema stage even when a separate free-SQL hazard exists.
    pub schema_binding_error: bool,
    pub brace_template: bool,
    /// CHK-6007(b-e), independent of general binding syntax validation.
    pub free_argument_reasons: Vec<&'static str>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    UnterminatedQuote,
    UnterminatedComment,
    Nul,
}

pub fn inspect(source: &str) -> Result<Inspection<'_>, Error> {
    if source.contains('\0') {
        return Err(Error::Nul);
    }
    let b = source.as_bytes();
    let mut i = 0;
    let mut active = false;
    let mut first_token = true;
    let mut previous_word = None::<&str>;
    let mut fixed_text = false;
    let mut terminated = false;
    let mut result = Inspection {
        first_keyword: None,
        parameters: Vec::new(),
        statements: 0,
        unsupported_binding: false,
        schema_binding_error: false,
        brace_template: false,
        free_argument_reasons: Vec::new(),
    };
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"--") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b[i..].starts_with(b"/*") {
            i += 2;
            let Some(end) = source[i..].find("*/") else {
                return Err(Error::UnterminatedComment);
            };
            i += end + 2;
            continue;
        }
        if b[i] == b';' {
            if terminated {
                result.free_argument_reasons.push("text_after_semicolon");
            }
            terminated = true;
            fixed_text = true;
            previous_word = None;
            if active {
                result.statements += 1;
                active = false;
            }
            i += 1;
            continue;
        }
        active = true;
        if terminated {
            result.free_argument_reasons.push("text_after_semicolon");
        }
        if matches!(b[i], b'\'' | b'"' | b'`' | b'[') {
            fixed_text = true;
            previous_word = None;
            let close = if b[i] == b'[' { b']' } else { b[i] };
            let brackets = b[i] == b'[';
            i += 1;
            loop {
                if i == b.len() {
                    return Err(Error::UnterminatedQuote);
                }
                if b[i] == close {
                    i += 1;
                    if !brackets && b.get(i) == Some(&close) {
                        i += 1;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
        } else if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            if first_token {
                result.first_keyword = Some(&source[start..i]);
            }
            previous_word = Some(&source[start..i]);
            fixed_text = true;
        } else if b[i] == b':' {
            i += 1;
            let start = i;
            // SQLite named parameters use identifier characters, including
            // non-ASCII UTF-8 and '$'. Never bind an ASCII prefix of :café as
            // :caf: it would differ from the name SQLite actually prepares.
            while i < b.len()
                && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'_' | b'$') || b[i] >= 0x80)
            {
                i += 1;
            }
            // SQLite also accepts Tcl-style namespaces/array suffixes. This
            // lexical subset cannot bind those faithfully yet; fail explicitly
            // instead of splitting one parameter into different names.
            if b.get(i) == Some(&b'(') || b[i..].starts_with(b"::") {
                result.unsupported_binding = true;
                result.schema_binding_error = true;
            }
            if i > start {
                result.parameters.push(&source[start..i]);
                if previous_word.is_some_and(|word| {
                    ["FROM", "JOIN", "INTO", "UPDATE", "TABLE"]
                        .iter()
                        .any(|keyword| word.eq_ignore_ascii_case(keyword))
                }) {
                    result.free_argument_reasons.push("parameter_as_identifier");
                }
            } else {
                result.unsupported_binding = true;
                result.schema_binding_error = true;
                fixed_text = true;
            }
            previous_word = None;
        } else {
            if [b"{{".as_slice(), b"}}", b"${", b"%s", b"%(", b"?"]
                .iter()
                .any(|marker| b[i..].starts_with(marker))
            {
                result.free_argument_reasons.push("interpolation_marker");
            }
            fixed_text = true;
            previous_word = None;
            result.unsupported_binding |=
                matches!(b[i], b'?' | b'$' | b'@') || b[i..].starts_with(b"%s");
            result.schema_binding_error |=
                b[i] == b'@' || (b[i] == b'$' && !b[i..].starts_with(b"${"));
            result.brace_template |= matches!(b[i], b'{' | b'}');
            i += 1;
        }
        first_token = false;
    }
    if active {
        result.statements += 1;
    }
    if !fixed_text {
        result.free_argument_reasons.push("no_fixed_statement");
    }
    result.free_argument_reasons.sort_unstable();
    result.free_argument_reasons.dedup();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_sql_argument_conditions_have_distinct_reasons() {
        for (source, reason) in [
            ("SELECT {{value}}", "interpolation_marker"),
            ("SELECT }}", "interpolation_marker"),
            ("SELECT ${value}", "interpolation_marker"),
            ("SELECT %s", "interpolation_marker"),
            ("SELECT %(value)", "interpolation_marker"),
            ("SELECT ?", "interpolation_marker"),
            (" :query \n :other", "no_fixed_statement"),
            ("SELECT * FROM /* gap */ :table", "parameter_as_identifier"),
            ("SELECT 1; SELECT 2", "text_after_semicolon"),
        ] {
            assert!(
                inspect(source)
                    .unwrap()
                    .free_argument_reasons
                    .contains(&reason),
                "{source}"
            );
        }
        for keyword in ["FROM", "join", "INTO", "Update", "TABLE"] {
            assert!(
                inspect(&format!("{keyword} :name"))
                    .unwrap()
                    .free_argument_reasons
                    .contains(&"parameter_as_identifier")
            );
        }
        for source in [
            "SELECT '${x} {{ }} %s %( ?' FROM fixed WHERE id=:id;",
            "SELECT :value FROM fixed; -- trailing comment",
            "SELECT :value /* FROM :table; ? */",
            "SELECT * FROM fixed WHERE id=:id",
        ] {
            assert!(
                inspect(source).unwrap().free_argument_reasons.is_empty(),
                "{source}"
            );
        }
    }

    #[test]
    fn skips_comments_and_quoted_content() {
        let result = inspect("/* :ignored ; */ select ':fake;?', \"quoted;\", [x;], `y;` FROM t WHERE id=:id; -- ; :ignored").unwrap();
        assert_eq!(result.first_keyword, Some("select"));
        assert_eq!(result.parameters, ["id"]);
        assert_eq!(result.statements, 1);
        assert!(!result.unsupported_binding);
        assert!(!result.brace_template);
        assert_eq!(inspect("SELECT 'it''s;ok'").unwrap().statements, 1);
    }

    #[test]
    fn identifies_statement_and_binding_hazards() {
        assert_eq!(inspect("SELECT 1; DROP TABLE x;").unwrap().statements, 2);
        assert_eq!(inspect("-- empty\n/* empty */").unwrap().statements, 0);
        assert_eq!(inspect(":id").unwrap().first_keyword, None);
        for source in ["SELECT ?", "SELECT $id", "SELECT @id", "SELECT %s"] {
            assert!(inspect(source).unwrap().unsupported_binding);
        }
        assert!(inspect("SELECT {id}").unwrap().brace_template);
        assert!(!inspect("SELECT '{id}'").unwrap().brace_template);
        assert_eq!(inspect("SELECT 'bad"), Err(Error::UnterminatedQuote));
        assert_eq!(inspect("SELECT 1 /* bad"), Err(Error::UnterminatedComment));
    }

    #[test]
    fn unicode_and_dollar_names_are_not_truncated_or_reinterpreted() {
        assert_eq!(
            inspect("SELECT :café, :имя, :a$b, :1, :😀")
                .unwrap()
                .parameters,
            ["café", "имя", "a$b", "1", "😀"]
        );
        assert!(!inspect("SELECT :a$b").unwrap().unsupported_binding);
        for source in ["SELECT :name::suffix", "SELECT :name(array)"] {
            assert!(inspect(source).unwrap().unsupported_binding);
        }
        for source in [
            "SELECT 'one'';two';",
            "SELECT \"a;\"\"b\";",
            "SELECT [a;b];",
            "SELECT `a;``b`;",
            "WITH x AS (SELECT 1) SELECT * FROM x;",
        ] {
            let inspected = inspect(source).unwrap();
            assert_eq!(inspected.statements, 1);
            assert!(inspected.free_argument_reasons.is_empty());
        }
    }
}
