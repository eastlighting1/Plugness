# WBS 4.5 Merge engine acceptance

Date: 2026-12-01 (Asia/Seoul). All changes remain under Implement. Three agents implemented schema-directed kernel/provenance/fuzz, run overrides/audit, and partial contribution validation/origin projection. Root integrated contribution chains, rule-stage boundary, final resource checks, real pack/preset scenarios and execution evidence.

## Executable requirement scope

| Requirements | Evidence |
|---|---|
| MRG01–05 | Ordered pack/resource/Project/Blueprint chains; authored layers; empty frontend default layer; own-pack fragments before Blueprint; worked examples and seven presets |
| MRG06–09 | Deep free-key maps, scalar/list replacement and clear, generated prepend/base/append oracle, set first-writer uniqueness, ordered-name rejection, opaque atomic replacement, schema-only recursive required sorting |
| MRG10–12 | Pack-first protected deny-rule accumulation including empty/append/prepend, duplicate/non-deny rejection, kind conflicts naming both origins, no clamping or frontend PLG5101/5102 |
| MRG13–14 | Mapping-key/element coordinates, escaped IR paths, canonical set selectors, shorthand source aliases, complete leaf coverage, first writer after dedup, original pack indexes and project coordinates retained over repeated folds; origin compaction only at final emission |
| MRG15 | Ordered transactional run overrides, explicit/default targets, map/index/set paths, flow parsing, type/schema/restriction checks, exact amounts, renamed set identity origins,256/257 argument boundary |
| MRG16 | Executable stage4c typed-write hook, Project-before-Blueprint rule ordering, explicit/rule conflicts with both origins, equal leaves allowed, pack override, run follows rules; nonempty shorthand without4.6 compiler fails explicitly |
| MRG17–20 |100 document-order permutations with equal resources/origins; single/multiple/explicit default Domain and run-origin inheritance; absent-list defaults read only from embedded assets; canonical set/resource order |

Forty merge tests plus five new contribution-mode tests extend the existing frontend suite. Complete model validation is preserved; partial contribution mode defers absent required fields, map minima and conditional/cross-field dependencies while checking every supplied type/value/unknown key. Final merged resources pass core schema and explicit-reference validation.

All seven presets and all six real Loader pack probes now resolve to schema/reference-valid resources. This closes the previously deferred4.4 merge/resource-validation boundary. It does not substitute for final protocol IR assembly, normalization/snapshot equality, runtime denial or both-frontend parity.

## Corrections found and verified

- Premature single-provenance list compaction lost original pack indexes/project element coordinates when a later layer appended/prepended. Intermediate values now retain full origins; compaction happens only at emission.
- Nonleaf maps need no origin when every leaf is covered. Coverage checks use the schema's set selectors and stop at opaque JSON boundaries.
- Arbitrary opaque JSON keys must not be rendered as IR paths. Atomic projection/merge handles empty-key converted JSON safely, and required sorting only visits actual schema branches, preserving data payloads.
- Rule collection is explicitly Project first, then Blueprint name. Map writes compare changed leaves, equal explicit leaves do not conflict, and an empty map cannot erase a lower map. The final empty-map correction was verified by targeted rule tests on stable/MSRV after the full suite.
- Canonical Domain selector origins take precedence over numeric fallback before deriving default_domain. Run selector identity changes retain their new origin.

## Executed checks

Windows stable1.94.1 and exactMSRV1.85.0 each pass176 workspace tests, zeroignored (37syntax+31loader+41model+27packs+40merge). Stable fmt, strictClippy, five trace maps and pack guards pass. Final rule correction passes all3 affected rule tests on stable and MSRV and strictClippy. Windows60second supervised kernel/run fuzz passes308008 iterations (264007 merges,44001 set calls,6259 accepted sets), max5402us/input, sampled peak10326016bytes at100ms. Zero crashes/watchdog failures. Fuzz has7 generated families; it exercises kernel/run semantics, not the rules compiler.

Linux Rust1.85.1 passes177 workspace tests, zeroignored (one additional Linux lock-symlink case). The final3 rule tests also pass on Linux after the empty-map correction. Linux60second merge fuzz under256MiB container/address-space limits passes332773 iterations (285234 merges,47539 set calls,6759 accepted), max14932us/input; zero crashes/watchdog failures. Compilation ran separately under2GiB. The current source/schema/corpus/runner manifest has565 hashes.

## Remaining dependency gates

-4.6 implements actual rules syntax/phase/target compilation and generated resources. The4.5 hook and conflict enforcement are tested with concrete typed writes, not mislabelled as the4.6 compiler.
-4.7 Brief expansion and4.11 full FEP compile/IR document assembly remain. This crate returns resolved resources/origins/inputs/warnings; no protocol server or complete IR snapshot is claimed.
-Core normalization still supplies defaults and enforces limits; runtime Check/Shield acceptance and both-frontend snapshot parity remain their existing component/integration obligations.
-Hosted CI/nightly and trusted historical release comparison remain unexecuted. Local runners and inactive CI steps are supplied.

Next dependency-order package: **4.6 Rules shorthand compiler**. Independent4.5 scope and the recorded final checks are complete; future integration acceptance remains separate.

