# M4 multi-agent implementation evidence

Scope: WBS 3.6.1.4/.5/.9/.10, 3.6.3.5/.6/.7/.8, 3.6.4.3, 3.7.3; default QueueStore and LedgerStore conformance.

## Implemented production paths

- SQLite migration 0005 adds queue leases/receipts, immutable task contracts, route-review state, shared notes, Dispatcher policy attribution, notifications and durable runtime turns. Terminal task transitions atomically clear handles.
- `multiagent_service` checks authenticated caller session, coordinator epoch, subtree, delegate table, domain, tool subset, scope and remaining budget. Intake validates and renders a bounded core Brief template before creating a queued task. Contract amendments create versions and P2 directives. Stale/late submission cannot be accepted. MCP status/collect project the Annex C shape.
- `multiagent_queue` implements the actual default QueueStore: bounded FIFO, visibility leases, dedup, ack/nack and atomic dead-letter. `multiagent_hub` transactionally combines receiver Ledger effects, receipt dedup and acknowledgement. Invalid Ledger transitions dead-letter; duplicate amendment cannot raise the contract twice. Coordinator tick invokes the receiver.
- `multiagent_runtime` routes deterministic NFC/simple-casefold input, persists operator-only route review, dispatches FIFO subject to policy/capacity, attributes policy leases, computes scale targets, retries stop confirmation and preserves uncertain writes. Host-start failure does not imply confirmed shutdown.
- `multiagent_hosts::ManagedHosts` is an actual production Hosts adapter, accepting only registered measured Prepared plans and executable Drivers. It invokes normal session lifecycle, Brief injection, bounded event polling and Output Check/Shield/Delivery. Several child processes may remain active between ticks. Missing host admission is not synthesized from queue payloads. Stops require the driver termination acknowledgement.
- `multiagent_authority` reads immutable delegated tools and restricts shared paths using host-manifest extraction and canonical path observations. The actual host decision boundary remains responsible for measured race/subprocess containment.
- `multiagent_cache::Context` performs read-only intake lookup before a new task row, with Blueprint closure hash, normalized input, resolved base commit + pinned Knowledge version, and package version. Missing inputs or unknown tool classes bypass. Accepted-result publication requires done, passing Check and nonstale/nonlate submission; hits verify artifact checksums and source completion. The next lookup reads current TTL.
- Physical shared notes use private directories, nofollow bindings, exclusive locking, verified hash chain and bounded append. A partial DB/file publication is detected and fails closed; it is not silently repaired or presented as an atomic cross-resource transaction.

## Verification

- Focused `multiagent::tests`: 15 passed before the final Hub/factory/cache integration additions; the final rerun is recorded below when complete.
- Default QueueStore runtime conformance executes all nine BT-QUE cases against real SQLite files, including competing receiver threads and reopen.
- Default LedgerStore runtime conformance executes all twelve BT-LDG cases. BT-LDG08 uses an actual child CLI process killed while holding an uncommitted SQLite transaction; no missing executable is counted as a pass.
- Parent CLI evidence: `tracking/m4-backends-d2240ccf10a542169ed2bd2bc75a3d25/results.jsonl` contains 19 passing Ledger cases (7 common + 12 Ledger), including the killed worker.
- Migration fixture corrections use explicit lease column lists in budget_gate, budget_wait and input_wait_store tests; newer-schema test preserves version 6 after refusal.

## Acceptance boundaries

Real externally installed host measurements, credentials and multi-host platform acceptance remain separate evidence. A production adapter and native fixture pass do not establish LC/HL × CC/CX acceptance on an unmeasured binary. Generic shell containment is never inferred from a lexical shared path check. A caller must supply actual measured preflight and compatible driver to ManagedHosts; an unadmitted queue task does not start a model.

## Contract issue found during integration

A2 DR-RCH-07 requires cache hits at intake to return cached/source metadata without a new task. C5.2.1 currently permits only the queued-task response and forbids additional properties. The implemented hit follows the cache behavior; strict validation of that cache-hit response against the unchanged C delegate output schema is therefore not claimed. A cache-hit union needs a specification decision. No queued task is fabricated to conceal the discrepancy.

## Final integration regression (2026-12-02)

- Focused multiagent tests: 20 passed, including immutable authority/budget, fresh Main epoch fencing, callback-ready result-cache context, note read corruption latch, Hub recipient ACK and cross-domain route receipt checks.
- Actual native session_e2e m4_ tests: 3 passed, including ManagedHosts queue dispatch through CodexDriver, Output Check, artifact publication and acceptance; direct managed compaction/steer and Live pause/resume/stop also passed.
- budget_gate (8), budget_wait (9), input_wait_store (9), resume_migration (7), session_resume (6), session_store (4): 43 passed.
- Hub delivery now persists recipient input independently of Trail retention, escapes untrusted payload before Input Shield, and marks delivery only after host input ACK. Cross-domain source Ledger effects and receiver receipt commit in one SQLite transaction and require matching core route audit evidence.
- Shared note names map to the exact filename without an implicit suffix; C-compatible append response is index/entry_hash/bytes. Reads validate DB/file chain and permanently deny the corrupted-note session through note_alerts.
- Pinned generic session-loop role now derives Sub/Main from immutable task authority, matching managed driver admission.
- TC-INF 215-case source/evidence audit is in M4-INF-COVERAGE.md. It deliberately does not call unexecuted case fixtures PASS.
