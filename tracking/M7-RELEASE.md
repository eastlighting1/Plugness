# M7 source distribution, compatibility and dependency audit

Scope: WBS 6.4, 9.1 and 9.2. All files and tool outputs stay below Implement.

## Implemented and locally verified

- `tools/dev-link.ps1` builds a fresh, immutable development link directory from three supplied executable paths. It copies bytes and hashes both frontend executables in `frontends.lock`; rebuilding the source executable cannot silently change a pinned set. A real M6 executable set was linked successfully in `dist/m7-dev-link-check`.
- `tools/test-compatibility.ps1` checks each supplied frontend lock hash, then runs the actual product parity/round-trip script twice: latest core/latest frontends and latest core/pinned frontends. Final local M7 release core/frontends and M6 development pinned frontends passed on Windows; see `M7-compatibility-results.json` and `M7-compatibility-presets-final.log`. The earlier M6/M5 pair is retained in `M7-compatibility-m6-m5-history.json`. This does not certify independently published releases.
- `ci/m7-workflow.yml.template` runs fresh source builds on Windows/Linux, mandatory audit tools, source/CLI artifact upload and scheduled independently supplied latest/pinned artifact tests. `fetch-compatibility.ps1` requires explicit HTTPS URLs and SHA256 repository variables; missing release inputs fail instead of producing a passing matrix. Workflow deployment is external to the Implement-only checkout.
- `tools/source-distribution.py` writes an uncompressed deterministic tar with sorted paths, fixed timestamp/ownership/modes and a file SHA256 inventory. Includes all three workspaces, local patched dependencies, locks, schema/contracts, fixtures, tools and documentation. Includes top-level acceptance/handover prose and structural catalogues; excludes generated targets, runtime trees/logs, downloaded toolchains and self-referential build reports. Package publication remains deferred.
- `tools/dependency-audit.mjs` runs actual `cargo deny` and `cargo audit` against six locked workspaces, first requiring the source-patch guard. Final report `M7-dependency-audit.json`: 12 commands passed. Tool versions: cargo-deny 0.22.2 and cargo-audit 0.23.0, downloaded from official release assets with GitHub-published SHA256 verification. Duplicate dependency and unused license allowances are warnings, not hidden failures. Internal path dependency versions are explicit; wildcard registry versions remain denied.
- `tools/license-notices.mjs` checks all dependency declarations and emits 132 unique third-party entries with license text and attribution. Final `M7-license-notices.json` has zero missing texts. Oxigraph notices use exact package repository commits; winapi GNU artifacts use the project's 0.3.9 shared notice. r-efi and unicode-casefold publish no separate license files: their explicitly offered Apache-2.0 alternative uses the standard license text and preserves package authors, clearly distinguished from a recovered upstream notice.

## Security findings fixed in this milestone

The first actual audit found RUSTSEC-2026-0459 in bundled SQLite and RUSTSEC-2026-0194/0195 in quick-xml. These were actionable findings, not unavailable integration prerequisites.

SQLite keeps the existing Rust1.85-compatible libsqlite3-sys0.30.1 wrapper and vendors checksum-verified SQLite3.54.1 amalgamation from libsqlite3-sys0.39.1. `vendor/libsqlite3-sys/PLUGNESS-PATCH.json` records provenance. Cargo audit skips local path dependencies: a green audit alone does not prove this patch. `tools/security-patches.mjs` additionally checks three hard-coded source hashes and every resolved workspace graph, requires the patched path and bundled feature, and rejects SQLCipher. SQLCipher was not patched and is unsupported by this exception.

SPARQL's sparesults0.2.4 is vendored with quick-xml0.41.0, which preserves the Rust1.85 baseline. XML text and entity events are coalesced until term closure; language, numeric entities, whitespace and invalid entities have regression checks. Existing onto-query8 tests and two security-patch tests passed. Provenance is in `plugness-onto/vendor/sparesults/PLUGNESS-PATCH.json`. No RustSec advisory is globally ignored.

## Build and reproducibility protocol

From the parent of Implement:

```powershell
python Implement/tools/source-distribution.py --out Implement/dist/source.tar
# Use a new directory for every extraction/build. Python >=3.12 safe extraction:
python -c "import tarfile; tarfile.open('Implement/dist/source.tar').extractall('Implement/dist/clean',filter='data')"
Push-Location Implement/dist/clean
./Implement/tools/build-m3-bundle.ps1 -Release -Online -Out (Join-Path $pwd 'Implement/dist/cli')
Pop-Location
```

The extracted source has no build targets; all four CLI/frontend executables must build from its locked manifests. Rust1.85.0 is the source baseline. Compiler/linker versions, OS, executable hashes and elapsed time belong in each build report. Identical source archives are deterministic; executable byte reproducibility across different compiler/linker/OS environments is not claimed. Build with the same compiler, linker, environment and paths when comparing binary hashes.

Linux can run the same PowerShell script with pwsh or perform the equivalent locked Cargo builds. Network is needed only to populate an empty Cargo registry; subsequent builds may omit `-Online`. MIT/Apache licenses and third-party notices accompany distributions. npm/PyPI publication, signing, attestations and SBOM packaging remain the explicitly deferred scope.

## Outstanding evidence boundaries

Real external-host gates, hosted nightly execution and independently released latest/pinned artifact provenance cannot be substituted by local fake-host tests. The local matrix above explicitly names its actual release/development artifact sets. Clean source build results and final M7 frozen artifacts are recorded by the final milestone integration report; this ledger does not turn a workflow template into an executed hosted result.

### Additional 6.4 product gap closed

The existing `doctor` command originally inspected hosts and Trail only. M7 adds `frontend_doctor`: explicit lock loading, platform selection, locked executable hash verification, supervised protocol/IR/version handshake and shutdown. It returns per-frontend compatibility in JSON and text and a failing exit for unavailable or incompatible frontend sets. It never compiles or activates a snapshot. The actual fake executable regression covers compatible negotiation, protocol/version incompatibility, executable tampering and missing lock; see `M7-frontend-doctor.log` (1 passed). Source archive reproducibility was measured by extracting and repacking the immutable baseline archive, with identical SHA256; see `M7-source-reproducibility.json`. The later doctor source delta is recorded separately in the clean-build finalization.

The bundle builder now validates the copied core's explicit `doctor` build flags before publishing `bundle.json`: both `test_support` and `failpoints` must be false. It rejects missing/unparseable flags and does not trust a Cargo profile name. Actual contaminated M7 candidate rejection and M6 production-bundle acceptance passed (`M7-production-guard.log`). A rejected staging directory may remain for diagnosis but has no newly published bundle manifest.


## Observed Windows source-build result

The first isolated source archive completed four optimized builds offline and373 IR tests on Rust1.94.1 in686.51 seconds. This is evidence of clean compilation only: later product checks discovered that its archive filter omitted authored `.plugness/blueprints` preset assets. The initial build and the intermediate `cli-final-verified` bundle are **not valid final distributions**. Their logs remain for diagnosis.

A separate timestamp problem was also caught during the first doctor-source overlay: deterministic tar mtimes caused Cargo to skip recompilation. `M7-windows-before-freshness-fix.json` explicitly invalidates that attempt. The finalization tool now compares archive inventories, verifies changed bytes and refreshes only their freshness metadata before rebuilding. It also checks that the staged source repacks to an identical archive SHA256.

The source walker now preserves authored hidden configuration directories, includes `docs` and authored `eval` inputs, and excludes only named caches/build outputs and explicitly generated evaluation results/plans. `iac-packs/build.rs` now refuses to build when any of the seven required Blueprint asset files is absent or empty. Three archive-tool regressions pass, and `M7-source-assets.json` verifies67 actual archived authored files: all14 preset files, documentation and12 evaluation tasks. The deficient old bundle fails the strengthened independent preset oracle, rather than passing because both frontends return the same incomplete result.

The corrected build-input archive is `dist/m7-source-presets-fixed.tar`, SHA256 `2a5310b4b4c1a42fd6768a688ac417868d60681f798e0623587121a3b5aa9511`, with4599 files. After verified overlay, the YAML and ontology producers actually recompiled in27.83s and26.72s. The corrected11-file Windows release bundle is `dist/m7-windows-clean/Implement/dist/cli-presets-verified`; `M7-windows-final-source-build.json` binds its hashes to that corrected archive. This is a clean baseline plus verified corrections, not a claim of a second empty-cache Windows build.

The strengthened14-project test passes (`M7-release-examples-fixed.json`), independently asserting named Blueprints, tools, instructions, authored files, fences, checks, shields and delegation. Actual release product integration10 groups and Node authenticated IPC pass in `M7-release-product-fixed.log`; Python sync/async integration passes in `M7-release-python-fixed.log`. The bundle guard verifies test_support=false and failpoints=false on the copied core, and doctor checks both locked frontends. Final source distributions can be created after documentation freeze and bound to the corrected build with `tools/verify-source-archive.py`; its report records the actual source count and every difference, including later test-source changes rather than pretending those bytes were identical.

Exact Rust1.85.0 checks and corrected Linux clean builds are recorded by the milestone coordinator. Hosted matrix execution and full-scope external release attestations remain separate from local product tests.

## Final runtime-corrected Windows distribution

The final immutable Windows bundle is `dist/m7-windows-clean/Implement/dist/cli-runtime-verified/`. It supersedes `cli-presets-verified` for the hook receipt, bounded sixteen-client IPC capacity and current-schema SQLite open fixes. The source archive `dist/m7-source-runtime-fixed.tar` contains4610 files (79,831,040 bytes), SHA256 `e2ddef0114a52fa18794142481ccddb964253f3b2d2d60068aefe287527801dc`. Its staged-source repack is byte-identical;29 changed files had freshness metadata refreshed. Platform/core rebuilt in the isolated release target; unchanged frontends were checked by Cargo. The finalization elapsed117.61 seconds. `M7-windows-final-source-build.json` records all11 artifact hashes; the earlier corrected-preset report is retained as `M7-windows-presets-source-build.json`.

Final core SHA256: `69137f2f9d4e53e87d3f856776378da8e56f3a55f567f1c4a2bb7cf9f3d74487`. The copied-core production guard verified explicit false test_support/failpoints flags. The outer shell command nevertheless returned5 because it forwarded the last native doctor host-probe exit after the guarded script had completed. That wrapper status is retained, not recast as a successful exit; the source-build report records the completed guarded build. No exit-code suppression change was applied. Independent final-artifact checks subsequently returned0:14 preset projects (`M7-release-runtime-examples.json`),10 CLI/FEP/Node operation groups (`M7-release-runtime-product.log`), Python synchronous/asynchronous queries and write rejection (`M7-release-runtime-python.log`), and latest/pinned frontend compatibility (`M7-compatibility-runtime-final.log`, `M7-compatibility-results.json`). The generated CLI/schema/diagnostics reference now binds this final core hash. All67 independently named authored archive assets passed against the immutable staged source (`M7-source-runtime-assets.json`).

Linux was rebuilt from the same frozen runtime-corrected source after the earlier corrected empty-cache build. The final immutable bundle is `dist/m7-linux-runtime-verified/`, with core SHA256 `7cebb7954707b504630c842598725c859855c074ba95c0b878625e44926f9684`; the three frontend/ontology executables are unchanged from the corrected baseline. The final Linux build/product process returned0, and14 preset projects plus Python synchronous/asynchronous IPC passed (`M7-linux-runtime-release.log`, `M7-linux-runtime-product.json`). This final delta build is not described as another empty-cache build.

The final delivery source archive `dist/m7-source-delivery.tar` is produced after documentation freeze and checked against these runtime build inputs in `M7-source-delivery-equivalence.json`; `M7-source-delivery.json` records its own hash and size separately to avoid self-reference. Runtime evidence logs and source-bound release-gate JSON remain separate evidence files; the deterministic source archive does not claim to contain every executed report.

## CI strict evidence binding details

The M7 workflow template builds with `-Release`, checks actual archive asset membership, runs independent14-preset checks, and has a separate job for schema/contract checks, trace generation/verification and checker self-tests. Trace success means a structurally checked inventory, not complete-case acceptance.

Every uploaded producer report is hashed by `ci-candidate.py` and bound to the same GitHub commit and run ID. The strict release job downloads artifacts from that run, requires Windows/Linux build and compatibility reports plus trace and explicit full-scope release attestations, verifies their files, then evaluates all20 gates in an isolated evidence/source tree. Missing, skipped, stale, altered or different-candidate inputs fail. It never substitutes the checkout's static local ledger for a release attestation. The full-scope verifier integration must upload `m7-release-attestations` in the same run; until that exists, the strict job intentionally fails instead of certifying partial evidence. Three candidate-validator negative/positive self-tests pass. No hosted run is claimed.
