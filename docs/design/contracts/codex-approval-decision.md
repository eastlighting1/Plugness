# Codex approval decision binding

`codex_approval_decision::Scope` binds a driver-selected admitted session,
thread, turn and tool mapping to the parsed callback. The expected values must
come from the trusted driver, not be copied from an incoming callback.

`record` requires the exact typed RPC ID, method and complete original params
in `Parsed::decision_input()`, host `codex`, phase `approval_request`, and the
configured tool. It then checks command evidence and invokes the admitted
session's pinned decision writer. Snapshot, Domain, session, role and task
validation cannot be bypassed by the preflight denial path.

Insufficient command evidence and unsupported file/network evidence produce
an explicit `enforcement_below_required` denial through the shared Trail
writer. Such adapter preflight denials have no evaluated stages and revision
zero as an unknown sentinel: they do not claim that Live was read. Other
decisions use the existing Live-reading decision path. Commit failure returns
deny/`trail_write_failed` without a sequence. Ask and extension/recovery pending
outcomes are preserved; none grants permission here.

This module does not authenticate IPC, bind a transport generation, consume
pending requests, send responses, or launch tools. Public returned decision
structs are not unforgeable permits. `codex_approval_transport::Owner` invokes
this boundary internally, consumes the connection-local pending request once,
and sends accept only after successful final recording. Human Attach and
file/network evidence acquisition remain unfinished.

Tests use a synthetic manifest/inventory and real local snapshot/SQLite files.
They verify committed allow/ask and original input, scope/input substitution
rejection without new rows, recorded file denial, and read-only Trail failure.
