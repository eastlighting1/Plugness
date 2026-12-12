# Codex single-owner approval transport

`codex_approval_transport::Owner` owns one Process, initializes its protocol
connection internally, and retains one immutable admitted Scope and pending
ledger. There is no process extraction/replacement, raw-send or arbitrary
client-request API. In particular command/exec, file/config writes and turn
commands cannot bypass decision recording through this owner.

Only requests received from that process can register as pending. Parsed
callback thread/turn must match the trusted driver scope; every subsequent
decision checks original typed RPC ID/method/params, configured tool, host,
phase and pinned admission identity. Unknown/malformed approval envelopes and
scope mismatch receive a bounded same-ID RPC error before connection closure.
Duplicate registration and protocol errors close the connection.

`decide` invokes Scope.record internally; it does not accept externally
constructed decision receipts. Allow requires committed sequence and no
diagnostic. A failed Trail write yields decline, never accept. Ask is retained
without reply or repeated recording; extension/recovery pending states emit no
reply and may be retried after their prerequisite work. A waiting Ask remains
pending until a verified durable operator decision exists.

For an approved request, decide evaluates the original callback again through
the pinned Scope and fresh Live/Policy/Shield gates. A denial declines without
consuming the approval. Allow, or an Ask with exactly the same rule/reason/stage
basis, consumes the subject-bound approval in storage before accepting once.
A changed Ask basis creates a new request and leaves the old approval unused.
This full-basis comparison is a conservative implementation policy: approval
does not cover newly introduced obligations. Recovery/extension waits retain
the original binding. Expired or denied approvals decline; consumed approvals
cannot be replayed. Recheck or consumption failures never produce acceptance.

Ask creates a durable approval_request after decision commit using exact source
bindings. Effective pinned Project timeout comes from a fresh validated Live
view; an Instant deadline is fixed for that request. Read/recovery/stop/creation
failures close without approval. Known credentials mask the tool-name summary.

During human waits the caller must drive poll(Store, timeout), capped at one
second and the nearest deadline; idle is nonfatal. receive instead reports
approval_poll_required. Poll checks monotonic elapsed time before and after
events, so notifications cannot reset the deadline. Timeout commits before
decline. Resolved cancels the durable request without replying. A competing
automatic timeout/cancellation is reused only after matching its subject,
creation record and exactly one terminal audit; table status alone is
insufficient. Approved terminal rows are left approved and unused when their
callback closes; only pending rows transition to cancelled/timeout.

close_with_store commits cancellation and declines still-open Ask callbacks
before closing. After transport failure it settles retained bindings without
resending. Plain close/Drop cannot borrow a Store and leaves durable pending
rows for explicit teardown/recovery/expiry. There is no detached timer: the
production event loop must keep polling and invoke durable teardown. Poll
transport failures attempt teardown and retain any Store error alongside the
original transport error.

Final responses consume the exact pending request before bounded write/flush.
Ambiguous transport failure closes the process, protocol connection and ledger
without restoring the request or retrying. Original transport errors and sticky
cleanup failures remain visible. Direct-child cleanup does not prove process
tree termination.

Resolved notifications cancel pending callbacks without replies. Exact late or
repeated notifications for completed/cancelled ID/thread pairs are idempotent;
unknown IDs and wrong threads fail. The owner processes events serially in
observed receive order; it cannot prevent an asynchronous host cancellation
from racing a response already in flight. Host-side request correlation remains
required. Item/turn completion is not treated as approval cancellation.

Integration tests use a synthetic child and actual SQLite/snapshot files for
allow, recorded unsupported-file denial, write-failure decline, persisted Ask
and nonfatal idle, timeout decline, external sweep competition, cancellation,
request-store failure, duplicate refusal, late resolution and
connection identity retention. Feature-gated unit tests also authenticate via
a cfg(test)-only helper and exercise approved/denied replies, fresh stop checks,
input binding, consumption failure and replay. The verification script builds
the synthetic child and passes Cargo's reported executable path to these tests.
They are not actual Codex/model execution or
sandbox/inventory evidence. Authenticated startup, thread/turn creation and
reconciliation, per-kind tool mappings, Human Attach and managed-network/file
evidence are still required for production use. This owner currently binds one
driver-selected thread/turn and tool, not a complete multi-turn session driver.
