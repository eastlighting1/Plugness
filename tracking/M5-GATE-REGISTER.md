# Gate register at M5

Historical checkpoint. Current follow-up and implementation-only verification
deferrals are recorded in `WBS-CURRENT-GATES.md`; future-tense statements below
describe the M5 checkpoint, not missing current M6/M7 implementations.

This register manages WBS 1.3 and the M5 endpoint of 7.3.6. It is not a fabricated `docs/g0-report.md`: VT-G0-20's closed report format permits only measured pass or failure of every closure plan. An unexecuted vendor experiment is neither. Previous acceptance ledgers remain the source of historical evidence.

| Gates | Evidence available | Remaining prerequisite / next judgment |
|---|---|---|
| G0-01, G0-02, G0-03 | Claude payload parsing, explicit hook decisions, lifecycle/context/usage paths and synthetic host tests | Run the prescribed scripts against the authenticated target Claude version on both platforms. Verify timeout failure, compaction context, usage and settings isolation. |
| G0-04 | Separate managed session factory, exact observed inventory gate and immutable delegated authority | Actual vendor delegation/forbidden-tool observation. |
| G0-05, G0-06 | Codex App Server transport, actual synthetic process callbacks, generated config, runtime approval/control and pinned resume | Actual Codex approval coverage and option/config isolation measurements; do not infer them from schema export. |
| G0-07 | Windows process/pipe/private-directory infrastructure and fail-closed capability admission | Compare actual sandbox environments; record L2-only fallback if L3 cannot be measured. |
| G0-08 | Trusted probe adapter and evidence-bound doctor path | Measure each target host's enforcement without model calls, or explicitly record cost for plan C. |
| G0-09 | Apply-generated hook/MCP settings | Optional vendor plugin install/uninstall experiment; retain apply-files fallback until measured. |
| G0-10 | Node/Python IPC fallback and native daemon tests in M4; M5 adds Knowledge/Watch/classifier calls | Clean packaged installs and required vector campaign on both platforms. |
| G0-11 | M5 fixed-schema MCP gateway and external-process fixture implementation | Both actual vendor hosts calling valid/invalid proxied inputs; stdio is the declared supported transport. HTTP MCP is not implied by HTTP connector support. |
| G0-12 | M4 native Windows pipe, atomic replace and long-path regression evidence | Exact 10,000-iteration/second-user/500-command matrix; privilege-dependent symlink observations remain explicit. |
| G0-13 | Existing hook/daemon paths and retained performance evidence | Prescribed actual-host one-shot warm-p95 measurements on both platforms. |
| G0-14 | M1 YAML parsing, positions, rejection corpus, license and fuzz evidence | Retain M1 report scope; ordinary test totals do not extend a shorter fuzz campaign to ten minutes. |
| G0-15, G0-16, G0-17 | Genuine ontology frontend and retained M1b/M3 parser, shape, canonicalization and origin tests | M6 query-depth work remains separate; preserve exact canonicalization/span evidence and candidate-library limits. |
| G0-18 | Immutable local bundles with executable hashes and frontend lock verification | Clean wheel/npm installation acceptance at release packaging. |
| G0-19 | Locked offline workspace builds and exact MSRV checks | Clean independent-repository distribution/pinning acceptance at release packaging. |

No gate is marked `fail_all_plans` merely because its environment or vendor experiment is absent. A Change Request is required only when the prescribed closure plans have actually failed. Unmeasured capabilities remain unavailable to admission; local integration can proceed through explicit synthetic fixtures without changing that verdict.

After M5's source freeze, record its concrete gateway evidence in M5-NETWORK.md and consolidated executions in M5-ACCEPTANCE.md. Re-run relevant vendor gates when the measured version range changes.
