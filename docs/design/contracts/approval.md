# Pure approval values and transitions

`approval` uses Annex E 13.2.6 canonical kinds ask/live_change/reconcile and
statuses pending/approved/denied/timeout/cancelled/consumed. Strict FromStr does
not accept historical aliases. Explicit parse_external with Vocabulary::A3
converts tool_call→ask and expired→timeout; Vocabulary::C converts timed_out to
timeout. Database writes always use as_str canonical forms.

ApprovalId accepts canonical apr-positive-decimal IDs through the safe integer
limit. Per A3 DR-ATT-09 the persistence layer must allocate the suffix from the
Domain approval_request Trail sequence, not from the source decision sequence.
Summary validation counts at most 500 Unicode scalar values, not bytes; masking
the summary remains the caller's responsibility.

AskSubject binds domain, session, tool, input/snapshot digests, source decision
sequence, rule, role, task, attempt, host and phase in a canonical object with
kind=ask. Hash strings use raw lowercase hex. Nullable fields are explicit null.
The source decision sequence makes subject identity per-decision; it is not the
new approval ID's Trail sequence. The caller must construct this metadata from
a verified persisted final ask decision. The digest function cannot prove
storage integrity, final ask status, caller authentication or masking.

Record validates a strictly positive time window, safe integer millisecond
timestamps and status/timestamp consistency. respond accepts Pending only;
at clock >= expires it yields Timeout before considering approve/deny/cancel.
Otherwise it records the requested response and decision time. Terminal records
cannot be decided again. consume requires Approved, matching subject digest,
clock >= decided and clock < expires, then returns Consumed once. An expired
approved record returns approval_expired without inventing a state transition.

These functions return proposed value changes and perform no authorization,
CAS, database writes, Trail append, notifications or execution. Public Record
values are not permissions or authenticated receipts. Persistence must enforce
compare-and-set, actor authority and transaction atomicity; concurrent calls on
the same original Record do not themselves provide single-use guarantees.
The normalized consumed status is used for one-use bookkeeping, while host
approval completion/transport delivery remain separate concerns.
