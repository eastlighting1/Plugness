//! Bounded callback execution. A timed-out callback is quarantined permanently.
//! Rust cannot forcibly cancel arbitrary callback code: implementations must use
//! the supplied deadline before publication. The worker cap bounds stalled work.
use crate::backend::{Adapter, Error, Result};
use plugness_types::DomainId;
use serde_json::Value;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Instant,
};
static WORKERS: AtomicUsize = AtomicUsize::new(0);
/// Every replaceable backend and resident extension of one process, plus the
/// concurrent clients of the conformance suite.
pub(crate) const CAPACITY: usize = 48;
pub(crate) struct Slot;
impl Slot {
    pub(crate) fn acquire() -> std::result::Result<Self, Error> {
        WORKERS
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < CAPACITY).then_some(n + 1)
            })
            .map_err(|_| Error::new("backend_unavailable"))?;
        Ok(Self)
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        WORKERS.fetch_sub(1, Ordering::AcqRel);
    }
}
struct Job {
    domain: DomainId,
    op: String,
    params: Value,
    deadline: Instant,
    reply: mpsc::SyncSender<Result>,
}
pub struct Callback {
    interface: &'static str,
    name: &'static str,
    operations: &'static [&'static str],
    capabilities: &'static [&'static str],
    timeouts: crate::backend::Timeouts,
    jobs: Option<mpsc::SyncSender<Job>>,
}
impl Callback {
    pub fn new(mut adapter: Box<dyn Adapter + Send>) -> std::result::Result<Self, Error> {
        let slot = Slot::acquire()?;
        let interface = adapter.interface();
        let name = adapter.name();
        let operations = adapter.operations();
        let capabilities = adapter.capabilities();
        let timeouts = adapter.timeouts();
        if !crate::backend::INTERFACES.contains(&interface) {
            return Err(Error::new("invalid_argument"));
        }
        let (jobs, receive) = mpsc::sync_channel::<Job>(1);
        std::thread::Builder::new()
            .name("plugness-backend-callback".into())
            .spawn(move || {
                let _slot = slot;
                while let Ok(job) = receive.recv() {
                    let result = crate::backend::checkpoint(job.deadline).and_then(|()| {
                        adapter.call(&job.domain, &job.op, &job.params, job.deadline)
                    });
                    let _ = job
                        .reply
                        .try_send(result.map_err(|error| Error::new(error.reason)));
                }
            })
            .map_err(|_| Error::new("backend_unavailable"))?;
        Ok(Self {
            interface,
            name,
            operations,
            capabilities,
            timeouts,
            jobs: Some(jobs),
        })
    }
}
impl Adapter for Callback {
    fn timeouts(&self) -> crate::backend::Timeouts {
        self.timeouts
    }
    fn interface(&self) -> &'static str {
        self.interface
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn operations(&self) -> &'static [&'static str] {
        self.operations
    }
    fn capabilities(&self) -> &'static [&'static str] {
        self.capabilities
    }
    fn call(&mut self, domain: &DomainId, op: &str, params: &Value, deadline: Instant) -> Result {
        crate::backend::checkpoint(deadline)?;
        let (reply, receive) = mpsc::sync_channel(1);
        self.jobs
            .as_ref()
            .ok_or(Error::new("backend_unavailable"))?
            .try_send(Job {
                domain: domain.clone(),
                op: op.into(),
                params: params.clone(),
                deadline,
                reply,
            })
            .map_err(|_| Error::new("backend_unavailable"))?;
        match receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.jobs = None;
                Err(Error::new("timeout"))
            }
            Err(_) => {
                self.jobs = None;
                Err(Error::new("backend_unavailable"))
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Slow;
    impl Adapter for Slow {
        fn interface(&self) -> &'static str {
            "CacheStore"
        }
        fn name(&self) -> &'static str {
            "slow"
        }
        fn operations(&self) -> &'static [&'static str] {
            &["get"]
        }
        fn call(&mut self, _: &DomainId, _: &str, _: &Value, deadline: Instant) -> Result {
            std::thread::sleep(std::time::Duration::from_millis(80));
            crate::backend::checkpoint(deadline)?;
            Ok(Value::Null)
        }
    }
    #[test]
    fn stalled_callback_times_out_and_is_quarantined() {
        let mut callback = Callback::new(Box::new(Slow)).unwrap();
        let d = "default".parse().unwrap();
        let start = Instant::now();
        assert_eq!(
            callback
                .call(
                    &d,
                    "get",
                    &Value::Null,
                    start + std::time::Duration::from_millis(10)
                )
                .unwrap_err()
                .reason,
            "timeout"
        );
        assert!(start.elapsed() < std::time::Duration::from_millis(60));
        assert_eq!(
            callback
                .call(
                    &d,
                    "get",
                    &Value::Null,
                    Instant::now() + std::time::Duration::from_secs(1)
                )
                .unwrap_err()
                .reason,
            "backend_unavailable"
        );
    }
}
