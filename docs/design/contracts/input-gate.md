# Persisted user-input Shield gate

`turn_shield::CheckedInput::prepare` assembles the user input and captured steering
internally, binds the selected Shield configurations to the observed catalog, and
checks the entire assembled text. It aggregates block over flag over pass. An
empty selected Shield set yields pass, not evidence of external-input coverage.
Classifier answers remain supplied data; no backend or deadline proof is added.

`Store::apply_input_gate` accepts that opaque checked input and a trusted caller's
task, attempt, session, epoch, lease owner, clock, timeout, and payload policy.
Within one immediate SQLite transaction it verifies a running task, the exact
active attempt and contract version, an unexpired task lease, and exactly one
matching open lease-history row. Stale or inconsistent ownership fails without
audit or state changes. This API is not operator authentication or a dispatch
capability and does not independently load a pinned snapshot.

Every selected assessment produces a `shield` Trail event; an empty selection
still produces an aggregate record. Pass and flag keep task state unchanged but
must commit their audits. Block commits `waiting` with reason `input`, deadline
`clock + waiting_timeout_ms`, and the state-transition event in the same
transaction. The lease remains held and the attempt remains open. No host
termination, attempt outcome, eventual timeout handling, or input replacement is
inferred. A repeated call after the transition is refused; this API is not an
idempotency layer for repeated pass/flag calls.

Shield records contain source, direction, result, rule IDs, `score_milli`, original input
digest and byte count, captured revision, and Shield identity. Full mode stores
the assembled body with credential masking. Redacted mode omits the body.
HashOnly stores a null payload and the digest of the full masked payload, as
required by RT-TRL-07/08; no plaintext body or payload metadata is retained there.
The returned sequence list orders Shield records before the optional transition.
Failure of any insert or transition rolls back the entire batch, including a
state update made before a failed transition audit.

This gate has no usage/cost dependency: an incomplete usage row does not prevent
recording a Shield check. Passing it does not satisfy Budget, no-progress, policy,
approval, or host enforcement gates, and delivery still requires the caller to
honor the committed verdict. Real SQLite tests cover pass/flag audits, block and
lease retention, stale ownership, second-audit and transition-audit rollback,
incomplete usage, and retention with secret masking.
