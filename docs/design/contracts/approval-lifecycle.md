# Approval decisions, timeout and cancellation

decide_approval accepts an opaque operator authorization context and an
Approve/Deny choice. Issuing authority and live original connection are
revalidated, and guards stay held across the synchronous SQLite commit.
Unauthorized calls produce no approval_decision or state mutation. Pending CAS
selects one winner; repeated/racing decisions fail. At/after expiry the outcome
is timeout with actor plugness, even for an operator Approve. Successful
approve/deny uses actor operator. Failed audit writes roll back the decision.
This stores a human decision; it does not consume a grant or send acceptance.
Protected token publication and IPC routing remain unimplemented.

consume_ask_approval is limited to the originally held Ask. It checks the
expected subject and approved/unconsumed/unexpired state, verifies creation
evidence and exactly one subsequent operator approval audit, then performs
approved-to-consumed CAS in an IMMEDIATE transaction. Audit actor/decided_by,
outcome, time, subject, session/task/attempt and revision must match. Commit
precedes returning a Consumption with private fields and no Clone. Repeated
or concurrent consumption cannot return a second successful result. The DTO
is not a transferable host permission; the driver must bind the original
connection/callback and perform its single response internally.

No consumed approval_decision event is added: Annex E's outcome set excludes
consumed, and A3/E specify the consumed timestamp/state CAS. Existing approval
audit evidence remains unchanged. HashOnly/removed operator evidence cannot
prove approval here. Consumption failure rolls back and grants nothing. A crash
after consumption cannot be repaired by resetting the request for blind replay.
This does not provide rollback-tamper detection for the mutable approvals table;
trusted store access and recovery remain separate boundaries.

Live changes require consumption after successful Live writes under their own
lock/history protocol, and Claude retry grants require separate tuple matching
and grant_ttl. Neither is implemented by this original-Ask API. Current Policy,
Live stop/Shield gates and host response after human approval are enforced by
the Codex approval owner; other host drivers still need their own integration.

inspect_ask_approval validates the exact Ask subject, creation record, clock
and terminal audit in an IMMEDIATE transaction. Pending expiry commits timeout
and its audit. An approved-but-expired row remains approved, with expired=true;
observation never consumes it. Consumed rows refer to their original approved
audit. Inspection returns status and audit sequence, never permission.

`expire_approvals` selects pending rows with expires <= supplied clock.
`cancel_session_approvals` selects pending rows of the exact Domain/session.
Both process bounded batches (1..1000 rows) ordered by expiry and ID in an
IMMEDIATE transaction. `remaining` reports eligible rows after that batch;
the runtime must repeat until false before claiming all requests are settled.
This is a transaction-time observation. Session teardown must first prevent new
request creation; another transaction can otherwise create a later pending row.

Every selected row is checked against its verified creation audit: kind,
ID, subject digest, summary, timestamps, session/task and actor. Pending-state
consistency includes no prior decision/consumption. The update compares the
pending state and appends approval_decision in the same transaction. Actor and
decided_by are plugness. These automatic settlement methods accept no arbitrary
actor string, approve transition or permission receipt.
Cancellation is a trusted in-process runtime API, not an authenticated IPC
command. An external session selector must pass owner/operator authorization
before this method is exposed. Record checks are not a full-chain proof.

Cancellation before expiry yields cancelled; at/after expiry timeout takes
precedence. Concurrent sweeps/cancellation serialize and cannot append duplicate
terminal outcomes. Terminal rows are excluded. If any update or audit append
fails, the entire batch rolls back. Missing/corrupt creation evidence is an
error, not assumed permission or successful cancellation. Outcomes include
only committed audit sequences.

cancel_bound_approval also checks the runtime callback's exact subject digest.
For an already Timeout/Cancelled request it reuses the existing outcome only
after verifying creation metadata and exactly one matching automatic decision
audit (subject, outcome, actor, time, session/task/attempt). This makes external
sweeps and owner teardown idempotent without inventing a new decision. Approved
or Consumed rows are not accepted as cancellation success or permission.

create_ask_approval reuses this transaction primitive when an idempotent retry
encounters an expired pending request: it commits timeout and its audit, then
returns approval_expired. A later retry sees the terminal row; it never resets
expiry or creates a new pending request for the same source decision. Failure
to store the timeout leaves the transaction rolled back and returns the store
error. This intentionally distinguishes a persisted timeout denial from an
uncommitted storage failure.

These operations take validated caller-supplied epoch milliseconds. Clock
regression before creation is an error. Scheduling monotonic waits/one-second
sweeps, closing pending host callbacks, runtime stop flags and session teardown
are separate integration work. A DB transition alone does not send a host
response. Secure token publication, IPC routing, Live/retry grants and the
production session driver remain unfinished. Operator authentication cannot be substituted
with an actor label or these informational result structs.

Tests use real SQLite and Trail records for expiry boundaries, limits and
remaining, Domain/session isolation, timeout precedence, duplicate prevention,
concurrent expiry/cancel, creation-audit mismatch and batch rollback after a
later audit INSERT fails.
