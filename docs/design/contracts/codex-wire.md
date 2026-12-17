# Codex App Server wire envelopes

`codex_wire` implements pure single-frame JSONL parsing and encoding for Annex C
7.3 IF-HOST-24/26. It performs no process launch, I/O, initialization handshake,
request scheduling, response correlation or method-specific payload validation.
The receive loop must answer requests with the same `Id`, and must not answer
notifications. `Message::id()` is `None` for notifications. IF-HOST-25 ordering
belongs to a separate connection state machine.

The envelope shapes were checked against the stored Codex 0.118.0
`schema/JSONRPCRequest.json`, `JSONRPCResponse.json`, `JSONRPCError.json` and
`JSONRPCNotification.json` under `Implement/tracking/host-probes` (in the [verification evidence asset](https://github.com/eastlighting1/Plugness/blob/v0.1.6/docs/history/verification/0.1.0.md)). These schemas
define RequestId as a string or signed int64, without a minimum: negative IDs
are preserved, not incorrectly restricted to nonnegative integers. Null, float
and out-of-i64 numeric IDs fail. Params are optional and arbitrary JSON. Result
may be null. Error requires signed int64 code and string message, with optional
arbitrary data. Request trace follows the stored nullable W3C context shape.

Parsing rejects the `jsonrpc` header, ambiguous request/response shapes, a
response containing both result and error, duplicate members at any nesting
depth, invalid JSON, multiple physical lines, and non-object envelopes. Stored
schemas do not close additional properties: nonconflicting extras are retained,
including error extras. Method names are strings without invented method-name
or minimum-length restrictions. Method payload schemas remain a separate layer.

The implementation bounds one frame to 1 MiB including an optional terminator
and 64 container levels. These are local defensive limits, not claims about
Codex protocol maxima. `parse_line` accepts an unterminated frame or LF/CRLF;
encoders emit exactly one compact JSON frame and LF, preserve ID type/value,
and validate their envelopes before returning. An I/O adapter must bound its
incremental buffer before passing a complete line to this parser.
