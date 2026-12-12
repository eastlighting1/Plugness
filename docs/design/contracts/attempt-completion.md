# Attempt completion persistence

This primitive addresses RT-LDG-31's write-once `attempts.ended` and `outcome`
within Ledger WBS 3.5.1, and provides a prerequisite for Session Volume
WBS 3.6.4.2 and session orchestration WBS 3.7.1. It records an observation supplied
by trusted core code. It is not a host-exit detector, authenticated agent command,
resume claim or task-state transition.

`Store::finish_attempt(domain, &FinishAttempt, secrets)` accepts task ID,
attempt ID, expected stored session ID, `Outcome` and clock. These identifiers
must match the actual stored row. `Completion` exposes `applied`, authoritative
`outcome`, `ended` and optional `trail_seq`. The first successful write returns
its audit sequence; a repeated completion returns `applied=false` and no new
audit sequence.

The attempt identity is selected from the stored Domain-scoped row. Task,
session and host bindings for the completion audit are taken from that row,
not separate caller claims. A positive completion changes `ended` and `outcome`
together and appends the corresponding `host_event` in one IMMEDIATE writer
transaction. A failed update or Trail append commits neither. The clock must be
representable by canonical safe integers and cannot precede the stored start.
The start-time check applies to a first write; a duplicate returns the already
stored end without substituting its supplied clock. Every supplied clock must
still be nonnegative and canonical-safe. Malformed stored identity or
inconsistent ended/outcome evidence is rejected, including embedded NULs and
invalid host/fingerprint fields.

The first write uses a compare-and-set requiring both ended/outcome to remain
NULL. The masked `host_event` has event `attempt_end`, actor `plugness`, and
Live revision zero. This does not claim that a fresh Live policy evaluation
occurred. No IPC route exposes this persistence operation.

RT-LDG-31 explicitly makes a second end a no-op. A duplicate, even one requesting
a different outcome, must preserve the original completion and add no new
completion event. This dedicated completion operation follows that requirement;
it is not Annex C's general `attempt.update` patch operation, whose already-set
outcome is described as a conflict.

The closed outcomes are `submitted`, `aborted` and `lost`. DR-INS-04 assigns their
meaning: submission received before exit; exit after stop/cancel; or other exit.
The persistence operation does not independently prove those observations.
Classification and actual process-absence evidence belong to the future trusted
host driver. Merely supplying an enum does not prove that a host has stopped.

No task state, lease, retry count, retry delay, `not_before`, Workcell, checkpoint,
approval or host process is changed. In particular, recording `lost` does not
perform T21 (`running -> queued`): RT-LDG-25 also requires confirmed process
absence and retry checks. Likewise, completion alone does not claim a queued
resume. RT-LDG-05 claim remains pending until actual effective Domain concurrency,
Budget headroom and delegated start-policy evidence can be checked transactionally;
caller-supplied `budget_ok` or `policy_ok` booleans are not substitutes.
