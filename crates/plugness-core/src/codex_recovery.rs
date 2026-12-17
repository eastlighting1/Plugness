//! Bounded read-only recovery before a resumed Codex thread can act.
//! Host history is evidence, never proof that an external write was rolled back.
use crate::{codex_process::Process, sqlite_store::Store};
use plugness_ir::{
    codex_connection::{Connection, Event},
    codex_turn_state::{ItemSnapshot, Observation, Tracker, TurnSnapshot, TurnStatus},
    codex_wire::Message,
};
use plugness_types::DomainId;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
fn identity(value: &Value, key: &str) -> Result<String, &'static str> {
    value[key]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or("recovery_identity")
}
pub fn observation(value: &Value, thread: &str, cwd: &str) -> Result<Observation, &'static str> {
    if serde_json::to_vec(value).map_or(true, |bytes| {
        bytes.len() > plugness_ir::codex_turn_state::MAX_TOTAL_BYTES
    }) {
        return Err("recovery_history_limit");
    }
    let document = &value["thread"];
    if identity(document, "id")? != thread || !crate::codex_approval_transport::same_thread_directory(&document["cwd"], cwd) {
        return Err("recovery_thread_mismatch");
    }
    let turns = document["turns"]
        .as_array()
        .ok_or("recovery_history_missing")?;
    if turns.len() > plugness_ir::codex_turn_state::MAX_TURNS {
        return Err("recovery_history_limit");
    }
    let mut ids = std::collections::BTreeSet::new();
    let mut latest = None;
    let mut items = Vec::new();
    for turn in turns {
        let id = identity(turn, "id")?;
        if !ids.insert(id.clone()) {
            return Err("recovery_duplicate_turn");
        }
        let status = match turn["status"].as_str() {
            Some("inProgress") => TurnStatus::Running,
            Some("completed") => TurnStatus::Completed,
            Some("interrupted") => TurnStatus::Interrupted,
            Some("failed") => TurnStatus::Failed,
            _ => return Err("recovery_turn_status"),
        };
        if latest
            .as_ref()
            .is_some_and(|t: &TurnSnapshot| !t.status.is_terminal())
        {
            return Err("recovery_active_turn_order");
        }
        let observed = turn["items"].as_array().ok_or("recovery_items_missing")?;
        if observed.len() > plugness_ir::codex_turn_state::MAX_ITEMS {
            return Err("recovery_items_limit");
        }
        let mut names = std::collections::BTreeSet::new();
        items.clear();
        for item in observed {
            let name = identity(item, "id")?;
            if !names.insert(name.clone()) {
                return Err("recovery_duplicate_item");
            }
            identity(item, "type")?;
            let completed = status.is_terminal()
                || matches!(
                    item["status"].as_str(),
                    Some("completed" | "failed" | "declined")
                );
            items.push(ItemSnapshot {
                id: name,
                value: item.clone(),
                completed,
            });
        }
        latest = Some(TurnSnapshot { id, status });
    }
    Ok(Observation {
        thread_id: thread.into(),
        turn: latest,
        items,
    })
}
/// The only outbound operation is thread/read. Even a valid approval request
/// arriving during recovery cannot cause an external action.
pub fn read(
    process: &mut Process,
    connection: &mut Connection,
    thread: &str,
    cwd: &str,
    timeout: Duration,
) -> Result<Observation, &'static str> {
    let result = (|| {
        if timeout.is_zero() || timeout > Duration::from_secs(30) {
            return Err("recovery_timeout");
        }
        let deadline = Instant::now() + timeout;
        let request = connection
            .request(
                "thread/read",
                Some(json!({"threadId":thread,"includeTurns":true})),
            )
            .map_err(|_| "recovery_protocol")?;
        let Message::Request { id, .. } = &request else {
            unreachable!()
        };
        let expected = id.clone();
        process
            .send_timeout(&request, timeout)
            .map_err(|_| "recovery_transport")?;
        for _ in 0..64 {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
                .ok_or("recovery_timeout")?;
            let message = process
                .receive(remaining)
                .map_err(|_| "recovery_transport")?
                .ok_or("recovery_eof")?;
            match connection
                .receive(message)
                .map_err(|_| "recovery_protocol")?
            {
                Event::Response { id, result, .. } if id == expected => {
                    return observation(&result.map_err(|_| "recovery_read_failed")?, thread, cwd);
                }
                Event::Notification { .. } => {}
                _ => return Err("recovery_unexpected_request"),
            }
        }
        Err("recovery_event_limit")
    })();
    if result.is_err() {
        connection.close();
        let _ = process.close();
    }
    result
}
/// Reconcile typed host state, while durable unpaired writes quarantine the
/// task. The observation never invents a write_result or authorizes a replay.
pub fn reconcile(
    store: &mut Store,
    domain: &DomainId,
    task: &str,
    session: &str,
    clock: i64,
    tracker: &mut Tracker,
    observed: Observation,
) -> Result<bool, &'static str> {
    store
        .session_task(domain, task)
        .map_err(|_| "recovery_ledger")?;
    let bound:bool=store.connection.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE domain=?1 AND task_id=?2 AND session_id=?3)",rusqlite::params![domain.as_str(),task,session],|r|r.get(0)).map_err(|_|"recovery_ledger")?;
    if !bound {
        return Err("recovery_session_mismatch");
    }
    let pending:bool=store.connection.query_row("SELECT EXISTS(SELECT 1 FROM trail i WHERE i.domain=?1 AND i.task=?2 AND i.type='write_intent' AND NOT EXISTS(SELECT 1 FROM trail r WHERE r.domain=i.domain AND r.task=i.task AND r.type='write_result' AND json_extract(r.payload,'$.idempotency_key')=json_extract(i.payload,'$.idempotency_key')))",rusqlite::params![domain.as_str(),task],|r|r.get(0)).map_err(|_|"recovery_ledger")?;
    let digest=plugness_ir::canonical::hash(&json!({"thread":observed.thread_id,"turn":observed.turn.as_ref().map(|t|json!({"id":t.id,"status":format!("{:?}",t.status)})),"items":observed.items.iter().map(|i|&i.value).collect::<Vec<_>>()})).map_err(|_|"recovery_history_invalid")?;
    tracker
        .reconcile(observed)
        .map_err(|_| "recovery_state_conflict")?;
    if pending {
        let state = store
            .session_task(domain, task)
            .map_err(|_| "recovery_ledger")?;
        if state.state == "running" {
            store
                .ledger_transition(
                    domain,
                    &crate::ledger_transition::TransitionRequest {
                        task_id: task,
                        clock,
                        actor: crate::ledger_transition::Actor::Core,
                        event: crate::ledger_transition::Event::WriteUnconfirmed,
                    },
                )
                .map_err(|_| "recovery_quarantine")?;
        } else if state.state != "reconcile" {
            return Err("recovery_task_state");
        }
    }
    store.append_masked_event(domain,&plugness_ir::trail_record::Event{kind:"host_event".into(),time:clock,session:Some(session.into()),task:Some(task.into()),attempt:None,actor:"plugness".into(),live_revision:0,payload:json!({"type":"codex_thread_reconciled","thread_id":tracker.thread_id(),"history_sha256":digest,"unpaired_write":pending,"stop_unconfirmed":tracker.stop_unconfirmed()})}).map_err(|_|"recovery_audit")?;
    Ok(!pending && tracker.can_start())
}
