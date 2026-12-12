# M7 handover and deferred scope

Current implementation-only continuation: see `WBS-IMPLEMENTATION-PLAN.md`,
`WBS-CURRENT-GATES.md` and `WBS-CLOSURE.md`. Later source edits do not inherit
the historical M7 candidate's test or release verdicts.

All implementation and new evidence live under `Implement/`. Source distribution is a build input archive, not an assertion of release readiness. Run `python tools/release-gate` before treating a bundle as releasable. Never replace a missing vendor measurement with a declaration-only host manifest.

## Maintainer entry points

- WBS scope/status: `WBS.md`, `tracking/WBS-STATUS.md`, `tracking/M7-ACCEPTANCE.md`.
- Rebuild: `tools/build-m3-bundle.ps1`, `tools/source-distribution.py`, `ci/m7-workflow.yml.template`; read `tracking/M7-RELEASE.md` for exact exercised commands and build artifacts.
- Tests: `tools/test-m6.ps1` (complete Windows regression), `tools/test-m7-linux.sh` through `tools/run-m5-linux.ps1`; use offline locked dependencies, jobs1 and incremental0. Tests and bundle copying must not run concurrently against the same Cargo target. Build default production features last and verify `failpoints:false`, `test_support:false`.
- Trace: `tools/trace-check` regenerates the complete catalogue; `--check` detects drift; `--gate` enforces evidence obligations. A complete catalogue is not a complete set of passed composite cases.
- Security: `tools/security-patches.mjs` verifies the actual vendored patches in addition to RustSec/deny. Cargo audit skips path packages; do not remove this guard. SQLite SQLCipher features are not supported by the backport.
- Operations: `guides/m7-operations.md` and generated references named in `tracking/M7-DEMO.md`. Recover through recorded snapshots and Trail verification; do not edit state databases to satisfy a gate.

## Deliberately deferred product scope (WBS9.4)

| Scope | Reason | Return condition | Owner role |
|---|---|---|---|
| Installers, package-manager publishing, signing, SBOM/attestation publication and auto-update | WBS deferred distribution scope; local dependency/source identity reports do not constitute these published deliverables | Approved distribution/support targets and verified release gates | COR/PM |
| macOS, ARM and additional platforms | Current supported build targets are Windows x64 and Linux x64 | Platform-specific permission, filesystem, host and conformance evidence | COR/HST |
| External Backend/Extension adapters beyond implemented contracts | Implemented built-in and fixture adapters bound current acceptance | Adapter owner supplies conformance, isolation and failure evidence | COR/SEC |
| Automatic pack recognition on export | Expanded deterministic export is the current contract | Versioned recognition specification preserving round-trip semantics | FRN/ARC |
| Pack parameters | Baseline scope deliberately excludes parameterized packs | Approved syntax, expansion and versioning contract | FRN/ARC |
| Mixed YAML and ontology projects | One authoritative frontend owns each project | Defined conflict, provenance and source-update semantics with fixtures | ARC/FRN |

## Open verification is separate from deferred product scope

Named host G0 experiments and real-model evaluation need authenticated target versions, run conditions and a budget. ENV-E performance needs a dedicated reference runner; the local multi-build workstation is not one. Seven consecutive nightly fuzz results cannot be invented from a short run. Published pinned/latest compatibility must be measured against the actual published artifacts.

The full composite catalogue and mandatory requirement-to-assertion mapping also contain unresolved verification work. This is **not** an external environment prerequisite and **not** a new deferred feature: see the exact per-ID residuals in `M7-COVERAGE-PHI-review.json`, `M7-COVERAGE-NFR-review.json`, `docs/test-gaps.md` and `target/trace.json`. Preserve the red/missing release gates until corresponding executable assertions and results exist. M6 catalogue contradictions and CR-M7-001 require baseline-owner decisions; no owner approval is fabricated.

Next maintainers should start from the release-gate output and fix one concrete missing or red item, then rerun only its affected scope and update source-bound evidence. Keep previous failed runs; successful reruns supersede only their named scope.
