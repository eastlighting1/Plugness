# Apply process lock (internal contract)

`apply_lock::acquire` exclusively locks the persistent project-local file
`.plugness/state/apply.lock` using fs2 0.4.3 (`flock` on Unix and Windows file
locking). The dependency avoids requiring the Rust 1.89 standard-library locking
API while the workspace declares Rust 1.85. No unsafe code was added locally.

The path and immediate `Busy` policy are implementation choices, not SRS-defined
apply parameters. The Live Config `.plugness/live/.lock`, two-second timeout and
PLG-9047 are separate contracts and are not reused here.

Read-only preparation does not acquire the lock. Confirmed transaction execution
acquires before rechecking old applied bytes, and holds through target backup,
replacement and final record commit. A waiting prepared proposal must pass the
same stale-record/target checks when it later obtains the lock.

The file is never removed or replaced by the lock implementation. Its existence
does not mean a process owns the lock. Closing the sole owning handle or process
termination releases OS ownership, so PID/age-based deletion is unnecessary.
Normal returns and errors release through guard drop. The guard does not duplicate
its file handle. These are cooperative locks: unrelated programs are not prevented
from changing project files, and static path checks are not a hostile filesystem
race sandbox. Lower-level backup/file helpers do not independently acquire this
lock; writes must be routed through the transaction coordinator.

Windows verification includes actual child-process contention, forced kill and
wait followed by reacquisition, normal stdin-triggered release, persistent-file
identity, lock coverage through commit and stale prepared-writer rejection.
Linux process behavior has not been executed in this environment.
