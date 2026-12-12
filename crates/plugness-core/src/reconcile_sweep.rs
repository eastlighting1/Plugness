//! Expired write reconciliations terminate even when no client calls again.
use crate::{
    ledger_transition::{Actor, Event, TransitionRequest},
    session_store::Error,
    sqlite_store::Store,
};
use plugness_types::DomainId;
pub fn sweep(store: &mut Store, domain: &DomainId, clock: i64) -> Result<usize, Error> {
    store.check_domain(domain)?;
    let tasks = {
        let mut q=store.connection.prepare("SELECT task_id FROM tasks t WHERE domain=?1 AND state='reconcile' AND EXISTS(SELECT 1 FROM approvals a WHERE a.domain=t.domain AND a.task_id=t.task_id AND a.kind='reconcile' AND CAST(substr(a.approval_id,5) AS INTEGER)>COALESCE((SELECT MAX(seq) FROM trail WHERE domain=t.domain AND task=t.task_id AND type='state_transition' AND json_extract(payload,'$.trigger') IN ('T10','T23')),0) AND a.approval_id=(SELECT b.approval_id FROM approvals b WHERE b.domain=t.domain AND b.task_id=t.task_id AND b.kind='reconcile' ORDER BY CAST(substr(b.approval_id,5) AS INTEGER) DESC,b.requested DESC LIMIT 1) AND (a.status='timeout' OR (a.status='pending' AND a.expires<=?2))) ORDER BY task_id LIMIT 100")?;
        q.query_map(rusqlite::params![domain.as_str(), clock], |r| {
            r.get::<_, String>(0)
        })?
        .collect::<Result<Vec<_>, _>>()?
    };
    let mut changed = 0;
    for task in tasks {
        match store.ledger_transition(
            domain,
            &TransitionRequest {
                task_id: &task,
                clock,
                actor: Actor::Core,
                event: Event::ReconcileTimedOut,
            },
        ) {
            Ok(_) => changed += 1,
            // Another worker may have reconciled/expired this task since SELECT.
            Err(Error::Rejected("undefined_transition" | "reconcile_not_timed_out")) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(changed)
}
