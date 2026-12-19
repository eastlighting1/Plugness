//! What other Agents and the operator have sent to a task since its last turn:
//! Hub messages and contract amendments. Every host receives them in the same
//! form, and each is confirmed only after the turn that carried it started.
use crate::{pinned_decision::Pinned, sqlite_store::Store};
use plugness_ir::turn_input::{Directive, Source, render};
use plugness_types::DomainId;
use serde_json::Value;

pub struct Recipient<'a> {
    pub domain: &'a DomainId,
    pub task: &'a str,
    pub attempt: &'a str,
}
#[derive(Default)]
pub struct Delivered {
    amendment: Option<u64>,
    message: Option<u64>,
}
/// More than this belongs in files, not in one message.
const INPUTS: usize = 256 * 1024;
const FAILED: &str = "artifact_input_unavailable";
/// Possible artifact keys among the inputs of the current contract, without
/// those that the contract version `known` already had.
pub(crate) fn named_inputs(
    store: &Store,
    domain: &DomainId,
    task: &str,
    known: Option<u64>,
) -> Result<Vec<String>, &'static str> {
    let read = |version: Option<u64>| -> Result<Vec<String>, &'static str> {
        let contract: Option<String> = rusqlite::OptionalExtension::optional(store.connection.query_row(
            "SELECT body FROM task_contracts WHERE domain=?1 AND task_id=?2 AND (?3 IS NULL OR version=?3) ORDER BY version DESC LIMIT 1",
            rusqlite::params![domain.as_str(), task, version],
            |row| row.get(0),
        ))
        .map_err(|_| FAILED)?;
        let contract: Value = contract.map_or(Ok(Value::Null), |text| serde_json::from_str(&text)).map_err(|_| FAILED)?;
        let prefix = format!("{}/", domain.as_str());
        let mut keys: Vec<String> = Vec::new();
        for key in contract["inputs"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if key.starts_with(&prefix) && !keys.iter().any(|seen| seen == key) {
                keys.push(key.to_owned());
            }
        }
        Ok(keys)
    };
    let mut keys = read(None)?;
    if known.is_some() {
        let seen = read(known)?;
        keys.retain(|key| !seen.contains(key));
    }
    Ok(keys)
}
/// Results of earlier tasks that this contract names as inputs, such as the
/// diff that a reviewer judges. They are data of their own Domain only.
fn inputs(
    store: &mut Store,
    pinned: &Pinned,
    to: &Recipient<'_>,
    clock: i64,
    known: Option<u64>,
) -> Result<String, &'static str> {
    let mut text = String::new();
    for key in named_inputs(store, to.domain, to.task, known)? {
        let key = key.as_str();
        let local = crate::artifact_store::Local::open(pinned.root()).map_err(|_| FAILED)?;
        let bytes = match local.get(store, to.domain, key, clock) {
            Ok(bytes) => bytes,
            // An input may also be a path that looks like a key.
            Err(crate::artifact_store::Error::NotFound) => continue,
            Err(_) => return Err(FAILED),
        };
        let content = crate::workcell_diff::readable(&bytes)
            .or_else(|| String::from_utf8(bytes).ok())
            .ok_or("artifact_input_not_text")?;
        if text.len() + content.len() > INPUTS {
            return Err("artifact_input_limit");
        }
        // The Agent whose result this is.
        let author = key
            .split('/')
            .nth(1)
            .and_then(|task| store.session_task(to.domain, task).ok())
            .map(|task| format!("{}@{}", task.blueprint, to.domain.as_str()))
            .filter(|handle| handle.parse::<plugness_types::Handle>().is_ok())
            .unwrap_or_else(|| format!("plugness@{}", to.domain.as_str()));
        let checked = pinned.inspect_external_input(
            store,
            content.as_bytes(),
            plugness_ir::input_shield::Source::Agent(&author),
            key,
            "text/plain",
            clock,
            &[],
        )?;
        text.push_str(&format!("\n# Input {key}\n{}", checked.delivery));
    }
    Ok(text)
}
pub fn compose(
    store: &mut Store,
    pinned: &Pinned,
    to: &Recipient<'_>,
    mut input: String,
    revision: u64,
    steer_no: &mut u64,
    clock: i64,
    first: bool,
) -> Result<(String, Delivered), &'static str> {
    if first {
        input.push_str(&inputs(store, pinned, to, clock, None)?);
    }
    let amendments = store
        .pending_amendments(to.domain, to.task, to.attempt)
        .map_err(|_| "amendment_read_failed")?;
    let messages = store
        .pending_hub_inputs(to.domain, to.task, to.attempt)
        .map_err(|_| "hub_input_read_failed")?;
    if !amendments.is_empty() {
        if !first {
            // A resumed attempt already has the new version, so the oldest
            // amendment that this turn brings tells what the Agent knows.
            let known = amendments[0].contract_version.saturating_sub(1);
            input.push_str(&inputs(store, pinned, to, clock, Some(known))?);
        }
        // From this turn on the attempt works under the amended contract.
        store
            .connection
            .execute(
                "UPDATE attempts SET contract_version=(SELECT contract_version FROM tasks WHERE domain=?1 AND task_id=?2) WHERE domain=?1 AND task_id=?2 AND attempt_id=?3 AND ended IS NULL",
                rusqlite::params![to.domain.as_str(), to.task, to.attempt],
            )
            .map_err(|_| "amendment_adoption_failed")?;
    }
    for (_, text) in &messages {
        let message: Value = serde_json::from_str(text).map_err(|_| "hub_input_invalid")?;
        let source = message["from"].as_str().ok_or("hub_input_invalid")?;
        let checked = pinned.inspect_external_input(
            store,
            text.as_bytes(),
            plugness_ir::input_shield::Source::Agent(source),
            "hub-message",
            "application/json",
            clock,
            &[],
        )?;
        input.push('\n');
        input.push_str(&checked.delivery);
    }
    for amendment in amendments.iter().rev() {
        *steer_no = steer_no.checked_add(1).ok_or("steer_counter_overflow")?;
        let id = format!("steer-{steer_no}");
        // Revisions start at 1; a project without live changes is at 0.
        let rev = amendment.live_revision.max(1);
        input = render(
            &input,
            revision.max(rev),
            &[Directive {
                id: &id,
                text: &amendment.text,
                rev,
                source: Source::MainAgent,
            }],
        )
        .map_err(|_| "amendment_input_failed")?
        .input()
        .to_owned();
    }
    Ok((
        input,
        Delivered {
            amendment: amendments.last().map(|a| a.sequence),
            message: messages.last().map(|(through, _)| *through),
        },
    ))
}
impl Delivered {
    pub fn acknowledge(
        &self,
        store: &mut Store,
        to: &Recipient<'_>,
        clock: i64,
    ) -> Result<(), &'static str> {
        if let Some(sequence) = self.amendment {
            store
                .acknowledge_amendments(to.domain, to.task, to.attempt, sequence, clock)
                .map_err(|_| "amendment_ack_failed")?;
        }
        if let Some(through) = self.message {
            store
                .acknowledge_hub_inputs(to.domain, to.task, to.attempt, through)
                .map_err(|_| "hub_input_ack_failed")?;
        }
        Ok(())
    }
}
