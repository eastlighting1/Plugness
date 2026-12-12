# Configuration application audit persistence

`Store::record_config_applied` is a trusted-core audit writer. Its `ConfigApplied`
request supplies task/attempt/session, lease owner, expected epoch, clock,
revision, snapshot digest, items, an explicit typed method, and payload mode.
It validates current running-task ownership, the active attempt and contract,
and matching unexpired lease evidence in one immediate SQLite transaction.
It does not itself apply configuration or establish a host ACK.

The `config_applied` envelope uses actor `plugness`, the bound session/task/attempt,
and the supplied captured revision. Payload fields are `revision`, `items`,
`method`, and `snapshot_id`. Items contain exactly `key`, `from`, and `to`;
keys must be nonempty and unique and are sorted by bytes. Values must satisfy
bounded canonical JSON requirements. An empty item list can record an initial
baseline. Methods are the typed `runtime_change`, `resume`, or `new_thread`
variants, matching Annex E 9.2 and RT-TRN-11.

Payloads are credential-masked before hashing/writing. Full and Redacted retain
masked configuration metadata; there is no separate raw input body. HashOnly
stores null payload with the digest of the full masked payload. The returned
record exposes its sequence and hash. A failed insert leaves no record and does
not consume the next sequence. No task state or persisted application cursor is
advanced by this writer; retries are not automatically deduplicated.

The caller must establish actual application success before recording, and must
advance its acknowledged view only after a successful audit commit. Supplying
a method, snapshot, or item list is not capability evidence, approval, schema
binding, or an ACK receipt. Those checks belong to the owning driver. This
module alone does not implement a complete turn planner or authorize dispatch.

Actual SQLite tests cover envelope/payload shape, deterministic item order,
all typed methods, stale scope refusal, malformed canonical items, insert-failure
sequence preservation, empty baseline records, and HashOnly digest equivalence
to masked Full payloads. No test claims real-host application.

The Codex session Owner now stages a snapshot revision-zero baseline only after
its correlated thread/start or thread/resume response passes profile validation.
Before requesting it, the model must match the pinned Class and cwd must resolve
to the admitted workcell. Configured reasoning effort is explicitly unsupported
by this initial profile until its request/response mapping is implemented.
Caller-selected options are not treated as the snapshot baseline.

Owner::commit_thread_baseline accepts ownership/storage inputs, not an ACK,
revision or item list. It records the initial model with the actual start/resume
method and installs applied_revision only after successful persistence. Failure
closes the Owner without advancing the applied view. Its internal turn sender
requires this committed baseline and a Shield audit sequence strictly after the
configuration audit, so an earlier checked input cannot bypass the ordering.

This is the initial model baseline, not full host/Fence configuration parity or
application of current Live P2 changes. The baseline is deliberately revision 0;
current Live must still be planned and applied separately. There is no durable
cursor recovery, complete dynamic P2 application, or production sender yet.
