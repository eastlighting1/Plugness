# M7 coverage and assertion review

WBS7.2.13,7.2.14,7.6 implementation: the checker now inventories the complete1968-case catalogue and2507 requirement IDs, checks exact PHI112/NFR81 sets, detects missing/stale sources and unknown explicit verification IDs, records each expected-result obligation, and emits deterministic requirement-to-artifact/case matrices. It deliberately separates an executable scoped assertion from certification of every step of a composite catalogue case.

## Executable additions

- `plugness-ir/tests/m7_philosophy.rs`: five production-library regressions: default denial under all effect/flag combinations; prompt-independent MCP exposure; Domain/Port authority precedence; deterministic decision replay; rejection of allow-default Policy fields. Passed5/5 in M7-COVERAGE-tests.log.
- `plugness-core/tests/m7_mcp_semantics.rs`: actual MCP adapter call authorization and invalid `acceptance_criteria` with valid `done_criteria` positive control. Passed2/2 in M7-COVERAGE-mcp-tests.log. Operator calls and Sub-agent delegation never reach the service callback.
- `tools/test-trace-check.py`: eight negative/control tests for exact IDs, duplicates, substituted IDs, unresolved priority, missing mandatory artifacts and escaped table pipes.
- `tools/test-m7-terminology.py`: exact PHI099/107/109/110 document criteria, source-hashed results. PHI109 (all31 templates) and PHI110 pass; PHI107 documentation criteria pass and paired actual MCP adapter test completes its unknown-key check. PHI099 fails on three actual normative wording defects and four grep false positives; CR-M7-001 proposes precise corrections without silently changing the baseline.
-20 existing direct assertion functions gained explicit `verifies:` comments; no runtime behavior changed. New tests also carry tags and narrow `case-scope` notes.

The first new exposure fixture assumed list order rather than canonical sorted order; fixed its expected order before final5/5 run. The first MCP test build used Result::unwrap on non-Debug RpcError; changed test-only handling to `.ok().unwrap()` and final2/2 passed. Neither failure was a production defect. The first terminology extractor selected the hint rather than message column; corrected and retained the actual PHI099 findings.

## Review artifacts

M7-COVERAGE-PHI-review.json covers all112 IDs with named existing test functions, actual asserted scope and remaining composite obligations. M7-COVERAGE-NFR-review.json covers all81 IDs, separating measured performance, architecture/manual inspection and actual runtime suites. References are checked against current source function names. Candidate lexical matches are supplementary discovery aids only.

M7-COVERAGE.json and docs/traceability.md cover all1968 cases and2507 requirements; target/trace.json is the same machine report. `python tools/trace-check --check` detects drift; `--gate` deliberately returns1 when mandatory explicit-artifact gaps remain. The many missing `verifies:` tags are not evidence that production functionality is missing, and adding a broad tag is not proof that all acceptance assertions pass. Existing milestone scoped ledgers and their passing logs remain valid within their recorded scope.

## Completion boundary

The coverage tooling and per-ID audit are implemented. Full WBS7.2.13/7.2.14 acceptance is **not** asserted: exact composite cases still have unexecuted cross-surface fixture steps, PHI015 needs real Codex gate evidence, and PHI099 has a proposed baseline correction. Feasible composite automation is a genuine remaining test obligation, not an external prerequisite. The release gate must preserve this distinction. Root M7 performance/demo/evaluation/release artifacts add evidence separately and should be linked before final regeneration.

Reproduce: Python `tools/test-trace-check.py`; Python `tools/test-m7-terminology.py` (currently exits1 for PHI099); Python `tools/trace-check`; Python `tools/trace-check --check`. Rust focused tests: `cargo test -p plugness-ir --test m7_philosophy` and `cargo test -p plugness-core --test m7_mcp_semantics`, with the core workspace manifest and offline locked dependencies.

## Legacy trace support and actual execution reports

The final trace checker accepts existing scoped requirement acceptance-row links and named test/module reviews, versioned conformance manifests, and legacy requirement-named test functions; it does **not** require newly introduced tag syntax. It also imports AnnexF12.2 planned mappings and D1/D2 definition verifiers. The generated summary separately reports complete inventory, resolved executable artifacts, and unresolved mandatory mappings. Named I/D-only inspection records can meet the mapping rule; unresolved S/C mappings are explicitly listed in docs/test-gaps.md.

Actual Cargo/libtest results are collected by tools/vt-report.py (13 collector tests) with JSON Schema and documented null timing/unknown metadata behavior. The first full Windows run's two failures remain historical; the exact scoped rerun is recorded separately. Aggregate output preserves the old failures and source/build variance and replaces only matching platform/suite/test identities. Ontology full regression has94 observed passes. Current collection/report paths and counts are in M7-vt-*.json; later root reports may extend them. trace-check reads individual reports, verifies original log hashes, and records tagged requirement execution observations without fabricating full catalogue verdicts.
