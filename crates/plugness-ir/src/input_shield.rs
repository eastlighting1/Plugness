//! Pure DR-ISH checks. No backend call, timeout enforcement, Trail commit or
//! host coverage proof. Binary allow rules do not exist in the current schema;
//! non-UTF8 is blocked. Sniffing supports plain text/Markdown/JSON only.
use crate::{canonical, pattern, schema};
use plugness_types::Sha256;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Flag,
    Block,
}
#[derive(Clone, Copy)]
pub enum Source<'a> {
    User,
    Tool(&'a str),
    Connector { connector: &'a str, tool: &'a str },
    Retrieval(&'a str),
    Agent(&'a str),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassifierResult {
    Score(i64),
    Error,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidConfiguration,
    NotNormalized,
    InvalidSource,
    InvalidReference,
    InvalidDigest,
}
struct Rule {
    id: String,
    regex: regex::Regex,
    block: bool,
    applies: BTreeSet<String>,
}
pub struct Shield {
    name: String,
    max_bytes: usize,
    mime: BTreeSet<String>,
    rules: Vec<Rule>,
    classifier: Option<(u16, u16)>,
}
/// No Debug: delivery contains source data and may contain secrets.
pub struct Assessment {
    verdict: Verdict,
    reason: Option<String>,
    rules: Vec<String>,
    score: Option<u16>,
    digest: Sha256,
    bytes: usize,
    delivery: Option<String>,
}
impl Assessment {
    pub fn verdict(&self) -> Verdict {
        self.verdict
    }
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
    pub fn rule_ids(&self) -> &[String] {
        &self.rules
    }
    pub fn classifier_score(&self) -> Option<u16> {
        self.score
    }
    pub fn sha256(&self) -> &Sha256 {
        &self.digest
    }
    pub fn byte_count(&self) -> usize {
        self.bytes
    }
    pub fn delivery(&self) -> Option<&str> {
        self.delivery.as_deref()
    }
}
impl Shield {
    pub fn compile(name: &str, spec: &Value) -> Result<Self, Error> {
        let normalized = schema::normalize_spec("Shield", name, spec, &Value::Null)
            .map_err(|_| Error::InvalidConfiguration)?;
        if normalized.value != *spec {
            return Err(Error::NotNormalized);
        }
        let input = &spec["input"];
        let mut rules = Vec::new();
        for row in input["patterns"]
            .as_array()
            .ok_or(Error::InvalidConfiguration)?
        {
            let expression = row["regex"].as_str().ok_or(Error::InvalidConfiguration)?;
            if !pattern::valid_regex(expression) {
                return Err(Error::InvalidConfiguration);
            }
            rules.push(Rule {
                id: row["id"]
                    .as_str()
                    .ok_or(Error::InvalidConfiguration)?
                    .into(),
                regex: regex::Regex::new(expression).map_err(|_| Error::InvalidConfiguration)?,
                block: row["action"] == "block",
                applies: row["applies_to"]
                    .as_array()
                    .ok_or(Error::InvalidConfiguration)?
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_owned)
                            .ok_or(Error::InvalidConfiguration)
                    })
                    .collect::<Result<_, _>>()?,
            });
        }
        let classifier = input
            .get("classifier")
            .map(|v| {
                Ok((
                    u16::try_from(
                        v["flag_threshold"]
                            .as_u64()
                            .ok_or(Error::InvalidConfiguration)?,
                    )
                    .map_err(|_| Error::InvalidConfiguration)?,
                    u16::try_from(
                        v["block_threshold"]
                            .as_u64()
                            .ok_or(Error::InvalidConfiguration)?,
                    )
                    .map_err(|_| Error::InvalidConfiguration)?,
                ))
            })
            .transpose()?;
        Ok(Self {
            name: name.into(),
            max_bytes: input["max_bytes"]
                .as_u64()
                .ok_or(Error::InvalidConfiguration)? as usize,
            mime: input["allowed_mime"]
                .as_array()
                .ok_or(Error::InvalidConfiguration)?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .ok_or(Error::InvalidConfiguration)
                })
                .collect::<Result<_, _>>()?,
            rules,
            classifier,
        })
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn evaluate(
        &self,
        bytes: &[u8],
        source: Source<'_>,
        reference: &str,
        mime: &str,
        classifier: Option<ClassifierResult>,
    ) -> Result<Assessment, Error> {
        let (tag, category, user) = source_tag(source)?;
        if reference.len() > 4096 || reference.chars().any(char::is_control) {
            return Err(Error::InvalidReference);
        }
        // DR-ISH-11's encoding-specific requirement fixes the hash to original
        // bytes, including BOM and CRLF, rather than normalized matching text.
        let digest = canonical::sha256_hex(bytes)
            .parse::<Sha256>()
            .map_err(|_| Error::InvalidDigest)?;
        let mut result = Assessment {
            verdict: Verdict::Pass,
            reason: None,
            rules: Vec::new(),
            score: None,
            digest,
            bytes: bytes.len(),
            delivery: None,
        };
        let mut decoded = None;
        let reason = if bytes.len() > self.max_bytes {
            Some("size_limit")
        } else if !self.mime.contains(mime) {
            Some("mime_not_allowed")
        } else {
            match std::str::from_utf8(bytes) {
                Err(_) => Some("encoding"),
                Ok(text) => {
                    decoded = Some(text);
                    if !sniff(text, mime) {
                        Some("mime_not_allowed")
                    } else {
                        None
                    }
                }
            }
        };
        if let Some(reason) = reason {
            result.verdict = Verdict::Block;
            result.reason = Some(reason.into())
        }
        if result.verdict != Verdict::Block {
            let text = decoded.ok_or(Error::InvalidConfiguration)?;
            let normalized = text
                .strip_prefix('\u{feff}')
                .unwrap_or(text)
                .replace("\r\n", "\n");
            for rule in &self.rules {
                if rule.applies.contains(category) && rule.regex.is_match(&normalized) {
                    result.rules.push(rule.id.clone());
                    if rule.block {
                        result.verdict = Verdict::Block;
                        result.reason = Some(format!("pattern:{}", rule.id));
                        break;
                    }
                    result.verdict = Verdict::Flag;
                }
            }
            if result.verdict != Verdict::Block {
                if let Some((flag, block)) = self.classifier {
                    match classifier {
                        Some(ClassifierResult::Score(score)) if (0..=1000).contains(&score) => {
                            let score = score as u16;
                            result.score = Some(score);
                            if score >= block {
                                result.verdict = Verdict::Block;
                                result.reason = Some("classifier_score".into())
                            } else if score >= flag {
                                result.verdict = Verdict::Flag;
                            }
                        }
                        _ => {
                            result.verdict = Verdict::Block;
                            result.reason = Some("classifier_error".into())
                        }
                    }
                }
            }
        }
        if !(user && result.verdict == Verdict::Block) {
            let notice;
            let body = if result.verdict == Verdict::Block {
                notice = format!(
                    "blocked: {}",
                    result.reason.as_deref().unwrap_or("shield_error")
                );
                notice.as_str()
            } else {
                decoded.ok_or(Error::InvalidConfiguration)?
            };
            let status = match result.verdict {
                Verdict::Pass => "pass",
                Verdict::Flag => "flag",
                Verdict::Block => "block",
            };
            result.delivery = Some(format!(
                "<plugness-data source=\"{}\" ref=\"{}\" trust=\"untrusted\" shield=\"{status}\" sha256=\"{}\">\n{}\n</plugness-data>",
                escape(&tag),
                escape(reference),
                result.digest.as_str(),
                delimited(body)
            ));
        }
        Ok(result)
    }
}
fn tool_label(value: &str) -> bool {
    (1..=128).contains(&value.chars().count())
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
}
fn source_tag(source: Source<'_>) -> Result<(String, &'static str, bool), Error> {
    Ok(match source {
        Source::User => ("user".into(), "user", true),
        Source::Tool(name) if tool_label(name) => (format!("tool:{name}"), "tool_result", false),
        Source::Connector { connector, tool }
            if connector.parse::<plugness_types::Name>().is_ok() && tool_label(tool) =>
        {
            (
                format!("connector:{connector}.{tool}"),
                "tool_result",
                false,
            )
        }
        Source::Retrieval(index) if index.parse::<plugness_types::Name>().is_ok() => {
            (format!("retrieval:{index}"), "retrieval", false)
        }
        Source::Agent(handle) if handle.parse::<plugness_types::Handle>().is_ok() => {
            (format!("agent:{handle}"), "agent_message", false)
        }
        _ => return Err(Error::InvalidSource),
    })
}
fn sniff(text: &str, mime: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        || ["%PDF-", "GIF87a", "GIF89a", "PK\u{3}\u{4}"]
            .iter()
            .any(|prefix| text.starts_with(prefix))
    {
        return false;
    }
    match mime {
        "text/plain" | "text/markdown" => true,
        "application/json" => serde_json::from_str::<Value>(text).is_ok(),
        _ => false,
    }
}
/// Only the delimiters change, so that file content keeps its exact characters
/// and an edit of it can match.
fn delimited(body: &str) -> String {
    let mut text = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find('<') {
        let (before, tail) = rest.split_at(at);
        text.push_str(before);
        let name = tail[1..].strip_prefix('/').unwrap_or(&tail[1..]);
        let ours = name
            .get(.."plugness-".len())
            .is_some_and(|head| head.eq_ignore_ascii_case("plugness-"));
        text.push_str(if ours { "&lt;" } else { "<" });
        rest = &tail[1..];
    }
    text.push_str(rest);
    text
}
#[cfg(test)]
mod delimiter_tests {
    #[test]
    fn only_delimiters_are_changed() {
        assert_eq!(
            super::delimited("a < b && \"c\" <plugness-data x> </PLUGNESS-data> </p>"),
            "a < b && \"c\" &lt;plugness-data x> &lt;/PLUGNESS-data> </p>"
        );
    }
}
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
