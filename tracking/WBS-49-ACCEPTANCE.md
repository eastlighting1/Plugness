# WBS 4.9 Diagnostics and origins acceptance

Date: 2026-12-01 (Asia/Seoul). Implementation is under Implement/plugness-iac. The independent diagnostics layer and its actual compile integration are implemented; Windows stable/MSRV verification is complete; the aggregate platform record is maintained in M1-ACCEPTANCE.md.

## Implemented behavior

- The new iac-diagnostics crate emits the closed full Diagnostic record: code, severity, message, hint, file, line, column, frontend=yaml, more, and the specified optional resource/keyPath/origin metadata.
- Catalog-backed code messages and hints, bounded escaped value display, secret masking and safe path presentation are exercised. Warning codes preserve the compilation pipeline rather than turning successful resources into null IR.
- Positioned adapters consume real syntax, Loader, model, packs and merge failures. Loader file references and include failures now retain the authoring document and scalar position; a nonmapping document retains its AST position.
- Stage separation prevents later-reference noise after schema failures and preserves independent same-stage failures. Final ordering and the diagnostic cap are tested at the wire boundary.
- Multi-source conflicts retain both locations; pack identities retain name@integer version. Equal values and first-writer provenance remain governed by merge rather than being fabricated in the diagnostic layer.
- IR assembly converts actual JSON Schema `required` origins to canonical set selectors. Opaque data arrays such as const/enum payloads retain index paths; numeric property names are not mistaken for array indexes. This preserves core validation rather than weakening it.

## Acceptance evidence

The DGN trace links all ten requirements to actual tests. `tools/check-m1-invalid.mjs` executes the real frontend and checks exact sorted `(code,file,line,column)` tuples, null IR on errors, warning continuation and recovery across subsequent requests. Literal model cases, dynamic native-path/size/encoding cases, and pure resolver/merge wire cases cover the full 41-code frontend catalog; priority codes require three real-FEP cases each. `tools/check-m1-corpus.mjs` requires the completed test reports before declaring that coverage.

| Check | Result |
|---|---|
| Diagnostics unit/integration tests | Passed in the 280-test Windows checker |
| DGN trace and corpus coverage gate | Passed: ten DGN links, 61 real-FEP cases, all 41 catalog codes |
| Windows stable / exact Rust 1.85.0 | See M1-ACCEPTANCE.md and completed platform logs |
| Linux Rust 1.85.1 | See M1-ACCEPTANCE.md and completed platform logs |
| Native junction/symlink diagnostic corpus | Windows final actual junction corpus passed; Linux evidence tracked in M1 ledger |
| Source manifest | m1-source-manifest.json records the frozen source inputs |

## Boundaries

This report covers frontend diagnostic production and the actual core wire consumer. It does not certify ontology diagnostics, later formatter/migration diagnostics, hosted CI history, or runtime host/session error paths. Those are separate milestone/component obligations. Final results belong in M1-ACCEPTANCE.md and the evidence logs, not inferred from test-count totals.
