# M6 ontology-depth implementation and verification

Date: 2026-12-02. Status: M6 feature implementation and local milestone verification complete; formal judgments explicitly retained. All implementation remains under Implement.

## Exact WBS scope

Section 6 completion packages: **3.6.2.2, 5.4, 5.5, 5.7, 7.2.5, 7.4.2**.
This includes Action Policy completion, fixed inference, deterministic ordering and
grounding, user invariants, read-only SPARQL, ONT catalogue tests and cross-project fuzz tooling.
M6 does not imply M7 coverage or acceptance of unmeasured vendor-host gates.

## Implementation

- Inference/grounding: see M6-INFERENCE.md. Fixed authority boundaries, deterministic
  derivations, rule expansion/deduplication, ordering and provenance.
- Integration: graph conflict checks before invariants, inferred maximum enforcement
  levels in actual IR, origin validation, inference metrics and standalone explain CLI.
- Query/invariants: shared bounded SPARQL evaluator, CLI and optional FEP method,
  core ir.query forwarding, shipped invariants and named query fixtures.
- Policy: explicit PowerShell/cmd literal command grammars in manifest extractors
  and Codex command evidence; unsupported constructs retain the existing decision floor.
  Shell identity is never inferred from the operating system. POSIX behavior remains explicit.
- Fuzz/catalogue: see M6-CATALOG-FUZZ.md when consolidated. Harness availability,
  executed campaigns and individual catalogue judgments are recorded separately.

## Verification policy

Focused checks run during implementation; final combined checks follow source freeze.
Prior failed runs are retained as defect evidence. A corpus inventory or package count
is not a claim that every formal acceptance case passed. Actual source/bundle identities
will be recorded after final verification.

## Carried judgments

Retain M5-ACCEPTANCE.md host/G0 and formal campaign boundaries. Historical SPARQL
requests cannot silently read current sources: an explicit historical snapshot returns
historical_source_graph_unavailable until archived source graphs exist. Default/latest
SPARQL is a read-only current-project inspection and never activates a snapshot.

## Consolidated Windows and product evidence

| Check | Observed result | Evidence |
| --- | --- | --- |
| Core workspace, all features | 1,224 passed, zero failed, 24 ignored; strict all-target Clippy and fmt passed | M6-core-final.log |
| Ontology workspace | 90 passed, zero failed, zero ignored; strict Clippy passed | M6-ontology-final.log |
| Final additional corpus-layout test | 1 passed; this test was added after the full run started | M6-corpus-layout-final.log |
| Final ontology formatting | Passed after formatting the added test; no production behavior changed | M6-ontology-format-final.log |
| Exact Rust 1.85.0 | Core and ontology workspace/all-target/all-feature checks passed | M6-msrv-final.log |
| Actual immutable product bundle | 10 recorded operation groups passed, including actual core explain, CLI/FEP/Node IPC, read-only rejection and unchanged compiled IR | M6-product-final.log |
| Python 3.14.3 actual IPC | Async/sync SPARQL, typed result, truncation and write rejection passed | M6-python-final.log |
| Ontology dependency declarations | 103 packages passed | M6-ontology-licenses.log |

Tested development-profile bundle: `../dist/m6-windows-x64-validated/` (includes standalone `plugness-onto`). The final production frontend binaries were rebuilt after formatting and their SHA-256 matched this tested bundle. Core was built with default features after the all-feature test campaign. Source and bundle hashes are recorded in M6-source-inventory.json. These are not release-profile performance claims.

Final regressions found and fixed real defects: Windows shell lexical mismatches against native PowerShell AST; missing inferred maximum enforcement levels and nested origins; fictitious rdf:nil collection members; class-target projection; missing R23a premise evidence; missing FEP explain resolution field; RDF canonicalization performance and Turtle nesting boundary errors. Failed runs and pre-fix logs remain historical, not final acceptance evidence. The initial Linux script CRLF failure and missing sibling YAML test executable were runner prerequisites, corrected before the final runs.

The 91 ontology tests contain larger independent fixtures and generated campaigns: 27 positive/27 near-miss rule cases, 272 positive/175 negative field fixtures, 13 invariant pairs, 12 named query results, 23 actual named-query command invocations, and 2,000 generated property cases. These fixture counts are not added to the Rust test total.

## Catalogue and campaign boundaries

The six WBS completion packages have implemented production paths and verification tooling. This is not six unconditional acceptance verdicts or 230 individually certified ONT composite cases. M6-ONT-CATALOG.json preserves all exact IDs, expected outcomes and suite pointers. See M6-INFERENCE.md, M6-INVARIANTS.md and M6-CATALOG-FUZZ.md for supported behavior and specific contradictory catalogue expectations (including TC089/106/108/163).

All 20 local fuzz corpora, five Windows 120-second mutation campaigns, PowerShell AST 100,000-command comparison and 50 regex plus 50 glob adversarial inputs passed. Full hosted Linux sanitizer budgets, dictionary coverage comparison, seeded-defect hosted execution, million-input nightly runs and released pinned/latest artifacts retain separate judgments. A random R1/R2/R3 oracle plus the 27-rule fixture matrix does not certify a full independent 27-rule random confluence campaign. Direct SPARQL library callers must supply external supervision for pathological pure VALUES algebra; product CLI and FEP have process deadlines.

Next implementation milestone: M7. No M7 implementation is claimed here.

Linux fuzz evidence: `M6-linux-fuzz-final.log` passed all20 corpus/regression targets
in10.483s and the actual POSIX dash100,000-command comparison. Both Windows and
Linux local corpus budgets are observed passes; hosted sanitizer budgets remain separate.

Final test-fixture portability: the older dual_frontend and shared_scenarios tests
now use the native temporary directory, allowing read-only source mounts. Their
six Windows tests passed in M6-native-fixtures-windows.log; they are reruns, not
additional unique tests. Final all-target ontology lint also passed in
M6-ontology-lint-final.log. M6-ontology-final.log retains the initial formatter diff
for a concurrently added test; the separate final format log is authoritative.

## Final Linux consolidation

M6-linux-final.log completed with exit0: ontology workspace91, core IR library373,
and core library425 passing tests (**889 total**, zero failures, five ignored core
entries). The all-target/all-feature core check also passed on Rust1.85.1. Ignored
entries are not counted as passes. This is the defined M6 Linux scope, not a claim
that every Windows integration test ran again on Linux. The final standalone fuzz
and actual dash reference results are recorded above. The prior read-only-fixture
failure is preserved in M6-linux-before-native-fixtures.log.

No further M6 feature implementation is pending in this checkpoint. Formal
catalogue contradictions, complete composite-case verdicts and specifically
budgeted/hosted/released-artifact judgments remain in the ledgers for their
appropriate later stage, as requested by the user.
