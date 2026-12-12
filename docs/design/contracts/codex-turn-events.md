# Codex lifecycle event decoding

`codex_turn_events` decodes the stored Codex 0.118.0 v2 schemas for
TurnStartedNotification, TurnCompletedNotification, ItemStartedNotification,
ItemCompletedNotification, AgentMessageDeltaNotification,
CommandExecutionOutputDeltaNotification, TurnStartResponse and
TurnInterruptResponse into `codex_turn_state::Event`.

The envelope is revalidated using the bounded wire encoder even for messages
constructed in memory. IDs are nonempty control-free strings up to 4096 UTF-8
bytes (local limit). Turn envelopes require id, items array and a known status.
turn/started requires inProgress; turn/completed requires completed,
interrupted or failed. Items retain their complete snapshot and require id and
type; this is lifecycle shape validation, not a complete validator for every
host-specific item variant or a claim that its effects are safe. Delta must be
a string. Unrecognized notifications return None without affecting state.

Parsed.raw retains original result/params, including unknown fields and error
categories, for the caller's event/Trail layer. An empty Turn.items array or
diff notification does not replace Item observations. The installed schema
explicitly says Turn.items is normally empty outside resume/fork responses.

Response adapters require exact typed RPC ID correlation. The driver must also
associate that outstanding ID with the correct method and selected thread/turn.
A successful turn/start response only yields StartAccepted, even if a status
looks terminal. A successful interrupt response only yields acknowledgement.
RPC errors retain code/message/data/extra without category normalization.

These pure adapters do not start/resume threads, send commands, authenticate a
driver, perform reconciliation, or persist audit records. Integration with
shielded turn commands and the production receive loop remains required.
