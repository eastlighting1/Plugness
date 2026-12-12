# M6 ONT catalogue and fuzz verification

Date: 2026-12-02. Scope: WBS 7.2.5 and 7.4.2, with OF-TST obligations. All source and artifacts remain under Implement. Source/test implementation is integrated; final root cross-platform logs remain authoritative for the combined source.

## Catalogue and executable coverage

`M6-ONT-CATALOG.json` indexes all 230 exact catalogue IDs: 127 P1, 91 P2, 12 P3. `tools/m6-ont-catalog.py` verifies identity/completeness and retains each expected result and environment alongside concrete suite locations. It does not manufacture PASS verdicts from ID or filename matches.

- Existing independent field corpus has 272 valid expected outputs and 175 invalid field fixtures; new `corpus/valid`, `corpus/invalid` and `corpus/rows` indexes point to the actual checked files. `m6_corpus_layout` checks those references plus 13 invariant groups and 12 named queries. This is not a claim that the 175 field failures separately exercise every one of the 61 diagnostic codes.
- `m6_catalog_security` has five passing tests: TC-ONT-008 invalid UTF-8 byte offset; TC-ONT-013 exact literal/IRI bounds; TC-ONT-014 list4096/4097 and nesting32/33; TC-ONT-224 DTD/entity/remote catalog/path escape and oversized-file rejection; saved long-collection canonical regression.
- `m6_properties` has two passing generated campaigns: 1,000 inference graphs checked against an independent shuffled forward-chaining oracle for the R1/R2/R3 subset, monotonicity, termination and premise-only derivation replay; 1,000 policy graphs checked for deterministic order, repeated-ground idempotence, unique valid IDs and core Policy schema validity. This random oracle is explicitly a subset; the separate inference owner suite checks all 27 forms with 27 positive and 27 near-miss fixtures and derivation replay.
- Invariant owner evidence covers 13 positive/negative shipped fixtures, severity/enablement/stage separation, and 12 exact FX-ACME query row fixtures. Actual CLI checks run all 12 queries on the inferred graph and the eleven applicable source-graph cases; source/inferred differences and hard worker cancellation are tested. See `M6-INVARIANTS.md` for exact names and results.
- Root integration covers native policy parsing, query/explain wiring, diagnostics ordering/capping/privacy and existing frontend/core regressions. See the final M6 acceptance ledger. A shared scenario suite or catalogue index cannot replace the composite steps requiring real host/tool inventories or released pinned/latest artifacts.

## Defects found by these checks

1. Structural canonicalization repeatedly scanned every unresolved blank node. A valid4096-item list exceeded the10-second fuzz budget. Dependency indegrees now resolve each readiness edge once; structural forms and cycle rejection are preserved. Replay: `fuzz/regressions/fuzz_turtle/a3280fa21d1b.bin`.
2. Turtle nesting32 was rejected when its scalar leaf entered `term()`. The bound now applies to entering a new collection/property list, so32 passes and33 fails. The test oracle was not weakened.
3. A second grounding pass collided with its own previously generated Policy. The owner now recognizes only the exact computed G1 result including provenance; authored collisions remain errors.
4. Shell fuzzing also identified oracle representation mistakes: re-quoting can exceed byte/token limits; quoted PowerShell command names are expressions; cmd trailing backslashes require preserving the supported literal representation; PowerShell smart quotes require escaping in a re-quoted literal. Saved inputs remain regressions, but these are not mislabeled production bugs. Separately, root native-reference review found quoted adjacency and smartquote/non-ASCII whitespace ambiguities outside the generated differential families and tightened parser admission.

## Fuzz implementation and observed evidence

`fuzz/src/lib.rs` supplies 20 production-entry oracles shared by a portable supervised mutation runner and cargo-fuzz wrappers: all17 Annex F targets plus catalog/SPARQL/--set. JSON-LD has no parser in this profile and therefore no fictitious parser target. Pure hook and extension frame readers are extracted from, and called by, their actual production consumers.

`targets.json`, synthetic corpus/dictionary checks, SHA-named regression storage, portable delta minimization, five-second ontology/ten-second other input watchdogs, supervisor wall/RSS limits, Linux libFuzzer nightly runner, seeded-defect control, dictionary comparison, shell differential runner and Windows120-second smoke jobs are implemented. `ci/m6-workflow.yml.template` is installable CI configuration, not a record of a hosted run.

| Check | Observed result | Log |
| --- | --- | --- |
| Twenty-target seed/regression replay | Pass, 3.902s, peak sampled RSS97,771,520 bytes | M6-fuzz-corpus-final.log |
| Twenty-target deterministic mutation smoke | Pass, 2s per target, 44.008s total; pre-final PS representation fix | M6-fuzz-smoke.log |
| PowerShell reference differential | 100,000 generated commands matched actual AST parse-only output | M6-fuzz-powershell-differential.log |
| ReDoS timing | 50 nested/overlapping regexes plus50 globs, each under2s on1MiB adversarial text | M6-fuzz-redos.log |
| Rust fallback strict Clippy | Pass | M6-fuzz-clippy.log |
| libFuzzer compile check | Twenty production targets and the deliberate negative-control probe compile | M6-libfuzzer-check.log |
| Dependency declarations | 143 packages pass; libfuzzer NCSA AND obligation retained | M6-fuzz-licenses.log |

All five Windows120-second mutation campaigns passed (table below). The final libFuzzer compile check includes the deliberate negative-control probe; executing that probe remains a hosted sanitizer check. The100,000-command differential generator covers ten explicit literal families; it is not a proof over arbitrary shell syntax. The glob matcher remains dynamic programming, so bounded timing success is not a proof of Annex F's linear-complexity wording. Integer IR canonicalization is asserted after syntactic JSON parsing, because the syntactic reader intentionally accepts general JSON for multiple consumers. Wire framing tests do not certify every dispatcher method's response cardinality.

## Scaling measurement (TC-ONT-226)

Development-profile Windows source runs, generated synthetic projects, no model/network activity.100,000 asserted triples are split across files below4MiB. Elapsed includes parsing, a measured inference pass and compilation (which itself infers); memory is process resident memory sampled at10ms, not allocator totals. These are measurement rows, not performance acceptance gates.

| Asserted triples | Source bytes | Elapsed ms | Sampled peak RSS bytes | Inferred triples | Rounds |
| --- | --- | --- | --- | --- | --- |
| 1,000 | 79,636 | 154 | 16,236,544 | 7 | 2 |
| 10,000 | 808,636 | 1,275 | 59,023,360 | 7 | 2 |
| 100,000 | 8,188,636 | 13,376 | 485,179,392 | 7 | 2 |

Evidence: `M6-onto-scaling-measured.log`; executable `plugness-frontend-onto/examples/m6_scaling.rs`; supervisor `fuzz/tools/measure-ontology.py`.

## Explicit retained judgments

Hosted Linux ten-minute-per-target sanitizer campaigns, dictionary coverage comparison, seeded-defect hosted result, million-input ontology nightly runs, released pinned-versus-latest artifacts and environment-specific host cases retain separate verdicts. Local bounded runs do not substitute those budgets. The complete230 composite case verdicts remain a review activity supported by exact fixtures, source, tests and this index; they are not all automatically PASS. Current executable gaps discovered in this work were fixed rather than renamed prerequisites.

## Completed Windows120-second smoke campaigns

| Target | Inputs | Elapsed seconds | Sampled peak RSS bytes |
| --- | --- | --- | --- |
| fuzz_yaml | 404,830 | 120.67 | 40,767,488 |
| fuzz_path | 98,961,069 | 120.045 | 5,718,016 |
| fuzz_sh_posix | 8,896,242 | 120.067 | 10,326,016 |
| fuzz_sh_ps | 9,722,259 | 120.389 | 9,560,064 |
| fuzz_sh_cmd | 7,672,718 | 120.048 | 10,403,840 |

Each row has its own `M6-<target>-120s.log`. Only the PowerShell campaign was rerun after its representation-oracle correction; the other four successful runs were retained.

## Final root Linux evidence

`M6-linux-fuzz-final.log`: all20 corpus/regression targets passed in10.483s,
peak sampled RSS90,460,160 bytes, within the30-second corpus budget. Actual
POSIX reference comparison passed100,000 generated commands against dash syntax
and quoted-literal printf results. This closes the local Linux replay/differential
check; the hosted sanitizer/dictionary/nightly budgets above remain distinct.
