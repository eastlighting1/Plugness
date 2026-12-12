//! Bounded, syntax-only Brief grammar. No evaluation, filesystem access or defaults.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub nodes: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Text(String),
    Variable {
        name: String,
        offset: usize,
    },
    If {
        name: String,
        body: Vec<Node>,
        offset: usize,
    },
    Each {
        name: String,
        body: Vec<Node>,
        offset: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateError {
    /// UTF-8 byte offset in the original (not newline-normalized) template.
    pub offset: usize,
    /// One-based Unicode character coordinates within the template.
    pub line: usize,
    pub column: usize,
    pub detail: String,
}

fn error(source: &str, offset: usize, detail: &str) -> TemplateError {
    let prefix = &source[..offset];
    TemplateError {
        offset,
        line: prefix.bytes().filter(|b| *b == b'\n').count() + 1,
        column: prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1,
        detail: detail.into(),
    }
}

pub fn variable_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

struct Frame {
    name: String,
    offset: usize,
    each: bool,
    body: Vec<Node>,
}

fn push(nodes: &mut Vec<Node>, stack: &mut [Frame], node: Node) {
    let target = stack
        .last_mut()
        .map(|frame| &mut frame.body)
        .unwrap_or(nodes);
    if let Node::Text(text) = &node {
        if text.is_empty() {
            return;
        }
        if let Some(Node::Text(previous)) = target.last_mut() {
            previous.push_str(text);
            return;
        }
    }
    target.push(node);
}

/// Parse D1 §7.1 and remove standalone section lines as specified by §7.2.
/// Declaration checking is deliberately deferred to the core (CHK-6017).
pub fn parse(source: &str) -> Result<Template, TemplateError> {
    if source.is_empty() || source.len() > 65_536 {
        return Err(error(source, 0, "template size must be 1 to 65536 bytes"));
    }
    let mut nodes = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut cursor = 0;
    while let Some(relative) = source[cursor..].find("{{") {
        let start = cursor + relative;
        if start > cursor && source.as_bytes()[start - 1] == b'\\' {
            push(
                &mut nodes,
                &mut stack,
                Node::Text(source[cursor..start - 1].into()),
            );
            push(&mut nodes, &mut stack, Node::Text("{{".into()));
            cursor = start + 2;
            continue;
        }
        let end = source[start + 2..]
            .find("}}")
            .map(|n| start + 2 + n + 2)
            .ok_or_else(|| error(source, start, "unclosed tag"))?;
        let expression = &source[start + 2..end - 2];
        let trimmed = expression.trim_matches([' ', '\t']);
        let (section, each, name, close) = if expression == "/if" {
            (true, false, "", true)
        } else if expression == "/each" {
            (true, true, "", true)
        } else if let Some(rest) = expression.strip_prefix("#if") {
            (true, false, rest.trim_matches([' ', '\t']), false)
        } else if let Some(rest) = expression.strip_prefix("#each") {
            (true, true, rest.trim_matches([' ', '\t']), false)
        } else {
            (false, false, trimmed, false)
        };
        if !close && (!variable_name(name) || name == "else") {
            return Err(error(
                source,
                start,
                "unknown construct or invalid variable name",
            ));
        }
        if !close && name == "this" && !stack.iter().any(|frame| frame.each) {
            return Err(error(source, start, "this is only allowed inside each"));
        }
        let line_start = source[..start].rfind('\n').map_or(0, |n| n + 1);
        let line_end = source[end..].find('\n').map_or(source.len(), |n| end + n);
        let suffix = source[end..line_end]
            .strip_suffix('\r')
            .unwrap_or(&source[end..line_end]);
        let standalone = section
            && source[line_start..start]
                .bytes()
                .all(|b| b == b' ' || b == b'\t')
            && suffix.bytes().all(|b| b == b' ' || b == b'\t');
        let text_end = if standalone { line_start } else { start };
        push(
            &mut nodes,
            &mut stack,
            Node::Text(source[cursor..text_end].into()),
        );
        cursor = if standalone && line_end < source.len() {
            line_end + 1
        } else if standalone {
            line_end
        } else {
            end
        };
        if close {
            let frame = stack
                .pop()
                .ok_or_else(|| error(source, start, "close tag without an open section"))?;
            if frame.each != each {
                return Err(error(source, start, "mismatched section close"));
            }
            let node = if each {
                Node::Each {
                    name: frame.name,
                    body: frame.body,
                    offset: frame.offset,
                }
            } else {
                Node::If {
                    name: frame.name,
                    body: frame.body,
                    offset: frame.offset,
                }
            };
            push(&mut nodes, &mut stack, node);
        } else if section {
            if stack.len() == 8 {
                return Err(error(source, start, "section nesting exceeds 8"));
            }
            stack.push(Frame {
                name: name.into(),
                offset: start,
                each,
                body: Vec::new(),
            });
        } else {
            push(
                &mut nodes,
                &mut stack,
                Node::Variable {
                    name: name.into(),
                    offset: start,
                },
            );
        }
    }
    if let Some(frame) = stack.last() {
        return Err(error(source, frame.offset, "unclosed section"));
    }
    push(&mut nodes, &mut stack, Node::Text(source[cursor..].into()));
    Ok(Template { nodes })
}
