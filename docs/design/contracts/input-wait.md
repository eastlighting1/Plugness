# Persisted input-wait expiry

`Store::expire_input_wait` accepts an `InputWaitExpiry` containing task ID,
expected epoch, current clock, and applied revision. It evaluates the stored
`waiting(input)` deadline, independently of the current Shield configuration or
any caller-provided timeout. Before the deadline it validates the persisted
state and returns an unchanged result. At or after the deadline, one immediate
transaction changes the task to `failed(input_timeout)`, clears its deadline and
task lease, releases the matching lease history, and appends a transition audit.
An already expired lease does not postpone a valid timeout.

The transaction validates task/lease evidence and the optional active attempt.
It preserves attempt end/outcome: timing out a wait does not prove host exit.
When the attempt has already ended, the transition audit is task-bound without
inventing an active session or attempt. Stale epochs, other states/reasons, and
malformed deadline or lease evidence fail without mutation.

Pending task-bound approvals are settled in the same transaction using the
existing approval lifecycle verification: already expired approvals become
timeout; other pending approvals become cancelled. Unrelated approvals remain
unchanged. An audit failure rolls back all approval settlements, task changes,
and lease release. A clean repeated `failed(input_timeout)` request is unchanged
and appends no duplicate audit; remaining pending approvals or an open lease
prevent a false clean-repeat result.

This is a trusted-core persistence operation, not an authorization grant, host
termination routine, resume driver, or approval client. It neither rereads Shield
rules nor claims a complete runtime timeout scheduler. Real SQLite tests cover
deadline boundaries, expired leases, preserved attempts, stale evidence,
concurrent single-winner expiry, approval settlement, and whole-transaction
rollback.
