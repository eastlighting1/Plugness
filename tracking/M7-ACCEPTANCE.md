# M7 implementation checkpoint and release review

Local work date: 2026-12-02. All changes are below `Implement/`. This record distinguishes implemented code/tooling, observed scoped verification, and complete release acceptance. A complete inventory of cases is not a declaration that every composite case has passed.

## WBS scope delivered

| WBS | Delivered work | Acceptance boundary |
|---|---|---|
|1.1,1.2,2.1|Milestone/risk/change records, unchanged-baseline trace regeneration and explicit owner-review proposals|No fictional owner approvals or waived requirements|
|2.4,6.2,6.4|Existing versioned corpus, actual both-frontend conversion/parity, latest/pinned local matrix, CI/dev-link and frontend compatibility in doctor|Full prescribed scenario/surface campaign and published-artifact provenance remain distinct|
|6.5|Both authored notations compile to the same real snapshot and pass native fake-host review, Check, acceptance and Trail reconstruction|Physical host probes and real-model document quality are separate|
|7.2.13,7.2.14,7.6|Exact81NFR/112PHI reviews,1968case/2507requirement inventory, scoped assertion mappings, new runtime/MCP regressions and machine report collector|Composite assertion gaps and1630 unresolved mandatory verification links remain; these are not1630 implementation defects|
|7.4.3|Raw timing samplers, statistical/report checks, actual decision/compile/validate/Reader measurements and runtime sampler|Local development pilots are not dedicated ENV-E release qualification; counter and full-budget gaps are explicit|
|7.5|12tasks/24cases, three conditions, cause scorer, Wilson intervals, model identity/cell hashing and budget stop|Real-model cells are not_run; synthetic scorer tests are not behavioral evaluation results|
|8.2,8.3,8.4|ActualCLI,15resource schemas,200diagnostics reference; allsevenpreset contracts and operator/recovery guide|Reference executable hash follows the corrected release|
|9.1,9.2|Deterministic source archive, Windows/Linux build tooling, actual dependency audits/notices and verified SQLite/XML fixes|Source reproducibility is not compiler-independent executable reproducibility|
|9.3,9.4|Twenty-item fail-closed release-gate aggregator, source/evidence binding, explicit deferred scope and handover|Release is not authorized by local implementation completion|

## Observed verification

- Windows core workspace: effective latest named outcomes **1235 passed, zero failed,25 ignored**, with exact scoped reruns. The first complete campaign had two failures while another Cargo build replaced the hashed executable. Exclusive reruns of apply_ready and session_e2e passed; the history is retained. Final runtime changes passed433 core-library and21 session tests, plus the explicitly invoked measurement fixture. That fixture's pass means measurement completed, not that performance targets passed. Earlier fixture-setup and pilot failures remain in aggregate history. This aggregate is not a single immutable-binary full-suite run.
- Ontology workspace: **94 passed**, zero failures. Core/ontology strict all-target Clippy and formatting passed.
- Linux defined scope on Rust1.85.1: effective aggregate **904 passed**, zero failures, five ignored. Scope: ontology workspace, core IR/core libraries, platform library, new PHI/MCP integrations and all-target/all-feature core compilation; not every Windows-specific test. Final runtime delta passed426 core and4 platform tests. Its first run omitted the test-host executable path and failed14 fixture tests; the corrected runner obtains the exact Cargo artifact path, and the failure history remains in the aggregate.
- Exact Windows Rust1.85.0 all-target/all-feature checks passed for core and ontology, including the SQLite/XML changes, before the final runtime delta. That delta passed Linux Rust1.85.1 all-target/all-feature checking and final Windows strict Clippy/fmt.
- Actual production development bundle and corrected Windows release bundle passed CLI/FEP/Node operation groups and Python async/sync queries/write rejection. Seven presets × two frontends pass independent expected file/Blueprint/tool/instruction contracts, not merely equality of two outputs.
- Current20-target fuzz regression corpus passed in4.126seconds, peakRSS98,078,720bytes. Hosted sanitizer history is not inferred.
- Performance helper tests7, release-gate helper tests4, trace checker8, machine-report collector13, evaluation6 passed; separate archive and production-feature guard tests are in the release ledger.

Machine evidence: `M7-vt-windows-aggregate.json`, `M7-vt-ontology.json`, `M7-vt-linux-aggregate.json`, `M7-core-runtime-clippy.log`, `M7-ontology-lint.log`, `M7-msrv.log`, `M7-linux-runtime-release.log`, `M7-linux-runtime-product.json`, `M7-fuzz-regression.log`; final Windows product log names are recorded in `M7-RELEASE.md`.

## Defects found and corrected during M7

1. Project/Blueprint preset RDF subject collision, especially reviewer: separate Project namespace and independent seven-preset expectations.
2. Missing frontend compatibility in doctor: inspect locked hashes and supervised version/protocol/IR negotiation without compiling or activating state.
3. RustSec SQLite and XML findings: preserve Rust1.85 with verified SQLite3.54.1 amalgamation plus narrow sparesults/quick-xml0.41 patch. Cargo-audit skips path dependencies, so `security-patches.mjs` is mandatory in addition to registry audit.
4. Test-build contamination of candidate bundles: reject copied binaries unless both test_support and failpoints are explicitly false. Earlier candidate/core artifacts are not production evidence.
5. Source archive omitted authored hidden `.plugness` preset files: preserve authored configuration directories, guard seven required assets at build time, test archive-member hashes and independent compiled preset contracts. Earlier `cli-final-verified` is superseded and is **not a valid release**, despite having compiled successfully.
6. Deterministic archive timestamps fooled incremental freshness after overlay: verify bytes and refresh changed-file timestamps before rebuilding; preserve the initially invalid overlay report.
7. Trace output set iteration was nondeterministic: sort imported legacy module evidence before regeneration.
8. HashOnly Trail privacy stores no payload body, but daemon hook responses attempted to read that body and independently selected the latest sequence. Return the exact committed decision receipt directly, preserving privacy and request identity under parallel allow/deny calls.
9. The daemon admitted only15 clients although VT-PRF-13 requires16. Increase the bounded session limit to16 and Windows pipe workers to17, retaining one accept worker; verify capacity exhaustion and permit reuse.
10. Node open timeout covered token-file polling but left socket connection and authentication unbounded. Apply the remaining deadline to both stages and close failed clients. Three actual socket/argument tests pass, including a silent server and a successful connection surviving the expired opening deadline (`M7-node-open.log`).
11. Opening an already-current SQLite store unnecessarily acquired the migration write lock. Inspect the schema inside a consistent read transaction and skip migration locking only for the validated current schema; old schemas retain the locked recheck. The busy timeout and fail-closed decision deadline remain unchanged. All10 SQLite store regressions pass, including opening while another connection holds the write lock.

The final Windows runtime-corrected release is `dist/m7-windows-clean/Implement/dist/cli-runtime-verified/`, and the final Linux bundle is `dist/m7-linux-runtime-verified/`; both pass fourteen independent preset projects and actual product checks. `cli-presets-verified` is earlier evidence preceding the runtime fixes. Final build reports bind actual input archives and binary hashes. The Windows finalizer wrapper returned5 while its guarded build report and independent product checks passed; this exit code is preserved, not rewritten as success. See M7-RELEASE.md for details and initial empty-cache versus corrected incremental builds.

## Release verdict and remaining work

Run `python tools/release-gate`; missing evidence never becomes green. The local catalogue is complete, but **M7 formal acceptance and release are not complete**. Internal verification debt (specific composite assertions, exact mandatory trace links, complete prescribed cross-surface campaigns and the Reader file-access counter) is not misclassified as an external prerequisite. The Reader latency target is missed in the observed local measurements; it recompiles current source on each query. The reference-run performance protocol, actual G0/host campaigns, real-model budgeted evaluation and dated hosted/nightly/published-artifact evidence retain their own conditions.

Authoritative detail: M7-COVERAGE.md, M7-DEMO.md, M7-PERFORMANCE.md, M7-READER-PERFORMANCE.md, M7-RELEASE.md, M7-GOVERNANCE.md and M7-HANDOVER.md. CR-M7-001 and prior M6 catalogue contradictions await baseline-owner judgment; none is silently waived. There is no invented M8 milestone: next closure work is driven by the named red/missing release items.
