# M3 YAML / ontology requirement evidence

Reviewed 2026-12-02 against `Test/cases/TC-YML.md`, Annex D1 and Annex D2.
Paths below are relative to `Implement/`. This is a requirement-to-evidence
review, not a declaration that 199 catalogue cases were executed verbatim.
The final Windows workspace inventories are YAML **301** unique tests and
ontology **42** unique tests (workspace `--list` baseline plus the executed ToolName regression). Executed
evidence comprises YAML's 294-test baseline, the inferred-origin regression,
the 1000-case formatter/export campaign and five complementary seeded
properties; ontology's 38-test baseline plus two canonicalization regressions
the actual-process scalar-partition test and the ToolName naming regression. These counts are not substitutes
for YML199, nor are 272 field fixtures 272 Rust test functions.

## YML199 catalogue ranges

| Catalogue range | Implemented source and executable evidence | Acceptance boundary |
| --- | --- | --- |
| 001–008, 009–016, 017–021 | `plugness-iac/crates/iac-syntax`; `tests/{conformance,strict,surface_scalar,parser_regressions,cst}.rs` | Forbidden constructs, scalar/encoding/position and exact bounds exercised. |
| 022–027 | Syntax fuzz harness, saved regressions, `plugness-iac/tools/fuzz*`, retained `evidence/*fuzz*` | Retained campaigns and parser-gate records remain separate from the M3 unit run. |
| 028–034 | `iac-loader/tests/loader.rs` | Discovery, reading order, source sets and limits. |
| 035–044 | `iac-loader/src/secure_tests.rs`, loader tests | Windows junction checks passed in the authorized workspace. Linux counterpart evidence must come from the Linux run, not Windows. |
| 045–050 | `iac-loader/tests/references.rs` | Typed references, opaque text, secret references and no interpolation. |
| 051–060 | `iac-model/tests/{envelope,hints,core_parity}.rs` | Envelope and embedded core validation. |
| 061–067 | `iac-model/tests/{surface,references,contribution}.rs` | Surface conversion and opaque-value boundaries. |
| 068–072, 073–080, 081–089 | `iac-packs/tests/{catalog,content,prepare}.rs`, protocol pack tests, neutral preset generation | Pack scope/order/hash/lock and six neutral packs. |
| 090–100 | `iac-merge/tests/{integration,origins,rule_origins}.rs` | Five-layer merge and provenance. |
| 101–109 | `iac-merge` module tests and `plugness-ir` run-override tests | Operators, protected denies, limits and typed overrides. |
| 110–120, 121–124 | `iac-rules/tests/{integration,m1_conformance,m1_invalid_dynamic}.rs` | Shorthand expansion, conflict and layer behavior. |
| 125–132 | `iac-rules/tests/brief_integration.rs`, `iac-tools/tests/brief_vectors.rs` | Brief template/instance contracts. |
| 133–141 | `iac-tools/src/{yaml,migrate}.rs`, protocol compile tests, `iac-protocol/tests/m3_core_operations.rs` | Real init/fmt and plan-only migration; the current release has no historical migration step. Detailed TLS boundaries below. |
| 142–146 | `iac-tools/src/{schema,explain}.rs`, `schemas/`, schema generation example, core tools bridge | 17 schemas and 41 explain entries checked. Emitted-code evidence is a separate corpus assertion, not the explain entry count. |
| 147–154 | `iac-diagnostics` tests, `iac-protocol/src/compile/pack_diagnostics.rs`, `tests/DGN-TRACE.yaml` | Actual diagnostic shape, source positions, sorting, stage stops and origin. |
| 155–163 | `plugness-core/src/{config_golden,golden_image}.rs`, `iac-protocol/tests/m3_core_operations.rs`, `tools/product-tests/m3-product-parity.ps1` | Freeze/verify/drift/diff and admitted-image primitives pass locally. Actual host session execution and later service admission are distinct integrated verdicts. |
| 164–173 | YAML exporter and its protocol self-check; ontology `tests/dual_frontend.rs`; real CLI runner | All 15 kinds, layout, literal references, actual cross-frontend recompilation and target refusal. The single-domain normative mismatch below prevents a universal-valid-IR claim. |
| 174–183 | `iac-protocol/src/tests.rs`, `tests/{server_process,core_client,m1_generated}.rs`, retained M1 performance evidence | Framing, handshake, purity, panic recovery and 200-project reproduction. Cross-platform/performance claims require their dedicated records. |
| 184–191 | `tests/*TRACE.yaml`, `tools/check-*-trace.mjs`, retained corpus/fuzz/performance records, 13 shared source trees | M1 trace is retained; the M3 tables here add new tool/export evidence. The 1000-case fmt/export campaign and five complementary 1000-case properties are now executable, with logs below. Full M3 line coverage or an executed cross-platform CI job is not inferred from unit counts. |
| 192–199 | `iac-model/tests/m1_invalid.rs`, schema validation regressions and `plugness-ir` resource/conditional tests | Reconciled names, conditional requirements, uniqueness and parent-object constraints. |

## YF-TLS-01–16 (WBS 4.8)

| Requirement | Evidence / scope |
| --- | --- |
| 01–03 | Seven neutral presets in `iac-packs`, real init and compile tests; six-preset cross-frontend subprocess round trips plus multi-agent init coverage. CLI runner validates actual initialized bundles. |
| 04–06 | `iac-tools/src/yaml.rs` uses CST trivia, canonical mapping order and scalar rules; formatter tests and export fixed-point checks. `iac-syntax/tests/cst.rs` retains comments. `tc_yml_187_thousand_formatter_export_properties` completed 1000 valid-generated cases with fmt fixed-point, comments, scalar/CRLF/indentation variants and parsed meaning equality; every exported IR is recompiled in memory. See `m3-fmt-export-1000.log` (552.24s). |
| 07 | `iac-protocol/src/tools.rs` source discovery/read-only results; `yf_tls_fmt_readonly_invalid_discovery_and_migration`; actual core test `init_accepts_empty_project_and_formatter_preserves_parse_diagnostics`. |
| 08–11 | `iac-tools/src/migrate.rs` registry traverses synthetic a→b→c, rejects unknown targets, and returns a no-op for supported v1alpha1. Actual CLI plan/write flow tested. No historical migration is invented for this single-version release. |
| 12–14 | `iac-tools/src/schema.rs` composes 17 embedded schemas, preserves annotations and checks stored generated output. `schemas/` is the checked-in artifact; no project/network schema reads. |
| 15 | `iac-tools/src/explain.rs` checks all 41 unique entries have cause/resolution/example and rejects unknown code. |
| 16 | `m3-explain-coverage-current.log` and the current invalid-corpus logs revalidate the 41-code table. The retained M1 baseline records 61 real FEP cases / 39 codes plus actual pure components and wire adapters for PLG-1003 and PLG-5001. This scope distinction remains explicit; not all 41 are reachable through the sealed production FEP catalogue. |

## YF-CNV-01–10 and YF-GLD-01–05 (WBS 4.10)

| Requirement | Evidence / scope |
| --- | --- |
| CNV01–03 | `iac-tools/src/export.rs` handles all15 kinds, sorted permitted paths, expanded specifications and reserved Windows basenames. `yf_cnv_all_fifteen_kinds_literal_references_opaque_json_and_ontology_origins` checks opaque data is not confused with authoring syntax. Universal valid-IR acceptance is limited by the normative mismatch below. |
| CNV04,06 | Formatter canonical output, quoted on/off, amount strings, literal free-text file:// and fixed-point tests. |
| CNV05,09 | Ancestor-origin lookup and layer comments; `ontology_inferred_origin_uses_ir_subject` fixes and tests the actual IR `subject` location instead of the nonexistent `derivation.subject`. Cross-frontend resources remain equal. |
| CNV07 | Protocol export recompiles returned files in memory and compares normalized resources; mismatch returns `export_roundtrip_mismatch` and differing paths. |
| CNV08,10 | Pure expanded exporter; repeat export and process round trips. No pack recognition or shorthand restoration. Cross-OS equality requires actual comparison artifacts. |
| GLD01–02 | Loader raw input hashes, exact pack files/hash reconstruction, core freeze payload and actual freeze/verify test. Existence-only data references remain outside influencing inputs. |
| GLD03–04 | Different-root reproduction, loader file-set/read restrictions, 200-project repeated processes and golden admitted-image logic. Native Windows evidence does not independently prove Linux parity. |
| GLD05 | Actual core freeze→verify unchanged, source drift and restore tests plus product runner. |

## OF-DET-01–08, OF-CNV-01–12, OF-PAR-01–09 (WBS 5.9)

| Requirement | Evidence / scope |
| --- | --- |
| DET01–03,08 | `m3_determinism.rs` tests eight reordered serializations, changed prefixes/blank labels/comments/CRLF, snapshot equality and equal-input full IR; graph/projection use ordered collections. `onto-graph/src/canonical.rs` additionally implements D2 13.2 structural forms and SHA-256 16-hex labels, sorted canonical triple keys, duplicate-sibling rejection and list multiplicity preservation; exact-digest and nested relabel/reorder regressions pass. Labels are comparison keys, not node identities, so identical objects in different owners are not merged. |
| DET04–06 | Compile graph path is pure and single-threaded; bounded integer/string value conversion, datatype rejection and deterministic collections. No parallel-worker merge branch exists. |
| DET07 | Six profile expansions, all15 expanded export and actual recompile tests compare normalized resources. |
| CNV01–02,05,11–12 | `onto-project/src/export.rs`, frontend `operations.rs`, actual dual FEP tests and core conversion self-check. Only IR input is used; YAML output delegates to YAML FEP. |
| CNV03–04,06 | Named resources/VO/list rendering, explicit empty markers, all-kind normalized fixed-point test and Windows reserved-basename regression. Broad random-IR fixed-point campaigns are not claimed. |
| CNV07–09 | Origin comments, Unicode strings and condition/list renderer; all-kind fixture covers real values. Exact every-origin/style/name partition still needs its own assertion before claiming exhaustive conformance. |
| CNV10 | Core structural validation and projection/self-check reject unsupported fields; no silent successful data loss. |
| PAR01,04 | `tests/shared_scenarios.rs`: 13 authored YAML/ontology scenario pairs, actual FEP compilations, independent expected diagnostic code counts and projected values. Static configuration comparisons do not execute the scenarios' later runtime semantics. |
| PAR02 | `contracts/vocab-map.json` pins 238 leaf/opaque mappings across 15 core schemas. `every_core_schema_leaf_has_a_checked_vocabulary_mapping` rejects missing mappings and unreviewed T2 additions; recursive Condition/JSON Schema stays at its encoding boundary. |
| PAR03 | `conformance/fields`:272 valid Turtle fixtures/expected fragments (270 projection rows + 2 authoring expansion rows),175 invalid distinct data-property mutations with independent expected codes. Invalid corpus covers types, dollar lexical values and malformed JsonText; it is not a claim of every combination of every constraint. |
| PAR05–07 | Six-preset real YAML→onto→YAML process loops, all15-kind loop and profile neutral-content tests. Thirteen scenario source parity is separately tested; a round-trip campaign for every possible valid IR is not established. |
| PAR08 | `ci/m3-workflow.yml.template` and compatibility contracts provide integration scaffolding. A separately released latest/pinned core artifact pair and actual scheduled-run evidence are still required; compatibility execution reaches its WBS6.4/M7 gate. |
| PAR09 | `plugness-onto/docs/parity.md` records authoring-only facilities, IR effects, optional methods and the default-domain mismatch. |

## Remaining verdicts: distinguish prerequisites from local evidence limits

* Physical Claude/Codex host credentials, measured enforcement, production
  inventory and real-session G0 results are external prerequisites. Local fake
  adapters and declared capabilities do not certify them.
* Linux/Windows artifact comparison, separately released latest/pinned core
  compatibility and scheduled-run evidence require the matching execution
  environment/artifacts. Retained M1 records remain scoped to their revision.
* Full runtime routing/delegation/egress/connector effects and service admission
  follow their M4/M5 components; they are not completed by compile parity.
* Annex B permits one Domain without `default_domain`; D1 derives a default for
  every single-domain YAML project. Thus a valid direct IR can fail YAML export's
  identity self-check. Resolving the normative conflict is required before
  claiming CNV01/PAR06 universal expressiveness. The implementation refuses
  mismatching conversion rather than modifying meaning silently.
* The 1000-case campaign provides bounded formatter/scalar property evidence;
  it does not prove every possible input. Every export style/
  origin partition, a full
  catalogue-case-to-assertion closure are **local audit/verification limits**,
  not external-host blockers. The tables name actual evidence and do not label
  these unproved clauses complete.

## Guides and commands

`guides/yaml.md` and `guides/ontology.md` use the canonical
`pwsh -File Implement/tools/build-m3-bundle.ps1 -Out Implement/dist/my-m3-bundle`
from the repository root. Both frontend binaries are required in the M3 bundle.
The actual runnable two-file examples are compiled by `dual_frontend.rs`.
`fmt`, `migrate`, `schema`, `explain` are YAML optional capabilities; ontology
does not advertise them. `freeze`, `golden verify`, `convert`, `pack lock`,
`validate` and `init --frontend onto` are implemented core command paths. Query
and production-host success are not promised by these guides.

## Final local closure deltas

D2 13.2 now runs before graph compilation. Its iterative structural canonicalizer
computes exact 16-hex SHA-256 comparison labels and UTF-16 sorted triple keys,
rejects equal sibling value objects with PLG-3110, and preserves equal list
elements and identical objects under different owners without merging identities.
Regression tests cover exact digest, reordered/relabelled nested lists and named
list tails. The existing semantic/profile/process tests remain in place.

TC187 complementary file-order, set-order, append/prepend formula, pack newline
hash and edit-suggestion properties each run 1000 cases in
`iac-rules/tests/tc187_seeded.rs`; see `m3-tc187-seeded.log`.
The formatter/export campaign completed 1000 cases with exactly 1000 asserted
completions and 2000 export self-recompilations. The separate
`generated_scalar_partitions_cross_actual_frontend_processes` test verifies
eight scalar partitions through 32 actual ontology/YAML FEP operations with
snapshot equality (7.58s). Related strict clippy and fmt checks pass.

The final ToolName naming correction applies D2 14.2's exact ASCII safe-name
pattern. A dotted name is preserved directly only when the IR declares that
Connector and tool; other dotted names and leading-underscore names use the
16-hex hash local name plus `plg:toolName`. The new regression checks all four
branches and projected name preservation. The complete onto-project slice
passes nine tests on current Windows; the focused regression also passes on
exact Windows Rust 1.85.0 and pinned Linux Rust 1.85.1. See
`evidence/m3-toolname-msrv.log` and `evidence/m3-toolname-linux.log`.
