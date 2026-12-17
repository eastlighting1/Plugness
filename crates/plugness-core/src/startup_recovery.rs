//! RT-REC-05: ordered, fail-closed recovery before daemon claims or readiness.
//! A pending host/check/write operation must be handled by an admitted owner;
//! startup never guesses that an external effect failed or a host is absent.
use crate::{session_store::Error, sqlite_store::Store};
use plugness_types::DomainId;
use serde_json::json;
use std::path::Path;

pub trait Pending {
    fn lost_host(
        &mut self,
        store: &mut Store,
        domain: &DomainId,
        task: &str,
        clock: i64,
        max_attempts:u64,
    ) -> Result<(), Error>;
    fn check(
        &mut self,
        store: &mut Store,
        domain: &DomainId,
        task: &str,
        clock: i64,
    ) -> Result<(), Error>;
    fn reconcile(
        &mut self,
        store: &mut Store,
        domain: &DomainId,
        task: &str,
        clock: i64,
    ) -> Result<(), Error>;
}
pub struct Unavailable;
impl Pending for Unavailable {
    fn lost_host(&mut self, _: &mut Store, _: &DomainId, _: &str, _: i64, _:u64) -> Result<(), Error> {
        Err(Error::Rejected("recovery_host_owner_required"))
    }
    fn check(&mut self, _: &mut Store, _: &DomainId, _: &str, _: i64) -> Result<(), Error> {
        Err(Error::Rejected("recovery_check_owner_required"))
    }
    fn reconcile(&mut self, _: &mut Store, _: &DomainId, _: &str, _: i64) -> Result<(), Error> {
        Err(Error::Rejected("recovery_write_owner_required"))
    }
}
#[derive(Debug, Default)]
pub struct Report {
    pub steps: Vec<&'static str>,
    pub leases_recovered: usize,
    pub checks: usize,
    pub reconciliations: usize,
}
fn audit(
    store: &mut Store,
    domain: &DomainId,
    clock: i64,
    step: &'static str,
) -> Result<(), Error> {
    store.append_masked_event(
        domain,
        &plugness_ir::trail_record::Event {
            kind: "control".into(),
            time: clock,
            session: None,
            task: None,
            attempt: None,
            actor: "plugness".into(),
            live_revision: 0,
            payload: json!({"operation":"startup_recovery","step":step}),
        },
    )?;
    Ok(())
}
fn tasks(store: &Store, domain: &DomainId, state: &str) -> Result<Vec<String>, Error> {
    let mut q = store.connection.prepare(
        "SELECT task_id FROM tasks WHERE domain=?1 AND state=?2 ORDER BY task_id LIMIT 10001",
    )?;
    let result = q
        .query_map(rusqlite::params![domain.as_str(), state], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    if result.len() > 10000 {
        return Err(Error::Rejected("recovery_task_limit"));
    }
    Ok(result)
}
pub fn run(
    root: &Path,
    store: &mut Store,
    domain: &DomainId,
    clock: i64,
    max_attempts: u64,
    pending: &mut dyn Pending,
) -> Result<Report, Error> {
    store.check_domain(domain)?;
    if !crate::session_store::time(clock) || max_attempts == 0 {
        return Err(Error::InvalidInput);
    }
    // The Live adapter holds its file lock during stale-temp removal. The
    // operator lock then serializes journal reconciliation and its audit.
    crate::backend_live::Files::open(root)
        .and_then(|mut f| f.remove_stale_temps())
        .map_err(|_| Error::Rejected("recovery_live_cleanup_failed"))?;
    let mut report = Report::default();
    audit(store, domain, clock, "temp_cleanup")?;
    report.steps.push("temp_cleanup");
    crate::live_runtime::recover(root, store, domain, clock, &[])
        .map_err(|_| Error::Rejected("recovery_live_failed"))?;
    audit(store, domain, clock, "live_reconciled")?;
    report.steps.push("live_reconciled");
    let owned=crate::startup_host_recovery::stop_orphans(root,store,domain,clock)?;
    crate::output_check_command::appcontainer::recover(root).map_err(|_|Error::Rejected("recovery_check_acl_failed"))?;

    let mut lost = store.sweep_leases(domain, clock, max_attempts, 0)?;
    lost.extend(owned);lost.sort();lost.dedup();
    for task in &lost {
        pending.lost_host(store, domain, task, clock,max_attempts)?;
    }
    report.leases_recovered = lost.len();
    audit(store, domain, clock, "leases_swept")?;
    report.steps.push("leases_swept");
    loop {
        let remaining: i64 = store.connection.query_row(
            "SELECT COUNT(*) FROM approvals WHERE domain=?1 AND status='pending' AND expires<=?2",
            rusqlite::params![domain.as_str(), clock],
            |r| r.get(0),
        )?;
        if remaining == 0 {
            break;
        }
        store
            .expire_approvals(domain, clock, 100)
            .map_err(|_| Error::Rejected("recovery_approval_failed"))?;
        let after: i64 = store.connection.query_row(
            "SELECT COUNT(*) FROM approvals WHERE domain=?1 AND status='pending' AND expires<=?2",
            rusqlite::params![domain.as_str(), clock],
            |r| r.get(0),
        )?;
        if after >= remaining {
            return Err(Error::Rejected("recovery_approval_stalled"));
        }
    }
    audit(store, domain, clock, "approvals_expired")?;
    report.steps.push("approvals_expired");
    for task in tasks(store, domain, "checking")? {
        if crate::startup_host_recovery::owner_alive(root, domain, &task)? {
            continue;
        }
        pending.check(store, domain, &task, clock)?;
        report.checks += 1;
    }
    audit(store, domain, clock, "checks_recovered")?;
    report.steps.push("checks_recovered");
    crate::reconcile_sweep::sweep(store, domain, clock)?;
    for task in tasks(store, domain, "reconcile")? {
        pending.reconcile(store, domain, &task, clock)?;
        report.reconciliations += 1;
    }
    audit(store, domain, clock, "writes_reconciled")?;
    report.steps.push("writes_reconciled");
    crate::session_cleanup::recover_pending(root, store, domain, clock)
        .map_err(|_| Error::Rejected("recovery_workcell_cleanup_failed"))?;
    audit(store, domain, clock, "complete")?;
    Ok(report)
}
