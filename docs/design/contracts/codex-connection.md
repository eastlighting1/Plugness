# Codex connection state

Pure `codex_connection::Connection` implements New → AwaitInitialize →
AwaitInitializedWrite → Ready → Closed around validated `codex_wire` messages.
It performs no process launch, I/O, timeout scheduling, approval, host action,
or reconnection. A new connection requires a new instance.

The initialize request uses integer ID 1, clientInfo name/version and explicit
experimentalApi=false. No other client request is generated before a matching
successful initialize result and the caller's mark_initialized_sent confirmation
after writing initialized with empty params. Repeated initialize is rejected.
Caller write/transport failure must close the connection; do not mark success
before the notification is actually written.

Result validation follows stored codex-0.118.0/schema/v1/InitializeResponse.json:
codexHome, platformFamily, platformOs and userAgent are required strings.
codexHome must be lexically absolute in Unix or Windows form; this does not
prove normalized/canonical filesystem identity or project isolation. Unknown
result fields are retained, consistent with the open exported object schema.
No tools/capability report is inferred from handshake success. The export has
no full tools-loaded message; mcpServerStatus/list is not a builtin tool report.

Ready client requests receive monotonically increasing integer IDs from 2.
At most 256 client requests are pending; this and 256-byte name/version/method
bounds are local safeguards, not server schema limits. Responses consume only
their matching pending ID. Duplicate/unknown IDs or invalid initialize results
close the connection. Initialize RPC errors close and return the unchanged
RpcError code/message/data/extra. Normal correlated errors remain response
events, preserving all error data for the adapter to interpret.

Server requests are surfaced with their original IDs, even during handshake;
the adapter must deny unsupported/premature actions and send a same-ID response
(IF-HOST-26). No request is auto-approved. Notifications never cause response
generation. Server pending tracking, serverRequest/resolved handling and
same-ID replies remain adapter responsibilities, independent of client pending
correlation. Envelope validation and bounded frames belong to codex_wire before
receive; outbound encoding/size validation is also required before transport.

IF-HOST-31..35 are not execution features of this module: one-time approval,
Item versus Turn completion, stop confirmation, shield-checked steering,
reconnect reconciliation, and lossless host error event recording require the
consumer. Ready indicates protocol handshake only, never permission to execute.
