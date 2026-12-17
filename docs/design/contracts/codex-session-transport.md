# Codex session transport boundary

The session-capable approval Owner keeps the same process, JSON-RPC connection,
pending approval ledger and human-approval bindings for the connection lifetime.
The protocol basis is the captured Codex 0.118.0 v2 schema under
`tracking/host-probes/codex-0.118.0/schema/` (in the [verification evidence asset](https://github.com/eastlighting1/Plugness/blob/v0.1.6/docs/history/verification/0.1.0.md)), not a claim about other releases or
actual host acceptance.

Session initialization does not require a caller-invented turn ID. Typed thread
start/resume requests establish a server-confirmed thread and check the returned
effective configuration. This transport increment uses an explicit read-only
sandbox and untrusted approval policy with the user as reviewer. The returned
model, cwd, policy, reviewer and sandbox must match the requested profile. It is
not yet translation of every configured Fence or Policy option. This increment
accepts only idle threads with empty turn history: active or historically
populated resume responses require future reconciliation rather than silently
installing an empty Tracker. Thus ordinary history-bearing resume is incomplete.

The internal text-turn path registers its start with the lifecycle Tracker before
sending and correlates the response on the same connection. A turn/started event
may precede its response; both must identify the same turn. Item and terminal
events update the existing Tracker. A terminal-looking start response alone is
not proof of turn completion. Approval callbacks must match the confirmed thread
and current nonterminal turn; callbacks cannot choose their own authorization
scope. Pending callbacks and human waits prevent moving to another turn.

The new turn sender remains restricted to internal fixture tests until the
driver connects stop/pause/max-turns/Budget/no-progress gates, effective P2
application and config_applied evidence for dynamic changes. The initial model
baseline now requires a validated thread ACK and a successful configuration audit
before any Shield receipt can be used to start a turn (see config-applied.md).
Its Input Shield boundary now consumes
Admitted's sealed committed input rather than arbitrary text. The same receipt
binds callback attempt and stored flag; a false caller flag cannot lower it.
Audits, admission identity and database binding are revalidated on each decision.
This remains an internal fixture sender, not production turn admission.
No arbitrary public request sender, caller-supplied approval receipt or raw
process extraction is introduced. The legacy explicitly scoped Owner entry
remains for existing approval integrations and does not prove session setup.

Synthetic child tests establish transport behavior only. Production host/model
execution, actual G0 evidence, usage-event conversion, task/attempt orchestration,
reconnect reconciliation and complete session cleanup remain separate work.
On a lifecycle/protocol error the transport closes, but the current `poll`
message-handler error path does not itself settle every durable approval.
The caller must run `close_with_store` (retrying persistence failures) or recovery;
transport closure alone is not evidence that approval rows were settled.
