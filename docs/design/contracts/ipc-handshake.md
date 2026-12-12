# IPC wire and authentication gate

WBS 3.9.1, Annex C IF-IPC-04 through 08, 13 through 15: ipc_wire
parses JSON-RPC 2.0 UTF-8 JSONL with a required LF, an 8 MiB frame
limit including LF, duplicate-key rejection and explicit request/notification
distinction. An explicit null ID is a request. Unlike Codex App Server wire,
the jsonrpc header is required. Payload-bearing wire types omit Debug.

Implementation profile: raw CR is rejected, nesting is limited to 64 and
nonempty batches to 1024 entries. Numeric IDs must be exact signed/unsigned
64-bit integers; fractional/exponent and out-of-range IDs are rejected rather
than rounded. String IDs are available for other identifiers. Invalid batch
members are retained as individual errors. encode_batch_responses emits no
bytes for an empty reply list, accepts only valid responses and checks the
aggregate frame/batch/depth limits. Dispatch must suppress notification replies
and schedule batch operations. ipc_framing::Decoder now enforces the line
budget incrementally, consuming at most one frame per call and reporting the
consumed prefix. Oversize input frees the buffer and permanently closes the
decoder; partial EOF never produces a frame. The socket reader still owns
deadlines and must process/discard each returned frame before retaining more.

ipc_hello::Gate owns one authentication Connection per accepted transport.
The first successful message must be an ipc.hello request. An immutable
monotonic five-second deadline is checked on incoming messages and through
check_deadline; the transport must call that while idle or reading partial
frames. No detached timer is started. Gate close/drop revokes the connection.

Hello parameters and nested client fields are strict. Operator session fields
are rejected even when null. After structure validation, a non-1 integer
protocol returns -32011 with daemon_protocol=1 and closes; missing/malformed/
incorrect token returns -32012 and closes. Authentication uses the existing
constant-time Authority. Successful replies contain version, protocol, role,
connection ID and null Domain; secrets never appear in generated errors.

Explicit policies where the specification leaves choices: structural errors
precede version/auth errors and may be retried within the original deadline;
hello notifications never authenticate and receive no response; repeated hello
after initialization closes with -32600 for requests and silently for
notifications. Agent authentication remains unavailable and always refuses
with -32012. An agent claim never falls through to operator authentication.

ipc_handshake correlates generated responses to the original typed ID and
suppresses all notification replies. Unsolicited incoming responses close
silently because this layer issues no server requests. Its close flag must be
honored by the physical transport after bounded reply flushing. Dispatch is
only routing information: each privileged mutation must use the gate's
operator context and revalidate through its guard for the entire commit.
Authority rotation invalidates both dispatch checks and mutation guards.

This is an in-memory protocol/authentication foundation, not a running daemon.
Protected token publication, Unix socket/Windows named pipe permissions,
bounded physical read/write/close, session capability issuance and binding,
agent-role forbidden-attempt audits, complete operation dispatch and concurrent batch
scheduling remain unfinished. Unit authentication uses cfg(test)-only token
access; no production token getter or token file has been introduced. Borrowed
input params and encoded buffers can contain secrets and must never be logged.
