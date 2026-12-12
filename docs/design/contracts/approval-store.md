# Pending Ask persistence

`Store::create_ask_approval` implements the pending-request storage portion of
WBS 3.6.5.4. It grants no permission and does not authenticate an operator.

The caller supplies a committed decision sequence and expected Domain/session,
tool, original input digest and snapshot ID. The store loads and verifies the
actual decision record inside an IMMEDIATE transaction. It requires a full
payload with decision=ask and exact bindings; a forged public RecordedDecision,
missing record, non-decision event, allow/deny or removed/HashOnly payload is
insufficient. Task and attempt come from the hashed event envelope (where
decision_record writes them), not invented fields in its payload.

The subject digest binds Domain, session, task/attempt, role, host, phase, tool,
input digest, snapshot, rule and source decision sequence. Source sequence
distinguishes repeated calls with otherwise identical inputs. A retry of the
same decision retrieves its existing approval without resetting summary or
expiry, and never creates a fresh pending request for a consumed/decided one.
Expired pending retries atomically record timeout through approval_lifecycle,
then return approval_expired rather than revive the request. Bounded explicit
expiry/cancellation batches are available; runtime sweep scheduling is pending.

An approval ID is apr-<approval_request Trail sequence>, not the source decision
sequence. The approval row and approval_request event commit atomically in one
writer transaction. Failed insertion/append leaves neither part. Existing
approval metadata is compared with its verified request audit record. This is
individual-record integrity checking, not a full-chain or external authenticity
proof. Returned status is informational: Approved/Consumed rows are not checked
against operator decision audits by this creation API and must not be treated
as permission receipts.

The complete supplied summary is masked with known credentials before the
500-Unicode-character bound is checked. No truncation happens before masking.
DB, Trail and returned summary use the same masked string. PII classification,
summary composition, known-secret acquisition and Notifier delivery are
separate work. The creation API explicitly requires retained decision evidence;
support for creating from HashOnly records needs a trusted internal capability
or another durable binding and is not silently inferred.

Storage follows existing Annex E 13.2.6/0001.sql canonical vocabulary:
ask/live_change/reconcile and pending/approved/denied/timeout/cancelled/consumed,
with integer milliseconds. The pure approval module exposes explicit A3/C alias
conversion; database aliases are not accepted. Only Ask creation is implemented
in this store, not Live-change or reconcile request lifecycles.

Clock and timeout are supplied by the runtime, range/overflow checked, and
expiry is fixed at creation. Admitted timeout resolution and the Codex owner
now provide effective Live timeout, monotonic waits and request/timeout/cancel
wiring. approval_lifecycle provides guarded operator decision CAS. Secure token
publication, IPC routing, single-use consumption, CLI and Notifier remain
required. None of the public pure records, transitions or returned DTOs is an
execution permit.
