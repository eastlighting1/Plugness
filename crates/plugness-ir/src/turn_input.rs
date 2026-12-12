//! Directive prefix assembly under RT-TRN-14/RT-INS-12. Explicit prepend wins
//! over E 5.1/5.2's conflicting user-then-directives wording. Not a TurnPlan,
//! Input Shield verdict, authenticated issuer, or full compaction re-injection.
use crate::{
    canonical::MAX_SAFE_INTEGER,
    live_control::{self, Controls, EffectiveControls},
};
use serde_json::json;
use std::collections::BTreeMap;

/// Conservative rendered UTF-8 limit: worst JSON escaping stays below the
/// 8 MiB wire frame limit with ample envelope room. No implicit truncation.
pub const MAX_INPUT_BYTES: usize = 1024 * 1024;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Operator,
    MainAgent,
    Plugness,
}
impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Self::Operator => "operator",
            Self::MainAgent => "main-agent",
            Self::Plugness => "plugness",
        }
    }
}
pub struct Directive<'a> {
    pub id: &'a str,
    pub text: &'a str,
    pub rev: u64,
    pub source: Source,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidRevision,
    InvalidDirective,
    DuplicateDirective,
    BoundExceeded,
}
/// No Debug: assembled input can contain user/operator secrets.
pub struct Rendered {
    input: String,
    prefix_len: usize,
    count: usize,
    revision: u64,
}
impl Rendered {
    pub fn input(&self) -> &str {
        &self.input
    }
    pub fn directives(&self) -> &str {
        &self.input[..self.prefix_len]
    }
    pub fn directive_count(&self) -> usize {
        self.count
    }
    pub fn captured_rev(&self) -> u64 {
        self.revision
    }
}
pub fn render(
    user_input: &str,
    captured_rev: u64,
    directives: &[Directive<'_>],
) -> Result<Rendered, Error> {
    if captured_rev > MAX_SAFE_INTEGER as u64 {
        return Err(Error::InvalidRevision);
    }
    if user_input.len() > MAX_INPUT_BYTES || directives.len() > live_control::MAX_DIRECTIVES {
        return Err(Error::BoundExceeded);
    }
    // Bound raw borrowed inputs before allocating validation JSON. Reuse the
    // existing canonical steer-N validator rather than inventing a second ID grammar.
    for directive in directives {
        if directive.id.len() > 22 || directive.text.len() > live_control::STEER_MAX_BYTES {
            return Err(Error::BoundExceeded);
        }
        if directive.rev > captured_rev {
            return Err(Error::InvalidRevision);
        }
    }
    let raw = directives
        .iter()
        .map(|d| json!({"id":d.id,"text":d.text,"rev":d.rev}))
        .collect::<Vec<_>>();
    Controls::decode(&BTreeMap::from([("control.steer".into(), json!(raw))])).map_err(|error| {
        match error {
            live_control::Error::DuplicateDirective => Error::DuplicateDirective,
            live_control::Error::BoundExceeded => Error::BoundExceeded,
            _ => Error::InvalidDirective,
        }
    })?;
    let mut ordered = directives.iter().collect::<Vec<_>>();
    ordered.sort_by(|a, b| a.id.as_bytes().cmp(b.id.as_bytes()));
    let mut input = String::new();
    for directive in ordered {
        // Attribute content is restricted by typed source and steer validation;
        // escaping it too keeps the renderer's attribute invariant explicit.
        append(&mut input, "<plugness-directive rev=\"")?;
        append(&mut input, &directive.rev.to_string())?;
        append(&mut input, "\" id=\"")?;
        escaped(&mut input, directive.id)?;
        append(&mut input, "\" source=\"")?;
        escaped(&mut input, directive.source.as_str())?;
        append(&mut input, "\">\n")?;
        escaped(&mut input, directive.text)?;
        append(&mut input, "\n</plugness-directive>\n")?;
    }
    let prefix_len = input.len();
    append(&mut input, user_input)?;
    Ok(Rendered {
        input,
        prefix_len,
        count: directives.len(),
        revision: captured_rev,
    })
}
/// Live control directives have operator source. This preserves data provenance
/// labels only; Controls itself is not proof of issuer authorization.
pub fn from_controls(
    user_input: &str,
    captured_rev: u64,
    controls: &EffectiveControls,
) -> Result<Rendered, Error> {
    if controls.steer.len() > live_control::MAX_DIRECTIVES {
        return Err(Error::BoundExceeded);
    }
    let directives = controls
        .steer
        .iter()
        .map(|d| Directive {
            id: &d.id,
            text: &d.text,
            rev: d.rev,
            source: Source::Operator,
        })
        .collect::<Vec<_>>();
    render(user_input, captured_rev, &directives)
}
fn append(output: &mut String, value: &str) -> Result<(), Error> {
    if output
        .len()
        .checked_add(value.len())
        .is_none_or(|n| n > MAX_INPUT_BYTES)
    {
        return Err(Error::BoundExceeded);
    }
    output.push_str(value);
    Ok(())
}
fn escaped(output: &mut String, text: &str) -> Result<(), Error> {
    for c in text.chars() {
        match c {
            '&' => append(output, "&amp;")?,
            '<' => append(output, "&lt;")?,
            '>' => append(output, "&gt;")?,
            '"' => append(output, "&quot;")?,
            '\'' => append(output, "&#39;")?,
            _ => {
                let mut bytes = [0; 4];
                append(output, c.encode_utf8(&mut bytes))?;
            }
        }
    }
    Ok(())
}
