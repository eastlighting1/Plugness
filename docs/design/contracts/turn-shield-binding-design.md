# Required binding before production Shield flag propagation

Status: committed receipt and session-mode transport binding implemented; full
production execution boundary remains incomplete. WBS 3.6.2.3 / 3.7.

Admitted::prepare_turn_input now seals its own evaluated and committed input.
Private fields retain the admission identity (unique even for a repeated load of
the same snapshot), database path, snapshot/session/task/attempt/epoch, checked
input and exact audit sequence/hash pairs. It has no public constructor, Clone,
Debug or deserialization. Validation checks the retained audit records even when
payload retention is hash_only, and rejects missing/corrupt records, another
database/admission or an inactive attempt. The path is the opened SQLite path,
not an OS file-ID guarantee against privileged database replacement. Lease checks
use the captured check clock; current-time progress/admission gates remain due.

The internal session sender consumes this object and sends its exact text.
Existing Tracker/request correlation binds the resulting server turn. Session
decisions revalidate the receipt and supplied Store, require matching attempt,
and latch the committed flag monotonically until terminal/close. A caller may
raise the flag conservatively but cannot lower it. External-result classification
and trusted provenance for such raises remain separate work. Legacy scoped
approval integrations still accept caller environment evidence; they have not
been converted to the protected session path.

The current public HostEnvironment carries a caller-supplied shield_flag. Merely
adding a new checked-input method would leave the old accepting path usable.
Production Owner paths must obtain the flag from their current turn instead.

The required chain is: Pinned/Admitted-selected Shield evaluation and committed
audit, then one local turn/start request, then a validated server thread/turn ID.
A sealed non-clone receipt must bind database identity, snapshot, Domain, task,
session, attempt, epoch, input digest/byte count, captured revision, verdict and
audit sequence/hash. A bare public Store::apply_input_gate result is not enough:
its caller can select a different Config to construct CheckedInput.

Owner must consume this receipt once, compare it with the exact outgoing input,
and associate it with the connection generation and generated request ID before
sending. Tracker's validated start response/notification supplies server identity.
A mismatching later response, inactive turn or callback from another turn refuses
the request. Missing/blocked evidence never produces a start or an allow.

An active turn's flag is monotonic: further flagged external data can set it but
a later pass cannot clear it. A new turn can reset it only after prior terminal
state and a newly committed input check. Close/reconnect invalidates receipts;
crash recovery cannot infer a flag from the latest arbitrary Shield record.
Hash-only retention does not prevent an in-process receipt from retaining its
committed audit hash, but durable recovery requires a separate verified design.

Both current Owner entry paths, including legacy start(scope), need this binding
or restriction to test-only use. Existing callers and synthetic fixture tests
must be migrated together. The raw turn sender remains test-only until the other
progress gates, config_applied ACK ordering, usage accounting and cleanup are
connected. A Shield receipt alone must never become full execution permission.
