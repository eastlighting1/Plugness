# Current WBS implementation status

Updated 2026-12-02. This is an evidence summary, not certification of all WBS
packages or M0. A test count is not coverage of the 1,968 specified cases. Earlier
960/972/991 checkpoints are chronological records in PROGRESS.md, not current
status. All implementation changes remain under Implement.

Retained M1 implementation checkpoint: YAML whole-project FEP compilation, diagnostics,
core pack-lock publication and the seven-preset warning-free frontend path are
implemented. Windows stable checkpoint: 280 tests, followed by the final
110-test library/process delta; core: 450 tests. The exact MSRV, Linux, 61-case
core wire corpus, 200-project reproduction and 13-case performance evidence are
tracked in M1-ACCEPTANCE.md. Formal M1 acceptance still retains actual-host
snapshot and hosted-nightly/later fmt-export gates; this is not an unqualified
milestone-complete declaration.

## Current M7 implementation and verification checkpoint

The M7 Section 6 completion window is 1.1, 1.2, 2.1, 2.4, 6.2, 6.4, 6.5,
7.2.13, 7.2.14, 7.4.3, 7.5, 7.6, 8.2, 8.3, 8.4 and 9.1–9.4.
Implementation artifacts exist across this window: native fake-host dual-frontend
demo, 1,968-case/2,507-requirement inventory, all 112 PHI and 81 NFR scoped reviews,
actual performance samplers/results, 12-task/24-case evaluation tooling, CLI/schema
reference, seven-preset contracts, dependency fixes/audits/notices, corrected source
archives, Windows/Linux bundles and twenty source-bound release gates.

Observed suites with precise scoped reruns: Windows core effective aggregate 1,235 passes, ontology
94 passes, Linux defined scope 904 passes. Late runtime regressions and final
artifact checks are recorded separately in [M7 acceptance](M7-ACCEPTANCE.md),
[M7 release](M7-RELEASE.md) and machine `M7-vt-*.json` reports. A scoped rerun
aggregate is not a single immutable-binary full-suite result.

**M7 formal acceptance and release remain incomplete.** Missing composite assertion
coverage and unresolved mandatory verification links are internal verification debt,
not an external prerequisite. Real-host G0, budgeted model evaluation, dedicated
performance and dated nightly/published-artifact evidence retain their own conditions.
The authoritative red/missing list is `M7-release-gates.json`; `tools/release-gate`
refuses release until all twenty complete gate scopes are green. No completion
percentage is inferred from raw test counts. Next work follows those named gaps;
there is no M8 in this WBS.

## Retained M6 executable checkpoint

M6 feature implementation and local milestone verification are complete under
Implement for Section6 packages3.6.2.2,5.4,5.5,5.7,7.2.5,7.4.2. Windows core:
1,224 passed; ontology90 plus one final corpus-layout test passed. Linux defined
scope889 passed, zero failures, five ignored. Strict lint/format and exact Windows
Rust1.85.0 checks passed. Actual bundle CLI/FEP/Node/Python operations and both
platforms' fuzz corpora passed. See [M6 acceptance ledger](M6-ACCEPTANCE.md) for
precise command scopes, logs, fixture counts and carried formal judgments.

This is not unconditional acceptance of all six packages or230 composite ONT
cases. M7 is integrated above; this remains the preceding checkpoint.

## Retained M5 executable checkpoint

M5 feature implementation and currently executable verification are complete under Implement.
Windows full workspace: 1,222 passed, zero failed, 24 ignored; strict Clippy, formatting
and exact Rust 1.85.0 all-target/all-feature check passed. Linux defined slice: 476
parent-suite passes, zero failures, six ignored helper/platform entries; one child
helper pass is not counted twice. One Git success test retains its >=2.45.1 prerequisite.
See [M5 acceptance ledger](M5-ACCEPTANCE.md) for product evidence and carried judgments.
This does not certify all 15 packages unconditionally or all catalogue cases.
M6 is integrated above; M5 evidence remains the preceding baseline.

## Retained M4 integration

M4 is the preceding consolidated executable implementation checkpoint. Its exact Section 6 completion set has 24 packages:
3.6.1.4, 3.6.1.5, 3.6.1.9, 3.6.1.10, 3.6.3.5, 3.6.3.6, 3.6.3.7, 3.6.3.8,
3.6.4.3, 3.6.5.3, 3.6.5.4, 3.6.5.5, 3.6.6.3, 3.7.2, 3.7.3, 3.7.4,
3.9.1, 3.9.2, 3.9.3, 3.9.4, 3.9.5, 7.2.6, 7.2.9, 7.2.10.

Control/approval/Live/budget, durable delegation/Hub/shared notes, routing/dispatch/cache/scaling,
production managed Codex turns/resume, authenticated native IPC, daemon-first CLI, MCP Policy gating,
Node/Python Session/callback APIs, backend conformance admission and historical replay are integrated.
Actual product verification also closed the YAML packs.eject FEP prerequisite.

See [M4 acceptance](M4-ACCEPTANCE.md), [runtime guide](../docs/history/M4-runtime.md), and the separate
[EXE](M4-EXE-COVERAGE.md), [INF](M4-INF-COVERAGE.md), [INT](M4-INT-COVERAGE.md) evidence maps.
Windows full workspace: 1,179 passed; strict Clippy and exact Rust 1.85.0 all-target check passed.
Catalogue mappings are not individual test PASS counts or unconditional acceptance verdicts.
Actual vendor-host/G0 judgments, conditional fallback, archived evidence limitations and contradictory
contracts remain explicitly scoped in the ledger. G0 package 7.3.6 ends in M5, not M4.

**Next closure work: M7 release gates.** Retain earlier scoped evidence and close
the internal verification gaps and prerequisite-bound judgments in the M7 ledger.

## Retained M3 integration

M3 is the retained preceding implementation checkpoint. Its exact Section 6 set is
3.6.6.1, 3.6.6.2, 3.6.6.4, 3.8.3–3.8.5, 4.8, 4.10, 5.9, 6.1, 6.3,
7.2.1, 7.2.2, 7.2.4, 7.2.12, 7.3.3, 7.4.4 and 8.1.

The genuine ontology workspace and its missing prerequisites were implemented,
along with YAML tools/export, golden operations, both-product bundle tooling,
launcher/doctor/probe support and the measured shared run/apply paths. Actual
CLI products and the two user guides are tested. See [M3 acceptance](M3-ACCEPTANCE.md)
for final run evidence and [catalogue boundaries](M3-CATALOG-REVIEW.md) for the
distinction between catalogue inventories and executable test counts.

Physical host measurement, later-runtime prerequisites and the recorded
[contract discrepancies](../docs/design/rfcs/M3-parity-contract-questions.md) remain separate
acceptance judgments. A declaration-only bundled manifest is not runtime
authorization. This is not an unconditional eighteen-package acceptance claim.

At the M3 checkpoint the next milestone was M4, now integrated above. Carry-forward host/runtime verdicts
belong at the relevant adapter, service, live-control or networking integration
point, with the M3 evidence retained as the baseline.

## Retained M2 implementation

The exact WBS Section6 M2 completion set has seventeen implementation packages
and three G0 spike/report packages. Concrete production paths for the seventeen
implementation packages are now present, including session start/finish/cleanup,
current-context reinjection, full-history handoff, terminal diagnostic diff
preservation, five M2 default backends and configurable timeout/retention policies.
The executable M2 implementation scope is complete. This is not a20/20 formal
acceptance claim. Windows stable/MSRV and Linux baseline/native rerun results are
consolidated in [M2-ACCEPTANCE.md](M2-ACCEPTANCE.md): Linux1051 passing cases across
the runs, one worktree prerequisite (Git2.39.5 below2.45.1), one intentional helper.

Real Claude/Codex G0 measurements remain separately assessed. Windows named-pipe11
and junction3 cases passed; native symlink creation returned1314 (privilege gate).
M3 operator surfaces, M4 backend-test/admission/daemon and delegation/control,
and M5 knowledge/secret/watch defaults are integrated in the later checkpoints above.
They are not retrospectively treated as completed M2 features. API entry points are documented in
[the M2 runtime guide](../docs/history/M2-runtime.md).

## Foundation checkpoint checks

| Check | Result |
|---|---|
| Windows stable full checker | 999 ordinary Rust tests passed; fmt, strict Clippy, schema/catalog/default/license/corpus/operation/coverage checks passed |
| Windows exact Rust 1.85.0 full workspace tests | 999 passed |
| Separate Windows physical I/O | 14 normally ignored pipe/junction tests passed |
| Linux x64 Rust 1.85.1 defined M0 slice | 511 passed, zero ignored, including native lifecycle, actual fake frontend and publication |
| Shared corpus | Eight cases passed through Rust, Node and Python callers; Linux Python also passed |
| Requirement review | 717 IDs have scoped source/test/report evidence; this is not 717 full-acceptance passes |

The default Windows runs exclude 16 entries. Fourteen passed separately; one is
an internal subprocess fixture; one file-symlink fixture could not be created
because Windows returned privilege error 1314. It is explicitly unverified.
See M0-CI.md and the final logs for exact commands and proof boundaries.

## Package scope

Rows 4.1–4.7 retain the historical per-package checkpoint counts. Their former
frontend-only FEP/full-IR integration dependencies are now implemented by 4.9 and
4.11. Use M1-ACCEPTANCE.md for the current aggregate verification and remaining
host/hosted-nightly gates; the old checkpoint wording is not the next work list.

| WBS | Current state |
|---|---|
| 1.1–1.4 | Planning/tooling prerequisites exist; license texts, dependency declaration check and real local Windows/Linux execution added. Formal project/repository/host-account/environment acceptance remains separate. |
| 2.1–2.6 | Requirements, IR/protocol/schema/catalog contracts and local versioned corpus exist. Compatibility/release-order vocabulary is executable; both-product compatibility/nightly release checks remain dependent on real artifacts. |
| 3.1 | Reviewed foundation slice and available tests completed, including actual MSRV and cross-platform pure/frontend evidence. Complete later runtime platform parity is not claimed. |
| 3.2.1 | 406 rows reviewed; field/default/range/enum/required assertions and branch mutations added. Knowledge default duplication and Brief NUL validator mismatch repaired. Runtime clauses in resource definitions retain their component obligations. |
| 3.2.2–3.2.4 | 246 rows reviewed; exact Fingerprint/Brief hashing implemented, snapshot/dependency closure assertions added, all 200 code explanations present. Actual start observations and later runtime bindings remain dependencies. |
| 3.3 | Bounded Windows/Linux FEP process lifecycle and core-owned file publication are implemented; both real frontends are integrated through M3/M6. Actual vendor hook capability judgments remain separately scoped. |
| 3.4–3.5 | M2 decision and persistence production paths implemented: schema4, five M2 defaults, common backend protocol/configuration, callback/process boundaries and retention. Final combined acceptance evidence is in M2-ACCEPTANCE.md; later adapters/CLI retain C9 milestone assignments. |
| 3.6 | M2 Workcell/Tool/Fence/Instance/Check/WorkingContext/SessionVolume/Artifact/Ledger/Trail paths implemented, including full-history handoff and diagnostic-first cleanup. M4 Policy/Control/delegation/Live/Budget and multiagent components are integrated above; M5 Knowledge/Watch/full Shield consumers and M6 explicit Windows shell Policy grammars are integrated, with real-host capability gates separate. |
| 3.7–3.8 | M2 start/attach/end and Claude/Codex runtime integration implemented through typed APIs and native fake hosts. Stable/MSRV/Linux local results are consolidated; actual-host G0 and the documented platform prerequisites remain separate. M4 production turn/delegation/recovery and M3 operator/launcher paths are now integrated. Exhaustive catalogue acceptance is separately scoped in their ledgers. |
| 3.9 | M4 shared authenticated IPC/CLI/MCP/library/development facade is implemented and tested. Policy is committed before agent effects; library callback admission uses actual suites. M5 methods and M6 SPARQL forwarding are integrated; actual vendor measurements retain their explicit scope. |
| 4.1 | Currently executable syntax scope complete: strict parser, CST, actual byte/node fuel, scalar helper and 405-file corpus. Windows stable/MSRV and Linux each pass 36 tests; final 600-second fuzz passes 3,748,328 iterations after fixing a discovered block-marker panic. Linux bounded fuzz also passes. Full C3 field routing/scenario-to-IR acceptance remains dependent work. See WBS-41-ACCEPTANCE.md; loader now implemented below. |
| 4.2 | Independent Loader scope complete: ordered discovery/includes/extensions, portable paths and handle verification, references and raw hashes. Windows stable/MSRV and Linux each pass 66 workspace tests (30 loader + 36 syntax); 60-second loader fuzz passes on both. FEP/C3/pack/C7 integration gates remain later work. See WBS-42-ACCEPTANCE.md. The 4.3 integration checkpoint adds opaque-JSON loader and mapping-position syntax regressions (31 loader + 37 syntax). |
| 4.3 | Independent Envelope/surface-schema scope implemented: 22 scoped requirement links, 15 embedded core schemas, surface transforms, bounded hints and explicit references. Windows stable/MSRV and Linux pass 104 workspace tests (37 syntax + 31 loader + 36 model). Expected-IR/pack/merge/rules/FEP integration remains dependent work. See WBS-43-ACCEPTANCE.md. |
| 4.4 | Independent pack/preset scope implemented: six sealed packs, seven presets, dependency/scope/version resolution, safe lock reads and warnings, list/show/eject/init plans, source layers for merge, exact content/denial tests and history guard. Windows stable/MSRV pass131 tests each; Linux passes132 including an additional lock symlink-escape test. See WBS-44-ACCEPTANCE.md. 4.5 now supplies merge and final resource validation for all presets/probes; full IR assembly/runtime/parity/hosted-history gates remain explicit. |
| 4.5 | Independent merge scope implemented: layer chains, schema-directed operations/default-list reads, protected deny rules, full intermediate provenance/final compaction, transactional --set, Domain derivation and final schema/reference checks. Windows stable/MSRV each176 tests, Linux177; final rule regressions and both-platform60second fuzz pass. See WBS-45-ACCEPTANCE.md. The 4.6 compiler now supplies rules syntax expansion; full protocol/IR assembly remains a later dependency. |
| 4.6 | Independent Rules shorthand compiler implemented: exact targets/phases, deterministic effects, generated resource overlays, scalar conflicts/unions, precise origins, deferred reference-only checks and stage4c/run integration. Windows stable and exact MSRV each pass 210 frontend workspace tests, including 27 rules tests; stable fmt/strict Clippy/traces pass. Linux passes 211 tests; both-platform 60-second fuzz campaigns pass with zero crashes/timeouts. 576 file hashes recorded. See WBS-46-ACCEPTANCE.md. |
| 4.7 | Independent Brief parser, forms/values validation and pure reference renderer implemented; 66 shared literal vectors and 13 scoped trace links. Windows stable/MSRV each228 tests and Linux229 pass; core474 tests, fmt/strict Clippy, seven trace checkers and both-platform Brief/syntax60second fuzz pass. 791 file hashes recorded. Core runtime brief_file portion of BRF-13 and full FEP/IR remain explicit gates. See WBS-47-ACCEPTANCE.md. |
| 4.8 | Full YAML init/fmt/migrate/schema/explain tooling was implemented in M3; see M3-YAML-COVERAGE.md and M3-ACCEPTANCE.md for evidence and boundaries. |
| 4.9 | Diagnostics/origins implemented and integrated: catalog-backed wire records, exact positions and hints, phase/order/cap handling, warning continuation and canonical opaque-schema origins. Executed verification is tracked in M1-ACCEPTANCE.md and WBS-49-ACCEPTANCE.md. |
| 4.10 | M3 implemented YAML export and golden-image product integration; actual two-frontend round trips remain covered by M6 regression. |
| 4.11 | Real YAML FEP executable, Loader-to-IR compile, init/detect/handshake, actual core transport/reproduce, shared scenarios and full invalid corpus implemented. Development Windows 200-project reproduction passed through400 independent processes. Core pack lock and seven-preset warning-free frontend checks pass; cross-platform/core CLI/fuzz evidence and formal external gates are recorded in M1-ACCEPTANCE.md and WBS-411-ACCEPTANCE.md. |
| 5.1–5.10 | M3 supplied the ontology product frontend and parity/export paths; M6 now implements inference, ordering/grounding, invariants, SPARQL and explain integration. Current final verification and formal boundaries are in M6-ACCEPTANCE.md. |
| 6.1, 6.3 | M3 implemented frontend bundling/lock, conversion and golden-image product paths; M6 rebuilds and tests the extended bundle. |
| 6.2, 6.4–6.5 | Local parity/round-trip jobs and dual-frontend native fake-host demonstration pass; full hosted compatibility and prescribed cross-surface matrix remain gated in M7. |
| 7.1–7.2 | Local runners/corpus/fixtures and expanded suites pass. M7 inventories all 1,968 cases and provides per-ID PHI112/NFR81 scoped reviews, with exact assertion gaps. Remote hosted execution and full specified-case acceptance remain separate. |
| 7.3–7.5 | Local adversarial corpora, real timing samplers/pilots and budget-aware 12-task/24-case evaluation tooling exist. Actual host gates, prescribed full performance campaigns and real-model behavioral evaluation remain incomplete. |
| 7.6 | Baseline inventory, 717-row scoped legacy review, deterministic 2,507-requirement trace checker, machine execution collector and exact gap list exist. Full release requirement-to-result certification remains incomplete. |
| 8.1–8.4 | User guides, actual CLI/15-schema/200-diagnostic reference, seven-preset examples and operator/recovery guidance exist. PHI099 baseline terminology correction remains under review; hosted documentation verdict is not inferred. |
| 9.1–9.4 | Deterministic source distribution, corrected Windows/Linux bundles, dependency audit/notices, twenty fail-closed release gates and handover/deferred-scope register are implemented. Formal release acceptance remains red/missing, with explicit source/evidence hashes and scope. |

## Historical foundation correction

The work did not stop at a checklist: it repaired MSRV-incompatible syntax,
implemented missing pure Fingerprint/Brief hash projections, completed static
code explanations, repaired schema validation, added atomic startup process
containment/bounded reaping, and implemented confirmed file-plan publication
with backups and honest partial-failure reporting. Independent reviews and
actual execution followed. Metadata now separates reviewed evidence from final
acceptance and preserves original WBS obligations.

Remaining real frontend/runtime/product integration, remote CI/release evidence
and the explicitly unavailable symlink privilege are not relabelled as passed.
See M0-READINESS.md and the four M0 acceptance reports for individual conditions.











## Historical milestone order correction (M1 checkpoint)

At that checkpoint the completion target was M1, not the next numerical WBS row. M1 closes2.5,4.1–4.7,4.9 and4.11; its start-only runtime packages finish later. M1 evidence is recorded in M1-ACCEPTANCE.md. The M3 integration subsequently implemented the missing ontology prerequisites for5.9/6.1 and the full4.8/4.10 operator paths. Use the current M3 section above for the next-work decision.



