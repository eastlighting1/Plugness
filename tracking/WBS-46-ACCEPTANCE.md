# WBS 4.6 Rules shorthand compiler acceptance

Date: 2026-12-01 (Asia/Seoul). All implementation remains under Implement. Independent compiler scope and final verification are complete. Three subagents implemented engine/effects and reviewed supporting validation/provenance; root integrated and verified the final source.

## Implemented scope

- Pure `iac-rules::compile` and merge stage4c `Compiler` adapter; actual Loader/pack/merge integration and ordered run overrides after compilation.
- Rule ID/owner/target validation, global duplicate IDs, exact phase/apply table, structured Policy conditions, deterministic target/ID order and supported list operations.
- Blueprint scalar effects and first-writer unions; generated Policy, Check, BriefTemplate and Shield resources; Watch alarm and Budget reference effects; no frontend default injection.
- Scalar conflicts with both origins, generated deny-before-allow attachment, shared-Check mutation warnings and generated-name validation.
- Generated kind/name collisions use normal schema-directed overlays. Existing fields absent from the generated contribution survive. The first generated Policy contribution replaces the authored rules list; later shorthand contributions accumulate.
- Exact original rule/apply/item source paths survive sorting and operation expansion. Explicit origins under opaque Check.schema survive required sorting/deduplication and final compaction without inventing paths for arbitrary JSON keys. Atomic replacement removes obsolete origins.
- Reference-only effects defer existence checks until all rules have run, supporting forward references to later generated resources. Content-dependent mutation still requires its resource when used.
- Loader validates context reference existence/readability while preserving URI text, including multiline scalar style and list-operation wrappers. Compiler runtime is pure.

## Executed verification

| Check | Current checkpoint |
|---|---|
| Windows stable full checker, fmt and strict Clippy | PASS: 210 workspace tests; fmt, strict Clippy and trace checks pass |
| Windows exact MSRV workspace tests | PASS: Rust 1.85.0, 210 workspace tests |
| Linux workspace tests | PASS: Rust 1.85.1, 211 workspace tests, zero ignored |
| Requirement trace checks and source manifest | PASS: all 18 RUL links; all six trace checkers; 576 SHA256 source/schema/corpus/runner hashes |
| Windows supervised rules fuzz campaign | PASS: 60 seconds, 25,299 iterations, 18,975 accepted, 6,324 expected errors, 2,108 merge calls; max input 42,966 us; sampled peak 13,029,376 bytes |
| Linux bounded rules fuzz campaign | PASS: 60 seconds under 256 MiB; 25,638 iterations, 19,230 accepted, 6,408 expected errors, 2,136 merge calls; max input 49,319 us |

The deterministic rules harness exercises twelve families: unions, generated resource effects, invalid IDs/targets/phases, scalar conflicts, operation wrappers, opaque empty keys with explicit origins, and real merge/run overrides. It compares repeated results, records accepted/errors/merge counts and maximum input time, and runs an independent five-second per-input watchdog. Both final campaigns completed with zero crashes or timeouts; rejected inputs are expected validation outcomes. Windows memory was sampled every 100 ms.

Confirmed Windows counts include 27 rules tests (16 library and 11 integration), 43 model, 33 loader and 43 merge tests. Linux passes 211 tests (one additional platform-specific test); all runs have zero ignored tests. Evidence: plugness-iac/evidence/rules-windows-stable.log, rules-windows-msrv.log, rules-linux-msrv.log, rules-fuzz-supervisor.log, rules-fuzz-windows.stdout.log, rules-linux-fuzz.log, rules-summary.json and rules-source-manifest.json.

## Remaining dependency gates

- WBS 4.7: Brief interpolation, values files and required-field evaluation. Generated BriefTemplate text is not a rendered Brief instance.
- WBS 4.9: complete diagnostic wire formatting, aggregation and presentation. Existing positioned errors and origin records are scoped compiler evidence.
- WBS 4.11: FEP dispatch, complete IR assembly, normalization and expected-IR snapshots across the product pipeline.
- Runtime Check/Shield/Policy enforcement, both-frontend parity and hosted CI remain their component/integration obligations.

Next dependency-order implementation: **4.7 Brief templates**. The original WBS full acceptance conditions remain unchanged.



