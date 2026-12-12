# M7 implementation decisions and baseline upkeep

The WBS dictionary remains the role/milestone allocation for every work package. Its Section6 M7 completion window includes1.1,1.2,2.1,2.4,6.2,6.4,6.5,7.2.13,7.2.14,7.4.3,7.5,7.6,8.2,8.3,8.4,9.1–9.4. No extra numbered WBS item has been invented. The milestone ledgers and `EXECUTION-ORDER.md` preserve the dependency-versus-final-verdict distinction authorized by the user.

| Decision | Rationale and consequence | Status |
|---|---|---|
| Keep Rust1.85 baseline while patching bundled SQLite | Current patched rusqlite requires a newer MSRV. Retain the wrapper API and use checksum-verified SQLite3.54.1 amalgamation; hash/feature guard is mandatory because path dependencies are skipped by cargo-audit. | Implementation decision; exact provenance under vendor/libsqlite3-sys |
| Upgrade quick-xml through a narrow sparesults source patch | Resolves observed namespace-expansion advisories without changing SPARQL engine generations; split text/entity/language semantics have regressions. | Implementation decision; vendor provenance and tests |
| Separate ontology Project and Blueprint preset IRIs | Equal fragment names must not merge their profile lists; all seven presets tested in both notations. | Corrective implementation, no baseline change |
| Add real frontend compatibility inspection to doctor | WBS6.4 requires unsupported combinations to be visible; inspect pinned file hashes and handshakes without compilation or state activation. | Corrective implementation |
| Keep production bundles immutable and reject test-feature builds | Shared Cargo targets can be overwritten by test builds. Final production features and hashes must be checked after regression. | Corrective build control |
| Record incomplete composite verification explicitly | Case inventory, scoped assertion and complete case verdict have different meanings; mapping a case's entire Trace cell to a partial assertion would overstate coverage. | Reporting rule consistent with VT-TRC |

## Change control

No requirement or acceptance criterion was silently relaxed. CR-M7-001 proposes exact terminology corrections and a more precise inspection pattern; M6 contradictions remain in M6 ledgers. Their baseline-owner review is pending, not approved. The user authorized implementation and carrying remaining judgments forward, not fabricated owner review records.

## Risk register

| Risk | Control | Closure evidence / owner |
|---|---|---|
| G0-01…G0-19 vendor/environment assumptions | Keep unmeasured capability unavailable; retain all closure plans and M5 gate register | Version-bound measured reports; HST/SEC |
| RG-01…RG-20 incomplete release evidence | Single fail-closed release-gate command with hashes, source binding, red/missing distinction | All twenty entries green for the same candidate; TST/PM |
| Local dependency patches bypass registry advisory lookup | Mandatory source-hash, enabled-feature and dependency-path guard; full platform regression | Security patch report plus builds; SEC/COR |
| Test executable replaces production binary | Separate clean build target and immutable artifact; test-support feature guard | Final binary feature metadata and SHA256; COR |
| Multi-workspace disk growth and build contention | Reuse tested caches, jobs1, incremental0; remove only verified generated debug symbols if needed | Build logs and explicit scope; COR |
| Statistical measurements contaminated by concurrent work | Record actual workstation/software/power/AV; mark local pilot unqualified | Dedicated ENV-E release-profile campaign; TST |
| Real model cost/causal overclaim | Explicit model/task/condition cells and budget stop; fake-model scorer fixtures are not model evidence | VT-EVL report with actual cells and causes; ARC/TST |
| Baseline contradictions and missing assertion mapping | Keep exact IDs, proposed corrections and scoped references; no blanket passing tags | Owner decisions and additional automated assertions; ARC/TST |

Requirements and test inventories are regenerated from the unchanged baseline; their exact source hashes are retained in the trace report and final source inventory. Source archive reproducibility means equal archive inputs produce equal archive bytes; binary reproducibility is a separate assertion.
