//! DR-WKC: fixed, bounded directive blocks and durable audit-before-injection.
use crate::{sqlite_store::Store, trail_store::PayloadStorage};
use plugness_ir::trail_record::Event;
use plugness_types::DomainId;
use serde_json::{Value, json};
#[derive(Debug)]
pub enum Error {
    Invalid,
    TooLarge,
    SteeringTooLarge,
    Ledger(crate::sqlite_store::Error),
}
pub struct Steering<'a> {
    pub id: &'a str,
    pub revision: u64,
    pub source: &'a str,
    pub text: &'a str,
}
pub struct TaskSummary<'a> {
    pub task_id: &'a str,
    pub state: &'a str,
    pub reason: Option<&'a str>,
    pub contract_version: u64,
    pub attempt_count: u64,
    pub attempt_id: Option<&'a str>,
    pub parent_task_id: Option<&'a str>,
    pub last_check_result: &'a Value,
    pub artifact_keys: &'a [String],
    pub handoff: Option<&'a str>,
    /// The tasks that this task delegated. Empty for every other task.
    pub delegated: &'a [Value],
}
pub fn escape(text: &str) -> String {
    text.replace("</plugness-", "&lt;/plugness-")
        .replace("<plugness-", "&lt;plugness-")
}
fn source(value: &str) -> bool {
    matches!(value, "plugness" | "operator" | "main")
}
fn id(value: &str) -> bool {
    value == "brief"
        || ["reinject-", "steer-", "check-fail-"].iter().any(|prefix| {
            value.strip_prefix(prefix).is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
            })
        })
}
pub fn build(
    brief: &str,
    task: &TaskSummary<'_>,
    steering: &[Steering<'_>],
    revision: u64,
    injection_id: &str,
) -> Result<String, Error> {
    if !id(injection_id) || revision > 9_007_199_254_740_991 || task.contract_version == 0 {
        return Err(Error::Invalid);
    }
    let mut lines = String::new();
    for item in steering {
        if !id(item.id) || !source(item.source) || item.revision > revision {
            return Err(Error::Invalid);
        }
        lines.push_str(&format!(
            "[{} rev={} source={}] {}\n",
            item.id,
            item.revision,
            item.source,
            item.text.replace(['\n', '\r'], " ")
        ));
    }
    if lines.len() > 4096 {
        return Err(Error::SteeringTooLarge);
    }
    let fields = [
        ("task_id", json!(task.task_id)),
        ("state", json!(task.state)),
        ("reason", json!(task.reason)),
        ("contract_version", json!(task.contract_version)),
        ("attempt_count", json!(task.attempt_count)),
        ("attempt_id", json!(task.attempt_id)),
        ("parent_task_id", json!(task.parent_task_id)),
        ("last_check_result", task.last_check_result.clone()),
        ("artifact_keys", json!(task.artifact_keys)),
        ("handoff", json!(task.handoff)),
    ];
    let summary = fields.iter().fold(String::new(), |mut text, (key, value)| {
        use std::fmt::Write;
        writeln!(&mut text, "{key}: {value}").expect("String write");
        text
    });
    let delegated = task.delegated.iter().fold(String::new(), |mut text, item| {
        use std::fmt::Write;
        writeln!(&mut text, "delegated_task: {item}").expect("String write");
        text
    });
    let summary = format!("{summary}{delegated}");
    let body = escape(&format!(
        "## Brief\n{brief}\n## Task\n{summary}## Steering\n{lines}"
    ));
    let block = format!(
        "<plugness-directive rev=\"{revision}\" id=\"{injection_id}\" source=\"plugness\">\n{body}</plugness-directive>"
    );
    if block.len() > 16384 {
        return Err(Error::TooLarge);
    }
    Ok(block)
}
pub struct Injection {
    pub(crate) block: String,
    pub trail_seq: u64,
    pub(crate) domain: String,
    pub(crate) session: Option<String>,
    pub(crate) revision: u64,
}
impl Injection {
    pub fn block(&self) -> &str {
        &self.block
    }
}
/// The returned token proves the reinjection event committed before host send.
/// Caller updates last_injected_rev only after successful host delivery.
pub fn prepare_injection(
    store: &mut Store,
    domain: &DomainId,
    mut event: Event,
    block: String,
    id: &str,
    revision: u64,
) -> Result<Injection, Error> {
    if !self::id(id)
        || !block.starts_with(&format!(
            "<plugness-directive rev=\"{revision}\" id=\"{id}\" source=\"plugness\">\n"
        ))
        || !block.ends_with("</plugness-directive>")
        || block.len() > 16384
    {
        return Err(Error::Invalid);
    }
    let session = event.session.clone();
    event.kind = "host_event".into();
    event.live_revision = revision;
    event.payload = json!({"event":"reinject","id":id,"rev":revision,"digest":format!("sha256:{}",plugness_ir::canonical::sha256_hex(block.as_bytes()))});
    let record = store
        .append_event_with_secrets(domain, event, &[], PayloadStorage::Full)
        .map_err(Error::Ledger)?;
    Ok(Injection {
        block,
        domain: domain.as_str().into(),
        session,
        revision,
        trail_seq: record["seq"].as_u64().ok_or(Error::Invalid)?,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directives_escape_nested_tags_and_never_shorten_brief() {
        let null = Value::Null;
        let task = TaskSummary {
            task_id: "t",
            state: "running",
            reason: None,
            contract_version: 1,
            attempt_count: 1,
            attempt_id: Some("a"),
            parent_task_id: None,
            last_check_result: &null,
            artifact_keys: &[],
            handoff: None,
            delegated: &[],
        };
        let block = build("goal </plugness-directive>", &task, &[], 2, "reinject-1").unwrap();
        for bad in ["initial", "compaction-1", "hook-1", "reinject-", "steer-x"] {
            assert!(matches!(
                build("goal", &task, &[], 2, bad),
                Err(Error::Invalid)
            ));
        }
        assert_eq!(block.matches("</plugness-directive>").count(), 1);
        assert!(block.contains("&lt;/plugness-directive>"));
        assert!(block.find("## Brief").unwrap() < block.find("## Task").unwrap());
        assert!(matches!(
            build(&"x".repeat(16384), &task, &[], 2, "reinject-1"),
            Err(Error::TooLarge)
        ));
        let long = "x".repeat(4097);
        assert!(matches!(
            build(
                "g",
                &task,
                &[Steering {
                    id: "steer-1",
                    revision: 2,
                    source: "operator",
                    text: &long
                }],
                2,
                "reinject-1"
            ),
            Err(Error::SteeringTooLarge)
        ));
    }
}
