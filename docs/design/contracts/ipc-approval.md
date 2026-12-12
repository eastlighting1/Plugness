# IPC approval decision operation

WBS 3.9.1 / 3.6.5.4: ipc_approval::Service routes approval.decide through
ipc_handshake and the per-connection Gate, then calls the guarded transactional
Store API. The service receives its selected Domain, clock and secret inventory
from its trusted owner; none is accepted from request params. One service binds
one Domain. Cross-Domain discovery/routing remains unimplemented.

Only request_id, decision (approve/deny) and optional string reason are accepted.
Unknown fields, malformed IDs, null/wrong-type reason and wrong decisions return
-32602. Unauthenticated/rotated connections cannot mutate storage. Unknown
methods return -32601. Authorized notifications execute the operation but never
return a response, including on errors. Replies preserve the original typed ID.

Successful mutation returns the Annex C schema-1 operation envelope with
request_id, status and committed trail_seq. Timeout uses C's timed_out spelling,
while storage retains timeout. Unknown and already-decided IDs return normal
result envelopes with PLG-9041/9042 diagnostics, not JSON-RPC protocol errors.
Internal storage/evidence failures return -32603 with constant internal_error;
raw database/path/credential text is never copied into responses.

OperatorRequest extends the lifecycle API with an optional human reason and
the known secret inventory. Masking runs inside the authorization guard before
mutation. The masked value is stored as operator_reason on the same atomic
approval_decision event; the field remains an operator note even if expiry
causes the automatic timeout actor. The existing decide_approval API delegates
without a note. Audit insertion failure rolls back both state and note.
As with other Trail writers, the trusted caller must provide the complete known
secret inventory; this is not automatic PII classification or secret discovery.

Tests use actual SQLite and in-memory authenticated gates, not live IPC.
Protected token publication, physical endpoint permissions/read/write/close,
agent credentials and forbidden-attempt audits, CLI/Notifier,
all remaining catalog operations and cross-Domain routing remain unfinished.
The approval mutation stores a human decision; it never executes the host tool.

approval.list is now also routed through the operator gate. Optional status is
pending (default), approved, denied or timed_out; optional session is validated
against the current internal session-name type. Domain is service-owned. A
Deferred read transaction holds one SQLite snapshot and the authorization guard
through result construction. It verifies creation/terminal audit evidence and
reconstructs the source AskSubject before returning tool, masked summary and
stored creation/expiry milliseconds. Missing/retained-away evidence or
unsupported non-Ask kinds fail rather than inventing fields. Listing never
expires approvals, consumes grants or appends events, even on a readonly Store.

More than 1000 matching rows or the bounded encoded result budget yields
-32015 ipc_busy without partial results. Actual response-ID size is included
in the service's final list-response validation. The connection driver applies
the final aggregate bound for batches. Pagination and non-Ask listing remain
unfinished; the cap is an explicit implementation limitation.
