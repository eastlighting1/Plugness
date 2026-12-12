# M4 runtime and operator interfaces

Use a bundle containing `plugness`, both locked frontends, `frontends.lock` and `hosts/`. The executable implementation lives under `Implement/plugness`; the reproducible bundle builder is `Implement/tools/release/build-m3-bundle.ps1` (its name is retained from M3).

## Operator commands

```text
plugness --root PROJECT --domain default --json read list --kind Blueprint
plugness --root PROJECT --domain default --json read effective_config --role worker
plugness --root PROJECT --domain default --json read run_config --attempt ATTEMPT
plugness --root PROJECT --domain default --json serve
plugness --root PROJECT --domain default --json live get --scope domain --id default
plugness --root PROJECT --domain default --json control pause SESSION
plugness --root PROJECT --domain default --json control resume SESSION
plugness --root PROJECT --domain default --json control steer SESSION "Review the changed tests"
plugness --root PROJECT --domain default --json control stop SESSION
plugness --root PROJECT --domain default --json approve --list
plugness --root PROJECT --domain default --json approve REQUEST
plugness --root PROJECT --domain default --json deny REQUEST
plugness --root PROJECT --domain default --json ledger ls
plugness --root PROJECT --domain default --json trail replay SESSION
plugness --root PROJECT --domain default --json backend test cache
plugness --root PROJECT --domain default --json ext test RULE_EXTENSION
plugness --root PROJECT --domain default --json pack list
```

Pause prevents the next turn; resume does not clear a terminal stop. Stop first requests interruption, then performs owned-process cleanup after the pinned grace interval if required. A request acknowledgment is not host-exit confirmation. Events and Ledger state distinguish those steps.

Reader latest recompiles and rechecks sources without activating a snapshot. An attempt query uses its immutable session snapshot, effective Live values and separately recorded application evidence. Missing host/application evidence is not reported as enforced. Historical Trail replay uses recorded inputs and historical Live revisions when available; hash-only/redacted old records remain explicitly incomplete.

## Authentication and decisions

The daemon uses a private Windows named pipe or Linux Unix socket. Operator tokens are private files, never command-line arguments. Agent tokens are bound to a persisted active session, task and coordinator epoch. Agent tool input cannot replace that trusted identity.

The MCP server exposes exactly the eleven published agent schemas. Every valid call passes the same pinned Policy/Live/Extension decision engine and commits a Trail record before any handler effect. Explicit Policy rules must grant the intended core tools; the Tool Port alone is not an allow decision. Independent subtree, Domain, assignment and epoch checks remain in the handlers.

A managed host provider must supply actual preflight measurements and observed loaded tools. Bundled declaration-only manifests do not authorize a commercial host session. The default daemon leaves tasks queued with a dispatch-blocked record if no measured provider has been registered. Rust embedders can use the measured `ManagedHosts` factory with the shared scheduler.

## Library callbacks and sessions

Node and Python bindings share the authenticated operation facade. Session wrappers expose id, events, result, control and cancel; Python also provides a thin synchronous wrapper. Approval callback exceptions and deadlines deny the pending request. Cancellation is confirmed through session state rather than fabricated locally.

Registered rule/scanner callbacks execute in the library process through a bounded private callback channel. Core validates responses, deadlines and pinned extension code; extension decisions can only make the result stricter. Extensions have core privileges and are not a sandbox.

A library CacheStore registration is admitted only after the actual common seven and CacheStore six conformance tests pass. The suite tests timeout, restart, Domain isolation and storage behavior; a supplied boolean pass flag is not accepted. Disconnect, replacement generation or a failed rerun revokes admission. Other backend interfaces without an implemented admission suite are refused.

## Verification and later work

Run `tools/product-tests/test-m4.ps1` for Windows workspace tests, strict Clippy and formatting. `tools/product-tests/test-m4-linux.sh` is the offline Linux container slice. `tools/product-tests/test-m4-bindings.mjs` and `.py` exercise actual daemon transport, callbacks, sessions and approval outcomes with the dedicated fixture.

Current evidence and scope are in `tracking/M4-ACCEPTANCE.md`, with separate INT/EXE/INF catalogue reviews. Catalogue entries are not interchangeable with executable test counts. M5 owns Web/Egress/Connectors, Secret Broker, full Shield consumers, Knowledge and Watch; M6 owns the deferred SPARQL surface. Actual vendor-host/G0 measurements and recorded contract contradictions remain distinct acceptance judgments.