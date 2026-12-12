# Persisted Budget wait expiry

`Store::expire_budget_wait(domain, &ExpireBudgetWait, secrets)` handles the
stored deadline branch of RT-LDG-24/32 for `waiting(budget_exhausted)`.
The request supplies task ID, expected epoch, clock and applied revision.
There is no current Budget configuration or replacement timeout parameter:
expiry is determined only by the deadline already stored when waiting began.
This prevents later configuration changes from silently extending that wait.

Within one IMMEDIATE transaction the method verifies Domain/task/epoch, the
waiting reason, stored deadline and matching lease evidence. Lease expiry does
not prevent a timeout: an already expired lease still needs an atomic release.
Missing, ambiguous or inconsistent lease history and malformed deadline evidence
are refused rather than guessed. The stored attempt is identified from database
evidence, not a caller-supplied session identity. One active attempt binds the
event's session/attempt; no active attempt is allowed and yields a task-only
event. Multiple active attempts are ambiguous and refused. Already-ended
attempts are not reopened or reclassified.

Before the deadline a valid Budget wait is unchanged. At exact equality or after
it, the task becomes `failed(budget_exhausted)`, waiting deadline and task lease
fields are cleared, and the matching lease history is released. The masked
`state_transition` and all changes commit together; failure to append the audit
rolls everything back. `WaitExpiration` exposes `changed` and optional Trail
sequence. A repeated call for the already Budget-failed task is an unchanged
result without a second audit only when no open lease or pending task approval
remains. Unsettled evidence is refused, not reported as a clean repeat. Other
states, reasons or epochs are conflicts.
Two concurrent Store calls therefore produce one change and one unchanged result.

Pending approvals bound to this task are settled in the same transaction using
the existing verified approval lifecycle: already-expired requests become timeout,
and still-pending live requests become cancelled. Other task/unbound requests are
untouched. The operation is bounded to 1,000 settlements; unsupported approval
kinds, malformed creation evidence, overflow or any settlement-audit failure
roll back the entire timeout, including prior settlements in the batch.

Attempts retain their existing ended/outcome values. The method does not prove
host process exit, stop the host, emit host-facing controls,
perform retry policy or clean a Workcell. This is the persistence portion of the
Budget deadline path, not completion of every T20/host-driver side effect.
The driver must later observe termination and use the attempt completion path.
No waiting-to-running transition, approved raise, daily rollover recovery,
queued claim or turn admission is supplied by this operation.

Real SQLite tests cover before/exact deadline, an expired lease, idempotent and
concurrent expiry, stale identity/state, malformed deadline/lease evidence,
audit failure rollback and preservation of the unended attempt. No test relies
on current Budget limits or configuration to determine the timeout.
Approval fixtures use actual Ask decision and request audits, and verify both
own-deadline timeout/cancellation and rollback after an earlier settlement write.
