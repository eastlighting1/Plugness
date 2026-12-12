# Current M0 readiness and acceptance boundaries

Updated 2026-12-01. This page supersedes the earlier 960/972-test inventory.
Chronology belongs in PROGRESS.md; current executable evidence is in
check-m0-latest.log, msrv-latest.log, msrv-workspace-latest.log,
m0-acceptance-latest.log and linux-msrv-latest.log. A started or interrupted
command is not a passing result. No complete milestone is certified here.

## Work performed now

| WBS | Concrete current artifact/evidence | Boundary still requiring later work |
|---|---|---|
| 1.4 / CON-9 | Core and YAML Rust workspaces; MIT/Apache texts; executable Windows/Linux local runners; offline locked dependency checks; license declaration allowlist | Ontology product/repository delivery, remote hosted CI activation, release packaging and actual host credentials are not manufactured by a local test. |
| 2.2 / 2.3 | IR schemas, version constants, generated diagnostic catalog and client/fake protocol tests | Both complete real frontend implementations must still exercise the common protocol. |
| 2.4 | Versioned local corpus 1.0.0 with file hashes, requirement IDs, exact expected canonical/resource/diagnostic/decision results; independent field-table fixture | Full scenario corpus grows with later runtime/frontends. No remote release asset was published. |
| 2.6 | Machine-readable compatibility axes and latest/pinned set definitions, consumer, release-order procedure | Nightly latest/pinned execution requires both real frontend release artifacts and a final frontend lock. |
| 3.1 | 18-row reviewed register, dependency/source purity inspection, canonical and default-deny vectors, actual MSRV checks, native frontend process containment, license files | Complete Linux Workcell/private-store/daemon parity and host behavior belong to their later runtime implementations. |
| 3.2.1 | All 406 rows reviewed; 274 normative field rows, independent path/grade/required/default/range/enum assertions; all resource kinds and conditional mutation tests; Brief NUL validator repaired | Field rows containing execution behavior (SQL/HTTP/Knowledge/Cache etc.) retain those runtime obligations. Schema acceptance is not backend execution. |
| 3.2.2–3.2.4 | All 246 rows reviewed; normalized snapshot identity tests; typed 21-field Fingerprint and Brief hash; dependency closure tests; all 200 diagnostic explanations; generated defaults checks | Actual start-step observations, host capabilities, runtime source watcher/receipt enforcement and later component execution remain separate producer/integration responsibilities. |
| 3.3 | All 47 rows reviewed; actual fake-process methods, timeouts/errors/hash locks; Windows Job and Linux group/reaper handling; core file publication tracked in M0-33-ACCEPTANCE.md | Both real frontends, runtime-hook process monitoring and real-frontend no-network/source review need those implementations. Process containment is not a network sandbox. |
| 3.9.6 | Shared 37-entry operation vocabulary and eleven agent tools have a machine-readable drift check; existing common core service APIs remain | Vocabulary is not a full dispatcher. Actual session/task/Hub/etc. handlers and all-mode parity depend on their later runtime packages; test adapters are not product bindings. |
| 7.1.2–7.1.4 | Real fake process tests; Rust/Node/Python common fixtures; portable CI runner and inactive hosted workflow template; local Linux container validation | Product CLI/hook/daemon parity and remote nightly/host runs are not inferred from these callers. |

## Where detailed evidence lives

- M0-31-ACCEPTANCE.md: all 18 foundation requirements.
- M0-321-ACCEPTANCE.md: all 406 schema/resource requirements.
- M0-322-324-ACCEPTANCE.md: all 246 engine/semantic/default requirements.
- M0-33-ACCEPTANCE.md: all 47 frontend-client requirements.
- M0-COVERAGE.md and m0-requirement-coverage.json: 717 reviewed IDs, exact
  report rows/hashes, candidate references and separately preserved execution
  records. Reviewed does not mean every downstream clause is accepted.
- M0-CI.md: exact local/hosted/MSRV scope and reproducible commands.

## Scheduling rule

Do not leave a present implementation gap labelled as an unavailable integration
check. This pass specifically added missing Fingerprint/explanation primitives,
file-publication handling and native lifecycle handling, rather than deferring
them behind real frontend availability. Preserve original WBS obligations and
later integration gates. Resume frontend expansion only after the currently
available foundation work and final regression checks are settled.
Final verification: Windows stable and exact 1.85.0 each passed 999 ordinary
Rust tests; Linux 1.85.1 passed 511 tests; 14 separate Windows physical-I/O
tests passed. One file-symlink fixture is blocked by OS privilege 1314, and one
ignored entry is an internal subprocess fixture. All eight shared cases passed
through Node/Python. See M0-CI.md for precise scope and reproduction.
