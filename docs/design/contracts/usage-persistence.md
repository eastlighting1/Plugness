# Turn usage persistence

`usage_store` supplies a trusted core persistence primitive for DR-BUD-09 and
RT-TRN-07, within Budget/Ledger implementation. It does not authenticate a host
usage report, authorize a turn, claim a task, enforce a Budget cap, or prove that
all host usage has been captured.

`Store::start_usage(domain, &StartUsage, secrets)` receives task/attempt/expected
session identifiers, a task-global turn number, clock, model, price-table version,
price table, input byte count and applied Live revision. The stored attempt must
match those bindings. Within an IMMEDIATE transaction the next turn must equal
the task's prior maximum plus one, including prior attempts, and no incomplete
turn for the task may exist. An incomplete usage row and masked `host_event`
`usage_start` are committed together. Duplicate start is refused; it does not
reconstruct a handle or erase an existing row. New start events carry
`accounting_schema:1`, the complete numeric selected price basis and its
canonical digest. This uses the existing Trail payload, without a schema-3 DB
migration.

The returned opaque `PendingUsage` retains selected numeric prices, output-token
bound, input byte count and immutable identity. It is bound to the canonical DB
path and the committed start audit sequence/hash. A matching version string
alone is not sufficient evidence that two price tables are identical. The handle
pins the actual selected prices used for this turn, even if the caller later
changes the table. The version is persisted as accounting metadata; this is not
yet publication of `price_table_version` in a complete Run Fingerprint.

`Store::finish_usage(domain, &PendingUsage, reported_tokens, clock, secrets)`
computes integer micro-USD with the shared Budget arithmetic. Complete reported
counts retain their values. Missing reports use the conservative input-byte /
output-bound estimate. A missing model uses the selected conservative price
fallback. The final estimated flag is the OR of usage estimation and price
estimation; a cost based on fallback prices is never presented as measured.
Individual persisted counts and timestamps must fit canonical safe integers,
even when a zero price would make the resulting cost small.

The complete row and corresponding audit event commit atomically. Missing usage
creates `usage_unknown` with turn and estimated micro-USD; reported usage creates
`host_event` `usage_end`, including the estimated status when prices were inferred.
A failed row write or audit append leaves the turn incomplete, so usage totals
continue to fail closed. The borrowed pending handle can be retained for a retry.
An exact completion replay through the successful handle returns the stored result without another event;
a conflicting replay is rejected. `RecordedUsage` exposes `applied`,
`cost_micro_usd`, `estimated` and optional `trail_seq`.
Replay compares the original report/absence and derived values; a later valid
retry clock does not replace the stored end time. Finish may run after the
attempt has ended, because it accounts for a turn started while that attempt
was active. This is not permission to start another turn on a closed attempt.

Prompt text is not accepted or persisted; only its caller-measured byte count is
used. Audit values are masked through the supplied secrets. Stored relational
identifiers remain their exact values so masking cannot change database identity.
This does not establish that the caller supplied the complete secret inventory
or that the input-byte count/report came from an authenticated host adapter.

A crash or dropped `PendingUsage` leaves an incomplete turn that blocks further
starts and aggregation. `Store::recover_usage(domain, &RecoverUsage)` accepts
task, attempt, expected session and turn identifiers, and can rebuild a pending
handle only from an incomplete matching row and exactly one verified matching
schema-1 start event. It checks stored identity, start metadata, byte count,
numeric price basis and its canonical digest. Recovery does not accept new
prices or guess an estimate. Legacy, redacted, masked required evidence,
ambiguous or malformed audit evidence is refused. Losing required start evidence
therefore still leaves a blocked turn requiring an explicit future repair path.
The read transaction considers at most 256 matching-envelope `host_event`
records at the stored start time, with at most 64 KiB per payload. Exceeding
either safeguard refuses recovery rather than returning a partial search result.
An authentic optional `clock_regressed:true` marker remains acceptable.

Recovery is read-only; the recovered handle must still be passed to finish.
Multiple recovered handles do not grant multiple completions. Once one finishes,
another handle conservatively reports a conflict even for the same report;
the same successful handle retains its exact-replay behavior. Recovery does not
reissue handles for already-complete rows or automatically resolve a crash after
completion commit but before the caller observed success.

The canonical DB path is a process-local binding, not an OS-level defense
against a privileged actor replacing or editing the database. Individual record
hash and payload-digest verification is not an independently anchored chain
attestation. Start-audit binding does not turn arbitrary direct SQL access into
a trusted host channel.

The host adapter must distinguish complete reports from partial reports: unknown
counts must not silently become zero-valued measured counts. Actual turn dispatch,
stop-on-accounting-failure behavior, checkpointing, metrics publication, Budget
scope authorization and Dispatcher claims remain separate integration work.
