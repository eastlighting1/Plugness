# M7 demonstration, evaluation and operator documentation

Scope: WBS 6.5, 7.5, 8.2, 8.3, 8.4. Local evidence date: 2026-12-02.

## Demonstration

`tools/test-m7-demo.ps1 -Bundle dist/m7-windows-x64-candidate` passed the named
`m7_document_review_both_frontends_through_native_fake_lifecycle` test. This is
one test containing two complete source-to-session paths, not two extra tests.
The test authors YAML resources, compiles using the actual YAML executable,
exports and recompiles ontology using the actual ontology executable, publishes
each actual compiled snapshot, and sends it into the existing production
preflight/native-fake-driver/lifecycle/check/delivery pipeline.

The initial candidate and candidate-notices core executable was subsequently
identified as an all-features test build (`doctor`: test_support/failpoints true)
because integration-test compilation replaced the shared target binary before
bundling. These are not production-core distribution evidence. Their frontend
executables and the expressly test-only lifecycle remain valid evidence above.
A separately rebuilt default-feature/final release bundle must be used for
production daemon/performance and distribution judgments.

Both notations yield snapshot
`fd52868914744f1ebccd60c8cf5d3f5f24b3b530040c6603b477cb10560eac63`.
The deterministic fake child reports findings/evidence/unchecked_items; Check
validates these required fields, auto-accept reaches `done`, the reviewed source
is unchanged, compaction causes instruction re-injection and the Trail verifies.
Archived IR is rehashed to the same snapshot; session record and fingerprint
retain the identity. Full IR, session, submission and Trail are in
`M7-demo-evidence/yaml.json` and `M7-demo-evidence/onto.json`.

`M7-demo-test.log` is the successful final run. The native fake host uses the
explicit `synthetic-test-observation` measurement fixture. This exercises the
planning/admission contract but is not a physical sandbox probe or a real-model
document-quality judgment, and does not settle G0. Production gate checks are
unchanged. The larger TC-PHI-063–068 composite catalogue cases include additional
negative/interactive requirements; this demonstration alone does not certify
every clause of those cases.

The refactored session suite ran all 20 pre-existing cases: 19 passed in the
sandbox, one loopback proxy case encountered Windows error 10013; its scoped
native rerun passed in `M7-session-proxy-native.log`. The on-demand demo is
explicitly ignored during ordinary suite runs and is executed separately.

## Examples and discovered defect

`tools/test-m7-examples.mjs` initialized all seven presets in both notations and
compiled 14 real projects; their complete resource arrays agree after removing
provenance. `M7-examples.log` records the successful candidate-bundle run.

This found a real preset-generation defect: Project `reviewer` and Blueprint
`reviewer` shared an RDF subject, producing multiple `plg:use` lists. The preset
renderer now puts Project subjects in a separate namespace while retaining the
same fragment-derived name. The regression test covers all seven preset names
and passes (`M7-preset-regression.log`). This is production source, not a test
exception that accepts the invalid output.

## Behavioral evaluation

`eval/tasks/EV-01` through `EV-12` contain pinned prompts, scenario references,
two case definitions and runnable offline scorers. EV-12 has two block outcomes,
reflecting Annex F's explicit absence of a successful-delivery case. The common
scorer uses trusted exported Trail/Ledger/Workcell checks, orders causes C1–C4,
marks missing/infra evidence invalid, validates all 15 result fields, rejects
duplicate identities and reports counts/95% Wilson intervals without one score.
Improvement claims require matching task/case/model/host version, ten valid
samples and disjoint intervals.

`M7-evaluation-self-test.log`: six tests pass, including the required 20 known
cause fixtures (five per cause), precedence/invalid/expected-block handling,
comparison guard, field omissions/duplicates, fixture pins and a real subprocess
budget-stop test. The latter starts two synthetic adapter calls under a two-
micro-dollar Budget and marks the remaining 718 cells not_run.

`eval/batch.py` is on-demand adapter orchestration with prepaid cost reservations,
bounded process time, structured result capture and explicit stop-on-uncertainty.
`eval/planned/cells.json` records 720 not_run cells for one unconfigured model,
three conditions and ten repetitions. `eval/report.md` explicitly contains no
real-model observations. An actual host adapter, measured host gates, real model
identity/credentials and approved evaluation budget are prerequisites for the
full EVL run; local synthetic tests are not reported as behavioral success.

## Documentation

`tools/generate-m7-reference.py` generates the CLI synopsis from the actual
candidate executable, all 15 canonical resource-schema field tables and all
200 diagnostic catalogue rows into `guides/reference.md`. It records the
executable SHA-256. `guides/presets.md` covers all seven starting configurations;
the existing YAML/ontology guides cover authoring levels 0–3. The new
`guides/m7-operations.md` connects plan/measure/apply, Required/Achievable/probe
interpretation, gate closure, evidence reconstruction, approvals/budgets,
reconciliation, recovery and the fake-host demonstration. It links the detailed
M5/M6 operator guides and release ledger.

Final production follow-up: `M7-examples-validated.log` passed all 14 projects
again against the guarded default-feature `m7-windows-x64-validated` bundle.
The reference was subsequently regenerated against the isolated clean release
`m7-windows-clean/Implement/dist/cli-final-verified/plugness.exe` (SHA-256
`8997e29850f72b833a4cb39ed69e184b6f5bf32a268a0e2c605b1b38fbd65c4a`). Actual
Reader development pilot and two release observations, with explicit sampling
and missing-counter limits, are recorded in `M7-READER-PERFORMANCE.md`.

## Source-archive negative control

Final product checks subsequently exposed that the initial clean source archive
had omitted authored preset `.plugness/blueprints` directories. Both rebuilt
frontends could therefore agree on incomplete Project-only output. Parity alone
was insufficient. `tools/test-m7-examples.mjs` now checks an independent authored
contract: required files, exact Blueprint names/tools/instructions/fences,
reviewer Check required fields, Shield linkage and multi-agent handles/links/
delegation. The intact development bundle passes all 14 projects in
`M7-examples-contract.log`; the defective archived release is correctly rejected
at the missing starter Blueprint in `M7-examples-archive-negative-control.log`.
The release work package owns archive membership/hash regression and build-time
asset completeness checks. The earlier clean release is superseded; final
reference generation and release acceptance must use the corrected bundle.
