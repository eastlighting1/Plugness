# WBS 4.7 Brief templates acceptance

Date: 2026-12-01 (Asia/Seoul). All changes remain under Implement. Independent frontend implementation and final cross-platform verification are complete. Three subagents implemented grammar/source mapping, values validation and reference rendering; root integrated merge/Loader/core grammar compatibility and final verification.

## Implemented scope

- Positioned logic-less parser in iac-model: variables, if/each, scoped this, literal escapes, standalone section-line removal, 64-character names, eight-section depth and closed grammar.
- Template errors retain original offsets; YAML block/quoted styles map diagnostics back to authored positions. Undeclared template variables remain deferred to core CHK-6017 rather than emitting a core-only frontend error.
- Template/instance form and mandatory required-name validation; catalog checks distinguish missing/wrong-kind/instance targets. Required/optional values, typo hints, declared scalar/list types and standard task/goal/criteria/base-commit rules are checked. Effective defaults are read from embedded core assets without inserting them; HEAD remains unresolved.
- Catalog tests check pack/project precedence; full merge integration checks project templates and instances after contributions, including actual Loader files. Generated rule templates can be rendered by the reference implementation.
- Pure reference renderer in iac-tools with no template I/O or evaluation. Canonical LF output, literal value substitution, optional section semantics and deterministic integer/boolean formatting. The 8192-byte output and one-million-step guards bound reference rendering.
- 66 shared literal render vectors and a twelve-family deterministic watchdog fuzz harness. The vector oracles include exact bytes or exact error code/key path; declarations are explicit in the manifest.

## Executed verification

| Check | Result |
|---|---|
| Windows stable full checker, fmt, strict Clippy | PASS: 228 frontend workspace tests, zero ignored; all seven trace checkers and pack guards |
| Windows exact Rust 1.85.0 workspace tests | PASS: 228 tests, zero ignored |
| Linux Rust 1.85.1 workspace tests | PASS: 229 tests, zero ignored |
| 13 BRF requirement trace links | PASS: scoped frontend links; runtime portion explicitly deferred |
| Shared render vectors | PASS: all 66 in final checker |
| Windows supervised 60-second Brief fuzz | PASS: 4,026,433 iterations, 2,214,768 accepted, 1,811,665 expected errors; max input 2,730 us; sampled peak 4,616,192 bytes |
| Linux 256-MiB 60-second Brief fuzz | PASS: 5,255,301 iterations, 2,890,899 accepted, 2,364,402 expected errors; max input 3,158 us |
| Source/schema/vector/runner manifest | 791 SHA256 hashes recorded |

Additional regression checks: core plugness-ir 474 tests plus fmt/strict all-target Clippy pass. Windows syntax fuzz passes 273,059 iterations in 60 seconds (410 seeds, max input 296,579 us, sampled peak 40,542,208 bytes), covering the new block-scalar source mapping. Both Windows campaigns have zero crashes/timeouts; working set sampled every 100 ms.

## Deferred acceptance boundaries

YF-BRF-13 has two owners: the frontend validates the project instances it reads; the core must independently read an external run-time Brief file. Read-only source audit found no `brief_file` or `--brief` implementation in `Implement/plugness/crates` and no session Brief renderer. Existing core schema/syntax/declaration checks are not that runtime file-loading/rendering path. The run-time half therefore remains an explicit core/session integration gate, not a passed frontend test.

FEP dispatch, full IR assembly and normalized expected-IR snapshots remain WBS 4.11; complete diagnostic wire/presentation remains 4.9. Core consumption of the shared render vectors, actual session start/HEAD resolution/Brief storage and both-frontend parity remain their component obligations. The workflow under Implement/plugness-iac/ci remains an inactive template; no hosted run is claimed.

Next dependency-order implementation: **4.8 Tools: init, fmt, migrate, schema, explain**. The original WBS complete acceptance conditions remain unchanged.





Linux syntax regression fuzz also passes 353,671 iterations in 60 seconds under 256 MiB (410 seeds, max input 192,975 us). All four final campaigns have zero crashes/timeouts. Expected errors count deliberately invalid inputs. Evidence is stored in Implement/plugness-iac/evidence/brief-*; brief-summary.json records metrics and brief-source-manifest.json records the unchanged tested files.

