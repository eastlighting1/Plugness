# M3 catalogue review boundaries

Reviewed 2026-12-02 against the actual case titles and their component dependencies.
The WBS lists CFG166, SCH113, YML199 and HST103 under packages ending in M3.
These totals are catalogue inventories, not the number of Rust tests. Several
cases explicitly exercise components whose implementation window ends in M4 or
M5. The following scope distinctions must survive any aggregate completion report.

## CFG (166 cases)

| Cases | Executable evidence and interpretation |
| --- | --- |
| 001–035 | IR document/schema/defaults/origin/canonicalization and Blueprint closure tests in `plugness-ir/tests/{document,m0_document_limits,m0_resource_acceptance,m0_engine_acceptance,blueprint}.rs`; module tests for canonical, snapshot and origin. |
| 036–044 | Core snapshot publication, active reference, source reader, frontend process and reproduce tests. Native atomic no-replace publication is also exercised by actual M3 freeze in the OneDrive workspace. |
| 045–076 | Core IR limits and semantic checks, decision vectors, resource and extended-spec tests. Static configuration verdicts do not certify later connector or network enforcement. |
| 077–086 | Capability assessment and sealed measured-host preparation. Missing physical-host evidence remains unavailable; declarations cannot authorize start. |
| 087–107 | Plan/apply/managed merge/backup/applied-store/drift suites and `apply_ready` native publication. Actual production host settings require the matching verified manifest and measurements. |
| 108–118 | FEP stage validation, loader limits, merge/shorthand, reproduce and pinned source-change checks. Fuzz corpus smoke and bounded input tests are not an unbounded fuzz campaign. |
| 119–132, 134–138 | Reader/evaluator/provenance/response/access/evidence module tests and retained M0 reader measurements. No new latency claim is made by M3. |
| 133 | Library/CLI equivalence is executable; full MCP/daemon surface equivalence depends on the M4 service/admission milestone. |
| 139–146, 148–154 | CLI parser/output/root discovery, error catalogue, schema regeneration, compatibility contract and fingerprint tests. Golden runtime identity is bound to the admitted image rather than a caller-provided ID. |
| 147 | Core diff is executable. Ontology query authoring retains the separate query milestone; it is not silently claimed by conversion support. |
| 155–165 | Alarm schema/static checks, defaults, constraints and unique collections in IR suites. Alarm delivery is a later runtime dependency. |
| 166 | Live key parsing and validation primitives exist; full live application and service integration retain M4. |

## SCH (113 cases)

The structural, reference, default, normalization, field-grade and static-check
clauses are exercised in the IR schema/resource suites, YAML source/schema tests,
and ontology field corpus. The catalogue deliberately combines these with
runtime clauses. In particular, SCH085/091/095/102/104/108 require the corresponding
connector, egress, routing, scaling, knowledge or Watch runtime. SCH029/038/051–053/
060–061/065/074/087/090/094/098/101/113 include live-application or approval behavior
beyond merely preserving schema annotations. Existing lower-level tests are
retained, but those integrated verdicts follow the responsible M4/M5 components.

## YML and HST

YAML syntax, project loading, packs, merge, shorthand, compile, protocol,
format/schema/explain/export and the generated 200-project reproduction suite
are executable separately from runtime host behavior. Current-version migration
is a no-op plan and unknown versions are rejected; a historical version chain
does not exist in this single-version release.

Host catalogue review and probe-control evidence are recorded separately in
`M3-HOST-COVERAGE.md`. Native fake-host execution establishes protocol and refusal
behavior, not authentication, production inventory completeness, or a measured
Claude/Codex enforcement level.

This review is an explicit dependency map, not a claim that all 581 cases have
been executed verbatim on both platforms. Final run logs state the tests actually
executed, failures corrected, and external prerequisites that remain.

There is also a source-document discrepancy: TC-CFG001 expects validation to
activate a snapshot, while IF-CLI14 says validation has no project-file side
effects and only *may* store snapshot artifacts. The existing CLI deliberately
keeps validation read-only; publication is exercised by the explicit checked
publication/apply paths. The catalogue's activation assertion must not be marked
passed by a read-only validation test.
