# M4 implementation and acceptance ledger

Date: 2026-12-02. All changes are under Implement. M4's executable implementation is integrated; formal acceptance is scoped to the evidence below, not an assertion that every catalogue expectation or actual vendor-host judgment passed. The authoritative completion set is WBS Section 6, not numeric ordering of unrelated packages.

## Exact M4 completion set

24 packages: **3.6.1.4, 3.6.1.5, 3.6.1.9, 3.6.1.10, 3.6.3.5, 3.6.3.6, 3.6.3.7, 3.6.3.8, 3.6.4.3, 3.6.5.3, 3.6.5.4, 3.6.5.5, 3.6.6.3, 3.7.2, 3.7.3, 3.7.4, 3.9.1, 3.9.2, 3.9.3, 3.9.4, 3.9.5, 7.2.6, 7.2.9, 7.2.10**.

7.3.6 (MCP G0 spike) begins in M4 but ends in M5. It is not silently added to the M4 completion count.

| Work | Delivered implementation |
|---|---|
| Agent delegation, links, Hub, shared workspace | Immutable assigned authority, subtree/epoch checks, versioned contracts, directed link/depth rules, durable queue/receiver/receipt/inbox, cross-domain authenticated route effects, acknowledged input delivery and note corruption latch. |
| Router, dispatcher, result cache, scaler | Unicode routing, durable human review, atomic policy claims/leases, occupancy-aware dispatch, real managed host factory, exact cache identity/expiry/artifact validation, retry/idle scaling. |
| Control, human attach, budget, Live | Versioned validated Live changes, approval proof, confirmed lifecycle control, interrupt/grace/forced cleanup, persisted approvals and atomic settlement audits, durable turn count and intersected delegated budget caps. |
| Session execution/recovery | Actual production Codex Driver checked turns/compaction/steering, persisted actual thread binding, resume revalidation, terminal history and owned child cleanup. |
| IPC, CLI, MCP, libraries | Private native transports, current operator/agent authorization, daemon-first CLI with no uncertain mutation replay, strict schemas, same pre-execution Policy pipeline for MCP, typed Session wrappers, actual callback transport/admission and isolated conformance dry-run. |
| Diagnostics and development | Reader freshness/pinning/provenance/pagination, historical decision replay with integrity checks, rule/compile explanation, locked pack operations, extension runtime/tests and seven actual default backend suites. |

The YAML FEP packs.eject bridge was a missing earlier tooling prerequisite discovered by actual M4 product testing. It now advertises the capability and returns the existing pack dependency plan without writing files; core retains no-overwrite publication.

## Executed verification

- Windows complete core workspace/all features: **1,179 passed, 0 failed, 22 ignored** in [m4-windows-final-r2.log](m4-windows-final-r2.log). Its following lint phase found three test-module ordering issues; those were relocated without behavior changes and strict all-target/all-feature Clippy then passed in [m4-clippy-final.log](m4-clippy-final.log).
- Exact Windows Rust **1.85.0**, workspace/all targets/all features: check passed in [m4-msrv-final.log](m4-msrv-final.log). This is a compile/MSRV check, not a second full 1,179-test run.
- Linux Rust **1.85.1** offline: platform + core library + extension/pinned decision slice has **407 passed** in [m4-linux-final.log](m4-linux-final.log). The first three session E2E failures were fixture placement on the Windows bind filesystem (atomic file operation EINVAL), not counted as passes. The fixture now uses native Linux /tmp; the corrected native slice passed all **3** in [m4-linux-native-final.log](m4-linux-native-final.log), for **410 passing executions** across the defined Linux slice.
- Actual Windows named-pipe IPC client: two authenticated daemon/fallback/no-replay cases passed with scoped unrestricted access. Final duplex/cancellation tests each passed after fixing handle-wide cancellation that could cancel a separate pending read. Sandbox-denied attempts are not counted as passes.
- Final Node/Python actual daemon runs both passed: eight concurrent requests per language, three rule and three scanner callbacks, CacheStore **13** actual conformance cases, missing-stall rejection, committed session events/state and approval exception/timeout outcomes. Python synchronous wrapper also passed. Evidence: [Node](m4-final-bindings-node.log), [Python](m4-final-bindings-python.log), [machine summary](m4-binding-results.json).
- Actual authenticated MCP/service denial regression verifies that Policy denial precedes note file/DB/Ledger effects and commits a decision digest. Extension integration includes eight process/callback/error scenarios, same-engine final decisions, historical Live replay and corrupted-chain rejection.
- Focused owner evidence is supplementary, not added again to workspace totals: multiagent 20, migration/budget/resume 43, native M4 factory/session 3, control owner 24, Live 23, budget 15, Reader 4, approval 6. See [multiagent regression](M4-MULTIAGENT-REGRESSION.md) and [control ledger](M4-CONTROL.md).
- Actual final bundle product check: **24 CLI operations and 107 backend suite cases passed**, including latest/invalid Reader, absence rejection, pack show/eject/no-overwrite, explanation, conformance call/bless/dry-run and all seven default adapters. Evidence: [product log](m4-product-validated-r3.log), [exact results](m4-product-HHMyvD/results.json). Eject is tested independently because copied code-worker policies introduce new host-extractor prerequisites; Live without an activated snapshot is correctly rejected, not treated as success.
- YAML packs.eject delta passed the unit and actual stdin-process tests on Windows and Linux. Linux logs: [unit](m4-packs-eject-linux.log), [actual process](m4-packs-eject-linux-process.log). Strict frontend Clippy passed in [m4-frontend-clippy.log](m4-frontend-clippy.log).
- Final runnable artifact: [validated Windows bundle](../dist/m4-windows-x64-validated/bundle.json), built by [recorded bundle command](m4-bundle-validated.log). Earlier failed development logs remain retained for traceability. Source inventory: [M4 source hashes](M4-source-inventory.json).

## Catalogue interpretation

[EXE](M4-EXE-COVERAGE.md) maps 109 cases, [INF](M4-INF-COVERAGE.md) maps 215, and [INT](M4-INT-COVERAGE.md) maps 230. These 554 catalogue rows are reviewed source/evidence mappings, **not 554 independently executed PASS verdicts**. Exact unexecuted fault matrices, performance percentiles and vendor scenarios are not inferred from unit-test counts.

Concrete code gaps found during the audit were repaired: MCP Policy bypass, Reader latest/pinned projection, Main epoch rotation, cross-domain Hub effects, note read tampering, pending-approval cancellation audit, graceful stop, daemon-first CLI, physical duplex IPC and packs.eject.

## Retained judgments and next milestone

- Actual Claude/Codex version-specific sandbox, hook inventory and MCP gateway/G0 measurements remain separate; declaration-only manifests cannot authorize a host. A daemon without an injected measured host provider explicitly leaves work queued.
- Alternative MCP-resource directive fallback is not the selected default implementation; default context injection is implemented and tested. Conditional new-thread fallback depends on the corresponding host spike (A2 ISS-A2-25/ADR-044).
- Reader A3 proposed aliases/pagination envelope differ from C3's closed wire schema; A2 cache-hit delegation shape differs from C's queued-only response; link schema/tool discrepancies remain recorded. No incompatible contracts are silently claimed equivalent.
- Retained archived snapshots have no persisted historical build-warning collection; latest compile diagnostics are returned, but missing old evidence is not invented. Hash-only/redacted decisions similarly do not become full replay evidence.
- Seven current default adapters are covered. The remaining SecretBroker/Scanner/Classifier/Metrics/KnowledgeIndex defaults and their consumers belong to M5; external backend adapters beyond defaults are explicitly outside the WBS reference scope. Registered CacheStore callback admission is implemented; unsupported callback interfaces fail closed.
- Native Windows symlink privilege, actual hosted release artifacts, full performance acceptance and exhaustive case-specific fault campaigns remain separately identified verification obligations.

**Next implementation milestone: M5.** Carry-forward judgments should be closed at the relevant host, network, connector, Knowledge or Watch integration point. They do not justify replacing missing local implementation with placeholder success.

Guide: [M4 runtime](../plugness/M4-runtime.md). Area detail: [services](M4-SERVICES.md), [multiagent](M4-MULTIAGENT.md), [Reader](M4-READER.md).
## Final evidence notes

The final source inventory contains 696 source/configuration/test inputs and the three bundle artifact hashes. Baseline/error/parameter/operation/corpus/license checks passed; the 717-row M0 trace inventory was regenerated and checked without treating its lexical mappings as M4 acceptance. Core and frontend formatting checks passed.

The additional Windows YAML protocol run passed all 29 library tests (including the existing 1,000-case formatter/export property test, 552.83s) and its actual core_client test (7.02s). The subsequent redundant 200-project reproduction campaign was intentionally interrupted after the relevant delta and product checks passed; it is **incomplete, not a pass**. Earlier M3 reproduction evidence remains historical evidence only. No implementation changes followed the sealed final inventory.