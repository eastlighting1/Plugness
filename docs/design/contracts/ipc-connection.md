# Connection-level IPC processing

WBS 3.9.1: ipc_connection::Connection owns a bounded Decoder and authentication
Gate for one transport lifetime. feed consumes at most one complete JSONL frame
and returns the consumed prefix plus optional encoded output and close flag.
The caller retains the suffix. Once output is produced, another feed fails with
WritePending until the transport acknowledges successful bounded write/flush.
An unsuccessful or ambiguous acknowledgement closes permanently; committed
approval mutations are never reset or automatically replayed.

Single frames and batches pass through the same authenticated approval service.
Batch entries execute sequentially in received order. Invalid entries generate
null-ID errors without erasing valid siblings, notifications never reply, and
an all-notification batch produces no output. A closing authentication/protocol
outcome stops the rest of the batch. The driver is sequential, not a concurrent
scheduler; already committed earlier entries are not rolled back when a later
entry closes the connection or exceeds the response limit.

Replies are individually validated and cumulatively size-accounted before
being retained. The final serializer enforces aggregate JSONL/batch/depth limits.
Encoding or aggregate-budget failure closes without restoring operations for
retry. Oversized incoming frames emit -32600 with null ID and close; parse
errors emit -32700. EOF closes and drops any partial frame without processing
it. Secret-bearing input/output holders intentionally omit Debug.

Physical socket/pipe permission checks, timed read/write/flush and actual OS
close are not implemented here. The caller must poll check_deadline while idle
or receiving partial frames, honor the close flag after a bounded error flush,
and destroy the physical connection on errors. Connection IDs are descriptive
owner-assigned labels, not authentication evidence. No raw send, reset or Gate
extraction API is exposed. Service Domain/clock/secret inventory remain trusted
runtime context; cross-Domain routing and the remaining catalog are pending.
