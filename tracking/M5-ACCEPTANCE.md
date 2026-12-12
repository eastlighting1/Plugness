# M5 implementation and acceptance ledger

Date: 2026-12-02. Status: feature implementation and currently executable verification complete; formal judgments explicitly retained. All changes remain under Implement.

## Exact completion scope

WBS Section 6 lists 15 completion packages: **1.3, 3.6.1.6, 3.6.1.7, 3.6.1.8, 3.6.2.3, 3.6.2.4, 3.6.2.5, 3.6.4.6, 3.6.5.1, 7.2.3, 7.2.7, 7.2.8, 7.2.11, 7.3.6, 7.4.1**. Operator guide 8.4 starts in M5 and finishes in M7.

| WBS | Implemented result / acceptance boundary |
| --- | --- |
| 1.3 | Gate register refreshed in M5-GATE-REGISTER.md. Unmeasured vendor gates are pending, not fabricated pass/fail-all-plans. |
| 3.6.1.6–3.6.1.8 | Web/Live gate, session-owned authenticated Egress, fixed SQL/HTTP/command/file/MCP connectors, generated/caller keys and durable atomic reconciliation. |
| 3.6.2.3–3.6.2.5 | Input and output Shield consumers, durable turn flags, classifier/scanner handling, env/file Credential Broker and default suites. |
| 3.6.4.6 | Immutable SQLite FTS5 versions, normalized source/chunk/search settings, startup-safe pins, retrieval Shield and explicit failure reporting. |
| 3.6.5.1 | Fixed metrics, atomic observations/alarms/outbox, configured OTLP credentials and actual HTTP/protobuf export; gRPC success needs a capable transport. |
| 7.2.3, 7.2.7, 7.2.8, 7.2.11 | PRM/BND/SPC/OBS implementation paths and focused/full regression evidence recorded in the three area ledgers. These are not 410 individually certified catalogue PASS rows; conflicting and unexecuted formal cases remain explicit. |
| 7.3.6 | Real local MCP process handshake/schema/call tests complete; both-vendor G0-11 judgment remains pending. |
| 7.4.1 | Named points, test-only configuration, recovery-report self-check, fault-set mapping and real kill/recovery tests implemented. The complete 45-scenario I1–I6 campaign is not claimed passed. |

This is an executable implementation checkpoint, not fifteen unconditional WBS acceptance verdicts. The user's carried-judgment instruction applies to the explicit remaining gate/catalogue decisions.

## Work and verification policy

- Boundary: Credential Broker, Input/Output Shields, scanner/classifier consumers and default suites.
- Network: Web Gate, session-owned Egress, connector framework and MCP gateway.
- Information/observation: immutable Knowledge versions, search, Watch metrics/alarms, default suites.
- Integration: actual CLI/IPC/library operations, session lifecycle, existing M4 paths and operator documentation.

Intermediate checks cover the changed module and its failure/boundary cases. The combined regression is run after production source integration stabilizes. A passed local fixture is not a vendor-host capability measurement. Catalogue mappings are not executable PASS verdicts.

## Focused evidence

- CLI parser regression: 3 passed, including knowledge search `-k`, fixed version mapping, repeated Watch metric names and malformed/duplicate arguments.
- Native session ownership: authenticated loopback proxy rejects a request without its token; stopping the session closes the listener. Windows sandbox socket denial was rerun with scoped native execution; it was not counted as a pass.
- Normalized Connector admission: exact Blueprint tool membership, Policy denial, real file delivery through the Input Shield, and pinned code-hash mismatch checks passed.
- Network owner evidence: `M5-NETWORK.md`; loopback/contained curl, actual MCP/command children, generated-key write kills before/after effects, persisted recovery, canonical reconciliation expiry, and atomic Ledger transitions. Older focused logs precede final review fixes; the final combined run is authoritative for the final source.
- Boundary owner evidence: `M5-BOUNDARY.md`; Broker/Shield/default adapter paths, durable per-turn flags, named fault instrumentation, actual Trail transaction kill/reopen, Trail health, and startup pin ownership/retention protection.
- Knowledge/Watch focused log: `m5-knowledge-watch-targeted.log` records 12 passing tests. Schema checks: `m5-schema6-targeted.log` (10 passed), `m5-schema6-resume.log` (7 passed). Later OTLP credential and startup pin fixes are covered by their final focused checks and the consolidated run below.
- `fault-catalog.mjs` structurally checks 49 requirements, 45 fault scenarios (30 PR / 15 nightly), and all 15 failure-matrix rows. Its JSON outputs explicitly set `executable_verdict: false`.
- Final source regression passed; authoritative evidence is listed below. Earlier failed or pre-fix runs remain historical evidence.

## Final source and product verification

| Check | Result | Evidence |
| --- | --- | --- |
| Windows full workspace, all features | 1,222 passed, 0 failed, 24 ignored; strict all-target Clippy and fmt passed | M5-windows-final-source.log |
| Exact Windows Rust 1.85.0 | Workspace/all-target/all-feature check passed | M5-msrv-final-source.log |
| Linux Rust 1.85.1 defined storage/runtime slice | 476 parent-suite passes, 0 failed, 6 ignored; one nested child helper pass excluded from total | M5-linux-final-source.log |
| Default-feature product bundle, actual Node IPC | 14 operations and 53 default backend cases passed | M5-product-final-source.log |
| Actual Python 3.14.3 bindings | Async Knowledge/Watch/classifier (3 callbacks) and sync API passed | M5-python-final-source.log |

Final immutable tested artifact: `../dist/m5-windows-x64-complete/`. This is a development-profile bundle, not a release-performance certification. Node product fixture: `m5-product-YhVOrP`. Default-feature doctor confirms test-support/failpoints are disabled. Source and bundle identities are recorded in `M5-source-inventory.json`; hashes are not acceptance verdicts.

Final regression exposed and fixed three real lifecycle defects: OutputCheck returned before process/capture cleanup; Linux SQLite permission opens could release process-scoped locks; and duplicated file descriptions could retain close-only flock locks. Final logs cover the fixes and regression cases, including active Watch CLI JSON/stderr behavior. The Linux suite deliberately excludes only the existing Git success test requiring >=2.45.1 (cached image has 2.39.5); its Windows success path passes. Ignored helper/platform entries are not passes.

The next implementation milestone is M6. No M6 implementation is claimed here.

## Carried judgments

M4's retained host, contract and archived-evidence judgments remain in M4-ACCEPTANCE.md until specific new evidence closes them. G0-11 and fault-catalog completion must be assessed explicitly rather than inferred from ordinary test totals.

Remaining judgments include authenticated Claude/Codex G0 measurements (including both-vendor G0-11), actual gRPC collector success with an HTTP/2-capable transport, the complete 45-scenario I1–I6 fault campaign, and individual PRM/BND/SPC/OBS catalogue verdicts. The cached Linux Git prerequisite and recorded normative discrepancies remain explicit. These are carried judgments, not silently waived criteria. See M5-GATE-REGISTER.md and the three area ledgers for the precise boundaries.
