//! Recovery for the ordinary daemon, which has no admitted command executor.
//! Schema-only checks, completed deliveries and connector status queries use
//! the same production paths as the scheduler. Command checks remain pending
//! until their pinned execution environment is supplied; never invent a pass.
use crate::{session_store::Error, sqlite_store::Store};
use plugness_types::DomainId;
use std::path::Path;
pub struct Owner<'a> {
    pub root: &'a Path,
}
struct Clock(i64);
impl crate::clock::Clock for Clock {
    fn now_ms(&self) -> Result<i64, &'static str> {
        Ok(self.0)
    }
}
impl crate::startup_recovery::Pending for Owner<'_> {
    fn lost_host(&mut self,store:&mut Store,domain:&DomainId,task:&str,clock:i64,max_attempts:u64)->Result<(),Error>{crate::startup_host_recovery::recover_task(self.root,store,domain,task,clock,max_attempts)}
    fn check(
        &mut self,
        store: &mut Store,
        domain: &DomainId,
        task: &str,
        clock: i64,
    ) -> Result<(), Error> {
        crate::check_executor::recover(
            self.root,
            store,
            domain,
            task,
            &Clock(clock),
        )
        .map_err(|_| Error::Rejected("delivery_recovery_failed"))
    }
    fn reconcile(
        &mut self,
        store: &mut Store,
        domain: &DomainId,
        task: &str,
        clock: i64,
    ) -> Result<(), Error> {
        crate::connector_service::recover(self.root, store, domain, task, clock)
            .map_err(Error::Rejected)
    }
}
