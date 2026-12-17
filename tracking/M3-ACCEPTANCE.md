# M3 implementation and acceptance ledger
Current review artifact: **`m3-windows-x64-complete`**. This actual-build revision includes the final ToolName IRI correction and supersedes earlier candidate directories. The full actual CLI runner passed (`m3-product-c21eed817cd9405fbf67b94a6339b3b0/result.json`), including ambiguous init, canonical no-op fmt, pack-lock integrity, golden and bidirectional conversion checks. Fresh bundled diagnostics/explanations passed (`m3-explain-coverage-complete.log`); actual build record: `m3-bundle-complete-build.log`.

Updated 2026-12-02. This ledger follows the exact eighteen completion codes in WBS Section 6. Production integration, real frontend source compilation, local bundle execution and native fixture verification are implemented. A local fixture pass is not a real-host capability verdict or a substitute for every clause in the full catalogue. The final evidence sections supersede the explicitly historical initial checks below.

Final verification is consolidated in [M3-VERIFICATION.md](M3-VERIFICATION.md):
Windows core 1,120 ordinary passes plus 14 physical I/O and 1 loopback pass;
Linux 91 distinct M3 checks across native and compiler runs; exact MSRV checks;
the complete 1,000-case fmt/export campaign and five further 1,000-case properties.
The final source inventory and exact review-bundle hashes are retained there.
See [catalogue review](M3-CATALOG-REVIEW.md), [YAML/ontology review](M3-YAML-COVERAGE.md),
[host review](M3-HOST-COVERAGE.md), and [contract discrepancies](../docs/design/rfcs/M3-parity-contract-questions.md)
for the remaining judgments. The next implementation milestone is M4.

## Exact completion scope

| WBS | Work package | Implementation and evidence boundary |
| --- | --- | --- |
| 3.6.6.1 | RuleBuilder stages 6–8 | Ordered checks, sealed checked publication, source/code rechecks and capability gates implemented and tested. |
| 3.6.6.2 | Reader | Pinned/evidence-aware Reader retained; golden preflight and reinjection use the admitted frozen IR after source/snapshot files are removed. Full service-surface equivalence retains M4. |
| 3.6.6.4 | Fingerprint | Actual admitted golden ID is sealed into the runtime fingerprint; callers cannot substitute another ID. Native source-free E2E asserts the value. |
| 3.8.3 | Launcher/unmanaged detection | Native shim preserves argv and verifies original core identity; version/range/controlled-option checks and explicit session-file/attachment audit implemented. Vendor discovery needs audited native metadata. |
| 3.8.4 | Plan/apply/drift/instruction blocks | Sealed measured plan/apply, backups, managed-byte merge, idempotence, drift and applied-record-last publication pass native tests. Ordinary CLI cannot invent physical measurements. |
| 3.8.5 | Doctor/manifests/probes | Declaration/measurement separation, bounded native probes, precise cache identity/TTL/rollback checks and failing-control gates implemented. See host ledger for measured fixture scope. |
| 4.8 | YAML init/fmt/migrate/schema/explain | Seventeen schemas, formatter, current-version migration, seven presets, forty-one actual explain responses and exact emitted-code catalogue gate pass. TTY confirmation is requested only after a validated proposal. |
| 4.10 | YAML export/golden support | Expanded export, origin comments, actual compiler self-check and bidirectional product round trips pass. Universal direct-IR representability discrepancy is recorded separately. |
| 5.9 | Ontology determinism/export/parity | Genuine parser/inference/shapes/projection/grounding plus structural blank-node canonicalization, 272 field rows, 175 invalid typed-field vectors, 238 schema leaves, six profiles and thirteen shared scenarios are executable. |
| 6.1 | Both frontend bundle/lock | Ordered locked/offline build produces all three binaries and their actual SHA-256 lock; actual bundle CLI verifies both producers. Hosted released-artifact comparisons retain 6.4/M7. |
| 6.3 | Freeze/run/verify/diff/convert | Actual CLI freeze/verify/diff/convert, exact pack content/lock checks and source drift pass. Shared native run completes without configuration source/snapshot files and retains measurement gates. |
| 7.2.1 | CFG conformance | Executable configuration suites plus explicit166-case dependency/discrepancy review; see M3-CATALOG-REVIEW.md. |
| 7.2.2 | SCH conformance | Schema/resource vectors, seventeen authoring schemas and ontology field/mapping corpus; later-runtime clauses in113-case catalogue remain with their component prerequisites. |
| 7.2.4 | YML conformance | Actual syntax/loader/compile/tool/process suites and emitted-code corpus;199-case review in M3-YAML-COVERAGE.md, not inferred from unit counts. |
| 7.2.12 | HST conformance | Native adapter/session/probe evidence and explicit103-case boundaries in M3-HOST-COVERAGE.md. |
| 7.3.3 | G0-08 and G0-13 | Carry forward measurements at the real host/platform configuration; fake host success cannot close these gates. |
| 7.4.4 | Probe verification | Native on/off controls, no-approval behavior/MCP fixture fallback, zero-model counters, SQLite FULL and loopback denial tested. M4/M5-dependent controls remain explicit; no all-seventeen vendor probe claim. |
| 8.1 | Two user guides, levels 0–3 | YAML/ontology guides implemented with canonical bundle command; both two-file examples compile through actual FEP binaries and agree. |

## Initial local checkpoints (historical, not final totals)

- `cargo test --manifest-path Implement/plugness/Cargo.toml -p plugness-core --lib golden_image --offline`: four tests pass. Covers canonical bytes, deterministic ID, source-free in-memory load, resource drift, immutable publication, pack omission/tampering/input disagreement and malformed image rejection. This is not an actual host `run --golden` demonstration.
- `cargo test --manifest-path Implement/plugness/Cargo.toml -p plugness-core --lib config_convert --offline`: one test passes. Covers empty-output precondition, file publication, compile-after-write invocation and rejecting changed snapshot. The callback unit fixture is not a two-product parity result.
- `cargo test --manifest-path Implement/plugness-iac/Cargo.toml -p iac-tools --lib --offline`: initial four tests pass; YAML owner adds its export/format tests separately.
- `cargo run --manifest-path Implement/plugness-iac/Cargo.toml -p iac-tools --example schema --offline -- --check`: stored seventeen authoring schemas match regenerated bytes.
- `cargo test --manifest-path Implement/plugness-onto/Cargo.toml -p onto-graph --offline`: initial three parser tests pass (RDF terms/lists/positions, scoped blank nodes/base resolution, malformed/unsupported Turtle rejection).
- `cargo test --manifest-path Implement/plugness-onto/Cargo.toml -p onto-infer --offline`: five tests pass (closure, deterministic derivations, resource-authority restriction, cycles/targets, optional tool module, unsupported OWL and exact twenty-seven embedded rule forms).
- `cargo test --manifest-path Implement/plugness-onto/Cargo.toml -p onto-ground --offline`: three tests pass (class expansion/safe ordering/origins, explicit list order, scope and generated-name collision).
- `cargo test --manifest-path Implement/plugness-onto/Cargo.toml -p onto-shacl --offline`: five tests pass (enabled invariants, qualified counts, supported paths, unsupported component rejection, thirteen shipped invariants, typo and RDF-list/set distinction).

## Prerequisites and carry-forward judgments

The earlier absence of `plugness-onto` was an implementation dependency, not an external gate. WBS 5.9 requires 5.6; 6.1 requires 5.10; 6.3 requires both 4.10 and 5.9. Those missing prerequisites were implemented and exercised through the real FEP source-to-IR-to-export-to-source pipeline. Later ontology query/depth work retains its own milestones.

The M2 real-host authentication/model inventory/enforcement observations, Linux supported Git baseline and Windows symlink privilege are carried forward from `M2-ACCEPTANCE.md`. They should be assessed at the relevant launcher/probe/platform integration point. Missing authenticated host evidence must remain `declared_only`/unavailable/fail-closed as appropriate, never relabeled measured success.

Parser/shape/inference/grounding unit tests establish the implemented paths, not exhaustive Turtle 1.1/W3C SHACL conformance, the complete ontology requirement catalogue, or full M6 acceptance. Later ontology query/invariant/grounding requirements keep their own WBS milestones even where reusable primitives were implemented early.

## Shared source corpus and command integration

`plugness-frontend-onto --test shared_scenarios` now exercises all thirteen D2 OF-PAR-01 scenario names using separate checked-in YAML and Turtle source trees and the actual frontend executables. Twenty-six compile processes agree on normalized snapshot IDs and stored projected-resource oracles. Annex F independent assertions verify ordered Policy rules, empty default-deny Policy, canonical Budget amounts/default timeout, Egress ceilings, delegation/handles, and exact negative code counts (three PLG-5101 plus one PLG-5102; one PLG-6001; two PLG-6002; two PLG-6006). The two authoring-only D2 rows additionally exercise Project profile/import/include/rules and Blueprint profile expansion through a real FEP process. Two tests passed in 9.35 seconds. Runtime routing, budgets, egress and delegation are not inferred from this configuration-level evidence.

The actual OneDrive command runner found and corrected hard-link-only immutable publication and destination-frontend discovery during convert. Native no-replace rename now publishes golden images atomically on Windows/Linux. Freeze consumes the real packs.lock (mandatory for effective packs), validates its exact payload/input set, and rechecks bytes before publication. The runner also invokes both real CLI init variants; final command-level acceptance is pending the separately tracked host-tool declaration integration.

Final configuration CLI evidence: `tracking/m3-product-4c7e1ec0a53545919a54345b281b79e7/result.json` is a passing actual-product run on Windows/OneDrive with the latest core binary. Both frontend init/validate sequences passed; missing packs.lock and modified hashes were rejected by freeze; real pack-lock generation and packed freeze succeeded for both frontends. Source-free image integrity, equal-image diff, both destination-compiler roundtrips, and source drift exit 10 passed. This supersedes the preceding pending host-tool declaration note; bundled manifests now declare the normative ToolName inventory while actual enforcement measurements remain separate.

## Reviewable local bundle

An actual ordered build (without `-SkipBuild`) produced `Implement/dist/m3-windows-x64-validated`: core contract 372 tests passed, then YAML, ontology, and core binaries built with locked offline dependencies. `tracking/m3-bundle-build.log` records the build; `bundle.json` and `frontends.lock` bind the three executable hashes. The bundled CLI reports version 0.1.0. The expanded configuration runner passed again using those exact bundle binaries: `tracking/m3-product-d09600d8ee5047e4b5cb7a8159a06eb3/result.json`. This is a local Windows debug-profile review artifact; it does not claim a published stable release, Linux execution, or authenticated real-host enforcement.

YF-TLS16 exact-set gate now passes: `tracking/m3-explain-coverage.log` compares 39 codes in the canonical 61-case executed FEP wire record plus the two executed resolver/merge boundary cases to all 41 Table 8.5/catalog codes. `plugness-iac/evidence/m3-explain-catalog.json` contains fresh actual FEP `explain` responses for all 41 entries, including exact cause/resolution/example equality. PLG-1003 and PLG-5001 retain their documented component-only boundary. A separate current Windows authoring audit emitted 38 codes; native link creation returned EPERM and is explicitly recorded in `tracking/yaml-explain-events.json`, without fabricating those events.

Final revision supersedes the preceding bundle path: `Implement/dist/m3-windows-x64-final` includes the YAML inferred-origin export correction and core golden-run deadline/terminal cleanup corrections. Ordered real build and IR 372 tests passed (`tracking/m3-bundle-final-build.log`); actual bundled CLI version is 0.1.0. The full expanded configuration command sequence passed against these exact final binaries at `tracking/m3-product-34897b364fce4ecb8341e676198c9386/result.json`. The 41 actual explanation responses were regenerated from this final bundled YAML executable before the exact-set gate passed again.

The `m3-windows-x64-final` directory is a superseded candidate pending the subsequent ontology canonical blank-node source freeze and campaign. Its successful checks apply only to its recorded executable hashes. A later bundle revision must cover the new ontology source state before aggregate M3 acceptance.

Fresh Windows YF-TLS16 closure supersedes the historical-event limitation: the canonical 61-case actual FEP corpus passed under scoped test permission, including real junction escape. Current records are `tracking/m3-invalid-fep-current.json`, `tracking/m3-invalid-model-current.log`, and `tracking/m3-invalid-dynamic-current.log` (all five dynamic producer tests passed). `tracking/m3-explain-coverage-current.log` verifies the exact 41-code set using these fresh records and all 41 fresh actual explanation responses. Earlier sandbox EPERM did not reproduce with the authorized scoped test execution; it is not a native symlink privilege verdict.

TC187 remaining pure-boundary campaigns passed: `iac-rules/tests/tc187_seeded.rs` runs 1000 cases each for file-order invariance through parse/prepare/merge, canonical set ordering and idempotence, ordered `$prepend` + base + `$append`, actual catalog LF/CRLF/BOM hash equivalence, and one-edit did-you-mean/candidate-order invariance. All 5000 cases passed in 5.87 seconds; `tracking/m3-tc187-seeded.log` records seeds and counts. Failure handling prints the base seed and case index. Focused Clippy with warnings denied also passed. These pure-boundary campaigns complement, rather than replace, the actual process-level reproduction campaigns.

Final source-freeze artifact: **`Implement/dist/m3-windows-x64-accepted`** supersedes both earlier candidate directories. The actual build includes implicit-init selection, latest ontology canonical named-tail handling, and final host/core fixes. Updated product runner passed against those exact binaries, including the new ambiguous-init exit-2/no-files assertion: `tracking/m3-product-edf4fe38be6e4aa99b25a15bc06ac106/result.json`. The exact bundled YAML binary freshly passed the canonical 61-case FEP diagnostic corpus and all 41 explanation responses (`tracking/m3-invalid-fep-accepted.json`, `tracking/m3-explain-coverage-accepted.log`). Build record: `tracking/m3-bundle-accepted-build.log`; the bundle includes `VALIDATION.md`, executable hashes, locked frontends and host manifests. Remaining campaign aggregate verdicts are maintained by the main acceptance owner.


