# Connection-scoped approval pending ledger

`codex_approval_pending::Ledger` tracks already parsed `codex_approval::Parsed`
callbacks for one connection. Create a fresh ledger only for a new connection;
the owner must bind that connection to its session, pinned snapshot and runtime
generation. This module does not authenticate those bindings or grant approval.

`register` retains the exact parsed request. Duplicate typed RPC IDs are rejected
both while pending and after completion or server resolution. Integer 1 and
string "1" remain different IDs. No tombstones are evicted: reaching the local
4096 lifetime-ID bound rejects further registrations. Tombstones retain the
thread ID (already bounded to 4096 UTF-8 bytes by Parsed) together with the typed
RPC ID, not the full callback payload. Other local bounds are
256 pending callbacks, 16 MiB serialized decision-input bytes, and 4096 bytes
for string IDs. Incoming envelope bounds still belong to codex_wire/Parsed.

`get` exposes the retained identity and payload. `complete(expected)` compares
the entire Parsed value, including thread, turn, item, approvalId and params,
then removes the pending callback exactly once. Call this before a final reply
is sent; a failed/ambiguous write must not automatically restore or retry the
callback. Consuming an entry is not an authorization or Trail-record receipt.
The facade must separately commit and bind its decision before responding.

`resolve_notification` accepts only a validated serverRequest/resolved
notification with requestId and threadId, as declared by the stored Codex
0.118.0 v2/ServerRequestResolvedNotification schema. The thread must match the
retained callback and the ID must match with its original type. Mismatches and
malformed notifications do not consume entries. First pending cancellation
returns Some(Parsed); matching late or repeated resolution after completion or
cancellation returns None without reopening the callback. A mismatched thread
returns IdentityMismatch even for a tombstone; an unknown typed ID returns
NotPending. Unknown extra fields remain compatible with the open schema.
The stored schema and IF-HOST-31 do not constrain notification ordering relative
to the client's response, so late resolution is supported without claiming a
real-server observation of its timing.
No response is generated for this notification, and cancellation of a callback
does not imply host Item completion (IF-HOST-26/31).

`close` discards pending payloads and permanently disables registration, lookup,
completion and resolution. It performs no I/O, host cancellation, approval,
expiry, or automatic reconnect. Read-only status counters remain available.
