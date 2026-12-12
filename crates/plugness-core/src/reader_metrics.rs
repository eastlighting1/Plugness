//! Per-thread observed file-open counters, suitable for request-local deltas.
//! Counts successful content opens in the core source/artifact readers, not
//! filesystem metadata calls or unobservable reads inside frontend processes.
use std::cell::Cell;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    pub source: u64,
    pub artifact: u64,
}
thread_local! { static READS: Cell<Reads> = Cell::new(Reads { source: 0, artifact: 0 }); }
pub fn snapshot() -> Reads {
    READS.with(Cell::get)
}
pub(crate) fn source() {
    READS.with(|v| {
        let mut n = v.get();
        n.source = n.source.saturating_add(1);
        v.set(n);
    });
}
pub(crate) fn artifact() {
    READS.with(|v| {
        let mut n = v.get();
        n.artifact = n.artifact.saturating_add(1);
        v.set(n);
    });
}
