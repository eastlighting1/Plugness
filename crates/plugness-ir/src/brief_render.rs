//! D1 section 7 reference renderer: no file access, includes, or executable expressions.
use crate::brief_template::{Node, parse};
use serde_json::{Map, Value};
use std::borrow::Cow;

pub const MAX_RENDER_BYTES: usize = 8192;
const MAX_STEPS: usize = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderError {
    pub code: &'static str,
    pub key_path: String,
    pub detail: String,
}

fn error(code: &'static str, key: &str, detail: &str) -> RenderError {
    RenderError {
        code,
        key_path: key.into(),
        detail: detail.into(),
    }
}
/// The Brief rule. A ticket number such as `T-88213` is a task, not a resource name.
pub fn valid_task_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Render an already declared template using explicit required/optional names.
/// All required values are checked even if their variable is never evaluated.
/// Output is UTF-8 with LF line endings and exactly one terminal LF, at most 8192 bytes.
pub fn render(
    source: &str,
    required: &[&str],
    optional: &[&str],
    values: &Map<String, Value>,
) -> Result<String, RenderError> {
    let template = parse(source).map_err(|e| {
        error(
            "PLG-3107",
            "spec.template",
            &format!("{} at {}:{}", e.detail, e.line, e.column),
        )
    })?;
    for name in required {
        if !values.contains_key(*name) {
            return Err(error(
                "PLG-3105",
                name,
                "required key is missing in Brief.spec.values",
            ));
        }
    }
    for (name, value) in values {
        if !supported(value) {
            return Err(error(
                "PLG-3106",
                name,
                "expected string, integer, boolean, or list of strings",
            ));
        }
    }
    let mut state = State {
        values,
        optional,
        output: String::new(),
        newlines: 0,
        previous_cr: false,
        steps: 0,
    };
    state.nodes(&template.nodes, None)?;
    state.output.push('\n');
    Ok(state.output)
}

fn supported(value: &Value) -> bool {
    match value {
        Value::String(_) | Value::Bool(_) => true,
        Value::Number(n) => n.is_i64() || n.is_u64(),
        Value::Array(a) => a.iter().all(Value::is_string),
        _ => false,
    }
}

struct State<'a> {
    values: &'a Map<String, Value>,
    optional: &'a [&'a str],
    output: String,
    newlines: usize,
    previous_cr: bool,
    steps: usize,
}

impl<'a> State<'a> {
    fn tick(&mut self) -> Result<(), RenderError> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return Err(error(
                "PLG-8407",
                "spec.template",
                "reference rendering work limit exceeded",
            ));
        }
        Ok(())
    }

    // Delay line feeds so arbitrary trailing newlines do not consume the canonical limit.
    fn write(&mut self, text: &str) -> Result<(), RenderError> {
        for c in text.chars() {
            self.tick()?;
            if c == '\n' && self.previous_cr {
                self.previous_cr = false;
                continue;
            }
            self.previous_cr = c == '\r';
            if c == '\n' || c == '\r' {
                self.newlines += 1;
                continue;
            }
            if self
                .output
                .len()
                .saturating_add(self.newlines)
                .saturating_add(c.len_utf8())
                >= MAX_RENDER_BYTES
            {
                return Err(error(
                    "PLG-8407",
                    "spec.template",
                    "rendered Brief exceeds 8192 bytes",
                ));
            }
            self.output.extend(std::iter::repeat_n('\n', self.newlines));
            self.newlines = 0;
            self.output.push(c);
        }
        Ok(())
    }

    fn lookup(
        &self,
        name: &str,
        this: Option<&str>,
    ) -> Result<Option<Cow<'a, Value>>, RenderError> {
        if name == "this" {
            return this
                .map(|s| Some(Cow::Owned(Value::String(s.into()))))
                .ok_or_else(|| error("PLG-3107", name, "this outside each"));
        }
        match self.values.get(name) {
            Some(value) => Ok(Some(Cow::Borrowed(value))),
            None if self.optional.contains(&name) => Ok(None),
            None => Err(error(
                "PLG-3105",
                name,
                "required key is missing in Brief.spec.values",
            )),
        }
    }

    fn nodes(&mut self, nodes: &[Node], this: Option<&str>) -> Result<(), RenderError> {
        for node in nodes {
            self.tick()?;
            match node {
                Node::Text(text) => self.write(text)?,
                Node::Variable { name, .. } => {
                    let value = self.lookup(name, this)?.ok_or_else(|| {
                        error(
                            "PLG-3105",
                            name,
                            "required key is missing in Brief.spec.values",
                        )
                    })?;
                    match value.as_ref() {
                        Value::String(s) => self.write(s)?,
                        Value::Number(n) => self.write(&n.to_string())?,
                        Value::Bool(b) => self.write(if *b { "true" } else { "false" })?,
                        _ => {
                            return Err(error(
                                "PLG-3106",
                                name,
                                "list cannot be substituted as text",
                            ));
                        }
                    }
                }
                Node::If { name, body, .. } => {
                    let truthy = match self.lookup(name, this)?.as_deref() {
                        None => false,
                        Some(Value::Bool(b)) => *b,
                        Some(Value::String(s)) => !s.is_empty(),
                        Some(Value::Number(n)) => {
                            n.as_i64().map_or_else(|| n.as_u64() != Some(0), |n| n != 0)
                        }
                        Some(Value::Array(a)) => !a.is_empty(),
                        _ => unreachable!("values checked before rendering"),
                    };
                    if truthy {
                        self.nodes(body, this)?;
                    }
                }
                Node::Each { name, body, .. } => match self.lookup(name, this)?.as_deref() {
                    None => {}
                    Some(Value::Array(items)) => {
                        for item in items {
                            self.tick()?;
                            self.nodes(body, item.as_str())?;
                        }
                    }
                    _ => return Err(error("PLG-3106", name, "each requires a list of strings")),
                },
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::valid_task_id;
    #[test]
    fn ticket_numbers_are_task_ids_and_paths_are_not() {
        for id in ["T-88213", "shop-412.1", "orm_mig"] {
            assert!(valid_task_id(id), "{id}");
        }
        for id in ["", ".", "..", "-a", "a/b", "a\\b", "a:b", "a b", &"a".repeat(65)] {
            assert!(!valid_task_id(id), "{id}");
        }
    }
}
